//! SMBus access through the signed PawnIO driver and its signed AMD PIIX4/FCH module.
//! Needs administrator rights (the driver's device ACL is SYSTEM + Administrators).
//! Every transfer happens while holding the shared `Global\Access_SMBUS.HTP.Method`
//! mutex shared by cooperating sensor readers.
#![allow(unsafe_code)]
use std::ffi::CString;
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

// Pin the unmodified signed SmbusPIIX4.bin from PawnIO.Modules 0.2.12.
fn module() -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    let file = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("SmbusPIIX4.bin");
    let mut bytes = Vec::new();
    use std::io::Read;
    std::fs::File::open(file)
        .and_then(|file| file.take(42405).read_to_end(&mut bytes))
        .map_err(|_| "Signed SmbusPIIX4.bin missing from the app folder".to_string())?;
    if bytes.len() != 42404
        || format!("{:x}", Sha256::digest(&bytes))
            != "91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5"
    {
        return Err("Unexpected PawnIO module; no hardware access".into());
    }
    Ok(bytes)
}

type Open = unsafe extern "system" fn(*mut HANDLE) -> i32;
type Load = unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32;
type Execute =
    unsafe extern "system" fn(HANDLE, PCSTR, *const u64, usize, *mut u64, usize, *mut usize) -> i32;
type Close = unsafe extern "system" fn(HANDLE) -> i32;

const READ: u64 = 1;
const WRITE: u64 = 0;
const BYTE_DATA: u64 = 2;
const BLOCK_DATA: u64 = 5;

fn hresult(step: &str, code: i32) -> Result<(), String> {
    if code >= 0 {
        return Ok(());
    }
    let win32 = if (code as u32) & 0xFFFF_0000 == 0x8007_0000 {
        code as u32 & 0xFFFF
    } else {
        0
    };
    let meaning = match win32 {
        5 => " (access denied: run as administrator)",
        2 | 21 | 55 | 433 | 1167 => " (no device answered)",
        121 | 1460 => " (bus timeout)",
        170 => " (bus busy)",
        _ => "",
    };
    Err(format!(
        "{step} failed: HRESULT {:#010x}{meaning}",
        code as u32
    ))
}

/// Holds the shared SMBus mutex for its lifetime.
pub struct BusLock(HANDLE);
impl BusLock {
    pub fn acquire(timeout_ms: u32) -> Result<Self, String> {
        let handle = unsafe { CreateMutexW(None, false, w!("Global\\Access_SMBUS.HTP.Method")) }
            .map_err(|e| format!("SMBus mutex: {e}"))?;
        let r = unsafe { WaitForSingleObject(handle, timeout_ms) };
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            Ok(Self(handle))
        } else {
            unsafe {
                let _ = CloseHandle(handle);
            }
            Err("another program is using the SMBus; try again".into())
        }
    }
}
impl Drop for BusLock {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// One PawnIO handle with the PIIX4 module loaded.
pub struct Piix4 {
    handle: HANDLE,
    execute: Execute,
    close: Close,
    _lib: HMODULE,
}

impl Piix4 {
    pub fn open() -> Result<Self, String> {
        let module = module()?;
        let lib = unsafe { LoadLibraryW(w!("C:\\Program Files\\PawnIO\\PawnIOLib.dll")) }
            .map_err(|e| format!("PawnIO is not installed ({e})"))?;
        let get = |name: PCSTR| {
            unsafe { GetProcAddress(lib, name) }
                .ok_or("PawnIOLib.dll is missing an export".to_string())
        };
        let (open, load, execute, close): (Open, Load, Execute, Close) = unsafe {
            (
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Open>(get(s!(
                    "pawnio_open"
                ))?),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Load>(get(s!(
                    "pawnio_load"
                ))?),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Execute>(get(s!(
                    "pawnio_execute"
                ))?),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(get(s!(
                    "pawnio_close"
                ))?),
            )
        };
        let mut handle = HANDLE::default();
        hresult("pawnio_open", unsafe { open(&mut handle) })?;
        let bus = Self {
            handle,
            execute,
            close,
            _lib: lib,
        };
        hresult("loading the PIIX4 SMBus module", unsafe {
            load(handle, module.as_ptr(), module.len())
        })?;
        Ok(bus)
    }

    fn call(&self, name: &str, input: &[u64], out_len: usize) -> Result<Vec<u64>, String> {
        let cname = CString::new(name).map_err(|e| e.to_string())?;
        let mut out = vec![0u64; out_len];
        let mut returned = 0usize;
        let code = unsafe {
            (self.execute)(
                self.handle,
                PCSTR(cname.as_ptr() as *const u8),
                input.as_ptr(),
                input.len(),
                out.as_mut_ptr(),
                out.len(),
                &mut returned,
            )
        };
        hresult(name, code)?;
        let minimum = match name {
            "ioctl_smbus_xfer" if input.get(1) == Some(&WRITE) => 0,
            "ioctl_smbus_xfer" => 1,
            _ => out_len,
        };
        if returned < minimum || returned > out_len {
            return Err(format!(
                "{name}: expected {minimum}..={out_len} output cells, got {returned}"
            ));
        }
        out.truncate(returned);
        Ok(out)
    }

    /// (ASCII tag, I/O base). The module refuses to load on anything but AMD FCH 1022:790B.
    pub fn identity(&self) -> Result<(String, u64), String> {
        let out = self.call("ioctl_identity", &[], 3)?;
        if out[2] as u32 != 0x790b1022 || !matches!(out[1], 0xb00 | 0xb20) {
            return Err(format!(
                "unsupported controller: PCI {:#010x}, base {:#x}",
                out[2] as u32, out[1]
            ));
        }
        let tag: String = out[0]
            .to_le_bytes()
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| *b as char)
            .collect();
        Ok((tag, out[1]))
    }

    /// The current port, without changing it (the module treats -1 as "query").
    pub fn current_port(&self) -> Result<u64, String> {
        Ok(self.call("ioctl_piix4_port_sel", &[u64::MAX], 1)?[0])
    }

    pub fn read_byte(&self, addr: u8, reg: u8) -> Result<u8, String> {
        if !crate::dram::ADDRESSES.contains(&addr) || !matches!(reg, 0x43 | 0x44 | 0x40 | 0x42) {
            return Err("Unsupported status register".into());
        }
        let input = [addr as u64, READ, reg as u64, BYTE_DATA, 0, 0, 0, 0, 0];
        u8::try_from(self.call("ioctl_smbus_xfer", &input, 5)?[0])
            .map_err(|_| "invalid byte result".into())
    }

    /// Writes are refused outside the Corsair controller range (never SPD hubs or PMICs).
    pub fn write_byte(&self, addr: u8, reg: u8, value: u8) -> Result<(), String> {
        if !crate::dram::writable_address(addr) || !matches!(reg, 0x61 | 0x21) || value != 0 {
            return Err(format!("refusing to write to {addr:#04x}"));
        }
        let input = [
            addr as u64,
            WRITE,
            reg as u64,
            BYTE_DATA,
            value as u64,
            0,
            0,
            0,
            0,
        ];
        self.call("ioctl_smbus_xfer", &input, 5).map(|_| ())
    }

    /// SMBus Block Write (length byte + up to 32 data bytes).
    pub fn block_write(&self, addr: u8, reg: u8, data: &[u8]) -> Result<(), String> {
        if !crate::dram::writable_address(addr)
            || reg != 0x31
            || data.len() != 32
            || data[0] != 10
            || crate::dram::crc8(&data[..31]) != data[31]
        {
            return Err(format!("refusing to write to {addr:#04x}"));
        }
        if data.is_empty() || data.len() > 32 {
            return Err("SMBus blocks hold 1 to 32 bytes".into());
        }
        let mut bytes = [0u8; 40];
        bytes[0] = data.len() as u8;
        bytes[1..=data.len()].copy_from_slice(data);
        let mut input = [addr as u64, WRITE, reg as u64, BLOCK_DATA, 0, 0, 0, 0, 0];
        for (i, chunk) in bytes.chunks(8).enumerate() {
            input[4 + i] = u64::from_le_bytes(chunk.try_into().expect("8-byte chunk"));
        }
        self.call("ioctl_smbus_xfer", &input, 5).map(|_| ())
    }
}

impl Drop for Piix4 {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.close)(self.handle);
        }
    }
}
