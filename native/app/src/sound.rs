//! Process-local gradual wake sound. Never changes the system mixer.
use std::{ptr::null_mut, sync::OnceLock};
use windows_sys::Win32::Media::Audio::*;
const RATE: u32 = 22050;
const SECONDS: u32 = 60;
fn level(second: u32) -> u32 {
    (1 + second * 15 / SECONDS).min(10)
}
fn tone(step: u32) -> Vec<u8> {
    let notes: &[f32] = match step {
        1..=4 => &[523.25, 659.25],
        5 => &[659.25, 880., 659.25, 880.],
        _ => &[960., 1440., 960., 1440.],
    };
    let period = 1. / notes.len() as f32;
    let mut buf = Vec::with_capacity(2 * RATE as usize);
    for i in 0..RATE {
        let note = i as usize * notes.len() / RATE as usize;
        let t = i as f32 / RATE as f32 - period * note as f32;
        let phase = t * std::f32::consts::TAU * notes[note];
        let env = (t / 0.012).min(1.).min((period - t) / 0.018);
        let wave = if step <= 5 {
            (0.9 * phase.sin() + 0.1 * (phase * 2.).sin()) * (-3. * t).exp()
        } else {
            0.85 * phase.sin() - 0.15 * (phase * 3.).sin()
        };
        buf.extend(((wave * env * 3000. * step as f32).round() as i16).to_le_bytes());
    }
    buf
}
fn chime() -> Vec<u8> {
    let size = RATE * 2 * SECONDS;
    let mut buf = Vec::with_capacity((size + 44) as usize);
    buf.extend(b"RIFF");
    buf.extend((36 + size).to_le_bytes());
    buf.extend(b"WAVEfmt ");
    buf.extend(16u32.to_le_bytes());
    buf.extend([1, 0, 1, 0]);
    buf.extend(RATE.to_le_bytes());
    buf.extend((RATE * 2).to_le_bytes());
    buf.extend([2, 0, 16, 0]);
    buf.extend(b"data");
    buf.extend(size.to_le_bytes());
    let mut previous = 0;
    let mut block = Vec::new();
    for second in 0..SECONDS {
        let step = level(second);
        if step != previous {
            block = tone(step);
            previous = step;
        }
        buf.extend_from_slice(&block);
    }
    buf
}
pub fn play() -> bool {
    // The buffer must outlive asynchronous playback. Do not loop back to 10%.
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let data = WAV.get_or_init(chime);
    unsafe {
        PlaySoundW(
            data.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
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
    assert_eq!(data.len(), 44 + 2 * (RATE * SECONDS) as usize);
    assert_eq!(&data[8..12], b"WAVE");
    assert_eq!(
        [0, 12, 16, 20, 35, 36, 59].map(level),
        [1, 4, 5, 6, 9, 10, 10]
    );
    let peaks: Vec<_> = data[44..]
        .chunks_exact(2 * RATE as usize)
        .map(|s| {
            s.chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                .max()
                .unwrap()
        })
        .collect();
    assert!(peaks[0] > 0 && peaks[0] <= 3000);
    assert!(peaks.windows(2).all(|w| w[1] >= w[0]));
    assert!(peaks[36..].iter().all(|peak| *peak == peaks[36]));
}
