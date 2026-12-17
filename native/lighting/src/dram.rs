//! Corsair DDR5 RGB memory over SMBus: pure protocol logic, no device access.
//! Protocol facts follow OpenRGB `Controllers/CorsairDRAMController` (registers,
//! device table, CRC-8/SMBUS) and were checked against that source; the bus side
//! lives in `pawnio.rs`. Nothing here may address SPD hubs (0x50-0x57) or PMICs.

/// Only this specific pair of Corsair addresses and product is verified so far.
pub const ADDRESSES: [u8; 2] = [0x19, 0x1b];
pub const REG_GET_DEVICE_INFO: u8 = 0x61;
pub const REG_BINARY_START: u8 = 0x21;
pub const REG_GET_BINARY_DATA: u8 = 0x40;
pub const REG_GET_CHECKSUM: u8 = 0x42;
pub const REG_ID_A: u8 = 0x43;
pub const REG_ID_B: u8 = 0x44;
pub const REG_COLOR_BLOCK_1: u8 = 0x31;
pub const CORSAIR_VID: u16 = 0x1B1C;
/// Vengeance RGB DDR5 product IDs (10 LEDs, not reversed).
pub const VENGEANCE_DDR5_PIDS: [u16; 1] = [0x0901];
pub const VENGEANCE_DDR5_LEDS: u8 = 10;

/// Only addresses that can hold a Corsair controller; never an SPD hub or PMIC.
pub fn writable_address(a: u8) -> bool {
    ADDRESSES.contains(&a) && !(0x48..=0x57).contains(&a)
}

/// First read-only filter (registers 0x43/0x44), as OpenRGB's detector.
pub fn identity_matches(r43: u8, r44: u8) -> bool {
    (r43, r44) == (0x1a, 0x04)
}

/// CRC-8/SMBUS: polynomial 0x07, init 0, no reflection, xorout 0.
pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |mut crc, byte| {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
        crc
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub vid: u16,
    pub pid: u16,
    pub protocol: u8,
}

/// Validates the 32-byte device information block and its checksum register.
pub fn parse_device_info(info: &[u8; 32], checksum: u8) -> Result<DeviceInfo, String> {
    let computed = crc8(info);
    if computed != checksum {
        return Err(format!(
            "device info checksum mismatch (computed {computed:#04x}, device {checksum:#04x})"
        ));
    }
    Ok(DeviceInfo {
        vid: u16::from_le_bytes([info[0], info[1]]),
        pid: u16::from_le_bytes([info[2], info[3]]),
        protocol: info[28],
    })
}

/// Every condition for writing colors: Corsair, a known Vengeance DDR5 module,
/// and a firmware protocol with the direct color buffer.
pub fn supported(info: &DeviceInfo) -> Result<u8, String> {
    if info.vid != CORSAIR_VID {
        return Err(format!("vendor {:#06x} is not Corsair", info.vid));
    }
    if !VENGEANCE_DDR5_PIDS.contains(&info.pid) {
        return Err(format!(
            "product {:#06x} is not a known Vengeance RGB DDR5 module",
            info.pid
        ));
    }
    if info.protocol < 4 {
        return Err(format!(
            "firmware protocol {} has no direct color buffer (needs 4 or newer)",
            info.protocol
        ));
    }
    Ok(VENGEANCE_DDR5_LEDS)
}

/// The direct color packet: LED count, R,G,B per LED, then CRC-8 over all of that.
/// For 10 LEDs it is exactly 32 bytes: one SMBus block write to register 0x31.
pub fn direct_packet(leds: u8, rgb: [u8; 3]) -> Vec<u8> {
    let mut packet = vec![leds];
    for _ in 0..leds {
        packet.extend(rgb);
    }
    packet.push(crc8(&packet));
    packet
}

/// "00008B" or "#00008b" to bytes.
pub fn parse_hex_color(text: &str) -> Result<[u8; 3], String> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{text:?} is not a RRGGBB color"));
    }
    let byte = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).map_err(|e| e.to_string());
    Ok([byte(0)?, byte(2)?, byte(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc8_is_the_smbus_variant() {
        assert_eq!(crc8(b"123456789"), 0xF4, "standard CRC-8/SMBUS check value");
        assert_eq!(crc8(&[]), 0);
    }

    #[test]
    fn dark_blue_packet_is_one_32_byte_block() {
        let p = direct_packet(10, parse_hex_color("#00008B").unwrap());
        assert_eq!(p.len(), 32);
        assert_eq!(p[0], 10);
        assert_eq!(&p[1..4], &[0x00, 0x00, 0x8B]);
        assert_eq!(&p[28..31], &[0x00, 0x00, 0x8B]);
        assert_eq!(p[31], crc8(&p[..31]));
        assert_eq!(
            p[31], 0x30,
            "value computed independently from OpenRGB's CRCpp parameters"
        );
    }

    #[test]
    fn only_corsair_controller_addresses_can_be_written() {
        for a in 0u8..=0x7F {
            assert_eq!(writable_address(a), matches!(a, 0x19 | 0x1b), "{a:#04x}");
        }
    }

    #[test]
    fn identity_and_device_checks_fail_closed() {
        assert!(identity_matches(0x1A, 0x04));
        assert!(!identity_matches(0x1A, 0x03));
        assert!(!identity_matches(0x19, 0x03));
        assert!(!identity_matches(0x1B, 0x02));
        let mut info = [0u8; 32];
        info[..4].copy_from_slice(&[0x1C, 0x1B, 0x01, 0x09]);
        info[28] = 4;
        let parsed = parse_device_info(&info, crc8(&info)).unwrap();
        assert_eq!(
            parsed,
            DeviceInfo {
                vid: 0x1B1C,
                pid: 0x0901,
                protocol: 4
            }
        );
        assert_eq!(supported(&parsed), Ok(10));
        assert!(
            parse_device_info(&info, crc8(&info) ^ 1).is_err(),
            "bad checksum"
        );
        assert!(supported(&DeviceInfo {
            protocol: 3,
            ..parsed
        })
        .is_err());
        assert!(supported(&DeviceInfo {
            vid: 0x1234,
            ..parsed
        })
        .is_err());
        assert!(supported(&DeviceInfo {
            pid: 0x0800,
            ..parsed
        })
        .is_err());
    }

    #[test]
    fn colors_parse_strictly() {
        assert_eq!(parse_hex_color("00008b"), Ok([0, 0, 0x8B]));
        assert!(parse_hex_color("#0008B").is_err());
        assert!(parse_hex_color("blue").is_err());
    }
}
