use crate::canvas::scale;
use crate::effects::hash;
use crate::livery::{Livery, Ramp, EMBLEMS, HULLS, STRIPES};
use crate::screen::Rgb;
use crate::ship::{Cut, Design, ModuleKind, CELL_H, CELL_W};
use crate::vec2::{v2, Vec2};

/// Точек рисунка на метр: при масштабе 1 точка равна пикселю экрана.
const PER_METER: f64 = 2.0;
/// Точек в модуле 2 x 4 м.
const MW: i64 = 4;
const MH: i64 = 8;
/// Поля вокруг рисунка: сверху торчат антенны.
const MARGIN: i64 = 7;

/// Полутонов нет, поэтому рисунок чёткий.
const STEEL: Ramp = HULLS[0].1;
const RUST: Ramp = [
    (36, 20, 18),
    (74, 46, 38),
    (116, 76, 58),
    (156, 112, 86),
    (208, 168, 132),
];
const BRASS: Ramp = [
    (52, 32, 18),
    (108, 68, 30),
    (164, 112, 48),
    (212, 162, 80),
    (250, 218, 140),
];
const OUTLINE: Rgb = (8, 10, 16);

/// Рисунок корабля, построенный по модулям из конфига.
pub struct Sprite {
    w: i64,
    h: i64,
    px: Vec<Option<Rgb>>,
    half: Vec2,
}

struct Plan<'a> {
    design: &'a Design,
    accent: Rgb,
    hull: Ramp,
    pattern: u8,
}

impl Sprite {
    /// Врагам достаётся ржавчина, раскраска игрока только для своих.
    pub fn new(design: &Design, enemy: bool, livery: Livery) -> Sprite {
        let livery = if enemy {
            Livery::default()
        } else {
            livery.checked()
        };
        // Кусок рисуется как целый корабль, а лишнее потом срезается.
        let part = design;
        let design = design.whole();
        let (cols, rows) = (design.cols as i64, design.rows as i64);
        let (w, h) = (cols * MW + 2 * MARGIN, rows * MH + 2 * MARGIN);
        let paint = design.cfg.paint.map(|[r, g, b]| (r, g, b));
        let accent = paint.unwrap_or(match (enemy, cols) {
            (true, _) => (200, 40, 36),
            (_, ..=15) => (214, 78, 38),
            (_, 16..=24) => (226, 178, 58),
            _ => (64, 124, 190),
        });
        let accent = match livery.stripe {
            0 => accent,
            n => STRIPES[n as usize].1,
        };
        let plan = Plan {
            design,
            accent,
            hull: if enemy {
                RUST
            } else {
                HULLS[livery.hull as usize].1
            },
            pattern: livery.pattern,
        };
        let solid: Vec<bool> = (0..w * h)
            .map(|i| plan.solid(i % w - MARGIN, i / w - MARGIN))
            .collect();
        let is = |x: i64, y: i64| {
            (0..w).contains(&x) && (0..h).contains(&y) && solid[(y * w + x) as usize]
        };
        let mut px: Vec<Option<Rgb>> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let (tx, ty) = (x - MARGIN, y - MARGIN);
                if is(x, y) {
                    // Свет сверху слева: край светлее или темнее на ступень.
                    let light = if !is(x, y - 1) {
                        2
                    } else if !is(x, y + 1) || !is(x + 1, y) {
                        -1
                    } else {
                        i64::from(!is(x - 1, y))
                    };
                    return Some(plan.body(tx, ty, light));
                }
                plan.detail(tx, ty).or_else(|| {
                    let near = is(x - 1, y) || is(x + 1, y) || is(x, y - 1) || is(x, y + 1);
                    near.then_some(OUTLINE)
                })
            })
            .collect();
        plan.emblem(livery.emblem, |x, y, color| {
            px[((y + MARGIN) * w + x + MARGIN) as usize] = Some(color);
        });
        if let Some(cut) = &part.cut {
            hew(design, cut, w, &mut px);
        }
        Sprite {
            w,
            h,
            px,
            half: Vec2 {
                x: cols as f64 * CELL_W / 2.0,
                y: rows as f64 * CELL_H / 2.0,
            },
        }
    }

    /// Цвет в точке рисунка, метры относительно середины.
    pub fn at(&self, p: Vec2) -> Option<Rgb> {
        let x = ((p.x + self.half.x) * PER_METER).floor() as i64 + MARGIN;
        let y = ((self.half.y - p.y) * PER_METER).floor() as i64 + MARGIN;
        if !(0..self.w).contains(&x) || !(0..self.h).contains(&y) {
            return None;
        }
        self.px[(y * self.w + x) as usize]
    }
}

/// Оставляет от рисунка один кусок: край реза рваный и раскалённый.
fn hew(whole: &Design, cut: &Cut, w: i64, px: &mut [Option<Rgb>]) {
    let module = |x: i64, y: i64| {
        let (col, row) = (x.div_euclid(MW), y.div_euclid(MH));
        let inside = col >= 0 && row >= 0 && col < whole.cols as i64 && row < whole.rows as i64;
        inside
            .then(|| whole.module_index(col as usize, row as usize))
            .flatten()
    };
    let half = v2(whole.cols as f64, whole.rows as f64 * 2.0);
    let old = px.to_vec();
    for (i, slot) in px.iter_mut().enumerate() {
        let (x, y) = (i as i64 % w - MARGIN, i as i64 / w - MARGIN);
        // Антенны и контур держатся за ближайший модуль.
        let near = [(0, 0), (0, 1), (0, -1), (1, 0), (-1, 0), (0, 4), (0, 7)];
        let Some(m) = near.iter().find_map(|(dx, dy)| module(x + dx, y + dy)) else {
            *slot = None;
            continue;
        };
        if cut.kept(m) {
            continue;
        }
        let at = v2(
            (x as f64 + 0.5) / PER_METER - half.x,
            half.y - (y as f64 + 0.5) / PER_METER,
        );
        let depth = (cut.scars.iter())
            .map(|(point, side)| (at - *point).dot(*side))
            .fold(f64::MAX, f64::min);
        let tooth = (hash((x as u64) << 32 ^ (y as u64 & 0xffff)) % 100) as f64 / 100.0;
        let depth = depth - 0.3 - tooth * 0.7;
        *slot = match old[i] {
            Some(color) if cut.stub(m) && depth > 0.0 => Some(match depth {
                d if d < 0.5 => (255, 236, 176),
                d if d < 1.0 => (255, 160, 52),
                d if d < 1.6 => (196, 66, 20),
                _ => scale(color, 0.5),
            }),
            _ => None,
        };
    }
}

impl Plan<'_> {
    fn kind(&self, col: i64, row: i64) -> Option<ModuleKind> {
        let (cols, rows) = (self.design.cols as i64, self.design.rows as i64);
        if !(0..cols).contains(&col) || !(0..rows).contains(&row) {
            return None;
        }
        let i = self.design.module_index(col as usize, row as usize)?;
        Some(self.design.modules[i].kind)
    }

    fn glyph(&self, col: i64, row: i64) -> Option<char> {
        self.kind(col, row)?;
        let i = self.design.module_index(col as usize, row as usize)?;
        Some(self.design.modules[i].glyph)
    }

    fn hull(&self, col: i64, row: i64) -> bool {
        matches!(
            self.kind(col, row),
            Some(k) if !matches!(k, ModuleKind::Gun | ModuleKind::Engine | ModuleKind::Thruster)
        )
    }

    /// Силуэт корпуса со скошенными углами.
    fn solid(&self, tx: i64, ty: i64) -> bool {
        let (col, row) = (tx.div_euclid(MW), ty.div_euclid(MH));
        let (u, v) = (tx.rem_euclid(MW), ty.rem_euclid(MH));
        let (side, du) = if u < MW / 2 { (-1, u) } else { (1, MW - 1 - u) };
        let (end, dv) = if v < MH / 2 { (-1, v) } else { (1, MH - 1 - v) };
        let kind = self.kind(col, row);
        if self.hull(col, row) {
            // Внешний угол срезан.
            let open = self.kind(col + side, row).is_none() && self.kind(col, row + end).is_none();
            return !open || du + dv >= 2;
        }
        match kind {
            // Крепление двигателя: сужается книзу.
            Some(ModuleKind::Engine) => {
                let edge = self.kind(col + side, row) != kind;
                v < 3 && (!edge || v < 2 || du > 0)
            }
            Some(ModuleKind::Thruster) => v >= 5 || (v >= 3 && (1..3).contains(&u)),
            Some(ModuleKind::Gun) => {
                // Башня у корпуса, ствол рисуется отдельно: он поворачивается.
                let left = self.hull(col - 1, row);
                let near = left || self.hull(col + 1, row);
                let inner = if left { u } else { MW - 1 - u };
                near && inner < 3 && (2..7).contains(&v)
            }
            // Внутренний угол заполнен скосом брони.
            None => self.hull(col + side, row) && self.hull(col, row + end) && du + dv < 2,
            _ => false,
        }
    }

    /// Мелочи снаружи силуэта: антенны над мостиком.
    fn detail(&self, tx: i64, ty: i64) -> Option<Rgb> {
        let row = (ty + MARGIN).div_euclid(MH);
        let (col, u, up) = (tx.div_euclid(MW), tx.rem_euclid(MW), row * MH - ty);
        let top =
            self.kind(col, row) == Some(ModuleKind::Bridge) && self.kind(col, row - 1).is_none();
        let tall = if col % 2 == 0 { 6 } else { 3 };
        if !top || u != 2 || !(1..=tall).contains(&up) {
            return None;
        }
        Some(if up == tall { (255, 84, 60) } else { STEEL[2] })
    }

    fn body(&self, tx: i64, ty: i64, light: i64) -> Rgb {
        let (col, row) = (tx.div_euclid(MW), ty.div_euclid(MH));
        let (u, v) = (tx.rem_euclid(MW), ty.rem_euclid(MH));
        let shade = |ramp: &Ramp, base: i64| ramp[(base + light).clamp(0, 4) as usize];
        match self.kind(col, row) {
            Some(ModuleKind::Tank) => {
                let same = |c| self.kind(c, row) == Some(ModuleKind::Tank);
                let cap = (u == 0 && !same(col - 1)) || (u == MW - 1 && !same(col + 1));
                // Лежачий цилиндр: блик сверху, тень снизу, обручи через два модуля.
                if cap || v == 7 || (u == 0 && col % 2 == 0) {
                    return BRASS[0];
                }
                BRASS[[2, 4, 3, 3, 2, 2, 1][v as usize]]
            }
            Some(ModuleKind::Bridge) => match v {
                2..=4 if u == 0 => self.hull[0],
                2..=4 => {
                    if hash((col * 31 + row) as u64).is_multiple_of(4) {
                        return (30, 84, 104);
                    }
                    [(228, 252, 255), (112, 224, 240), (54, 152, 184)][(v - 2) as usize]
                }
                5 => self.hull[1],
                _ => shade(&self.hull, 3),
            },
            Some(ModuleKind::Gun) => shade(&self.hull, if v < 4 { 3 } else { 2 }),
            Some(ModuleKind::Engine) => {
                // Форсированный двигатель латунный.
                let hot = self.glyph(col, row) == Some('W');
                let ramp = if hot { &BRASS } else { &STEEL };
                ramp[((if hot { 3 } else { 2 }) - v).max(0) as usize]
            }
            Some(ModuleKind::Armor) => match (u, v) {
                (_, 0) => self.hull[4],
                (_, 7) => self.hull[0],
                (0, _) if col % 2 == 0 => self.hull[0],
                (2, 2 | 5) if col % 2 == 0 => self.hull[4],
                _ => shade(&self.hull, 1),
            },
            // Труба с красной боеголовкой.
            Some(ModuleKind::Silo) => match (u, v) {
                (0 | 3, _) | (_, 7) => STEEL[0],
                (_, 0..=1) => (232, 62, 48),
                (1, _) => STEEL[4],
                _ => STEEL[2],
            },
            // Чёрно-жёлтые полосы: взрывается.
            Some(ModuleKind::Magazine) => match v {
                2..=5 if (tx + v).rem_euclid(4) < 2 => (226, 178, 58),
                2..=5 => (26, 22, 18),
                _ => shade(&STEEL, 1),
            },
            Some(ModuleKind::Generator) => match (u, v) {
                (1 | 2, 3 | 4) => (228, 252, 255),
                (1 | 2, 1..=6) | (_, 3 | 4) => (54, 152, 184),
                _ => STEEL[0],
            },
            Some(ModuleKind::Workshop) => match (u, v) {
                (1 | 2, 2..=5) | (_, 3 | 4) => (150, 255, 164),
                _ => shade(&STEEL, 1),
            },
            Some(ModuleKind::Thruster) if v < 5 => STEEL[1],
            _ => self.plating(col, row, tx, v, light),
        }
    }

    /// Краска поверх обшивки.
    fn pattern(&self, col: i64, row: i64, tx: i64, v: i64, light: i64) -> Option<Rgb> {
        // Оконечности корпуса.
        let edge = (1..=3).any(|d| self.kind(col - d, row).is_none())
            ^ (1..=3).any(|d| self.kind(col + d, row).is_none());
        let ty = row * MH + v;
        // Расстояние от середины корабля, одинаковое для обоих бортов.
        let wide = self.design.cols as i64 * MW;
        let side = (2 * tx + 1 - wide).abs() / 2;
        let painted = match self.pattern {
            0 => return (edge && (5..7).contains(&v) && light >= 0).then_some(self.accent),
            2 => (4..8).contains(&side) || side < 2,
            3 if edge && v > 0 => {
                if (side + ty).rem_euclid(8) >= 4 {
                    return Some(self.hull[0]);
                }
                true
            }
            4 => edge && v > 0 && (side.div_euclid(2) + ty.div_euclid(2)) % 2 == 0,
            5 => {
                // Пятна из крупных точек, соседние слипаются.
                let spot = |x: i64, y: i64| hash((x as u64) << 32 ^ (y as u64) ^ 77) % 100;
                let (x, y) = (tx.div_euclid(3), ty.div_euclid(2));
                spot(x.div_euclid(2), y.div_euclid(2)) * 2 + spot(x, y) < 130
            }
            6 => 2 * ty >= self.design.rows as i64 * MH,
            _ => false,
        };
        // Кромки и швы читаются и под краской.
        let shade = match light {
            ..0 => 0.6,
            0 if v == 0 => 0.8,
            _ => 1.0,
        };
        painted.then(|| scale(self.accent, shade))
    }

    /// Знак на ровном месте корпуса поближе к середине, а если место сбоку, то на обоих бортах.
    fn emblem(&self, which: u8, mut put: impl FnMut(i64, i64, Rgb)) {
        const SIZE: i64 = 7;
        if which == 0 {
            return;
        }
        let rows = &EMBLEMS[which as usize].1;
        let (w, h) = (self.design.cols as i64 * MW, self.design.rows as i64 * MH);
        let fits = |x: i64, y: i64, tanks: bool| {
            (0..SIZE * SIZE).all(|i| {
                let (tx, ty) = (x + i % SIZE, y + i / SIZE);
                let kind = self.kind(tx.div_euclid(MW), ty.div_euclid(MH));
                let place = matches!(kind, Some(ModuleKind::Hull | ModuleKind::Armor))
                    || tanks && kind == Some(ModuleKind::Tank);
                place && self.solid(tx, ty)
            })
        };
        // Сначала чистая обшивка, на баки знак ложится, только если больше некуда.
        let place = [false, true].into_iter().find_map(|tanks| {
            (0..=w - SIZE)
                .flat_map(|x| (0..=h - SIZE).map(move |y| (x, y)))
                .filter(|&(x, y)| fits(x, y, tanks))
                .min_by_key(|&(x, y)| ((2 * x + SIZE - w).abs() + (2 * y + SIZE - h).abs(), x, y))
        });
        let Some((x, y)) = place else { return };
        let bright = |c: Rgb| c.0 as u32 + c.1 as u32 + c.2 as u32;
        let (ink, back) = if bright(self.hull[3]) > 480 {
            ((8, 10, 16), self.hull[4])
        } else {
            ((240, 246, 250), self.hull[0])
        };
        let mirror = w - SIZE - x;
        let sides = if (mirror - x).abs() > SIZE + 1 && fits(mirror, y, true) {
            vec![x, mirror]
        } else {
            vec![x]
        };
        for x in sides {
            for i in 0..SIZE * SIZE {
                let (u, v) = (i % SIZE, i / SIZE);
                let mark = rows[v as usize].as_bytes()[u as usize] == b'#';
                put(x + u, y + v, if mark { ink } else { back });
            }
        }
    }

    /// Листы обшивки 4 x 4 м: швы, полосы и окошки.
    fn plating(&self, col: i64, row: i64, tx: i64, v: i64, light: i64) -> Rgb {
        let shift = if row % 2 == 0 { 0 } else { 4 };
        let (panel, pu) = ((tx + shift).div_euclid(8), (tx + shift).rem_euclid(8));
        let id = hash((panel as u64) << 32 ^ (row as u64 & 0xffff));
        let seam = pu == 0 || v == 0;
        if let Some(paint) = self.pattern(col, row, tx, v, light) {
            return paint;
        }
        if light == 0 && !seam {
            match id % 7 {
                // Освещённые окна.
                0 if v == 3 && pu % 2 == 0 => return (255, 220, 120),
                // Решётка.
                1 if (2..=6).contains(&v) && v % 2 == 0 && (2..7).contains(&pu) => {
                    return self.hull[0]
                }
                // Заклёпки по углам листа.
                2 | 3 if (v == 2 || v == 6) && (pu == 2 || pu == 6) => return self.hull[1],
                _ => {}
            }
        }
        let lower = row * 2 >= self.design.rows as i64;
        let base = 2 + i64::from(!lower || (id >> 8).is_multiple_of(4)) - i64::from(seam);
        self.hull[(base + light).clamp(0, 4) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::livery::{Part, PARTS};

    #[test]
    fn every_paint_shows_on_every_ship_and_never_on_enemies() {
        let cfg = Config::parse(DEFAULT).unwrap();
        for plan in &cfg.ships {
            let design = Design::new(plan, &cfg);
            let stock = Sprite::new(&design, false, Livery::default());
            let foe = Sprite::new(&design, true, Livery::default());
            for part in PARTS.into_iter().filter(|p| *p != Part::Flame) {
                let mut livery = Livery::default();
                livery.turn(part, true);
                while livery != Livery::default() {
                    let s = Sprite::new(&design, false, livery);
                    let changed = s.px.iter().zip(&stock.px).filter(|(a, b)| a != b).count();
                    // Заводской цвет может совпасть с выбранным.
                    if part != Part::Stripe {
                        assert!(changed > 10, "{} {livery:?}", plan.name);
                    }
                    // Силуэт не меняется: по нему целятся.
                    let shape = |s: &Sprite| s.px.iter().map(|p| p.is_some()).collect::<Vec<_>>();
                    assert_eq!(shape(&s), shape(&stock));
                    assert_eq!(Sprite::new(&design, true, livery).px, foe.px);
                    livery.turn(part, true);
                }
            }
        }
    }
}
