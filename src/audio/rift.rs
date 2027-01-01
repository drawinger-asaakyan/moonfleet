//! Звук варп-прыжка. Собирается один раз и хранится готовым: стерео, слои и отголосок
//! слишком тяжелы, чтобы считать их на ходу.
//!
//! Строй взят из варп-переходов Warhammer 40k: низ громче всего остального, вдох перед
//! ударом, треск молний, хор проклятых и колокол в хвосте.

use super::{noise, RATE};
use std::f32::consts::TAU;
use std::sync::OnceLock;

/// Длительность, с.
pub const LENGTH: f32 = 2.8;
/// Когда реальность рвётся, с: до этого вдох. Вспышка на экране приходится сюда же.
pub const HIT: f32 = 0.12;

/// Готовая запись.
pub fn tape() -> &'static [[f32; 2]] {
    static TAPE: OnceLock<Vec<[f32; 2]>> = OnceLock::new();
    TAPE.get_or_init(|| {
        let n = (LENGTH * RATE as f32) as usize;
        let (left, right) = (side(n, 0), side(n, 1));
        let sides = || left.iter().chain(&right);
        let peak = sides().fold(0.0f32, |p, s| p.max(s.abs()));
        (left.iter().zip(&right))
            .map(|(l, r)| [l / peak * LOUD, r / peak * LOUD])
            .collect()
    })
}

const LOUD: f32 = 1.5;
/// Ре, ми-бемоль и ля: малая секунда и тритон режут слух, как и положено варпу.
const CHOIR: [f32; 6] = [73.4, 77.8, 110.0, 146.8, 155.6, 207.7];
/// Обертоны колокола и их сила.
const BELL: [(f32, f32); 6] = [
    (0.5, 0.8),
    (1.0, 1.0),
    (1.19, 0.7),
    (1.5, 0.5),
    (2.0, 0.55),
    (2.74, 0.3),
];
const BOLTS: usize = 22;

/// Резонансный фильтр, пропускает полосу.
#[derive(Default)]
struct Band {
    low: f32,
    band: f32,
}

impl Band {
    fn pass(&mut self, x: f32, freq: f32, damp: f32) -> f32 {
        let f = 2.0 * (freq / RATE as f32 * TAU / 2.0).sin();
        self.low += f * self.band;
        let high = x - self.low - damp * self.band;
        self.band += f * high;
        self.band * damp
    }
}

/// Отголосок огромного нефа.
struct Nave {
    combs: Vec<(Vec<f32>, usize, f32)>,
    spread: Vec<(Vec<f32>, usize)>,
}

impl Nave {
    fn new(channel: usize) -> Nave {
        // Длины у сторон разные, отсюда ширина.
        let room = |n: usize| vec![0.0; n + channel * 37];
        Nave {
            combs: [1687, 1931, 2203, 2557].map(|n| (room(n), 0, 0.0)).into(),
            spread: [556, 225].map(|n| (room(n), 0)).into(),
        }
    }

    fn echo(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for (line, at, dull) in &mut self.combs {
            let old = line[*at];
            // Каждое отражение глуше прежнего.
            *dull += (old - *dull) * 0.45;
            line[*at] = x + *dull * 0.86;
            *at = (*at + 1) % line.len();
            out += old * 0.25;
        }
        for (line, at) in &mut self.spread {
            let old = line[*at];
            line[*at] = out + old * 0.5;
            out = old - line[*at] * 0.5;
            *at = (*at + 1) % line.len();
        }
        out
    }
}

fn side(n: usize, channel: usize) -> Vec<f32> {
    let dt = 1.0 / RATE as f32;
    let mut seed = [0x9e37_79b9, 0x5bd1_e995][channel];
    // Молнии общие для обеих сторон, но каждая на своём месте.
    let mut dice = 0x1357_9bdf;
    let bolts: [(f32, f32); BOLTS] = std::array::from_fn(|i| {
        let late = i as f32 / BOLTS as f32;
        let at = HIT + late * late * 1.5 + noise(&mut dice).abs() * 0.06;
        let pan = noise(&mut dice) * if channel == 0 { -1.0 } else { 1.0 };
        (at, (0.5 + 0.5 * pan) * (1.0 - 0.75 * late))
    });
    let detune = [0.997, 1.004][channel];
    let mut voices = [0.13f32, 0.71, 0.37, 0.9, 0.55, 0.24];
    let (mut sub, mut punch) = (0.0f32, 0.0f32);
    let (mut breath, mut tear, mut arcs) = (Band::default(), Band::default(), Band::default());
    let mut mouth: [Band; 3] = Default::default();
    let mut nave = Nave::new(channel);
    (0..n)
        .map(|i| {
            let t = i as f32 * dt;
            let h = (t - HIT).max(0.0);
            let fade = |rate: f32| (-h * rate).exp();
            let open = t >= HIT;
            let gate = if open { (h * 400.0).min(1.0) } else { 0.0 };
            let white = noise(&mut seed);
            let rise = (t / HIT).min(1.0);

            // Вдох: воздух и голоса втягивает в точку.
            // Слышно сразу, иначе кажется, что клавиша запаздывает.
            let pull = if open {
                fade(160.0)
            } else {
                0.2 * (t * 400.0).min(1.0) + 0.8 * rise * rise * rise
            };
            let inhale = breath.pass(white, 900.0 + 3600.0 * rise * rise, 0.5) * pull * 1.6;

            // Низ: корпус проваливается. Насыщение даёт обертоны, слышные и на ноутбуке.
            sub = (sub + (33.0 + 90.0 * fade(8.0)) * dt).fract();
            let deep = ((sub * TAU).sin() * 2.4).tanh() * fade(1.7) * gate;
            punch += (white - punch) * (0.03 + 0.5 * fade(40.0));
            let blow = punch * fade(13.0) * gate * 2.0;

            // Рвётся ткань реальности: шум сползает вниз и дребезжит.
            let rasp = 0.55 + 0.45 * (h * TAU * (31.0 + 30.0 * fade(3.0))).sin();
            let rip = tear.pass(white, 210.0 + 4300.0 * fade(5.0), 0.35);
            let rip = rip * rasp * fade(3.0) * gate * 2.2;

            // Хор проклятых: голоса срываются вниз, рот открыт на «а».
            let bend = if open {
                0.94 + 0.5 * fade(5.5)
            } else {
                0.8 + 0.6 * rise
            };
            let mut cords = 0.0;
            for (k, (phase, freq)) in voices.iter_mut().zip(CHOIR).enumerate() {
                let shiver = 1.0 + 0.014 * (t * TAU * (4.3 + k as f32 * 0.7)).sin();
                *phase = (*phase + freq * detune * bend * shiver * dt).fract();
                cords += *phase * 2.0 - 1.0;
            }
            let [a, b, c] = &mut mouth;
            let sung = a.pass(cords, 640.0, 0.22)
                + b.pass(cords, 1080.0, 0.16) * 0.7
                + c.pass(cords, 2650.0, 0.12) * 0.35;
            let swell = if open {
                (0.35 + h * 5.0).min(1.0) * fade(1.5)
            } else {
                pull * 0.35
            };
            let choir = sung * swell * 0.62;

            // Колокол по душам экипажа.
            let toll: f32 = (BELL.iter())
                .map(|(r, power)| (h * TAU * 98.0 * r * detune).sin() * power * fade(0.8 + r * 0.7))
                .sum();
            let toll = toll * gate * 0.13;

            // Молнии.
            let crack: f32 = (bolts.iter())
                .filter(|(at, _)| t >= *at && t < at + 0.06)
                .map(|(at, power)| (-(t - at) * 95.0).exp() * power)
                .sum();
            let crack = arcs.pass(white, 3600.0, 0.7) * crack * 1.5;

            let dry = inhale + rip + choir + toll + crack;
            let wet = nave.echo(dry + blow * 0.4);
            let sum = dry + blow + deep * 1.05 + wet * 0.75;
            let end = ((LENGTH - t) / 0.7).min(1.0);
            (sum * 0.9).tanh() * end * end
        })
        .collect()
}
