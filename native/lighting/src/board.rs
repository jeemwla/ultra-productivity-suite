//! Explicit, blocking IT5711 ARGB frames only. No open handles between calls.

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod unsupported {
    pub struct Controller(());
    impl Controller {
        pub fn ready_at(&self) -> Result<Option<std::time::Instant>, String> {
            Ok(None)
        }
        pub fn open() -> Result<Self, String> {
            Err("Unsupported: Windows x64 required".into())
        }
        pub fn send(&mut self, _: i32, _: &[[u8; 3]]) -> Result<(), String> {
            Err("Unsupported: Windows x64 required".into())
        }
    }
}
#[cfg(all(windows, target_arch = "x86_64"))]
pub use transport::Controller;
#[cfg(not(all(windows, target_arch = "x86_64")))]
pub use unsupported::Controller;

#[cfg(all(windows, target_arch = "x86_64"))]
mod transport {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    type Report = [u8; 64];
    type Orders = [[usize; 3]; 3];
    const CHANNELS: [u8; 3] = [0x58, 0x59, 0x62];
    const INTERVAL: Duration = Duration::from_millis(100);
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

    struct Calibration {
        expires: Instant,
        fingerprint: Report,
        orders: Orders,
    }

    pub struct Controller {
        path: String,
        cache: Option<Calibration>,
    }

    impl Controller {
        /// Advisory only. Preparation can move this deadline; send still enforces it.
        pub fn ready_at(&self) -> Result<Option<Instant>, String> {
            NEXT.lock()
                .map(|next| *next)
                .map_err(|_| "Lighting lock poisoned".into())
        }

        /// Call only on user request. Discovery does not issue feature reports.
        pub fn open() -> Result<Self, String> {
            let _lock = NEXT.lock().map_err(|_| "Lighting lock poisoned")?;
            win::check_board()?;
            Ok(Self {
                path: find()?,
                cache: None,
            })
        }

        /// Caller supplies the configured strip length. -1 mirrors the same
        /// 1..=256 RGB pixels to all three ARGB headers, in header order.
        pub fn send(&mut self, zone: i32, pixels: &[[u8; 3]]) -> Result<(), String> {
            validate(zone, pixels)?;
            let mut next = NEXT.lock().map_err(|_| "Lighting lock poisoned")?;
            let now = Instant::now();
            if next.is_some_and(|deadline| now < deadline) {
                return Err("Frame rate exceeded".into());
            }
            *next = Some(now + INTERVAL);
            let cached = self.cache.take().filter(|entry| now < entry.expires);
            win::check_board()?;
            if cached.is_none() && find()? != self.path {
                return Err("Lighting device changed".into());
            }
            let mut device = win::Device::open(&self.path, true)?;
            if !device.compatible()? {
                return Err("Lighting capabilities changed".into());
            }
            let entry = prepare(&mut device, cached, now)?;
            *next = Some(Instant::now() + INTERVAL);
            frames(zone, pixels, entry.orders, |report| device.set(report))?;
            device.close()?;
            self.cache = Some(entry);
            Ok(())
        }
    }

    fn supported(product: &str, manufacturer: &str) -> bool {
        product
            .trim()
            .eq_ignore_ascii_case("B850M EAGLE WIFI6E ICE")
            && manufacturer
                .trim()
                .to_ascii_uppercase()
                .starts_with("GIGABYTE")
    }

    fn candidate(path: &str) -> bool {
        path.to_ascii_lowercase()
            .strip_prefix(r"\\?\hid#vid_048d&pid_5711")
            .is_some_and(|suffix| suffix.starts_with(['&', '#']))
    }

    fn find() -> Result<String, String> {
        let mut found = None;
        for path in win::paths()?.into_iter().filter(|p| candidate(p)) {
            let device = win::Device::open(&path, false)?;
            let compatible = device.compatible()?;
            device.close()?;
            if compatible && found.replace(path).is_some() {
                return Err("Multiple compatible lighting controllers".into());
            }
        }
        found.ok_or_else(|| "Unsupported: no compatible lighting controller".into())
    }

    fn orders(first: &Report, second: &Report) -> Result<Orders, String> {
        if first[..2] != [0xcc, 1]
            || second[0] != 0xcc
            || !first[12..40].starts_with(b"IT5711-GIGABYTE")
            || first[56..60] != [0, 0xc0, 0x11, 0x57]
        {
            return Err("Unsupported lighting controller identity".into());
        }
        let mut result = [[0; 3]; 3];
        for (order, field) in result
            .iter_mut()
            .zip([&first[44..48], &first[48..52], &second[4..8]])
        {
            let mut sorted = [field[0], field[1], field[2]];
            sorted.sort_unstable();
            if sorted != [0, 1, 2] || field[3] != 0 {
                return Err("Invalid ARGB calibration".into());
            }
            *order = [field[2] as usize, field[1] as usize, field[0] as usize];
        }
        Ok(result)
    }

    trait Hid {
        fn set(&mut self, report: Report) -> Result<(), String>;
        fn get(&mut self) -> Result<Report, String>;
        fn query(&mut self, code: u8) -> Result<Report, String> {
            let mut request = [0; 64];
            request[..2].copy_from_slice(&[0xcc, code]);
            self.set(request)?;
            self.get()
        }
    }

    fn prepare(
        device: &mut impl Hid,
        cached: Option<Calibration>,
        now: Instant,
    ) -> Result<Calibration, String> {
        let fingerprint = device.query(0x60)?;
        if let Some(entry) = cached {
            if entry.fingerprint != fingerprint {
                return Err("Lighting identity changed".into());
            }
            return Ok(entry);
        }
        let orders = orders(&fingerprint, &device.query(0x61)?)?;
        let mut enable = [0; 64];
        enable[..3].copy_from_slice(&[0xcc, 0x32, 1 | 2 | 8]);
        device.set(enable)?;
        std::thread::sleep(Duration::from_millis(50));
        Ok(Calibration {
            expires: now + Duration::from_secs(1),
            fingerprint,
            orders,
        })
    }

    fn validate(zone: i32, pixels: &[[u8; 3]]) -> Result<(), String> {
        if !(-1..=2).contains(&zone) || !(1..=256).contains(&pixels.len()) {
            return Err("Invalid lighting zone or pixel count".into());
        }
        Ok(())
    }

    fn frames(
        zone: i32,
        pixels: &[[u8; 3]],
        orders: Orders,
        mut write: impl FnMut(Report) -> Result<(), String>,
    ) -> Result<(), String> {
        for (index, channel) in CHANNELS.into_iter().enumerate() {
            if zone != -1 && zone != index as i32 {
                continue;
            }
            let [r, g, b] = orders[index];
            for (block, chunk) in pixels.chunks(19).enumerate() {
                let mut report = [0; 64];
                let [lo, hi] = ((block * 57) as u16).to_le_bytes();
                report[..5].copy_from_slice(&[0xcc, channel, lo, hi, (chunk.len() * 3) as u8]);
                for (dst, rgb) in report[5..].as_chunks_mut::<3>().0.iter_mut().zip(chunk) {
                    dst[r] = rgb[0];
                    dst[g] = rgb[1];
                    dst[b] = rgb[2];
                }
                write(report)?;
            }
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    mod win {
        use super::{Hid, Report};
        use std::ffi::c_void;
        use std::os::windows::io::{
            AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle, RawHandle,
        };
        use std::ptr::{null, null_mut};

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegGetValueW(
                key: RawHandle,
                sub: *const u16,
                name: *const u16,
                flags: u32,
                kind: *mut u32,
                data: *mut c_void,
                bytes: *mut u32,
            ) -> i32;
        }
        #[link(name = "cfgmgr32")]
        unsafe extern "system" {
            fn CM_Get_Device_Interface_List_SizeW(
                size: *mut u32,
                guid: *const u32,
                id: *const u16,
                flags: u32,
            ) -> u32;
            fn CM_Get_Device_Interface_ListW(
                guid: *const u32,
                id: *const u16,
                data: *mut u16,
                size: u32,
                flags: u32,
            ) -> u32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateFileW(
                path: *const u16,
                access: u32,
                share: u32,
                security: *mut c_void,
                disposition: u32,
                flags: u32,
                template: RawHandle,
            ) -> RawHandle;
            fn CloseHandle(handle: RawHandle) -> i32;
        }
        #[link(name = "hid")]
        unsafe extern "system" {
            fn HidD_GetPreparsedData(handle: RawHandle, data: *mut *mut c_void) -> u8;
            fn HidD_FreePreparsedData(data: *mut c_void) -> u8;
            fn HidP_GetCaps(data: *mut c_void, caps: *mut u16) -> i32;
            fn HidD_SetFeature(handle: RawHandle, data: *mut u8, len: u32) -> u8;
            fn HidD_GetFeature(handle: RawHandle, data: *mut u8, len: u32) -> u8;
        }

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain([0]).collect()
        }
        fn decode(s: &[u16]) -> Result<String, String> {
            String::from_utf16(s).map_err(|_| "Invalid Windows device string".into())
        }
        fn field(name: &str) -> Result<String, String> {
            let sub = wide(r"HARDWARE\DESCRIPTION\System\BIOS");
            let mut buf = [0u16; 512];
            let mut size = 1024u32;
            // Sign-extended HKEY_LOCAL_MACHINE; RRF_RT_REG_SZ only, size in bytes.
            let status = unsafe {
                RegGetValueW(
                    -2147483646isize as RawHandle,
                    sub.as_ptr(),
                    wide(name).as_ptr(),
                    2,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            if status != 0 || !(2..=1024).contains(&size) || !size.is_multiple_of(2) {
                return Err("Cannot verify baseboard".into());
            }
            let end = size as usize / 2 - 1;
            if buf[end] != 0 || buf[..end].contains(&0) {
                return Err("Malformed baseboard field".into());
            }
            decode(&buf[..end])
        }
        pub(super) fn check_board() -> Result<(), String> {
            if !super::supported(
                &field("BaseBoardProduct")?,
                &field("BaseBoardManufacturer")?,
            ) {
                return Err("Unsupported baseboard".into());
            }
            Ok(())
        }
        pub(super) fn paths() -> Result<Vec<String>, String> {
            // GUID_DEVINTERFACE_HID as four little-endian, DWORD-aligned words.
            let guid = [0x4d1e55b2u32, 0x11cff16f, 0x1100cb88, 0x30000011];
            let mut size = 0;
            if unsafe { CM_Get_Device_Interface_List_SizeW(&mut size, guid.as_ptr(), null(), 0) }
                != 0
                || !(1..=1048576).contains(&size)
            {
                return Err("Cannot enumerate present HID interfaces".into());
            }
            let mut buf = vec![0u16; size as usize];
            // CM counts UTF-16 code units, including the MULTI_SZ terminator.
            if unsafe {
                CM_Get_Device_Interface_ListW(guid.as_ptr(), null(), buf.as_mut_ptr(), size, 0)
            } != 0
                || !buf.ends_with(&[0, 0])
            {
                return Err("HID interface list changed or incomplete".into());
            }
            buf.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(decode)
                .collect()
        }

        pub(super) struct Device(OwnedHandle);
        impl Device {
            pub(super) fn open(path: &str, write: bool) -> Result<Self, String> {
                if !super::candidate(path) || path.contains('\0') {
                    return Err("Invalid HID path".into());
                }
                let (access, share) = if write { (0xc0000000, 0) } else { (0, 3) };
                let handle = unsafe {
                    CreateFileW(
                        wide(path).as_ptr(),
                        access,
                        share,
                        null_mut(),
                        3,
                        0,
                        null_mut(),
                    )
                };
                if handle as isize == -1 || handle.is_null() {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                // Fresh valid file handle, transferred once; errors use RAII.
                Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
            }
            pub(super) fn close(self) -> Result<(), String> {
                if unsafe { CloseHandle(self.0.into_raw_handle()) } == 0 {
                    return Err("HID close failed".into());
                }
                Ok(())
            }
            pub(super) fn compatible(&self) -> Result<bool, String> {
                let mut data = null_mut();
                if unsafe { HidD_GetPreparsedData(self.0.as_raw_handle(), &mut data) } == 0
                    || data.is_null()
                {
                    return Err("HID descriptor unavailable".into());
                }
                // HIDP_CAPS consists of 32 USHORTs. Free even on parse failure.
                let mut caps = [0u16; 32];
                let status = unsafe { HidP_GetCaps(data, caps.as_mut_ptr()) };
                if unsafe { HidD_FreePreparsedData(data) } == 0 || status != 0x110000 {
                    return Err("Invalid HID descriptor".into());
                }
                Ok((caps[0], caps[1], caps[4]) == (0xcc, 0xff89, 64))
            }
        }
        impl Hid for Device {
            fn set(&mut self, mut report: Report) -> Result<(), String> {
                if report[0] != 0xcc
                    || !matches!(report[1], 0x60 | 0x61 | 0x32 | 0x58 | 0x59 | 0x62)
                {
                    return Err("Invalid lighting report".into());
                }
                // Synchronous feature calls borrow the entire fixed-size report.
                if unsafe { HidD_SetFeature(self.0.as_raw_handle(), report.as_mut_ptr(), 64) } == 0
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                Ok(())
            }
            fn get(&mut self) -> Result<Report, String> {
                let mut report = [0; 64];
                report[0] = 0xcc;
                if unsafe { HidD_GetFeature(self.0.as_raw_handle(), report.as_mut_ptr(), 64) } == 0
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                Ok(report)
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        struct Fixture {
            reads: Vec<Report>,
            writes: Vec<Report>,
        }
        impl Hid for Fixture {
            fn set(&mut self, report: Report) -> Result<(), String> {
                self.writes.push(report);
                Ok(())
            }
            fn get(&mut self) -> Result<Report, String> {
                Ok(self.reads.pop().unwrap())
            }
        }
        fn identity() -> (Report, Report) {
            let mut a = [0; 64];
            let mut b = [0; 64];
            a[..2].copy_from_slice(&[0xcc, 1]);
            a[12..27].copy_from_slice(b"IT5711-GIGABYTE");
            a[56..60].copy_from_slice(&[0, 0xc0, 0x11, 0x57]);
            a[44..52].copy_from_slice(&[2, 1, 0, 0, 0, 2, 1, 0]);
            b[0] = 0xcc;
            b[4..8].copy_from_slice(&[0, 1, 2, 0]);
            (a, b)
        }
        #[test]
        fn selection() {
            assert!(supported(" B850M EAGLE WIFI6E ICE ", "Gigabyte Technology"));
            assert!(!supported("B850M EAGLE WIFI6E", "Gigabyte"));
            assert!(!supported("B850M EAGLE WIFI6E ICE", "Other"));
            assert!(candidate(r"\\?\HID#VID_048D&PID_5711&MI_00#foo"));
            assert!(!candidate(r"\\?\HID#VID_048D&PID_57110#foo"));
            for zone in [-2, 3] {
                assert!(validate(zone, &[[0; 3]]).is_err());
            }
            for len in [0, 257] {
                assert!(validate(0, &vec![[0; 3]; len]).is_err());
            }
        }
        #[test]
        fn cold_and_cached_sequence() {
            let (a, b) = identity();
            let mut changed = a;
            changed[63] = 1;
            let mut d = Fixture {
                reads: vec![changed, a, b, a],
                writes: vec![],
            };
            let now = Instant::now();
            let c = prepare(&mut d, None, now).unwrap();
            assert_eq!(&d.writes[2][..3], &[0xcc, 0x32, 11]);
            frames(-1, &[[1, 2, 3]], c.orders, |r| d.set(r)).unwrap();
            assert_eq!(&d.writes[3][5..8], &[1, 2, 3]);
            assert_eq!(&d.writes[4][5..8], &[3, 1, 2]);
            assert_eq!(&d.writes[5][5..8], &[3, 2, 1]);
            let c = prepare(&mut d, Some(c), now).unwrap();
            assert!(prepare(&mut d, Some(c), now).is_err());
            assert_eq!(
                d.writes.iter().map(|r| r[1]).collect::<Vec<_>>(),
                [0x60, 0x61, 0x32, 0x58, 0x59, 0x62, 0x60, 0x60]
            );
        }
        #[test]
        fn malformed_reports_never_enable() {
            for i in [0, 1, 12, 44, 51, 56, 59, 64, 68, 71] {
                let (mut a, mut b) = identity();
                if i < 64 {
                    a[i] = 99;
                } else {
                    b[i - 64] = 99;
                }
                let mut d = Fixture {
                    reads: vec![b, a],
                    writes: vec![],
                };
                assert!(prepare(&mut d, None, Instant::now()).is_err());
                assert_eq!(d.writes.len(), 2);
            }
        }
        #[test]
        fn packet_boundaries() {
            let (a, b) = identity();
            let mut out = vec![];
            frames(2, &[[5, 6, 7]; 256], orders(&a, &b).unwrap(), |r| {
                out.push(r);
                Ok(())
            })
            .unwrap();
            assert_eq!(out.len(), 14);
            assert_eq!(&out[1][..5], &[0xcc, 0x62, 57, 0, 57]);
            assert_eq!(&out[13][..8], &[0xcc, 0x62, 0xe5, 2, 27, 7, 6, 5]);
            assert_eq!(out[13][32..], [0; 32]);
        }
    }
}
