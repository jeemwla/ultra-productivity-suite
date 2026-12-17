#![windows_subsystem = "windows"]
#[cfg(not(feature = "silent-test"))]
mod sound;
#[cfg(feature = "silent-test")]
mod sound {
    pub fn play() -> bool {
        true
    }
    pub fn stop() {}
}
mod status;
mod ui;
use std::{env, path::PathBuf, process::Command, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
enum App {
    Suite,
    Sentinel,
    Alarm,
    Dock,
}
impl App {
    fn name(self) -> &'static str {
        match self {
            Self::Suite => "Ultra Suite",
            Self::Sentinel => "PC Sentinel",
            Self::Alarm => "Code Red Alarm",
            Self::Dock => "Ultra Dock",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Suite => "suite",
            Self::Sentinel => "sentinel",
            Self::Alarm => "alarm",
            Self::Dock => "dock",
        }
    }
    fn detect(stem: &str, args: &[String]) -> Result<Self, String> {
        match stem.to_ascii_lowercase().as_str() {
            "pcsentinel4" => Ok(Self::Sentinel),
            "coderedalarm4" => Ok(Self::Alarm),
            "ultradock4" => Ok(Self::Dock),
            _ => match args {
                [] => Ok(Self::Suite),
                [flag, value] if flag == "--app" => [Self::Sentinel, Self::Alarm, Self::Dock]
                    .into_iter()
                    .find(|a| a.key() == value)
                    .ok_or_else(|| "Unknown app".into()),
                _ => Err("Use --app sentinel, alarm or dock".into()),
            },
        }
    }
    fn data(self) -> Result<PathBuf, String> {
        let root = env::var_os("LOCALAPPDATA").ok_or("Windows profile unavailable")?;
        let path = PathBuf::from(root)
            .join(if cfg!(feature = "silent-test") {
                "UltraSuite4SilentTest"
            } else {
                "UltraSuite4Alpha"
            })
            .join(self.key());
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

fn rgb(text: &str) -> Result<[u8; 3], String> {
    let value = text.trim().trim_start_matches('#');
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use six hex digits, for example 39A8FF.".into());
    }
    let n = u32::from_str_radix(value, 16).map_err(|e| e.to_string())?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
fn cadence(saver: bool, battery: bool, hidden: bool) -> Option<Duration> {
    if hidden {
        None
    } else {
        Some(Duration::from_secs(if saver {
            10
        } else if battery {
            5
        } else {
            2
        }))
    }
}
fn clock(text: &str) -> Result<(u32, u32), String> {
    let bad = "Use a 24-hour time such as 07:30 or 19:30.";
    let (h, m) = text.trim().split_once(':').ok_or(bad)?;
    if !(1..=2).contains(&h.len())
        || m.len() != 2
        || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit())
    {
        return Err(bad.into());
    }
    let (h, m) = (
        h.parse::<u32>().map_err(|_| bad)?,
        m.parse::<u32>().map_err(|_| bad)?,
    );
    if h > 23 || m > 59 {
        return Err(bad.into());
    }
    Ok((h, m))
}
// The suite reads status only. Each tool owns its window, state, and timers.
fn launch(app: App) -> Result<(), String> {
    // When the previous alarm service owns the real schedule, edit that same
    // schedule, not a fresh preview database. Never start a legacy service here.
    if app == App::Alarm && !cfg!(feature = "silent-test") {
        if let Some(path) = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|root| root.join(r"Ultra Suite\Ultra Suite.exe"))
        {
            if path.is_absolute()
                && path.is_file()
                && std::net::TcpStream::connect_timeout(
                    &std::net::SocketAddr::from(([127, 0, 0, 1], 8081)),
                    Duration::from_millis(60),
                )
                .is_ok()
            {
                return Command::new(path)
                    .args(["--open", "alarm"])
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string());
            }
        }
    }
    let path = env::current_exe().map_err(|e| e.to_string())?;
    let name = match app {
        App::Sentinel => "PCSentinel4.exe",
        App::Dock => "UltraDock4.exe",
        App::Alarm => "CodeRedAlarm4.exe",
        App::Suite => return Ok(()),
    };
    let sibling = path.with_file_name(name);
    let mut child = if path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("UltraSuite4.exe"))
        && sibling.is_file()
    {
        Command::new(sibling)
    } else {
        let mut cmd = Command::new(path);
        cmd.args(["--app", app.key()]);
        cmd
    };
    child
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open {}: {e}", app.name()))
}
fn main() {
    let path = env::current_exe().unwrap_or_default();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    #[cfg(not(feature = "silent-test"))]
    if let [flag, hex] = env::args().skip(1).collect::<Vec<_>>().as_slice() {
        if flag == "--corsair-pair" && stem.eq_ignore_ascii_case("PCSentinel4") {
            if let Err(message) = ultra_lighting::corsair::apply_hex(hex) {
                ui::error(&message);
                std::process::exit(1);
            }
            return;
        }
    }
    if let Err(e) = App::detect(stem, &env::args().skip(1).collect::<Vec<_>>()).and_then(ui::run) {
        ui::error(&e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suite_and_tools_have_different_window_keys() {
        for app in [App::Alarm, App::Dock, App::Sentinel] {
            assert_ne!(app.key(), App::Suite.key());
            assert_eq!(
                App::detect("UltraSuite4", &["--app".into(), app.key().into()]),
                Ok(app)
            );
        }
    }
    #[test]
    fn standalone_cannot_launch_another_mode() {
        for (exe, app) in [
            ("PCSentinel4", App::Sentinel),
            ("CodeRedAlarm4", App::Alarm),
            ("UltraDock4", App::Dock),
        ] {
            assert_eq!(App::detect(exe, &["--app".into(), "dock".into()]), Ok(app));
        }
        assert_eq!(App::detect("UltraSuite4", &[]), Ok(App::Suite));
        assert!(App::detect("UltraSuite4", &["--app".into(), "other".into()]).is_err());
    }
    #[test]
    fn invalid_input_is_not_a_device_command() {
        assert_eq!(rgb("#00ff03"), Ok([0, 255, 3]));
        for s in ["11111", "00000g", "0000000", "é1234"] {
            assert!(rgb(s).is_err())
        }
        assert_eq!(clock("23:59"), Ok((23, 59)));
        assert!(clock("24:00").is_err());
        assert!(clock("12:60").is_err());
    }
    #[test]
    fn minimize_stops_sampling() {
        assert_eq!(cadence(false, false, true), None);
        assert!(cadence(true, false, false) > cadence(false, true, false));
        assert!(cadence(false, true, false) > cadence(false, false, false));
    }
}
