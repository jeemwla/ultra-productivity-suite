//! Event-driven preview: never removes buttons or changes another window's style.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::*,
    System::Threading::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
static DEST: AtomicIsize = AtomicIsize::new(0);
static NOTIFY: AtomicU32 = AtomicU32::new(0);
static QUEUED: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if h.is_null() || object != 0 || child != 0 {
        return;
    }
    let dest = DEST.load(SeqCst);
    if dest != 0
        && !QUEUED.swap(true, SeqCst)
        && PostMessageW(dest as _, NOTIFY.load(SeqCst), 0, 0) == 0
    {
        QUEUED.store(false, SeqCst);
    }
}
struct Entry {
    hwnd: HWND,
    pid: u32,
    image: String,
    title: String,
}
fn entry(hwnd: HWND) -> Option<Entry> {
    unsafe {
        if IsWindowVisible(hwnd) == 0 || hwnd == GetShellWindow() {
            return None;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW != 0
            || (ex & WS_EX_APPWINDOW == 0 && !GetWindow(hwnd, GW_OWNER).is_null())
        {
            return None;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as _,
            (&mut cloaked as *mut u32).cast(),
            4,
        ) == 0
            && cloaked != 0
        {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let mut title = [0u16; 512];
        let len = GetWindowTextW(hwnd, title.as_mut_ptr(), 512);
        if len <= 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut image = [0u16; 2048];
        let mut n = image.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, image.as_mut_ptr(), &mut n);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(Entry {
            hwnd,
            pid,
            image: String::from_utf16_lossy(&image[..n as usize]).to_lowercase(),
            title: String::from_utf16_lossy(&title[..len as usize]),
        })
    }
}
unsafe extern "system" fn collect(hwnd: HWND, p: LPARAM) -> i32 {
    if let Some(e) = entry(hwnd) {
        (*(p as *mut Vec<Entry>)).push(e)
    }
    1
}
type Groups = BTreeMap<String, String>;
fn category<'a>(image: &str, groups: &'a Groups) -> &'a str {
    if let Some(value) = groups.get(image) {
        return value;
    }
    match Path::new(image)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
    {
        "firefox" | "chrome" | "msedge" | "brave" | "opera" => "Web",
        "slack" | "discord" | "teams" | "telegram" => "Chat",
        "code" | "devenv" | "windowsterminal" | "powershell" => "Development",
        "explorer" => "Files",
        "steam" | "epicgameslauncher" => "Games",
        _ => "Other",
    }
}
pub struct Dock {
    rows: Vec<Entry>,
    groups: Groups,
    file: PathBuf,
    hooks: Vec<HWINEVENTHOOK>,
}
impl Dock {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let file = dir.join("groups.json");
        let groups = match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Groups::new(),
            Err(e) => return Err(e.to_string()),
        };
        Ok(Self {
            rows: vec![],
            groups,
            file,
            hooks: vec![],
        })
    }
    pub fn refresh(&mut self) -> Vec<String> {
        QUEUED.store(false, SeqCst);
        let mut rows: Vec<Entry> = vec![];
        unsafe {
            EnumWindows(Some(collect), (&mut rows as *mut Vec<Entry>) as _);
        }
        rows.sort_by_key(|e| (category(&e.image, &self.groups), e.title.to_lowercase()));
        self.rows = rows;
        self.rows
            .iter()
            .map(|e| format!("{}    /    {}", category(&e.image, &self.groups), e.title))
            .collect()
    }
    fn current(&self, i: usize) -> Result<&Entry, String> {
        self.rows
            .get(i)
            .filter(|e| entry(e.hwnd).is_some_and(|t| t.pid == e.pid && t.image == e.image))
            .ok_or_else(|| "Window changed. Refresh and reselect it.".into())
    }
    pub fn activate(&self, i: usize) -> Result<(), String> {
        let h = self.current(i)?.hwnd;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            if SetForegroundWindow(h) == 0 {
                return Err("Windows blocked switching to this window.".into());
            }
        }
        Ok(())
    }
    pub fn assign(&mut self, i: usize, group: &str) -> Result<(), String> {
        let image = self.current(i)?.image.clone();
        let group = group.trim();
        if group.chars().count() > 48 || group.chars().any(char::is_control) {
            return Err("Use a group name up to 48 characters.".into());
        }
        let mut updated = self.groups.clone();
        if group.is_empty() {
            updated.remove(&image);
        } else {
            updated.insert(image, group.to_string());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())
            .map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut tmp, &updated).map_err(|e| e.to_string())?;
        tmp.persist(&self.file).map_err(|e| e.to_string())?;
        self.groups = updated;
        Ok(())
    }
    pub fn install_notifications(&mut self, hwnd: isize, message: u32) -> Result<(), String> {
        if hwnd == 0 || DEST.compare_exchange(0, hwnd, SeqCst, SeqCst).is_err() {
            return Err("Notification target unavailable".into());
        }
        NOTIFY.store(message, SeqCst);
        for (lo, hi) in [
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ] {
            let hook = unsafe {
                SetWinEventHook(
                    lo,
                    hi,
                    null_mut(),
                    Some(changed),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if hook.is_null() {
                return Err("Window change notifications unavailable".into());
            }
            self.hooks.push(hook);
        }
        Ok(())
    }
}
impl Drop for Dock {
    fn drop(&mut self) {
        for hook in self.hooks.drain(..) {
            unsafe {
                UnhookWinEvent(hook);
            }
        }
        DEST.store(0, SeqCst);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_path_override() {
        let mut g = Groups::new();
        g.insert("a/chrome.exe".into(), "Work".into());
        assert_eq!(category("a/chrome.exe", &g), "Work");
        assert_eq!(category("b/chrome.exe", &g), "Web");
        assert_eq!(category("strange.exe", &g), "Other");
    }
    #[test]
    fn bad_input_cannot_change_windows() {
        let d = tempfile::tempdir().unwrap();
        let mut dock = Dock::open(d.path()).unwrap();
        assert!(dock.activate(0).is_err());
        assert!(dock.assign(0, "Test").is_err());
        assert!(!d.path().join("groups.json").exists());
    }
}
