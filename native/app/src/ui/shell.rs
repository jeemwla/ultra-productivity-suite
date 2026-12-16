use super::*;
use std::rc::Rc;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;

pub(super) const RAIL: i32 = 204;
pub(super) const HEIGHT: i32 = 620;
pub(super) const NAV: i32 = 100;
const TABS: [App; 4] = [App::Suite, App::Sentinel, App::Alarm, App::Dock];
const LABELS: [&str; 4] = ["Overview", "PC Sentinel", "Code Red Alarm", "Ultra Dock"];

pub(super) fn nav_id(app: App) -> i32 {
    NAV + TABS.iter().position(|&a| a == app).unwrap() as i32
}
fn tab(id: i32) -> Option<App> {
    TABS.into_iter().find(|&app| nav_id(app) == id)
}
fn receives_tick(app: App, active: App) -> bool {
    app == App::Alarm || app == active
}
pub(super) fn fit_dpi(dpi: i32, width: i32, depth: i32, height: i32) -> i32 {
    dpi.min(width * 96 / 720).min(depth * 96 / height).max(1)
}

impl Window {
    fn navigation(&self) {
        for (i, label) in LABELS.iter().enumerate() {
            self.button(NAV + i as i32, label, [12, 125 + 54 * i as i32, 180, 46]);
        }
    }
    // Each tab owns its own child ID namespace and SetTimer queue. The root
    // outlives the pages and owns both fonts. Only top-level windows post quit.
    fn panel(&self, app: App) -> Result<Self, String> {
        unsafe {
            let mut class = [0u16; 128];
            GetClassNameW(self.h, class.as_mut_ptr(), class.len() as i32);
            let h = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                class.as_ptr(),
                w(app.name()).as_ptr(),
                WS_CHILD | WS_CLIPCHILDREN | WS_GROUP,
                self.px(RAIL),
                0,
                self.px(720),
                self.px(HEIGHT),
                self.h,
                (100 + nav_id(app)) as _,
                GetModuleHandleW(null()),
                null(),
            );
            if h.is_null() {
                return Err("Cannot create tool panel".into());
            }
            Ok(Self {
                h,
                root: self.h,
                dpi: self.dpi,
                font: self.font,
                heading: self.heading,
            })
        }
    }
}

struct Tool {
    app: App,
    page: Page,
    view: Rc<Window>,
}
impl Tool {
    fn dispatch(&mut self, action: i32) -> bool {
        let ringing = |p: &Page| {
            matches!(
                p,
                Page::Alarm {
                    ringing: Some(_),
                    ..
                }
            )
        };
        let was_ringing = ringing(&self.page);
        if let Err(e) = self.page.handle(&self.view, action) {
            self.view.status(&e);
        }
        !was_ringing && ringing(&self.page)
    }
}
struct Shell {
    tools: Vec<Tool>,
    root: Rc<Window>,
    unified: bool,
    active: App,
}
impl Shell {
    fn ensure(&mut self, app: App) -> Result<(), String> {
        if self.tools.iter().any(|t| t.app == app) {
            return Ok(());
        }
        let view = if self.unified {
            Rc::new(self.root.panel(app)?)
        } else {
            self.root.clone()
        };
        if app != App::Suite {
            view.tool_icon(86, (nav_id(app) - NAV + 1) as usize, 22, 6);
            view.label(9, app.name(), [80, 10, 406, 42]);
            view.label(
                8,
                if cfg!(feature = "silent-test") {
                    "SILENT TEST BUILD"
                } else {
                    env!("CARGO_PKG_VERSION")
                },
                [549, 21, 150, 25],
            );
        }
        let page = Page::build(app, &view)?;
        self.tools.push(Tool { app, page, view });
        unsafe {
            layout::arrange(self.root.h);
        }
        Ok(())
    }
    fn select(&mut self, app: App) {
        let fresh = !self.tools.iter().any(|t| t.app == app);
        if let Err(e) = self.ensure(app) {
            error(&e);
            return;
        }
        if !self.unified {
            return;
        }
        let changed = app != self.active;
        self.active = app;
        unsafe {
            style::select(self.root.h, nav_id(app));
            SetFocus(self.root.child(nav_id(app)));
            for t in &mut self.tools {
                if t.app != app {
                    if t.app == App::Sentinel {
                        t.view.timer(None);
                        t.page.pause_lighting(&t.view);
                    }
                    ShowWindow(t.view.h, SW_HIDE);
                }
            }
            let t = self.tools.iter_mut().find(|t| t.app == app).unwrap();
            ShowWindow(t.view.h, SW_SHOWNA);
            // Switching tabs must not restart an outstanding alarm deadline.
            if changed && (app != App::Alarm || fresh) {
                t.dispatch(TICK as i32);
            }
        }
    }
    fn action(&mut self, source: HWND, action: i32) {
        if self.unified {
            if let Some(app) = tab(action) {
                self.select(app);
                return;
            }
        }
        let broadcast = source == self.root.h && action == TICK as i32;
        let mut alert = false;
        for t in &mut self.tools {
            if source == t.view.h || (broadcast && receives_tick(t.app, self.active)) {
                alert |= t.dispatch(action);
            }
        }
        if self.unified && alert {
            self.select(App::Alarm);
            unsafe {
                SetFocus(GetDlgItem(self.root.child(202), RESPONSE));
            }
        }
    }
    fn can_close(&mut self) -> bool {
        for t in &self.tools {
            if !t.page.can_close(&t.view) {
                let app = t.app;
                if self.unified {
                    self.select(app);
                }
                return false;
            }
        }
        true
    }
}

pub fn run(host: App, initial: App, isolated: bool) -> Result<(), String> {
    let root = Rc::new(Window::new(host, initial)?);
    let mut shell = Shell {
        root: root.clone(),
        tools: Vec::new(),
        unified: host == App::Suite,
        active: host,
    };
    if shell.unified {
        root.navigation();
    }
    shell.ensure(host)?;
    // A normal suite restores persisted reminders even if Alarm is never visited.
    // The four-window smoke harness instead opens a standalone owner of the file.
    if shell.unified && !isolated {
        if let Err(e) = shell.ensure(App::Alarm) {
            error(&format!("Alarm delivery unavailable: {e}"));
        }
    }
    shell.select(host);
    if initial != host {
        shell.select(initial);
    }
    unsafe {
        ShowWindow(root.h, SW_SHOWNORMAL);
    }
    shell.action(root.h, TICK as i32);
    let mut msg = MSG::default();
    loop {
        unsafe {
            for (source, action) in DEFERRED.take() {
                PostMessageW(source, ACTION, action as usize, 0);
            }
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err("Message loop failed".into()),
                0 => break,
                _ => {}
            }
            let action = match msg.message {
                WM_KEYDOWN
                    if shell.unified
                        && (0x31..=0x34).contains(&msg.wParam)
                        && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x12)
                            >= 0
                        && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11)
                            < 0 =>
                {
                    NAV + (msg.wParam - 0x31) as i32
                }
                ACTION => msg.wParam as i32,
                WM_TIMER if msg.wParam == 1 => TICK as i32,
                WINDOWS_CHANGED | IO_DONE | fans::FINISHED => msg.message as i32,
                _ => {
                    if IsDialogMessageW(root.h, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    continue;
                }
            };
            if action == EXIT as i32 {
                if shell.can_close() {
                    break;
                }
            } else {
                shell.action(msg.hwnd, action);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_and_resume_reach_hidden_alarms_but_not_hidden_sentinel() {
        for active in TABS {
            assert!(receives_tick(App::Alarm, active));
            assert!(receives_tick(active, active));
            assert_eq!(
                receives_tick(App::Sentinel, active),
                active == App::Sentinel
            );
        }
    }
    #[test]
    fn navigation_is_disjoint_from_page_commands() {
        for (i, app) in TABS.into_iter().enumerate() {
            assert_eq!(tab(100 + i as i32), Some(app));
        }
        for id in 0..=72 {
            assert_eq!(tab(id), None);
        }
        assert_eq!(tab(104), None);
    }
    #[test]
    fn layout_fits_small_and_scaled_desktops() {
        for (width, depth) in [(760, 540), (1220, 670), (1920, 1040)] {
            let dpi = fit_dpi(144, width * 720 / (720 + RAIL), depth, HEIGHT);
            assert!((720 + RAIL) * dpi / 96 <= width && HEIGHT * dpi / 96 <= depth);
        }
    }
}
