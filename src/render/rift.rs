//! Варп-прыжок, как в Battlefleet Gothic и роликах по Warhammer 40k: разлом схлопывается
//! там, где корабль был, раскрывается там, где он теперь, между ними ветвятся молнии,
//! а чернильные облака ещё висят, когда корабль уже улетел.

use super::{dither, key, trail, unit, View};
use crate::canvas::Canvas;
use crate::effects::Rift;
use crate::game::Game;
use crate::screen::Rgb;
use crate::vec2::{v2, Vec2};

/// Варп: от раскалённой середины к чернилам.
pub(super) const WARP: [Rgb; 7] = [
    (255, 232, 255),
    (255, 142, 220),
    (226, 58, 184),
    (154, 62, 226),
    (94, 34, 166),
    (54, 18, 100),
    (28, 8, 54),
];

/// Когда рвётся реальность, с: совпадает с ударом в звуке.
const HIT: f64 = 0.12;

/// Плавный шум от 0 до 1.
fn cloud(p: Vec2, salt: u64) -> f64 {
    let (x, y) = (p.x.floor(), p.y.floor());
    let ease = |v: f64| v * v * (3.0 - 2.0 * v);
    let (u, v) = (ease(p.x - x), ease(p.y - y));
    let at = |dx: i64, dy: i64| unit(key(x as i64 + dx, y as i64 + dy, salt));
    let row = |dy| at(0, dy) * (1.0 - u) + at(1, dy) * u;
    row(0) * (1.0 - v) + row(1) * v
}

/// Доля пути от `from` до `to`, от 0 до 1.
fn part(age: f64, from: f64, to: f64) -> f64 {
    ((age - from) / (to - from)).clamp(0.0, 1.0)
}

/// Облака: рисуются под кораблями, чтобы не прятать бой.
pub(super) fn storm(game: &Game, view: &View, c: &mut Canvas) {
    for r in &game.effects.rifts {
        let age = r.age();
        let fade = 1.0 - part(age, 0.35, Rift::LIFE);
        let heat = 1.0 - part(age, HIT, 1.0);
        // Там, где корабль исчез, вихрь стягивается; там, где появился, расходится.
        let shrunk = r.size * (2.3 - 0.7 * part(age, 0.0, 0.5));
        let grown = r.size * (0.6 + 1.7 * part(age, 0.0, 0.3).sqrt());
        for (at, size, spin, salt) in [(r.from, shrunk, 1.0, 53), (r.to, grown, -1.0, 54)] {
            for (x, y) in view.around(at, size, c) {
                let way = view.world(x, y) - at;
                let q = way.len() / size;
                if q >= 1.0 {
                    continue;
                }
                // Чем ближе к середине, тем сильнее закручено.
                let turned = way.rotate(spin * (age * 2.6 + 2.4 * (1.0 - q))) * (3.4 / r.size);
                let drift = v2(r.seed as f64 % 97.0, age * 0.8);
                let big = cloud(turned + drift, salt);
                let small = cloud(turned * 2.3 + drift, salt + 2);
                let n = big * 0.65 + small * 0.35;
                let thick = (n * 1.3 + 0.55 - q * q * 1.25) * (0.25 + 0.75 * fade) - 0.3;
                let grain = dither(x, y);
                if thick < 0.12 + 0.3 * grain || fade * 1.6 < grain {
                    continue;
                }
                // Светятся прожилки, остальное чернила.
                let vein = 1.0 - ((n - 0.5) * 7.0).abs();
                let light = heat * (vein.max(0.0) * 0.8 + (1.0 - q) * 0.55) + 0.12 * grain;
                let tone = match light {
                    l if l > 0.95 => 2,
                    l if l > 0.55 => 3,
                    l if l > 0.3 => 4,
                    l if l > 0.14 => 5,
                    _ => 6,
                };
                c.set(x, y, WARP[tone]);
            }
        }
    }
}

/// Пространство рвётся: строки вокруг разлома съезжают вбок.
fn tear(r: &Rift, at: Vec2, view: &View, c: &mut Canvas) {
    let power = 1.0 - part(r.age(), 0.0, 0.34);
    if power <= 0.0 {
        return;
    }
    let reach = r.size * 2.4;
    let (x0, y0) = view.pixel(at + v2(-reach, reach));
    let (x1, y1) = view.pixel(at + v2(reach, -reach));
    let (x0, x1) = (x0.max(0), x1.min(c.w as i64 - 1));
    let beat = (r.age() * 30.0) as u64;
    for y in y0.max(0)..=y1.min(c.h as i64 - 1) {
        let near = 1.0 - ((y - (y0 + y1) / 2) as f64 * 2.0 / (y1 - y0).max(1) as f64).abs();
        let dice = unit(key(y.div_euclid(2), beat as i64, 57)) - 0.5;
        let shift = (dice * near * power * r.size * 0.9 / view.px.x).round() as i64;
        if shift == 0 || x0 > x1 {
            continue;
        }
        let row: Vec<Rgb> = (x0..=x1).map(|x| c.get(x as usize, y as usize)).collect();
        for x in x0..=x1 {
            let from = (x + shift).clamp(x0, x1) - x0;
            c.set(x, y, row[from as usize]);
        }
    }
}

/// Раскалённый разрыв поперёк пути: `wide` вдоль пути, `tall` поперёк.
fn gash(r: &Rift, at: Vec2, (wide, tall): (f64, f64), view: &View, c: &mut Canvas) {
    if wide < view.px.x * 0.5 || tall < view.px.y {
        return;
    }
    let dir = r.dir();
    let beat = (r.age() * 40.0) as i64;
    for (x, y) in view.around(at, wide.max(tall) * 1.5, c) {
        let way = view.world(x, y) - at;
        let (along, across) = (way.dot(dir) / wide, way.dot(dir.perp()) / tall);
        // Край рваный и дрожит.
        let notch = cloud(
            v2(across * 5.0, along.signum() * 9.0 + beat as f64 * 3.0),
            58,
        );
        let q = (along * along + across * across).sqrt() * (0.75 + 0.5 * notch);
        let tone = match q + 0.22 * (dither(x, y) - 0.5) {
            q if q < 0.72 => 0,
            q if q < 0.9 => 1,
            q if q < 1.08 => 2,
            q if q < 1.26 => 3,
            _ => continue,
        };
        c.set(x, y, WARP[tone]);
    }
}

/// Молния: ломаная с отростками. `salt` меняется, и разряд каждый раз новый.
fn bolt(from: Vec2, to: Vec2, salt: u64, forks: bool, view: &View, c: &mut Canvas) {
    let way = to - from;
    let (len, side) = (way.len(), way.perp());
    let joints = (len / 3.5).ceil().clamp(3.0, 24.0) as i64;
    let mut last = from;
    for i in 1..=joints {
        let k = i as f64 / joints as f64;
        let bow = (k * std::f64::consts::PI).sin();
        let dice = |n: u64| unit(key(i, n as i64, salt & 0xff)) - 0.5;
        let sway = (dice(salt) * 2.6 / joints as f64 + dice(salt / 7) * 0.12) * bow;
        let next = from + way * k + side * sway;
        // Ореол под ярким стержнем.
        trail(view, last, next, |_, x, y| {
            c.set(x + 1, y, WARP[3]);
            c.set(x, y + 1, WARP[3]);
        });
        let core = if dice(salt + 3) > -0.1 {
            WARP[0]
        } else {
            WARP[1]
        };
        trail(view, last, next, |_, x, y| c.set(x, y, core));
        if forks && dice(salt + 5) > 0.22 {
            let turn = dice(salt + 9) * 2.4;
            let tip = next + (way * (1.0 / len.max(1e-9))).rotate(turn) * (len * 0.16).min(12.0);
            bolt(next, tip, salt + i as u64, false, view, c);
        }
        last = next;
    }
}

/// Сам переход: поверх кораблей, но коротко.
pub(super) fn rifts(game: &Game, view: &View, c: &mut Canvas) {
    for r in &game.effects.rifts {
        let (age, dir) = (r.age(), r.dir());
        tear(r, r.from, view, c);
        tear(r, r.to, view, c);

        // Корабль растянуло вдоль пути.
        let smear = 1.0 - part(age, 0.0, 0.26);
        let lanes = (r.size * 0.7 / view.px.y) as i64;
        for lane in -lanes..=lanes {
            let dice = unit(key(lane, r.seed as i64, 59));
            if dice > smear * 0.55 {
                continue;
            }
            let off = dir.perp() * (lane as f64 * view.px.y);
            let tail = (1.0 - smear) * (0.6 + dice);
            let from = r.from + (r.to - r.from) * tail.min(0.95) + off;
            let tone = WARP[1 + (dice * 40.0) as usize % 3];
            trail(view, from, r.to + off, |d, x, y| {
                if unit(key((d * 0.7) as i64, lane, 60)) < 0.35 + 0.5 * smear {
                    c.set(x, y, tone);
                }
            });
        }

        // Ударная волна.
        let wave = part(age, HIT, 0.62);
        if wave > 0.0 && wave < 1.0 {
            let size = r.size * (0.8 + 3.0 * wave.sqrt());
            let thick = 0.3 + 1.3 * (1.0 - wave);
            for (x, y) in view.around(r.to, size + thick, c) {
                let gap = ((view.world(x, y) - r.to).len() - size).abs() / thick;
                if gap < 1.0 && (1.0 - gap * 0.6) * (1.0 - wave) * 1.5 > dither(x, y) {
                    c.set(x, y, WARP[1 + (gap * 1.5 + wave * 2.0) as usize]);
                }
            }
        }

        // Разряды: сначала между разломами, потом ползают по облакам.
        let beat = r.seed ^ ((age * 20.0) as u64 * 131);
        if age < 0.42 {
            bolt(r.from, r.to, beat, true, view, c);
            if age < 0.24 {
                bolt(r.to, r.from, beat + 41, true, view, c);
            }
        }
        for (i, at) in [r.from, r.to, r.from, r.to].into_iter().enumerate() {
            let dice = |n: i64| unit(key(beat as i64 & 0xffff, n + i as i64 * 8, 61));
            if dice(0) < 0.85 * (1.0 - part(age, 0.2, 1.3)) {
                let out = v2(1.0, 0.0).rotate(dice(1) * std::f64::consts::TAU);
                let bend = out.rotate(0.6 + dice(2) * 1.4);
                let far = r.size * (1.2 + 0.9 * dice(3));
                bolt(
                    at + out * r.size * 0.5,
                    at + bend * far,
                    beat + i as u64,
                    false,
                    view,
                    c,
                );
            }
        }

        // Старый разлом смыкается в щель, новый распахивается и гаснет.
        let shut = 1.0 - part(age, 0.0, 0.3);
        gash(
            r,
            r.from,
            (r.size * shut * shut, r.size * 1.25 * shut.sqrt()),
            view,
            c,
        );
        let burst = part(age, 0.0, HIT).sqrt();
        let gone = 1.0 - part(age, HIT, 0.4);
        let open = (
            r.size * 0.95 * burst * gone * gone,
            r.size * 1.25 * burst * gone.sqrt(),
        );
        gash(r, r.to, open, view, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::physics::{Command, TICK_HZ};
    use crate::render::Renderer;

    /// Сколько пикселей варп-красок на экране, а сколько из них белых.
    fn ether(g: &Game) -> (usize, usize) {
        let mut renderer = Renderer::default();
        let c = renderer.paint(g, (120, 45));
        let all = (0..c.w * c.h).map(|i| c.get(i % c.w, i / c.w));
        let found: Vec<Rgb> = all.filter(|p| WARP.contains(p)).collect();
        (found.len(), found.iter().filter(|p| **p == WARP[0]).count())
    }

    #[test]
    fn rift_flares_lingers_and_leaves_nothing() {
        let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (120, 45));
        g.boot = 0.0;
        g.ship.pos = v2(600.0, 200.0);
        g.camera = g.ship.pos;
        let calm = ether(&g).0;
        let wait = |g: &mut Game, secs: f64| {
            (0..(secs * TICK_HZ as f64) as usize).for_each(|_| g.step(Command::default()));
        };
        g.effects.warp(v2(590.0, 200.0), v2(615.0, 205.0), 8.0);
        // Один конец далеко за краем экрана: не падает.
        g.effects.warp(v2(-500.0, 900.0), v2(600.0, 200.0), 8.0);
        g.effects.warp(v2(600.0, 200.0), v2(600.0, 200.0), 8.0);
        wait(&mut g, HIT);
        let flash = ether(&g);
        assert!(flash.0 > calm + 500 && flash.1 > 50, "{flash:?}");
        wait(&mut g, 0.9);
        let cloud = ether(&g);
        assert!(cloud.0 > calm && cloud.0 < flash.0 && cloud.1 < flash.1 / 4);
        wait(&mut g, Rift::LIFE);
        assert!(g.effects.rifts.is_empty());
    }
}
