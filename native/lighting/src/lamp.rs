//! Blocking, opt-in Windows Dynamic Lighting for explicitly named RAM arrays.
//! No fallback to other controllers, settings changes or automatic retries.
use std::{
    collections::BTreeMap,
    fmt,
    sync::{mpsc, OnceLock},
};
use windows::{
    core::{Result as WinResult, HSTRING},
    Devices::{
        Enumeration::DeviceInformation,
        Lights::{LampArray, LampArrayKind},
    },
    UI::Color,
};

const LIMIT: usize = 32;
const CHANGED: &str = "RAM lighting target changed or unavailable; rediscover and confirm again";
const FAILED: &str = "Windows Dynamic Lighting unavailable";

#[derive(Clone)]
pub struct Device {
    pub name: String,
    // Exact Windows interface ID, never an enumeration index or display label.
    id: String,
    original: String,
    hardware: Hardware,
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Hardware {
    vendor: u16,
    product: u16,
    version: u16,
    count: i32,
    kind: LampArrayKind,
}

fn ram_name(name: &str) -> bool {
    if name.len() > 128
        || !name.is_ascii()
        || name.bytes().any(|b| b.is_ascii_control())
        || name.contains(['\\', '/', '#', '{', '}', '&', '+'])
    {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    // Negative evidence always wins, including compound names like RamDisk.
    const OTHER: &[&str] = &[
        "disk",
        "drive",
        "ssd",
        "hdd",
        "nvme",
        "storage",
        "flash",
        "card",
        "reader",
        "cache",
        "usb",
        "sata",
        "keyboard",
        "keypad",
        "mouse",
        "mice",
        "pad",
        "headset",
        "speaker",
        "monitor",
        "display",
        "audio",
        "fan",
        "cool",
        "pump",
        "aio",
        "heat",
        "block",
        "cover",
        "clip",
        "dummy",
        "enhance",
        "accessor",
        "adapter",
        "board",
        "mobo",
        "gpu",
        "graphics",
        "video",
        "vram",
        "gddr",
        "cpu",
        "chassis",
        "case",
        "tower",
        "enclosure",
        "strip",
        "cable",
        "hub",
        "controller",
        "header",
        "bridge",
        "peripheral",
        "zone",
        "sync",
        "virtual",
        "simulator",
    ];
    if words.iter().any(|word| {
        matches!(*word, "mb" | "kb" | "pc" | "m2" | "and" | "for")
            || OTHER.iter().any(|s| word.contains(s))
    }) {
        return false;
    }
    words.iter().any(|word| {
        matches!(
            *word,
            "dram" | "sdram" | "dimm" | "udimm" | "sodimm" | "rdimm"
        )
    }) || words
        .windows(2)
        .any(|pair| matches!(pair, ["rgb", "ram"] | ["ram", "rgb"]))
        || (words.iter().any(|w| matches!(*w, "ddr4" | "ddr5"))
            && words
                .iter()
                .any(|w| matches!(*w, "memory" | "module" | "modules" | "ram")))
}

fn inventory() -> Result<BTreeMap<String, String>, String> {
    let selector = LampArray::GetDeviceSelector().map_err(|_| FAILED)?;
    let items = DeviceInformation::FindAllAsyncAqsFilter(&selector)
        .and_then(|op| op.get())
        .map_err(|_| FAILED)?;
    let count = items.Size().map_err(|_| FAILED)?;
    if count > 256 {
        return Err("Too many lighting interfaces".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut found = BTreeMap::new();
    for i in 0..count {
        let info = items.GetAt(i).map_err(|_| FAILED)?;
        let raw = info.Id().map_err(|_| FAILED)?;
        if raw.is_empty() || raw.len() > 2048 || raw.contains(&0) {
            return Err(CHANGED.into());
        }
        let id = String::from_utf16(&raw).map_err(|_| CHANGED)?;
        if !seen.insert(id.to_ascii_lowercase()) {
            return Err(CHANGED.into());
        }
        if !info.IsEnabled().unwrap_or(false) {
            continue;
        }
        let Ok(label) = info.Name() else { continue };
        if label.len() > 128 {
            continue;
        }
        let Ok(name) = String::from_utf16(&label) else {
            continue;
        };
        if ram_name(&name) {
            found.insert(id, name);
            if found.len() > LIMIT {
                return Err("Too many RAM lighting interfaces".into());
            }
        }
    }
    Ok(found)
}

fn inspect(array: &LampArray, id: &str) -> WinResult<Option<Hardware>> {
    let kind = array.LampArrayKind()?;
    let count = array.LampCount()?;
    // Windows has no RAM-specific kind. Never accept a known input device.
    if !matches!(
        kind,
        LampArrayKind::Undefined | LampArrayKind::Peripheral | LampArrayKind::Chassis
    ) || !(1..=512).contains(&count)
        || array.SupportsVirtualKeys()?
        || array.DeviceId()? != id
        || !array.IsConnected()?
        || !array.IsAvailable()?
    {
        return Ok(None);
    }
    Ok(Some(Hardware {
        kind,
        count,
        vendor: array.HardwareVendorId()?,
        product: array.HardwareProductId()?,
        version: array.HardwareVersion()?,
    }))
}

// Keep successful writes alive on a single process-lifetime MTA. Discovery
// never enables an array. Reuse the live instance instead of competing with it.
type Active = BTreeMap<String, (Device, LampArray)>;
fn open(active: &Active, id: &str) -> WinResult<LampArray> {
    if let Some((_, array)) = active.get(id) {
        return Ok(array.clone());
    }
    LampArray::FromIdAsync(&HSTRING::from(id))?.get()
}

/// Returns available candidates in stable interface-ID order.
pub fn discover() -> Result<Vec<Device>, String> {
    run(|active| {
        let names = inventory()?;
        active.retain(|id, (d, a)| {
            names.get(id) == Some(&d.original) && a.IsConnected().unwrap_or(false)
        });
        let mut devices = Vec::new();
        for (id, name) in names {
            let Ok(array) = open(active, &id) else {
                continue;
            };
            let Ok(Some(hardware)) = inspect(&array, &id) else {
                continue;
            };
            devices.push(Device {
                original: name.clone(),
                name,
                id,
                hardware,
            });
        }
        Ok(devices)
    })
}

/// Sends one volatile solid color. Windows may withdraw control at any time.
pub fn set_color(device: &Device, [r, g, b]: [u8; 3]) -> Result<(), String> {
    if device.name != device.original {
        return Err(CHANGED.into());
    }
    let device = device.clone();
    run(move |active| {
        let names = inventory()?;
        if names.get(&device.id) != Some(&device.original) {
            return Err(CHANGED.into());
        }
        active.retain(|id, (d, a)| {
            names.get(id) == Some(&d.original) && a.IsConnected().unwrap_or(false)
        });
        let array = open(active, &device.id).map_err(|_| CHANGED)?;
        if inspect(&array, &device.id).map_err(|_| CHANGED)?.as_ref() != Some(&device.hardware) {
            return Err(CHANGED.into());
        }
        if !array.IsEnabled().map_err(|_| FAILED)? {
            array.SetIsEnabled(true).map_err(|_| FAILED)?;
        }
        if !array.IsConnected().unwrap_or(false) || !array.IsAvailable().unwrap_or(false) {
            return Err(CHANGED.into());
        }
        array
            .SetColor(Color {
                A: 255,
                R: r,
                G: g,
                B: b,
            })
            .map_err(|_| "Windows rejected RAM lighting update")?;
        active.insert(device.id.clone(), (device, array));
        Ok(())
    })
}

type Job = Box<dyn FnOnce(&mut Active) + Send>;
fn run<T: Send + 'static>(
    task: impl FnOnce(&mut Active) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    static WORKER: OnceLock<Option<mpsc::SyncSender<Job>>> = OnceLock::new();
    let worker = WORKER
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel(0);
            std::thread::Builder::new()
                .name("ram-lights".into())
                .spawn(move || worker_main(rx))
                .ok()?;
            Some(tx)
        })
        .as_ref()
        .ok_or(FAILED)?;
    let (tx, rx) = mpsc::channel();
    worker
        .send(Box::new(move |active| {
            let _ = tx.send(task(active));
        }))
        .map_err(|_| FAILED)?;
    rx.recv().map_err(|_| FAILED)?
}

#[allow(unsafe_code)]
fn worker_main(rx: mpsc::Receiver<Job>) {
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    // SAFETY: fresh dedicated thread; balance success on this thread only,
    // after all apartment-owned objects are released.
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        return;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    let _apartment = Apartment;
    let mut active = Active::new();
    for job in rx {
        job(&mut active);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_modules() {
        for name in [
            "Brand RGB DRAM",
            "DIMM A2",
            "SO-DIMM",
            "RGB RAM",
            "RAM RGB",
            "DDR5-6000 Memory",
            "DDR4 Module",
            "RGB UDIMM",
        ] {
            assert!(ram_name(name), "{name}");
        }
    }
    #[test]
    fn reject_ambiguous_and_mixed_surfaces() {
        for name in [
            "RAM",
            "RGB Memory",
            "DDR5",
            "DDR4 RGB",
            "Program RGB",
            "RGB Chassis",
            "RAMDisk RGB",
            "RGB RAM Disk",
            "RGB DRAM SSD",
            "DDR5 Memory Keyboard",
            "DRAM Fan",
            "DIMM cooler",
            "RGB RAM Motherboard",
            "GPU DRAM",
            "GDDR5 Memory",
            "RGB RAM Accessory",
            "DRAM strip",
            "DIMM dummy",
            "DRAM + LED",
            "RGB RAM\0",
            "HID#DRAM",
            "DIMM\n",
            &format!("DRAM {}", "X".repeat(128)),
        ] {
            assert!(!ram_name(name), "{name}");
        }
    }
    #[test]
    fn debug_redacts_identity() {
        fn check<T: Clone + fmt::Debug + Send>() {}
        check::<Device>();
        let device = Device {
            name: "DRAM".into(),
            original: "private".into(),
            id: "secret".into(),
            hardware: Hardware {
                kind: LampArrayKind::Undefined,
                count: 1,
                vendor: 1,
                product: 2,
                version: 3,
            },
        };
        assert_eq!(format!("{device:?}"), "Device { name: \"DRAM\", .. }");
    }
}
