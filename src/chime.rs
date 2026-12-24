//! A soft three-note chime, made in memory (no sound file to ship).

use std::f64::consts::PI;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

pub fn play() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new(); // must stay in memory while it plays
    let wav = WAV.get_or_init(make);
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

fn make() -> Vec<u8> {
    const RATE: u32 = 22050;
    const N: u32 = RATE * 2;
    let mut w = Vec::with_capacity(44 + N as usize * 2);
    w.extend(b"RIFF");
    w.extend((36 + N * 2).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]); // plain samples, one channel
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 2).to_le_bytes());
    w.extend([2, 0, 16, 0]); // 16 bits
    w.extend(b"data");
    w.extend((N * 2).to_le_bytes());
    for i in 0..N {
        let t = f64::from(i) / f64::from(RATE);
        let mut s = 0.0;
        for (k, note) in [523.25, 659.25, 783.99].into_iter().enumerate() {
            let u = t - k as f64 * 0.22;
            if u > 0.0 {
                s += (2.0 * PI * note * u).sin() * (-u * 3.0).exp() * (u * 60.0).min(1.0);
            }
        }
        w.extend(((s * 6000.0) as i16).to_le_bytes());
    }
    w
}
