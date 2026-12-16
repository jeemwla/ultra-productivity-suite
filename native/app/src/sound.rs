//! A process-local, memory-backed chime. Does not change the system volume.
use std::{ptr::null_mut, sync::OnceLock};
use windows_sys::Win32::Media::Audio::*;
const RATE: u32 = 22050;
fn chime() -> Vec<u8> {
    let mut buf = Vec::with_capacity((RATE * 2 + 44) as usize);
    buf.extend(b"RIFF");
    buf.extend((36 + RATE * 2).to_le_bytes());
    buf.extend(b"WAVEfmt ");
    buf.extend(16u32.to_le_bytes());
    buf.extend([1, 0, 1, 0]);
    buf.extend(RATE.to_le_bytes());
    buf.extend((RATE * 2).to_le_bytes());
    buf.extend([2, 0, 16, 0]);
    buf.extend(b"data");
    buf.extend((RATE * 2).to_le_bytes());
    for i in 0..RATE {
        let t = i as f32 / RATE as f32;
        let phase = t % 0.32;
        let env = if t > 0.64 {
            0.0
        } else {
            (phase * 100.).min(1.) * (1. - phase / 0.30).max(0.)
        };
        let hz = if t < 0.32 { 660. } else { 880. };
        let wave = (t * std::f32::consts::TAU * hz).sin();
        buf.extend(((wave * env * 11000.) as i16).to_le_bytes());
    }
    buf
}
pub fn play() -> bool {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    // PlaySound retains this pointer for the whole loop. The allocation is static.
    let data = WAV.get_or_init(chime);
    unsafe {
        PlaySoundW(
            data.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT,
        ) != 0
    }
}
pub fn stop() {
    unsafe {
        PlaySoundW(std::ptr::null(), null_mut(), 0);
    }
}
#[test]
fn waveform_is_valid_without_playing_it() {
    let data = chime();
    assert_eq!(data.len(), 44 + 2 * RATE as usize);
    assert_eq!(&data[8..12], b"WAVE");
    assert!(data[44..].iter().any(|x| *x != 0));
}
