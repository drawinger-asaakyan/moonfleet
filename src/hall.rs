//! Рисует тренировочный ангар: стальные стены, рёбра, лампы под потолком и полосатый порог.

use crate::canvas::{mix, scale, Canvas};
use crate::effects::hash;
use crate::screen::Rgb;
use crate::vec2::{v2, Vec2};

/// Шаг рёбер и ламп, м.
const BAY: f64 = 52.0;
const STEEL: [Rgb; 4] = [(12, 16, 26), (26, 34, 50), (40, 52, 70), (72, 88, 112)];
const HAZARD: [Rgb; 2] = [(214, 164, 48), (28, 24, 20)];
const LAMP: Rgb = (255, 226, 160);

/// Цвет стены или пола в точке мира. `px`: размер пикселя в метрах.
fn paint(p: Vec2, size: Vec2, px: Vec2, dots: f64) -> Rgb {
    let (rib, bay) = (p.x.rem_euclid(BAY), (p.x / BAY).floor());
    let hazard = |v: f64| HAZARD[usize::from(v.rem_euclid(6.0) < 3.0)];
    if p.y < 0.0 {
        // Пол: светлая кромка, полосы, дальше плиты.
        return match -p.y {
            d if d < px.y => (150, 158, 168),
            d if d < 2.6 => hazard(p.x + d),
            d if d < 3.2 => STEEL[0],
            d if (d % 9.0) < px.y || p.x.rem_euclid(18.0) < px.x => STEEL[0],
            _ => STEEL[1],
        };
    }
    let out = (-p.x).max(p.x - size.x).max(p.y - size.y);
    if out > 0.0 {
        return match out {
            d if d < px.x.max(px.y) => (150, 158, 168),
            d if d < 3.0 => STEEL[2],
            d if d < 3.6 => STEEL[0],
            _ if (p.x + p.y).rem_euclid(14.0) < px.x => STEEL[1],
            _ => STEEL[0],
        };
    }
    // Лампа у потолка и конус света от неё.
    let (side, down) = ((rib - BAY / 2.0).abs(), size.y - p.y);
    if down < 3.0 && side < 7.0 {
        return if down < 2.2 { LAMP } else { scale(LAMP, 0.5) };
    }
    let cone = 7.0 + down * 0.32;
    let light = (1.0 - side / cone).clamp(0.0, 1.0) * (1.0 - down / size.y * 0.8);
    let light = ((light * 4.0 + dots).floor() / 4.0).clamp(0.0, 1.0);
    // Ребро жёсткости: светлая грань слева, тень справа.
    let (edge, tone) = match rib {
        r if r < 0.8 => (true, 3),
        r if r < 3.2 => (true, 2),
        r if r < 4.0 => (true, 0),
        _ => (false, 1),
    };
    let row = (p.y / 15.0).floor();
    let (u, v) = ((rib - 4.0).rem_euclid(16.0), p.y.rem_euclid(15.0));
    let id = hash((bay as i64 as u64) << 24 ^ (row as u64) << 8 ^ ((rib - 4.0) / 16.0) as u64);
    let mut color = match () {
        _ if edge && v > 7.0 && v < 7.0 + px.y && rib > 1.2 => STEEL[0],
        _ if edge => STEEL[tone],
        _ if u < px.x || v < px.y => STEEL[0],
        // Решётки и редкие огоньки на щитах.
        _ if id.is_multiple_of(7) && (4.0..12.0).contains(&u) && (4.0..11.0).contains(&v) => {
            STEEL[if v % 2.0 < 1.0 { 0 } else { 2 }]
        }
        _ if id % 9 == 4 && (u - 8.0).abs() < 0.7 && (v - 9.0).abs() < 0.7 => (62, 180, 86),
        _ => STEEL[1],
    };
    if (22.0..24.0).contains(&p.y) && !edge {
        // Разметка высоты вдоль стены.
        color = mix(
            color,
            HAZARD[0],
            if p.x.rem_euclid(8.0) < 5.0 { 0.35 } else { 0.0 },
        );
    }
    mix(color, (150, 186, 236), light * 0.2)
}

/// Стены, пол и потолок на весь экран. `world` переводит пиксель в метры.
pub fn draw(size: Vec2, px: Vec2, world: impl Fn(i64, i64) -> Vec2, c: &mut Canvas) {
    for y in 0..c.h as i64 {
        for x in 0..c.w as i64 {
            let p = world(x, y);
            // Номер точки мира, чтобы узор не полз за камерой.
            let (i, j) = ((p.x / px.x).floor() as i64, (p.y / px.y).floor() as i64);
            let dots = [0.1, 0.6, 0.85, 0.35][((i & 1) + 2 * (j & 1)) as usize];
            c.set(x, y, paint(p, size, px, dots));
        }
    }
}

/// Откуда смотреть, чтобы зал не уезжал за край экрана.
pub fn frame(at: Vec2, size: Vec2, seen: Vec2) -> Vec2 {
    let hold = |v: f64, whole: f64, seen: f64| {
        let (low, high) = (seen / 2.0 - 12.0, whole - seen / 2.0 + 12.0);
        if low < high {
            v.clamp(low, high)
        } else {
            whole / 2.0
        }
    };
    v2(hold(at.x, size.x, seen.x), hold(at.y, size.y, seen.y))
}
