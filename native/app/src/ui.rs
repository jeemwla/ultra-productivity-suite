//! The message loop owns all mutable state. The window procedure only queues
//! actions: Win32 may synchronously re-enter it inside a dialog or SendMessage.
use super::*;
use std::{
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    time::Instant,
};
#[cfg(windows)]
use ultra_lighting::lamp::Device as LampDevice;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
};
const ACTION: u32 = WM_APP + 1;
const WINDOWS_CHANGED: u32 = WM_APP + 2;
const IO_DONE: u32 = WM_APP + 3;
const TICK: u32 = 501;
const EXIT: u32 = 502;
const STATUS: i32 = 10;
const LIST: i32 = 11;
const INPUT: i32 = 12;
const CHECK: i32 = 13;
const PRIMARY: i32 = 14;
const SECONDARY: i32 = 15;
const THIRD: i32 = 16;
const FOURTH: i32 = 17;
const FIFTH: i32 = 18;
const MODULES: i32 = 19;
const TIME: i32 = 20;
const PHRASE: i32 = 21;
const RESPONSE: i32 = 22;
const MATH: i32 = 23;
const PROMPT: i32 = 24;
const PAUSE: i32 = 25;
const HISTORY: i32 = 26;
const ACK: i32 = 27;
const PROCESSES: i32 = 28;
const DAYS: i32 = 30;
const FAN: i32 = 40;
const FAN_MODE: i32 = 41;
const FAN_STOP: i32 = 42;
const PREVIEW: i32 = 70;
const FIRST: i32 = 71;
const LAST: i32 = 72;
const SPEED: i32 = 73;
const LIGHT: i32 = 74;
const PREV: i32 = 75;
const REVERSE: i32 = 76;
const FAN_LABEL: i32 = 77;
mod dashboard;
mod fans;
mod picker;
mod ram;
mod studio;
const WHEEL: i32 = 110;
const RAM_TAB: i32 = 111;
const FANS_TAB: i32 = 112;
const DEVICE_TAB: i32 = 113;
const SCENE: i32 = 114;
const COLOR_A: i32 = 115;
const COLOR_B: i32 = 116;
const TEMPO: i32 = 117;
const DIM: i32 = 119;
const DETAILS: i32 = 120;
const DONE: i32 = 121;
const BOTH: i32 = 122;
const ONE: i32 = 123;
const TWO: i32 = 124;
#[cfg(not(feature = "silent-test"))]
pub(crate) use ram::live;
const RAM_PAIR: i32 = 87;
mod layout;
const SUMMARY: i32 = 51;
const SENSORS: i32 = 52;
const LIGHTS: i32 = 53;
const METRIC: i32 = 60;
const FAN_COUNT: i32 = 43;
mod style;
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn error(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            w(s).as_ptr(),
            w("Ultra Suite 4").as_ptr(),
            MB_ICONERROR,
        );
    }
}
// Native dialogs and caption dragging run nested message pumps. Preserve posted
// completions they dispatch; in particular Dock coalesces until we refresh it.
thread_local! {
    static DEFERRED: std::cell::RefCell<Vec<(HWND,i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}
unsafe extern "system" fn procedure(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    if let Some(result) = style::handle(h, m, a, b) {
        return result;
    }
    let id = match m {
        WM_TIMER if a == 1 => {
            // OS move/size and confirmation loops can consume a due timer.
            // Preserve its deadline action for the outer, state-owning loop.
            DEFERRED.with_borrow_mut(|q| {
                if !q.contains(&(h, TICK as i32)) {
                    q.push((h, TICK as i32));
                }
            });
            return 0;
        }
        ACTION | IO_DONE | WINDOWS_CHANGED | fans::FINISHED => {
            let action = if m == ACTION { a as i32 } else { m as i32 };
            DEFERRED.with_borrow_mut(|queue| {
                if !queue.contains(&(h, action)) {
                    queue.push((h, action));
                }
            });
            return 0;
        }
        WM_GETMINMAXINFO if GetAncestor(h, GA_ROOT) == h => {
            layout::minimum(b);
            return 0;
        }
        WM_COMMAND
            if (a >> 16) == EN_CHANGE as usize
                && matches!((a & 0xffff) as i32, FIRST..=LIGHT | FAN_COUNT) =>
        {
            a & 0xffff
        }
        WM_COMMAND if (a >> 16) == BN_CLICKED as usize => {
            let id = (a & 0xffff) as i32;
            if style::is_toggle(id) {
                style::toggle(GetDlgItem(h, id));
            }
            id as usize
        }
        WM_COMMAND if (a >> 16) == LBN_DBLCLK as usize && (a & 0xffff) == LIST as usize => {
            LIST as usize
        }
        WM_SIZE if GetAncestor(h, GA_ROOT) == h => {
            let minimized = a == SIZE_MINIMIZED as usize;
            if !minimized {
                layout::arrange(h);
            }
            if !layout::state_changed(minimized) {
                return 0;
            }
            TICK as usize
        }
        WM_TIMECHANGE | WM_POWERBROADCAST if GetAncestor(h, GA_ROOT) == h => TICK as usize,
        WM_CLOSE => EXIT as usize,
        WM_DESTROY if GetAncestor(h, GA_ROOT) == h => {
            PostQuitMessage(0);
            return 0;
        }
        _ => return DefWindowProcW(h, m, a, b),
    };
    PostMessageW(h, ACTION, id, 0);
    if m == WM_POWERBROADCAST {
        1
    } else {
        0
    }
}

struct Window {
    h: HWND,
    root: HWND,
    dpi: i32,
    font: HFONT,
    heading: HFONT,
}
impl Window {
    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }
    fn new(app: App) -> Result<Self, String> {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
            let prefix = if ram::active() {
                "UltraSentinelRamEditor"
            } else if cfg!(feature = "silent-test") {
                "UltraSuite4SilentTest"
            } else {
                "UltraSuite4Alpha"
            };
            let class = w(&format!("{prefix}.{}", app.key()));
            let module = GetModuleHandleW(null());
            let mutex = CreateMutexW(null(), 0, class.as_ptr());
            if mutex.is_null() {
                return Err("Cannot reserve this app session".into());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                // The first process can still be registering its window class.
                for _ in 0..100 {
                    let first = FindWindowW(class.as_ptr(), null());
                    if !first.is_null() {
                        ShowWindowAsync(first, SW_RESTORE);
                        SetForegroundWindow(first);
                        std::process::exit(0);
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                return Err("The first instance is not ready. Try again shortly.".into());
            }
            // The single-instance handle stays open for the lifetime of the app.
            let cls = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(module, (nav_id(app) - NAV + 1) as usize as _),
                hbrBackground: (COLOR_BTNFACE + 1) as _,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            if RegisterClassW(&cls) == 0 {
                return Err("Cannot register the app window".into());
            }
            let height = shell::HEIGHT;
            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let mut frame = RECT::default();
            AdjustWindowRect(&mut frame, style, 0);
            let mut point = POINT::default();
            GetCursorPos(&mut point);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTOPRIMARY), &mut info) == 0 {
                return Err("Cannot determine desktop work area".into());
            }
            let work = info.rcWork;
            let width = work.right - work.left;
            let depth = work.bottom - work.top;
            let border = frame.right - frame.left;
            let title = frame.bottom - frame.top;
            let content_width = if app == App::Suite { 820 } else { 800 };
            let dpi = fit_dpi(
                GetDpiForSystem() as i32,
                (width - border) * 720 / content_width,
                depth - title,
                height,
            );
            style::configure(dpi, app);
            layout::configure(app, dpi, border, title);
            let cx = ((content_width + 130) * dpi / 96 + border).min(width);
            let cy = ((height + 76) * dpi / 96 + title).min(depth);
            let font = |size: i32, weight| {
                CreateFontW(
                    -size * dpi / 96,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    w("Segoe UI").as_ptr(),
                )
            };
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                w(if app == App::Suite {
                    "Ultra Productivity Suite"
                } else {
                    app.name()
                })
                .as_ptr(),
                style,
                work.left + (width - cx) / 2,
                work.top + (depth - cy) / 2,
                cx,
                cy,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                return Err("Windows could not open the app".into());
            }
            style::caption(h);
            Ok(Self {
                h,
                root: h,
                dpi,
                font: font(15, 400),
                heading: font(27, 600),
            })
        }
    }
    fn child(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.h, id) }
    }
    fn tool_icon(&self, id: i32, _resource: usize, x: i32, y: i32) {
        self.control(id, "STATIC", "", 13, [x, y, 44, 44]);
    }
    fn control(&self, id: i32, class: &str, title: &str, style: u32, rect: [i32; 4]) {
        unsafe {
            let [x, y, width, height] = rect.map(|n| self.px(n));

            let edge = 0;
            let owner = class == "BUTTON" && style == 0;
            let style = if owner {
                BS_OWNERDRAW as u32
            } else if class == "LISTBOX" {
                style | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32
            } else {
                style
            };
            let tab = if class == "STATIC" { 0 } else { WS_TABSTOP };
            let h = CreateWindowExW(
                edge,
                w(class).as_ptr(),
                w(title).as_ptr(),
                WS_CHILD | WS_VISIBLE | tab | style,
                x,
                y,
                width,
                height,
                self.h,
                id as _,
                GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(
                h,
                WM_SETFONT,
                if id == 9 { self.heading } else { self.font } as _,
                1,
            );
            if owner {
                style::watch(h);
            }
            if class == "EDIT" || class == "LISTBOX" {
                style::field(h, class == "EDIT");
            }
            if class == "EDIT" {
                SendMessageW(h, EM_SETMARGINS, 3, (self.px(8) * 65537) as _);
            }
        }
    }
    fn label(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "STATIC", s, 0x80, r)
    }
    fn button(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "BUTTON", s, 0, r)
    }
    fn check(&self, id: i32, s: &str, r: [i32; 4]) {
        self.button(id, s, r)
    }
    fn checked(&self, id: i32) -> bool {
        unsafe { style::checked(self.child(id)) }
    }
    fn edit(&self, id: i32, hint: &str, r: [i32; 4]) {
        self.control(id, "EDIT", "", ES_AUTOHSCROLL as u32, r);
        unsafe {
            SendMessageW(self.child(id), EM_LIMITTEXT, 120, 0);
            SendMessageW(self.child(id), EM_SETCUEBANNER, 1, w(hint).as_ptr() as _);
        }
    }
    fn set(&self, id: i32, s: &str) {
        unsafe {
            SetWindowTextW(self.child(id), w(s).as_ptr());
        }
    }
    fn status(&self, s: &str) {
        self.set(STATUS, s)
    }
    fn get(&self, id: i32) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(self.child(id), buf.as_mut_ptr(), 256) };
        String::from_utf16_lossy(&buf[..n as usize])
    }
    fn list(&self, id: i32, r: [i32; 4]) {
        self.control(
            id,
            "LISTBOX",
            "",
            WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            r,
        );
        unsafe {
            SendMessageW(self.child(id), LB_SETITEMHEIGHT, 0, self.px(29) as _);
        }
    }
    fn selected(&self, id: i32) -> Result<usize, String> {
        let n = unsafe { SendMessageW(self.child(id), LB_GETCURSEL, 0, 0) };
        usize::try_from(n).map_err(|_| "Select a row first.".into())
    }
    fn rows(&self, id: i32, rows: Vec<String>, keep: bool) {
        unsafe {
            let list = self.child(id);
            let index = self.selected(id).ok();
            let scroll = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
            SendMessageW(list, WM_SETREDRAW, 0, 0);
            SendMessageW(list, LB_RESETCONTENT, 0, 0);
            let mut extent = 0;
            for row in &rows {
                extent = extent.max(row.chars().count() as i32 * 9 + 48);
                SendMessageW(list, LB_ADDSTRING, 0, w(row).as_ptr() as _);
            }
            SendMessageW(list, LB_SETHORIZONTALEXTENT, self.px(extent) as _, 0);
            if keep {
                if let Some(i) = index {
                    SendMessageW(list, LB_SETCURSEL, i, 0);
                }
            }
            SendMessageW(list, LB_SETTOPINDEX, scroll as _, 0);
            SendMessageW(list, WM_SETREDRAW, 1, 0);
            InvalidateRect(list, null(), 1);
        }
    }
    fn confirm(&self, question: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.h,
                w(question).as_ptr(),
                w("Ultra Suite 4").as_ptr(),
                MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
            ) == IDYES
        }
    }
    fn timer(&self, wait: Option<Duration>) {
        unsafe {
            KillTimer(self.h, 1);
            if let Some(wait) = wait {
                if SetTimer(
                    self.h,
                    1,
                    wait.as_millis().clamp(30, 2_000_000_000) as u32,
                    None,
                ) == 0
                {
                    self.status("Windows could not schedule a timer. Restart this app.")
                }
            }
        }
    }
    fn minimized(&self) -> bool {
        unsafe { IsIconic(self.root) != 0 }
    }
    fn front(&self) {
        unsafe {
            ShowWindow(self.root, SW_RESTORE);
            SetForegroundWindow(self.root);
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h);
            if self.h == self.root {
                DeleteObject(self.font);
                DeleteObject(self.heading);
            }
        }
    }
}

mod pages;
use pages::Page;
mod shell;
pub use shell::run;
use shell::{fit_dpi, nav_id, NAV};
