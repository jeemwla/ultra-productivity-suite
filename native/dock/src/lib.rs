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
    started: u64,
    image: String,
    title: String,
}
impl Entry {
    fn same_window(&self, other: &Self) -> bool {
        self.hwnd == other.hwnd
            && self.pid == other.pid
            && self.started == other.started
            && self.image == other.image
    }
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
        // A recycled PID can even point to a new instance of the same executable.
        let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        let times = GetProcessTimes(handle, &mut start, &mut exit, &mut kernel, &mut user);
        CloseHandle(handle);
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if ok == 0 || times == 0 || owner != pid {
            return None;
        }
        Some(Entry {
            hwnd,
            pid,
            started: (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime),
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
#[derive(Default)]
struct Organizer {
    overrides: Groups,
    categories: Vec<(String, Vec<String>)>,
}
impl Organizer {
    // Only read classification rules; never import taskbar behavior or write back.
    fn load(path: &Path) -> Option<Self> {
        use serde_json::Value;
        let json: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        let mut rules = Self::default();
        let valid = |s: &str| !s.trim().is_empty() && !s.chars().any(char::is_control);
        if let Some(map) = json["overrides"].as_object() {
            for (file, value) in map {
                if let Some(name) = value.as_str().filter(|s| valid(s)) {
                    rules.overrides.insert(file.to_lowercase(), name.to_owned());
                }
            }
        }
        if let Some(map) = json["categories"].as_object() {
            for (name, value) in map {
                if !valid(name) {
                    continue;
                }
                if let Some(list) = value.as_array() {
                    let keys = list
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|s| valid(s))
                        .map(str::to_lowercase)
                        .collect();
                    rules.categories.push((name.clone(), keys));
                }
            }
            if let Some(order) = json["order"].as_array() {
                rules.categories.sort_by_key(|(name, _)| {
                    order
                        .iter()
                        .position(|v| v.as_str() == Some(name))
                        .unwrap_or(usize::MAX)
                });
            }
        }
        Some(rules)
    }
    // Entry images are already lowercase. Keep the first category on equal lengths.
    fn classify(&self, image: &str) -> Option<&str> {
        let file = image.rsplit(['/', '\\']).next()?;
        if let Some(group) = self.overrides.get(file) {
            return Some(group);
        }
        let mut longest = 0;
        let mut best = None;
        for (name, keys) in &self.categories {
            for key in keys {
                if key.len() > longest && image.contains(key) {
                    longest = key.len();
                    best = Some(name.as_str());
                }
            }
        }
        best
    }
}
fn builtin(image: &str) -> &'static str {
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
    organizer: Organizer,
    file: PathBuf,
    hooks: Vec<HWINEVENTHOOK>,
}
impl Dock {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        Self::open_with_appdata(dir, appdata.as_deref())
    }
    fn open_with_appdata(dir: &Path, appdata: Option<&Path>) -> Result<Self, String> {
        let file = dir.join("groups.json");
        let groups = match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Groups::new(),
            Err(e) => return Err(e.to_string()),
        };
        Ok(Self {
            rows: vec![],
            groups,
            organizer: appdata
                .and_then(|root| Organizer::load(&root.join("UltraSuite").join("organizer.json")))
                .unwrap_or_default(),
            file,
            hooks: vec![],
        })
    }
    fn category(&self, image: &str) -> &str {
        self.groups
            .get(image)
            .map(String::as_str)
            .or_else(|| self.organizer.classify(image))
            .unwrap_or_else(|| builtin(image))
    }
    pub fn refresh(&mut self) -> Vec<String> {
        self.refresh_preserving(None).0
    }
    /// Map an index from the previous list to the same window, never a neighbor.
    pub fn refresh_preserving(&mut self, selected: Option<usize>) -> (Vec<String>, Option<usize>) {
        QUEUED.store(false, SeqCst);
        let mut rows: Vec<Entry> = vec![];
        unsafe {
            EnumWindows(Some(collect), (&mut rows as *mut Vec<Entry>) as _);
        }
        self.replace_rows(rows, selected)
    }
    fn replace_rows(
        &mut self,
        mut rows: Vec<Entry>,
        selected: Option<usize>,
    ) -> (Vec<String>, Option<usize>) {
        // EnumWindows follows z-order; equal labels must not shuffle as focus changes.
        rows.sort_by_cached_key(|e| (self.category(&e.image), e.title.to_lowercase(), e.hwnd));
        let restored = selected
            .and_then(|i| self.rows.get(i))
            .and_then(|old| rows.iter().position(|e| old.same_window(e)));
        self.rows = rows;
        let labels = self
            .rows
            .iter()
            .map(|e| format!("{}    /    {}", self.category(&e.image), e.title))
            .collect();
        (labels, restored)
    }
    fn current(&self, i: usize) -> Result<&Entry, String> {
        self.rows
            .get(i)
            .filter(|e| entry(e.hwnd).is_some_and(|t| e.same_window(&t)))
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
    fn row(hwnd: usize, title: &str) -> Entry {
        Entry {
            hwnd: hwnd as HWND,
            pid: 7,
            started: 42,
            image: "editor.exe".into(),
            title: title.into(),
        }
    }
    #[test]
    fn selection_tracks_rename_and_stable_duplicate_titles() {
        let d = tempfile::tempdir().unwrap();
        let mut dock = Dock::open_with_appdata(d.path(), None).unwrap();
        dock.replace_rows(vec![row(2, "A"), row(1, "B")], None);
        let (labels, index) =
            dock.replace_rows(vec![row(2, "B"), row(1, "B"), row(3, "A")], Some(0));
        assert_eq!(index, Some(2));
        assert_eq!(labels[2], "Other    /    B");
        assert_eq!(
            dock.replace_rows(vec![row(1, "B"), row(2, "B")], index).1,
            Some(1)
        );
        assert_eq!(dock.replace_rows(vec![row(2, "B")], Some(99)).1, None);
        assert_eq!(dock.replace_rows(vec![], Some(0)).1, None);
    }
    #[test]
    fn never_reselect_replacements() {
        let d = tempfile::tempdir().unwrap();
        let mut dock = Dock::open_with_appdata(d.path(), None).unwrap();
        for replacement in [
            row(2, "A"),
            Entry {
                pid: 8,
                ..row(1, "A")
            },
            Entry {
                started: 43,
                ..row(1, "A")
            },
            Entry {
                image: "new.exe".into(),
                ..row(1, "A")
            },
        ] {
            dock.replace_rows(vec![row(1, "A")], None);
            assert_eq!(dock.replace_rows(vec![replacement], Some(0)).1, None);
        }
    }
    #[test]
    fn organizer_is_read_only_and_local_paths_win() {
        use std::fs;
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let source = root.join("UltraSuite/organizer.json");
        fs::create_dir(source.parent().unwrap()).unwrap();
        let fixture = r#"{"overrides":{"Chrome.EXE":"Custom"},"categories":{"Chat":["Signal","shared"],"Tools":["SignalRGB","shared",null,""]},"order":["Tools","Chat"]}"#;
        fs::write(&source, fixture).unwrap();
        let local = root.join("groups.json");
        let open = || Dock::open_with_appdata(root, Some(root)).unwrap();
        assert_eq!(open().category("a/chrome.exe"), "Custom");
        assert!(!local.exists());
        fs::write(&local, r#"{"a/chrome.exe":"Work"}"#).unwrap();
        let dock = open();
        assert_eq!(dock.category("a/chrome.exe"), "Work");
        assert_eq!(dock.category(r"signal\chrome.exe"), "Custom");
        assert_eq!(dock.category("signalrgb/app.exe"), "Tools");
        assert_eq!(dock.category("signal.exe"), "Chat");
        assert_eq!(dock.category("shared.exe"), "Tools");
        assert_eq!(dock.category("firefox.exe"), "Web");
        assert_eq!(fs::read_to_string(&source).unwrap(), fixture);
        fs::write(&source, "{").unwrap();
        assert_eq!(open().category("b/chrome.exe"), "Web");
        assert_eq!(fs::read_to_string(&source).unwrap(), "{");
    }
    #[test]
    fn exact_path_override() {
        let d = tempfile::tempdir().unwrap();
        let mut dock = Dock::open_with_appdata(d.path(), None).unwrap();
        dock.groups.insert("a/chrome.exe".into(), "Work".into());
        assert_eq!(dock.category("a/chrome.exe"), "Work");
        assert_eq!(dock.category("b/chrome.exe"), "Web");
        assert_eq!(dock.category("strange.exe"), "Other");
    }
    #[test]
    fn bad_input_cannot_change_windows() {
        let d = tempfile::tempdir().unwrap();
        let mut dock = Dock::open_with_appdata(d.path(), None).unwrap();
        assert!(dock.activate(0).is_err());
        assert!(dock.assign(0, "Test").is_err());
        assert!(!d.path().join("groups.json").exists());
    }
}
