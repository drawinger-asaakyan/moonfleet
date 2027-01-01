use crate::config::{Config, GunConfig, ShipConfig};
use crate::vec2::{v2, Vec2};
use crate::yard;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Размер модуля в метрах.
pub const CELL_W: f64 = 2.0;
pub const CELL_H: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    Hull,
    Bridge,
    Tank,
    Gun,
    Engine,
    Thruster,
    Armor,
    Silo,
    Magazine,
    Generator,
    Workshop,
}

impl ModuleKind {
    pub fn parse(c: char) -> Option<Self> {
        Some(match c {
            '#' => Self::Hull,
            '@' => Self::Bridge,
            'O' => Self::Tank,
            '=' => Self::Gun,
            'V' | 'W' => Self::Engine,
            '^' => Self::Thruster,
            'H' => Self::Armor,
            'M' => Self::Silo,
            'A' => Self::Magazine,
            'S' => Self::Generator,
            'R' => Self::Workshop,
            _ => return None,
        })
    }
    /// Прочность до умножения на броню.
    pub fn strength(self) -> f64 {
        match self {
            Self::Hull | Self::Generator | Self::Workshop => 40.0,
            Self::Armor => 125.0,
            Self::Silo | Self::Magazine => 35.0,
            Self::Bridge => 120.0,
            Self::Tank | Self::Engine => 45.0,
            Self::Gun | Self::Thruster => 30.0,
        }
    }
    /// Относительный вес пустого модуля. Вес новых модулей в тоннах задаёт верфь.
    pub fn weight(self) -> f64 {
        match self {
            Self::Hull | Self::Tank | Self::Thruster => 1.0,
            Self::Bridge => 1.5,
            Self::Gun => 2.0,
            Self::Engine => 3.0,
            Self::Armor => 2.5,
            Self::Silo | Self::Magazine | Self::Generator | Self::Workshop => 2.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Module {
    pub kind: ModuleKind,
    pub glyph: char,
    pub col: usize,
    pub row: usize,
    /// Положение относительно середины рисунка.
    pub pos: Vec2,
}

#[derive(Clone, Debug)]
pub struct EngineSpec {
    pub pos: Vec2,
    /// Наибольшая тяга без форсажа, т·м/с² (кН).
    pub max_thrust: f64,
    /// Направление силы на корабль при неотклонённом сопле.
    pub axis: Vec2,
    pub gimbal: f64,
    pub modules: Vec<usize>,
}

/// Орудие: модули `=` подряд. Стоит у корпуса, смотрит наружу.
#[derive(Clone, Debug)]
pub struct GunSpec {
    pub pos: Vec2,
    /// 1: правый борт, -1: левый.
    pub side: f64,
    /// Длина ствола, м.
    pub barrel: f64,
    pub modules: Vec<usize>,
    pub gun: GunConfig,
    /// Берёт снаряды из общего погреба, а не из своего.
    pub shared: bool,
}

/// Масса, центр масс и момент инерции относительно середины рисунка.
#[derive(Clone, Copy, Debug, Default)]
struct MassSum {
    mass: f64,
    first: Vec2,
    second: f64,
}

impl MassSum {
    fn add(&mut self, mass: f64, pos: Vec2) {
        self.mass += mass;
        self.first += pos * mass;
        self.second += mass * (pos.dot(pos) + (CELL_W * CELL_W + CELL_H * CELL_H) / 12.0);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MassProps {
    pub mass: f64,
    pub com: Vec2,
    pub inertia: f64,
}

/// Что осталось от корабля после реза. По этому описанию второй игрок строит такой же кусок.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    /// Модули целого корабля, по биту: оставшиеся и те, от которых виден только край.
    kept: Vec<u8>,
    stubs: Vec<u8>,
    /// Линии разрезов: точка рисунка и в какую сторону от неё лежит кусок.
    pub scars: Vec<(Vec2, Vec2)>,
}

/// Больше разрезов на одном куске не помним.
const MAX_SCARS: usize = 8;

fn bit(bits: &[u8], i: usize) -> bool {
    bits[i / 8] >> (i % 8) & 1 == 1
}

impl Cut {
    pub fn new(kept: &[bool], stubs: &[bool], mut scars: Vec<(Vec2, Vec2)>) -> Cut {
        let pack = |list: &[bool]| {
            let mut bits = vec![0u8; list.len().div_ceil(8)];
            for (i, _) in list.iter().enumerate().filter(|(_, b)| **b) {
                bits[i / 8] |= 1 << (i % 8);
            }
            bits
        };
        scars.drain(..scars.len().saturating_sub(MAX_SCARS));
        Cut {
            kept: pack(kept),
            stubs: pack(stubs),
            scars,
        }
    }
    pub fn kept(&self, i: usize) -> bool {
        bit(&self.kept, i)
    }
    pub fn stub(&self, i: usize) -> bool {
        bit(&self.stubs, i)
    }
}

/// Неизменное описание корабля, построенное по рисунку из конфига.
#[derive(Clone, Debug)]
pub struct Design {
    pub cfg: ShipConfig,
    pub modules: Vec<Module>,
    pub engines: Vec<EngineSpec>,
    pub guns: Vec<GunSpec>,
    /// Сколько первых записей в `engines` являются маршевыми (их ломают клавиши 1-4).
    pub main_engines: usize,
    pub cols: usize,
    pub rows: usize,
    pub fuel_capacity: f64,
    /// Углы внешних клеток для столкновений.
    pub contacts: Vec<Vec2>,
    pub radius: f64,
    /// Середина и половина размаха: у целого корабля середина рисунка.
    pub middle: Vec2,
    pub half: Vec2,
    /// Отличает рисунки одного корабля с разными чертежами.
    pub stamp: u64,
    grid: Vec<Option<usize>>,
    dry: MassSum,
    /// На тонну топлива, размазанную по бакам.
    fuel_unit: MassSum,
    /// Тонн в каждом модуле без топлива.
    masses: Vec<f64>,
    /// Номера модулей в целом корабле, по возрастанию.
    pub source: Vec<usize>,
    /// У отрезанного куска: что от чего осталось.
    pub cut: Option<Cut>,
    parent: Option<Arc<Design>>,
}

/// Углы верхних и нижних модулей каждого столбца.
fn outline(modules: &[Module], grid: &[Option<usize>], cols: usize, rows: usize) -> Vec<Vec2> {
    let mut contacts = Vec::new();
    for col in 0..cols {
        let column = || (0..rows).filter_map(|r| grid[r * cols + col]);
        if let (Some(top), Some(bottom)) = (column().next(), column().next_back()) {
            for (i, side) in [(top, 1.0), (bottom, -1.0)] {
                for dx in [-1.0, 1.0] {
                    contacts.push(modules[i].pos + v2(dx * CELL_W / 2.0, side * CELL_H / 2.0));
                }
            }
        }
    }
    contacts
}

impl Design {
    pub fn new(cfg: &ShipConfig, all: &Config) -> Design {
        let rows = cfg.art.len();
        let cols = cfg.art.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let mut modules = Vec::new();
        let mut grid = vec![None; rows * cols];
        for (row, line) in cfg.art.iter().enumerate() {
            for (col, glyph) in line.chars().enumerate() {
                let arm = cfg
                    .fitout
                    .as_ref()
                    .is_some_and(|f| f.arms.iter().any(|w| w.glyph == glyph));
                let kind = if arm {
                    Some(ModuleKind::Gun)
                } else {
                    ModuleKind::parse(glyph)
                };
                if let Some(kind) = kind {
                    grid[row * cols + col] = Some(modules.len());
                    let pos = v2(
                        (col as f64 + 0.5 - cols as f64 / 2.0) * CELL_W,
                        (rows as f64 / 2.0 - row as f64 - 0.5) * CELL_H,
                    );
                    modules.push(Module {
                        kind,
                        glyph,
                        col,
                        row,
                        pos,
                    });
                }
            }
        }

        let fuel_capacity = cfg.mass * cfg.fuel_fraction;
        let weight = |m: &Module| match &cfg.fitout {
            Some(f) => f.tons(m.glyph),
            None => m.kind.weight(),
        };
        let weights: f64 = modules.iter().map(weight).sum();
        let tanks = modules
            .iter()
            .filter(|m| m.kind == ModuleKind::Tank)
            .count() as f64;
        let (mut dry, mut fuel_unit) = (MassSum::default(), MassSum::default());
        let masses: Vec<f64> = (modules.iter())
            .map(|m| (cfg.mass - fuel_capacity) * weight(m) / weights)
            .collect();
        for (m, &mass) in modules.iter().zip(&masses) {
            dry.add(mass, m.pos);
            if m.kind == ModuleKind::Tank {
                fuel_unit.add(1.0 / tanks, m.pos);
            }
        }

        let g = all.world.gravity;
        let main_total = cfg.thrust_to_weight * cfg.mass * g;
        let mut engines = Self::group(
            &modules,
            ModuleKind::Engine,
            main_total,
            v2(0.0, 1.0),
            all.flight.gimbal,
        );
        let main_engines = engines.len();
        // Верхние движки слабые: снижение ускоряет в основном гравитация.
        let top_total = cfg.side_accel * 0.35 * cfg.mass;
        engines.extend(Self::group(
            &modules,
            ModuleKind::Thruster,
            top_total,
            v2(0.0, -1.0),
            20.0,
        ));

        let guns = Self::runs(&modules, ModuleKind::Gun)
            .into_iter()
            .map(|run| {
                let (first, last) = (&modules[run[0]], &modules[run[run.len() - 1]]);
                // С какой стороны корпус, туда орудие не смотрит.
                let hull = |col: Option<usize>| {
                    col.filter(|&c| c < cols)
                        .is_some_and(|c| grid[first.row * cols + c].is_some())
                };
                let (left, right) = (hull(first.col.checked_sub(1)), hull(Some(last.col + 1)));
                let side = match (left, right) {
                    (true, false) => 1.0,
                    (false, true) => -1.0,
                    _ if first.pos.x + last.pos.x < 0.0 => -1.0,
                    _ => 1.0,
                };
                let arms = cfg.fitout.iter().flat_map(|f| &f.arms);
                let own = arms.clone().find(|w| w.glyph == first.glyph);
                GunSpec {
                    gun: own.map_or(cfg.gun, |w| w.gun),
                    shared: own.is_none(),
                    pos: if side > 0.0 { first.pos } else { last.pos },
                    side,
                    barrel: run.len() as f64 * CELL_W,
                    modules: run,
                }
            })
            .collect();

        let contacts = outline(&modules, &grid, cols, rows);
        let radius = contacts.iter().map(|c| c.len()).fold(0.0, f64::max);

        Design {
            cfg: cfg.clone(),
            masses,
            source: (0..modules.len()).collect(),
            cut: None,
            parent: None,
            middle: Vec2::ZERO,
            half: v2(cols as f64, rows as f64 * 2.0),
            modules,
            engines,
            guns,
            main_engines,
            cols,
            rows,
            fuel_capacity,
            contacts,
            radius,
            stamp: {
                let text = cfg
                    .name
                    .chars()
                    .chain(cfg.art.iter().flat_map(|l| l.chars().chain(['/'])));
                text.fold(0, |h, c| crate::effects::hash(h ^ c as u64))
            },
            grid,
            dry,
            fuel_unit,
        }
    }

    /// Корабль до разрезов: по нему рисуют куски.
    pub fn whole(&self) -> &Design {
        self.parent.as_deref().unwrap_or(self)
    }

    pub(crate) fn shared(&self) -> Arc<Design> {
        (self.parent.clone()).unwrap_or_else(|| Arc::new(self.clone()))
    }

    /// Кусок целого корабля. `None`: описание от другого корабля или пустое.
    pub fn part(whole: &Arc<Design>, cut: Cut) -> Option<Design> {
        let bytes = whole.modules.len().div_ceil(8);
        if cut.kept.len() != bytes || cut.stubs.len() != bytes || cut.scars.len() > MAX_SCARS {
            return None;
        }
        let source: Vec<usize> = (0..whole.modules.len()).filter(|&i| cut.kept(i)).collect();
        if source.is_empty() {
            return None;
        }
        let place = |i: &usize| source.binary_search(i).ok();
        let modules: Vec<Module> = (source.iter().map(|&i| whole.modules[i].clone())).collect();
        let masses: Vec<f64> = source.iter().map(|&i| whole.masses[i]).collect();
        let grid: Vec<Option<usize>> = (whole.grid.iter())
            .map(|cell| cell.as_ref().and_then(place))
            .collect();
        let tanks = |list: &[Module]| {
            let tank = list.iter().filter(|m| m.kind == ModuleKind::Tank);
            tank.count() as f64
        };
        let (left, all) = (tanks(&modules), tanks(&whole.modules).max(1.0));
        let (mut dry, mut fuel_unit) = (MassSum::default(), MassSum::default());
        for (m, &mass) in modules.iter().zip(&masses) {
            dry.add(mass, m.pos);
            if m.kind == ModuleKind::Tank {
                fuel_unit.add(1.0 / left, m.pos);
            }
        }
        let mut main_engines = 0;
        let mut engines = Vec::new();
        for (i, e) in whole.engines.iter().enumerate() {
            let rest: Vec<usize> = e.modules.iter().filter_map(place).collect();
            if rest.is_empty() {
                continue;
            }
            main_engines += usize::from(i < whole.main_engines);
            let n = rest.len() as f64;
            engines.push(EngineSpec {
                pos: rest.iter().fold(Vec2::ZERO, |a, &i| a + modules[i].pos) * (1.0 / n),
                max_thrust: e.max_thrust * n / e.modules.len() as f64,
                modules: rest,
                ..e.clone()
            });
        }
        // Орудие с отрезанным куском уже не орудие.
        let guns = whole.guns.iter().filter_map(|g| {
            let modules: Option<Vec<usize>> = g.modules.iter().map(place).collect();
            Some(GunSpec {
                modules: modules?,
                ..g.clone()
            })
        });
        let contacts = outline(&modules, &grid, whole.cols, whole.rows);
        let edge = |f: fn(f64, f64) -> f64| {
            let first = contacts[0];
            (contacts.iter()).fold(first, |a, c| v2(f(a.x, c.x), f(a.y, c.y)))
        };
        let (low, high) = (edge(f64::min), edge(f64::max));
        let middle = (low + high) * 0.5;
        let com = dry.first * (1.0 / dry.mass);
        let reach = |from: Vec2| contacts.iter().map(move |c| (*c - from).len());
        let radius = reach(middle).chain(reach(com)).fold(0.0, f64::max);
        Some(Design {
            cfg: whole.cfg.clone(),
            guns: guns.collect(),
            engines,
            main_engines,
            cols: whole.cols,
            rows: whole.rows,
            fuel_capacity: whole.fuel_capacity * left / all,
            radius,
            middle,
            half: (high - low) * 0.5,
            stamp: (cut.kept.iter()).fold(whole.stamp, |h, b| crate::effects::hash(h ^ *b as u64)),
            contacts,
            modules,
            masses,
            grid,
            dry,
            fuel_unit,
            source,
            cut: Some(cut),
            parent: Some(whole.clone()),
        })
    }

    /// Группы одинаковых модулей, соседних по горизонтали.
    fn runs(modules: &[Module], kind: ModuleKind) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, m) in modules.iter().enumerate().filter(|(_, m)| m.kind == kind) {
            match groups.last_mut() {
                Some(g)
                    if g.last().is_some_and(|&p| {
                        modules[p].row == m.row && modules[p].col + 1 == m.col
                            // Разные орудия рядом не сливаются, а двигатели да.
                            && (kind != ModuleKind::Gun || modules[p].glyph == m.glyph)
                    }) =>
                {
                    g.push(i)
                }
                _ => groups.push(vec![i]),
            }
        }
        groups.sort_by_key(|g| modules[g[0]].col);
        groups
    }

    /// Слитные модули образуют один двигатель.
    fn group(
        modules: &[Module],
        kind: ModuleKind,
        total: f64,
        axis: Vec2,
        gimbal_deg: f64,
    ) -> Vec<EngineSpec> {
        let groups = Self::runs(modules, kind);
        let power = |g: &[usize]| {
            g.iter()
                .map(|&i| yard::power(modules[i].glyph))
                .sum::<f64>()
        };
        let cells: f64 = groups.iter().map(|g| power(g)).sum();
        groups
            .into_iter()
            .map(|g| {
                let n = g.len() as f64;
                EngineSpec {
                    pos: g.iter().fold(Vec2::ZERO, |a, &i| a + modules[i].pos) * (1.0 / n),
                    max_thrust: total * power(&g) / cells,
                    axis,
                    gimbal: gimbal_deg.to_radians(),
                    modules: g,
                }
            })
            .collect()
    }

    pub fn mass_props(&self, fuel: f64) -> MassProps {
        let mass = self.dry.mass + fuel;
        let com = (self.dry.first + self.fuel_unit.first * fuel) * (1.0 / mass);
        let about_origin = self.dry.second + self.fuel_unit.second * fuel;
        MassProps {
            mass,
            com,
            inertia: about_origin - mass * com.dot(com),
        }
    }

    /// Модуль в точке рисунка (координаты относительно середины).
    pub fn module_at(&self, p: Vec2) -> Option<usize> {
        let col = (p.x / CELL_W + self.cols as f64 / 2.0).floor();
        let row = (self.rows as f64 / 2.0 - p.y / CELL_H).floor();
        if col < 0.0 || row < 0.0 || col >= self.cols as f64 || row >= self.rows as f64 {
            return None;
        }
        self.module_index(col as usize, row as usize)
    }

    /// Модуль в клетке рисунка; клетка должна быть внутри рисунка.
    pub fn module_index(&self, col: usize, row: usize) -> Option<usize> {
        self.grid[row * self.cols + col]
    }
}
