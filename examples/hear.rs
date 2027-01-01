//! Звук варп-прыжка в wav, как он выйдет из игры: `--example hear -- ФАЙЛ.wav`.
use moonfleet::audio::{Cue, Mixer, Sound, RATE};

fn main() {
    let path = std::env::args().nth(1).expect("куда писать?");
    let mut mixer = Mixer::new(0.7);
    mixer.play(Cue {
        sound: Sound::Warp,
        pan: 0.0,
        gain: 1.0,
    });
    let mut out = vec![0i16; RATE as usize * 6];
    mixer.render(&mut out);
    let size = out.len() as u32 * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    out.iter().for_each(|s| wav.extend(s.to_le_bytes()));
    std::fs::write(path, wav).expect("не записалось");
}
