//! Elevate one request, never the running dashboard. No file, address or register arguments.
use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::{
    System::Threading::{GetExitCodeProcess, WaitForSingleObject},
    UI::Shell::*,
};
pub fn request(color: [u8; 3]) -> Result<(), String> {
    if cfg!(feature = "silent-test") {
        return Err("Hardware disabled in silent builds".into());
    }
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    if !path.with_file_name("SmbusPIIX4.bin").is_file() {
        return Err("Missing signed PawnIO SMBus module in the PC Sentinel folder.".into());
    }
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let args = w(&format!(
        "--corsair-pair {:02X}{:02X}{:02X}",
        color[0], color[1], color[2]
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
        let ok = WaitForSingleObject(exec.hProcess, 30000) == WAIT_OBJECT_0
            && GetExitCodeProcess(exec.hProcess, &mut code) != 0;
        CloseHandle(exec.hProcess);
        if !ok || code != 0 {
            return Err("RAM update not confirmed. Check the controller and PawnIO status.".into());
        }
    }
    Ok(())
}
