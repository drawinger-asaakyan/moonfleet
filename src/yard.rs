//! Верфь: из каких модулей собирают корабль, сколько он весит и стоит и полетит ли он.
//! Основа всегда один из `[[ships]]`: он задаёт класс, то есть вес корпуса, мощность двигателя и штатное орудие.
//! Нетронутый чертёж даёт ровно заводской корабль.

use crate::config::{Config, GunConfig, ShipConfig, Weapon};
use crate::ship::{Design, ModuleKind, CELL_H};

/// Чертёж: строки рисунка, как в `config.toml`. Пустой: заводской корабль.
pub type Art = Vec<String>;

/// Урон, который держит один генератор щита.
pub const GENERATOR: f64 = 80.0;
/// Прочности в секунду чинит одна мастерская.
pub const WORKSHOP: f64 = 6.0;
/// Ракет в одной шахте.
pub const SILO: u32 = 2;
/// Насколько полнее погреба с одним складом снарядов.
const MAGAZINE: f64 = 0.25;
/// Тяга форсированного двигателя в долях обычного.
const HOT_DRIVE: f64 = 1.8;
/// Меньше этой тяги к весу верфь корабль не выпустит.
const MIN_LIFT: f64 = 1.1;
/// Стапель больше заводского корабля на столько клеток.
const SPARE: (usize, usize) = (8, 4);
const MAX: (usize, usize) = (38, 13);

/// Что известно о модулях перестроенного корабля.
#[derive(Clone, Debug, Default)]
pub struct Fitout {
    /// Тонн в единице веса `ModuleKind::weight`.
    unit: f64,
    pub arms: Vec<Weapon>,
}

impl Fitout {
    /// Тонн в клетке.
    pub fn tons(&self, glyph: char) -> f64 {
        if let Some(w) = self.arms.iter().find(|w| w.glyph == glyph) {
            return w.tons / w.size as f64;
        }
        match glyph {
            'M' => 12.0,
            'A' => 8.0,
            'S' => 22.0,
            'R' => 14.0,
            _ => ModuleKind::parse(glyph).map_or(0.0, |k| k.weight() * hot(glyph, 1.7)) * self.unit,
        }
    }
}

fn hot(glyph: char, k: f64) -> f64 {
    if glyph == 'W' {
        k
    } else {
        1.0
    }
}

/// Мощность клетки двигателя в долях обычной.
pub fn power(glyph: char) -> f64 {
    hot(glyph, HOT_DRIVE)
}

/// Строка списка модулей.
pub struct Part {
    pub glyph: char,
    pub name: String,
    pub about: String,
    pub price: f64,
    /// Клеток в ряд за одну установку.
    pub size: usize,
}

/// Всё, что можно поставить на этот корабль.
pub fn parts(base: &ShipConfig, cfg: &Config) -> Vec<Part> {
    let part = |glyph, name: &str, price, about: &str| Part {
        glyph,
        name: name.into(),
        about: about.into(),
        price,
        size: 1,
    };
    let mut out = vec![
        part(
            '#',
            "Корпус",
            1.0,
            "Держит всё вместе. Лёгкий, дешёвый, легко пробить.",
        ),
        part(
            'H',
            "Броня",
            3.0,
            "Втрое прочнее корпуса и в два с половиной раза тяжелее.",
        ),
        part(
            '@',
            "Мостик",
            8.0,
            "Нужен хотя бы один. Потеряны все: корабль погиб. Запасной спасает.",
        ),
        part(
            'O',
            "Топливный бак",
            2.0,
            "Больше баков: дольше полёт и тяжелее корабль. Пробитый взрывается.",
        ),
        part(
            'V',
            "Двигатель",
            6.0,
            "Поднимает корабль. Ставьте по обе стороны от центра масс, снизу ничего.",
        ),
        part(
            'W',
            "Форсированный",
            14.0,
            "В 1.8 раза сильнее обычного и в 1.7 раза тяжелее.",
        ),
        part(
            '^',
            "Верхний движок",
            2.0,
            "Толкает вниз и помогает маневру. Сверху должно быть пусто.",
        ),
    ];
    // Штатное орудие ставится той же длины, что на заводском корабле.
    let gun = &base.gun;
    out.push(Part {
        size: longest(&base.art, '='),
        ..part('=', "Штатное орудие", 5.0, &gun_about(gun, true))
    });
    out.extend(cfg.weapons.iter().map(|w| Part {
        size: w.size,
        ..part(
            w.glyph,
            &w.name,
            w.price / w.size as f64,
            &format!("{} {:.0} т. {}", w.about, w.tons, gun_about(&w.gun, false)),
        )
    }));
    out.extend([
        part(
            'M',
            "Ракетная шахта",
            10.0,
            "Ещё 2 ракеты. 12 т. Пробитая взрывается вместе с ними.",
        ),
        part(
            'A',
            "Склад снарядов",
            8.0,
            "Четверть боезапаса всем орудиям. 8 т. Прячьте вглубь: взрывается.",
        ),
        part(
            'S',
            "Генератор щита",
            30.0,
            "Щит на 80 урона, сам наливается. 22 т. Разбит: щита нет.",
        ),
        part(
            'R',
            "Мастерская",
            18.0,
            "Сервиторы чинят в бою 6 прочности в секунду. 14 т.",
        ),
    ]);
    out
}

fn gun_about(g: &GunConfig, shared: bool) -> String {
    let shot = match g.pellets {
        1 => format!("{:.0}", g.damage),
        n => format!("{n}x{:.0}", g.damage),
    };
    if g.beam > 0.0 {
        return format!(
            "Луч до {:.0} м, урон {:.0}. Держать {:.1} с, {:.0} выстр/мин, зарядов {}.",
            g.beam,
            g.damage,
            g.charge,
            60.0 / (g.reload + g.charge),
            g.ammo
        );
    }
    let ammo = if shared {
        "на всех"
    } else {
        "на ствол"
    };
    format!(
        "Урон {shot}, {:.0} выстр/мин, {} снарядов {ammo}.",
        60.0 / g.reload,
        g.ammo
    )
}

/// Самый длинный ряд одинаковых букв.
fn longest(art: &[String], glyph: char) -> usize {
    let runs = art.iter().flat_map(|l| l.split(move |c| c != glyph));
    runs.map(|r| r.chars().count()).max().unwrap_or(0).max(1)
}

fn count(art: &[String], glyph: char) -> f64 {
    (art.iter().flat_map(|l| l.chars()))
        .filter(|&c| c == glyph)
        .count() as f64
}

/// Чертёж заводского корабля; пустые поля вокруг не в счёт.
pub fn stock(base: &ShipConfig, art: &[String]) -> bool {
    art.is_empty() || crop(art) == crop(&base.art)
}

/// Корабль класса `base` по чертежу. Чертёж может быть недоделан.
pub fn build(base: &ShipConfig, art: &[String], cfg: &Config) -> ShipConfig {
    if stock(base, art) {
        return base.clone();
    }
    let glyphs = |art: &[String]| art.concat().chars().collect::<Vec<_>>();
    let stock_weight: f64 = glyphs(&base.art)
        .into_iter()
        .filter_map(ModuleKind::parse)
        .map(ModuleKind::weight)
        .sum();
    let fuel = base.mass * base.fuel_fraction;
    let fitout = Fitout {
        unit: (base.mass - fuel) / stock_weight,
        arms: cfg.weapons.clone(),
    };
    let dry: f64 = glyphs(art).into_iter().map(|c| fitout.tons(c)).sum();
    let fuel = fuel / count(&base.art, 'O') * count(art, 'O');
    let mass = (dry + fuel).max(0.1);
    let drives = |art: &[String]| count(art, 'V') + HOT_DRIVE * count(art, 'W');
    let lift = base.thrust_to_weight * base.mass / mass * drives(art) / drives(&base.art);
    // Лёгкий и мощный корабль быстрее заводского, перегруженный медленнее.
    let agile = lift / base.thrust_to_weight;
    let nudge = (count(art, '^') / count(&base.art, '^').max(1.0) * base.mass / mass).min(2.0);
    let stores = 1.0 + MAGAZINE * count(art, 'A');
    let fill = |g: &mut GunConfig| g.ammo = (g.ammo as f64 * stores) as u32;

    let mut ship = base.clone();
    ship.art = art.to_vec();
    (ship.mass, ship.fuel_fraction) = (mass, fuel / mass);
    ship.thrust_to_weight = lift.max(0.01);
    ship.max_speed = base.max_speed * agile.sqrt().clamp(0.4, 1.4);
    ship.side_accel = base.side_accel * (agile * (0.75 + 0.25 * nudge)).clamp(0.3, 1.5);
    ship.missiles += SILO * count(art, 'M') as u32;
    fill(&mut ship.gun);
    let mut fitout = fitout;
    fitout.arms.iter_mut().for_each(|w| fill(&mut w.gun));
    ship.fitout = Some(fitout);
    ship
}

/// Цена чертежа в трофеях.
fn cost(base: &ShipConfig, art: &[String], cfg: &Config) -> f64 {
    let parts = parts(base, cfg);
    let price = |c: char| parts.iter().find(|p| p.glyph == c).map_or(0.0, |p| p.price);
    art.iter().flat_map(|l| l.chars()).map(price).sum()
}

/// Насколько чертёж дороже заводского корабля. Меньше нуля: дешевле.
pub fn dearer(base: &ShipConfig, art: &[String], cfg: &Config) -> i64 {
    if stock(base, art) {
        return 0;
    }
    (cost(base, art, cfg) - cost(base, &base.art, cfg)).round() as i64
}

/// Сколько трофеев доплатить сверх заводского корабля и бесплатного запаса.
pub fn surcharge(base: &ShipConfig, art: &[String], cfg: &Config) -> u32 {
    (dearer(base, art, cfg) - cfg.yard.allowance as i64).max(0) as u32
}

/// Наибольший размер чертежа для этого класса.
pub fn limits(base: &ShipConfig) -> (usize, usize) {
    let wide = base
        .art
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    (
        (wide + SPARE.0).min(MAX.0.max(wide)),
        (base.art.len() + SPARE.1).min(MAX.1.max(base.art.len())),
    )
}

/// Убирает пустые края.
pub fn crop(art: &[String]) -> Art {
    let rows: Vec<Vec<char>> = art.iter().map(|l| l.chars().collect()).collect();
    let full = |r: &Vec<char>| r.iter().any(|&c| c != ' ');
    let Some(top) = rows.iter().position(full) else {
        return Art::new();
    };
    let bottom = rows.iter().rposition(full).unwrap_or(top);
    let rows = &rows[top..=bottom];
    let taken = || rows.iter().flat_map(|r| r.iter().enumerate());
    let filled = || taken().filter(|(_, &c)| c != ' ').map(|(x, _)| x);
    let (left, right) = (filled().min().unwrap_or(0), filled().max().unwrap_or(0));
    rows.iter()
        .map(|r| {
            let cell = |x| r.get(x).copied().unwrap_or(' ');
            (left..=right).map(cell).collect()
        })
        .collect()
}

/// Подъёмная сила к весу, при которой корабль ещё держит себя ровно: лишнее плечо глушит дальние двигатели.
pub fn level_lift(design: &Design, gravity: f64) -> f64 {
    let props = design.mass_props(design.fuel_capacity);
    let arms = || {
        (design.engines[..design.main_engines].iter())
            .map(|e| (e.pos.x - props.com.x, e.max_thrust))
    };
    let mut torque: f64 = arms().map(|(a, f)| a * f).sum();
    let mut lift: f64 = arms().map(|(_, f)| f).sum();
    let side = torque.signum();
    let mut heavy: Vec<_> = arms().filter(|(a, _)| a * side > 0.0).collect();
    heavy.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    for (arm, force) in heavy {
        let cut = (torque / arm).clamp(0.0, force);
        (torque, lift) = (torque - arm * cut, lift - cut);
    }
    // Плечо в полметра маховики и сопла держат сами.
    if torque.abs() > 0.5 * lift.max(1.0) {
        return 0.0;
    }
    lift / (props.mass * gravity)
}

/// Тот же чертёж, но все орудия заменены на `weapon`: для пробы в ангаре.
pub fn rearm(base: &ShipConfig, art: &[String], weapon: &Weapon, cfg: &Config) -> Art {
    let art = crop(if art.is_empty() { &base.art } else { art });
    let wide = art.first().map_or(0, |l| l.chars().count()) + 2 * weapon.size;
    let pad = " ".repeat(weapon.size);
    let rows: Vec<Vec<char>> = (art.iter())
        .map(|l| format!("{pad}{l}{pad}").chars().collect())
        .collect();
    let gun = |c: char| c == '=' || cfg.weapons.iter().any(|w| w.glyph == c);
    let mut best = Art::new();
    // Тяжёлых орудий на все места может не хватить тяги: тогда одна пара, потом одно.
    for most in [usize::MAX, 2, 1] {
        let (mut out, mut set) = (rows.clone(), 0);
        for row in &mut out {
            let old = row.clone();
            let free = |x: usize| old.get(x).is_none_or(|&c| c == ' ' || gun(c));
            let mut x = 0;
            while x < wide {
                if !gun(old[x]) {
                    x += 1;
                    continue;
                }
                let end = (x..wide).find(|&i| !gun(old[i])).unwrap_or(wide);
                row[x..end].fill(' ');
                // Растёт от корпуса наружу.
                let (left, right) = (!free(x - 1), !free(end));
                let place = match (left, right) {
                    (true, false) => x..x + weapon.size,
                    (false, true) => end - weapon.size..end,
                    _ => 0..0,
                };
                if set < most && !place.is_empty() && place.clone().all(|i| i < wide && free(i)) {
                    row[place].fill(weapon.glyph);
                    set += 1;
                }
                x = end;
            }
        }
        let lines: Art = out.iter().map(|r| r.iter().collect()).collect();
        best = crop(&lines);
        if set > 0 && faults(base, &best, cfg).is_empty() {
            break;
        }
    }
    best
}

/// Почему корабль нельзя построить. Пусто: можно.
pub fn faults(base: &ShipConfig, art: &[String], cfg: &Config) -> Vec<String> {
    if stock(base, art) {
        return Vec::new();
    }
    let known: Vec<char> = parts(base, cfg).iter().map(|p| p.glyph).collect();
    let (cols, rows) = limits(base);
    let wide = art.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let alien = |c: char| c != ' ' && !known.contains(&c);
    if art.len() > rows || wide > cols || art.concat().chars().any(alien) {
        return vec!["Чертёж не для этого стапеля".into()];
    }
    let mut out = Vec::new();
    for (glyphs, what) in [("@", "мостик"), ("O", "топливный бак"), ("VW", "двигатель")]
    {
        if glyphs.chars().all(|c| count(art, c) == 0.0) {
            out.push(format!("Нужен {what}"));
        }
    }
    let d = Design::new(&build(base, art, cfg), cfg);
    if d.modules.is_empty() {
        return out;
    }
    let at = |col: i64, row: i64| {
        let inside = (0..d.cols as i64).contains(&col) && (0..d.rows as i64).contains(&row);
        inside
            .then(|| d.module_index(col as usize, row as usize))
            .flatten()
    };

    // Всё должно держаться друг за друга сторонами.
    let mut seen = vec![false; d.modules.len()];
    let mut queue = vec![0];
    seen[0] = true;
    while let Some(i) = queue.pop() {
        let (c, r) = (d.modules[i].col as i64, d.modules[i].row as i64);
        for (dc, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(j) = at(c + dc, r + dr).filter(|&j| !seen[j]) {
                seen[j] = true;
                queue.push(j);
            }
        }
    }
    let loose = seen.iter().filter(|s| !**s).count();
    if loose > 0 {
        out.push("Корабль распадается: есть модули отдельно от остальных".into());
    }

    let blocked = |kind: ModuleKind, step: i64| {
        (d.modules.iter().filter(|m| m.kind == kind)).any(|m| {
            (1..d.rows as i64).any(|k| at(m.col as i64, m.row as i64 + step * k).is_some())
        })
    };
    if blocked(ModuleKind::Engine, 1) {
        out.push("Под двигателем что-то стоит: выхлопу нужен выход вниз".into());
    }
    if blocked(ModuleKind::Thruster, -1) {
        out.push("Над верхним движком что-то стоит".into());
    }
    for g in &d.guns {
        let (first, last) = (
            &d.modules[g.modules[0]],
            &d.modules[g.modules[g.modules.len() - 1]],
        );
        let (left, right) = (
            at(first.col as i64 - 1, first.row as i64).is_some(),
            at(last.col as i64 + 1, last.row as i64).is_some(),
        );
        let name = match cfg.weapons.iter().find(|w| w.glyph == first.glyph) {
            Some(w) => {
                if g.modules.len() != w.size {
                    out.push(format!("{}: ровно {} кл. в ряд", w.name, w.size));
                }
                &w.name[..]
            }
            None => "Штатное орудие",
        };
        if left && right {
            out.push(format!("{name}: зажато с обеих сторон, стволу нужен выход"));
        }
    }
    if out.is_empty() {
        let lift = level_lift(&d, cfg.world.gravity);
        if lift <= 0.0 {
            out.push("Двигатели стоят по одну сторону от центра масс: корабль опрокинется".into());
        } else if lift < MIN_LIFT {
            out.push(format!(
                "Не взлетит: тяга к весу {lift:.2}, нужно {MIN_LIFT}. Добавьте двигатели или снимите вес"
            ));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Паспорт корабля для экрана верфи.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Specs {
    pub mass: f64,
    pub lift: f64,
    pub speed: f64,
    pub side: f64,
    pub armour: f64,
    /// Сколько секунд провисит на полных баках.
    pub hover: f64,
    /// Урона в секунду всеми стволами.
    pub fire: f64,
    pub guns: usize,
    pub missiles: u32,
    pub shield: f64,
    pub repair: f64,
}

pub fn specs(ship: &ShipConfig, cfg: &Config) -> Specs {
    let d = Design::new(ship, cfg);
    let number = |kind| d.modules.iter().filter(|m| m.kind == kind).count() as f64;
    let strength = |m: &crate::ship::Module| m.kind.strength() * ship.armor;
    let weight = ship.mass * cfg.world.gravity;
    Specs {
        mass: ship.mass,
        lift: if d.main_engines > 0 {
            level_lift(&d, cfg.world.gravity)
        } else {
            0.0
        },
        speed: ship.max_speed,
        side: ship.side_accel,
        armour: d.modules.iter().map(strength).sum(),
        hover: d.fuel_capacity * cfg.flight.exhaust_velocity / weight,
        fire: (d.guns.iter())
            .map(|g| g.gun.damage * g.gun.pellets as f64 / g.gun.reload)
            .sum(),
        guns: d.guns.len(),
        missiles: ship.missiles,
        shield: ship.shield + GENERATOR * number(ModuleKind::Generator),
        repair: ship.servitors + WORKSHOP * number(ModuleKind::Workshop),
    }
}

/// Доска чертежа: клетки, которые можно менять.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    cells: Vec<char>,
}

impl Grid {
    /// Кладёт чертёж на середину стапеля.
    pub fn new(base: &ShipConfig, art: &[String]) -> Grid {
        let art = crop(if art.is_empty() { &base.art } else { art });
        let (cols, rows) = limits(base);
        let wide = art.first().map_or(cols, |l| l.chars().count());
        // Середина корабля на середине стапеля: иначе зеркало промахнётся на полклетки.
        let (w, h) = (cols - (cols.saturating_sub(wide)) % 2, rows);
        let (left, top) = (w.saturating_sub(wide) / 2, h.saturating_sub(art.len()) / 2);
        let mut grid = Grid {
            w,
            h,
            cells: vec![' '; w * h],
        };
        for (y, line) in art.iter().enumerate() {
            for (x, c) in line.chars().enumerate() {
                grid.set(left + x, top + y, c);
            }
        }
        grid
    }

    pub fn get(&self, x: usize, y: usize) -> char {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x]
        } else {
            ' '
        }
    }

    fn set(&mut self, x: usize, y: usize, c: char) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = c;
        }
    }

    /// Со всеми пустыми краями: клетка доски равна клетке рисунка.
    pub fn sheet(&self) -> Art {
        (self.cells.chunks(self.w))
            .map(|r| r.iter().collect())
            .collect()
    }

    pub fn art(&self) -> Art {
        crop(&self.sheet())
    }

    /// Клетки, которые займёт модуль длины `size`: от курсора к ближнему борту.
    pub fn span(&self, x: usize, size: usize) -> std::ops::Range<usize> {
        let start = if 2 * x + 1 < self.w {
            (x + 1).saturating_sub(size)
        } else {
            x.min(self.w.saturating_sub(size))
        };
        start..(start + size).min(self.w)
    }

    /// Стирает клетку, а длинное орудие целиком.
    pub fn erase(&mut self, x: usize, y: usize, long: impl Fn(char) -> bool) {
        let c = self.get(x, y);
        if c != ' ' && long(c) {
            let left = (0..=x).rev().take_while(|&i| self.get(i, y) == c).last();
            let right = (x..self.w).take_while(|&i| self.get(i, y) == c).last();
            for i in left.unwrap_or(x)..=right.unwrap_or(x) {
                self.set(i, y, ' ');
            }
        }
        self.set(x, y, ' ');
    }

    pub fn put(
        &mut self,
        x: usize,
        y: usize,
        glyph: char,
        size: usize,
        long: impl Fn(char) -> bool,
    ) {
        let span = self.span(x, size);
        if span.clone().all(|i| self.get(i, y) == glyph) {
            return;
        }
        for i in span {
            // Кусок чужого орудия не остаётся.
            self.erase(i, y, &long);
            self.set(i, y, glyph);
        }
    }

    /// Центр масс и середина тяги в клетках доски.
    pub fn centers(&self, design: &Design) -> [Option<(f64, f64)>; 2] {
        let cell = |x: f64, y: f64| {
            (
                x / crate::ship::CELL_W + self.w as f64 / 2.0,
                self.h as f64 / 2.0 - y / CELL_H,
            )
        };
        if design.modules.is_empty() {
            return [None, None];
        }
        let com = design.mass_props(design.fuel_capacity).com;
        let main = &design.engines[..design.main_engines];
        let total: f64 = main.iter().map(|e| e.max_thrust).sum();
        let sum = main.iter().fold((0.0, 0.0), |s, e| {
            (s.0 + e.pos.x * e.max_thrust, s.1 + e.pos.y * e.max_thrust)
        });
        [
            Some(cell(com.x, com.y)),
            (total > 0.0).then(|| cell(sum.0 / total, sum.1 / total)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT;
    use crate::effects::Rng;
    use crate::physics::{Command, Ship, DT};
    use crate::vec2::{v2, Vec2};

    fn cfg() -> Config {
        Config::parse(DEFAULT).unwrap()
    }
    fn art(rows: &[&str]) -> Art {
        rows.iter().map(|r| r.to_string()).collect()
    }

    #[test]
    fn factory_plan_is_the_factory_ship() {
        let cfg = cfg();
        for base in &cfg.ships {
            assert!(faults(base, &base.art, &cfg).is_empty(), "{}", base.name);
            let same = Grid::new(base, &[]).art();
            assert!(stock(base, &same), "{}", base.name);
            assert!(build(base, &same, &cfg).fitout.is_none());
            assert_eq!(surcharge(base, &base.art, &cfg), 0);
            // Рисунок с одним лишним модулем почти не отличается: счёт по модулям сходится с заводским.
            let mut grid = Grid::new(base, &[]);
            let y = (0..grid.h)
                .find(|&y| grid.get(grid.w / 2, y) != ' ')
                .unwrap();
            grid.put(grid.w / 2, y - 1, '#', 1, |_| false);
            let ship = build(base, &grid.art(), &cfg);
            assert!((ship.mass / base.mass - 1.0).abs() < 0.04, "{}", base.name);
            assert!(ship.thrust_to_weight < base.thrust_to_weight);
            assert!(ship.thrust_to_weight > base.thrust_to_weight * 0.96);
        }
    }

    #[test]
    fn yard_explains_what_is_wrong() {
        let cfg = cfg();
        let base = &cfg.ships[1];
        for (plan, word) in [
            (art(&["@@", "OO", "##"]), "двигатель"),
            (art(&["##", "OO", "VV"]), "мостик"),
            (art(&["@@", "##", "VV"]), "бак"),
            (art(&["@@@@", "OOOO", "V  V", "#   "]), "Под двигателем"),
            (art(&["#@@#", "^OO^", "V  V"]), "Над верхним"),
            (art(&["@@@@  #", "OOOO   ", "V  V   "]), "распадается"),
            (art(&["@@@@", "O=OO", "V  V"]), "зажато"),
            (art(&["@@@@", "OOOOc", "V  V "]), "ровно 2"),
            (art(&["@@@@####", "OOOOOOOO", "V       "]), "опрокинется"),
            (
                art(&["@@HHHH@@", "HHHHHHHH", "HHHHHHHH", "OOHHHHOO", "V      V"]),
                "Не взлетит",
            ),
            (art(&["@%@", "OOO", "V V"]), "стапел"),
        ] {
            let found = faults(base, &plan, &cfg);
            assert!(found.iter().any(|f| f.contains(word)), "{word}: {found:?}");
        }
        let good = art(&["  @@@@  ", "cc####cc", "=#OOOO#=", "  V  V  "]);
        assert_eq!(faults(base, &good, &cfg), Vec::<String>::new());
    }

    #[test]
    fn modules_change_the_ship() {
        let cfg = cfg();
        let base = &cfg.ships[1];
        let plan = art(&["  SM@@AR  ", "gggHOOHggg", "   WHHW   "]);
        assert_eq!(faults(base, &plan, &cfg), Vec::<String>::new());
        let ship = build(base, &plan, &cfg);
        let d = Design::new(&ship, &cfg);
        assert_eq!((d.guns.len(), d.main_engines), (2, 2));
        let gauss = cfg.weapons.iter().find(|w| w.glyph == 'g').unwrap();
        assert_eq!(d.guns[0].gun.damage, gauss.gun.damage);
        assert_eq!(d.guns[0].gun.ammo, (gauss.gun.ammo as f64 * 1.25) as u32);
        assert_eq!(ship.missiles, base.missiles + SILO);
        // Масса корабля складывается из тех же тонн, что и центр масс.
        let mut s = Ship::new(d, Vec2::ZERO, &cfg);
        assert!((s.mass() - ship.mass).abs() < 1e-6);
        assert_eq!((s.shield_limit(), s.shield), (GENERATOR, GENERATOR));
        s.shield = 0.0;
        let generator = (s.design.modules.iter())
            .position(|m| m.glyph == 'S')
            .unwrap();
        s.strike(generator, 9e3, Vec2::ZERO);
        assert_eq!(s.shield_limit(), 0.0);
        assert!(surcharge(base, &plan, &cfg) == 0 || dearer(base, &plan, &cfg) > 0);
    }

    /// Всё, что верфь выпустила, должно висеть в воздухе ровно, а недоделанное не ломать счёт.
    #[test]
    fn random_ships_fly_or_are_refused() {
        let cfg = cfg();
        let terrain = crate::terrain::Terrain::moon();
        let mut rng = Rng::new(7);
        let mut flown = 0;
        for round in 0..900 {
            let base = &cfg.ships[round % cfg.ships.len()];
            let parts = parts(base, &cfg);
            let mut grid = Grid::new(base, &[]);
            for _ in 0..1 + round % 24 {
                let pick = |rng: &mut Rng, n: usize| (rng.unit() * n as f64) as usize;
                let (x, y) = (pick(&mut rng, grid.w), pick(&mut rng, grid.h));
                let p = &parts[pick(&mut rng, parts.len())];
                if rng.unit() < 0.5 {
                    grid.put(x, y, p.glyph, p.size, |_| false);
                } else {
                    grid.erase(x, y, |_| false);
                }
            }
            let plan = grid.art();
            let ship = build(base, &plan, &cfg);
            let mut s = Ship::new(Design::new(&ship, &cfg), v2(600.0, 220.0), &cfg);
            assert!(s.pos.x.is_finite() && s.mass() > 0.0);
            if !faults(base, &plan, &cfg).is_empty() {
                continue;
            }
            flown += 1;
            let before = s.pos;
            for _ in 0..(4.0 / DT) as usize {
                s.step(Command::default(), &cfg, &terrain);
            }
            let sag = (s.pos - before).len();
            assert!(
                s.angle.abs() < 0.25 && sag < 12.0,
                "{} {sag} {plan:#?}",
                s.angle
            );
        }
        assert!(flown > 60, "{flown}");
    }

    #[test]
    fn grid_keeps_long_guns_whole() {
        let cfg = cfg();
        let base = &cfg.ships[0];
        let mut grid = Grid::new(base, &[]);
        let long = |c: char| c == 'g';
        grid.put(2, 0, 'g', 3, long);
        assert_eq!(&grid.sheet()[0][..4], "ggg ");
        let right = grid.w - 3;
        grid.put(right, 0, 'g', 3, long);
        assert!(grid.sheet()[0].ends_with(" ggg"));
        grid.put(1, 0, '#', 1, long);
        assert_eq!(&grid.sheet()[0][..4], " #  ");
        grid.erase(right + 1, 0, long);
        assert_eq!(grid.sheet()[0].trim(), "#");
        assert_eq!(
            crop(&art(&["    ", " #  ", "  @ ", "    "])),
            art(&["# ", " @"])
        );
        assert!(crop(&art(&["  "])).is_empty());
    }
}
