//! Столкновения кораблей друг с другом.

use crate::physics::Ship;
use crate::vec2::{v2, Vec2};

/// Медленнее этого корабли только расталкиваются, м/с.
const SAFE_SPEED: f64 = 4.0;
/// Урон за каждый м/с сверх безопасной скорости.
const DAMAGE: f64 = 9.0;
const REACH: f64 = 5.0;

pub struct Ram {
    pub at: Vec2,
    pub speed: f64,
    /// Взорвавшиеся баки обоих кораблей.
    pub blasts: Vec<Vec2>,
}

/// Углы одного корабля внутри целых модулей другого.
fn inside(a: &Ship, b: &Ship) -> Vec<Vec2> {
    (a.design.contacts.iter())
        .map(|c| a.to_world(*c))
        .filter(|p| (b.design.module_at(b.to_local(*p))).is_some_and(|m| !b.destroyed[m]))
        .collect()
}

/// Ось, вдоль которой прямоугольники кораблей перекрыты меньше всего: от `b` к `a`.
fn escape(a: &Ship, b: &Ship) -> Vec2 {
    let half = |s: &Ship| v2(s.design.cols as f64, s.design.rows as f64 * 2.0);
    let axes = |s: &Ship| [v2(1.0, 0.0).rotate(s.angle), v2(0.0, 1.0).rotate(s.angle)];
    let spread = |s: &Ship, n: Vec2| {
        let ([x, y], h) = (axes(s), half(s));
        x.dot(n).abs() * h.x + y.dot(n).abs() * h.y
    };
    let gap = a.to_world(Vec2::ZERO) - b.to_world(Vec2::ZERO);
    let [a0, a1] = axes(a);
    let [b0, b1] = axes(b);
    let overlap = |n: Vec2| spread(a, n) + spread(b, n) - gap.dot(n).abs();
    let best = [a0, a1, b0, b1]
        .into_iter()
        .min_by(|p, q| overlap(*p).total_cmp(&overlap(*q)))
        .unwrap_or(a1);
    if gap.dot(best) < 0.0 {
        -best
    } else {
        best
    }
}

/// Расталкивает два корабля и калечит их, если удар сильный.
pub fn collide(a: &mut Ship, b: &mut Ship) -> Option<Ram> {
    if a.crashed || b.crashed {
        return None;
    }
    if (a.pos - b.pos).len() > a.design.radius + b.design.radius + 2.0 {
        return None;
    }
    let mut points = inside(a, b);
    points.extend(inside(b, a));
    if points.is_empty() {
        return None;
    }
    let at = points.iter().fold(Vec2::ZERO, |s, p| s + *p) * (1.0 / points.len() as f64);
    let normal = escape(a, b);
    let (ma, mb) = (1.0 / a.mass(), 1.0 / b.mass());
    let (ia, ib) = (1.0 / a.inertia(), 1.0 / b.inertia());
    let (ra, rb) = (at - a.pos, at - b.pos);

    // Застрявшие корпуса расходятся плавно, лёгкий отступает сильнее.
    let apart = normal * (0.12 / (ma + mb));
    a.pos += apart * ma;
    b.pos += -apart * mb;

    let speed_at = |s: &Ship, arm: Vec2| s.vel + arm.perp() * s.spin;
    let closing = -(speed_at(a, ra) - speed_at(b, rb)).dot(normal);
    if closing <= 0.0 {
        return None;
    }
    let spin = ra.cross(normal).powi(2) * ia + rb.cross(normal).powi(2) * ib;
    let impulse = normal * (1.25 * closing / (ma + mb + spin));
    a.push(ra, impulse, ma, ia);
    b.push(rb, -impulse, mb, ib);

    let mut blasts = Vec::new();
    if closing > SAFE_SPEED {
        let power = (closing - SAFE_SPEED) * DAMAGE;
        // Тяжёлому достаётся меньше.
        let share = |own: f64, other: f64| (2.0 * own / (own + other)).clamp(0.3, 1.7);
        // Обломки мягче целого корабля: победа не должна кончаться гибелью от них.
        let solid = |s: &Ship| if s.alive() { 1.0 } else { 0.3 };
        let (wa, wb) = (solid(a), solid(b));
        // Таранный корпус бьёт сильнее и глубже, а сам страдает меньше.
        let (ha, hb) = (a.design.cfg.ram, b.design.cfg.ram);
        blasts = a.blast(at, REACH * hb.sqrt(), power * share(ma, mb) * wb * hb / ha);
        blasts.extend(b.blast(at, REACH * ha.sqrt(), power * share(mb, ma) * wa * ha / hb));
    }
    Some(Ram {
        at,
        speed: closing,
        blasts,
    })
}
