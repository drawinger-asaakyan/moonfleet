use crate::vec2::{v2, Vec2};
use serde::{Deserialize, Serialize};

/// Рельеф луны: волны, кратеры, ровные площадки и следы боя поверх них.
#[derive(Clone, Debug)]
pub struct Terrain {
    flat: bool,
    /// Насколько бой сдвинул грунт, см. Вниз со знаком минус.
    dug: Vec<i16>,
    /// Копоть, 255: сплошная.
    burnt: Vec<u8>,
    /// Номер последней правки каждого куска; ноль: нетронут.
    versions: Vec<u32>,
    version: u32,
    /// Ангар: ширина и высота. Пол стальной, следов на нём не остаётся.
    pub hall: Option<Vec2>,
}

/// Шаг сетки, на которой лежат следы боя, м.
const GRID: f64 = 0.5;
/// Откуда она начинается: корабль может ненадолго вылететь за край арены.
const WEST: f64 = -200.0;
/// Точек в куске: кусками следы идут напарнику.
const PATCH: usize = 32;
const PATCHES: usize = 100;
/// Ниже этого грунт не копается, м.
const BEDROCK: f64 = 4.0;

/// Кусок следов боя для пересылки.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    index: u8,
    pub version: u32,
    dug: Vec<i16>,
    burnt: Vec<u8>,
}

const CRATERS: [(f64, f64, f64); 5] = [
    (150.0, 45.0, 14.0),
    (395.0, 30.0, 10.0),
    (730.0, 60.0, 18.0),
    (930.0, 25.0, 8.0),
    (1090.0, 40.0, 12.0),
];
/// Площадки: центр, полуширина, высота.
pub const PADS: [(f64, f64, f64); 3] = [
    (270.0, 45.0, 26.0),
    (600.0, 55.0, 22.0),
    (1010.0, 45.0, 30.0),
];

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Terrain {
    pub fn moon() -> Self {
        Self::new(false)
    }
    /// Плоскость на высоте 0, для тестов.
    pub fn flat() -> Self {
        Self::new(true)
    }
    /// Закрытый ангар с ровным полом.
    pub fn hall(size: Vec2) -> Self {
        Terrain {
            hall: Some(size),
            ..Self::new(true)
        }
    }

    /// Здесь грунт, стена или потолок.
    pub fn blocks(&self, p: Vec2) -> bool {
        p.y <= self.height(p.x) || self.walled(p)
    }

    /// За стеной или потолком ангара.
    pub fn walled(&self, p: Vec2) -> bool {
        (self.hall).is_some_and(|h| p.x < 0.0 || p.x > h.x || p.y > h.y)
    }

    fn new(flat: bool) -> Self {
        Terrain {
            flat,
            dug: vec![0; PATCH * PATCHES],
            burnt: vec![0; PATCH * PATCHES],
            versions: vec![0; PATCHES],
            version: 0,
            hall: None,
        }
    }

    /// Высота с учётом воронок.
    pub fn height(&self, x: f64) -> f64 {
        let at = (x - WEST) / GRID;
        let (i, part) = (at.floor(), at - at.floor());
        // Нетронутый грунт считается ровно как без следов.
        let dug = match self.cell(i) {
            Some(i) if i + 1 < self.dug.len() => {
                let (a, b) = (self.dug[i] as f64, self.dug[i + 1] as f64);
                (a + (b - a) * part) / 100.0
            }
            _ => 0.0,
        };
        if dug == 0.0 {
            return self.virgin(x);
        }
        let old = self.virgin(x);
        (old + dug).max(BEDROCK.min(old))
    }

    fn cell(&self, i: f64) -> Option<usize> {
        (i >= 0.0 && i < self.dug.len() as f64).then_some(i as usize)
    }

    /// Копоть от 0 до 1.
    pub fn soot(&self, x: f64) -> f64 {
        let i = self.cell(((x - WEST) / GRID).round());
        i.map_or(0.0, |i| self.burnt[i] as f64 / 255.0)
    }

    /// Номер последней правки возле точки: по нему видно, что рисунок устарел.
    pub fn version_at(&self, x: f64) -> u32 {
        let near = |x: f64| {
            let i = self.cell(((x - WEST) / GRID).floor());
            i.map_or(0, |i| self.versions[i / PATCH])
        };
        near(x - 1.0).max(near(x + 1.0))
    }

    /// Чаша радиуса `r` с валом по краям. Своей чаши взрыв глубже не выроет,
    /// поэтому от стрельбы в одну точку не получится колодец.
    pub fn crater(&mut self, x: f64, r: f64, soot: f64) {
        self.reshape(x, r * 1.6, |d, dug, burnt| {
            let d = d / r;
            let new = if d < 1.0 {
                let bowl = 1.0 - d * d;
                dug.min((dug - 0.32 * r * bowl).max(-0.6 * r * bowl))
            } else {
                let rim = 0.12 * r * (1.0 - ((d - 1.25) / 0.35).powi(2)).max(0.0);
                dug.max((dug + rim).min(rim * 1.5))
            };
            let burn = soot * (1.0 - (d / 1.35).powi(2));
            (new, burnt.max(burn))
        });
    }

    /// Борозда от корпуса: неглубокая, с тёмным содранным верхом.
    pub fn scrape(&mut self, x: f64, half: f64, depth: f64) {
        self.reshape(x, half, |d, dug, burnt| {
            let k = 1.0 - (d / half).powi(2);
            (
                dug.min((dug - depth * k).max(-0.7 * k)),
                burnt.max(0.55 * k),
            )
        });
    }

    fn reshape(&mut self, x: f64, reach: f64, f: impl Fn(f64, f64, f64) -> (f64, f64)) {
        if !(x.is_finite() && reach > 0.0) || self.hall.is_some() {
            return;
        }
        let at = |v: f64| ((v - WEST) / GRID).clamp(0.0, self.dug.len() as f64) as usize;
        let (from, to) = (at(x - reach), at(x + reach + GRID));
        let mut changed = Vec::new();
        for i in from..to {
            let d = (WEST + i as f64 * GRID - x).abs();
            if d >= reach {
                continue;
            }
            let (dug, burnt) = f(d, self.dug[i] as f64 / 100.0, self.burnt[i] as f64 / 255.0);
            let new = (
                (dug * 100.0).round() as i16,
                (burnt.clamp(0.0, 1.0) * 255.0).round() as u8,
            );
            if new != (self.dug[i], self.burnt[i]) {
                (self.dug[i], self.burnt[i]) = new;
                if changed.last() != Some(&(i / PATCH)) {
                    changed.push(i / PATCH);
                }
            }
        }
        changed.into_iter().for_each(|p| self.touch(p));
    }

    fn touch(&mut self, patch: usize) {
        self.version += 1;
        self.versions[patch] = self.version;
    }

    /// Нетронутая луна. Номера правок растут дальше, чтобы об этом узнал и напарник.
    pub fn heal(&mut self) {
        for p in 0..PATCHES {
            let span = p * PATCH..(p + 1) * PATCH;
            let clean = self.dug[span.clone()].iter().all(|d| *d == 0)
                && self.burnt[span.clone()].iter().all(|b| *b == 0);
            if !clean {
                self.dug[span.clone()].fill(0);
                self.burnt[span].fill(0);
                self.touch(p);
            }
        }
    }

    /// Куски, изменённые после правки `seen`, старые вперёд и не больше `count`.
    pub fn news(&self, seen: u32, count: usize) -> Vec<Patch> {
        let mut fresh: Vec<usize> = (0..PATCHES).filter(|&p| self.versions[p] > seen).collect();
        fresh.sort_by_key(|&p| self.versions[p]);
        (fresh.into_iter().take(count))
            .map(|p| Patch {
                index: p as u8,
                version: self.versions[p],
                dug: self.dug[p * PATCH..(p + 1) * PATCH].to_vec(),
                burnt: self.burnt[p * PATCH..(p + 1) * PATCH].to_vec(),
            })
            .collect()
    }

    /// Кладёт кусок, присланный создателем игры. false: кусок негодный.
    pub fn lay(&mut self, patch: &Patch) -> bool {
        let p = patch.index as usize;
        if p >= PATCHES || patch.dug.len() != PATCH || patch.burnt.len() != PATCH {
            return false;
        }
        self.dug[p * PATCH..(p + 1) * PATCH].copy_from_slice(&patch.dug);
        self.burnt[p * PATCH..(p + 1) * PATCH].copy_from_slice(&patch.burnt);
        self.touch(p);
        true
    }

    /// Высота до боя.
    pub fn virgin(&self, x: f64) -> f64 {
        if self.flat {
            return 0.0;
        }
        let mut h = 28.0
            + 9.0 * (x * 0.0105 + 0.7).sin()
            + 5.0 * (x * 0.027 + 2.1).sin()
            + 1.8 * (x * 0.083).sin()
            + 0.7 * (x * 0.21 + 1.0).sin();
        for (c, r, depth) in CRATERS {
            let d = ((x - c) / r).abs();
            if d < 1.0 {
                h -= depth * (1.0 - d * d);
            }
            h += depth * 0.35 * (-((d - 1.0) * 5.0).powi(2)).exp();
        }
        for (c, half, level) in PADS {
            let k = smooth((half + 35.0 - (x - c).abs()) / 35.0);
            h += (level - h) * k;
        }
        h.max(BEDROCK)
    }

    pub fn slope(&self, x: f64) -> f64 {
        (self.height(x + 0.5) - self.height(x - 0.5)) / 1.0
    }

    pub fn normal(&self, x: f64) -> Vec2 {
        let s = self.slope(x);
        v2(-s, 1.0) * (1.0 / s.hypot(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crater_has_a_bowl_a_rim_and_a_floor() {
        let mut t = Terrain::moon();
        let old = Terrain::moon();
        let change = |t: &Terrain, x: f64| t.height(x) - old.height(x);
        t.crater(600.0, 6.0, 1.0);
        assert!(change(&t, 600.0) < -1.5, "{}", change(&t, 600.0));
        assert!(change(&t, 607.5) > 0.3 && t.soot(600.0) > 0.9);
        assert_eq!((change(&t, 620.0), t.soot(620.0)), (0.0, 0.0));
        // Сколько ни стреляй в одну точку, колодца не будет.
        (0..200).for_each(|_| t.crater(600.0, 6.0, 1.0));
        assert!((-3.7..-3.0).contains(&change(&t, 600.0)));
        assert!((0..60).all(|i| (t.slope(585.0 + i as f64 * 0.5)).abs() < 2.0));
        // За краем сетки и с негодными числами ничего не ломается.
        for x in [-1e9, -200.0, 1399.9, 1e9, f64::NAN] {
            t.crater(x, 6.0, 1.0);
        }
        t.heal();
        assert!((0..2400).all(|i| t.height(i as f64 * 0.5) == old.height(i as f64 * 0.5)));
    }

    #[test]
    fn patches_carry_the_ground_to_the_other_player() {
        let (mut a, mut b, mut seen) = (Terrain::moon(), Terrain::moon(), 0);
        let mut sync = |a: &Terrain, b: &mut Terrain| {
            for _ in 0..100 {
                for p in a.news(seen, 3) {
                    assert!(b.lay(&p));
                    seen = p.version;
                }
            }
            assert_eq!((&a.dug, &a.burnt), (&b.dug, &b.burnt));
        };
        for i in 0..90 {
            a.crater(50.0 + i as f64 * 12.0, 5.0, 0.8);
        }
        sync(&a, &mut b);
        a.scrape(300.0, 3.0, 0.4);
        sync(&a, &mut b);
        a.heal();
        sync(&a, &mut b);
        let mut bad = a.news(0, 1).remove(0);
        bad.dug.pop();
        assert!(!b.lay(&bad));
    }
}
