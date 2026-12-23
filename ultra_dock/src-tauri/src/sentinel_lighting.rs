//! Desktop-only color bridge. No HTTP listener, global permissions, or arbitrary URIs.
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::http::{Request, Response};
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

pub fn script(port: u16) -> String {
    format!("if(window===window.top && location.origin==='http://127.0.0.1:{port}' && location.pathname==='/'){{\n{}\n}}", include_str!("sentinel_lighting.js"))
}

fn valid(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

fn setting(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 64];
    let mut bytes = std::mem::size_of_val(&buf) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    String::from_utf16(&buf[..buf.iter().position(|&x| x == 0)?]).ok()
}

// This confirms SignalRGB's selected effect, not the physical state of an LED.
fn solid() -> Option<String> {
    let effect = w!("Software\\WhirlwindFX\\SignalRgb\\effects\\Solid Color.html");
    let selected = w!("Software\\WhirlwindFX\\SignalRgb\\effects\\selected");
    if setting(selected, w!("id"))? != "Solid Color.html"
        || setting(effect, w!("breathe"))? != "false"
    {
        return None;
    }
    setting(effect, w!("color")).filter(|c| valid(c))
}

fn set_color(color: &str) -> (u16, &'static str) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if !valid(color) {
        return (400, "Use a six-digit color.");
    }
    let Ok(mut last) = LAST.try_lock() else {
        return (429, "Lighting is busy. Try again.");
    };
    if let Some(at) = *last {
        std::thread::sleep(Duration::from_millis(230).saturating_sub(at.elapsed()));
    }
    *last = Some(Instant::now());
    let url = format!(
        "signalrgb://effect/apply/Solid%20Color?color=%23{}&breathe=false&speed=0&-silentlaunch-",
        &color[1..]
    );
    let wide: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return (503, "Could not open SignalRGB. Check its installation.");
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2250) {
        if solid().is_some_and(|active| active.eq_ignore_ascii_case(color)) {
            return (200, "ok");
        }
        std::thread::sleep(Duration::from_millis(45));
    }
    (
        504,
        "SignalRGB did not confirm this color. Check it and select Refresh.",
    )
}

fn allowed(label: &str, request: &Request<Vec<u8>>, origin: &str) -> bool {
    label == "sentinel"
        && request.uri().path() == "/color"
        && request.headers().get("origin").is_some_and(|v| v == origin)
        && matches!(request.method().as_str(), "GET" | "POST")
        && request.body().len() <= 7
}

pub fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    let Some(view) = crate::launch::view("sentinel") else {
        return builder;
    };
    let origin = format!("http://127.0.0.1:{}", view.port);
    builder.register_asynchronous_uri_scheme_protocol(
        "sentinellight",
        move |ctx, req, responder| {
            let response = Response::builder()
                .header("Access-Control-Allow-Origin", &origin)
                .header("Cache-Control", "no-store")
                .header("Content-Type", "text/plain; charset=utf-8");
            if !allowed(ctx.webview_label(), &req, &origin) {
                responder.respond(response.status(403).body("Forbidden".as_bytes()).unwrap());
            } else if req.method() == "GET" {
                responder.respond(
                    response
                        .body(solid().unwrap_or_default().into_bytes())
                        .unwrap(),
                );
            } else {
                tauri::async_runtime::spawn_blocking(move || {
                    let (status, text) =
                        set_color(std::str::from_utf8(req.body()).unwrap_or_default());
                    responder.respond(response.status(status).body(text.as_bytes()).unwrap());
                });
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_rgb_and_exact_desktop_origin() {
        assert!(valid("#Ff0088"));
        for bad in ["fff", "#ffffff&x", "#abcdef\n", "#ab?def", "#éabcd"] {
            assert!(!valid(bad));
        }
        let origin = "http://127.0.0.1:8084";
        let req = Request::post("/color")
            .header("Origin", origin)
            .body(b"#ffffff".to_vec())
            .unwrap();
        assert!(allowed("sentinel", &req, origin));
        assert!(!allowed("hub", &req, origin));
        assert!(!allowed("sentinel", &req, "http://127.0.0.1:18084"));
    }
}
