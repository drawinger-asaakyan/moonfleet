use crate::effects::hash;
use crate::screen::Rgb;
use crate::ship::{Design, ModuleKind, CELL_H, CELL_W};
use crate::vec2::Vec2;

/// Точек рисунка на метр: при масштабе 1 точка равна пикселю экрана.
const PER_METER: f64 = 2.0;
/// Точек в модуле 2 x 4 м.
const MW: i64 = 4;
const MH: i64 = 8;
/// Поля вокруг рисунка: сверху торчат антенны.
const MARGIN: i64 = 7;

/// Краски от тени к блику. Полутонов нет, поэтому рисунок чёткий.
type Ramp = [Rgb; 5];
const STEEL: Ramp = [
    (34, 40, 52),
    (62, 70, 86),
    (100, 110, 126),
    (142, 152, 166),
    (204, 212, 220),
];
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
}

impl Sprite {
    pub fn new(design: &Design, enemy: bool) -> Sprite {
        let (cols, rows) = (design.cols as i64, design.rows as i64);
        let (w, h) = (cols * MW + 2 * MARGIN, rows * MH + 2 * MARGIN);
        let paint = design.cfg.paint.map(|[r, g, b]| (r, g, b));
        let accent = paint.unwrap_or(match (enemy, cols) {
            (true, _) => (200, 40, 36),
            (_, ..=15) => (214, 78, 38),
            (_, 16..=24) => (226, 178, 58),
            _ => (64, 124, 190),
        });
        let plan = Plan {
            design,
            accent,
            hull: if enemy { RUST } else { STEEL },
        };
        let solid: Vec<bool> = (0..w * h)
            .map(|i| plan.solid(i % w - MARGIN, i / w - MARGIN))
            .collect();
        let is = |x: i64, y: i64| {
            (0..w).contains(&x) && (0..h).contains(&y) && solid[(y * w + x) as usize]
        };
        let px = (0..w * h)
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

impl Plan<'_> {
    fn kind(&self, col: i64, row: i64) -> Option<ModuleKind> {
        let (cols, rows) = (self.design.cols as i64, self.design.rows as i64);
        if !(0..cols).contains(&col) || !(0..rows).contains(&row) {
            return None;
        }
        let i = self.design.module_index(col as usize, row as usize)?;
        Some(self.design.modules[i].kind)
    }

    fn hull(&self, col: i64, row: i64) -> bool {
        matches!(
            self.kind(col, row),
            Some(ModuleKind::Hull | ModuleKind::Bridge | ModuleKind::Tank)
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
            Some(ModuleKind::Engine) => STEEL[(2 - v).max(0) as usize],
            Some(ModuleKind::Thruster) if v < 5 => STEEL[1],
            _ => self.plating(col, row, tx, v, light),
        }
    }

    /// Листы обшивки 4 x 4 м: швы, полосы и окошки.
    fn plating(&self, col: i64, row: i64, tx: i64, v: i64, light: i64) -> Rgb {
        let shift = if row % 2 == 0 { 0 } else { 4 };
        let (panel, pu) = ((tx + shift).div_euclid(8), (tx + shift).rem_euclid(8));
        let id = hash((panel as u64) << 32 ^ (row as u64 & 0xffff));
        let seam = pu == 0 || v == 0;
        // Полоса цвета у оконечностей.
        let edge = (1..=3).any(|d| self.kind(col - d, row).is_none())
            ^ (1..=3).any(|d| self.kind(col + d, row).is_none());
        if edge && (5..7).contains(&v) && light >= 0 {
            return self.accent;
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
