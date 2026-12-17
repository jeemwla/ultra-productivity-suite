use super::*;
pub(super) const HEIGHT: i32 = 620;
pub(super) const NAV: i32 = 100;
pub(super) fn nav_id(app: App) -> i32 {
    match app {
        App::Suite => 100,
        App::Sentinel => 101,
        App::Alarm => 102,
        App::Dock => 103,
    }
}
pub(super) fn fit_dpi(dpi: i32, width: i32, depth: i32, height: i32) -> i32 {
    dpi.min(width * 96 / 720).min(depth * 96 / height).max(1)
}

pub fn run(host: App) -> Result<(), String> {
    let root = Window::new(host)?;
    if host != App::Suite {
        root.tool_icon(86, (nav_id(host) - NAV + 1) as usize, 22, 6);
        root.label(9, host.name(), [80, 10, 406, 42]);
    }
    let build = if cfg!(feature = "silent-test") {
        concat!("TEST v", env!("CARGO_PKG_VERSION"))
    } else {
        concat!("v", env!("CARGO_PKG_VERSION"))
    };
    root.label(8, build, [495, 21, 200, 25]);
    let mut page = Page::build(host, &root)?;
    unsafe {
        layout::arrange(root.h);
        ShowWindow(root.h, SW_SHOWNORMAL);
        if host == App::Suite {
            style::start_banner(root.h);
        }
    }
    if let Err(e) = page.handle(&root, TICK as i32) {
        root.status(&e);
    }
    let mut msg = MSG::default();
    loop {
        unsafe {
            for (source, action) in DEFERRED.take() {
                PostMessageW(source, ACTION, action as usize, 0);
            }
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err("Message loop failed".into()),
                0 => break,
                _ => (),
            }
            let id = match msg.message {
                ACTION => msg.wParam as i32,
                WM_TIMER if msg.wParam == 1 => TICK as i32,
                WM_TIMER if msg.hwnd == root.h && msg.wParam == fans::TIMER => PREVIEW,
                WM_TIMER if msg.hwnd == root.h && msg.wParam == 3 => SCENE,
                WINDOWS_CHANGED | IO_DONE | fans::FINISHED => msg.message as i32,
                _ => {
                    if IsDialogMessageW(root.h, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    continue;
                }
            };
            if id == EXIT as i32 {
                if page.can_close(&root) {
                    break;
                }
                continue;
            }
            if let Err(error) = page.handle(&root, id) {
                root.status(&error);
            }
        }
    }
    Ok(())
}
