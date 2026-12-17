//! Local, volatile output for the one verified Corsair kit. No SPD access.
#![allow(unsafe_code)]
fn matches_inventory(raw: &[u8]) -> bool {
    let mut count = 0;
    let Some(mut data) = raw.get(8..) else {
        return false;
    };
    while data.len() >= 4 {
        if data[0] == 127 {
            return count == 2;
        }
        let size = data[1] as usize;
        if size < 4 || size > data.len() {
            return false;
        }
        let strings = &data[size..];
        let Some(end) = strings.windows(2).position(|s| s == [0, 0]) else {
            return false;
        };
        if data[0] == 17 {
            if size < 27 {
                return false;
            }
            let capacity = u16::from_le_bytes([data[12], data[13]]);
            if capacity != 0 {
                let field = |index: u8| {
                    strings[..end]
                        .split(|b| *b == 0)
                        .nth(index.wrapping_sub(1) as usize)
                        .unwrap_or_default()
                        .trim_ascii()
                };
                if capacity != 16384
                    || !field(data[23]).eq_ignore_ascii_case(b"CORSAIR")
                    || field(data[26]) != b"CMH32GX5M2E6000C36"
                {
                    return false;
                }
                count += 1;
            }
        }
        data = &strings[end + 2..];
    }
    false
}
pub fn pair_present() -> bool {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
    if !(8..=1048576).contains(&size) {
        return false;
    }
    let mut buf = vec![0; size as usize];
    (unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut buf)) } == size) && matches_inventory(&buf)
}
fn destinations(target: u8) -> Result<&'static [u8], String> {
    match target {
        0 => Ok(&crate::dram::ADDRESSES),
        1 => Ok(&crate::dram::ADDRESSES[..1]),
        2 => Ok(&crate::dram::ADDRESSES[1..]),
        _ => Err("Invalid memory selection".into()),
    }
}
#[test]
fn targets_are_disjoint() {
    assert_eq!(destinations(0).unwrap(), [0x19, 0x1b]);
    assert_eq!(destinations(1).unwrap(), [0x19]);
    assert_eq!(destinations(2).unwrap(), [0x1b]);
    assert!(destinations(3).is_err());
}
pub fn apply_hex(hex: &str, target: u8) -> Result<(), String> {
    let selected = destinations(target)?;
    let color = crate::dram::parse_hex_color(hex)?;
    use crate::{
        dram,
        pawnio::{BusLock, Piix4},
    };
    if !pair_present() {
        return Err("Expected two CMH32GX5M2E6000C36 modules".into());
    }
    let _guard = BusLock::acquire(1500)?;
    let bus = Piix4::open()?;
    let (tag, base) = bus.identity()?;
    if tag != "PIIX4" || base != 0xb00 || bus.current_port()? != 0 {
        return Err("unexpected SMBus controller or port".into());
    }
    let addresses = dram::ADDRESSES;
    let check = |addr| -> Result<(), String> {
        if bus.current_port()? != 0
            || !dram::identity_matches(
                bus.read_byte(addr, dram::REG_ID_A)?,
                bus.read_byte(addr, dram::REG_ID_B)?,
            )
        {
            return Err(format!("identity mismatch at {addr:#x}"));
        }
        Ok(())
    };
    for addr in addresses {
        check(addr)?;
    }
    let mut verified = None;
    for addr in addresses {
        check(addr)?;
        bus.write_byte(addr, dram::REG_GET_DEVICE_INFO, 0)?;
        bus.write_byte(addr, dram::REG_BINARY_START, 0)?;
        let mut bytes = [0; 32];
        for v in &mut bytes {
            *v = bus.read_byte(addr, dram::REG_GET_BINARY_DATA)?;
        }
        let info = dram::parse_device_info(&bytes, bus.read_byte(addr, dram::REG_GET_CHECKSUM)?)?;
        dram::supported(&info)?;
        if info.protocol != 4 {
            return Err("Untested memory protocol".into());
        }
        if verified.is_some_and(|prev| prev != info) {
            return Err("different controllers".into());
        }
        verified = Some(info);
    }
    {
        let rgb = color;
        let packet = dram::direct_packet(10, rgb);
        for addr in addresses {
            check(addr)?;
        }
        for (index, addr) in selected.iter().copied().enumerate() {
            bus.block_write(addr, dram::REG_COLOR_BLOCK_1, &packet)
                .map_err(|e| format!("Completed {index} selected controller(s): {e}"))?;
        }
    }
    Ok(())
}

#[test]
fn refuses_partial_or_unrelated_inventory() {
    let mut raw = vec![0; 8];
    let mut entry = vec![0; 27];
    entry[0] = 17;
    entry[1] = 27;
    entry[13] = 64;
    entry[23] = 1;
    entry[26] = 2;
    entry.extend_from_slice(b"Corsair\0CMH32GX5M2E6000C36  \0\0");
    raw.extend(&entry);
    assert!(!matches_inventory(&raw));
    raw.extend(&entry);
    assert!(!matches_inventory(&raw));
    raw.extend([127, 4, 0, 0, 0, 0]);
    assert!(matches_inventory(&raw));
    raw[35] = b'X';
    assert!(!matches_inventory(&raw));
}
