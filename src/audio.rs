//! Звук: эффекты синтезируются на ходу, музыку подаёт `music`.

use crate::film::Tape;
use crate::music::{lock, Ring};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

mod rift;

pub const RATE: u32 = 44_100;
const MAX_VOICES: usize = 28;
/// Записи сведены до предела, а пушки должны быть слышны поверх них.
const MUSIC_LEVEL: f32 = 0.25;
/// Ролик звучит один, поэтому громче.
const FILM_LEVEL: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Sound {
    /// Выстрел, урон снаряда задаёт калибр.
    Shot(f32),
    /// Попадание по броне.
    Hit,
    /// Взрыв, размер в метрах.
    Explosion(f32),
    Launch,
    /// Сигнал о летящей в игрока ракете.
    Alarm,
    /// Удар корпусом, сила 0-1.
    Crunch(f32),
    /// Когитатор докладывает.
    Chime,
    Victory,
    Click,
    /// Слог собеседника, частота голоса.
    Voice(f32),
    /// Покупка в кузне.
    Anvil,
    /// Лазер копит заряд, столько секунд.
    Charge(f32),
    /// Выстрел лазера.
    Beam,
    /// Варп-прыжок.
    Warp,
}

impl Sound {
    /// Длительность, с.
    fn length(self) -> f32 {
        match self {
            Sound::Shot(d) => 0.12 + d * 0.003,
            Sound::Hit => 0.25,
            Sound::Explosion(size) => 0.5 + size * 0.11,
            Sound::Launch => 1.0,
            Sound::Alarm => 0.24,
            Sound::Crunch(_) => 0.8,
            Sound::Chime => 0.5,
            Sound::Victory => 1.3,
            Sound::Click => 0.03,
            Sound::Voice(_) => 0.05,
            Sound::Anvil => 0.7,
            Sound::Charge(time) => time.clamp(0.1, 3.0),
            Sound::Beam => 0.9,
            Sound::Warp => rift::LENGTH,
        }
    }
}

/// Звук с местом в стереопанораме (-1 слева, 1 справа) и громкостью.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub sound: Sound,
    pub pan: f32,
    pub gain: f32,
}

struct Voice {
    cue: Cue,
    t: f32,
    phase: f32,
    low: f32,
}

/// Складывает голоса и гул двигателей в один поток.
pub struct Mixer {
    voices: Vec<Voice>,
    seed: u32,
    volume: f32,
    engine: f32,
    engine_goal: f32,
    boost: f32,
    rumble: (f32, f32),
    hum: f32,
    music: Option<Ring>,
    music_goal: f32,
    music_now: f32,
    /// Звук ролика и сколько уже сыграно. Музыка пока стоит на месте.
    film: Option<(Tape, usize)>,
}

impl Mixer {
    pub fn new(volume: f32) -> Mixer {
        Mixer {
            voices: Vec::new(),
            seed: 0x1234_5678,
            volume,
            engine: 0.0,
            engine_goal: 0.0,
            boost: 0.0,
            rumble: (0.0, 0.0),
            hum: 0.0,
            music: None,
            music_goal: 0.0,
            music_now: 0.0,
            film: None,
        }
    }

    pub fn connect(&mut self, ring: Ring) {
        self.music = Some(ring);
    }

    pub fn film(&mut self, tape: Option<Tape>) {
        self.film = tape.map(|t| (t, 0));
        // После ролика музыка вступает плавно.
        self.music_now = match self.film {
            Some(_) => self.music_goal,
            None => 0.0,
        };
    }

    /// Громкость музыки и эффектов от 0 до 1. Музыка меняется плавно.
    pub fn volumes(&mut self, music: f32, effects: f32) {
        (self.music_goal, self.volume) = (music * MUSIC_LEVEL, effects);
    }

    pub fn play(&mut self, cue: Cue) {
        if cue.gain < 0.02 {
            return;
        }
        if self.voices.len() >= MAX_VOICES {
            // Уходит голос, которому осталось меньше всех: длинный прыжок пальба не обрывает.
            let left = |v: &Voice| v.cue.sound.length() - v.t;
            let last = (0..self.voices.len())
                .min_by(|&a, &b| left(&self.voices[a]).total_cmp(&left(&self.voices[b])));
            self.voices.remove(last.unwrap_or(0));
        }
        self.voices.push(Voice {
            cue,
            t: 0.0,
            phase: 0.0,
            low: 0.0,
        });
    }

    /// Гул двигателей: тяга от 0 до 1.8.
    pub fn engine(&mut self, level: f32, boost: bool) {
        self.engine_goal = level;
        self.boost = if boost { 1.0 } else { 0.0 };
    }

    /// Заполняет чередующиеся левый и правый отсчёты.
    pub fn render(&mut self, out: &mut [i16]) {
        let dt = 1.0 / RATE as f32;
        let music = self.music.clone();
        let mut music = music.as_ref().map(|ring| lock(ring));
        for frame in out.as_chunks_mut::<2>().0 {
            // Нет готового куска: тишина, игра файлы не ждёт.
            let tune = match &mut self.film {
                Some((tape, at)) => {
                    *at += 1;
                    let loud = FILM_LEVEL / MUSIC_LEVEL;
                    tape.get(*at - 1).map(|s| s.map(|v| v * loud))
                }
                None => music.as_mut().and_then(|m| m.pop_front()),
            };
            let tune = tune.unwrap_or_default();
            self.music_now += (self.music_goal - self.music_now) * dt * 5.0;
            let (mut left, mut right) = (0.0, 0.0);
            for v in &mut self.voices {
                let [l, r] = match v.cue.sound {
                    Sound::Warp => v.replay(rift::tape(), dt),
                    _ => [v.sample(noise(&mut self.seed), dt); 2],
                };
                left += l * v.cue.gain * (1.0 - v.cue.pan).min(1.0);
                right += r * v.cue.gain * (1.0 + v.cue.pan).min(1.0);
            }
            // Плавно, чтобы тяга не щёлкала.
            self.engine += (self.engine_goal - self.engine) * dt * 12.0;
            let cut = 0.012 + 0.03 * self.engine + 0.05 * self.boost;
            self.rumble.0 += (noise(&mut self.seed) - self.rumble.0) * cut;
            self.rumble.1 += (self.rumble.0 - self.rumble.1) * cut;
            self.hum = (self.hum + (38.0 + 14.0 * self.engine) * dt).fract();
            let engine = self.rumble.1 * 2.6 + (self.hum * TAU).sin() * 0.05;
            let engine = engine * self.engine.min(1.8);
            for ((slot, s), tune) in frame.iter_mut().zip([left, right]).zip(tune) {
                let sum = (s + engine) * self.volume + tune * self.music_now;
                // Мягкое ограничение вместо хрипа.
                *slot = (sum.tanh() * 32_000.0) as i16;
            }
        }
        self.voices.retain(|v| v.t < v.cue.sound.length());
    }
}

/// Белый шум от -1 до 1.
fn noise(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
}

impl Voice {
    fn tone(&mut self, freq: f32, dt: f32) -> f32 {
        self.phase = (self.phase + freq * dt).fract();
        (self.phase * TAU).sin()
    }
    /// Меандр: голос старого терминала.
    fn beep(&mut self, freq: f32, dt: f32) -> f32 {
        self.tone(freq, dt).signum()
    }
    /// Шум, приглушённый фильтром.
    fn muffled(&mut self, white: f32, cut: f32) -> f32 {
        self.low += (white - self.low) * cut.clamp(0.0, 1.0);
        self.low
    }

    /// Готовая запись вместо синтеза.
    fn replay(&mut self, tape: &[[f32; 2]], dt: f32) -> [f32; 2] {
        let at = (self.t * RATE as f32).round() as usize;
        self.t += dt;
        tape.get(at).copied().unwrap_or_default()
    }

    fn sample(&mut self, white: f32, dt: f32) -> f32 {
        let t = self.t;
        self.t += dt;
        let len = self.cue.sound.length();
        if t >= len {
            return 0.0;
        }
        // Конец всегда сходит в ноль.
        let end = ((len - t) / 0.02).min(1.0);
        let fade = |rate: f32| (-t * rate).exp();
        let out = match self.cue.sound {
            Sound::Shot(d) => {
                let big = (d / 90.0).clamp(0.0, 1.0);
                let crack = self.muffled(white, 0.5 - 0.35 * big) * fade(38.0 - 24.0 * big);
                let thump = self.tone(150.0 - 80.0 * big - t * 200.0, dt);
                crack * 0.7 + thump * fade(26.0 - 14.0 * big) * (0.35 + 0.4 * big)
            }
            Sound::Hit => {
                let ring = (t * 1310.0 * TAU).sin() + (t * 2170.0 * TAU).sin() * 0.6;
                ring * fade(28.0) * 0.16 + white * fade(70.0) * 0.4
            }
            Sound::Explosion(size) => {
                let cut = 0.02 + 0.3 * fade(7.0);
                let boom = self.tone(30.0 + 50.0 * fade(6.0), dt) * fade(3.5) * 0.55;
                let rate = 5.5 / (0.5 + size * 0.09);
                self.muffled(white, cut) * fade(rate) * 1.7 + boom
            }
            Sound::Launch => {
                let rise = (t * 9.0).min(1.0);
                self.muffled(white, 0.1 + 0.25 * fade(2.0)) * rise * fade(2.6) * 1.2
            }
            Sound::Alarm => {
                let freq = if t < 0.12 { 880.0 } else { 660.0 };
                self.beep(freq, dt) * 0.13
            }
            Sound::Crunch(power) => {
                // Стон рвущегося металла.
                let groan = self.tone(95.0 + 40.0 * (t * 31.0).sin() - t * 50.0, dt);
                let ring = (t * 410.0 * TAU).sin() * (t * 633.0 * TAU).sin();
                let scrape = white * (0.3 + 0.3 * (t * 90.0).sin().abs());
                (groan * 0.4 + ring * 0.3 + scrape * 0.4) * fade(5.5) * (0.4 + power * 0.6)
            }
            Sound::Chime => {
                let freq = [330.0, 440.0, 330.0, 220.0][((t / 0.125) as usize).min(3)];
                self.beep(freq, dt) * 0.1
            }
            Sound::Victory => {
                // Низкий хор: квинта и октава.
                let base = if t < 0.45 { 110.0 } else { 146.8 };
                let voice = |f: f32| (t * f * TAU).sin();
                let choir = voice(base) + voice(base * 1.5) * 0.7 + voice(base * 2.0) * 0.5;
                choir * (t * 8.0).min(1.0) * ((len - t) * 3.0).min(1.0) * 0.16
            }
            Sound::Click => self.beep(1500.0, dt) * 0.08,
            // Бинарный кант: голос через решётку вокса.
            Sound::Voice(freq) => self.beep(freq, dt) * (0.6 + 0.4 * (t * 190.0).sin()) * 0.07,
            Sound::Anvil => {
                let ring = |f: f32| (t * f * TAU).sin();
                let steel = ring(1180.0) + ring(1874.0) * 0.6 + ring(2960.0) * 0.35;
                steel * fade(7.0) * 0.16 + white * fade(90.0) * 0.4
            }
            Sound::Charge(_) => {
                // Вой растёт до самого выстрела.
                let rise = t / len;
                let whine = self.tone(180.0 + 1100.0 * rise * rise, dt);
                whine * (0.03 + 0.11 * rise) + white * rise * 0.03
            }
            Sound::Beam => {
                let scream = self.tone(1500.0 * fade(5.0) + 70.0, dt).signum() * fade(6.0);
                let crack = self.muffled(white, 0.1 + 0.6 * fade(12.0)) * fade(5.0);
                let thump = (t * 52.0 * TAU).sin() * fade(7.0);
                scream * 0.16 + crack * 0.8 + thump * 0.5
            }
            // Звучит из записи, см. `replay`.
            Sound::Warp => 0.0,
        };
        out * end
    }
}

/// Отсчётов в куске на 20 мс, оба канала.
const SAMPLES: usize = RATE as usize / 50 * 2;

/// Звуковая карта и поток, который подливает в неё звук.
pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Audio {
    /// None: звуковой карты нет или она занята, игра идёт без звука.
    pub fn open(volume: f32) -> Option<Audio> {
        let device = output::open()?;
        // Заранее, чтобы первый прыжок не заикнулся.
        rift::tape();
        let mixer = Arc::new(Mutex::new(Mixer::new(volume)));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, flag) = (mixer.clone(), stop.clone());
        let thread = std::thread::spawn(move || output::pump(device, &shared, &flag));
        Some(Audio {
            mixer,
            stop,
            thread: Some(thread),
        })
    }

    fn mixer(&self) -> MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn play(&self, cue: Cue) {
        self.mixer().play(cue);
    }
    pub fn engine(&self, level: f32, boost: bool) {
        self.mixer().engine(level, boost);
    }
    pub fn connect(&self, ring: Ring) {
        self.mixer().connect(ring);
    }
    /// Ролик начался или, без записи, кончился.
    pub fn film(&self, tape: Option<Tape>) {
        self.mixer().film(tape);
    }
    pub fn volumes(&self, music: f32, effects: f32) {
        self.mixer().volumes(music, effects);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Вывод через winmm: он есть в любой Windows и сам подгоняет формат под звуковую карту.
#[cfg(windows)]
mod output {
    use super::RATE;
    use super::{Mixer, SAMPLES};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    #[repr(C)]
    struct Format {
        tag: u16,
        channels: u16,
        rate: u32,
        bytes_per_second: u32,
        align: u16,
        bits: u16,
        extra: u16,
    }

    #[repr(C)]
    struct Header {
        data: *mut i16,
        length: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut Header,
        reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(
            out: *mut isize,
            device: u32,
            format: *const Format,
            callback: usize,
            instance: usize,
            flags: u32,
        ) -> u32;
        fn waveOutPrepareHeader(out: isize, header: *mut Header, size: u32) -> u32;
        fn waveOutUnprepareHeader(out: isize, header: *mut Header, size: u32) -> u32;
        fn waveOutWrite(out: isize, header: *mut Header, size: u32) -> u32;
        fn waveOutReset(out: isize) -> u32;
        fn waveOutClose(out: isize) -> u32;
    }

    const DEFAULT_DEVICE: u32 = u32::MAX;
    const DONE: u32 = 1;
    /// 4 куска по 20 мс: задержка меньше 0.1 с.
    const BUFFERS: usize = 4;
    const SIZE: u32 = std::mem::size_of::<Header>() as u32;

    pub type Device = isize;

    /// None: звуковой карты нет или она занята.
    pub fn open() -> Option<Device> {
        let format = Format {
            tag: 1,
            channels: 2,
            rate: RATE,
            bytes_per_second: RATE * 4,
            align: 4,
            bits: 16,
            extra: 0,
        };
        let mut device = 0isize;
        // SAFETY: указатели действительны на время вызова, обратного вызова нет.
        let code = unsafe { waveOutOpen(&mut device, DEFAULT_DEVICE, &format, 0, 0, 0) };
        (code == 0).then_some(device)
    }

    /// Подливает звук в освободившиеся куски, пока не попросят остановиться.
    pub fn pump(device: Device, mixer: &Mutex<Mixer>, stop: &AtomicBool) {
        let mut data = vec![[0i16; SAMPLES]; BUFFERS];
        let mut headers: Vec<Header> = data
            .iter_mut()
            .map(|d| Header {
                data: d.as_mut_ptr(),
                length: (SAMPLES * 2) as u32,
                recorded: 0,
                user: 0,
                flags: 0,
                loops: 0,
                next: std::ptr::null_mut(),
                reserved: 0,
            })
            .collect();
        // Дальше к памяти обращаемся только через этот указатель: флаги меняет драйвер.
        let first = headers.as_mut_ptr();
        let mut queued = [false; BUFFERS];
        // SAFETY: `data` и `headers` не двигаются и живут до waveOutReset ниже, после
        // которого драйвер их не трогает. Кусок пишем, только пока он не в очереди.
        unsafe {
            for i in 0..BUFFERS {
                waveOutPrepareHeader(device, first.add(i), SIZE);
            }
            while !stop.load(Ordering::Relaxed) {
                for (i, busy) in queued.iter_mut().enumerate() {
                    let header = first.add(i);
                    let flags = std::ptr::read_volatile(std::ptr::addr_of!((*header).flags));
                    if *busy && flags & DONE == 0 {
                        continue;
                    }
                    let samples = std::slice::from_raw_parts_mut((*header).data, SAMPLES);
                    mixer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .render(samples);
                    *busy = waveOutWrite(device, header, SIZE) == 0;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            waveOutReset(device);
            for i in 0..BUFFERS {
                waveOutUnprepareHeader(device, first.add(i), SIZE);
            }
            waveOutClose(device);
        }
    }
}

#[cfg(not(windows))]
#[path = "audio/linux.rs"]
mod output;

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Sound; 14] = [
        Sound::Shot(12.0),
        Sound::Shot(90.0),
        Sound::Hit,
        Sound::Explosion(3.0),
        Sound::Explosion(12.0),
        Sound::Launch,
        Sound::Alarm,
        Sound::Crunch(1.0),
        Sound::Chime,
        Sound::Victory,
        Sound::Click,
        Sound::Voice(140.0),
        Sound::Anvil,
        Sound::Warp,
    ];

    fn loudness(out: &[i16]) -> f64 {
        let sum: f64 = out.iter().map(|&s| (s as f64).powi(2)).sum();
        (sum / out.len() as f64).sqrt()
    }

    #[test]
    fn every_sound_is_heard_and_ends() {
        for sound in ALL {
            let mut m = Mixer::new(0.6);
            m.play(Cue {
                sound,
                pan: 0.0,
                gain: 1.0,
            });
            let mut out = vec![0; RATE as usize * 7];
            m.render(&mut out);
            assert!(loudness(&out[..2000]) > 60.0, "{sound:?} не слышно");
            assert!(m.voices.is_empty() && loudness(&out[RATE as usize * 6..]) < 1.0);
        }
    }

    #[test]
    fn film_sounds_alone_and_music_waits_for_it() {
        let mut m = Mixer::new(0.0);
        let ring = Ring::default();
        lock(&ring).extend([[0.5; 2]; 4000]);
        m.connect(ring.clone());
        m.volumes(1.0, 0.0);
        m.film(Some(std::sync::Arc::new(vec![[0.5; 2]; 1000])));
        let mut out = vec![0; 2000];
        m.render(&mut out);
        assert!(loudness(&out[200..]) > 5000.0);
        assert_eq!(lock(&ring).len(), 4000);
        // Запись кончилась раньше картинки: тишина, а не музыка.
        m.render(&mut out);
        assert!(loudness(&out) < 1.0 && lock(&ring).len() == 4000);
        m.film(None);
        m.render(&mut out);
        assert!(out[0].abs() < 50 && lock(&ring).len() == 3000);
    }

    #[test]
    fn warp_inhales_strikes_low_and_survives_a_barrage() {
        let tape = rift::tape();
        assert!(tape
            .iter()
            .flatten()
            .all(|s| s.is_finite() && s.abs() < 1.6));
        let power = |from: f32, to: f32| {
            let part = &tape[(from * RATE as f32) as usize..(to * RATE as f32) as usize];
            part.iter().map(|s| s[0] * s[0]).sum::<f32>() / part.len() as f32
        };
        // Вдох тише удара, хвост тает, щелчка в конце нет.
        let hit = power(rift::HIT, rift::HIT + 0.2);
        assert!(hit > 4.0 * power(0.0, rift::HIT * 0.7) && hit > 10.0 * power(2.0, 2.4));
        assert!(tape[tape.len() - 1].iter().all(|s| s.abs() < 1e-3));
        // Стороны разные: звук широкий.
        assert!(tape.iter().any(|s| (s[0] - s[1]).abs() > 0.3));

        let mut m = Mixer::new(0.6);
        let cue = |sound| Cue {
            sound,
            pan: 0.0,
            gain: 1.0,
        };
        m.play(cue(Sound::Warp));
        (0..100).for_each(|_| m.play(cue(Sound::Shot(12.0))));
        assert!(m.voices.iter().any(|v| v.cue.sound == Sound::Warp));
    }

    #[test]
    fn pan_and_engine_work_and_crowd_does_not_clip() {
        let mut m = Mixer::new(0.6);
        m.play(Cue {
            sound: Sound::Explosion(5.0),
            pan: 1.0,
            gain: 1.0,
        });
        let mut out = vec![0; 8000];
        m.render(&mut out);
        let side = |k: usize| out.iter().skip(k).step_by(2).copied().collect::<Vec<_>>();
        assert!(loudness(&side(0)) < 1.0 && loudness(&side(1)) > 500.0);

        let mut m = Mixer::new(0.6);
        m.engine(1.0, false);
        m.render(&mut vec![0; RATE as usize]);
        let mut out = vec![0; RATE as usize];
        m.render(&mut out);
        assert!(loudness(&out) > 100.0, "{}", loudness(&out));

        for _ in 0..200 {
            m.play(Cue {
                sound: Sound::Explosion(9.0),
                pan: 0.0,
                gain: 1.0,
            });
        }
        assert!(m.voices.len() <= MAX_VOICES);
    }

    #[test]
    fn music_follows_its_own_volume_and_never_blocks() {
        let ring = Ring::default();
        lock(&ring).extend(vec![[0.8, -0.8]; RATE as usize]);
        let mut mixer = Mixer::new(0.0);
        mixer.connect(ring.clone());
        mixer.volumes(1.0, 0.0);
        let mut out = vec![0i16; RATE as usize * 2];
        mixer.render(&mut out);
        let wanted = (0.8 * MUSIC_LEVEL).tanh() * 32_000.0;
        let last = &out[out.len() - 2..];
        assert!((last[0] as f32 - wanted).abs() < 400.0 && last[1] < 0);
        // Громкость нарастает, а не щёлкает.
        assert!(out[0].abs() < 50);
        // Поток с музыкой не успел: тишина вместо ожидания.
        mixer.render(&mut out);
        assert!(lock(&ring).is_empty() && out.iter().all(|&s| s == 0));
    }
}
