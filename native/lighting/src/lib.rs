//! Blocking, opt-in calls only. Use a trusted local OpenRGB server, with
//! one controller per module. Do not rescan during a write: SDK v2 has
//! index addressing, no atomic compare-and-set and no UpdateLEDs ACK.
//! https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Documentation/OpenRGBSDK.md
#![deny(unsafe_code)]
pub mod board;
#[cfg(windows)]
pub mod corsair;
#[cfg(windows)]
mod dram;
pub mod effects;
#[cfg(windows)]
pub mod lamp;
#[cfg(windows)]
mod pawnio;

use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};
mod descriptor;
#[cfg(test)]
mod tests;

const VERSION: u32 = 2;
const COUNT: u32 = 0;
const DATA: u32 = 1;
const NEGOTIATE: u32 = 40;
const UPDATE: u32 = 1050;
const CHANGED: &str = "OpenRGB target changed or ambiguous; rediscover and confirm again";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Display only. Editing the label cannot redirect a write.
    pub name: String,
    index: u32,
    count: u32,
    location: String,
    leds: u16,
    // Exact descriptor excluding current LED colors. Includes serial, modes and layout.
    identity: Vec<u8>,
}

/// Read-only. Call only after opt-in. Empty means no eligible DRAM modules.
pub fn discover() -> Result<Vec<Device>, String> {
    Client::local()?.scan(None)
}

/// Call after confirming the selected module. Success means sent, not applied.
pub fn set_color(device: &Device, rgb: [u8; 3]) -> Result<(), String> {
    Client::local()?.set(device, rgb)
}

struct Client {
    socket: TcpStream,
    deadline: Instant,
    budget: usize,
}
fn network(e: io::Error) -> String {
    format!("OpenRGB SDK: {e}")
}
impl Client {
    fn local() -> Result<Self, String> {
        Self::connect(([127, 0, 0, 1], 6742).into())
    }
    fn connect(addr: SocketAddr) -> Result<Self, String> {
        let deadline = Instant::now() + Duration::from_secs(4);
        let socket =
            TcpStream::connect_timeout(&addr, Duration::from_millis(500)).map_err(network)?;
        let mut client = Self {
            socket,
            deadline,
            budget: 4 * 1024 * 1024,
        };
        if client.number(NEGOTIATE, &VERSION.to_le_bytes())? < VERSION {
            return Err("OpenRGB SDK protocol v2 or newer required".into());
        }
        Ok(client)
    }
    fn timeout(&self) -> Result<Duration, String> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .map(|d| d.min(Duration::from_secs(1)))
            .ok_or_else(|| "OpenRGB deadline exceeded".into())
    }
    fn send(&mut self, index: u32, id: u32, body: &[u8]) -> Result<(), String> {
        let mut packet = b"ORGB".to_vec();
        for n in [index, id, body.len() as u32] {
            packet.extend(n.to_le_bytes());
        }
        packet.extend(body);
        let mut rest = packet.as_slice();
        while !rest.is_empty() {
            self.socket
                .set_write_timeout(Some(self.timeout()?))
                .map_err(network)?;
            let n = self.socket.write(rest).map_err(network)?;
            if n == 0 {
                return Err("OpenRGB write failed".into());
            }
            rest = &rest[n..];
        }
        Ok(())
    }
    fn read(&mut self, mut buf: &mut [u8]) -> Result<(), String> {
        while !buf.is_empty() {
            self.socket
                .set_read_timeout(Some(self.timeout()?))
                .map_err(network)?;
            let n = self.socket.read(buf).map_err(network)?;
            if n == 0 {
                return Err("Truncated OpenRGB reply".into());
            }
            buf = &mut buf[n..];
        }
        Ok(())
    }
    fn request(&mut self, index: u32, id: u32, body: &[u8]) -> Result<Vec<u8>, String> {
        self.send(index, id, body)?;
        let mut h = [0; 16];
        self.read(&mut h)?;
        // Never skip asynchronous device-list changes or other unsolicited packets.
        if &h[..4] != b"ORGB" || h[4..8] != index.to_le_bytes() || h[8..12] != id.to_le_bytes() {
            return Err("Unexpected OpenRGB reply; rediscover".into());
        }
        let len = u32::from_le_bytes(h[12..].try_into().unwrap()) as usize;
        if len > 256 * 1024 || len > self.budget || (id != DATA && len != 4) {
            return Err("Invalid OpenRGB packet size".into());
        }
        self.budget -= len;
        let mut data = vec![0; len];
        self.read(&mut data)?;
        Ok(data)
    }
    fn number(&mut self, id: u32, body: &[u8]) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.request(0, id, body)?
                .try_into()
                .map_err(|_| "Invalid OpenRGB number")?,
        ))
    }
    fn scan(&mut self, target: Option<&Device>) -> Result<Vec<Device>, String> {
        let count = self.number(COUNT, &[])?;
        if count > 64 {
            return Err("Too many OpenRGB controllers".into());
        }
        if target.is_some_and(|d| d.count != count) {
            return Err(CHANGED.into());
        }
        let mut devices = Vec::new();
        let mut locations = Vec::new();
        // Re-read the intended index last to minimize the index race.
        let last = target.map(|d| d.index);
        for i in (0..count).filter(|&i| Some(i) != last).chain(last) {
            let bytes = self.request(i, DATA, &VERSION.to_le_bytes())?;
            if let Some(d) = descriptor::parse(i, count, &bytes, &mut locations)? {
                devices.push(d)
            }
        }
        devices.retain(|d| locations.iter().filter(|l| **l == d.location).count() == 1);
        Ok(devices)
    }
    fn set(&mut self, d: &Device, [r, g, b]: [u8; 3]) -> Result<(), String> {
        if !self.scan(Some(d))?.contains(d) {
            return Err(CHANGED.into());
        }
        let mut data = (6 + 4 * u32::from(d.leds)).to_le_bytes().to_vec();
        data.extend(d.leds.to_le_bytes());
        for _ in 0..d.leds {
            data.extend([r, g, b, 0]);
        }
        self.send(d.index, UPDATE, &data)
    }
}
