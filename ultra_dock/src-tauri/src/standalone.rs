//! Which public app this binary is: the existing Suite, or one standalone app.
//!
//! Selected at compile time by `ULTRASUITE_APP` (`dock`, `alarm`, `sentinel`; unset or empty = Suite).
//! Any other value fails the build. The Dev edition always stays the Suite.
//! Every policy here is pure, so the routing, tray and worker plans are testable without a window runtime.

/// The app a build ships as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App { Suite, Dock, Alarm, Sentinel }

/// One tray menu entry, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayItem { DockToggle, DockSettings, Hub, Sentinel, Alarm, Separator, Quit }

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() { return false; }
    let mut i = 0;
    while i < a.len() { if a[i] != b[i] { return false; } i += 1; }
    true
}

/// Unset, empty or "suite" is the Suite; only exact lowercase app keys select a standalone app.
pub const fn parse(value: Option<&str>) -> Option<App> {
    match value {
        None => Some(App::Suite),
        Some(v) if same(v, "") || same(v, "suite") => Some(App::Suite),
        Some(v) if same(v, "dock") => Some(App::Dock),
        Some(v) if same(v, "alarm") => Some(App::Alarm),
        Some(v) if same(v, "sentinel") => Some(App::Sentinel),
        Some(_) => None,
    }
}

const REQUESTED: Option<App> = parse(option_env!("ULTRASUITE_APP"));
const _: () = assert!(REQUESTED.is_some(), "ULTRASUITE_APP must be unset, empty, suite, dock, alarm or sentinel");

/// This build. Dev builds ignore ULTRASUITE_APP and stay the Suite (Dev is unchanged).
pub const CURRENT: App = if cfg!(feature = "dev-edition") {
    App::Suite
} else {
    match REQUESTED { Some(app) => app, None => App::Suite }
};

impl App {
    pub const fn key(self) -> &'static str {
        match self { App::Suite => "suite", App::Dock => "dock", App::Alarm => "alarm", App::Sentinel => "sentinel" }
    }
    pub const fn is_standalone(self) -> bool { !matches!(self, App::Suite) }
    /// The taskbar strip, organizer, guard, watchdog and every taskbar change.
    pub const fn runs_dock(self) -> bool { matches!(self, App::Suite | App::Dock) }
    /// Starts and supervises the bundled core (the Dock ships without one).
    pub const fn spawns_core(self) -> bool { !matches!(self, App::Dock) }
    /// ULTRASUITE_APP for the child core; None means the variable is removed (Suite).
    pub const fn core_env(self) -> Option<&'static str> {
        match self { App::Alarm => Some("alarm"), App::Sentinel => Some("sentinel"), _ => None }
    }
    /// The services that must answer before the core counts as ready.
    pub const fn required_services(self) -> &'static [&'static str] {
        match self { App::Suite => &["alarm", "sentinel"], App::Dock => &[], App::Alarm => &["alarm"], App::Sentinel => &["sentinel"] }
    }
    /// Ringing alarms raise the alarm window, keep the PC awake and arm the wake timer.
    pub const fn alarm_delivery(self) -> bool { matches!(self, App::Suite | App::Alarm) }
    /// Update notices come from the local core, so an app without a core has none.
    pub const fn update_notices(self) -> bool { self.spawns_core() }
    /// The window opened on a plain launch or a relaunch.
    pub const fn primary_view(self) -> &'static str {
        match self { App::Suite => "hub", App::Dock => "docksettings", App::Alarm => "alarm", App::Sentinel => "sentinel" }
    }
    /// The window whose taskbar identity is this app's own (None: the Suite's per-window identities).
    pub const fn identity_window(self) -> Option<&'static str> {
        match self { App::Suite => None, App::Dock => Some("dock"), App::Alarm => Some("alarm"), App::Sentinel => Some("sentinel") }
    }
    /// Must equal the Tauri bundle identifier of the standalone build; also its AppUserModelID.
    pub const fn bundle_identifier(self) -> Option<&'static str> {
        match self {
            App::Suite => None,
            App::Dock => Some("com.ultrasuite.dock"),
            App::Alarm => Some("com.ultrasuite.alarm"),
            App::Sentinel => Some("com.ultrasuite.sentinel"),
        }
    }
    /// HKCU Run value name (None: the edition profile's own).
    pub const fn run_key(self) -> Option<&'static str> {
        match self { App::Suite => None, App::Dock => Some("UltraDock"), App::Alarm => Some("CodeRedAlarm"), App::Sentinel => Some("PCSentinel") }
    }
    pub const fn tray_id(self) -> &'static str {
        match self { App::Suite => "ultra-suite", App::Dock => "ultra-dock", App::Alarm => "code-red-alarm", App::Sentinel => "pc-sentinel" }
    }
    pub const fn tray_items(self) -> &'static [TrayItem] {
        use TrayItem::*;
        match self {
            App::Suite => &[DockToggle, DockSettings, Separator, Hub, Sentinel, Alarm, Separator, Quit],
            App::Dock => &[DockToggle, DockSettings, Separator, Quit],
            App::Alarm => &[Alarm, Separator, Quit],
            App::Sentinel => &[Sentinel, Separator, Quit],
        }
    }
    /// Where a window request goes in this app. None: not part of this app, so it is ignored.
    /// The Suite keeps every request as it was.
    pub fn route_view<'a>(self, name: &'a str) -> Option<&'a str> {
        match self {
            App::Suite => Some(name),
            App::Dock => match name {
                "hub" | "dock" | "docksettings" => Some("docksettings"),
                "dockmenu" => Some("dockmenu"),
                _ => None,
            },
            App::Alarm => matches!(name, "hub" | "alarm").then_some("alarm"),
            App::Sentinel => matches!(name, "hub" | "sentinel").then_some("sentinel"),
        }
    }
    /// A command-line `--open` target: anything outside this app opens its own window instead.
    pub fn route_open_arg<'a>(self, name: &'a str) -> &'a str {
        self.route_view(name).unwrap_or(self.primary_view())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [App; 4] = [App::Suite, App::Dock, App::Alarm, App::Sentinel];

    #[test]
    fn build_selection_accepts_only_known_keys() {
        assert_eq!(parse(None), Some(App::Suite));
        assert_eq!(parse(Some("")), Some(App::Suite));
        assert_eq!(parse(Some("suite")), Some(App::Suite));
        assert_eq!(parse(Some("dock")), Some(App::Dock));
        assert_eq!(parse(Some("alarm")), Some(App::Alarm));
        assert_eq!(parse(Some("sentinel")), Some(App::Sentinel));
        for bad in ["Dock", " alarm", "sentinel ", "insights", "hub", "dev", "alarms"] { assert_eq!(parse(Some(bad)), None, "{bad}"); }
        for app in ALL { assert_eq!(parse(Some(app.key())), Some(app)); }
        if cfg!(feature = "dev-edition") { assert_eq!(CURRENT, App::Suite, "Dev is unchanged"); }
    }

    #[test]
    fn suite_behavior_is_unchanged() {
        let s = App::Suite;
        assert!(!s.is_standalone() && s.runs_dock() && s.spawns_core() && s.alarm_delivery() && s.update_notices());
        assert_eq!(s.core_env(), None);
        assert_eq!(s.required_services(), ["alarm", "sentinel"]);
        assert_eq!(s.primary_view(), "hub");
        assert_eq!((s.identity_window(), s.bundle_identifier(), s.run_key()), (None, None, None));
        assert_eq!(s.tray_id(), "ultra-suite");
        for name in ["hub", "alarm", "sentinel", "insights", "dock", "docksettings", "dockmenu", "anything"] {
            assert_eq!(s.route_view(name), Some(name));
            assert_eq!(s.route_open_arg(name), name);
        }
    }

    #[test]
    fn dock_never_spawns_a_core_or_opens_alarm_or_sentinel() {
        let d = App::Dock;
        assert!(d.runs_dock() && !d.spawns_core() && !d.alarm_delivery() && !d.update_notices());
        assert_eq!(d.core_env(), None);
        assert!(d.required_services().is_empty());
        assert!(!d.tray_items().iter().any(|i| matches!(i, TrayItem::Alarm | TrayItem::Sentinel | TrayItem::Hub)));
        for name in ["alarm", "sentinel", "insights", "../alarm", ""] { assert_eq!(d.route_view(name), None, "{name}"); }
        assert_eq!(d.route_view("hub"), Some("docksettings"));
        assert_eq!(d.route_open_arg("sentinel"), "docksettings");
        assert_eq!(d.primary_view(), "docksettings");
    }

    #[test]
    fn alarm_and_sentinel_have_no_dock_and_open_only_their_window() {
        for (app, own, other) in [(App::Alarm, "alarm", "sentinel"), (App::Sentinel, "sentinel", "alarm")] {
            assert!(!app.runs_dock() && app.spawns_core() && app.is_standalone());
            assert_eq!(app.core_env(), Some(own));
            assert_eq!(app.required_services(), [own]);
            assert_eq!(app.primary_view(), own);
            assert_eq!(app.identity_window(), Some(own));
            for name in [other, "insights", "dock", "docksettings", "dockmenu", "Alarm", ""] {
                assert_eq!(app.route_view(name), None, "{app:?} {name}");
                assert_eq!(app.route_open_arg(name), own);
            }
            assert_eq!(app.route_view("hub"), Some(own));
            assert_eq!(app.route_view(own), Some(own));
            let items = app.tray_items();
            assert!(!items.iter().any(|i| matches!(i, TrayItem::DockToggle | TrayItem::DockSettings | TrayItem::Hub)));
            assert_eq!(items.iter().filter(|i| matches!(i, TrayItem::Alarm | TrayItem::Sentinel)).count(), 1);
        }
        assert!(App::Alarm.alarm_delivery() && !App::Sentinel.alarm_delivery());
    }

    #[test]
    fn standalone_identities_are_unique_and_quit_is_always_offered() {
        let mut seen = std::collections::BTreeSet::new();
        for app in ALL {
            assert_eq!(app.tray_items().last(), Some(&TrayItem::Quit));
            assert!(seen.insert(app.tray_id()));
            if app.is_standalone() {
                let id = app.bundle_identifier().unwrap();
                assert_eq!(id, format!("com.ultrasuite.{}", app.key()));
                assert!(id.len() <= 128 && !id.contains(' '));
                let run = app.run_key().unwrap();
                assert!(run != "UltraSuite" && run != "UltraSuiteDev" && seen.insert(run));
            }
        }
    }
}
