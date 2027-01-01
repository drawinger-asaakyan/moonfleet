//! Зелёный экран когитатора: приборы, ауспек, журнал и заставка.

use crate::canvas::{density, Canvas};
use crate::game::Game;
use crate::physics::Ship;
use crate::scenes::Area;
use crate::screen::{Buffer, Cell, Rgb, SCAN};

pub const DIM: Rgb = (34, 104, 50);
pub const MID: Rgb = (62, 180, 86);
pub const HIGH: Rgb = (150, 255, 164);
const DARK: Rgb = (14, 46, 22);

/// Ширина и высота приборов слева.
const LEFT: (i64, i64) = (37, 17);
/// Ауспек справа, рамка вместе с тремя строками счёта.
const RIGHT: (i64, i64) = (30, 14);
/// Журнал слева внизу.
const JOURNAL: (i64, i64) = (44, 5);
/// Циферблат в клетках и сколько их справа внизу.
const DIAL: (usize, usize) = (13, 7);
const DIALS: usize = 3;
const RADAR: (usize, usize) = (28, 8);
/// Сколько метров видно ауспеку по горизонтали в каждую сторону.
const RADAR_RANGE: f64 = 330.0;

/// Насколько всё плохо.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Good,
    Warn,
    Bad,
}

fn state(v: f64, bad: f64, warn: f64) -> State {
    if v < bad {
        State::Bad
    } else if v < warn {
        State::Warn
    } else {
        State::Good
    }
}

/// Краски рамок: блик, металл, тень, щель. Латунь или зелёный люминофор.
pub fn metal(mono: bool) -> [Rgb; 4] {
    if mono {
        [(96, 200, 112), (44, 120, 62), (20, 62, 32), (4, 16, 8)]
    } else {
        [(226, 172, 88), (150, 100, 44), (84, 52, 26), (18, 12, 10)]
    }
}

/// Клёпаная рамка толщиной в клетку вокруг прямоугольника, внутри тёмный экран.
pub fn bezel(c: &mut Canvas, (kw, kh): (usize, usize), at: Area, paint: &[Rgb; 4]) {
    let [light, body, shade, gap] = *paint;
    let (x0, y0) = ((at.x * kw) as i64, (at.y * kh) as i64);
    let (w, h) = ((at.w * kw) as i64, (at.h * kh) as i64);
    let (tx, ty) = (kw as i64, kh as i64);
    for y in 0..h {
        for x in 0..w {
            let (rx, ry) = (w - 1 - x, h - 1 - y);
            let inside = x >= tx && rx >= tx && y >= ty && ry >= ty;
            let color = match () {
                _ if inside => SCAN[(y / ty % 2) as usize],
                // Свет падает слева сверху.
                _ if y == 0 || (x == 0 && ry > 0) => light,
                _ if ry == 0 || rx == 0 => gap,
                _ if (y == ty - 1 && x >= tx && rx >= tx) || (x == tx - 1 && y >= ty) => shade,
                _ => body,
            };
            c.set(x0 + x, y0 + y, color);
        }
    }
    // Заклёпки: своя клетка на каждую, иначе края рябят.
    if kh < 4 {
        return;
    }
    for i in (1..at.w as i64 - 1).filter(|i| i % 8 == 1) {
        for top in [0, h - ty] {
            for y in 0..ty {
                for x in 0..tx {
                    let head = (1..3).contains(&y);
                    let color = if head { gap } else { body };
                    c.set(x0 + i * tx + x, y0 + top + y, color);
                }
            }
        }
    }
}

/// Гравировка на латунной табличке.
pub fn plate(b: &mut Buffer, x: i64, y: i64, text: &str, mono: bool) {
    let [light, _, _, gap] = metal(mono);
    b.print(x, y, &format!(" {text} "), gap, light);
}

pub fn fill(b: &mut Buffer, x: i64, y: i64, w: i64, h: i64) {
    for row in y..y + h {
        b.text(x, row, &" ".repeat(w.max(0) as usize), DIM);
    }
}

struct Panel<'a> {
    b: &'a mut Buffer,
    /// Фаза мигания тревожных строк.
    blink: bool,
    mono: bool,
}

impl Panel<'_> {
    /// Таблички на рамке, которую уже нарисовал `bezel`.
    fn title(&mut self, x: i64, y: i64, w: i64, title: &str) {
        let at = x + (w - 2 - title.chars().count() as i64) / 2;
        plate(self.b, at, y, title, self.mono);
    }

    fn fill(&mut self, x: i64, y: i64, w: i64, h: i64) {
        fill(self.b, x, y, w, h);
    }

    /// Значение: тревожное выворачивается и мигает.
    fn value(&mut self, x: i64, y: i64, text: &str, state: State) {
        match state {
            State::Good => self.b.text(x, y, text, HIGH),
            State::Warn => self.b.inverse(x, y, text, MID),
            State::Bad if self.blink => self.b.inverse(x, y, text, HIGH),
            State::Bad => self.b.text(x, y, text, HIGH),
        }
    }

    fn bar(&mut self, y: i64, label: &str, share: f64, state: State) {
        self.b.text(2, y, label, MID);
        let full = (share.clamp(0.0, 1.0) * 14.0).round() as i64;
        for i in 0..14 {
            let (ch, fg) = if i < full {
                ("█", HIGH)
            } else {
                ("░", DIM)
            };
            self.b.text(13 + i, y, ch, fg);
        }
        self.value(28, y, &format!("{:>3.0}%", share * 100.0), state);
    }
}

fn blink(game: &Game) -> bool {
    (game.time * 3.0).fract() < 0.5
}

pub fn draw(game: &Game, b: &mut Buffer) {
    marks(game, b);
    let mut p = Panel {
        blink: blink(game),
        mono: game.mono,
        b,
    };
    instruments(game, &mut p);
    auspex(game, &mut p);
    journal(game, &mut p);
    dial_labels(game, &mut p);
    let y = p.b.h as i64 - 1;
    let help = "WASD тяга │ Space форсаж │ ЛКМ огонь │ ПКМ/Q ракета │ F дух │ X варп │ Tab корабль │ T учения │ R повтор │ Esc меню";
    let help = match game.mate {
        Some(_) => help.replace("T учения", "P пауза"),
        None if game.drill.is_some() => help.replace("T учения", "T мишени"),
        None => help.to_string(),
    };
    p.b.text(0, y, &" ".repeat(p.b.w), DIM);
    p.b.centered(y, &help, MID);
    messages(game, &mut p);
}

fn instruments(game: &Game, p: &mut Panel) {
    let s = &game.ship;
    let (w, h) = LEFT;
    p.fill(1, 1, w - 2, h - 2);
    p.title(0, 0, w, "КОГИТАТОР МК-VII");
    p.b.text(2, 1, &s.design.cfg.name.to_uppercase(), HIGH);
    for (y, label) in [
        (2, "СКОРОСТЬ"),
        (3, "ВЕКТОР"),
        (4, "ВЫСОТА"),
        (5, "КРЕН"),
        (6, "ТЯГА/ВЕС"),
        (10, "ДВИГАТЕЛИ"),
        (11, "ДУХ МАШИНЫ"),
        (12, "СНАРЯДЫ"),
        (13, "РАКЕТЫ"),
    ] {
        p.b.text(2, y, label, MID);
    }
    p.b.text(13, 2, &format!("{:>5.1} м/с", s.vel.len()), HIGH);
    let arrow = |v: f64, plus: char, minus: char| match v {
        v if v > 0.5 => plus,
        v if v < -0.5 => minus,
        _ => ' ',
    };
    let tenth = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
    let vector = format!(
        "X{:>+6.1} {}  Y{:>+6.1} {}",
        tenth(s.vel.x),
        arrow(s.vel.x, '→', '←'),
        tenth(s.vel.y),
        arrow(s.vel.y, '↑', '↓')
    );
    p.b.text(13, 3, &vector, HIGH);
    let altitude = altitude(game);
    let low = state(altitude, 12.0, 25.0);
    p.value(13, 4, &format!("{altitude:>5.0} м"), low);
    let lean = -s.angle.to_degrees();
    let lean = if lean.abs() < 0.5 { 0.0 } else { lean };
    let steep = if lean.abs() > 25.0 {
        State::Bad
    } else {
        State::Good
    };
    p.value(13, 5, &format!("{lean:>+5.0}°"), steep);
    let twr = s.thrust_to_weight(&game.cfg);
    p.value(13, 6, &format!("{twr:>5.2}"), state(twr, 1.0, 1.2));

    // Справа от крена и тяги: варп-катушка и накопитель лазера.
    let ready = 1.0 - s.warp_cooldown / crate::warp::COOLDOWN;
    gauge(p, 5, "ВАРП", ready, ready >= 1.0);
    let beams = (0..s.guns.len()).filter(|&i| s.design.guns[i].gun.beam > 0.0 && s.gun_works(i));
    let loaded = beams.map(|i| match s.guns[i].charge > 0.0 {
        true => (s.charge(i), false),
        false => {
            let share = 1.0 - s.guns[i].cooldown / s.design.guns[i].gun.reload;
            (share, share >= 1.0)
        }
    });
    if let Some((share, ready)) = loaded.max_by(|a, b| a.0.total_cmp(&b.0)) {
        gauge(p, 6, "ЛУЧ", share, ready);
    }

    let fuel = s.fuel / s.design.fuel_capacity.max(1e-9);
    p.bar(7, "ПРОМЕТИЙ", fuel, state(fuel, 0.1, 0.3));
    let heat = if s.overheated {
        State::Bad
    } else {
        state(1.0 - s.heat, 0.2, 0.4)
    };
    p.bar(8, "НАГРЕВ", s.heat, heat);
    let hull = armour(s);
    p.bar(9, "БРОНЯ", hull, state(hull, 0.3, 0.55));

    for (i, e) in s.engines.iter().take(s.design.main_engines).enumerate() {
        let x = 13 + i as i64 * 5;
        if x > w - 6 {
            break;
        }
        if e.broken {
            p.value(x, 10, " ✝✝ ".trim_end(), State::Bad);
        } else {
            let power = (e.level * 100.0).round().min(999.0);
            p.b.text(x, 10, &format!("{power:>3}"), HIGH);
        }
    }
    if s.computer {
        p.value(13, 11, "БОДРСТВУЕТ [F]", State::Good);
    } else {
        p.value(13, 11, " СПИТ: ИНЕРЦИЯ [F] ", State::Warn);
    }
    let (rounds, full) = s.rounds();
    let shots = rounds as f64 / full.max(1) as f64;
    p.value(13, 12, &format!("{rounds:>4}"), state(shots, 0.1, 0.3));
    let working = (0..s.guns.len()).filter(|&i| s.gun_works(i)).count();
    let guns = if working == s.guns.len() {
        State::Good
    } else {
        State::Warn
    };
    p.value(19, 12, &format!("орудий {working}/{}", s.guns.len()), guns);
    let full = s.design.cfg.missiles as usize;
    let left = (s.missiles as usize).min(full);
    let racks = if full > 20 {
        format!("▲ {left}/{full}")
    } else {
        "▲".repeat(left) + &"·".repeat(full - left)
    };
    p.b.text(13, 13, &racks, if left > 0 { HIGH } else { DIM });

    let shield = s.shield_limit();
    if shield > 0.0 {
        let share = s.shield / shield;
        p.bar(14, "ЩИТ", share, state(share, 0.05, 0.3));
    }

    // Осциллограф духа машины: чем больше тяга, тем выше волна. Знаков ▂ и ▆ нет в Consolas.
    let power = s
        .engines
        .iter()
        .map(|e| e.level)
        .fold(0.0, f64::max)
        .min(1.5);
    let wave: String = (0..w - 4)
        .map(|i| {
            let t = game.time * 5.0 - i as f64 * 0.55;
            let v = (t.sin() + (t * 2.3).sin() * 0.5) * (0.25 + power * 0.6);
            [' ', '·', '▄', '▄', '█'][((v + 1.0) * 2.0).clamp(0.0, 4.0) as usize]
        })
        .collect();
    p.b.text(2, 15, &wave, DIM);
}

/// Маленькая шкала в правой половине приборов; полная светится.
fn gauge(p: &mut Panel, y: i64, label: &str, share: f64, ready: bool) {
    let full = (share.clamp(0.0, 1.0) * 8.0) as i64;
    p.b.text(21, y, label, MID);
    for i in 0..8 {
        let on = i < full;
        let tint = if ready { HIGH } else { MID };
        let (mark, color) = if on { ("█", tint) } else { ("░", DIM) };
        p.b.text(26 + i, y, mark, color);
    }
}

/// Запас прочности: ноль, когда корабль гибнет.
pub fn armour(s: &Ship) -> f64 {
    ((s.integrity() - 0.4) / 0.6).clamp(0.0, 1.0)
}

fn auspex(game: &Game, p: &mut Panel) {
    let (w, h) = RIGHT;
    let x = p.b.w as i64 - w;
    p.title(x, 0, w, "АУСПЕК");
    p.fill(x + 1, 9, w - 2, h - 10);
    p.b.text(x + 1, 9, &"─".repeat(w as usize - 2), DIM);
    if let Some(s) = &game.drill {
        let alive = game.enemies.iter().filter(|e| e.ship.alive()).count();
        p.b.text(x + 2, 10, &format!("АНГАР: МИШЕНЕЙ {alive}"), HIGH);
        let text = format!("СБИТО {}, {}", game.kills, s.drill.conduct.name());
        p.b.text(x + 2, 11, &text, MID);
    } else if game.training {
        p.b.text(x + 2, 10, "УЧЕНИЯ: ЕРЕТИКОВ НЕТ", HIGH);
    } else {
        let alive = game.enemies.iter().filter(|e| e.ship.alive()).count();
        p.b.text(x + 2, 10, &format!("ВОЛНА {:<3}", game.wave), HIGH);
        p.b.text(x + 13, 10, &format!("ЕРЕТИКОВ {alive}"), HIGH);
        p.b.text(x + 2, 11, &format!("ПОВЕРЖЕНО {}", game.kills), MID);
        if game.campaign {
            p.b.text(x + 16, 11, &format!("ТРОФЕИ {}", game.trophies), MID);
        }
    }
    let incoming = game.missiles.iter().filter(|m| !m.friendly).count();
    if incoming > 0 {
        p.value(
            x + 2,
            12,
            &format!(" РАКЕТЫ В ВОЗДУХЕ: {incoming} "),
            State::Bad,
        );
    } else if let Some(mate) = &game.mate {
        let ping = game.ping.unwrap_or(0.0);
        let text = match (mate.present, mate.ship.alive()) {
            (false, _) => "НАПАРНИКА НЕТ".to_string(),
            (_, false) => format!("НАПАРНИК СБИТ  {ping:.0} мс"),
            _ => format!("НАПАРНИК {:.0}%  {ping:.0} мс", armour(&mate.ship) * 100.0),
        };
        p.b.text(x + 2, 12, &text, MID);
    } else {
        let vox = match (game.voice, game.muted) {
            (false, _) => "ВОКС: НЕТ СВЯЗИ",
            (_, true) => "ВОКС: ЗАГЛУШЕН [M]",
            _ => "ВОКС: ЧИСТО",
        };
        p.b.text(x + 2, 12, vox, DIM);
        if let Some(fps) = game.fps {
            p.b.text(x + 21, 12, &format!("{fps:>3.0} К/С"), MID);
        }
    }
}

/// Экран ауспека рисуется пикселями: рельеф, метки и бегущий луч.
pub fn radar(game: &Game, c: &mut Canvas) {
    let (kw, kh) = density(game.pixels);
    let (w, h) = ((RADAR.0 * kw) as i64, (RADAR.1 * kh) as i64);
    let (x0, y0) = (c.w as i64 - w - kw as i64, kh as i64);
    let (mx, my) = (RADAR_RANGE * 2.0 / w as f64, RADAR_RANGE * 2.0 / w as f64);
    // Пиксели бывают вытянутыми.
    let my = my * (kw * 2) as f64 / kh as f64;
    let sweep = (game.time * 0.45).fract() * w as f64;
    let me = game.focus().pos;
    for x in 0..w {
        let wx = me.x + (x - w / 2) as f64 * mx;
        let ground = (h * 2 / 3) - ((game.terrain.height(wx) - me.y) / my).round() as i64;
        let behind = (sweep - x as f64).rem_euclid(w as f64) / w as f64;
        for y in 0..h {
            let grid = x % (w / 4) == 0 || y == h * 2 / 3;
            let inside = (0.0..=game.cfg.world.arena_width).contains(&wx);
            let color = match () {
                _ if behind * (w as f64) < 1.0 => MID,
                _ if y == ground && inside => MID,
                _ if y > ground && inside => DARK,
                _ if behind < 0.12 => DARK,
                _ if grid && (x + y) % 2 == 0 => DARK,
                _ => SCAN[1],
            };
            c.set(x0 + x, y0 + y, color);
        }
    }
    let mut blip = |x: f64, y: f64, big: bool, color: Rgb| {
        let px = (w / 2 + ((x - me.x) / mx).round() as i64).clamp(0, w - 1);
        let py = (h * 2 / 3 - ((y - me.y) / my).round() as i64).clamp(0, h - 1);
        c.set(x0 + px, y0 + py, color);
        if big {
            c.set(x0 + (px + 1).min(w - 1), y0 + py, color);
            c.set(x0 + px, y0 + (py + 1).min(h - 1), color);
            c.set(x0 + (px + 1).min(w - 1), y0 + (py + 1).min(h - 1), color);
        }
    };
    for m in &game.missiles {
        blip(m.pos.x, m.pos.y, false, if m.friendly { MID } else { HIGH });
    }
    for e in game.enemies.iter().filter(|e| e.ship.alive()) {
        blip(e.ship.pos.x, e.ship.pos.y, true, HIGH);
    }
    if let Some(mate) = game.mate_ship().filter(|s| s.alive()) {
        blip(mate.pos.x, mate.pos.y, true, MID);
    }
    blip(me.x, me.y, false, HIGH);
}

/// Рамки приборов, циферблаты и печать чистоты, всё пикселями поверх сцены.
pub fn panels(game: &Game, c: &mut Canvas) {
    let cell = density(game.pixels);
    let paint = metal(game.mono);
    let (w, h) = game.view;
    let area = |x: usize, y: usize, (w, h): (i64, i64)| Area {
        x,
        y,
        w: w as usize,
        h: h as usize,
    };
    bezel(c, cell, area(0, 0, LEFT), &paint);
    bezel(c, cell, area(w - RIGHT.0 as usize, 0, RIGHT), &paint);
    let journal = area(0, h - 1 - JOURNAL.1 as usize, JOURNAL);
    bezel(c, cell, journal, &paint);
    let desk = dials_area(game.view);
    bezel(c, cell, desk, &paint);
    for (i, (_, _, share, danger)) in readings(game).into_iter().enumerate() {
        let at = Area {
            x: desk.x + 1 + i * DIAL.0,
            y: desk.y + 1,
            w: DIAL.0,
            h: DIAL.1,
        };
        dial(game, c, at, share, danger);
    }
    seal(game, c, (3, LEFT.1 as usize));
}

fn dials_area((w, h): (usize, usize)) -> Area {
    let size = (DIAL.0 * DIALS + 2, DIAL.1 + 2);
    Area {
        x: w - size.0,
        y: h - 1 - size.1,
        w: size.0,
        h: size.1,
    }
}

/// Подпись, значение, доля шкалы и где начинается красное: выше или ниже.
fn readings(game: &Game) -> [(&'static str, String, f64, (f64, f64)); DIALS] {
    let s = &game.ship;
    let top = s.design.cfg.max_speed * game.cfg.flight.boost_speed * 1.2;
    let speed = s.vel.len();
    let height = altitude(game);
    let power = (s.engines.iter().take(s.design.main_engines))
        .map(|e| e.level)
        .sum::<f64>()
        / s.design.main_engines.max(1) as f64;
    [
        ("СКОРОСТЬ", format!("{speed:.0}"), speed / top, (0.85, 1.0)),
        ("ВЫСОТА", format!("{height:.0}"), height / 200.0, (0.0, 0.1)),
        (
            "ТЯГА",
            format!("{:.0}%", power * 100.0),
            power / 1.6,
            (0.7, 1.0),
        ),
    ]
}

fn dial_labels(game: &Game, p: &mut Panel) {
    let desk = dials_area(game.view);
    for (i, (name, value, _, _)) in readings(game).into_iter().enumerate() {
        let middle = (desk.x + 1 + i * DIAL.0 + DIAL.0 / 2) as i64;
        let bottom = (desk.y + desk.h) as i64;
        let at = |t: &str| middle - t.chars().count() as i64 / 2;
        p.b.text(at(&value), bottom - 3, &value, HIGH);
        plate(p.b, at(name) - 1, bottom - 1, name, p.mono);
    }
}

/// Круглый прибор со стрелкой: шкала от семи до пяти часов.
fn dial(game: &Game, c: &mut Canvas, at: Area, share: f64, danger: (f64, f64)) {
    let (kw, kh) = density(game.pixels);
    let [light, body, shade, _] = metal(game.mono);
    let (needle, red, mark) = if game.mono {
        (HIGH, HIGH, MID)
    } else {
        ((255, 206, 120), (214, 52, 34), (196, 186, 160))
    };
    // Квадратные точки: полклетки по ширине.
    let (sx, sy) = (2.0 / kw as f64, 4.0 / kh as f64);
    let (cx, cy) = (at.w as f64, at.h as f64 * 2.0);
    let r = cx.min(cy);
    const FROM: f64 = 225.0;
    const SWEEP: f64 = 270.0;
    let angle = (FROM - SWEEP * share.clamp(0.0, 1.0)).to_radians();
    let (dx, dy) = (angle.cos(), -angle.sin());
    for y in 0..(at.h * kh) as i64 {
        for x in 0..(at.w * kw) as i64 {
            let u = (x as f64 + 0.5) * sx - cx;
            let v = (y as f64 + 0.5) * sy - cy;
            let d = u.hypot(v);
            if d > r {
                continue;
            }
            // Доля шкалы под этим пикселем.
            let turn = (FROM - (-v).atan2(u).to_degrees()).rem_euclid(360.0) / SWEEP;
            let along = u * dx + v * dy;
            let across = (u * dy - v * dx).abs();
            let on_scale = turn <= 1.0;
            let tick = (turn * 10.0 - (turn * 10.0).round()).abs() * SWEEP.to_radians() / 10.0 * d;
            let color = match () {
                _ if d > r - 1.2 => [light, shade][usize::from(u + v > 0.0)],
                _ if d < 1.6 => body,
                _ if across < 0.75 && (0.0..r - 3.0).contains(&along) => needle,
                _ if !on_scale => (10, 12, 10),
                _ if d > r - 3.2 && (danger.0..=danger.1).contains(&turn) => red,
                _ if d > r - 4.0 && tick < 0.6 => mark,
                _ => (10, 12, 10),
            };
            let at = ((at.x * kw) as i64 + x, (at.y * kh) as i64 + y);
            c.set(at.0, at.1, color);
        }
    }
}

/// Печать чистоты: сургуч и две ленты с молитвой.
fn seal(game: &Game, c: &mut Canvas, cell: (usize, usize)) {
    const ART: [&str; 16] = [
        "..rrRr..", ".rRwwrr.", ".rwkkwr.", ".rrwwrr.", "..rrrr..", ".pp.ppp.", ".ps.psp.",
        ".pp.ppp.", ".sp.pss.", ".pp.ppp.", ".ps.psp.", ".pp.ppp.", "....pss.", "....ppp.",
        "....psp.", "....p.p.",
    ];
    let (kw, kh) = density(game.pixels);
    if game.mono || kh < 4 {
        return;
    }
    for (y, row) in ART.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let color = match ch {
                b'r' => (150, 26, 22),
                b'R' => (222, 84, 66),
                b'w' => (214, 60, 46),
                b'k' => (72, 10, 12),
                b'p' => (206, 184, 138),
                b's' => (112, 88, 58),
                _ => continue,
            };
            c.set(
                (cell.0 * kw + x) as i64,
                (cell.1 * kh + y) as i64 - 2,
                color,
            );
        }
    }
}

/// Метров от нижней точки корабля до грунта.
fn altitude(game: &Game) -> f64 {
    let s = &game.ship;
    (s.design.contacts.iter())
        .map(|c| s.to_world(*c))
        .fold(f64::MAX, |low, p| low.min(p.y - game.terrain.height(p.x)))
        .max(0.0)
}

/// Последние доклады, новый печатается по букве.
fn journal(game: &Game, p: &mut Panel) {
    const SHOWN: usize = 3;
    let (w, h) = JOURNAL;
    let y = p.b.h as i64 - 1 - h;
    p.fill(1, y + 1, w - 2, h - 2);
    p.title(0, y, w, "ВОКС-ЖУРНАЛ");
    let start = game.log.len().saturating_sub(SHOWN);
    for (row, (time, text)) in game.log[start..].iter().enumerate() {
        let newest = start + row + 1 == game.log.len();
        let typed = ((game.time - time) * 45.0) as usize;
        let mut line: String = text.chars().take(typed.min(w as usize - 7)).collect();
        if newest && (typed < text.chars().count() || p.blink) {
            line.push('█');
        }
        let color = if newest { HIGH } else { DIM };
        p.b.text(2, y + 1 + row as i64, &format!("> {line}"), color);
    }
    if game.log.is_empty() {
        let idle = if p.blink { "> █" } else { ">" };
        p.b.text(2, y + 1, idle, HIGH);
    }
}

/// Подписи над врагами и стрелки к тем, кто за краем экрана.
fn marks(game: &Game, b: &mut Buffer) {
    let (w, h) = (b.w as f64, b.h as f64);
    let foes = game.enemies.iter().map(|e| (&e.ship, false));
    let mate = game.mate_ship().map(|s| (s, true));
    for (ship, friend) in foes.chain(mate).filter(|(s, _)| s.alive()) {
        let d = ship.pos - game.camera;
        let (dx, dy) = (d.x / game.zoom, -d.y / (game.zoom * 2.0));
        if dx.abs() < w / 2.0 && dy.abs() < h / 2.0 {
            let name = match friend {
                true => "НАПАРНИК".to_string(),
                false => ship.design.cfg.name.to_uppercase(),
            };
            let label = format!("{name} {:.0}%", armour(ship) * 100.0);
            let up = (ship.design.rows as f64 * 2.0 + 7.0) / (game.zoom * 2.0);
            let x = (w / 2.0 + dx) as i64 - label.chars().count() as i64 / 2;
            let y = (h / 2.0 + dy - up) as i64;
            // Подпись не должна торчать из-под приборов.
            let end = x + label.chars().count() as i64;
            let covered = (x < LEFT.0 && y < LEFT.1) || (end > b.w as i64 - RIGHT.0 && y < RIGHT.1);
            if !covered {
                b.text(x, y, &label, if friend { MID } else { HIGH });
            }
            continue;
        }
        // Луч к врагу обрываем у рамки экрана.
        let k = ((w / 2.0 - 6.0) / dx.abs().max(1e-9)).min((h / 2.0 - 3.0) / dy.abs().max(1e-9));
        let arrow = match (dx.abs() * 0.5 > dy.abs(), dx > 0.0, dy < 0.0) {
            (true, true, _) => '→',
            (true, false, _) => '←',
            (false, _, true) => '↑',
            _ => '↓',
        };
        let far = (ship.pos - game.focus().pos).len();
        let label = match friend {
            true => format!("{arrow}СВОЙ {far:.0}м"),
            false => format!("{arrow}{far:.0}м"),
        };
        let last = b.w as i64 - label.chars().count() as i64;
        let x = ((w / 2.0 + dx * k) as i64 - 2).min(last);
        let mut y = (h / 2.0 + dy * k) as i64;
        // Не под приборами.
        if x < LEFT.0 {
            y = y.clamp(LEFT.1, (b.h as i64 - 7).max(LEFT.1));
        } else if x > b.w as i64 - RIGHT.0 - 6 {
            y = y.max(RIGHT.1);
        }
        if x > b.w as i64 - (DIAL.0 * DIALS) as i64 - 8 {
            y = y.min(b.h as i64 - DIAL.1 as i64 - 4);
        }
        b.inverse(x, y, &label, if friend { MID } else { HIGH });
    }
}

fn messages(game: &Game, p: &mut Panel) {
    let s = &game.ship;
    let (lines, urgent): (Vec<String>, bool) = if game.left.is_some() {
        (vec!["ВЫХОД ИЗ БОЯ: ПОЗОР".into()], true)
    } else if s.crashed && game.anyone_alive() {
        let lines = [
            "КОРАБЛЬ РАЗБИТ",
            "смотрите бой напарника",
            "новый корабль дадут после победы",
        ];
        (lines.map(String::from).to_vec(), true)
    } else if s.crashed && game.drill.is_some() {
        let next = "новый уже на стапеле".to_string();
        (vec!["КОРАБЛЬ РАЗБИТ".into(), next], true)
    } else if s.crashed {
        let score = format!("волна {}, повержено {}", game.wave, game.kills);
        let end = "КОРАБЛЬ РАЗБИТ".to_string();
        let mut lines = vec![end, score];
        if game.campaign {
            lines.push("R: повторить волну с теми же улучшениями".into());
            // Кампанию ведёт создатель игры.
            if !game.guest {
                lines.push("N: новая кампания".into());
            }
        } else {
            lines.push("R: начать заново".into());
        }
        (lines, true)
    } else if s.dead {
        (vec!["ДУХ МАШИНЫ ПОКИНУЛ КОРАБЛЬ".into()], true)
    } else if let Some(t) = game.leaving {
        let back = format!("вернитесь: {:.0} с", t.ceil());
        (vec!["ВЫ ПОКИДАЕТЕ ЗОНУ БОЯ".into(), back], true)
    } else if let Some((speed, _)) = game.hit {
        (vec![format!("УДАР {speed:.0} м/с")], true)
    } else if s.fuel <= 0.0 {
        (vec!["ПРОМЕТИЙ ИССЯК".into()], true)
    } else if s.overheated {
        (vec!["ПЕРЕГРЕВ: форсаж закрыт".into()], true)
    } else if game.victorious() {
        let trophies = format!("трофеев на весах: {}", game.trophies);
        (vec!["ВОЛНА ОТБИТА".into(), trophies], false)
    } else if game.wave_banner > 0.0 {
        (vec![format!("++ ВОЛНА {} ++", game.wave)], false)
    } else if let Some(t) = game.next_wave {
        let first = if game.wave > 0 && !game.campaign {
            "ВОЛНА ОТБИТА: корабль починен"
        } else {
            "К БОЮ ГОТОВЬСЬ"
        };
        let timer = format!("враги через {:.0} с", t.ceil());
        (vec![first.into(), timer], false)
    } else if s.ammo == 0 {
        (vec!["СНАРЯДЫ ИССЯКЛИ".into()], true)
    } else if s.landed() {
        (vec!["ПОСАДКА".into()], false)
    } else {
        (Vec::new(), false)
    };
    let y = p.b.h as i64 / 4;
    notice(p, y, &lines, urgent);
    if game.paused {
        let y = p.b.h as i64 / 2;
        notice(
            p,
            y,
            &["МОЛИТВЕННАЯ ПАУЗА".into(), "P: продолжить".into()],
            false,
        );
    }
}

/// Почему игра стоит: поверх любого экрана.
pub fn hold(game: &Game, b: &mut Buffer) {
    let Some(hold) = &game.hold else { return };
    let mut p = Panel {
        blink: true,
        mono: game.mono,
        b,
    };
    let y = (p.b.h as i64 - hold.lines.len() as i64 - 2) / 2;
    notice(&mut p, y, &hold.lines, false);
}

/// Чего ждёт напарник или чего ждём от него. `None`: играем одни.
pub fn consent(game: &Game) -> Option<&'static str> {
    use crate::coop::Vote;
    let mate = game.mate.as_ref().filter(|m| m.present)?;
    Some(match (game.vote, mate.vote) {
        (Vote::None, Vote::None) => "напарник ещё не готов",
        (Vote::None, _) => "напарник ждёт вас",
        _ => "ждём напарника",
    })
}

/// Рамка буквами: надпись поверх готовой картинки.
pub fn frame(b: &mut Buffer, (x, y, w, h): (i64, i64, i64, i64), mono: bool) {
    let [light, _, _, gap] = metal(mono);
    fill(b, x, y, w, h);
    for row in [y, y + h - 1] {
        b.print(x, row, &"▄".repeat(w as usize), gap, light);
    }
    for row in y + 1..y + h - 1 {
        b.print(x, row, " ", gap, light);
        b.print(x + w - 1, row, " ", gap, light);
    }
}

fn notice(p: &mut Panel, y: i64, lines: &[String], urgent: bool) {
    let Some(widest) = lines.iter().map(|l| l.chars().count() as i64).max() else {
        return;
    };
    let (w, h) = (widest + 6, lines.len() as i64 + 2);
    let x = (p.b.w as i64 - w) / 2;
    frame(p.b, (x, y, w, h), p.mono);
    for (i, line) in lines.iter().enumerate() {
        let state = match (i, urgent) {
            (0, true) => State::Bad,
            _ => State::Good,
        };
        let at = x + (w - line.chars().count() as i64) / 2;
        p.value(at, y + 1 + i as i64, line, state);
    }
}

/// Череп в шестерне.
const SKULL: [&str; 15] = [
    "....#########....",
    "..#############..",
    ".###############.",
    "#################",
    "#################",
    "##.....###.....##",
    "#......###......#",
    "#......###......#",
    "##.....#.#.....##",
    "######.....######",
    ".#####.....#####.",
    "...###########...",
    "...#.##.#.##.#...",
    "...#.##.#.##.#...",
    "....#########....",
];

/// Картинка заставки.
pub fn emblem(game: &Game, c: &mut Canvas) {
    let (kw, kh) = density(game.pixels);
    // Сколько пикселей холста в точке эмблемы: по ширине и высоте.
    let size = (c.h as f64 / kh as f64 * 4.0 / 84.0).floor().max(1.0);
    let (sx, sy) = (size * kw as f64 / 2.0, size * kh as f64 / 4.0);
    let (cx, cy) = (c.w as f64 / 2.0, 23.0 * sy);
    for y in 0..c.h as i64 {
        for x in 0..c.w as i64 {
            let px = ((x as f64 + 0.5 - cx) / sx).floor() + 0.5;
            let py = ((y as f64 + 0.5 - cy) / sy).floor() + 0.5;
            let r = px.hypot(py);
            let tooth = ((py.atan2(px) + game.boot * 0.35) * 12.0 / std::f64::consts::TAU)
                .rem_euclid(1.0)
                < 0.5;
            // Середина черепа приходится на середину его столбца и строки.
            let col = ((x as f64 + 0.5 - cx) / sx + 0.5).floor() + 8.0;
            let row = ((y as f64 + 0.5 - cy) / sy + 0.5).floor() + 7.0;
            let bone = (0.0..17.0).contains(&col)
                && (0.0..15.0).contains(&row)
                && SKULL[row as usize].as_bytes()[col as usize] == b'#';
            let color = if bone {
                HIGH
            } else if (13.0..16.5).contains(&r) || (tooth && (16.5..19.5).contains(&r)) {
                if px < 0.0 {
                    MID
                } else {
                    DIM
                }
            } else {
                SCAN[(y / 2 % 2) as usize]
            };
            c.set(x, y, color);
        }
    }
}

pub fn boot(game: &Game, b: &mut Buffer, total: f64) {
    let vox = if game.voice {
        "ПОЁТ"
    } else {
        "МОЛЧИТ"
    };
    let lines = [
        ("ДУХ МАШИНЫ", "ПРОБУЖДЁН"),
        ("ПЛАЗМЕННЫЕ ДВИГАТЕЛИ", "ОСВЯЩЕНЫ"),
        ("ОРУДИЙНЫЕ ПАЛУБЫ", "ЗАРЯЖЕНЫ"),
        ("АУСПЕК", "ВИДИТ"),
        ("ВОКС", vox),
    ];
    let mut typed = ((total - game.boot) * 110.0) as usize;
    let top = b.h as i64 - 9;
    b.centered(top, "++ КОГИТАТОР МК-VII ++ ВО СЛАВУ ОМНИССИИ ++", HIGH);
    for (i, (name, result)) in lines.iter().enumerate() {
        let dots = ".".repeat(34 - name.chars().count());
        let line = format!("> {name} {dots} {result}");
        let shown: String = line.chars().take(typed).collect();
        typed = typed.saturating_sub(line.chars().count());
        b.text(b.w as i64 / 2 - 24, top + 2 + i as i64, &shown, MID);
    }
    b.centered(b.h as i64 - 1, "любая клавиша: дальше", DIM);
}

/// Окно меньше, чем нужно.
pub fn cramped(b: &mut Buffer, (w, h): (usize, usize)) {
    blank(b);
    let y = b.h as i64 / 2;
    b.centered(y - 1, "Увеличьте окно", HIGH);
    let sizes = format!("нужно {w}x{h}, сейчас {}x{}", b.w, b.h);
    b.centered(y, &sizes, MID);
}

/// Одна клетка фона под цвет экрана когитатора.
pub fn blank(b: &mut Buffer) {
    for y in 0..b.h {
        for x in 0..b.w {
            let bg = SCAN[y % 2];
            b.put(
                x,
                y,
                Cell {
                    ch: ' ',
                    fg: DIM,
                    bg,
                },
            );
        }
    }
}
