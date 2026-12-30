//! The two-note sounds of the first notch (Agent Office): "done" falls, "needs you" rises. Made here, no sound files.
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound { Done, Ask }

const RATE: u32 = 44_100;

/// A 16-bit mono WAV, half a second.
pub fn wav(s: Sound) -> Vec<u8> {
    let notes: [f32; 2] = match s { Sound::Done => [880.0, 659.0], Sound::Ask => [660.0, 880.0] };
    let loud = |t: f32| match t {
        t if !(0.0..=0.3).contains(&t) => 0.0,
        t if t < 0.015 => 0.0001 * 1600f32.powf(t / 0.015),
        t => 0.16 * (0.0001f32 / 0.16).powf(((t - 0.015) / 0.265).min(1.0)),
    };
    let n = RATE / 2;
    let bytes = n * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    for i in 0..n {
        let v: f32 = notes.iter().enumerate().map(|(k, f)| {
            let t = i as f32 / RATE as f32 - 0.02 - k as f32 * 0.13;
            loud(t) * (std::f32::consts::TAU * f * t).sin()
        }).sum();
        w.extend(((v * 32_767.0) as i16).to_le_bytes());
    }
    w
}

/// Kept for the whole run: Windows reads the bytes while it plays.
fn bytes(s: Sound) -> &'static [u8] {
    static W: [OnceLock<Vec<u8>>; 2] = [OnceLock::new(), OnceLock::new()];
    W[s as usize].get_or_init(|| wav(s))
}

/// Starts the sound and returns at once. No sound device: nothing happens.
#[cfg(windows)]
pub fn play(s: Sound) {
    use windows::{Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT}, core::PCWSTR};
    let _ = unsafe { PlaySoundW(PCWSTR(bytes(s).as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(target_os = "macos")]
pub fn play(s: Sound) {
    use objc2::{AllocAnyThread, rc::Retained};
    thread_local! { static NOW: std::cell::RefCell<Option<Retained<objc2_app_kit::NSSound>>> = const { std::cell::RefCell::new(None) }; }
    let data = objc2_foundation::NSData::with_bytes(bytes(s));
    let Some(snd) = objc2_app_kit::NSSound::initWithData(objc2_app_kit::NSSound::alloc(), &data) else { return };
    snd.play();
    NOW.with(|n| *n.borrow_mut() = Some(snd)); // it stops when it is dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_soft_half_second_wav() {
        for s in [Sound::Done, Sound::Ask] {
            let w = wav(s);
            assert_eq!(w.len(), 44 + 44_100);
            assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
            let peak = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
            assert!((4_000..6_000).contains(&peak), "{peak}");
        }
        assert_ne!(wav(Sound::Done), wav(Sound::Ask));
    }
}
