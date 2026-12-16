//! The message loop owns all mutable state. The window procedure only queues
//! actions: Win32 may synchronously re-enter it inside a dialog or SendMessage.
use super::*;
use std::{
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    time::Instant,
};
use ultra_lighting::Device;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
};
const ACTION: u32 = WM_APP + 1;
const WINDOWS_CHANGED: u32 = WM_APP + 2;
const IO_DONE: u32 = WM_APP + 3;
const TICK: u32 = 1;
const EXIT: u32 = 2;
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
unsafe extern "system" fn procedure(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let id = match m {
        WM_COMMAND if (a >> 16) == BN_CLICKED as usize => a & 0xffff,
        WM_COMMAND if (a >> 16) == LBN_DBLCLK as usize && (a & 0xffff) == LIST as usize => {
            LIST as usize
        }
        WM_SIZE | WM_TIMECHANGE | WM_POWERBROADCAST => TICK as usize,
        WM_CLOSE => EXIT as usize,
        WM_DESTROY => {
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
            let prefix = if cfg!(feature = "silent-test") {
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
                let first = FindWindowW(class.as_ptr(), null());
                if !first.is_null() {
                    ShowWindow(first, SW_RESTORE);
                    SetForegroundWindow(first);
                }
                std::process::exit(0);
            }
            // The single-instance handle stays open for the lifetime of the app.
            let cls = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(module, 1usize as _),
                hbrBackground: (COLOR_BTNFACE + 1) as _,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            if RegisterClassW(&cls) == 0 {
                return Err("Cannot register the app window".into());
            }
            let dpi = GetDpiForSystem() as i32;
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
            let height = match app {
                App::Suite => 376,
                App::Alarm => 562,
                _ => 514,
            };
            let mut area = RECT {
                left: 0,
                top: 0,
                right: 720 * dpi / 96,
                bottom: height * dpi / 96,
            };
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            AdjustWindowRect(&mut area, style, 0);
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                w(&format!("{}  |  {}", app.name(), env!("CARGO_PKG_VERSION"))).as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                area.right - area.left,
                area.bottom - area.top,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                return Err("Windows could not open the app".into());
            }
            Ok(Self {
                h,
                dpi,
                font: font(16, 400),
                heading: font(26, 600),
            })
        }
    }
    fn child(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.h, id) }
    }
    fn control(&self, id: i32, class: &str, title: &str, style: u32, rect: [i32; 4]) {
        unsafe {
            let [x, y, width, height] = rect.map(|n| self.px(n));
            let edge = if class == "EDIT" || class == "LISTBOX" {
                WS_EX_CLIENTEDGE
            } else {
                0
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
        }
    }
    fn label(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "STATIC", s, 0x80, r)
    }
    fn button(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "BUTTON", s, 0, r)
    }
    fn check(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "BUTTON", s, BS_AUTOCHECKBOX as u32, r)
    }
    fn checked(&self, id: i32) -> bool {
        unsafe { SendMessageW(self.child(id), BM_GETCHECK, 0, 0) == 1 }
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
            WS_VSCROLL | WS_HSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            r,
        );
        unsafe {
            SendMessageW(
                self.child(id),
                LB_SETHORIZONTALEXTENT,
                self.px(1300) as _,
                0,
            );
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
            for row in &rows {
                SendMessageW(list, LB_ADDSTRING, 0, w(row).as_ptr() as _);
            }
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
        unsafe { IsIconic(self.h) != 0 }
    }
    fn front(&self) {
        unsafe {
            ShowWindow(self.h, SW_RESTORE);
            SetForegroundWindow(self.h);
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h);
            DeleteObject(self.font);
            DeleteObject(self.heading);
        }
    }
}

mod pages;
use pages::Page;
pub fn run(app: App) -> Result<(), String> {
    let window = Window::new(app)?;
    window.label(9, app.name(), [22, 12, 440, 42]);
    window.label(
        8,
        if cfg!(feature = "silent-test") {
            "SILENT TEST BUILD"
        } else {
            env!("CARGO_PKG_VERSION")
        },
        [511, 24, 196, 26],
    );
    let mut page = Page::build(app, &window)?;
    unsafe {
        ShowWindow(window.h, SW_SHOWNORMAL);
    }
    let mut msg = MSG::default();
    loop {
        unsafe {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err("Message loop failed".into()),
                0 => break,
                _ => {}
            }
            let action = match msg.message {
                ACTION => msg.wParam as i32,
                WM_TIMER if msg.hwnd == window.h && msg.wParam == 1 => TICK as i32,
                WINDOWS_CHANGED | IO_DONE => msg.message as i32,
                _ => {
                    if IsDialogMessageW(window.h, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    continue;
                }
            };
            if action == EXIT as i32 {
                if page.can_close(&window) {
                    break;
                }
                continue;
            }
            if let Err(e) = page.handle(&window, action) {
                window.status(&e);
            }
        }
    }
    Ok(())
}
