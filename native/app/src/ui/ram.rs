//! A single elevated RAM picker. No external input channel, file paths or register arguments.
use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::{
    System::Threading::{GetExitCodeProcess, WaitForSingleObject},
    UI::Shell::*,
};
pub fn request(color: [u8; 3], target: u8, pair: [[u8; 3]; 2]) -> Result<(), String> {
    if cfg!(feature = "silent-test") {
        return Err("Hardware disabled in silent builds".into());
    }
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    if !path.with_file_name("SmbusPIIX4.bin").is_file() {
        return Err("Missing signed PawnIO SMBus module in the PC Sentinel folder.".into());
    }
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let args = w(&format!(
        "--live-memory {}:{}:{}:{}",
        target,
        studio::hex(color),
        studio::hex(pair[0]),
        studio::hex(pair[1])
    ));
    let verb = w("runas");
    let mut exec = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        lpVerb: verb.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut exec) == 0 || exec.hProcess.is_null() {
            return Err("Administrator approval was cancelled or unavailable.".into());
        }
        let mut code = 1;
        let ok = WaitForSingleObject(exec.hProcess, 660000) == WAIT_OBJECT_0
            && GetExitCodeProcess(exec.hProcess, &mut code) != 0;
        CloseHandle(exec.hProcess);
        if !ok || code != 0 {
            return Err("RAM update not confirmed. Check the controller and PawnIO status.".into());
        }
    }
    Ok(())
}
thread_local! {static SESSION:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
pub fn active() -> bool {
    SESSION.get()
}
#[cfg_attr(feature = "silent-test", allow(dead_code))]
pub fn live(hex: &str) -> Result<(), String> {
    if cfg!(feature = "silent-test") || !ultra_lighting::corsair::pair_present() {
        return Err("No compatible memory detected.".into());
    }
    let parts = hex.split(':').collect::<Vec<_>>();
    if parts.len() != 4 {
        return Err("Invalid lighting selection".into());
    }
    let target = match parts[0] {
        "0" => BOTH,
        "1" => ONE,
        "2" => TWO,
        _ => return Err("Invalid target".into()),
    };
    let initial = rgb(parts[1])?;
    let first = rgb(parts[2])?;
    let second = rgb(parts[3])?;
    SESSION.set(true);
    let root = Window::new(App::Sentinel)?;
    root.label(9, "Memory lighting", [0; 4]);
    root.label(8, "LIVE   /   Corsair DDR5", [0; 4]);
    picker::build(&root);
    studio::choices(&root);
    studio::choose(&root, ONE);
    studio::store(first);
    studio::choose(&root, TWO);
    studio::store(second);
    studio::choose(&root, target);
    studio::store(initial);
    root.control(SCENE, "STATIC", "RAM color", 13, [0; 4]);
    root.button(DONE, "Done", [0; 4]);
    root.label(STATUS, "Starting live colors…", [0; 4]);
    let start = Instant::now();
    let mut last = start;
    let mut pending = Some((initial, studio::stick()));
    let mut flight: Option<Receiver<Result<(), String>>> = None;
    unsafe {
        picker::set(&root, initial);
        studio::paint_color(&root, initial);
        SetWindowTextW(root.h, w("PC Sentinel  /  Live memory lighting").as_ptr());
        layout::arrange(root.h);
        ShowWindow(root.h, SW_SHOWNORMAL);
        if SetTimer(root.h, 4, 40, None) == 0 {
            return Err("Cannot start the live preview".into());
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == ACTION {
                let id = msg.wParam as i32;
                if id == EXIT as i32 || id == DONE {
                    break;
                }
                if (BOTH..=TWO).contains(&id) {
                    studio::choose(&root, id);
                    last = Instant::now();
                    continue;
                }
                if id == WHEEL {
                    let color = picker::color(&root);
                    studio::paint_color(&root, color);
                    last = Instant::now();
                    studio::store(color);
                    pending = Some((color, studio::stick()));
                }
            } else if msg.message == WM_TIMER && msg.hwnd == root.h && msg.wParam == 4 {
                if start.elapsed() >= Duration::from_secs(600)
                    || last.elapsed() >= Duration::from_secs(180)
                {
                    break;
                }
                if root.minimized() {
                    pending = None;
                    continue;
                }
                InvalidateRect(root.child(SCENE), null(), 0);
                if let Some(rx) = &flight {
                    match rx.try_recv() {
                        Ok(result) => {
                            result?;
                            flight = None;
                            root.status("Color sent. Pick another color or choose Done. Closes after 3 minutes of inactivity.");
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {
                            return Err("Lighting worker stopped.".into())
                        }
                        _ => {}
                    }
                }
                if flight.is_none() && last.elapsed() >= Duration::from_millis(160) {
                    if let Some((color, target)) = pending.take() {
                        let (tx, rx) = mpsc::channel();
                        std::thread::Builder::new()
                            .name("Corsair color".into())
                            .spawn(move || {
                                let _ = tx.send(ultra_lighting::corsair::apply_hex(
                                    &studio::hex(color),
                                    target,
                                ));
                            })
                            .map_err(|e| e.to_string())?;
                        flight = Some(rx);
                    }
                }
            } else if IsDialogMessageW(root.h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        KillTimer(root.h, 4);
    }
    if let Some(rx) = flight {
        rx.recv_timeout(Duration::from_secs(4))
            .map_err(|_| "Controller did not finish")??;
    }
    Ok(())
}
