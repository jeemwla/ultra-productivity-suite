//! OpenRGB protocol v2 layout. Enum values from release_0.9/RGBController/RGBController.h.
use super::Device;
const DRAM: u32 = 1;
const HAS_PER_LED_COLOR: u32 = 1 << 5;
const COLORS_PER_LED: u32 = 1;
const BAD: &str = "Invalid or oversized OpenRGB controller descriptor";
type Parsed<T> = Result<T, &'static str>;
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Parsed<&'a [u8]> {
        let bytes = self.0.get(..n).ok_or(BAD)?;
        self.0 = &self.0[n..];
        Ok(bytes)
    }
    fn word(&mut self) -> Parsed<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self, max: u16) -> Parsed<u16> {
        let n = u16::from_le_bytes(self.take(2)?.try_into().unwrap());
        if n > max {
            return Err(BAD);
        }
        Ok(n)
    }
    fn text(&mut self) -> Parsed<&'a str> {
        let n = self.count(4096)?;
        let s = self.take(n as usize)?.strip_suffix(&[0]).ok_or(BAD)?;
        if s.contains(&0) {
            return Err(BAD);
        }
        std::str::from_utf8(s).map_err(|_| BAD)
    }
    fn direct(&mut self) -> Parsed<bool> {
        let name = self.text()?;
        self.word()?; // mode value
        let flags = self.word()?;
        self.take(6 * 4)?; // speed and color bounds, speed, direction
        let selection = self.word()?;
        let n = self.count(1024)?;
        self.take(n as usize * 4)?;
        Ok(name.eq_ignore_ascii_case("Direct")
            && flags & HAS_PER_LED_COLOR != 0
            && selection == COLORS_PER_LED)
    }
}

pub(super) fn parse(
    index: u32,
    count: u32,
    bytes: &[u8],
    locations: &mut Vec<String>,
) -> Parsed<Option<Device>> {
    let mut r = Reader(bytes);
    if r.word()? as usize != bytes.len() {
        return Err(BAD);
    }
    if r.word()? != DRAM {
        return Ok(None);
    }
    let name = r.text()?;
    for _ in 0..4 {
        r.text()?;
    } // vendor, description, version, serial
    let location = r.text()?.trim().to_lowercase();
    locations.push(location.clone()); // include ineligible DRAM when checking uniqueness
    if matches!(location.as_str(), "" | "unknown" | "n/a" | "none")
        || name.trim().is_empty()
        || name.chars().chain(location.chars()).any(char::is_control)
    {
        return Ok(None);
    }
    let modes = r.count(128)?;
    let active = r.word()?;
    let mut direct = false;
    for i in 0..modes {
        if r.direct()? && u32::from(i) == active {
            direct = true
        }
    }
    // Exclude grouped/matrix devices and never change the user's mode.
    if !direct || r.count(128)? != 1 {
        return Ok(None);
    }
    r.text()?;
    let kind = r.word()?;
    let min = r.word()?;
    let max = r.word()?;
    let size = r.word()?;
    if kind > 1 || !(min..=max).contains(&size) || r.count(u16::MAX)? != 0 {
        return Ok(None);
    }
    let leds = r.count(256)?;
    if leds == 0 || size != u32::from(leds) {
        return Ok(None);
    }
    for _ in 0..leds {
        r.text()?;
        r.word()?;
    }
    if r.count(256)? != leds || r.0.len() != usize::from(leds) * 4 {
        return Err(BAD);
    }
    Ok(Some(Device {
        name: format!("{name} ({location})"),
        index,
        count,
        location,
        leds,
        identity: bytes[..bytes.len() - r.0.len()].to_vec(),
    }))
}
