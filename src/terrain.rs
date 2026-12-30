use crate::vec2::{v2, Vec2};

/// Рельеф луны: волны, кратеры и ровные площадки.
#[derive(Clone, Debug)]
pub struct Terrain {
    flat: bool,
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
        Terrain { flat: false }
    }
    /// Плоскость на высоте 0, для тестов.
    pub fn flat() -> Self {
        Terrain { flat: true }
    }

    pub fn height(&self, x: f64) -> f64 {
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
        h.max(4.0)
    }

    pub fn slope(&self, x: f64) -> f64 {
        (self.height(x + 0.5) - self.height(x - 0.5)) / 1.0
    }

    pub fn normal(&self, x: f64) -> Vec2 {
        let s = self.slope(x);
        v2(-s, 1.0) * (1.0 / s.hypot(1.0))
    }
}
