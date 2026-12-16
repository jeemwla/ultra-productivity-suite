#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Ultra Suite desktop app.
//! - Ultra Dock ("taskbar" window): a taskbar organizer. It works on the apps you have OPEN.
//!   Apps in the keep list stay as normal taskbar buttons; every other open app's taskbar button is
//!   tucked away (ITaskbarList::DeleteTab) and grouped by category in a strip placed right after the
//!   last taskbar icon. Click a group to slide its apps open, click an app to switch to it.
//!   Every hidden button is restored when the organizer is turned off or the app quits.
//! - "alarm" / "sentinel" / "insights": app windows served by the bundled core.
//! CLI: --open hub|alarm|sentinel|insights  --background  --show-dock  --quit  --uninstall-survey  --event <kind>

use base64::Engine;
mod recovery;
mod wake;
mod dock_safety;
mod dock_diagnostics;
mod dock_app_menu;
mod dock_layout;
mod app_categories;
mod dock_centered_layout;
mod dock_settings;
mod dock_surface;
mod switcher_barrier;
mod icon_geometry;
mod taskbar_geometry;
mod launch;
mod edition;
mod dock_lease;
mod native_groups;
mod standalone;
use standalone::{App, TrayItem, CURRENT as APP};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const DEFAULT_ORG: &str = include_str!("../../config/organizer.json");
const COLLECTOR: &str = env!("ULTRASUITE_COLLECTOR_URL");

static SURFACES: Mutex<Vec<dock_surface::Surface>> = Mutex::new(Vec::new());
static PAIRED_PLANS: Mutex<Option<HashMap<isize,dock_layout::PairedPlan>>> = Mutex::new(None);
static LAYOUT_RESTORE_REQUESTED: AtomicBool = AtomicBool::new(false);
static ORGANIZER_READINESS: AtomicU32 = AtomicU32::new(0);
static ORGANIZER_FAST_STATUS: AtomicU32 = AtomicU32::new(0);
static WATCHDOG_STATUS: AtomicU32 = AtomicU32::new(0);
static COVERAGE_FAILURE: Mutex<Option<Value>> = Mutex::new(None);
static DIAGNOSTIC_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ICON_METRICS: Mutex<Option<HashMap<String,Value>>> = Mutex::new(None);
static FRONTEND_ERRORS: Mutex<Option<HashMap<String,String>>> = Mutex::new(None);
static HEALTH_CAPTURE: std::sync::OnceLock<dock_diagnostics::Capture> = std::sync::OnceLock::new();
// Context-only writer observations. Never consulted by taskbar decisions.
static RESTORE_WRITER_AT: [std::sync::atomic::AtomicU64;3] = [
    std::sync::atomic::AtomicU64::new(0),std::sync::atomic::AtomicU64::new(0),std::sync::atomic::AtomicU64::new(0)];
fn paired_for(taskbar: isize) -> Option<dock_layout::PairedPlan> {
    PAIRED_PLANS.lock().ok()?.as_ref()?.get(&taskbar).cloned()
}
fn generation_json(generation:u64)->Value {json!(generation.to_string())}
#[cfg(test)]
mod generation_transport_tests {
    use super::*;
    #[test]
    fn generation_transport_preserves_all_bits_through_javascript() {
        for generation in [0,9_007_199_254_740_993,11_731_673_731_704_996_325,u64::MAX] {
            let serialized=serde_json::to_string(&generation_json(generation)).unwrap();
            let client:Value=serde_json::from_str(&serialized).unwrap();
            assert_eq!(client.as_str().and_then(|s|s.parse::<u64>().ok()),Some(generation));
        }
    }
}
static DOCK_EVENTS: Mutex<std::collections::VecDeque<Value>> = Mutex::new(std::collections::VecDeque::new());
fn record_dock_event(event: &str) {
    if let Ok(mut events) = DOCK_EVENTS.lock() {
        if events.len() >= 32 { events.pop_front(); }
        let at = SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        #[cfg(windows)]
        let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize };
        #[cfg(not(windows))]
        let foreground = 0isize;
        events.push_back(json!({"at_ms":at,"elapsed_ms":START.get_or_init(Instant::now).elapsed().as_millis(),
            "foreground_hwnd":foreground,"event":event.chars().take(1024).collect::<String>()}));
    }
}
fn write_dock_diagnostics(app: &AppHandle) -> Result<(),String> {
    let snapshot = SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default();
    let surfaces = SURFACES.lock().map(|s| s.clone()).unwrap_or_default();
    let surfaces: Vec<_> = surfaces.iter().map(|s| {
        #[cfg(windows)]
        let native = unsafe {
            use windows::Win32::{Foundation::{HWND,RECT},UI::WindowsAndMessaging::GetWindowRect};
            let (mut r,mut bar)=(RECT::default(),RECT::default());
            let _=GetWindowRect(HWND(s.hwnd as _),&mut r);let _=GetWindowRect(HWND(s.taskbar as _),&mut bar);
            json!({"rect":[r.left,r.top,r.right,r.bottom],"taskbar_rect":[bar.left,bar.top,bar.right,bar.bottom],
                "present":strip_is_present(HWND(s.hwnd as _)),"inside":surface_inside_taskbar(s),"fresh":s.fresh(uptime_secs())})
        };
        #[cfg(not(windows))]
        let native=Value::Null;
        json!({
        "label":s.label,"hwnd":s.hwnd,"taskbar":s.taskbar,"shown":s.shown,"room_css":s.room,
        "parked":s.parked(uptime_millis()),
        "requested_width_css":s.width,"rendered":s.rendered,"rendered_at":s.rendered_at,
        "expected_generation":s.expected_generation,"rendered_generation":s.rendered_generation,"required":s.required,
        "native":native,"geometry":s.geometry,"layout":paired_for(s.taskbar).map(|p|plan_json(if s.label.ends_with("-left") {&p.left} else {&p.right})).unwrap_or_else(||strip_plan(&snapshot,s.room,s.geometry.as_ref().and_then(|g|g.button_width_css)))
    })}).collect();
    let windows: Vec<_> = snapshot.iter().map(|w| json!({"hwnd":w.hwnd,"exe":w.exe,"category":w.category,"active":w.active})).collect();
    let events = DOCK_EVENTS.lock().map(|s| s.clone()).unwrap_or_default();
    let icon_metrics = ICON_METRICS.lock().ok().and_then(|m|m.clone()).unwrap_or_default();
    let mut icons:Vec<_> = ICONS.lock().ok().and_then(|m|m.clone()).unwrap_or_default().into_iter().collect();
    icons.sort_by(|a,b|a.0.cmp(&b.0));
    let directory = appdata("dock_icon_diagnostics");
    let mut icon_files = vec![];
    if std::fs::create_dir_all(&directory).is_ok() {
        for (index,((exe,size),url)) in icons.iter().enumerate() {
            if let Some(data) = url.strip_prefix("data:image/png;base64,").and_then(|s|base64::engine::general_purpose::STANDARD.decode(s).ok()) {
                let path = directory.join(format!("icon-{index}.png"));
                if std::fs::write(&path,data).is_ok() { icon_files.push(json!({"exe":exe,"size":size,"path":path})); }
            }
        }
    }
    let barrier = switcher_barrier::metrics();
    #[cfg(windows)]
    let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize };
    #[cfg(not(windows))]
    let foreground = 0isize;
    #[cfg(windows)]
    let readiness=json!({"covered":all_taskbars_covered(),"native_taskbars":native_taskbars(),"guard":guard_running(),"uptime_ms":uptime_millis(),"organizer_mask":ORGANIZER_READINESS.load(Ordering::Acquire),"fast_status":ORGANIZER_FAST_STATUS.load(Ordering::Acquire),"watchdog_mask":WATCHDOG_STATUS.load(Ordering::Acquire)});
    #[cfg(not(windows))]
    let readiness=Value::Null;
    let value = json!({"version":env!("CARGO_PKG_VERSION"),"edition":profile().edition(),"at":now_secs(),"readiness":readiness,
        "organize":ORGANIZE.load(Ordering::Acquire),"healthy":HEALTHY.load(Ordering::Acquire),
        "restoring":RESTORATION_PENDING.load(Ordering::Acquire),"switcher_active":SWITCHER_ACTIVE.load(Ordering::Acquire),
        "switcher_visible":SWITCHER_VISIBLE.load(Ordering::Acquire),"foreground_hwnd":foreground,"surfaces":surfaces,"windows":windows,
        "diagnostic_epoch":DIAGNOSTIC_EPOCH.load(Ordering::Acquire),"icon_metrics":icon_metrics,"icon_files":icon_files,
        "frontend_errors":FRONTEND_ERRORS.lock().ok().and_then(|e|e.clone()).unwrap_or_default(),
        "coverage_failure":COVERAGE_FAILURE.lock().ok().and_then(|e|e.clone()),
        "health_capture":HEALTH_CAPTURE.get().map(dock_diagnostics::Capture::snapshot),
        "strip_raises":STRIP_RAISES.load(Ordering::Relaxed),
        "switcher_barrier":{"requested":barrier.requested,"acknowledged":barrier.acknowledged,"barriers":barrier.barriers,"timeouts":barrier.timeouts,"hidden":barrier.hidden,"installed":barrier.installed,"faulted":barrier.faulted,"recoveries":switcher_barrier::recoveries()},
        "webviews":app.webview_windows().values().map(|w|json!({"label":w.label(),"visible":w.is_visible().ok(),"focused":w.is_focused().ok(),
            "position":w.outer_position().ok().map(|p|vec![p.x,p.y]),"size":w.inner_size().ok().map(|s|vec![s.width,s.height])})).collect::<Vec<_>>(),"events":events});
    std::fs::write(appdata("dock_diagnostics.json"),serde_json::to_vec_pretty(&value).map_err(|e|e.to_string())?).map_err(|e|e.to_string())
}
static SWITCHER_ACTIVE: AtomicBool = AtomicBool::new(false);
static SWITCHER_VISIBLE: AtomicBool = AtomicBool::new(false);
// Latched independently of visibility so a complete short switcher session is never lost between samples.
static SWITCHER_RESTORE_REQUESTED: AtomicBool = AtomicBool::new(false);
/// The organizer parks between fast ticks; a switcher signal unparks it at once, so the
/// Tab barrier's restoration starts within microseconds instead of the next 20 ms tick.
static ORGANIZER_THREAD: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
fn wake_organizer() { if let Some(t) = ORGANIZER_THREAD.get() { t.unpark(); } }
/// Strip trackers park between idle passes; a width request wakes them so a folder's
/// window grows in the same frame its slide starts, instead of up to 80 ms later.
static TRACKER_THREADS: Mutex<Vec<std::thread::Thread>> = Mutex::new(Vec::new());
fn wake_trackers() { if let Ok(list) = TRACKER_THREADS.lock() { list.iter().for_each(|t| t.unpark()); } }
static SWITCHER_EVENTS_READY: AtomicBool = AtomicBool::new(false);
static STRIP_W: AtomicU32 = AtomicU32::new(60);
static STRIP_FITS: AtomicBool = AtomicBool::new(false);
static RENDER_OVERFLOW: AtomicBool = AtomicBool::new(false);
/// Measured free taskbar space for the strip, in CSS pixels (u32::MAX until the first measurement).
static AVAIL_CSS: AtomicU32 = AtomicU32::new(u32::MAX);
/// Space the folder plan may use: the measured space plus what hiding the pending native buttons will free.
static LAYOUT_CSS: AtomicU32 = AtomicU32::new(u32::MAX);
/// Collapsed strip width the page last measured (no folder open), in CSS pixels.
static STRIP_BASE_W: AtomicU32 = AtomicU32::new(0);
/// Every app the Dock may group, by category in display order, with those whose native button still shows
/// and how many are hidden now. The tracker plans the strip for all of them, not only the ones already listed.
#[derive(Default)]
struct Candidates { groups: Vec<(String, Vec<String>)>, pending: std::collections::HashSet<String>, hidden_apps: usize }
static CANDIDATES: Mutex<Option<Candidates>> = Mutex::new(None);
static UI_RENDERED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RENDERED_WINDOWS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
fn uptime_secs() -> u64 {
    uptime_millis() / 1000
}
fn uptime_millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
static STRIP_HIDDEN: AtomicBool = AtomicBool::new(false);
static ORGANIZE: AtomicBool = AtomicBool::new(true);
/// Cleared only by checked restoration. Off/yield must preserve access before changing the desired state.
static RESTORATION_PENDING: AtomicBool = AtomicBool::new(true);
static CORE: Mutex<Option<Child>> = Mutex::new(None);
static GUARD: Mutex<Option<Child>> = Mutex::new(None);
static ICONS: Mutex<Option<HashMap<(String,u32), String>>> = Mutex::new(None);
static SNAPSHOT: Mutex<Vec<WinInfo>> = Mutex::new(Vec::new());
static LAUNCHES: launch::Launches = launch::Launches::new();
static STARTUP_URL: std::sync::OnceLock<tauri::Url> = std::sync::OnceLock::new();

#[derive(Serialize, Clone, PartialEq)]
struct WinInfo { hwnd: isize, title: String, exe: String, name: String, category: String, active: bool }

#[cfg(windows)]
fn no_window(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000)
}

fn expand_env(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) { Ok(v) => out.push_str(&v), Err(_) => { out.push('%'); out.push_str(name); out.push('%'); } }
                rest = &after[end + 1..];
            }
            None => { out.push('%'); rest = after; }
        }
    }
    out.push_str(rest);
    out
}

fn appdata(sub: &str) -> PathBuf {
    let root = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    profile_appdata(edition::current().expect("validated edition"), &root, sub)
}

fn profile_appdata(profile: &edition::EditionProfile, root: &std::path::Path, sub: &str) -> PathBuf {
    profile.paths(root, root).roaming.join(sub)
}

/// This build's edition (Public, or Dev with the dev-edition feature). The contract is validated at compile time
/// by the edition tests and again at startup in main().
fn profile() -> &'static edition::EditionProfile { edition::current().expect("validated edition") }
/// "PC Sentinel" or "PC Sentinel (Dev)" and so on.
fn app_label(app: &str) -> &'static str { profile().app_name(app).unwrap_or("Ultra Suite") }
/// "Ultra Suite", or the standalone app's own product name (Ultra Dock, Code Red Alarm, PC Sentinel).
fn product_name() -> &'static str { if APP.is_standalone() { app_label(APP.key()) } else { profile().product_name() } }
/// The taskbar identity of one app window: UltraSuite.sentinel, or UltraSuite.Dev.sentinel in the Dev edition, so the
/// two editions show as separate taskbar buttons and pin separately. A standalone app's own window uses its bundle
/// identifier (com.ultrasuite.alarm and so on), so it never shares a taskbar button with the Suite.
fn aumid_for(name: &str) -> String {
    if let (Some(own), Some(id)) = (APP.identity_window(), APP.bundle_identifier()) { if own == name { return id.to_string(); } }
    format!("{}.{}", profile().aumid_prefix(), name)
}

/// Window and tray artwork. The Dev edition uses the monochrome set from make_icons.py --edition Dev; the tray uses
/// its dedicated small frame so the light rim stays visible at 16 to 32 pixels.
#[cfg(not(feature = "dev-edition"))]
mod art {
    pub const ALARM: &[u8] = include_bytes!("../icons/apps/alarm.png");
    pub const SENTINEL: &[u8] = include_bytes!("../icons/apps/sentinel.png");
    pub const INSIGHTS: &[u8] = include_bytes!("../icons/apps/insights.png");
    pub const DOCK: &[u8] = include_bytes!("../icons/apps/dock.png");
    pub const TRAY: &[u8] = include_bytes!("../icons/apps/dock.png");
}
#[cfg(feature = "dev-edition")]
mod art {
    pub const ALARM: &[u8] = include_bytes!("../icons/dev/apps/alarm.png");
    pub const SENTINEL: &[u8] = include_bytes!("../icons/dev/apps/sentinel.png");
    pub const INSIGHTS: &[u8] = include_bytes!("../icons/dev/apps/insights.png");
    pub const DOCK: &[u8] = include_bytes!("../icons/dev/apps/dock.png");
    pub const TRAY: &[u8] = include_bytes!("../icons/dev/apps/dock/32.png");
}

// ----------------------------------------------------------------------------- organizer config
struct OrgCfg { keep: Vec<String>, order: Vec<String>, cats: Vec<(String, Vec<String>)>, overrides: HashMap<String, String>, inline_window_list: bool,
    /// Off by default. On: each folder becomes one native taskbar button (native_groups.rs) instead of DeleteTab.
    native_folder_buttons: bool }
static ORG_CACHE: Mutex<Option<(SystemTime, std::sync::Arc<OrgCfg>)>> = Mutex::new(None);

fn org_path() -> PathBuf { appdata("organizer.json") }

fn org_config() -> std::sync::Arc<OrgCfg> {
    let p = org_path();
    if !p.exists() { if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(&p, DEFAULT_ORG); }
    let mt = std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    if let Ok(g) = ORG_CACHE.lock() { if let Some((t, c)) = g.as_ref() { if *t == mt { return c.clone(); } } }
    let v: Value = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::from_str(DEFAULT_ORG).expect("bundled organizer.json"));
    let strs = |x: &Value| x.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(|s| s.to_lowercase())).collect::<Vec<_>>()).unwrap_or_default();
    let order: Vec<String> = v["order"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut cats = vec![];
    if let Some(m) = v["categories"].as_object() { for (k, list) in m { cats.push((k.clone(), strs(list))); } }
    cats.sort_by_key(|(k, _)| order.iter().position(|o| o == k).unwrap_or(99));
    let overrides = v["overrides"].as_object().map(|m| m.iter().filter_map(|(k, x)| x.as_str().map(|s| (k.to_lowercase(), s.to_string()))).collect()).unwrap_or_default();
    let cfg = std::sync::Arc::new(OrgCfg { keep: strs(&v["keep"]), order, cats, overrides, inline_window_list: v["inline_window_list"].as_bool() == Some(true),
        native_folder_buttons: v["native_folder_buttons"].as_bool() == Some(true) });
    if let Ok(mut g) = ORG_CACHE.lock() { *g = Some((mt, cfg.clone())); }
    cfg
}

fn categorize(exe: &str, cfg: &OrgCfg) -> String {
    let lower = exe.to_lowercase();
    let file = lower.rsplit(['\\','/']).next().unwrap_or(&lower).to_string();
    if let Some(c) = cfg.overrides.get(&file) { return c.clone(); }
    if app_categories::game_install_path(exe) {
        if let Some((category,_))=cfg.cats.iter().find(|(name,_)|name.eq_ignore_ascii_case("Games")) {
            return category.clone();
        }
    }
    // the most specific (longest) matching keyword wins: "signalrgb" beats "signal"
    let mut best: Option<(&String, usize)> = None;
    for (cat, keys) in &cfg.cats {
        for k in keys { if lower.contains(k.as_str()) && best.map(|b| k.len() > b.1).unwrap_or(true) { best = Some((cat, k.len())); } }
    }
    best.map(|b| b.0.clone()).unwrap_or_else(|| "Other".into())
}

fn is_kept(exe: &str, cfg: &OrgCfg) -> bool {
    let lower = exe.to_lowercase();
    cfg.keep.iter().any(|k| lower.ends_with(k.as_str()) || lower.contains(k.as_str()))
}

#[cfg(test)]
mod category_contract_tests {
    use super::*;
    fn config() -> OrgCfg {
        OrgCfg { keep:vec![],order:vec![],cats:vec![
            ("Games".into(),vec!["steam".into()]),
            ("Chat".into(),vec!["discord".into()]),
        ],overrides:Default::default(),inline_window_list:false,native_folder_buttons:false }
    }
    #[test]
    fn platform_roots_cover_unlisted_games_before_weak_keywords() {
        let cfg=config();
        for exe in [r"D:\Epic Games\Unlisted Galaxy\discordquest.exe", "D:/XboxGames/Unknown Planet/planet.exe"] {
            assert_eq!(categorize(exe,&cfg),"Games");
        }
    }
    #[test]
    fn explicit_overrides_win_for_both_path_separators() {
        let mut cfg=config();cfg.overrides.insert("discordquest.exe".into(),"Custom".into());
        for exe in [r"D:\Epic Games\Unknown\DiscordQuest.exe","D:/Epic Games/Unknown/DiscordQuest.exe"] {
            assert_eq!(categorize(exe,&cfg),"Custom");
        }
    }
    #[test]
    fn absent_games_category_and_unknown_apps_preserve_fallback() {
        let mut cfg=config();cfg.cats.retain(|(name,_)|name!="Games");
        assert_eq!(categorize("D:/XboxGames/Unknown/planet.exe",&cfg),"Other");
        assert_eq!(categorize(r"C:\Apps\Discord\discord.exe",&cfg),"Chat");
        assert_eq!(categorize(r"C:\Apps\Unlisted\app.exe",&cfg),"Other");
    }
}

// ----------------------------------------------------------------------------- taskbar pins
/// Apps pinned to the taskbar stay normal taskbar buttons. Tucking a pinned app's button away leaves the pin
/// without its "running" underline and puts a second copy of the app in a folder, so pins always win.
/// Two sources: shortcut files (normal programs) and the Taskband "Favorites" value (Store/MSIX apps such as
/// Claude, which only appear there as a package family name and install folder).
#[derive(Default, Debug, PartialEq)]
struct Pins { exes: Vec<String>, dirs: Vec<String>, pkgs: Vec<(String, String)> }
static PINS: Mutex<Option<(Instant, std::sync::Arc<Pins>)>> = Mutex::new(None);

/// Printable UTF-16 runs of at least 6 characters, tried at both byte alignments.
fn utf16_strings(bytes: &[u8]) -> Vec<String> {
    let mut out = vec![];
    for start in 0..2 {
        let mut cur = String::new();
        for ch in bytes[start.min(bytes.len())..].chunks_exact(2) {
            let c = u16::from_le_bytes([ch[0], ch[1]]);
            if (0x20..0x7f).contains(&c) { cur.push(c as u8 as char); }
            else { if cur.len() >= 6 { out.push(std::mem::take(&mut cur)); } cur.clear(); }
        }
        if cur.len() >= 6 { out.push(cur); }
    }
    out
}

/// Sort the strings found in the Favorites value into exe paths, install folders and package family names.
fn pins_from_strings(strings: &[String], pins: &mut Pins) {
    for s in strings {
        let s = s.trim().to_lowercase();
        let b = s.as_bytes();
        if b.len() > 3 && b[1] == b':' && b[2] == b'\\' {
            if s.ends_with(".exe") { pins.exes.push(s.clone()); }
            else if s.contains("\\windowsapps\\") { pins.dirs.push(format!("{}\\", s.trim_end_matches('\\'))); }
            continue;
        }
        // "claude_pzs8sxrjxfjjc", "claude_5.1231.2.0_x64__pzs8sxrjxfjjc" or "claude_pzs8sxrjxfjjc!claude"
        let id = s.split('!').next().unwrap_or("");
        if let Some((head, publisher)) = id.rsplit_once('_') {
            let name = head.split('_').next().unwrap_or("");
            if publisher.len() == 13 && publisher.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && !name.is_empty() && !name.contains(' ') {
                let p = (name.to_string(), publisher.to_string());
                if !pins.pkgs.contains(&p) { pins.pkgs.push(p); }
            }
        }
    }
}

/// A shortcut's folder counts too (Discord's pin points at Update.exe, its window comes from app-x\Discord.exe),
/// except broad system folders, which would sweep in unrelated programs.
fn add_pin_target(target: &str, pins: &mut Pins) {
    let t = target.trim().to_lowercase();
    if !t.ends_with(".exe") { return; }
    pins.exes.push(t.clone());
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "c:\\windows".into()).to_lowercase();
    if let Some((dir, _)) = t.rsplit_once('\\') {
        if !dir.starts_with(&windir) && dir.matches('\\').count() >= 2 { pins.dirs.push(format!("{dir}\\")); }
    }
}

#[cfg(windows)]
fn read_pins() -> Pins {
    use windows::core::{w, Interface, HSTRING};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let mut pins = Pins::default();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.extension().map(|x| x.eq_ignore_ascii_case("lnk")) != Some(true) { continue; }
            unsafe {
                let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { continue };
                let Ok(pf) = link.cast::<IPersistFile>() else { continue };
                if pf.Load(&HSTRING::from(path.as_os_str()), STGM_READ).is_err() { continue; }
                let mut buf = [0u16; 1024];
                if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_ok() {
                    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    add_pin_target(&String::from_utf16_lossy(&buf[..n]), &mut pins);
                }
            }
        }
    }
    unsafe {
        let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
        let mut size = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, key, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut size)).is_ok() && size > 0 {
            let mut data = vec![0u8; size as usize];
            if RegGetValueW(HKEY_CURRENT_USER, key, w!("Favorites"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr() as *mut _), Some(&mut size)).is_ok() {
                data.truncate(size as usize);
                pins_from_strings(&utf16_strings(&data), &mut pins);
            }
        }
    }
    pins
}

#[cfg(windows)]
fn pinned_apps() -> std::sync::Arc<Pins> {
    if let Ok(g) = PINS.lock() { if let Some((t, p)) = g.as_ref() { if t.elapsed() < Duration::from_secs(10) { return p.clone(); } } }
    let p = std::sync::Arc::new(read_pins());
    if let Ok(mut g) = PINS.lock() { *g = Some((Instant::now(), p.clone())); }
    p
}

fn is_pinned(exe: &str, pins: &Pins) -> bool {
    let lower = exe.to_lowercase();
    pins.exes.iter().any(|e| *e == lower)
        || pins.dirs.iter().any(|d| lower.starts_with(d.as_str()))
        || pins.pkgs.iter().any(|(name, publisher)| lower.contains(&format!("\\windowsapps\\{name}_")) && lower.contains(&format!("__{publisher}\\")))
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> { s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect() }

    #[test]
    fn store_app_pin_matches_its_window() {
        // what the owner's Taskband Favorites value holds for Claude, wrapped in binary noise
        let mut blob = vec![0x14, 0x00, 0x1f, 0x80];
        for s in ["Claude_pzs8sxrjxfjjc", "\u{1}", r"C:\Program Files\WindowsApps\Claude_5.1231.2.0_x64__pzs8sxrjxfjjc", "\u{2}", r"Assets\Square150x150Logo.png"] {
            blob.extend(utf16(s));
        }
        let mut pins = Pins::default();
        pins_from_strings(&utf16_strings(&blob), &mut pins);
        assert!(pins.pkgs.contains(&("claude".into(), "pzs8sxrjxfjjc".into())));
        assert!(is_pinned(r"C:\Program Files\WindowsApps\Claude_5.1231.2.0_x64__pzs8sxrjxfjjc\app\claude.exe", &pins));
        // an updated Claude lives in a new versioned folder and still matches by package name
        assert!(is_pinned(r"C:\Program Files\WindowsApps\Claude_5.2000.0.0_x64__pzs8sxrjxfjjc\app\claude.exe", &pins));
        assert!(!is_pinned(r"C:\Users\x\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\claude-code\claude.exe", &pins));
        assert!(!is_pinned(r"C:\Program Files\WindowsApps\Spotify_1.2.3.0_x64__zpdnekdrzrea0\Spotify.exe", &pins));
    }

    #[test]
    fn shortcut_pin_covers_its_folder_but_not_windows() {
        let mut pins = Pins::default();
        add_pin_target(r"C:\Users\x\AppData\Local\DiscordPTB\Update.exe", &mut pins);
        add_pin_target(r"C:\Windows\System32\cmd.exe", &mut pins);
        assert!(is_pinned(r"C:\Users\x\AppData\Local\DiscordPTB\app-1.0.1\DiscordPTB.exe", &pins));
        assert!(is_pinned(r"C:\Windows\System32\cmd.exe", &pins));
        assert!(!is_pinned(r"C:\Windows\System32\notepad.exe", &pins), "a system-folder pin must not sweep in its neighbours");
        assert!(!is_pinned(r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe", &pins));
    }
}

fn pretty_name(exe: &str) -> String {
    let stem = exe.rsplit('\\').next().unwrap_or(exe).trim_end_matches(".exe").trim_end_matches(".EXE");
    let mut c = stem.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => stem.to_string() }
}

// ----------------------------------------------------------------------------- windows of other apps
fn taskbar_groupable_process(exe: &str) -> bool {
    let lower = exe.replace('/',"\\").to_ascii_lowercase();
    const SKIP: [&str;17] = ["\\textinputhost.exe", "\\shellexperiencehost.exe", "\\searchhost.exe", "\\startmenuexperiencehost.exe",
        "\\lockapp.exe", "\\applicationframehost.exe", "\\systemsettings.exe", "\\ultrasuite-core.exe", "\\shellhost.exe",
        "\\widgets.exe", "\\crossdeviceresume.exe", "\\ultrasuite-dev-core.exe", "\\ultra suite.exe", "\\ultra suite dev.exe",
        "\\ultra dock.exe", "\\code red alarm.exe", "\\pc sentinel.exe"];
    !lower.is_empty() && !SKIP.iter().any(|name| lower.ends_with(name))
}
#[cfg(test)]
mod taskbar_family_tests {
    #[test]
    fn both_suite_editions_and_alarm_windows_keep_native_buttons() {
        for exe in ["Ultra Suite.exe","Ultra Suite Dev.exe","ultrasuite-core.exe","ultrasuite-dev-core.exe",
                    "Ultra Dock.exe","Code Red Alarm.exe","PC Sentinel.exe"] {
            assert!(!super::taskbar_groupable_process(&format!("C:\\Apps\\{exe}")));
        }
        assert!(super::taskbar_groupable_process("C:\\Apps\\Gemini.exe"));
    }
}
#[cfg(windows)]
fn enum_app_windows() -> Vec<(isize, String, String)> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<(isize, String, String)>);
        if !IsWindowVisible(h).as_bool() { return true.into(); }
        if let Ok(o) = GetWindow(h, GW_OWNER) { if !o.is_invalid() { return true.into(); } }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 { return true.into(); }
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 { return true.into(); }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() { return true.into(); }
        // InternalGetWindowText never sends a message, so a busy window (or our own main thread) can't stall us
        let mut buf = [0u16; 512];
        let len = InternalGetWindowText(h, &mut buf);
        if len <= 0 { return true.into(); }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        let mut exe = String::new();
        if let Ok(ph) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut pbuf = vec![0u16; 1024];
            let mut n = pbuf.len() as u32;
            if QueryFullProcessImageNameW(ph, PROCESS_NAME_WIN32, PWSTR(pbuf.as_mut_ptr()), &mut n).is_ok() {
                exe = String::from_utf16_lossy(&pbuf[..n as usize]);
            }
            let _ = CloseHandle(ph);
        }
        // Shell surfaces and either Suite edition must retain their own native identity and alarm access.
        if !taskbar_groupable_process(&exe) { return true.into(); }
        out.push((h.0 as isize, title, exe));
        true.into()
    }
    let mut v: Vec<(isize, String, String)> = vec![];
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}

#[cfg(windows)]
fn taskbar_list() -> Option<windows::Win32::UI::Shell::ITaskbarList> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    unsafe {
        let t: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
        t.HrInit().ok()?;
        Some(t)
    }
}

/// Put every taskbar button we tucked away back where it was.
#[cfg(windows)]
fn restore_all() {
    use windows::Win32::System::Com::*;
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    RESTORATION_PENDING.store(true, Ordering::Release);
    if let Err(e) = native_groups::release_all() { eprintln!("[dock] folder buttons are not fully restored: {e}"); }
    if let Some(t) = taskbar_list() {
        match recovery::restore_all(&t) {
            Ok(()) => { /* The organizer clears the recovery view after checking its own gate. */ }
            Err(e) => eprintln!("[dock] taskbar restoration remains pending: {e}"),
        }
    } else { eprintln!("[dock] taskbar restoration remains pending: taskbar interface unavailable"); }
}

#[cfg(windows)]
fn organizer_loop() {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let _ = ORGANIZER_THREAD.set(std::thread::current());
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    restore_from_last_run();
    let Some(tbl) = taskbar_list() else { return };
    let mut last_reapply = Instant::now();
    let mut last_guard_retry = Instant::now();
    let started = Instant::now();
    let mut burst = dock_layout::RehideBurst::default();
    let mut switcher = dock_surface::SwitcherPause::default();
    let mut was_paused = false;
    let mut hiding_stability = dock_surface::HidingStability::default();
    let mut hidden_now: std::collections::HashSet<isize> = Default::default();
    let mut listing = dock_safety::StripListing::default();
    // Optional native folder buttons (native_groups.rs): no DeleteTab, so nothing to restore for a switcher.
    let mut native_mode = false;
    let dock_exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    // Only one Dock (Public or Dev) may manage the taskbar: see dock_lease.rs. Without the lease nothing is hidden.
    let mut lease = dock_lease::Lease::open(dock_lease::LEASE_NAME);
    let mine = profile().edition();
    loop {
        let want = ORGANIZE.load(Ordering::Relaxed);
        let mut may_organize = false;
        if let Some(l) = lease.as_mut() {
            let step = dock_lease::decide(dock_lease::Inputs {
                want, held: l.held(),
                compatibility_blocked: dock_lease::other_strip_blocks(STRIP_HWND.load(Ordering::Relaxed)),
                other_requested_later: l.held() && dock_lease::requested_by_other(dock_lease::read_request(), mine, l.acquired_ms()),
                recovery_pending: l.gate.recovery_pending(), release_pending: l.gate.release_pending(),
            });
            match step {
                dock_lease::Step::Acquire => {
                    if l.try_take() { RESTORATION_PENDING.store(true, Ordering::Release); println!("[dock] this Dock now manages the taskbar"); }
                }
                dock_lease::Step::Recover => {
                    RESTORATION_PENDING.store(true, Ordering::Release);
                    let result = recovery::recover_previous(&tbl);
                    if result.is_ok() { RESTORATION_PENDING.store(false, Ordering::Release); }
                    l.gate.acknowledge(result);
                }
                dock_lease::Step::Organize => may_organize = true,
                dock_lease::Step::Yield => {
                    // the user turned the other edition's Dock on: turn this one off (remembered), give every button back
                    println!("[dock] another Ultra Dock was turned on: handing the taskbar over");
                    set_dock_enabled_local(false);
                    l.release_when_restored(|| {
                        // Combined folder buttons never hide a window, so their release cannot gate the lease.
                        if let Err(e) = native_groups::release_all() { eprintln!("[dock] folder buttons: {e}"); }
                        let result = recovery::restore_all(&tbl);
                        if result.is_ok() { switcher_barrier::acknowledge_restored(); RESTORATION_PENDING.store(false, Ordering::Release); }
                        result
                    });
                }
                dock_lease::Step::Release => {
                    RESTORATION_PENDING.store(true, Ordering::Release);
                    l.release_when_restored(|| {
                        // Combined folder buttons never hide a window, so their release cannot gate the lease.
                        if let Err(e) = native_groups::release_all() { eprintln!("[dock] folder buttons: {e}"); }
                        let result = recovery::restore_all(&tbl);
                        if result.is_ok() { switcher_barrier::acknowledge_restored(); RESTORATION_PENDING.store(false, Ordering::Release); }
                        result
                    });
                }
                dock_lease::Step::Wait => {}
            }
            dock_lease::publish(l.held(), ORGANIZE.load(Ordering::Relaxed));
        }
        // Between full passes, watch the foreground window: activating a window makes Windows put its hidden
        // taskbar button back, so hide it again right away (and for a short burst after) instead of 4 s later.
        for tick in 0..35 {
            std::thread::park_timeout(Duration::from_millis(20));
            // Reflow never discards the last representation of a hidden app.
            // The organizer is the sole owner of checked restore acknowledgements.
            if tick % 5 == 0 && switcher_barrier::metrics().hidden && !all_taskbars_covered() {
                LAYOUT_RESTORE_REQUESTED.store(true, Ordering::Release);
                RESTORE_WRITER_AT[0].store(uptime_millis()+1,Ordering::Relaxed);
            }
            if LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) {
                ORGANIZER_FAST_STATUS.store(1,Ordering::Relaxed);
                hiding_stability.allow(false, started.elapsed().as_millis() as u64);
                RESTORATION_PENDING.store(true, Ordering::Release);
                if recovery::restore_all(&tbl).is_ok() {
                    switcher_barrier::acknowledge_restored();
                    hidden_now.clear();
                    let prior_unknown = lease.as_ref().is_some_and(|l| l.held() && l.gate.recovery_pending());
                    RESTORATION_PENDING.store(prior_unknown, Ordering::Release);
                    LAYOUT_RESTORE_REQUESTED.store(false, Ordering::Release);
                }
                continue;
            }
            let session = switcher_barrier::session_token();
            let event_pending = SWITCHER_RESTORE_REQUESTED.swap(false, Ordering::AcqRel);
            let switching = dock_surface::switcher_requested(event_pending || session.pending(), SWITCHER_VISIBLE.load(Ordering::Acquire),
                switcher_barrier::task_view_session() && unsafe { foreground_is_shell_surface(GetForegroundWindow()) }, false);
            let (restore_for_switcher, paused) = switcher.update(switching, started.elapsed().as_millis() as u64);
            SWITCHER_ACTIVE.store(paused, Ordering::Release);
            if paused {
                was_paused = true;
                ORGANIZER_FAST_STATUS.store(2,Ordering::Relaxed);
                // The switcher pauses hiding without restarting the stability wait (owner bug 9).
                if restore_for_switcher {
                    record_dock_event("switcher-restore-requested");
                    RESTORATION_PENDING.store(true, Ordering::Release);
                    // Alt+Tab lists only windows that have a taskbar button. Give them back from
                    // memory first and release the keyboard barrier at once; the journaled restore
                    // below re-checks claims and persists (a repeated AddTab is harmless).
                    let (visible, fast_ms) = recovery::restore_visible_fast(&tbl);
                    if visible { switcher_barrier::acknowledge_restored(); }
                    record_dock_event(&format!("restore-visible:{fast_ms}ms:{visible}"));
                    let full = Instant::now();
                    if recovery::restore_all(&tbl).is_ok() {
                        switcher_barrier::acknowledge_restored();
                        let prior_unknown = lease.as_ref().is_some_and(|l| l.held() && l.gate.recovery_pending());
                        record_dock_event(&format!("restore-complete:{}ms", full.elapsed().as_millis())); RESTORATION_PENDING.store(prior_unknown, Ordering::Release);
                    }
                    else { record_dock_event("restore-failed"); }
                    hidden_now.clear();
                }
                continue;
            }
            if !switcher_barrier::finish_session_if(session) {
                ORGANIZER_FAST_STATUS.store(3,Ordering::Relaxed);
                continue;
            }
            // The switcher closed and its selection settled: regroup in this pass rather
            // than up to 700 ms later, so restored buttons are visible only briefly.
            if std::mem::take(&mut was_paused) { record_dock_event("switcher-ended"); break; }
            let fast_ready = !SWITCHER_ACTIVE.load(Ordering::Acquire)
                && !SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire) && !SWITCHER_VISIBLE.load(Ordering::Acquire)
                && !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) && !switcher_barrier::faulted()
                && grouping_allowed(may_organize, ORGANIZE.load(Ordering::Relaxed), HEALTHY.load(Ordering::Relaxed), RESTORATION_PENDING.load(Ordering::Acquire));
            if !fast_ready {
                let flags=[SWITCHER_ACTIVE.load(Ordering::Acquire),SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire),SWITCHER_VISIBLE.load(Ordering::Acquire),
                    LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire),switcher_barrier::faulted(),!may_organize,!ORGANIZE.load(Ordering::Acquire),!HEALTHY.load(Ordering::Acquire),RESTORATION_PENDING.load(Ordering::Acquire)];
                ORGANIZER_FAST_STATUS.store(4|(flags.iter().enumerate().fold(0,|mask,(i,b)|mask|if *b {1<<i}else{0})<<8),Ordering::Relaxed);
                hiding_stability.allow_unless_switching(false, switcher_session_open(), started.elapsed().as_millis() as u64);
                continue;
            }
            if !hiding_stability.active(started.elapsed().as_millis() as u64) { ORGANIZER_FAST_STATUS.store(5,Ordering::Relaxed); continue; }
            ORGANIZER_FAST_STATUS.store(6,Ordering::Relaxed);
            let fg = unsafe { GetForegroundWindow().0 as isize };
            if native_mode { continue; } // nothing is DeleteTab-hidden, so there is nothing to re-hide
            if let Some(h) = burst.tick(fg, started.elapsed().as_millis() as u64, |h| hidden_now.contains(&h)) {
                if switcher_barrier::begin_hide() && !SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire)
                    && !SWITCHER_ACTIVE.load(Ordering::Acquire) && !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) {
                    let _ = recovery::hide_window(h, true, &tbl);
                }
            }
        }
        let cfg = org_config();
        native_mode = native_groups::engaged(cfg.native_folder_buttons, may_organize, ORGANIZE.load(Ordering::Acquire));
        let mut native_wanted: HashMap<isize, String> = HashMap::new();
        let pins = pinned_apps();
        let wins = enum_app_windows();
        listing.retain(&wins.iter().map(|(h,_,_)| *h).collect());
        let fg = unsafe { GetForegroundWindow().0 as isize };
        // the watchdog says the dock is frozen or its strip isn't showing the folders: give every button back
        let guarded = guard_running();
        let ready = guarded && SWITCHER_EVENTS_READY.load(Ordering::Acquire) && !switcher_barrier::faulted()
            && !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) && all_taskbars_covered() && !SWITCHER_ACTIVE.load(Ordering::Acquire)
            && grouping_allowed(may_organize, ORGANIZE.load(Ordering::Relaxed), HEALTHY.load(Ordering::Relaxed), RESTORATION_PENDING.load(Ordering::Acquire));
        let on = hiding_stability.allow_unless_switching(ready, switcher_session_open(), started.elapsed().as_millis() as u64);
        let checks=[may_organize,guarded,SWITCHER_EVENTS_READY.load(Ordering::Acquire),all_taskbars_covered(),
            !SWITCHER_ACTIVE.load(Ordering::Acquire),HEALTHY.load(Ordering::Acquire),!RESTORATION_PENDING.load(Ordering::Acquire),
            !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire),!switcher_barrier::faulted(),ready,on];
        ORGANIZER_READINESS.store(checks.iter().enumerate().fold(0,|bits,(i,ok)|bits|if *ok {1<<i}else{0}),Ordering::Release);
        if !on {
            RESTORATION_PENDING.store(true, Ordering::Release);
            match recovery::restore_all(&tbl) {
                Ok(()) => {
                    switcher_barrier::acknowledge_restored();
                    let prior_unknown = lease.as_ref().is_some_and(|l| l.held() && l.gate.recovery_pending());
                    RESTORATION_PENDING.store(prior_unknown, Ordering::Release);
                }
                Err(_) => {
                    if let Some(l) = lease.as_mut().filter(|l| l.held()) { l.gate.require_recovery(); }
                }
            }
        }
        let rendered = SURFACES.lock().map(|s| dock_surface::acknowledged_at(&s, uptime_secs(), uptime_millis())).unwrap_or_default();
        let mut snap = vec![];
        let reapply = last_reapply.elapsed() > Duration::from_secs(4);
        let mut pending: std::collections::HashSet<String> = Default::default();
        let mut hidden_exes: std::collections::HashSet<String> = Default::default();
        let mut cands: Vec<(usize, String, String, String)> = vec![];
        let paused = SWITCHER_ACTIVE.load(Ordering::Acquire) || switcher_barrier::session_token().pending();
        let previously_offered: std::collections::HashSet<_> = SNAPSHOT.lock()
            .map(|s|s.iter().map(|w|w.hwnd).collect()).unwrap_or_default();
        hidden_now.clear();
        for (h, title, exe) in &wins {
            let kept = is_kept(exe, &cfg) || is_pinned(exe, &pins);
            // Only a window the strip has rendered may be hidden, so a render error cannot lose apps.
            if native_mode && !kept {
                let folder = categorize(exe, &cfg);
                let wanted = native_groups::folder_identity(profile().aumid_prefix(), &folder, &dock_exe, &system_root);
                if native_groups::apply(*h, &folder, &wanted) { native_wanted.insert(*h, folder); }
            }
            let hidden = !native_mode && on && !SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire)
                && !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) && !switcher_barrier::faulted()
                && !SWITCHER_VISIBLE.load(Ordering::Acquire) && !SWITCHER_ACTIVE.load(Ordering::Acquire)
                && ORGANIZE.load(Ordering::Relaxed) && !RESTORATION_PENDING.load(Ordering::Acquire)
                && !kept && rendered.contains(h) && switcher_barrier::begin_hide()
                && !SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire) && !SWITCHER_ACTIVE.load(Ordering::Acquire)
                && !LAYOUT_RESTORE_REQUESTED.load(Ordering::Acquire) && recovery::hide_window(*h, reapply, &tbl);
            if hidden { hidden_now.insert(*h); }
            else if on || native_mode { recovery::restore_window(*h, &tbl); }
            let presentation = presentation_allowed(may_organize,guarded,ORGANIZE.load(Ordering::Acquire),
                HEALTHY.load(Ordering::Acquire),RESTORATION_PENDING.load(Ordering::Acquire),
                SWITCHER_ACTIVE.load(Ordering::Acquire),switcher_barrier::faulted());
            // Native folder buttons are the folder: the strip never offers the same app a second time.
            let offered = !kept && !native_mode && if paused && !hidden {
                // Native switching restores buttons, not the user's grouping.
                // Keep the existing live partition until a normal pass resumes.
                previously_offered.contains(h)
            } else { listing.offer(*h, started.elapsed().as_millis() as u64,
                presentation, on && rendered.contains(h), hidden) };
            if !kept && !native_mode {
                let cat = categorize(exe, &cfg);
                if offered { cands.push((cfg.order.iter().position(|o| *o == cat).unwrap_or(98), pretty_name(exe), cat, exe.clone())); }
                if hidden { hidden_exes.insert(exe.clone()); } else { pending.insert(exe.clone()); }
            }
            // Brief preflight lets the UI acknowledge replacements before hiding. Failed hides
            // return to native-only with backoff, rather than retaining permanent duplicate icons.
            // Pending recovery below always retains access until checked restoration succeeds.
            if offered {
                snap.push(WinInfo { hwnd: *h, title: title.clone(), exe: exe.clone(), name: pretty_name(exe),
                                    category: categorize(exe, &cfg), active: *h == fg });
            }
        }
        if native_mode { native_groups::release_unwanted(&native_wanted); }
        else if native_groups::grouped_count() > 0 && native_groups::release_all().is_err() { eprintln!("[dock] folder buttons are not fully restored yet"); }
        let recovery_view = !ORGANIZE.load(Ordering::Acquire) || RESTORATION_PENDING.load(Ordering::Acquire);
        if recovery_view {
            let previous = SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default();
            let live: Vec<_> = wins.iter().map(|(h, title, exe)| WinInfo { hwnd: *h, title: title.clone(), exe: exe.clone(),
                name: pretty_name(exe), category: categorize(exe, &cfg), active: *h == fg }).collect();
            let pending = recovery::own_pending_windows().ok();
            snap = recovery_snapshot(&previous, &live, pending.as_deref());
        }
        cands.sort();
        let mut groups: Vec<(String, Vec<String>)> = vec![];
        if recovery_view {
            // Plan only remaining recovery entries. No layout reservation may authorize another hide.
            for w in &snap {
                match groups.iter_mut().find(|g| g.0 == w.category) {
                    Some(g) => if !g.1.contains(&w.exe) { g.1.push(w.exe.clone()); },
                    None => groups.push((w.category.clone(), vec![w.exe.clone()])),
                }
            }
        } else if ORGANIZE.load(Ordering::Relaxed) {
            for (_, _, cat, exe) in cands {
                match groups.iter_mut().find(|g| g.0 == cat) {
                    Some(g) => if !g.1.contains(&exe) { g.1.push(exe) },
                    None => groups.push((cat, vec![exe])),
                }
            }
        }
        let pending: std::collections::HashSet<String> = if recovery_view { Default::default() }
            else { pending.difference(&hidden_exes).cloned().collect() };
        if let Ok(mut c) = CANDIDATES.lock() { *c = Some(Candidates { groups, pending, hidden_apps: hidden_exes.len() }); }
        if !guarded && last_guard_retry.elapsed() > Duration::from_secs(10) {
            spawn_guard();
            last_guard_retry = Instant::now();
        }
        if reapply { recovery::prune_closed(); last_reapply = Instant::now(); }
        let order = &cfg.order;
        snap.sort_by(|a, b| (order.iter().position(|o| *o == a.category).unwrap_or(98), &a.name).cmp(&(order.iter().position(|o| *o == b.category).unwrap_or(98), &b.name)));
        if let Ok(mut s) = SNAPSHOT.lock() { *s = snap; }
    }
}

// ----------------------------------------------------------------------------- watchdog
/// Safety net: the organizer may only tuck buttons away while the dock can show them. Every 2 seconds this
/// pings the strip's window (its main thread) and checks that the strip page is still asking for the folder
/// list. The rule: buttons stay tucked away only while the strip is on screen and alive, or while the taskbar
/// itself is hidden (auto-hide, a full-screen game), when nobody can see taskbar buttons anyway. Otherwise the
/// organizer puts every button back on the normal taskbar until the dock recovers.
static UI_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static HEALTHY: AtomicBool = AtomicBool::new(false);  // nothing is tucked away until the strip is up
static STRIP_SHOWN: AtomicBool = AtomicBool::new(false);
static TB_VISIBLE: AtomicBool = AtomicBool::new(true);
static STRIP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn now_secs() -> u64 { SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

/// Pure decision, kept separate so it can be tested: is the dock fit to keep buttons tucked away?
#[cfg(test)]
fn dock_healthy(missed_pings: u32, strip_shown: bool, taskbar_visible: bool, secs_since_ui: u64) -> bool {
    let _ = taskbar_visible;
    missed_pings < 2 && strip_shown && secs_since_ui < 5
}

#[cfg(windows)]
fn strip_is_present(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindowVisible};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let mut rect = RECT::default();
        let mut cloaked = 0u32;
        let present = IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool()
            && DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok()
            && cloaked == 0 && GetWindowRect(hwnd, &mut rect).is_ok()
            && rect.right - rect.left > 8 && rect.bottom - rect.top > 20;
        if !present { return false; }
        let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() { return false; }
        let inside_w = (rect.right.min(monitor.rcMonitor.right) - rect.left.max(monitor.rcMonitor.left)).max(0) as i64;
        let inside_h = (rect.bottom.min(monitor.rcMonitor.bottom) - rect.top.max(monitor.rcMonitor.top)).max(0) as i64;
        inside_w * inside_h * 100 >= (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64 * 90
    }
}

#[cfg(windows)]
fn native_taskbars() -> Vec<isize> {
    use windows::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn scan(h: HWND, p: LPARAM) -> windows::core::BOOL {
        let mut cls = [0u16; 80];
        let n = GetClassNameW(h, &mut cls).max(0) as usize;
        if ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&cls[..n]).as_str()) {
            (*(p.0 as *mut Vec<isize>)).push(h.0 as isize);
        }
        true.into()
    }
    let mut bars: Vec<isize> = vec![];
    unsafe { if EnumWindows(Some(scan), LPARAM(&mut bars as *mut _ as isize)).is_err() { return vec![]; } }
    bars
}

/// The native switcher (Alt+Tab, Task View) is open or its restore is still pending.
fn switcher_session_open() -> bool {
    SWITCHER_ACTIVE.load(Ordering::Acquire) || SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire)
        || SWITCHER_VISIBLE.load(Ordering::Acquire) || switcher_barrier::session_token().pending()
}

#[cfg(windows)]
fn all_taskbars_covered() -> bool {
    all_taskbars_covered_with(None)
}
#[cfg(windows)]
fn all_taskbars_covered_with(mut capture: Option<&mut Value>) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
    let bars = native_taskbars();
    let Ok(surfaces) = SURFACES.lock().map(|s|s.clone()) else {
        if let Some(facts)=capture { *facts=json!({"evaluated":false,"reason":"surface_snapshot_unavailable"}); }
        return false
    };
    let expected:Vec<_> = bars.iter().map(|tb| {
        let pair = paired_for(*tb); (*tb,pair.as_ref().map(|p|p.generation).unwrap_or(0),pair.is_some())
    }).collect();
    if let Some(facts)=capture.as_deref_mut() {
        *facts=json!({"evaluated":true,"at_ms":uptime_millis(),"taskbars":bars,
            "required_total":surfaces.iter().filter(|s|s.required).count(),"visited":0,
            "topology_ok":false,"surfaces":[],"first_failed_surface":null});
    }
    if bars.is_empty() || !dock_surface::topology_matches(&surfaces,&expected) {
        if let Ok(mut failure)=COVERAGE_FAILURE.lock() {*failure=Some(json!({"at":uptime_millis(),"reason":"topology"}));} return false;
    }
    if let Some(facts)=capture.as_deref_mut(){facts["topology_ok"]=json!(true);}
    let now_ms=uptime_millis();
    surfaces.iter().filter(|s|s.required).all(|s| {
        let geometry_age;
        // A retracted auto-hide bar shows no native buttons, so its hidden strip covers it;
        // while the bar slides (and briefly after) the strip rides it part-way off screen
        // with the last measurement. Render acknowledgement and generation stay strict.
        let parked=s.in_grace(now_ms);
        let checks=[s.shown||parked,s.fresh(uptime_secs()),s.rendered_generation==s.expected_generation,
            {geometry_age=s.geometry.as_ref().and_then(|g|g.measured_at).map(|at|uptime_millis().saturating_sub(at));
                parked || geometry_age.is_some_and(|age|age<=dock_layout::PAIRED_GEOMETRY_MAX_AGE_MS)},
            parked || strip_is_present(HWND(s.hwnd as _)),parked || surface_inside_taskbar(s),
            parked || unsafe {MonitorFromWindow(HWND(s.hwnd as _),MONITOR_DEFAULTTONEAREST)==MonitorFromWindow(HWND(s.taskbar as _),MONITOR_DEFAULTTONEAREST)}];
        if let Some(facts)=capture.as_deref_mut() {
            let detail=json!({"label":s.label,"taskbar":s.taskbar,"hwnd":s.hwnd,"parked":parked,
                "checks":{"shown":checks[0],"fresh":checks[1],"generation_matches":checks[2],
                    "geometry_fresh":checks[3],"present":checks[4],"inside_taskbar":checks[5],"same_monitor":checks[6]},
                "geometry_age_ms":geometry_age,"rendered_at_s":s.rendered_at,
                "expected_generation":generation_json(s.expected_generation),"rendered_generation":generation_json(s.rendered_generation)});
            facts["visited"]=json!(facts["visited"].as_u64().unwrap_or(0)+1);
            facts["unvisited_required"]=json!(facts["required_total"].as_u64().unwrap_or(0).saturating_sub(facts["visited"].as_u64().unwrap_or(0)));
            facts["omitted_visited"]=json!(facts["visited"].as_u64().unwrap_or(0).saturating_sub(8));
            if let Some(list)=facts["surfaces"].as_array_mut(){if list.len()<8{list.push(detail.clone());}}
            if !checks.iter().all(|ok|*ok){facts["first_failed_surface"]=detail;}
        }
        if checks.iter().all(|ok|*ok) {true} else {
            if let Ok(mut failure)=COVERAGE_FAILURE.lock() {*failure=Some(json!({"at":uptime_millis(),"label":s.label,"checks":checks,
                "parked":parked,"geometry":s.geometry,"rendered_at":s.rendered_at,"expected":s.expected_generation,"rendered":s.rendered_generation}));} false
        }
    })
}
/// The watchdog's own strip window is hidden or part-way off screen only because its
/// auto-hide bar is retracted or sliding.
#[cfg(windows)]
fn surface_parked(hwnd: isize) -> bool {
    let now_ms=uptime_millis();
    SURFACES.lock().ok().is_some_and(|v|v.iter().any(|s|s.hwnd==hwnd && s.in_grace(now_ms)))
}
#[cfg(windows)]
fn surface_inside_taskbar(surface: &dock_surface::Surface) -> bool {
    use windows::Win32::{Foundation::{HWND,RECT},UI::WindowsAndMessaging::GetWindowRect};
    let (mut strip,mut bar) = (RECT::default(),RECT::default());
    unsafe { GetWindowRect(HWND(surface.hwnd as _),&mut strip).is_ok()
        && GetWindowRect(HWND(surface.taskbar as _),&mut bar).is_ok()
        && strip.left >= bar.left && strip.right <= bar.right && strip.top >= bar.top && strip.bottom <= bar.bottom }
}

#[cfg(windows)]
fn watchdog(app: tauri::AppHandle) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_NULL};
    let mut missed = 0u32;
    let mut was = true;
    let started = Instant::now();
    let heartbeat = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let queued = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let candidate=json!({"pid":std::process::id(),"edition":profile().edition(),
        "version":env!("CARGO_PKG_VERSION"),"debug":cfg!(debug_assertions),"exe":std::env::current_exe().ok(),
        "externally_supplied_sha256":std::env::var("ULTRASUITE_DIAG_CANDIDATE_SHA256").ok(),
        "started_unix_ms":SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()});
    if std::env::var("ULTRASUITE_DOCK_HEALTH_CAPTURE").ok().as_deref()==Some("1") {
        match dock_diagnostics::Capture::start(appdata("dock_health_transitions.jsonl"),candidate) {
            Ok(capture)=>{let _=HEALTH_CAPTURE.set(capture);},Err(error)=>eprintln!("[dock] health capture unavailable: {error}"),
        }
    }
    let mut diagnostic_previous=None;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        // A window-message failure is not proof that the application event loop is frozen.
        // Keep one outstanding callback so a real stall cannot grow an unbounded queue.
        if queued.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            let beat = heartbeat.clone();
            let pending = queued.clone();
            if app.run_on_main_thread(move || {
                beat.store(started.elapsed().as_millis() as u64, Ordering::Release);
                pending.store(false, Ordering::Release);
            }).is_err() {
                queued.store(false, Ordering::Release);
            }
        }
        let h = STRIP_HWND.load(Ordering::Relaxed);
        let answered = h == 0 || unsafe {
            let mut res = 0usize;
            SendMessageTimeoutW(HWND(h as _), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1500, Some(&mut res)).0 != 0
        };
        missed = if answered { 0 } else { missed + 1 };
        let seen = UI_RENDERED.load(Ordering::Relaxed);
        let since = if seen == 0 { u64::MAX } else { uptime_secs().saturating_sub(seen - 1) };
        let last_beat = heartbeat.load(Ordering::Acquire);
        let heartbeat_age = (started.elapsed().as_millis() as u64).saturating_sub(last_beat);
        let mut coverage=Value::Null;
        let visibility = dock_safety::Visibility {
            enabled: ORGANIZE.load(Ordering::Relaxed), guard_ready: guard_running(),
            main_responsive: watchdog_main_responsive(missed, (last_beat != 0).then_some(heartbeat_age)) && SWITCHER_EVENTS_READY.load(Ordering::Acquire),
            strip_visible: STRIP_SHOWN.load(Ordering::Relaxed) && (strip_is_present(HWND(h as _)) || surface_parked(h)),
            strip_fits: STRIP_FITS.load(Ordering::Relaxed) && !RENDER_OVERFLOW.load(Ordering::Relaxed),
            all_taskbars_covered: all_taskbars_covered_with(HEALTH_CAPTURE.get().is_some().then_some(&mut coverage)), rendered_age: since,
        };
        let checks=[visibility.enabled,visibility.guard_ready,visibility.main_responsive,visibility.strip_visible,
            visibility.strip_fits,visibility.all_taskbars_covered,visibility.rendered_age<5];
        let mask=checks.iter().enumerate().fold(0,|mask,(i,b)|mask|if *b {1<<i}else{0});
        WATCHDOG_STATUS.store(mask,Ordering::Release);
        let ok=visibility.may_hide();
        HEALTHY.store(ok, Ordering::Relaxed);
        if let Some(kind)=dock_diagnostics::transition(diagnostic_previous,ok) {
            if let Some(capture)=HEALTH_CAPTURE.get() {
                let at=uptime_millis();
                let writers:Vec<_>=["organizer_coverage","pair_reconcile","tracker_visibility"].iter().enumerate().map(|(i,name)|{
                    let value=RESTORE_WRITER_AT[i].load(Ordering::Relaxed);
                    json!({"origin":name,"observed_at_ms":if value==0{None}else{Some(value-1)},
                        "age_ms":if value==0{None}else{Some(at.saturating_sub(value-1))}})
                }).collect();
                let barrier=switcher_barrier::metrics();
                let wall=SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                let events=DOCK_EVENTS.try_lock().ok().map(|events|events.iter().rev().filter(|e|
                    e["at_ms"].as_u64().is_some_and(|time|time<=wall&&wall-time<=2000)).take(4).cloned().collect::<Vec<_>>());
                capture.emit(json!({"kind":kind,"at_ms":at,"watchdog_mask":mask,"checks":checks,
                    "failed_checks":dock_diagnostics::failed_checks(&checks),"coverage":coverage,
                    "missed_pings":missed,"heartbeat_age_ms":heartbeat_age,"rendered_age_s":since,
                    "context_observed_at_ms":uptime_millis(),"organizer_mask":ORGANIZER_READINESS.load(Ordering::Relaxed),
                    "organizer_fast":ORGANIZER_FAST_STATUS.load(Ordering::Relaxed),
                    "restore_pending":RESTORATION_PENDING.load(Ordering::Relaxed),
                    "restore_writer_observations_context_only":writers,"switcher_active":SWITCHER_ACTIVE.load(Ordering::Relaxed),
                    "switcher_visible":SWITCHER_VISIBLE.load(Ordering::Relaxed),"barrier_hidden":barrier.hidden,"barrier_timeouts":barrier.timeouts,
                    "wall_unix_ms":wall,"recent_dock_events_context_only":events,"input_coverage":"Dock events only; absence is not proof of no user input"}));
            }
        }
        diagnostic_previous=Some(ok);
        if missed == 1 || missed == 5 {
            watchdog_diagnostic(missed, heartbeat_age);
        }
        if watchdog_should_restart(missed, heartbeat_age) { restart_frozen_dock(); }
        if ok != was { println!("[watchdog] dock {}", if ok { "healthy again: organizing" } else { "visibility checks failed: native taskbar mode" }); was = ok; }
    }
}

/// Last resort when the main thread has not answered for about 10 seconds. By then the organizer has already
/// put every taskbar button back (two missed pings make the dock unhealthy). Start a fresh copy and leave; the
/// background services are a separate process and keep running, so alarms are unaffected. At most 3 restarts
/// in 10 minutes, so a dock that keeps freezing settles into "normal taskbar" instead of looping.
#[cfg(windows)]
fn restart_frozen_dock() {
    let log = appdata("dock_restarts.txt");
    let now = now_secs();
    let mut recent: Vec<u64> = std::fs::read_to_string(&log).unwrap_or_default().lines()
        .filter_map(|l| l.trim().parse().ok()).filter(|t| now.saturating_sub(*t) < 600).collect();
    if recent.len() >= 3 { return; }
    recent.push(now);
    let _ = std::fs::write(&log, recent.iter().map(|t| t.to_string()).collect::<Vec<_>>().join("\n"));
    let Ok(exe) = std::env::current_exe() else { return };
    println!("[watchdog] main thread frozen: restarting the dock");
    // the new copy waits for this one to be gone, so the single-instance check doesn't hand it back to us
    let mut cmd = Command::new(exe);
    cmd.args(["--background", "--restart-wait", &std::process::id().to_string()]);
    if cmd.spawn().is_ok() { std::process::exit(0); }
}

/// `--guard <pid>`: a tiny separate process that outlives the dock. When the dock exits for any reason (quit,
/// crash, killed from Task Manager), it restores that owner's versioned recovery journal. The
/// in-process watchdog covers a frozen dock; this covers a dead one. No window framework, just Win32.
#[cfg(windows)]
fn run_guard(owner: recovery::Owner) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Threading::{OpenEventW, OpenProcess, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE, PROCESS_SYNCHRONIZE};
    use windows::core::PCWSTR;
    unsafe {
        if recovery::process_owner(owner.pid) == Some(owner) {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, owner.pid) {
                let name = guard_event_name(owner);
                if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) {
                    let _ = SetEvent(event);
                    let _ = CloseHandle(event);
                }
                let result = WaitForSingleObject(h, INFINITE);
                let _ = CloseHandle(h);
                if result != WAIT_OBJECT_0 { return; }
            }
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Some(t) = taskbar_list() {
            for _ in 0..5 {
                recovery::recover_owner(owner, &t);
                std::thread::sleep(Duration::from_millis(500));
            }
            // A crashed Dock's combined folder buttons go back to each app's own button.
            let _ = native_groups::recover_previous();
        }
    }
}

#[cfg(windows)]
fn spawn_guard() {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    if guard_running() { return; }
    if let (Ok(exe), Some(owner)) = (std::env::current_exe(), recovery::process_owner(std::process::id())) {
        let name = guard_event_name(owner);
        let Ok(event) = (unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) }) else { return; };
        if let Ok(mut child) = Command::new(exe).args(["--guard", &owner.pid.to_string(), &owner.started.to_string()]).spawn() {
            let ready = unsafe { WaitForSingleObject(event, 2_000) } == WAIT_OBJECT_0;
            if ready {
                if let Ok(mut guard) = GUARD.lock() { *guard = Some(child); }
                else { let _ = child.kill(); let _ = child.wait(); }
            } else { let _ = child.kill(); let _ = child.wait(); }
        }
        unsafe { let _ = CloseHandle(event); }
    }
}

#[cfg(windows)]
fn guard_event_name(owner: recovery::Owner) -> Vec<u16> {
    format!("Local\\UltraSuite.DockGuard.{}.{}\0", owner.pid, owner.started).encode_utf16().collect()
}

#[cfg(windows)]
fn guard_running() -> bool {
    GUARD.lock().ok().and_then(|mut guard| guard.as_mut().map(|child| matches!(child.try_wait(), Ok(None)))).unwrap_or(false)
}

/// `--restart-wait <pid>`: wait (up to 15 s) for the frozen copy to exit before starting.
#[cfg(windows)]
fn wait_for_old_copy(args: &[String]) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let Some(pid) = args.iter().position(|a| a == "--restart-wait").and_then(|i| args.get(i + 1)).and_then(|p| p.parse::<u32>().ok()) else { return };
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 15_000);
            let _ = CloseHandle(h);
        }
    }
}

fn watchdog_should_restart(missed_window_pings: u32, main_heartbeat_age_ms: u64) -> bool {
    missed_window_pings >= 5 && main_heartbeat_age_ms >= 15_000
}
fn watchdog_main_responsive(missed_window_pings: u32, heartbeat_age_ms: Option<u64>) -> bool {
    // Either executed main-thread work or a successful window ping proves responsiveness.
    // Geometry, visibility, guard and render freshness remain independent requirements.
    missed_window_pings < 2 || heartbeat_age_ms.is_some_and(|age| age < 5_000)
}
#[cfg(windows)]
fn watchdog_diagnostic(missed: u32, heartbeat_age_ms: u64) {
    use std::io::Write;
    let path = appdata("dock_watchdog.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 65_536) { let _ = std::fs::write(&path, ""); }
    if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(log, "{} missed_strip_pings={} main_heartbeat_age_ms={}", now_secs(), missed, heartbeat_age_ms);
    }
}
#[cfg(test)]
mod watchdog_tests {
    use super::dock_healthy;
    #[test]
    fn fresh_executed_callbacks_prevent_false_main_thread_health_failures() {
        assert!(super::watchdog_main_responsive(50, Some(4)));
        assert!(!super::watchdog_main_responsive(5, Some(5_000)));
        assert!(!super::watchdog_main_responsive(5, None));
        assert!(super::watchdog_main_responsive(0, None));
        let missing_strip = super::dock_safety::Visibility {
            enabled: true, guard_ready: true, main_responsive: true,
            strip_visible: false, strip_fits: true, all_taskbars_covered: true, rendered_age: 0,
        };
        assert!(!missing_strip.may_hide(), "fresh callback never overrides a missing replacement");
        assert!(!super::dock_safety::Visibility { strip_visible: true, rendered_age: 5, ..missing_strip }.may_hide());
    }
    #[test]
    fn an_answering_main_thread_cannot_be_restarted_by_a_strip_ping_failure() {
        assert!(!super::watchdog_should_restart(50, 20));
        assert!(!super::watchdog_should_restart(5, 4_999));
        assert!(super::watchdog_should_restart(5, 15_000));
        assert!(!super::watchdog_should_restart(0, 15_000));
    }
    #[test]
    fn decides_when_buttons_must_come_back() {
        // (missed pings, strip shown, taskbar visible, seconds since the strip last refreshed)
        assert!(dock_healthy(0, true, true, 1));
        assert!(dock_healthy(1, true, true, 1), "one slow ping is tolerated");
        assert!(!dock_healthy(2, true, true, 1), "a frozen main thread gives the buttons back");
        assert!(!dock_healthy(0, true, true, 20), "a shown strip that stopped refreshing gives them back");
        assert!(!dock_healthy(0, false, true, 1), "taskbar on screen but no strip: the apps must not vanish");
        assert!(!dock_healthy(0, false, false, 600), "a hidden strip never authorizes hiding native buttons");
    }
}

/// Presentation does not depend on native-hiding health: apps remain accessible through brief health dips.
/// Native buttons may temporarily coexist while another surface loads or the Windows switcher is open.
fn strip_lists_windows(organize: bool, _all_taskbars_covered: bool) -> bool { organize }

fn grouping_allowed(lease_allows: bool, organize: bool, healthy: bool, restoring: bool) -> bool {
    lease_allows && organize && healthy && !restoring
}

/// Known pending intents select fresh live metadata. Unknown state preserves only previously offered live apps.
/// Never add unrelated windows during recovery, and never carry a closed/recycled entry into the next snapshot.
fn recovery_snapshot(previous: &[WinInfo], live: &[WinInfo], pending: Option<&[isize]>) -> Vec<WinInfo> {
    live.iter().filter(|w| match pending {
        Some(ids) => ids.contains(&w.hwnd),
        None => previous.iter().any(|old| old.hwnd == w.hwnd && old.exe == w.exe),
    }).cloned().collect()
}

fn offered_snapshot(snapshot: &[WinInfo], organize: bool, covered: bool, healthy: bool, restoring: bool, pending: Option<&[isize]>) -> Vec<WinInfo> {
    if restoring || !organize || !healthy {
        snapshot.iter().filter(|w| pending.is_none_or(|ids| ids.contains(&w.hwnd))).cloned().collect()
    } else if strip_lists_windows(organize, covered) { snapshot.to_vec() } else { vec![] }
}

fn presentation_allowed(lease:bool,guarded:bool,organize:bool,healthy:bool,restoring:bool,switching:bool,faulted:bool)->bool {
    lease && guarded && organize && healthy && !restoring && !switching && !faulted
}

fn strip_display_requested(hidden: bool, held: bool, restoring: bool) -> bool { held && (!hidden || restoring) }

const RECOVERY_NOTE: &str = "Taskbar restoration is pending. Remaining entries are kept in the Dock while it retries; some native buttons may already be visible.";

fn dock_fallback_reason(organize: bool, covered: bool, healthy: bool, restoring: bool) -> Option<&'static str> {
    if restoring { Some(RECOVERY_NOTE) }
    else if !organize { Some("Grouping is off; native taskbar buttons stay visible.") }
    else if !covered { Some("Waiting for the Dock strips on the connected screens.") }
    else if !healthy { Some("Native taskbar mode until the Dock is visible, fits, and finishes rendering.") }
    else { None }
}

#[cfg(test)]
mod strip_listing_tests {
    use super::*;
    fn app(hwnd: isize) -> WinInfo {
        WinInfo { hwnd, title: format!("Fake {hwnd}"), exe: format!("fake-{hwnd}.exe"), name: format!("Fake {hwnd}"), category: "Test".into(), active: false }
    }
    fn ids(windows: &[WinInfo]) -> Vec<isize> { windows.iter().map(|w| w.hwnd).collect() }
    #[cfg(windows)]
    #[test]
    fn an_externally_hidden_strip_is_not_a_completed_show_request() {
        use windows::Win32::{Foundation::HWND,UI::WindowsAndMessaging::*};
        use windows::core::w;
        struct OwnedWindow(HWND);
        impl Drop for OwnedWindow {fn drop(&mut self){unsafe{let _=DestroyWindow(self.0);}}}
        let window=OwnedWindow(unsafe{CreateWindowExW(WS_EX_TOOLWINDOW,w!("STATIC"),w!("Dock placement regression"),
            WS_POPUP,100,100,180,48,None,None,None,None).unwrap()});
        let position=dock_surface::Placement{x:100,y:100,width:180,height:48,fits:true,shelf:false};
        assert!(!strip_placement_applied(window.0,HWND::default(),&position),"matching bounds cannot authorize skipping a required show when the HWND is hidden");
    }

    /// Regression for apps and folders vanishing after a click on the taskbar: the click
    /// activates Shell_TrayWnd, Windows raises it over the older topmost strip, and the
    /// tracker skipped the unchanged placement, so the strip stayed hidden behind it.
    /// Uses only hidden test windows owned by this test; nothing is shown on screen.
    #[cfg(windows)]
    #[test]
    fn a_taskbar_raised_by_a_click_over_the_strip_is_not_a_completed_placement() {
        use windows::Win32::{Foundation::HWND,UI::WindowsAndMessaging::*};
        use windows::core::w;
        struct OwnedWindow(HWND);
        impl Drop for OwnedWindow {fn drop(&mut self){unsafe{let _=DestroyWindow(self.0);}}}
        let topmost=|title|OwnedWindow(unsafe{CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE,w!("STATIC"),title,
            WS_POPUP,-32000,-32000,180,48,None,None,None,None).unwrap()});
        let raise=|h:HWND|unsafe{SetWindowPos(h,Some(HWND_TOPMOST),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE).unwrap()};
        let taskbar=topmost(w!("Fake taskbar"));
        let strip=topmost(w!("Fake Dock strip"));
        raise(strip.0);
        assert!(!taskbar_covers_strip(strip.0,taskbar.0),"a freshly placed strip is above its taskbar");
        raise(taskbar.0); // what a click on the native taskbar does
        assert!(taskbar_covers_strip(strip.0,taskbar.0),"the tracker must see that the taskbar now covers the strip");
        raise(strip.0); // the tracker's placement, HWND_TOPMOST
        assert!(!taskbar_covers_strip(strip.0,taskbar.0),"re-raising the strip makes its apps and folders visible again");
    }

    /// Taskbar clicks, Start, tray flyouts and focus changes change none of the listing
    /// inputs, so hidden apps and their folders must stay listed through all of them.
    #[test]
    fn taskbar_clicks_start_tray_and_focus_changes_keep_every_hidden_app_listed() {
        let mut listing=dock_safety::StripListing::default();
        let mut snapshot=vec![app(1),app(2),app(3)];
        let events=["steady","taskbar click","Start open","Start closed","tray flyout","focus change","taskbar click"];
        for (step,event) in events.iter().enumerate() {
            let now=step as u64*700;
            assert!(!dock_surface::switcher_requested(false,false,false,*event=="Start open"),"{event}: Start alone never restores native buttons");
            let presentation=presentation_allowed(true,true,true,true,false,false,false);
            for w in &snapshot { assert!(listing.offer(w.hwnd,now,presentation,true,true),"{event}: hidden app {} stays listed",w.hwnd); }
            if *event=="focus change" { snapshot[1].active=true; }
            assert_eq!(ids(&offered_snapshot(&snapshot,true,true,true,false,None)),vec![1,2,3],"{event}");
        }
    }

    /// Explorer restarts create new taskbar windows and show every native button again.
    /// Until checked restoration finishes, still-hidden apps stay reachable; afterwards the
    /// strip lists nothing, so no app shows twice.
    #[test]
    fn an_explorer_restart_keeps_access_then_avoids_duplicates() {
        let old=dock_surface::Surface{required:true,rendered_at:Some(10),shown:true,..dock_surface::Surface::new(100,7,"taskbar".into())};
        assert!(dock_surface::topology_matches(std::slice::from_ref(&old),&[(100,0,false)]));
        assert!(!dock_surface::topology_matches(std::slice::from_ref(&old),&[(200,0,false)]),"a new Shell_TrayWnd is not covered by the old strip");
        let snapshot=vec![app(1),app(2)];
        assert_eq!(ids(&offered_snapshot(&snapshot,true,false,false,false,Some(&[1]))),vec![1],"an app not yet restored stays in the strip");
        assert!(offered_snapshot(&snapshot,true,false,false,false,Some(&[])).is_empty(),"restored apps leave the strip");
        let mut listing=dock_safety::StripListing::default();
        assert!(!listing.offer(1,0,presentation_allowed(true,true,true,false,false,false,false),false,false));
    }

    #[test]
    fn frontend_health_fallback_keeps_only_unrestored_apps_before_next_organizer_pass() {
        let stale=vec![app(1),app(2)];
        assert!(offered_snapshot(&stale,true,true,false,false,Some(&[])).is_empty());
        assert_eq!(ids(&offered_snapshot(&stale,true,true,false,false,Some(&[2]))),vec![2]);
        assert_eq!(ids(&offered_snapshot(&stale,true,true,true,false,Some(&[]))),vec![1,2]);
        assert_eq!(ids(&offered_snapshot(&stale,true,true,false,true,None)),vec![1,2],"unknown restoration preserves access");
    }

    #[test]
    fn successful_native_restoration_does_not_reoffer_duplicates_while_unhealthy() {
        let mut listing=dock_safety::StripListing::default();
        assert!(listing.offer(1,0,presentation_allowed(true,true,true,true,false,false,false),true,true));
        // Native restoration succeeded: no pending recovery, but watchdog still unhealthy.
        assert!(!listing.offer(1,700,presentation_allowed(true,true,true,false,false,false,false),false,false));
        // The menu-only surface recovers and acknowledges; ordinary preflight may resume.
        assert!(listing.offer(1,2800,presentation_allowed(true,true,true,true,false,false,false),false,false));
        assert!(listing.offer(1,4900,presentation_allowed(true,true,true,true,false,false,false),true,true));
    }

    #[test]
    fn a_waiting_edition_does_not_steal_the_active_dock() {
        assert!(!strip_display_requested(false, false, false), "a waiting edition cannot obstruct the active edition");
    }

    #[test]
    fn apps_are_listed_only_where_native_buttons_can_be_replaced() {
        assert!(strip_lists_windows(true, true));
        assert!(strip_lists_windows(true, false), "loading another monitor keeps existing Dock apps visible; global hiding is gated separately");
        assert!(!strip_lists_windows(false, true), "grouping off: native buttons only");
        assert!(!strip_lists_windows(false, false));
    }

    #[test]
    fn partial_restoration_keeps_only_pending_apps_accessible_through_off_and_yield_retries() {
        let original = vec![app(1), app(2), app(3)];
        let live = vec![app(1), app(2), app(3), app(4)];
        // Fake AddTab succeeded for 1, failed for 2, and 3 closed. Durable intent 2 remains.
        let remaining = [2];
        let snapshot = recovery_snapshot(&original, &live, Some(&remaining));
        assert_eq!(ids(&snapshot), vec![2]);
        for want in [false, true] {
            for covered in [false, true] {
                assert_eq!(ids(&offered_snapshot(&original, want, covered, true, true, Some(&remaining))), vec![2], "get_windows filters even before the organizer refreshes its snapshot");
                assert_eq!(ids(&offered_snapshot(&snapshot, want, covered, true, true, Some(&remaining))), vec![2]);
                assert!(strip_display_requested(true, true, true), "off/yield must not deliberately hide the pending strip");
                assert!(!grouping_allowed(true, want, true, true), "including burst re-hides after a quick re-enable");
                assert_eq!(dock_lease::decide(dock_lease::Inputs { want, held: true, release_pending: true, ..Default::default() }), dock_lease::Step::Release);
                assert_eq!(dock_fallback_reason(want, covered, true, true), Some(RECOVERY_NOTE));
            }
        }
    }

    #[test]
    fn failed_persistence_retains_access_until_durable_acknowledgement_without_rehiding() {
        let original = vec![app(1), app(2)];
        // AddTab may have succeeded, but failed persistence leaves both durable intents unacknowledged.
        let unacknowledged = [1, 2];
        let snapshot = recovery_snapshot(&original, &original, Some(&unacknowledged));
        assert_eq!(ids(&snapshot), vec![1, 2]);
        assert!(!grouping_allowed(true, true, true, true), "restored native buttons stay restored");
        assert_eq!(dock_fallback_reason(false, true, true, true), Some(RECOVERY_NOTE));
        // Fake persistence retry succeeds: get_windows must clear even a not-yet-refreshed snapshot.
        assert!(offered_snapshot(&snapshot, false, true, true, true, Some(&[])).is_empty());
        assert!(recovery_snapshot(&snapshot, &original, Some(&[])).is_empty());
        assert!(!strip_display_requested(true, false, false));
        assert!(!strip_display_requested(true, true, false));
        assert_eq!(dock_fallback_reason(false, true, true, false), Some("Grouping is off; native taskbar buttons stay visible."));
    }

    #[test]
    fn unknown_recovery_preserves_existing_live_access_without_adding_unrelated_apps() {
        let original = vec![app(1), app(2), app(3)];
        let mut recycled = app(2);
        recycled.exe = "different-process.exe".into();
        let live = vec![app(1), recycled, app(4)];
        let snapshot = recovery_snapshot(&original, &live, None);
        assert_eq!(ids(&snapshot), vec![1], "closed 3 and recycled 2 disappear, new 4 is never added");
        assert_eq!(ids(&offered_snapshot(&snapshot, false, false, true, true, None)), vec![1]);
        assert!(!grouping_allowed(true, true, true, true));
        assert_eq!(dock_fallback_reason(true, false, false, true), Some(RECOVERY_NOTE));
        assert!(strip_display_requested(true, true, true));
        assert!(!strip_display_requested(false, false, true), "recovery never bypasses the mutex");
        assert!(recovery_snapshot(&snapshot, &[], None).is_empty(), "unknown state cannot keep closed entries forever");
    }
}

#[tauri::command]
fn get_windows(window: WebviewWindow, frontend_error:Option<String>) -> Value {
    if let Ok(mut errors)=FRONTEND_ERRORS.lock() {
        let errors=errors.get_or_insert_with(HashMap::new);
        if let Some(error)=frontend_error.filter(|e|e.len()<=1024) {
            if errors.get(window.label())!=Some(&error) {record_dock_event(&format!("frontend:{}:{error}",window.label()));}
            errors.insert(window.label().to_string(),error);
        } else {errors.remove(window.label());}
    }
    UI_SEEN.store(now_secs(), Ordering::Relaxed);  // polling is diagnostic, not proof of rendering
    #[cfg(windows)]
    let covered = all_taskbars_covered();
    #[cfg(not(windows))]
    let covered = false;
    let organize = ORGANIZE.load(Ordering::Acquire);
    let restoring = RESTORATION_PENDING.load(Ordering::Acquire);
    let healthy = HEALTHY.load(Ordering::Acquire);
    #[cfg(windows)]
    let pending = if restoring || !organize || !healthy { recovery::own_pending_windows().ok() } else { None };
    #[cfg(not(windows))]
    let pending: Option<Vec<isize>> = None;
    let snapshot = SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default();
    let wins = offered_snapshot(&snapshot, organize, covered, healthy, restoring, pending.as_deref());
    let reason = dock_fallback_reason(organize, covered, HEALTHY.load(Ordering::Relaxed), restoring);
    let surface = SURFACES.lock().ok().and_then(|v| v.iter().find(|s| s.label == window.label()).cloned());
    let avail = surface.as_ref().map(|s| s.room).unwrap_or(AVAIL_CSS.load(Ordering::Relaxed));
    let left = window.label().ends_with("-left");
    let pair = surface.as_ref().and_then(|s|paired_for(s.taskbar));
    let centered = pair.is_some();
    let generation = pair.as_ref().map(|p|p.generation).unwrap_or(0);
    let mut layout = if let Some(pair) = pair.as_ref() {
        plan_json(if left {&pair.left} else {&pair.right})
    } else if left { plan_json(&dock_layout::Plan::default()) } else {
        strip_plan(&wins, avail, surface.as_ref().and_then(|s|s.geometry.as_ref()).and_then(|g|g.button_width_css)) };
    layout["show_menu"] = json!(!left);
    layout["inline_window_list"] = json!(org_config().inline_window_list);
    layout["native_folder_buttons"] = json!(org_config().native_folder_buttons);
    layout["side"] = json!(if left {"left"} else {"right"});
    layout["centered"] = json!(centered);
    layout["generation"] = generation_json(generation);
    layout["icon_size"] = json!(surface.as_ref().and_then(|s|s.geometry.as_ref()).and_then(|g|g.icon_size_css).unwrap_or(24.0));
    layout["button_width"] = json!(surface.as_ref().and_then(|s|s.geometry.as_ref()).and_then(|g|g.button_width_css).unwrap_or(44.0));
    layout["scale"] = json!(surface.as_ref().and_then(|s|s.geometry.as_ref()).map(|g|g.scale).unwrap_or(1.0));
    let shelf = surface.is_some_and(|s| s.shelf);
    let counts = CANDIDATES.lock().map(|v| v.as_ref().map(|c| (c.groups.iter().map(|g| g.1.len()).sum::<usize>(), c.pending.len(), c.hidden_apps)).unwrap_or_default()).unwrap_or_default();
    json!({ "organize": organize, "windows": wins, "order": org_config().order, "fallback_reason": reason, "diagnostic_epoch":DIAGNOSTIC_EPOCH.load(Ordering::Acquire),
            "layout": layout, "cap": dock_cap(), "shelf": shelf, "managed_apps": counts.0, "native_pending": counts.1, "grouped_apps": counts.2, "avail": if avail == u32::MAX { Value::Null } else { json!(avail) } })
}

/// Group the listed windows into the folders and apps the strip shows, sized to the taskbar's free space.
fn strip_plan(wins: &[WinInfo], available: u32, button_width_css: Option<f64>) -> Value {
    let mut groups: Vec<(String, Vec<String>)> = vec![];
    for w in wins {  // already sorted by category order, then name
        let pos = match groups.iter().position(|g| g.0 == w.category) { Some(p) => p, None => { groups.push((w.category.clone(), vec![])); groups.len() - 1 } };
        if !groups[pos].1.contains(&w.exe) { groups[pos].1.push(w.exe.clone()); }
    }
    let room = if available == u32::MAX { f64::INFINITY } else { available as f64 };
    let plan = dock_layout::plan_capped(&groups, dock_layout::nominal_room(room, button_width_css), dock_cap());
    plan_json(&plan)
}
fn plan_json(plan: &dock_layout::Plan) -> Value {
    json!({
        "items": plan.items.iter().map(|i| json!({ "key": i.key, "label": i.label, "folder": i.folder, "exes": i.exes })).collect::<Vec<_>>(),
        "width": plan.width, "compacted": plan.compacted, "over_six": plan.over_six, "left_out": plan.left_out,
    })
}

/// Bring another app's window forward. Runs on a throwaway thread and only uses calls that don't wait on the
/// target: a busy or frozen app (a launcher, a game, Docker) once blocked the main thread here forever, which
/// froze the whole dock while its taskbar buttons were tucked away.
#[tauri::command]
async fn activate(hwnd: isize) -> bool {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || activate_now(hwnd)).await.unwrap_or(false);
    #[cfg(not(windows))]
    false
}

/// Left click on a Dock app button, as on the native taskbar: bring the app's most recent
/// window up, or minimize it when it is already in front.
#[tauri::command]
async fn app_button_click(hwnd: isize) -> bool {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GetForegroundWindow, ShowWindowAsync, SW_MINIMIZE}};
        let listed: Vec<isize> = app_menu_snapshot().iter().map(|w| w.hwnd).collect();
        let foreground = unsafe { GetForegroundWindow().0 as isize };
        match dock_app_menu::button_click(hwnd, foreground, &listed) {
            dock_app_menu::ButtonClick::Activate => activate_now(hwnd),
            dock_app_menu::ButtonClick::Minimize => {
                record_dock_event(&format!("minimize:{hwnd}"));
                unsafe { ShowWindowAsync(HWND(hwnd as _), SW_MINIMIZE).as_bool() }
            }
            dock_app_menu::ButtonClick::Ignore => false,
        }
    }).await.unwrap_or(false);
    #[cfg(not(windows))]
    { let _ = hwnd; false }
}

#[tauri::command]
fn set_organize(on: bool) {
    if !on { RESTORATION_PENDING.store(true, Ordering::Release); }
    ORGANIZE.store(on, Ordering::Release);
}

// ----------------------------------------------------------------------------- icons
#[cfg(windows)]
struct IconApartment(bool);
#[cfg(windows)]
impl IconApartment {
    fn enter() -> Self { Self(unsafe { windows::Win32::System::Com::CoInitializeEx(None,windows::Win32::System::Com::COINIT_APARTMENTTHREADED).is_ok() }) }
}
#[cfg(windows)]
impl Drop for IconApartment {
    fn drop(&mut self) { if self.0 { unsafe { windows::Win32::System::Com::CoUninitialize(); } } }
}
#[cfg(windows)]
fn icon_png(target: &str, size: i32) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let _apartment = IconApartment::enter();
        let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbm = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let mut bmp = BITMAP::default();
        GetObjectW(hbm.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as *mut _));
        let (w, h) = (bmp.bmWidth, bmp.bmHeight.abs());
        if w <= 0 || h <= 0 || i64::from(w)*i64::from(h) > 4_194_304 { let _ = DeleteObject(hbm.into()); return None; }
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w; bi.bmiHeader.biHeight = -h; bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32; bi.bmiHeader.biCompression = BI_RGB.0;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let hdc = GetDC(None);
        GetDIBits(hdc, hbm, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, hdc);
        let _ = DeleteObject(hbm.into());
        for px in buf.chunks_mut(4) {
            let (b, g, r, a) = (px[0] as u32, px[1] as u32, px[2] as u32, px[3] as u32);
            let un = |c: u32| if a > 0 { ((c * 255 + a / 2) / a).min(255) as u8 } else { 0 };
            px[0] = un(r); px[1] = un(g); px[2] = un(b); px[3] = a as u8;
        }
        encode_icon_rgba(w as u32,h as u32,&buf)
    }
}

/// Icon from a window handle (WM_GETICON / class icon), for programs whose file has no usable icon.
#[cfg(windows)]
fn window_icon_png(hwnd: isize) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let h = HWND(hwnd as _);
        let mut res: usize = 0;
        let _ = SendMessageTimeoutW(h, WM_GETICON, WPARAM(ICON_BIG as usize), LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut res));
        let mut hicon = HICON(res as _);
        if hicon.is_invalid() { hicon = HICON(GetClassLongPtrW(h, GCLP_HICON) as _); }
        if hicon.is_invalid() { return None; }
        let size = 48i32;
        let hdc = GetDC(None);
        let mem = CreateCompatibleDC(Some(hdc));
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = size; bi.bmiHeader.biHeight = -size; bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32; bi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = match CreateDIBSection(Some(mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(_) => { let _ = DeleteDC(mem); ReleaseDC(None,hdc); return None; }
        };
        if bits.is_null() { let _ = DeleteObject(dib.into()); let _ = DeleteDC(mem); ReleaseDC(None,hdc); return None; }
        std::ptr::write_bytes(bits.cast::<u8>(),0,(size*size*4) as usize);
        let old = SelectObject(mem, dib.into());
        let drawn = DrawIconEx(mem, 0, 0, hicon, size, size, 0, None, DI_NORMAL).is_ok();
        let buf = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize).to_vec();
        let any_alpha = buf.chunks(4).any(|p|p[3] != 0);
        let alpha_mask = if !any_alpha {
            // Legacy HICONs encode transparency in their AND mask, including opaque black pixels.
            std::ptr::write_bytes(bits.cast::<u8>(),255,(size*size*4) as usize);
            if DrawIconEx(mem,0,0,hicon,size,size,0,None,DI_MASK).is_ok() {
                Some(std::slice::from_raw_parts(bits as *const u8,(size*size*4) as usize)
                    .chunks(4).map(|pixel|if pixel[0]<128 {255u8} else {0u8}).collect::<Vec<_>>())
            } else {None}
        } else {None};
        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, hdc);
        if !drawn || (!any_alpha && alpha_mask.is_none()) { return None; }
        let mut rgba = buf;
        for (index,px) in rgba.chunks_mut(4).enumerate() {
            px.swap(0,2);
            if let Some(mask) = alpha_mask.as_ref() {px[3]=mask[index];}
            else if px[3]>0 {let alpha=u32::from(px[3]);for channel in &mut px[..3] {*channel=((u32::from(*channel)*255+alpha/2)/alpha).min(255) as u8;}}
        }
        encode_icon_rgba(size as u32,size as u32,&rgba)
    }
}
fn encode_icon_rgba(width: u32,height: u32,rgba: &[u8]) -> Option<Vec<u8>> {
    let canvas = icon_geometry::normalize(width,height,rgba)?;
    let mut out = vec![];
    {
        let mut encoder = png::Encoder::new(&mut out,canvas.edge,canvas.edge);
        encoder.set_color(png::ColorType::Rgba); encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(&canvas.rgba).ok()?;
    }
    Some(out)
}

/// Microsoft Store (MSIX) apps keep their icon in the app package, not in the program file, so the file gives
/// a blank. Their identity (e.g. "OpenAI.Codex_2p2nqsd0c76g0!App") points at the Start menu entry, which has it.
#[cfg(windows)]
fn package_aumid(hwnd: isize) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd as _), Some(&mut pid));
        let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let r = GetApplicationUserModelId(ph, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(ph);
        if r.0 != 0 { return None; }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        if n == 0 { None } else { Some(String::from_utf16_lossy(&buf[..n])) }
    }
}

#[tauri::command]
async fn get_icon(target: String, hwnd: Option<isize>, size: Option<u32>) -> Option<String> {
    let size = size.unwrap_or(64).clamp(32,256).next_power_of_two();
    let key = (target.clone(),size);
    if let Some(c) = ICONS.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.get(&key).cloned())) { return Some(c); }
    let t = target.clone();
    #[cfg(windows)]
    let png = tauri::async_runtime::spawn_blocking(move || {
        let _apartment = IconApartment::enter();
        let store_app = t.to_lowercase().contains("\\windowsapps\\");
        let from_package = || hwnd.and_then(package_aumid).and_then(|id| icon_png(&format!("shell:AppsFolder\\{id}"), size as i32));
        (if store_app { from_package() } else { None })
            .or_else(|| icon_png(&expand_env(&t), size as i32))
            .or_else(|| hwnd.and_then(window_icon_png))
    }).await.ok().flatten()?;
    #[cfg(not(windows))]
    let png: Vec<u8> = { let _ = t; return None; };
    let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
    if let Ok(mut m) = ICONS.lock() { m.get_or_insert_with(HashMap::new).insert(key, url.clone()); }
    Some(url)
}

#[tauri::command]
fn set_strip_width(window: WebviewWindow, width: f64, rendered: Option<Vec<isize>>, base: Option<f64>, height: Option<f64>, generation: Option<String>, diagnostics: Option<Value>) {
    if !width.is_finite() || width < 0.0 { return; }
    if let Some(metrics) = diagnostics.filter(|d|d["epoch"].as_u64() == Some(DIAGNOSTIC_EPOCH.load(Ordering::Acquire))
        && d["icons"].as_array().is_some_and(|icons|icons.len() <= 128) && d.to_string().len() <= 32_768) {
        if let Ok(mut values) = ICON_METRICS.lock() { values.get_or_insert_with(HashMap::new).insert(window.label().to_string(),metrics); }
    }
    let generation=generation.as_deref().and_then(|s|s.parse::<u64>().ok());
    if let Ok(mut surfaces) = SURFACES.lock() {
        if let Some(s) = surfaces.iter_mut().find(|s| s.label == window.label()) {
            s.width = width.ceil().clamp(20.0, 1800.0) as u32;
            s.height = height.filter(|h| h.is_finite()).unwrap_or(48.0).ceil().clamp(48.0, 600.0) as u32;
            if let Some(ref ids) = rendered {
                if ids.len() <= 4096 && generation == Some(s.expected_generation) {
                    s.rendered = ids.iter().copied().collect(); s.rendered_at = Some(uptime_secs());
                    s.rendered_generation = generation.unwrap_or(0);
                }
            }
        }
    }
    if let Some(b) = base.filter(|b| b.is_finite() && *b >= 0.0) { STRIP_BASE_W.store(b.ceil().min(1800.0) as u32, Ordering::Relaxed); }
    RENDER_OVERFLOW.store(false, Ordering::Relaxed); // intentional horizontal scrolling is not a failed render
    STRIP_W.store(width.ceil().max(20.0).min(1800.0) as u32, Ordering::Relaxed);
    wake_trackers();
    if let Some(windows) = rendered {
        if windows.len() <= 4096 {
            if let Ok(mut ack) = RENDERED_WINDOWS.lock() { *ack = windows; UI_RENDERED.store(uptime_secs() + 1, Ordering::Relaxed); }
        }
    }
}

#[tauri::command]
fn open_config() -> Result<(), String> {
    let _ = org_config();
    Command::new("notepad.exe").arg(org_path()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    shutdown();
    app.exit(0);
}

/// Clean shutdown: the Dock puts every tucked-away button back; an app with a core stops the core it started.
/// Code Red Alarm and PC Sentinel never touch the taskbar.
fn shutdown() {
    #[cfg(windows)]
    if APP.runs_dock() { restore_all(); }
    if APP.spawns_core() { stop_core(); }
}

#[tauri::command]
fn open_app_view(app: AppHandle, name: String) { open_view(&app, &name); }

#[tauri::command]
async fn send_event(kind: String, reason: Option<String>, message: Option<String>) -> bool {
    // a network call: keep it off the main thread
    tauri::async_runtime::spawn_blocking(move || post_event(&kind, reason, message)).await.unwrap_or(false)
}

fn post_event(kind: &str, reason: Option<String>, message: Option<String>) -> bool {
    if COLLECTOR.is_empty() || !profile().capabilities().production_telemetry_allowed { return false; }
    let consented = std::fs::read_to_string(appdata("consent.txt")).unwrap_or_default().trim() == "yes";
    // Typed feedback and an answered uninstall survey are sent because the person chose to send them.
    // Everything else (install, heartbeat, a skipped survey) needs the "yes" from setup.
    let explicit = kind == "feedback" || (kind == "uninstall" && reason.is_some());
    if !consented && !explicit { return false; }
    let body = json!({"type": kind, "version": env!("CARGO_PKG_VERSION"), "reason": reason, "message": message,
                      "os": std::env::consts::OS, "id": anon_id()}).to_string();
    // Treat both the collector URL and the feedback JSON as data, never script text.
    let ps = "try { Invoke-RestMethod -Method Post -TimeoutSec 8 -Uri $env:ULTRA_EVENT_URL -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($env:ULTRA_EVENT_BODY)) | Out-Null } catch { exit 1 }";
    let mut cmd = Command::new("powershell.exe");
    cmd.env("ULTRA_EVENT_BODY",body).env("ULTRA_EVENT_URL",COLLECTOR);
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", ps]);
    #[cfg(windows)]
    no_window(&mut cmd);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn anon_id() -> String {
    let p = appdata("id.txt");
    if let Ok(s) = std::fs::read_to_string(&p) { if s.trim().len() >= 16 { return s.trim().to_string(); } }
    let id = format!("{:x}{:x}", SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0), std::process::id());
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(&p, &id);
    id
}

// ----------------------------------------------------------------------------- app windows
/// Gives an app window its own Windows identity (AppUserModelID), so the taskbar treats it as its own app:
/// separate button, its own icon, and "Pin to taskbar" relaunches that app instead of the whole suite.
/// Writes AppUserModel string properties (5 = ID, 2 = relaunch command, 3 = relaunch icon, 4 = display name).
#[cfg(windows)]
unsafe fn write_aumid_props(store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, vals: &[(u32, String)]) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::SHStrDupW;
    const FMT: windows::core::GUID = windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
    // relaunch details first, the ID last (Windows reads the others when the ID is set)
    for (pid, v) in vals.iter().rev() {
        let w: Vec<u16> = v.encode_utf16().chain(std::iter::once(0)).collect();
        // the string must live in COM memory: PROPVARIANT frees it with CoTaskMemFree
        let Ok(owned) = SHStrDupW(PCWSTR(w.as_ptr())) else { continue };
        let mut pv = PROPVARIANT::default();
        (*pv.Anonymous.Anonymous).vt = VT_LPWSTR;
        (*pv.Anonymous.Anonymous).Anonymous.pwszVal = owned;
        let _ = store.SetValue(&PROPERTYKEY { fmtid: FMT, pid: *pid }, &pv);
        let _ = PropVariantClear(&mut pv);
        std::mem::forget(pv);
    }
    let _ = store.Commit();
}

/// Start menu shortcuts carry the same AppUserModelID as their window, so a pinned shortcut and the
/// running app are one taskbar button (instead of a pin plus a separate running button).
#[cfg(windows)]
fn fix_shortcut_ids() {
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let Ok(appdata) = std::env::var("APPDATA") else { return };
    let dir = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let p = profile();
        // A standalone app owns only its product shortcut, which carries its own window's identity.
        let links: Vec<(String, &str)> = match APP.identity_window() {
            Some(own) => vec![(format!("{}.lnk", product_name()), own)],
            None => vec![(format!("{}.lnk", p.product_name()), "hub"), (format!("{}.lnk", app_label("sentinel")), "sentinel"),
                         (format!("{}.lnk", app_label("alarm")), "alarm"), (format!("{}.lnk", app_label("insights")), "insights"),
                         (format!("{}.lnk", app_label("dock")), "dock")],
        };
        for (file, name) in links {
            let path = dir.join(file);
            if !path.exists() { continue; }
            let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { continue };
            let Ok(pf) = link.cast::<IPersistFile>() else { continue };
            if pf.Load(&HSTRING::from(path.as_os_str()), STGM_READWRITE).is_err() { continue; }
            let Ok(store) = link.cast::<IPropertyStore>() else { continue };
            write_aumid_props(&store, &[(5, aumid_for(name))]);
            let _ = pf.Save(PCWSTR::null(), true);
        }
    }
}

#[cfg(windows)]
fn set_app_identity(app: &AppHandle, win: &WebviewWindow, name: &str, title: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    let Ok(h) = win.hwnd() else { return };
    let hwnd = HWND(h.0 as _);
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let icon = [app.path().resource_dir().ok().map(|r| r.join("appicons")),
                std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("appicons"))),
                Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("appicons"))]
        .into_iter().flatten().map(|d| d.join(format!("{name}.ico"))).find(|p| p.exists())
        .map(|p| format!("{},0", p.display())).unwrap_or_else(|| format!("{exe},0"));
    let aumid = aumid_for(name);
    let cmd = format!("\"{exe}\" --open {name}");
    let vals: Vec<(u32, String)> = vec![(5, aumid), (2, cmd), (3, icon), (4, title.to_string())];
    unsafe {
        let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) else { return };
        write_aumid_props(&store, &vals);
    }
}
#[cfg(not(windows))]
fn set_app_identity(_app: &AppHandle, _win: &WebviewWindow, _name: &str, _title: &str) {}

fn open_view(app: &AppHandle, name: &str) {
    // A standalone app opens only its own window; requests for any other app are ignored.
    let Some(name) = APP.route_view(name) else { return };
    if name == "hub" { open_hub(app); return; }
    if name == "docksettings" || name == "dock" { open_dock_settings_window(app, false); return; }
    // Also supports a keyboard shortcut targeting --open dockmenu.
    if name == "dockmenu" {
        if let Some(anchor) = app.get_webview_window("taskbar") {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = show_dock_menu(app, anchor).await { eprintln!("[dock] menu could not open: {error}"); }
            });
        }
        return;
    }
    let Some(view) = launch::view(name) else { return };
    if let Some(win) = app.get_webview_window(name) { show_view_window(&win); }
    let Some(permit) = LAUNCHES.begin(view) else { return };
    let app = app.clone();
    // Creating WebView2 in a synchronous Windows command/event callback can deadlock.
    // https://docs.rs/tauri/2.12.5/tauri/webview/struct.WebviewWindowBuilder.html#method.new
    if let Err(error) = std::thread::Builder::new().name(format!("launch-{}", view.name)).spawn(move || {
        let _permit = permit;
        open_view_worker(&app, view);
    }) { eprintln!("[launch] worker could not start: {error}"); }
}

/// The Ultra Suite hub: one launcher window that lists every app with live status cards (hub.html).
/// It is a local page, so it opens at once even while the core is still starting.
/// The Dock settings window (ui/dock.html): everything the Dock can be told, without editing a file by hand.
fn dock_settings_window_config(edit: bool) -> tauri::utils::config::WindowConfig {
    tauri::utils::config::WindowConfig {
        label:"docksettings".into(),
        url:WebviewUrl::App(if edit {"dock.html?edit=1".into()} else {"dock.html".into()}),
        title:format!("{} settings",app_label("dock")),width:1000.0,height:780.0,
        min_width:Some(380.0),min_height:Some(480.0),center:true,visible:false,
        drag_drop_enabled:false,
        ..Default::default()
    }
}
#[cfg(test)]
mod editor_window_contract_tests {
    use super::*;
    #[test]
    fn runtime_contract_editor_allows_html_drag_in_both_entry_modes() {
        for edit in [false,true] {
            let config=dock_settings_window_config(edit);
            assert!(!config.drag_drop_enabled,"native file-drop interception blocks the HTML folder editor");
            assert!(matches!(config.url,WebviewUrl::App(ref p) if p.to_string_lossy()==if edit {"dock.html?edit=1"}else{"dock.html"}));
        }
    }
}
fn open_dock_settings_window(app: &AppHandle, edit: bool) {
    if let Some(win) = app.get_webview_window("docksettings") {
        show_view_window(&win);
        if edit { let _ = win.eval("window.dispatchEvent(new Event('dock-edit'))"); }
        return;
    }
    static OPENING: AtomicBool = AtomicBool::new(false);
    if OPENING.swap(true, Ordering::AcqRel) { return; }
    let app = app.clone();
    // same rule as open_view: never build a WebView2 window inside a synchronous callback
    let spawned = std::thread::Builder::new().name("launch-docksettings".into()).spawn(move || {
        #[cfg(windows)]
        let com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }.is_ok();
        let built = WebviewWindowBuilder::from_config(&app,&dock_settings_window_config(edit))
            .and_then(|builder|builder.build());
        match built {
            Ok(win) => {
                let w2 = win.clone();
                win.on_window_event(move |e| { if let WindowEvent::CloseRequested { api, .. } = e { api.prevent_close(); let _ = w2.hide(); } });
                if let Ok(img) = tauri::image::Image::from_bytes(art::DOCK) { let _ = win.set_icon(img); }
                set_app_identity(&app, &win, "dock", app_label("dock"));
                show_view_window(&win);
            }
            Err(error) => eprintln!("[launch] Dock settings window creation failed: {error}"),
        }
        #[cfg(windows)]
        if com { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
        OPENING.store(false, Ordering::Release);
    });
    if let Err(error) = spawned { eprintln!("[launch] Dock settings worker could not start: {error}"); OPENING.store(false, Ordering::Release); }
}

#[tauri::command]
fn open_dock_settings(app: AppHandle) { open_dock_settings_window(&app, false); }

/// Windows owns the transient menu, so opening it never changes the persistent strip's rectangle.
#[tauri::command]
async fn show_dock_menu(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    record_dock_event("requested");
    let result = tauri::async_runtime::spawn_blocking(move || -> tauri::Result<()> {
        #[cfg(windows)]
        struct MenuApartment;
        #[cfg(windows)]
        impl Drop for MenuApartment {
            fn drop(&mut self) { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
        }
        #[cfg(windows)]
        let _apartment = unsafe {
            windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED)
                .ok().map_err(|error| std::io::Error::other(format!("Dock menu apartment: {error}")))?;
            MenuApartment
        };
        static OPENING: Mutex<()> = Mutex::new(());
        let Ok(_opening) = OPENING.lock() else { return Ok(()); };
        #[cfg(windows)]
        if let Ok(hwnd) = window.hwnd() {
            if unsafe { foreground_covers_taskbar_monitor(windows::Win32::Foundation::HWND(hwnd.0)) } { record_dock_event("suppressed-fullscreen"); return Ok(()); }
        }
        #[cfg(windows)]
        let bounds = {
            let hwnd = window.hwnd()?;
            use windows::Win32::Foundation::RECT;
            use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
            use windows::Win32::UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetWindowRect};
            unsafe {
                let h = windows::Win32::Foundation::HWND(hwnd.0);
                let mut r = RECT::default();
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                    let scale = f64::from(GetDpiForWindow(h).max(96)) / 96.0;
                    dock_surface::menu_rect((r.right,r.top),
                        (mi.rcWork.left,mi.rcWork.top,mi.rcWork.right,mi.rcWork.bottom),
                        ((380.0*scale).round() as i32,(620.0*scale).round() as i32), (3.0*scale).round() as i32)
                } else {
                    return Err(std::io::Error::other("Dock menu anchor is unavailable").into());
                }
            }
        };
        // A second press can come from another monitor. Always use the current anchor.
        if let Some(existing) = app.get_webview_window("dock-menu") {
            record_dock_event("reused");
            #[cfg(windows)] {
                let (x,y,w,h) = bounds;
                existing.set_size(tauri::PhysicalSize::new(w as u32,h as u32))?;
                existing.set_position(tauri::PhysicalPosition::new(x,y))?;
            }
            existing.show()?;
            existing.set_focus()?;
            return Ok(());
        }
        let popup = WebviewWindowBuilder::new(&app, "dock-menu", WebviewUrl::App("dock_menu.html".into()))
            .title(format!("{} menu", app_label("dock"))).inner_size(380.0, 620.0)
            .decorations(false).resizable(false).always_on_top(true).skip_taskbar(true)
            .transparent(true).visible(false).build()?;
        #[cfg(windows)]
        {
            let (x,y,w,h) = bounds;
            let placed = popup.set_size(tauri::PhysicalSize::new(w as u32,h as u32))
                .and_then(|_| popup.set_position(tauri::PhysicalPosition::new(x,y)));
            if let Err(error) = placed { let _ = popup.close(); return Err(error); }
        }
        let closing = popup.clone();
        let mut_focused = std::sync::Arc::new(AtomicBool::new(false));
        let blur_pending = std::sync::Arc::new(AtomicBool::new(false));
        popup.on_window_event(move |event| {
            if matches!(event, WindowEvent::Focused(true)) { record_dock_event("focused"); mut_focused.store(true,Ordering::Release); }
            if matches!(event, WindowEvent::Focused(false)) && mut_focused.load(Ordering::Acquire)
                && !blur_pending.swap(true,Ordering::AcqRel) {
                record_dock_event("blur-deferred");
                let window = closing.clone();
                let pending = blur_pending.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    // Explorer briefly takes focus during an auto-hide transition.
                    std::thread::sleep(Duration::from_millis(240));
                    let app = window.app_handle().clone();
                    let reset = pending.clone();
                    if app.run_on_main_thread(move || {
                        pending.store(false,Ordering::Release);
                        #[cfg(windows)]
                        let foreground = unsafe {
                            use windows::Win32::{Foundation::{HWND,POINT,RECT},UI::WindowsAndMessaging::*};
                            window.hwnd().is_ok_and(|h| {
                                let root = GetAncestor(GetForegroundWindow(),GA_ROOT);
                                if root == HWND(h.0) { return true; }
                                let mut cursor = POINT::default();
                                let mut rect = RECT::default();
                                // Include the short path between the anchor and the panel.
                                let over = GetCursorPos(&mut cursor).is_ok() && GetWindowRect(HWND(h.0), &mut rect).is_ok()
                                    && cursor.x >= rect.left && cursor.x < rect.right && cursor.y >= rect.top
                                    && cursor.y < rect.bottom.saturating_add(96);
                                if over && (root.is_invalid() || foreground_is_shell_surface(root)
                                    || native_taskbars().contains(&(root.0 as isize))) {
                                    return window.set_focus().is_ok();
                                }
                                false
                            })
                        };
                        #[cfg(not(windows))]
                        let foreground = window.is_focused().unwrap_or(false);
                        if foreground { record_dock_event("blur-retained"); }
                        else { record_dock_event("blur-close"); let _ = window.close(); }
                    }).is_err() { reset.store(false,Ordering::Release); }
                });
            }
        });
        if let Err(error) = popup.show().and_then(|_| popup.set_focus()) { let _ = popup.close(); return Err(error); }
        record_dock_event("shown");
        Ok(())
    }).await.map_err(|e| e.to_string()).and_then(|r| r.map_err(|e|e.to_string()));
    if let Err(error) = &result { record_dock_event(&format!("error:{error}")); }
    result
}
#[tauri::command]
fn close_dock_menu(app: AppHandle) {
    if let Some(window) = app.get_webview_window("dock-menu") { let _ = window.close(); }
}

// ----------------------------------------------------------------------------- strip app menu
/// What the last app or folder right-click resolved to. The native menu is modal, so its
/// click event always belongs to the most recent target.
static APP_MENU_TARGET: Mutex<Option<dock_app_menu::Target>> = Mutex::new(None);

fn app_menu_snapshot() -> Vec<dock_app_menu::Window> {
    SNAPSHOT.lock().map(|s| s.iter().map(|w| dock_app_menu::Window { hwnd: w.hwnd, exe: w.exe.clone(),
        name: w.name.clone(), category: w.category.clone() }).collect()).unwrap_or_default()
}

/// Right-click on an app or folder in the strip: a native menu like the taskbar's own.
/// Only windows in the organizer's snapshot can be targeted.
#[tauri::command]
async fn show_app_menu(app: AppHandle, window: WebviewWindow, exe: Option<String>, hwnd: Option<isize>,
                       folder: Option<String>, folder_exes: Option<Vec<String>>) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    let target = dock_app_menu::resolve(&app_menu_snapshot(), exe.as_deref(), hwnd, folder.as_deref(),
        &folder_exes.unwrap_or_default()).ok_or("That app is no longer open.")?;
    let mut target = target;
    target.owners = target.windows.iter().filter_map(|&h| window_identity(h).map(|id| (h, id))).collect();
    let menu = Menu::new(&app).map_err(|e| e.to_string())?;
    for row in dock_app_menu::items(&target) {
        match row {
            Some((action, label)) => menu.append(&MenuItem::with_id(&app, action.id(), label, true, None::<&str>).map_err(|e| e.to_string())?),
            None => menu.append(&PredefinedMenuItem::separator(&app).map_err(|e| e.to_string())?),
        }.map_err(|e| e.to_string())?;
    }
    record_dock_event(if target.folder.is_some() { "app-menu:folder" } else { "app-menu:app" });
    if let Ok(mut current) = APP_MENU_TARGET.lock() { *current = Some(target); }
    window.popup_menu(&menu).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn activate_now(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let h = HWND(hwnd as _);
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        // The Dock received the user's click. Do not synthesize Alt or disturb native MRU state.
        let activated = SetForegroundWindow(h).as_bool();
        record_dock_event(&format!("activate:{hwnd}:{activated}"));
        activated
    }
}

/// The process generation (PID and start time) that owns a window now, if readable.
fn window_identity(hwnd: isize) -> Option<dock_app_menu::Identity> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindow}};
        let h = HWND(hwnd as _);
        if !IsWindow(Some(h)).as_bool() { return None; }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(h, Some(&mut pid)) == 0 || pid == 0 { return None; }
        return recovery::process_owner(pid).map(|owner| (owner.pid, owner.started));
    }
    #[cfg(not(windows))]
    { let _ = hwnd; None }
}

fn handle_app_menu(app: &AppHandle, action: dock_app_menu::Action) {
    use dock_app_menu::Action;
    let Some(target) = APP_MENU_TARGET.lock().ok().and_then(|mut t| t.take()) else { return };
    // The snapshot may have changed while the menu was open: act only on windows still listed.
    let live: std::collections::HashSet<isize> = app_menu_snapshot().iter().map(|w| w.hwnd).collect();
    let listed: Vec<isize> = dock_app_menu::windows_for(action, &target).into_iter().filter(|h| live.contains(h)).collect();
    // A handle can be recycled for another app while the menu is open: act only on windows
    // whose owning process is the one captured when the menu opened.
    let windows = dock_app_menu::still_owned(&listed, &target.owners, window_identity);
    record_dock_event(&format!("app-menu:{}", action.id()));
    match action {
        Action::Open => {
            #[cfg(windows)]
            if let Some(h) = windows.first().copied() { std::thread::spawn(move || activate_now(h)); }
        }
        Action::CloseWindow | Action::CloseAll => {
            // The same request the taskbar's "Close window" sends: apps may still ask to save.
            #[cfg(windows)]
            unsafe {
                use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE}};
                for h in windows {
                    let h = HWND(h as _);
                    if IsWindow(Some(h)).as_bool() { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                }
            }
        }
        Action::NewWindow => {
            let Some(exe) = target.exe.filter(|e| dock_app_menu::new_window_supported(e)) else { return };
            #[cfg(windows)]
            std::thread::spawn(move || unsafe {
                use windows::core::{w, PCWSTR};
                use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
                let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
                let file = wide(&exe);
                let dir = std::path::Path::new(&exe).parent().map(|p| wide(&p.to_string_lossy()));
                let result = ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), PCWSTR::null(),
                    dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())), SW_SHOWNORMAL);
                record_dock_event(&format!("app-menu:new-window:{}", result.0 as isize > 32));
            });
        }
        Action::UnpinFromDock => {
            let Some(exe) = target.exe else { return };
            // Never fall back to the defaults over a file that exists but cannot be read or parsed.
            let saved = dock_app_menu::unpin_config(std::fs::read_to_string(org_path()), DEFAULT_ORG, &dock_settings::keep_entry(&exe))
                .and_then(dock_settings_save);
            if let Err(error) = saved {
                eprintln!("[dock] {error}"); record_dock_event("app-menu:unpin-refused"); open_dock_settings_window(app, false);
            }
        }
        Action::EditFolders => open_dock_settings_window(app, true),
        Action::DockSettings => open_dock_settings_window(app, false),
    }
}

fn handle_dock_menu(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();
    if let Some(action) = dock_app_menu::Action::from_id(id) { handle_app_menu(app, action); return; }
    if let Some(value) = id.strip_prefix("dockpopup_cap_") {
        let cap = if value == "auto" { None } else { value.parse::<u32>().ok() };
        if let Err(error) = set_dock_cap(cap) { eprintln!("[dock] {error}"); open_dock_settings_window(app, false); }
        return;
    }
    match id {
        "dockpopup_organize" => set_organize(!ORGANIZE.load(Ordering::Acquire)),
        "dockpopup_sentinel" => open_view(app, "sentinel"),
        "dockpopup_alarm" => open_view(app, "alarm"),
        "dockpopup_edit" => open_dock_settings_window(app, true),
        "dockpopup_settings" => open_dock_settings_window(app, false),
        "dockpopup_updates" => open_view(app, "hub"),
        "dockpopup_quit" => quit(app.clone()),
        _ => {}
    }
}

#[tauri::command]
fn open_dock_editor(app: AppHandle) { open_dock_settings_window(&app, true); }

#[tauri::command]
fn dock_editor_event(stage: String) {
    if matches!(stage.as_str(), "start"|"over"|"drop"|"end"|"invalid-start"|"pointer-app"|"pointer-other") {
        record_dock_event(&format!("editor-drag:{stage}"));
    }
}

/// Everything the settings window shows: the saved organizer settings, the bundled defaults, the apps open now
/// (with the category and keep state the Dock gives each), and the Dock switches.
#[tauri::command]
fn dock_settings_get() -> Value {
    let cfg = org_config();
    let defaults: Value = serde_json::from_str(DEFAULT_ORG).unwrap_or(Value::Null);
    let config: Value = std::fs::read_to_string(org_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| defaults.clone());
    let pins = pinned_apps();
    #[cfg(windows)]
    let wins = enum_app_windows();
    #[cfg(not(windows))]
    let wins: Vec<(isize, String, String)> = vec![];
    let mut apps: Vec<Value> = vec![];
    let mut seen: Vec<String> = vec![];
    for (h, title, exe) in &wins {
        let low = exe.to_lowercase();
        if seen.contains(&low) { continue; }
        seen.push(low.clone());
        let file = low.rsplit('\\').next().unwrap_or(&low).to_string();
        apps.push(json!({ "exe": exe, "hwnd": h, "title": title, "name": pretty_name(exe), "file": file,
            "game_install": app_categories::game_install_path(exe),
            "category": categorize(exe, &cfg), "kept": is_kept(exe, &cfg), "pinned": is_pinned(exe, &pins),
            "overridden": cfg.overrides.contains_key(&file), "keep_entry": dock_settings::keep_entry(exe) }));
    }
    apps.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    #[cfg(windows)]
    let covered = all_taskbars_covered();
    #[cfg(not(windows))]
    let covered = false;
    let note = if STRIP_HIDDEN.load(Ordering::Relaxed) { Some("The Dock is off. Your taskbar shows every button as usual.") }
        else if !ORGANIZE.load(Ordering::Relaxed) { Some("Folders are off: every app keeps its normal taskbar button.") }
        else if !covered { Some("Windows keeps its buttons while a taskbar is hidden or unavailable. Open the four-square menu to see your folders.") }
        else if !HEALTHY.load(Ordering::Relaxed) { Some("The Dock is reconnecting. Native buttons stay available until every screen is ready.") }
        else { None };
    let individual_apps = individual_apps_now();
    json!({ "config": config, "defaults": defaults, "apps": apps, "cap": dock_cap(), "cap_max": CAP_MAX, "individual_apps": individual_apps,
            "dock_on": !STRIP_HIDDEN.load(Ordering::Relaxed), "organize": ORGANIZE.load(Ordering::Relaxed),
            "grouping": covered && HEALTHY.load(Ordering::Relaxed), "note": note, "path": org_path().display().to_string() })
}

fn write_org(text: &str) -> Result<(), String> {
    let p = org_path();
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("Could not save the settings: {e}"))?;
    std::fs::rename(&tmp, &p).map_err(|e| format!("Could not save the settings: {e}"))?;
    if let Ok(mut g) = ORG_CACHE.lock() { *g = None; }  // the Dock picks the change up on its next pass
    Ok(())
}

/// Save from the settings window. The document is checked and cleaned first (dock_settings::sanitize), then
/// written in one step, so a half-written or invalid file can never reach the Dock.
#[tauri::command]
fn dock_settings_save(config: Value) -> Result<Value, String> {
    let help = serde_json::from_str::<Value>(DEFAULT_ORG).ok().and_then(|d| d["_help"].as_str().map(String::from)).unwrap_or_default();
    let doc = dock_settings::sanitize(&config, &help)?;
    write_org(&serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)?;
    Ok(doc)
}

/// Back to the categories, keep list and order Ultra Dock ships with.
#[tauri::command]
fn dock_settings_reset() -> Result<Value, String> {
    write_org(DEFAULT_ORG)?;
    serde_json::from_str(DEFAULT_ORG).map_err(|e| e.to_string())
}

fn open_hub(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("hub") { show_view_window(&win); return; }
    static HUB_OPENING: AtomicBool = AtomicBool::new(false);
    if HUB_OPENING.swap(true, Ordering::AcqRel) { return; }
    let app = app.clone();
    // same rule as open_view: never build a WebView2 window inside a synchronous callback
    let spawned = std::thread::Builder::new().name("launch-hub".into()).spawn(move || {
        #[cfg(windows)]
        let com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }.is_ok();
        let built = WebviewWindowBuilder::new(&app, "hub", WebviewUrl::App("hub.html".into()))
            .title(profile().product_name()).inner_size(1180.0, 780.0).min_inner_size(380.0, 480.0).center().visible(false).build();
        match built {
            Ok(win) => {
                let w2 = win.clone();
                win.on_window_event(move |e| { if let WindowEvent::CloseRequested { api, .. } = e { api.prevent_close(); let _ = w2.hide(); } });
                if let Ok(img) = tauri::image::Image::from_bytes(art::DOCK) { let _ = win.set_icon(img); }
                set_app_identity(&app, &win, "hub", profile().product_name());
                show_view_window(&win);
            }
            Err(error) => eprintln!("[launch] hub window creation failed: {error}"),
        }
        ensure_core(&app);
        #[cfg(windows)]
        if com { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
        HUB_OPENING.store(false, Ordering::Release);
    });
    if let Err(error) = spawned { eprintln!("[launch] hub worker could not start: {error}"); HUB_OPENING.store(false, Ordering::Release); }
}

/// One edition's identity for the pages: names, ports and what it may do.
fn edition_json(p: &edition::EditionProfile) -> Value {
    let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).ok();
    let exe = local.map(|d| p.paths(&d, &d).install.join(p.main_binary()));
    let installed = exe.as_ref().map(|e| e.exists()).unwrap_or(false);
    let caps = p.capabilities();
    json!({"edition": p.edition(), "product": p.product_name(), "names": p.app_names(), "ports": p.ports(),
           "installed": installed, "current": p.edition() == profile().edition(),
           "alarm_delivery": caps.alarm_delivery_enabled, "self_update": caps.github_self_update_enabled})
}

/// This edition's identity, for the strip and hub pages (which ports to call, whether updates apply).
#[tauri::command]
fn edition_info() -> Value {
    let mut info = edition_json(profile());
    info["app"] = json!(APP.key());
    info["version"] = json!(env!("CARGO_PKG_VERSION"));
    info["app_product"] = json!(product_name());
    // The Dock has no core, so it has no update check of its own.
    if !APP.update_notices() { info["self_update"] = json!(false); }
    info
}

/// What the hub needs that a web page cannot see: version, Dock state and which editions are installed.
#[tauri::command]
fn hub_info() -> Value {
    let start = std::env::var("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs")).ok();
    let insights_link = format!("{}.lnk", app_label("insights"));
    let insights = start.map(|d| d.join(&insights_link).exists()).unwrap_or(false)
        || profile().port("insights_dashboard").map(port_open).unwrap_or(false) || profile().is_dev();
    #[cfg(windows)]
    let covered = all_taskbars_covered();
    #[cfg(not(windows))]
    let covered = false;
    let on = !STRIP_HIDDEN.load(Ordering::Acquire);
    // Why the Dock is on but leaving the taskbar as it is (the same reasons the strip's menu shows)
    let restoring = RESTORATION_PENDING.load(Ordering::Acquire);
    let dock_note = if restoring { Some(RECOVERY_NOTE) }
        else if on && dock_lease::waiting_for_other() { Some("The other edition's Ultra Dock manages the taskbar. Turning this one on again takes it over.") }
        else if !covered { Some("Waiting for the Dock on each connected screen to finish loading.") }
        else if !HEALTHY.load(Ordering::Relaxed) { Some("The Dock is reconnecting. Native buttons stay available until every screen is ready.") }
        else { None };
    let editions: Vec<Value> = ["Public", "Dev"].iter().filter_map(|e| edition::profile(e).ok()).map(edition_json).collect();
    let dev_installed = editions.iter().any(|e| e["edition"] == "Dev" && (e["installed"] == true || e["current"] == true));
    json!({"version": env!("CARGO_PKG_VERSION"), "edition": profile().edition(), "product": profile().product_name(),
           "dock_on": on, "dock_grouping": on && !restoring && dock_lease::held() && covered && HEALTHY.load(Ordering::Relaxed),
           "dock_note": dock_note, "dock_cap": dock_cap(), "insights_installed": insights, "dev_installed": dev_installed,
           "editions": editions})
}

/// Open an app of either edition from the hub. The same edition opens its own window; the other edition is started
/// from its installed copy with --open, and its own single-instance check forwards that to a running copy.
#[tauri::command]
fn launch_edition(app: AppHandle, edition: String, name: String) -> Result<(), String> {
    if !matches!(name.as_str(), "hub" | "sentinel" | "alarm" | "insights") { return Err("unknown app".into()); }
    let target = edition::profile(&edition).map_err(|e| e.to_string())?;
    if target.edition() == profile().edition() { open_view(&app, &name); return Ok(()); }
    let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).map_err(|_| "no local app data folder".to_string())?;
    let exe = target.paths(&local, &local).install.join(target.main_binary());
    if !exe.exists() { return Err(format!("{} is not installed", target.product_name())); }
    let mut cmd = Command::new(&exe);
    cmd.args(["--open", &name]);
    if let Some(d) = exe.parent() { cmd.current_dir(d); }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn hub_set_dock(on: bool) { set_dock_enabled(on); }

fn show_view_window(win: &WebviewWindow) {
    let _ = win.unminimize();
    let _ = win.show();
    #[cfg(windows)]
    unsafe {
        use windows::Win32::{Foundation::{HWND, RECT}, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
        if let Ok(handle) = win.hwnd() {
            let hwnd = HWND(handle.0 as _);
            let mut rect = RECT::default();
            let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !IsIconic(hwnd).as_bool() && GetWindowRect(hwnd, &mut rect).is_ok()
                && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() {
                let area = monitor.rcWork;
                let visible_w = rect.right.min(area.right) - rect.left.max(area.left);
                let visible_h = rect.bottom.min(area.bottom) - rect.top.max(area.top);
                let width = (rect.right - rect.left).min(area.right - area.left);
                let height = (rect.bottom - rect.top).min(area.bottom - area.top);
                if visible_w < 80 || visible_h < 48 || rect.right - rect.left > width || rect.bottom - rect.top > height {
                    let x = rect.left.clamp(area.left, area.right - width);
                    let y = rect.top.clamp(area.top, area.bottom - height);
                    let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
            }
        }
    }
    let _ = win.set_focus();
}

fn open_view_worker(app: &AppHandle, view: launch::View) {
    #[cfg(windows)]
    struct Apartment(bool);
    #[cfg(windows)]
    impl Drop for Apartment { fn drop(&mut self) { if self.0 { unsafe { windows::Win32::System::Com::CoUninitialize(); } } } }
    #[cfg(windows)]
    let _apartment = Apartment(unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }.is_ok());
    let name = view.name;
    let url = format!("http://127.0.0.1:{}/", view.port);
    let startup = format!("starting.html?app={name}");
    if let Some(win) = app.get_webview_window(name) {
        if LAUNCHES.loaded(view) && ensure_core(app) != launch::CoreReadiness::Conflict
            && view.ready(http_get(view.port, view.probe).as_deref(), http_get(view.port, "/api/about").as_deref()) {
            return;
        }
        LAUNCHES.set_loaded(view, false);
        if let Some(base) = STARTUP_URL.get() {
            let mut loading = base.clone();
            loading.set_query(Some(&format!("app={name}")));
            let _ = win.navigate(loading);
        }
        wait_for_view(app, &win, view, &url);
        return;
    }
    let (w, h) = if name == "alarm" { (1360.0, 920.0) } else { (1440.0, 960.0) };
    // every app window gets its own icon (title bar, taskbar, Alt+Tab)
    let icon_bytes: &[u8] = match name {
        "alarm" => art::ALARM,
        "sentinel" => art::SENTINEL,
        _ => art::INSIGHTS,
    };
    let builder = WebviewWindowBuilder::new(app, name, WebviewUrl::App(startup.into()))
        .title(view.title).inner_size(w, h).min_inner_size(360.0, 400.0).center().visible(false)
        .on_page_load(move |_, payload| {
            // Without a Dock strip, the first local page load records where starting.html lives.
            if payload.url().host_str() != Some("127.0.0.1") && STARTUP_URL.get().is_none() {
                let mut local = payload.url().clone();
                local.set_path("/starting.html");local.set_query(None);local.set_fragment(None);
                let _ = STARTUP_URL.set(local);
            }
            let loaded = payload.event() == tauri::webview::PageLoadEvent::Finished
                && payload.url().host_str() == Some("127.0.0.1") && payload.url().port() == Some(view.port);
            LAUNCHES.set_loaded(view, loaded);
        });
    match builder.build() {
      Ok(win) => {
        let w2 = win.clone();
        win.on_window_event(move |e| { if let WindowEvent::CloseRequested { api, .. } = e { api.prevent_close(); let _ = w2.hide(); } });
        if let Ok(img) = tauri::image::Image::from_bytes(icon_bytes) { let _ = win.set_icon(img); }
        set_app_identity(app, &win, name, view.title);
        show_view_window(&win);
        wait_for_view(app, &win, view, &url);
      }
      Err(error) => eprintln!("[launch] {} window creation failed: {error}", view.name),
    }
}

fn wait_for_view(app: &AppHandle, win: &WebviewWindow, view: launch::View, url: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    // Unidentified occupancy cannot attach or spawn, but a temporarily missing
    // metadata response must retain this bounded loading window.
    let mut conflict = ensure_core(app) == launch::CoreReadiness::Conflict;
    while Instant::now() < deadline {
        if conflict { break; }
        let about = http_get(view.port, "/api/about");
        if about.is_some() && !launch::identity_matches(edition::current().expect("validated edition"), about.as_deref()) {
            eprintln!("[launch] {} service identity conflict on port {}", view.name, view.port);
            conflict = true;
            break;
        }
        if view.ready(http_get(view.port, view.probe).as_deref(), about.as_deref()) {
            if let Err(error) = win.navigate(url.parse().unwrap()) { eprintln!("[launch] {} navigation failed: {error}", view.name); }
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if conflict {
        let _ = win.eval("document.getElementById('status').textContent='A local service conflicts with this edition. Close the conflicting service, then try again.';document.getElementById('retry').disabled=false;document.getElementById('retry').textContent='Try again';");
        return;
    }
    let _ = win.eval("document.getElementById('status').textContent='The local service is not ready yet. Try again, or check that the app service is running.';document.getElementById('retry').disabled=false;document.getElementById('retry').textContent='Try again';");
}

fn port_open(port: u16) -> bool {
    TcpStream::connect_timeout(&format!("127.0.0.1:{}", port).parse().unwrap(), Duration::from_millis(250)).is_ok()
}

fn core_exe(app: &AppHandle) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    core_candidates(edition::current().expect("validated edition"), app.path().resource_dir().ok(), exe_dir)
        .into_iter().find(|p| p.exists())
}

fn core_candidates(profile: &edition::EditionProfile, resources: Option<PathBuf>, exe_dir: Option<PathBuf>) -> Vec<PathBuf> {
    resources.into_iter().chain(exe_dir).map(|dir| dir.join("core").join(profile.core_binary())).collect()
}

#[cfg(test)]
mod native_routing_tests {
    use super::*;
    #[test]
    fn profile_paths_and_core_candidates_are_pure_and_separate() {
        let root = PathBuf::from("fixture-roaming");
        let resources = PathBuf::from("fixture-resources");
        let exe_dir = PathBuf::from("fixture-bin");
        for (edition, folder, binary) in [("Public", "UltraSuite", "ultrasuite-core.exe"), ("Dev", "UltraSuite-Dev", "ultrasuite-dev-core.exe")] {
            let profile = edition::profile(edition).unwrap();
            assert_eq!(profile_appdata(profile, &root, "dock.txt"), root.join(folder).join("dock.txt"));
            assert_eq!(core_candidates(profile, Some(resources.clone()), Some(exe_dir.clone())),
                vec![resources.join("core").join(binary), exe_dir.join("core").join(binary)]);
            assert_eq!(core_candidates(profile, None, Some(exe_dir.clone())), vec![exe_dir.join("core").join(binary)]);
            assert!(core_candidates(profile, None, None).is_empty());
        }
    }
}

fn core_readiness() -> launch::CoreReadiness {
    let observed = launch::core_readiness_for(edition::current().expect("validated edition"), APP.required_services(), port_open, http_get);
    if observed == launch::CoreReadiness::Conflict {
        eprintln!("[core] occupied edition ports have invalid or foreign service metadata; refusing to attach or spawn");
    }
    observed
}

fn ensure_core(app: &AppHandle) -> launch::CoreReadiness {
    use launch::CoreReadiness;
    // Ultra Dock ships without a core and never starts one.
    if !APP.spawns_core() { return CoreReadiness::Absent; }
    let initial = core_readiness();
    if initial != CoreReadiness::Absent { return initial; }
    if let Ok(mut g) = CORE.lock() {
        if let Some(ch) = g.as_mut() { if ch.try_wait().ok().flatten().is_none() { return CoreReadiness::Starting; } }
        // Recheck under the launch lock: another worker or process may have
        // claimed a port since the initial observation.
        let observed = core_readiness();
        if observed != CoreReadiness::Absent { return observed; }
        if let Some(exe) = core_exe(app) {
            let mut cmd = Command::new(&exe);
            if let Some(d) = exe.parent() { cmd.current_dir(d); }
            // An inherited IANA TZ ("America/Los_Angeles") makes the Windows C runtime fall back to UTC,
            // which once made an alarm ring 8 hours off. The core should follow the Windows time zone.
            cmd.env_remove("TZ");
            // Code Red Alarm and PC Sentinel tell their core which app it serves; the Suite never passes an inherited value.
            match APP.core_env() { Some(value) => { cmd.env("ULTRASUITE_APP", value); } None => { cmd.env_remove("ULTRASUITE_APP"); } }
            #[cfg(windows)]
            no_window(&mut cmd);
            if let Ok(ch) = cmd.spawn() { *g = Some(ch); }
        }
    }
    for _ in 0..60 {
        let observed = core_readiness();
        if matches!(observed, CoreReadiness::Ready | CoreReadiness::Conflict) { return observed; }
        std::thread::sleep(Duration::from_millis(200));
    }
    core_readiness()
}

fn stop_core() { if let Ok(mut g) = CORE.lock() { if let Some(mut ch) = g.take() { let _ = ch.kill(); } } }

fn http_get(port: u16, path: &str) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&format!("127.0.0.1:{}", port).parse().ok()?, Duration::from_millis(300)).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(800))).ok()?;
    write!(s, "GET {} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n", path).ok()?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).ok()?;
    launch::http_body(&buf).map(str::to_string)
}

fn http_get_slow(port: u16, path: &str, secs: u64) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&format!("127.0.0.1:{}", port).parse().ok()?, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(secs))).ok()?;
    write!(s, "GET {} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n", path).ok()?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).ok()?;
    launch::http_body(&buf).map(str::to_string)
}

/// The version to announce, if the core reports a newer release with an installer that was not announced yet.
fn update_to_announce(info: &Value, already_announced: &str) -> Option<String> {
    if info["available"].as_bool() != Some(true) || info["asset"].as_str().map_or(true, |a| a.is_empty()) { return None; }
    let latest = info["latest"].as_str()?.trim();
    if latest.is_empty() || latest == already_announced.trim() { None } else { Some(latest.to_string()) }
}

/// Tell the user about a new release once per version, even when no app window is open. The check goes through the
/// local core (which caches GitHub for 6 hours), so this adds no extra GitHub requests.
fn update_notifier(app: AppHandle) {
    let profile = edition::current().expect("validated edition");
    if !launch::BackgroundWorkers::for_app(profile, APP).update_notifier { return; }
    // Code Red Alarm's core may serve only the alarm service, which answers /api/update too.
    let port = profile.port(if APP == App::Alarm { "alarm" } else { "sentinel" }).expect("owned service");
    use tauri_plugin_notification::NotificationExt;
    std::thread::sleep(Duration::from_secs(90));
    loop {
        if launch::identity_matches(profile, http_get(port, "/api/about").as_deref()) {
            if let Some(info) = http_get_slow(port, "/api/update", 20).and_then(|b| serde_json::from_str::<Value>(&b).ok()) {
                let seen = std::fs::read_to_string(appdata("update_announced.txt")).unwrap_or_default();
                if let Some(latest) = update_to_announce(&info, &seen) {
                    let current = info["current"].as_str().unwrap_or("");
                    let body = if APP.is_standalone() {
                        format!("You have {current}. Choose Update in {}. Updating takes about a minute.", product_name())
                    } else {
                        format!("You have {current}. Choose Update in the Dock menu or in PC Sentinel. Updating takes about a minute.")
                    };
                    let shown = app.notification().builder()
                        .title(format!("{} {latest} is available", product_name()))
                        .body(body)
                        .show();
                    if shown.is_ok() { let _ = std::fs::write(appdata("update_announced.txt"), &latest); }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(6 * 3600));
    }
}

#[cfg(test)]
mod update_notice_tests {
    use super::update_to_announce;
    use serde_json::json;
    #[test]
    fn announces_each_new_version_once() {
        let info = json!({"available": true, "latest": "2.2.12", "current": "2.2.11", "asset": "https://x/a.exe"});
        assert_eq!(update_to_announce(&info, ""), Some("2.2.12".into()));
        assert_eq!(update_to_announce(&info, "2.2.12
"), None, "already announced");
        assert_eq!(update_to_announce(&info, "2.2.11"), Some("2.2.12".into()), "an older announcement does not block a newer one");
    }
    #[test]
    fn stays_quiet_without_a_usable_newer_release() {
        assert_eq!(update_to_announce(&json!({"available": false, "latest": "2.2.12", "asset": "a"}), ""), None);
        assert_eq!(update_to_announce(&json!({"available": true, "latest": "2.2.12", "asset": null}), ""), None);
        assert_eq!(update_to_announce(&json!({"available": true, "latest": "2.2.12", "asset": ""}), ""), None);
        assert_eq!(update_to_announce(&json!({"available": true, "latest": "", "asset": "a"}), ""), None);
        assert_eq!(update_to_announce(&json!({"error": "ConnectError"}), ""), None);
    }
}

/// Keep the background services running 24/7: if the core ever stops (crash, killed), start it again.
fn core_supervisor(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(20));
    loop {
        ensure_core(&app);
        std::thread::sleep(Duration::from_secs(15));
    }
}

/// Ask Windows to wake one minute before the alarm. Actual wake support depends on
/// hardware and the user's power policy; a successful API call is not proof of wake.
#[cfg(windows)]
fn alarm_wake_timer() {
    let profile = edition::current().expect("validated edition");
    if !launch::BackgroundWorkers::for_app(profile, APP).wake_timer { return; }
    let port = profile.port("alarm").expect("owned service");
    use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer};
    let Ok(timer) = (unsafe { CreateWaitableTimerW(None, true, None) }) else { return };
    let mut armed: Option<i64> = None;
    loop {
        let body = if launch::identity_matches(profile, http_get(port, "/api/about").as_deref()) {
            http_get(port, "/api/next")
        } else { None };
        match wake::decide(wake::observe(body.as_deref()), wake::now_filetime(), armed) {
            wake::Action::Arm(due) => {
                // Positive FILETIME is an absolute UTC deadline, including time
                // spent asleep. Relative timers on Windows 8+ pause during sleep.
                if unsafe { SetWaitableTimer(timer, &due, 0, None, None, true) }.is_ok() {
                    armed = Some(due);
                    println!("[wake] absolute wake request armed");
                }
            }
            wake::Action::Cancel => {
                if unsafe { CancelWaitableTimer(timer) }.is_ok() { armed = None; }
            }
            wake::Action::Keep => {}
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// While an alarm rings, the PC must not drift back to sleep (after a timer wake Windows sleeps again within
/// about two minutes if nobody touches it) and the screen should stay on.
#[cfg(windows)]
fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }); }
}

/// When an alarm rings, bring the alarm window in front of everything.
fn alarm_watch(app: AppHandle) {
    let profile = edition::current().expect("validated edition");
    if !launch::BackgroundWorkers::for_app(profile, APP).alarm_watch { return; }
    let port = profile.port("alarm").expect("owned service");
    let mut ringing = false;
    loop {
        std::thread::sleep(Duration::from_millis(1000));
        let now = launch::identity_matches(profile, http_get(port, "/api/about").as_deref())
            && http_get(port, "/api/ring").and_then(|b| serde_json::from_str::<Value>(&b).ok())
                .and_then(|v| v["is_ringing"].as_bool()).unwrap_or(false);
        #[cfg(windows)]
        if now != ringing { keep_awake(now); }
        // Window changes always run on the main thread (see taskbar_tracker for why).
        if now && !ringing {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                open_view(&a, "alarm");
                if let Some(w) = a.get_webview_window("alarm") {
                    let _ = w.unminimize();
                    let _ = w.set_always_on_top(true);  // above everything even if Windows refuses it focus
                    let _ = w.set_focus();
                    #[cfg(windows)]
                    if let Ok(h) = w.hwnd() { tauri::async_runtime::spawn(activate(h.0 as isize)); }
                }
            });
        } else if !now && ringing {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(w) = a.get_webview_window("alarm") { let _ = w.set_always_on_top(false); }
            });
        }
        ringing = now;
    }
}

// ----------------------------------------------------------------------------- strip placement
/// Keeps the strip next to the last taskbar icon. Runs on its own thread, so it must never wait on the main
/// thread: it uses only plain Win32 calls that return at once (SWP_ASYNCWINDOWPOS, ShowWindowAsync, DPI and
/// monitor queries). It used to call the window framework's size/position/monitor functions from here; those
/// hold the window's internal lock while waiting for the main thread, and when the main thread needed the same
/// lock (answering a UI Automation request) both waited forever: the 2026-11-11 freezes.
/// Listen through the complete Windows switcher session, including Ctrl+Alt+Tab after all keys are released.
/// https://learn.microsoft.com/windows/win32/winauto/event-constants
#[cfg(windows)]
fn switcher_events() {
    use windows::Win32::{Foundation::HWND, UI::{Accessibility::*, WindowsAndMessaging::*}};
        unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
        record_dock_event(if event == EVENT_SYSTEM_SWITCHSTART { "switch-start" } else { "switch-end" });
        SWITCHER_VISIBLE.store(event == EVENT_SYSTEM_SWITCHSTART, Ordering::Release);
        if event == EVENT_SYSTEM_SWITCHSTART {
            SWITCHER_RESTORE_REQUESTED.store(true, Ordering::Release);
            SWITCHER_ACTIVE.store(true, Ordering::Release);
        }
        wake_organizer();
    }
    unsafe {
        let hook = SetWinEventHook(EVENT_SYSTEM_SWITCHSTART, EVENT_SYSTEM_SWITCHEND, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        if hook.is_invalid() { eprintln!("[dock] Windows switcher observer unavailable; keeping native buttons"); return; }
        fn request_restore() {
            RESTORATION_PENDING.store(true,Ordering::Release);
            SWITCHER_ACTIVE.store(true,Ordering::Release);
            SWITCHER_RESTORE_REQUESTED.store(true,Ordering::Release);
            wake_organizer();
        }
        fn native_fallback() {
            SWITCHER_EVENTS_READY.store(false,Ordering::Release);
            request_restore();
        }
        let mut keyboard = match switcher_barrier::install(request_restore,native_fallback) {
            Ok(guard) => guard,
            Err(error) => { eprintln!("[dock] {error}"); let _ = UnhookWinEvent(hook); return; }
        };
        SWITCHER_EVENTS_READY.store(true, Ordering::Release);
        // A thread timer wakes this pump once a second, so a timeout fault (a busy PC
        // missed the 100 ms deadline) can recover here, between hook callbacks.
        let _ = SetTimer(None, 0, 1000, None);
        let mut faulted_since: Option<Instant> = None;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER && msg.hwnd.is_invalid() {
                if !switcher_barrier::faulted() { faulted_since = None; continue; }
                let since = *faulted_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_secs(30) && !SWITCHER_VISIBLE.load(Ordering::Acquire)
                    && !RESTORATION_PENDING.load(Ordering::Acquire) {
                    match switcher_barrier::recover_after_timeout(&mut keyboard) {
                        Ok(true) => {
                            faulted_since = None;
                            SWITCHER_EVENTS_READY.store(true, Ordering::Release);
                            record_dock_event("switcher-recovered");
                        }
                        Ok(false) => {}
                        Err(error) => { eprintln!("[dock] {error}"); faulted_since = Some(Instant::now()); }
                    }
                }
                continue;
            }
            let _ = TranslateMessage(&msg); DispatchMessageW(&msg);
        }
        SWITCHER_EVENTS_READY.store(false, Ordering::Release);
        SWITCHER_VISIBLE.store(false, Ordering::Release);
        let _ = UnhookWinEvent(hook);
    }
}

#[cfg(windows)]
fn taskbar_tracker(app: AppHandle) {
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindow};
    let mut pending: HashMap<(isize,bool), String> = HashMap::new();
    loop {
        let bars = native_taskbars();
        let mut removed = if let Ok(mut surfaces) = SURFACES.lock() {
            let alive = |s: &dock_surface::Surface| bars.contains(&s.taskbar)
                && unsafe { IsWindow(Some(HWND(s.hwnd as _))).as_bool() };
            let gone: Vec<_> = surfaces.iter().filter(|s| !alive(s)).map(|s| s.label.clone()).collect();
            surfaces.retain(alive);
            gone
        } else { vec![] };
        if let Ok(mut plans) = PAIRED_PLANS.lock() { if let Some(plans)=plans.as_mut() {plans.retain(|tb,_|bars.contains(tb));} }
        let gone: Vec<_> = pending.keys().filter(|(tb,_)| !bars.contains(tb)).copied().collect();
        for key in gone { if let Some(label) = pending.remove(&key) { removed.push(label); } }
        for label in removed { if let Some(w) = app.get_webview_window(&label) { let _ = w.destroy(); } }
        for tb in bars {
            let primary = unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok().is_some_and(|h| h.0 as isize == tb) };
            for left in [false,true] {
                // Retain an existing inactive sibling for cheap reuse, but create
                // one only after the geometry adapter has proved a paired fit.
                if left && paired_for(tb).is_none() {continue;}
                let exists = SURFACES.lock().map(|v| v.iter().any(|s| s.taskbar == tb && s.label.ends_with("-left")==left)).unwrap_or(true);
                if exists { continue; }
                let base = if primary { "taskbar".to_string() } else { format!("taskbar-{tb:x}") };
                let label = if left {format!("{base}-left")} else {base};
                let win = if let Some(w) = app.get_webview_window(&label) { Some(w) } else {
                    match WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html?view=strip".into()))
                        .title(app_label("dock")).decorations(false).transparent(true).always_on_top(true).skip_taskbar(true)
                        .resizable(false).shadow(false).focused(false).visible(false).inner_size(60.0, 48.0).build() {
                        Ok(w) => Some(w), Err(e) => { eprintln!("[dock] taskbar strip could not open: {e}"); None }
                    }
                };
                let Some(win) = win else { continue };
                pending.insert((tb,left), label.clone());
                make_noactivate(&win);
                let Ok(h) = win.hwnd() else { continue };
                if !unsafe { IsWindow(Some(HWND(h.0))).as_bool() } { continue; }
                let register_hwnd = h.0 as isize;
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                if app.run_on_main_thread(move || { let _ = tx.send(dock_lease::register_strip(HWND(register_hwnd as _))); }).is_err()
                    || !rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false) { continue; }
                if primary && !left { STRIP_HWND.store(h.0 as isize, Ordering::Release); }
                let mut surface=dock_surface::Surface::new(tb,h.0 as isize,label.clone());
                if let Some(pair)=paired_for(tb) {surface.required=true;surface.expected_generation=pair.generation;}
                if let Ok(mut surfaces) = SURFACES.lock() { surfaces.push(surface); }
                pending.remove(&(tb,left));
                let sh = h.0 as isize;
                std::thread::spawn(move || taskbar_surface_tracker(label, tb, sh));
            }
        }
        std::thread::sleep(Duration::from_millis(350));
    }
}
/// Commit a new logical partition only after every old hidden native button has
/// been restored. Reflow preserves that partition as Windows recenters its row.
#[cfg(windows)]
fn reconcile_pair(taskbar:isize,g:&dock_layout::TaskbarGeom,
    source:&mut Option<u64>) -> Option<dock_layout::PairedPlan> {
    let old=paired_for(taskbar);
    let groups=CANDIDATES.lock().ok().and_then(|c|c.as_ref().map(|c|c.groups.clone())).unwrap_or_default();
    let key=(groups,dock_cap());
    let signature=dock_layout::paired_candidate_signature(&key.0,key.1);
    let active=ORGANIZE.load(Ordering::Acquire) && !switcher_barrier::faulted();
    let paused=SWITCHER_ACTIVE.load(Ordering::Acquire) || SWITCHER_RESTORE_REQUESTED.load(Ordering::Acquire)
        || RESTORATION_PENDING.load(Ordering::Acquire) || switcher_barrier::session_token().pending();
    let candidate=if !active {None}
        else if old.is_some() && (paused || *source==Some(signature)) {
            old.as_ref().and_then(|p|dock_layout::reflow_pair(p,g,uptime_millis()))
        } else if paused {return old.and_then(|p|dock_layout::reflow_pair(&p,g,uptime_millis()))}
        else {dock_layout::runtime_paired_plan(&key.0,g,key.1,uptime_millis())};
    let generation=|p:&Option<dock_layout::PairedPlan>|p.as_ref().map(|p|p.generation);
    let changed=generation(&candidate)!=generation(&old);
    if changed && switcher_barrier::metrics().hidden {
        LAYOUT_RESTORE_REQUESTED.store(true,Ordering::Release);
        RESTORE_WRITER_AT[1].store(uptime_millis()+1,Ordering::Relaxed);
        // Do not place stale spans over newly moved native controls.
        return old.and_then(|p|dock_layout::reflow_pair(&p,g,uptime_millis()));
    }
    if let Ok(mut plans)=PAIRED_PLANS.lock() {
        let plans=plans.get_or_insert_with(HashMap::new);
        if let Some(ref plan)=candidate {plans.insert(taskbar,plan.clone());}else{plans.remove(&taskbar);}
        // Same lock order as publication: plan then surfaces, never the reverse.
        if let Ok(mut surfaces)=SURFACES.lock() {
            for surface in surfaces.iter_mut().filter(|s|s.taskbar==taskbar) {
                let required=candidate.is_some() || !surface.label.ends_with("-left");
                let expected=generation(&candidate).unwrap_or(0);
                if surface.required!=required || surface.expected_generation!=expected {
                    surface.rendered.clear();surface.rendered_at=None;surface.shown=false;
                }
                surface.required=required;surface.expected_generation=expected;
            }
        }
    }
    if !paused {*source=Some(signature);}
    candidate
}
#[cfg(windows)]
fn strip_placement_applied(hwnd:windows::Win32::Foundation::HWND,taskbar:windows::Win32::Foundation::HWND,position:&dock_surface::Placement)->bool {
    use windows::Win32::{Foundation::RECT,UI::WindowsAndMessaging::{GetWindowRect,IsWindowVisible}};
    let mut actual=RECT::default();
    unsafe {IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd,&mut actual).is_ok()
        && position.matches_native_rect((actual.left,actual.top,actual.right,actual.bottom))
        && !taskbar_covers_strip(hwnd,taskbar)}
}
/// Times the tracker found its taskbar above the strip and raised the strip again.
static STRIP_RAISES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(windows)]
fn taskbar_covers_strip(strip:windows::Win32::Foundation::HWND,taskbar:windows::Win32::Foundation::HWND)->bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow,GW_HWNDPREV};
    let above=std::iter::successors(unsafe{GetWindow(strip,GW_HWNDPREV)}.ok(),|h|unsafe{GetWindow(*h,GW_HWNDPREV)}.ok())
        .take_while(|h|!h.is_invalid()).map(|h|h.0 as isize);
    dock_surface::taskbar_above(above,taskbar.0 as isize)
}

#[cfg(windows)]
fn taskbar_surface_tracker(label: String, taskbar: isize, strip: isize) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, APPBARDATA};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let left=label.ends_with("-left");
        if let Ok(mut list) = TRACKER_THREADS.lock() { list.push(std::thread::current()); }
        // UI Automation calls into Explorer, which can stall for hundreds of ms while it
        // animates the bar. Measure on a helper thread so placement never waits on it.
        let measurer=(!left).then(|| GeometryMeasurer::spawn(taskbar));
        let mut geom = dock_layout::TaskbarGeom::default();
        let mut source=None;
        let mut last_uia = Instant::now() - Duration::from_secs(10);
        let mut last = (i32::MIN, i32::MIN, 0u32, 0u32, false, false);
        let mut was_retracted=false;
        let shell_clock = Instant::now();
        let mut shell_refresh = dock_surface::ShellRefresh::default();
        let mut pace = dock_surface::Pace::Millis(80);
        let (mut last_edges, mut moved_at) = ((i32::MIN, i32::MIN), Instant::now() - Duration::from_secs(10));
        let (mut auto_hide, mut auto_hide_at) = (false, Instant::now() - Duration::from_secs(10));
        loop {
            match pace {
                // One pass per composed frame keeps the strip on the moving bar.
                dock_surface::Pace::Frame => if DwmFlush().is_err() { std::thread::sleep(Duration::from_millis(8)); },
                dock_surface::Pace::Millis(ms) => std::thread::park_timeout(Duration::from_millis(ms)),
            }
            let hwnd = HWND(strip as _);
            let tb = HWND(taskbar as _);
            if !IsWindow(Some(tb)).as_bool() || !IsWindow(Some(hwnd)).as_bool() { break; }
            let mut r = RECT::default();
            if GetWindowRect(tb, &mut r).is_err() { continue; }
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(MonitorFromWindow(tb, MONITOR_DEFAULTTOPRIMARY), &mut mi).as_bool() { continue; }
            let dpi = GetDpiForWindow(tb);
            let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
            let native_height=(r.bottom-r.top).max(0);
            let visible_height=(r.bottom.min(mi.rcMonitor.bottom)-r.top.max(mi.rcMonitor.top)).max(0);
            let tb_visible=IsWindowVisible(tb).as_bool() && native_height>0 && visible_height>=native_height/2
                && r.right-r.left>native_height;
            let window_visible=IsWindowVisible(tb).as_bool();
            let on_screen=dock_surface::bar_on_screen(window_visible,native_height,r.right-r.left,visible_height);
            // Off screen or sliding: any part of a real bar beyond its monitor.
            let retracted=window_visible && native_height>0 && r.right-r.left>native_height && visible_height<native_height;
            if (r.top,r.bottom)!=last_edges { moved_at=Instant::now(); last_edges=(r.top,r.bottom); }
            let moving=moved_at.elapsed()<Duration::from_millis(350);
            if auto_hide_at.elapsed()>Duration::from_secs(2) {
                let mut data=APPBARDATA{cbSize:std::mem::size_of::<APPBARDATA>() as u32,..Default::default()};
                auto_hide=SHAppBarMessage(ABM_GETSTATE,&mut data) & 1 != 0; // ABS_AUTOHIDE
                auto_hide_at=Instant::now();
            }
            let mut cursor=windows::Win32::Foundation::POINT::default();
            let has_cursor=GetCursorPos(&mut cursor).is_ok();
            let over_bar=has_cursor && cursor.x>=r.left && cursor.x<r.right && cursor.y>=r.top.max(mi.rcMonitor.top) && cursor.y<mi.rcMonitor.bottom;
            let at_edge=has_cursor && retracted && cursor.x>=r.left && cursor.x<r.right && mi.rcMonitor.bottom-cursor.y<=3;
            pace=dock_surface::tracker_pace(moving, visible_height>0 && visible_height<native_height, at_edge,
                auto_hide && visible_height>=native_height && !over_bar);
            let fullscreen = foreground_covers_taskbar_monitor(tb);
            let shell_surface = foreground_is_shell_surface(GetForegroundWindow());
            let tracking=dock_lease::held() && (!STRIP_HIDDEN.load(Ordering::Acquire) || RESTORATION_PENDING.load(Ordering::Acquire));
            let stale=geom.measured_at.is_none_or(|at|uptime_millis().saturating_sub(at)>700);
            // While a switcher has the apps' own buttons back, keep the strip exactly where it
            // was: measuring now would jump it right, then back when the apps regroup.
            let switching=switcher_session_open();
            if let Some(m)=measurer.as_ref() {
                // A failed provider leaves the old timestamp to expire. It
                // cannot turn guessed bounds into fresh hide authorization.
                if let Some(measured)=m.take() { if !switching {geom=measured;} }
                // Measure a settled, fully shown bar only; a sliding bar keeps the last reading.
                if tracking && visible_height>=native_height && tb_visible && !moving && !switching
                    && last_uia.elapsed() > Duration::from_millis(if stale {110}else{350}) {
                    last_uia=Instant::now();
                    m.request((r.left,r.top,r.right,r.bottom),scale);
                }
            } else if left {
                // Siblings share one provider reading and physical coordinate frame.
                if let Some(g)=SURFACES.lock().ok().and_then(|v|v.iter().find(|s|s.taskbar==taskbar && !s.label.ends_with("-left")).and_then(|s|s.geometry.clone())) {geom=g;}
            }
            let g=dock_layout::TaskbarGeom{left:r.left,right:r.right,scale,..geom.clone()};
            let pair=if left {paired_for(taskbar).and_then(|p|dock_layout::reflow_pair(&p,&g,uptime_millis()))}
                else {reconcile_pair(taskbar,&g,&mut source)};
            let report=SURFACES.lock().ok().and_then(|v|v.iter().find(|s|s.label==label).cloned());
            let Some(report)=report else {break};
            let paired=paired_for(taskbar).is_some();
            let span=if let Some(ref p)=pair {if left {p.left_span}else{p.right_span}}
                else {dock_layout::free_span(&g)};
            let available=((i64::from(span.limit)-i64::from(span.x)).max(0) as f64/scale).floor().clamp(0.0,1800.0) as u32;
            let position=if pair.is_some() {
                dock_surface::Placement{x:span.x,y:r.top,width:(span.limit-span.x).max(0),height:native_height,fits:true,shelf:false}
            } else {dock_surface::place_in_taskbar(r.left,r.top,r.right,r.bottom,span.x,span.limit,scale,report.width)};
            let measured=g.measured_at.is_some_and(|at|uptime_millis().saturating_sub(at)<=dock_layout::PAIRED_GEOMETRY_MAX_AGE_MS);
            let reusable=dock_surface::geometry_reusable(geom.measured_at,(geom.left,geom.right),(r.left,r.right),geom.scale,scale);
            let usable=(measured || reusable) && report.required && (!paired || pair.is_some()) && (!left || pair.is_some());
            let hidden=STRIP_HIDDEN.load(Ordering::Acquire);
            let held=dock_lease::held();
            let restoring=RESTORATION_PENDING.load(Ordering::Acquire);
            let requested=strip_display_requested(hidden,held,restoring);
            // A brief UIA delay during auto-hide must not blank an otherwise safe menu.
            // This is display-only: all_taskbars_covered separately requires fresh
            // timestamp, actual physical placement and acknowledged generation.
            let last_menu = dock_surface::can_reuse_menu(!left && !paired && report.required && report.rendered.is_empty(),
                report.width, (geom.left,geom.right), (r.left,r.right), geom.scale, scale,
                geom.measured_at.map(|at|uptime_millis().saturating_sub(at)));
            let show=(usable || last_menu) && dock_surface::strip_visible(on_screen,fullscreen,position.fits,requested);
            if report.required && report.shown!=show {
                if let Some(capture)=HEALTH_CAPTURE.get() {
                    capture.emit(json!({"kind":"surface_visibility","at_ms":uptime_millis(),"label":label,
                        "shown":show,"previous_shown":report.shown,
                        "inputs":{"measured":measured,"required":report.required,"paired":paired,"pair_present":pair.is_some(),
                            "left":left,"taskbar_visible":tb_visible,"fullscreen":fullscreen,"fits":position.fits,
                            "hidden":hidden,"lease_held":held,"restoring":restoring,"requested":requested},
                        "position":{"x":position.x,"y":position.y,"width":position.width,"height":position.height},
                        "requested_width_css":report.width,"available_css":available,"shell_surface":shell_surface}));
                }
            }
            let now_ms=uptime_millis();
            let parked_until=dock_surface::next_parked_until(report.parked_until,retracted,was_retracted,now_ms);
            was_retracted=retracted;
            let parked=!show && now_ms<parked_until;
            if report.required && !show && !parked && switcher_barrier::metrics().hidden {
                LAYOUT_RESTORE_REQUESTED.store(true,Ordering::Release);
                RESTORE_WRITER_AT[2].store(uptime_millis()+1,Ordering::Relaxed);
            }
            if let Ok(mut surfaces)=SURFACES.lock() {
                if let Some(s)=surfaces.iter_mut().find(|s|s.label==label) {s.shown=show;s.shelf=false;s.room=available;s.geometry=Some(g);s.parked_until=parked_until;}
                let required:Vec<_>=surfaces.iter().filter(|s|s.required).collect();
                let visible=!required.is_empty() && required.iter().all(|s|s.display_ok(now_ms));
                AVAIL_CSS.store(required.iter().map(|s|s.room).min().unwrap_or(0),Ordering::Relaxed);
                STRIP_FITS.store(visible,Ordering::Relaxed);STRIP_SHOWN.store(visible,Ordering::Relaxed);
                TB_VISIBLE.store(tb_visible,Ordering::Relaxed);
            }
            LAYOUT_CSS.store(available, Ordering::Relaxed);
            let (x,y,w,h)=(position.x,position.y,position.width as u32,position.height as u32);
            let state=(x,y,w,h,show,shell_surface);
            let refresh=shell_refresh.update(shell_surface,shell_clock.elapsed().as_millis() as u64);
            let placed=!show || strip_placement_applied(hwnd,tb,&position);
            // WM_DPICHANGED may apply a suggested resize after our asynchronous
            // move. Verify physical output, not just the previous request.
            // A click on the taskbar raises it over the unchanged strip; that
            // also counts as not placed, so the strip comes back on top.
            if state==last && !refresh && placed {continue;}
            if state==last && !refresh && show {STRIP_RAISES.fetch_add(1,Ordering::Relaxed);}
            last=state;
            if show {
                let _=SetWindowPos(hwnd,Some(HWND_TOPMOST),x,y,w as i32,h as i32,SWP_NOACTIVATE|SWP_SHOWWINDOW|SWP_ASYNCWINDOWPOS);
            }else{let _=ShowWindowAsync(hwnd,SW_HIDE);}
        }
        drop(measurer);
    }
}

/// One UI Automation reader per taskbar, on its own MTA thread. The tracker posts the
/// latest bar bounds and picks up finished readings without ever waiting on Explorer.
#[cfg(windows)]
struct GeometryMeasurer {
    slot: std::sync::Arc<(Mutex<MeasureSlot>, std::sync::Condvar)>,
}
#[cfg(windows)]
#[derive(Default)]
struct MeasureSlot { want: Option<((i32,i32,i32,i32), f64)>, done: Option<dock_layout::TaskbarGeom>, quit: bool }
#[cfg(windows)]
impl GeometryMeasurer {
    fn spawn(taskbar: isize) -> Self {
        let slot = std::sync::Arc::new((Mutex::new(MeasureSlot::default()), std::sync::Condvar::new()));
        let worker = slot.clone();
        let _ = std::thread::Builder::new().name("dock-uia-measure".into()).spawn(move || unsafe {
            use windows::Win32::{Foundation::{HWND, RECT}, System::Com::*, UI::Accessibility::*};
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let uia: Option<IUIAutomation> = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
            let (lock, wake) = &*worker;
            loop {
                let job = {
                    let Ok(mut s) = lock.lock() else { break };
                    while s.want.is_none() && !s.quit {
                        match wake.wait_timeout(s, Duration::from_millis(500)) { Ok((next, _)) => s = next, Err(_) => return }
                    }
                    if s.quit { break; }
                    s.want.take()
                };
                let (Some(u), Some(((l, t, r, b), scale))) = (uia.as_ref(), job) else { continue };
                if let Ok(g) = taskbar_geometry::measure(u, HWND(taskbar as _), RECT { left: l, top: t, right: r, bottom: b }, scale, uptime_millis()) {
                    if let Ok(mut s) = lock.lock() { s.done = Some(g); }
                }
            }
            drop(uia);
            if initialized { CoUninitialize(); }
        });
        Self { slot }
    }
    fn request(&self, bounds: (i32,i32,i32,i32), scale: f64) {
        if let Ok(mut s) = self.slot.0.lock() { s.want = Some((bounds, scale)); self.slot.1.notify_one(); }
    }
    fn take(&self) -> Option<dock_layout::TaskbarGeom> { self.slot.0.lock().ok().and_then(|mut s| s.done.take()) }
}
#[cfg(windows)]
impl Drop for GeometryMeasurer {
    fn drop(&mut self) { if let Ok(mut s) = self.slot.0.lock() { s.quit = true; self.slot.1.notify_one(); } }
}

#[cfg(windows)]
unsafe fn foreground_covers_taskbar_monitor(tb: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let fg = GetForegroundWindow();
    if fg.is_invalid() || fg == tb { return false; }
    if foreground_is_shell_surface(fg) { return false; }
    let mut pid = 0u32;
    GetWindowThreadProcessId(fg, Some(&mut pid));
    if pid == std::process::id() { return false; }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(fg, &mut cls) as usize;
    let class = String::from_utf16_lossy(&cls[..n.min(cls.len())]);
    if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class.as_str()) { return false; }
    let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    if mon != MonitorFromWindow(tb, MONITOR_DEFAULTTONEAREST) { return false; }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(mon, &mut mi).as_bool() { return false; }
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r).is_err() { return false; }
    let m = mi.rcMonitor;
    // On a monitor using auto-hide, a normal maximized browser can have
    // an invisible resize border outside all four screen edges. Do not
    // mistake that for an exclusive or borderless fullscreen surface.
    let style=GetWindowLongW(fg,GWL_STYLE) as u32;
    dock_surface::covers_monitor((r.left,r.top,r.right,r.bottom),
        (m.left,m.top,m.right,m.bottom),IsZoomed(fg).as_bool(),
        style & (WS_CAPTION.0 | WS_THICKFRAME.0) != 0)
}
#[cfg(windows)]
unsafe fn foreground_is_shell_surface(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::core::PWSTR;
    use windows::Win32::{Foundation::CloseHandle, System::Threading::{OpenProcess,QueryFullProcessImageNameW,PROCESS_QUERY_LIMITED_INFORMATION,PROCESS_NAME_WIN32}, UI::WindowsAndMessaging::GetWindowThreadProcessId};
    if hwnd.is_invalid() { return false; }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd,Some(&mut pid));
    thread_local! { static LAST: std::cell::RefCell<Option<(isize,u32,bool)>> = const { std::cell::RefCell::new(None) }; }
    if let Some(result) = LAST.with(|last| last.borrow().filter(|(h,p,_)| *h == hwnd.0 as isize && *p == pid).map(|(_,_,result)| result)) { return result; }
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,false,pid) else {
        LAST.with(|last| *last.borrow_mut() = Some((hwnd.0 as isize,pid,false)));
        return false;
    };
    let mut buffer = [0u16;1024];
    let mut size = buffer.len() as u32;
    let success = QueryFullProcessImageNameW(process,PROCESS_NAME_WIN32,PWSTR(buffer.as_mut_ptr()),&mut size).is_ok();
    let _ = CloseHandle(process);
    let mut class = [0u16;128];
    let class_len = windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd,&mut class).max(0) as usize;
    let class = String::from_utf16_lossy(&class[..class_len.min(class.len())]);
    let result = success && std::env::var("SystemRoot").is_ok_and(|root| {
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        dock_surface::shell_surface_path(&path,&root) || dock_surface::task_view_surface(&path,&root,&class)
    });
    LAST.with(|last| *last.borrow_mut() = Some((hwnd.0 as isize,pid,result)));
    result
}

#[cfg(windows)]
fn make_noactivate(win: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;
    if let Ok(h) = win.hwnd() {
        let hwnd = HWND(h.0 as _);
        unsafe { let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE); SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize); }
    }
}

fn set_autostart() {
    if let Ok(exe) = std::env::current_exe() {
        let val = format!("\"{}\" --background", exe.display());
        let mut cmd = Command::new("reg.exe");
        let run_key = APP.run_key().unwrap_or(profile().run_key());
        cmd.args(["add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", run_key, "/t", "REG_SZ", "/d", &val, "/f"]);
        #[cfg(windows)]
        no_window(&mut cmd);
        let _ = cmd.status();
    }
}

// ----------------------------------------------------------------------------- dock on/off (tray icon)
/// The "Dock" switch in the tray icon's menu (Windows' hidden-icons area). Off: every app goes back to the
/// normal taskbar and the strip disappears. On: folders come back. Remembered in %APPDATA%\UltraSuite\dock.txt.
static DOCK_ITEM: Mutex<Option<tauri::menu::CheckMenuItem<tauri::Wry>>> = Mutex::new(None);

/// "Show up to N apps" (the owner's cap): the first N apps get their own button in the strip, the rest go into
/// folders. Automatic (no cap) groups every category with two or more apps. Saved in %APPDATA%\UltraSuite\dock_apps.txt
/// as "auto" or a number from 0 to 30.
pub const CAP_MAX: u32 = 30;
static DOCK_CAP: AtomicU32 = AtomicU32::new(u32::MAX);
fn dock_cap() -> Option<usize> { let c = DOCK_CAP.load(Ordering::Relaxed); (c != u32::MAX).then_some(c as usize) }
fn parse_cap(text: &str) -> Option<u32> { text.trim().parse::<u32>().ok().map(|n| n.min(CAP_MAX)) }
fn load_dock_cap() {
    let saved = std::fs::read_to_string(appdata("dock_apps.txt")).ok().and_then(|t| parse_cap(&t));
    DOCK_CAP.store(saved.unwrap_or(u32::MAX), Ordering::Relaxed);
}
#[tauri::command]
fn set_dock_cap(cap: Option<u32>) -> Result<Value, String> {
    let c = cap.map(|n| n.min(CAP_MAX));
    let path = appdata("dock_apps.txt");
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    std::fs::write(path, c.map(|n| n.to_string()).unwrap_or_else(|| "auto".into())).map_err(|e| format!("Could not save app count: {e}"))?;
    DOCK_CAP.store(c.unwrap_or(u32::MAX), Ordering::Release);
    Ok(json!({ "cap": c }))
}

#[tauri::command]
fn dock_cap_info() -> Value { json!({ "cap": dock_cap(), "shown":individual_apps_now() }) }
fn individual_apps_now() -> usize {
    let taskbar = SURFACES.lock().ok().and_then(|surfaces|surfaces.iter().find(|s|s.label == "taskbar").map(|s|s.taskbar));
    if let Some(pair) = taskbar.and_then(paired_for) {
        return pair.left.items.iter().chain(pair.right.items.iter()).filter(|item|!item.folder).count();
    }
    let snapshot = SNAPSHOT.lock().map(|s|s.clone()).unwrap_or_default();
    let width = SURFACES.lock().ok().and_then(|v| v.iter().find(|s| s.required).and_then(|s| s.geometry.as_ref().and_then(|g| g.button_width_css)));
    strip_plan(&snapshot,AVAIL_CSS.load(Ordering::Acquire),width)["items"].as_array()
        .map(|items|items.iter().filter(|item|item["folder"] == false).count()).unwrap_or(0)
}

#[cfg(test)]
mod cap_tests {
    #[test]
    fn saved_cap_parses_and_clamps() {
        assert_eq!(super::parse_cap("5"), Some(5));
        assert_eq!(super::parse_cap(" 10\r\n"), Some(10));
        assert_eq!(super::parse_cap("99"), Some(super::CAP_MAX));
        assert_eq!(super::parse_cap("auto"), None);
        assert_eq!(super::parse_cap(""), None);
        assert_eq!(super::parse_cap("-3"), None);
    }
}

fn dock_saved_on() -> bool {
    // Public starts with the Dock on, Dev with it off (only one Dock should manage the taskbar)
    std::fs::read_to_string(appdata("dock.txt")).map(|s| s.trim() != "off")
        .unwrap_or(profile().capabilities().dock_enabled_by_default)
}

/// The user turned the Dock on or off (tray, hub, strip menu, shortcut). Turning it on also asks the other edition's
/// Dock to turn itself off and hand the taskbar over.
fn set_dock_enabled(on: bool) {
    if on { dock_lease::request_taskbar(profile().edition()); }
    set_dock_enabled_local(on);
}

static BUNDLE_TRAY: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
fn set_dock_enabled_local(on: bool) {
    if let Some(handle) = BUNDLE_TRAY.get() {
        if let Some(tray) = handle.tray_by_id(App::Dock.tray_id()) { let _ = tray.set_visible(on); }
    }
    if !on { RESTORATION_PENDING.store(true, Ordering::Release); }
    ORGANIZE.store(on, Ordering::Release);    // off: the organizer gives every button back
    STRIP_HIDDEN.store(!on, Ordering::Release);
    let _ = std::fs::write(appdata("dock.txt"), if on { "on" } else { "off" });
    if let Ok(g) = DOCK_ITEM.lock() { if let Some(item) = g.as_ref() { let _ = item.set_checked(on); } }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    if APP == App::Suite && !profile().is_dev() {
        let _ = BUNDLE_TRAY.set(app.handle().clone());
        for target in [App::Sentinel, App::Alarm, App::Dock] { build_app_tray(app, target)?; }
        return Ok(());
    }
    build_app_tray(app, APP)
}

fn build_app_tray(app: &tauri::App, target: App) -> tauri::Result<()> {
    use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    let bundled = APP == App::Suite && target != App::Suite;
    let product = if bundled { app_label(target.key()) } else { product_name() };
    // Each app's tray lists only its own entries: Code Red Alarm and PC Sentinel have no Dock items, the Dock has no apps.
    let mut items: Vec<Box<dyn IsMenuItem<tauri::Wry>>> = Vec::new();
    for item in target.tray_items() {
        if bundled && matches!(item, TrayItem::Quit) {
            items.push(Box::new(MenuItem::with_id(app, "hub", "Open Ultra Suite", true, None::<&str>)?));
            items.push(Box::new(MenuItem::with_id(app, "quit", "Quit all Ultra Suite apps", true, None::<&str>)?));
            continue;
        }
        match item {
            TrayItem::DockToggle => {
                let dock = CheckMenuItem::with_id(app, "dock", "Dock", true, dock_saved_on(), None::<&str>)?;
                if let Ok(mut g) = DOCK_ITEM.lock() { *g = Some(dock.clone()); }
                items.push(Box::new(dock));
            }
            TrayItem::DockSettings => items.push(Box::new(MenuItem::with_id(app, "docksettings", format!("{} settings", app_label("dock")), true, None::<&str>)?)),
            TrayItem::Hub => items.push(Box::new(MenuItem::with_id(app, "hub", format!("Open {product}"), true, None::<&str>)?)),
            TrayItem::Sentinel => items.push(Box::new(MenuItem::with_id(app, "sentinel", format!("Open {}", app_label("sentinel")), true, None::<&str>)?)),
            TrayItem::Alarm => items.push(Box::new(MenuItem::with_id(app, "alarm", format!("Open {}", app_label("alarm")), true, None::<&str>)?)),
            TrayItem::Separator => items.push(Box::new(PredefinedMenuItem::separator(app)?)),
            TrayItem::Quit => items.push(Box::new(MenuItem::with_id(app, "quit", format!("Quit {product}"), true, None::<&str>)?)),
        }
    }
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = items.iter().map(|item| item.as_ref()).collect();
    let menu = Menu::with_items(app, &refs)?;
    let icon: &[u8] = match target { App::Alarm => art::ALARM, App::Sentinel => art::SENTINEL, App::Dock => art::DOCK, App::Suite => art::TRAY };
    let builder = TrayIconBuilder::with_id(target.tray_id())
        .icon(tauri::image::Image::from_bytes(icon)?)
        .tooltip(format!("{} v{}", product, env!("CARGO_PKG_VERSION")))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            use tauri::tray::{TrayIconEvent, MouseButton, MouseButtonState};
            if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                open_view(tray.app_handle(), target.primary_view());
            }
        });
    // Menu events are global in Tauri. Register the handler only once.
    let builder = if bundled && target != App::Sentinel { builder } else { builder.on_menu_event(|app, event| match event.id().as_ref() {
            "dock" if APP.runs_dock() => set_dock_enabled(STRIP_HIDDEN.load(Ordering::Relaxed)),  // hidden now: turn it on, and the reverse
            "hub" => open_view(app, "hub"),
            "docksettings" => open_view(app, "docksettings"),
            "sentinel" => open_view(app, "sentinel"),
            "alarm" => open_view(app, "alarm"),
            "quit" => quit(app.clone()),
            _ => {}
        }) };
    let tray = builder.build(app)?;
    if bundled && target == App::Dock { tray.set_visible(dock_saved_on())?; }
    Ok(())
}

fn handle_args(app: &AppHandle, args: &[String]) {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if APP.runs_dock() && args.iter().any(|a| a == "--dock-diagnostics") {
        DIAGNOSTIC_EPOCH.fetch_add(1,Ordering::AcqRel);
        let app = app.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(1200)); if let Err(error) = write_dock_diagnostics(&app) { eprintln!("[dock] diagnostic snapshot: {error}"); } });
        return;
    }
    if args.iter().any(|a| a == "--restore-taskbar") {
        if !APP.runs_dock() { return; } // Code Red Alarm and PC Sentinel never change the taskbar
        set_dock_enabled(false);
        #[cfg(windows)]
        restore_all();
        return; // restore buttons without quitting the core or touching alarms
    }
    if let Some(v) = get("--open") { open_view(app, APP.route_open_arg(&v)); }
    if let Some(k) = get("--event") { std::thread::spawn(move || { post_event(&k, None, None); }); }
    if APP.runs_dock() && args.iter().any(|a| a == "--show-dock") { set_dock_enabled(true); open_dock_settings_window(app, false); }
    if args.iter().any(|a| a == "--quit") {
        // clean shutdown (the Dock puts every tucked-away taskbar button back first)
        shutdown();
        app.exit(0);
    }
}

#[cfg(windows)]
fn restore_from_last_run() {
    use windows::Win32::System::Com::*;
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    RESTORATION_PENDING.store(true, Ordering::Release);
    if let Err(e) = native_groups::recover_previous() { eprintln!("[dock] earlier folder buttons: {e}"); }
    if let Some(t) = taskbar_list() {
        match recovery::recover_previous(&t) {
            Ok(()) => { RESTORATION_PENDING.store(false, Ordering::Release); }
            Err(e) => eprintln!("[dock] startup recovery remains pending: {e}"),
        }
    } else { eprintln!("[dock] startup recovery remains pending: taskbar interface unavailable"); }
}

fn run_survey() {
    tauri::Builder::default()
        .setup(|app| {
            WebviewWindowBuilder::new(app, "survey", WebviewUrl::App("index.html?view=survey".into()))
                .title(format!("Uninstall {}", product_name())).inner_size(520.0, 640.0).resizable(false).center().always_on_top(true).build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![send_event, quit])
        .run(tauri::generate_context!())
        .expect("survey");
}

// A separate first-install choice, never inferred from saved device consent.
fn send_referral(choice: &str) {
    if !profile().capabilities().production_telemetry_allowed || !COLLECTOR.starts_with("https://") { return; }
    let Some(reason) = choice.parse::<usize>().ok().and_then(|i| ["friend", "search", "video", "reddit", "social", "github", "other"].get(i).copied()) else { return; };
    let body = json!({"type":"referral", "app":APP.key(), "version":env!("CARGO_PKG_VERSION"), "reason":reason});
    let mut cmd = Command::new("powershell.exe");
    cmd.env("APP_SURVEY_URL", COLLECTOR).env("APP_SURVEY_PAYLOAD", body.to_string())
       .args(["-NoProfile", "-NonInteractive", "-Command", "Invoke-RestMethod -Method Post -TimeoutSec 8 -Uri $env:APP_SURVEY_URL -MaximumRedirection 0 -ContentType 'application/json' -Body $env:APP_SURVEY_PAYLOAD | Out-Null"]);
    #[cfg(windows)]
    no_window(&mut cmd);
    let _ = cmd.status();
}

fn main() {
    // Phase 1 declares Dev identities, but legacy runtime integration is pending.
    if cfg!(feature = "dev-edition") && !edition::runtime_ready() {
        eprintln!("Ultra Suite (Dev): Dev runtime integration not ready; no runtime was started.");
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--referral") {
        if let Some(choice) = args.get(2) { send_referral(choice); }
        return;
    }
    if args.iter().any(|a| a == "--uninstall-survey") { run_survey(); return; }
    #[cfg(windows)]
    if let Some(i) = args.iter().position(|a| a == "--guard") {
        // Only an app with a Dock starts a guard, so only it restores a dead owner's taskbar buttons.
        if !APP.runs_dock() { return; }
        if let (Some(pid), Some(started)) = (args.get(i + 1).and_then(|p| p.parse().ok()), args.get(i + 2).and_then(|p| p.parse().ok())) {
            run_guard(recovery::Owner { pid, started });
        }
        return;
    }
    #[cfg(windows)]
    wait_for_old_copy(&args);
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        // The single-instance lock follows the bundle identifier, so each standalone app is its own instance.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let rest: Vec<String> = argv.into_iter().skip(1).collect();
            if rest.is_empty() { open_view(app, APP.primary_view()); } else { handle_args(app, &rest); }
        }))
        .setup(move |app| {
            let handle = app.handle().clone();
            if APP.runs_dock() {
                let strip = WebviewWindowBuilder::new(app, "taskbar", WebviewUrl::App("index.html?view=strip".into()))
                    .title(app_label("dock")).decorations(false).transparent(true).always_on_top(true).skip_taskbar(true)
                    .resizable(false).shadow(false).focused(false).visible(false).inner_size(60.0, 48.0)
                    .on_page_load(|_, payload| {
                        let mut url = payload.url().clone();
                        url.set_path("/starting.html");url.set_query(None);url.set_fragment(None);
                        let _ = STARTUP_URL.set(url);
                    }).build()?;
                #[cfg(windows)]
                make_noactivate(&strip);
                if let Ok(h) = strip.hwnd() {
                    #[cfg(windows)]
                    if !dock_lease::register_strip(windows::Win32::Foundation::HWND(h.0)) { eprintln!("[dock] lease capability registration failed; grouping blocked"); }
                    STRIP_HWND.store(h.0 as isize, Ordering::Relaxed);
                }
                if !dock_saved_on() { ORGANIZE.store(false, Ordering::Relaxed); STRIP_HIDDEN.store(true, Ordering::Relaxed); }
                load_dock_cap();
            } else {
                // Code Red Alarm and PC Sentinel: no strip, organizer or taskbar state at all.
                ORGANIZE.store(false, Ordering::Relaxed);
                STRIP_HIDDEN.store(true, Ordering::Relaxed);
            }
            if let Err(e) = build_tray(app) { println!("[tray] not available: {e}"); }
            // only the installed app registers itself to start with Windows (a dev build must never take over that entry)
            if !cfg!(debug_assertions) { set_autostart(); }
            #[cfg(windows)]
            if !cfg!(debug_assertions) { std::thread::spawn(fix_shortcut_ids); }
            if APP.spawns_core() {
                let h1 = handle.clone();
                std::thread::spawn(move || ensure_core(&h1));
            }
            #[cfg(windows)]
            if APP.runs_dock() {
                let h2 = handle.clone();
                std::thread::spawn(move || taskbar_tracker(h2));
                spawn_guard();
                std::thread::spawn(switcher_events);
                std::thread::spawn(organizer_loop);
                let watchdog_app = handle.clone();
                std::thread::spawn(move || watchdog(watchdog_app));
            }
            let workers = launch::BackgroundWorkers::for_app(edition::current().expect("validated edition"), APP);
            if workers.alarm_watch {
                let h3 = handle.clone();
                std::thread::spawn(move || alarm_watch(h3));
            }
            if APP.spawns_core() {
                let h4 = handle.clone();
                std::thread::spawn(move || core_supervisor(h4));
            }
            if workers.update_notifier {
                let h5 = handle.clone();
                std::thread::spawn(move || update_notifier(h5));
            }
            #[cfg(windows)]
            if workers.wake_timer { std::thread::spawn(alarm_wake_timer); }
            std::thread::spawn(|| loop {
                let stamp = appdata("last_heartbeat.txt");
                let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let last: u64 = std::fs::read_to_string(&stamp).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
                if now.saturating_sub(last) >= 86_400 && post_event("heartbeat", None, None) { let _ = std::fs::write(&stamp, now.to_string()); }
                std::thread::sleep(Duration::from_secs(3600));
            });
            let rest: Vec<String> = args.iter().skip(1).cloned().collect();
            if !rest.iter().any(|a| a == "--background") {
                if rest.is_empty() { open_view(&handle, APP.primary_view()); } else { handle_args(&handle, &rest); }
            }
            Ok(())
        });
    // Each app exposes only its own commands: Code Red Alarm and PC Sentinel get no Dock or hub commands, and the
    // Dock gets no hub launcher for other apps or editions.
    let builder = match APP {
        App::Suite => builder.on_menu_event(handle_dock_menu)
            .invoke_handler(tauri::generate_handler![get_windows, activate, app_button_click, set_organize, get_icon, set_strip_width, open_config, quit, open_app_view, send_event, hub_info, hub_set_dock, set_dock_cap, dock_cap_info, edition_info, launch_edition, open_dock_settings, open_dock_editor, dock_editor_event, show_app_menu, dock_settings_get, dock_settings_save, dock_settings_reset, show_dock_menu, close_dock_menu]),
        App::Dock => builder.on_menu_event(handle_dock_menu)
            .invoke_handler(tauri::generate_handler![get_windows, activate, app_button_click, set_organize, get_icon, set_strip_width, open_config, quit, open_app_view, send_event, hub_set_dock, set_dock_cap, dock_cap_info, edition_info, open_dock_settings, open_dock_editor, dock_editor_event, show_app_menu, dock_settings_get, dock_settings_save, dock_settings_reset, show_dock_menu, close_dock_menu]),
        App::Alarm | App::Sentinel => builder
            .invoke_handler(tauri::generate_handler![quit, open_app_view, send_event, edition_info]),
    };
    builder
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|_app, e| {
            match e {
                tauri::RunEvent::ExitRequested { api, code, .. } => { if code.is_none() { api.prevent_exit(); } }
                tauri::RunEvent::Exit => {
                    #[cfg(windows)]
                    if APP.runs_dock() { restore_all(); }
                }
                _ => {}
            }
        });
}
