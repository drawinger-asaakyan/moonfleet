//! Экраны между волнами: разговор с портретом и кузня.

use crate::canvas::{blend_cell, density, mix, scale, Canvas};
use crate::config::Pixels;
use crate::effects::hash;
use crate::forge::{self, ALL, MAX_LEVEL};
use crate::game::Game;
use crate::screen::{Buffer, Rgb};
use crate::story::{wrap, Talk, Who, LOOKS};
use crate::ui::{self, bezel, metal, plate, DIM, HIGH, MID};
use std::collections::HashMap;

/// Портреты готовит `art/faces.py`. На точку цвет и сила свечения.
static PORTRAITS: &[u8] = include_bytes!("../assets/portraits.bin");
const FACE: (usize, usize) = (264, 312);

const FOE: Rgb = (255, 122, 92);

/// Прямоугольник в клетках.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Портрет, уменьшенный под размер окна.
pub(crate) struct Face {
    pub w: usize,
    pub px: Vec<(Rgb, u8)>,
}

/// Готовые картинки, которые не меняются от кадра к кадру.
#[derive(Default)]
pub struct Props {
    faces: HashMap<(usize, usize, usize), Face>,
    hall: Canvas,
    hall_key: (usize, usize, i64, i64),
}

/// Наибольший портрет в стольких клетках по высоте и ширине.
pub(crate) fn face_size(rows: usize, cols: usize) -> (usize, usize) {
    let wide = |rows: usize| (rows * 2 * FACE.0 + FACE.1 / 2) / FACE.1;
    let rows = (1..=rows).rev().find(|&r| wide(r) <= cols).unwrap_or(1);
    (wide(rows), rows)
}

fn shrink(slot: usize, w: usize, h: usize) -> Face {
    let size = FACE.0 * FACE.1 * 4;
    let source = &PORTRAITS[slot * size..(slot + 1) * size];
    let all = Area {
        x: 0,
        y: 0,
        w: FACE.0,
        h: FACE.1,
    };
    resample(source, FACE.0, all, w, h)
}

/// Кусок картинки шириной `wide` точек в новом размере, с возвращённой резкостью.
pub(crate) fn resample(source: &[u8], wide: usize, part: Area, w: usize, h: usize) -> Face {
    let span = |i: usize, n: usize, full: usize| {
        let from = i * full / n;
        from..((i + 1) * full).div_ceil(n).clamp(from + 1, full)
    };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = ([0u32; 4], 0);
            for sy in span(y, h, part.h) {
                for sx in span(x, w, part.w) {
                    let at = ((part.y + sy) * wide + part.x + sx) * 4;
                    for (slot, v) in sum.iter_mut().zip(&source[at..at + 4]) {
                        *slot += *v as u32;
                    }
                    n += 1;
                }
            }
            let [r, g, b, light] = sum.map(|v| (v / n) as u8);
            px.push(((r, g, b), light));
        }
    }
    // Уменьшение мылит края, возвращаем резкость.
    let soft = px.clone();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let at = y * w + x;
            let near = [at - 1, at + 1, at - w, at + w].map(|i| soft[i].0);
            let sharp = |pick: fn(Rgb) -> u8| {
                let own = pick(soft[at].0) as f64;
                let mean = near.iter().map(|&p| pick(p) as f64).sum::<f64>() / 4.0;
                (own + (own - mean) * 0.7).clamp(0.0, 255.0) as u8
            };
            px[at].0 = (sharp(|p| p.0), sharp(|p| p.1), sharp(|p| p.2));
        }
    }
    Face { w, px }
}

/// Каким показать портрет.
pub(crate) struct Show {
    pub look: u8,
    pub time: f64,
    pub pixels: Pixels,
    pub mono: bool,
    /// Сколько секунд длится связь: сначала помехи.
    pub age: f64,
    /// Говорит прямо сейчас.
    pub live: bool,
}

impl Props {
    /// Портрет прямо в клетки: у каждой два усреднённых цвета.
    fn portrait(&mut self, game: &Game, who: Who, at: Area, age: f64, live: bool, b: &mut Buffer) {
        let show = Show {
            look: game.looks[who as usize],
            time: game.time,
            pixels: game.pixels,
            mono: game.mono,
            age,
            live,
        };
        self.picture(who, show, at, b);
    }

    pub(crate) fn picture(&mut self, who: Who, show: Show, at: Area, b: &mut Buffer) {
        let Show {
            look,
            time,
            pixels,
            mono,
            age,
            live,
        } = show;
        let (kw, kh) = density(pixels);
        let (w, h) = (at.w * kw, at.h * kh);
        // По четыре облика подряд на каждого собеседника.
        let slot = who as usize * LOOKS as usize + look as usize;
        let face = (self.faces)
            .entry((slot, w, h))
            .or_insert_with(|| shrink(slot, w, h));
        let foe = who == Who::Heretek;
        let tick = (time * 14.0) as u64;
        // Помехи в начале связи; у еретеха сигнал рвётся всё время.
        let torn = |row: usize| -> i64 {
            let h = hash((tick << 20) ^ (row as u64 / (kh as u64 * 2)));
            let odds = if age < 0.35 {
                2
            } else if foe {
                60
            } else {
                return 0;
            };
            if h.is_multiple_of(odds) {
                (h >> 8 & 15) as i64 - 7
            } else {
                0
            }
        };
        // Говорящий светится в такт речи.
        let pulse = if live {
            let t = time;
            0.95 + 0.3 * (t * 17.0).sin() * (t * 7.3).sin()
        } else {
            0.85 + 0.08 * (time * 2.0).sin()
        };
        let pulse = (pulse * 12.0).round() / 12.0;
        let shift: Vec<i64> = (0..h).map(torn).collect();
        for cy in 0..at.h {
            for cx in 0..at.w {
                let mut px = [(0, 0, 0); 8];
                for (i, slot) in px[..kw * kh].iter_mut().enumerate() {
                    let y = cy * kh + i / kw;
                    let x = (cx * kw + i % kw) as i64 + shift[y];
                    let (color, light) = face.px[y * face.w + x.clamp(0, w as i64 - 1) as usize];
                    let mut k = 1.0 + (pulse - 1.0) * light as f64 / 255.0;
                    if shift[y] != 0 {
                        k *= 1.25;
                    }
                    *slot = scale(color, k);
                    if mono {
                        *slot = green(*slot);
                    }
                }
                b.put(at.x + cx, at.y + cy, blend_cell(&px[..kw * kh], pixels));
            }
        }
    }

    /// Стена кузницы: плиты, трубы и шестерня, которая едва поворачивается.
    fn hall(&mut self, game: &Game, cog: (usize, usize), floor: bool) -> &Canvas {
        let (kw, kh) = density(game.pixels);
        let (w, h) = (game.view.0 * kw, game.view.1 * kh);
        let turn = (game.time * 6.0) as i64;
        let place = (cog.0 * 10_000 + cog.1) as i64 * if game.mono { -1 } else { 1 };
        let key = (w, h, turn, place);
        if self.hall_key == key {
            return &self.hall;
        }
        self.hall_key = key;
        let c = &mut self.hall;
        c.reset(w, h, (0, 0, 0));
        // Считаем в квадратных точках: полклетки по ширине.
        let (sx, sy) = (2.0 / kw as f64, 4.0 / kh as f64);
        let (cx, cy) = (cog.0 as f64 * 2.0, cog.1 as f64 * 4.0);
        let size = game.view.1 as f64 * 1.5;
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let (px, py) = (
                    ((x as f64 + 0.5) * sx) as i64,
                    ((y as f64 + 0.5) * sy) as i64,
                );
                let mut color = wall(px, py);
                let (dx, dy) = (px as f64 - cx, py as f64 - cy);
                let r = dx.hypot(dy) / size;
                if r < 1.0 {
                    let a = dy.atan2(dx) + turn as f64 * 0.006;
                    let tooth = (a * 18.0 / std::f64::consts::TAU).rem_euclid(1.0) < 0.5;
                    let spoke = (a * 6.0 / std::f64::consts::TAU).rem_euclid(1.0) < 0.16;
                    let solid = (0.62..0.86).contains(&r)
                        || (tooth && (0.86..0.97).contains(&r))
                        || r < 0.2
                        || (spoke && r < 0.62);
                    let edge = (0.62..0.64).contains(&r) || (0.84..0.86).contains(&r);
                    if solid {
                        let lit = if edge { 0.62 } else { 0.38 };
                        color = scale((108, 70, 34), lit * (1.0 - dy / size * 0.35));
                    }
                }
                if floor {
                    color = deck(game, px, py, color);
                }
                c.set(x, y, if game.mono { green(color) } else { color });
            }
        }
        &self.hall
    }
}

/// Оттенок люминофора по яркости.
pub(crate) fn green(c: Rgb) -> Rgb {
    let v = (c.0 as f64 * 0.3 + c.1 as f64 * 0.59 + c.2 as f64 * 0.11) / 255.0;
    mix((2, 9, 5), (176, 255, 184), v)
}

fn wall(x: i64, y: i64) -> Rgb {
    let (col, row) = (x.div_euclid(46), y.div_euclid(34));
    let (u, v) = (x.rem_euclid(46), y.rem_euclid(34));
    let tone = 0.8 + 0.4 * (hash((col * 91 + row) as u64) % 100) as f64 / 100.0;
    let base = scale((20, 21, 27), tone);
    let rivet = |u: i64, v: i64| (u == 3 || u == 42) && (v == 3 || v == 30);
    // Каждая пятая полоса занята трубами.
    if col.rem_euclid(5) == 3 && (8..38).contains(&u) {
        let across = (u - 8) % 10;
        let ring = y.rem_euclid(58) < 4;
        let light = [0.5, 0.9, 1.5, 1.9, 1.5, 1.1, 0.8, 0.6, 0.4, 0.2][across as usize];
        let paint = if ring { (58, 38, 20) } else { (24, 23, 27) };
        return scale(paint, light);
    }
    match () {
        _ if u == 0 || v == 0 => (6, 6, 9),
        _ if u == 1 || v == 1 => scale(base, 1.5),
        _ if rivet(u, v) => (62, 58, 58),
        _ if rivet(u - 1, v - 1) => (8, 8, 10),
        _ => base,
    }
}

/// Пол ангара с жёлто-чёрной кромкой.
fn deck(game: &Game, x: i64, y: i64, wall: Rgb) -> Rgb {
    let top = stand(game) as i64 * 4;
    match y - top {
        i64::MIN..0 => wall,
        0..5 if (x + y).rem_euclid(12) < 6 => (164, 112, 28),
        0..5 => (22, 18, 14),
        5 => (6, 6, 8),
        d => {
            let seam = (x + d * 2).rem_euclid(40) == 0 || d % 14 == 0;
            scale((30, 29, 33), if seam { 0.4 } else { 1.0 })
        }
    }
}

/// Строка, на которой в кузне начинается пол.
fn stand(game: &Game) -> usize {
    let l = Layout::new(game.view);
    l.note.y.saturating_sub(3)
}

pub fn talk(game: &Game, talk: &Talk, props: &mut Props, canvas: &mut Canvas, b: &mut Buffer) {
    let who = talk.line().who;
    let (w, h) = (b.w, b.h);
    let (fw, fh) = face_size(h - 3, w / 2 - 2);
    let left = who.left();
    let face = Area {
        x: if left { 1 } else { w - 1 - fw },
        y: (h - fh) / 2,
        w: fw,
        h: fh,
    };
    let side = Area {
        x: if left { fw + 3 } else { 1 },
        y: 0,
        w: w - fw - 4,
        h,
    };
    let text_w = (side.w - 4).min(64);
    let panel = Area {
        x: side.x + (side.w - text_w - 4) / 2,
        y: h - 15,
        w: text_w + 4,
        h: 12,
    };
    let cog = (side.x + side.w / 2, panel.y / 2 + 1);
    canvas.copy(props.hall(game, cog, false));
    let cell = density(game.pixels);
    let brass = metal(game.mono);
    let frame = Area {
        x: face.x - 1,
        y: face.y - 1,
        w: fw + 2,
        h: fh + 2,
    };
    bezel(canvas, cell, frame, &brass);
    bezel(canvas, cell, panel, &brass);
    canvas.compose(game.pixels, b);

    let live = !talk.finished();
    // Помехи только когда сменился собеседник.
    let same = talk.at > 0 && talk.lines[talk.at - 1].who == who;
    let age = if same { 1.0 } else { talk.age };
    props.portrait(game, who, face, age, live, b);

    let ink = if who == Who::Heretek && !game.mono {
        FOE
    } else {
        HIGH
    };
    let (x, y) = (panel.x as i64 + 2, panel.y as i64);
    ui::fill(b, x - 1, y + 1, panel.w as i64 - 2, panel.h as i64 - 2);
    plate(b, x, y, who.name(), game.mono);
    b.text(x, y + 1, who.rank(), DIM);
    let look = format!("Tab: облик {}/{LOOKS}", game.looks[who as usize] + 1);
    let end = x + text_w as i64 - look.chars().count() as i64;
    b.text(end, y + 2, &look, DIM);
    let mut typed = talk.typed();
    for (row, line) in wrap(talk.line().text, text_w).iter().enumerate() {
        let mut shown: String = line.chars().take(typed).collect();
        let n = line.chars().count();
        if typed < n {
            shown.push('█');
        }
        b.text(x, y + 3 + row as i64, &shown, ink);
        // Пробел на месте переноса.
        typed = typed.saturating_sub(n + 1);
        if typed == 0 {
            break;
        }
    }
    let wave: String = (0..text_w)
        .map(|i| {
            let t = game.time * 9.0 - i as f64 * 0.7;
            let power = if live { 1.0 } else { 0.12 };
            let v = (t.sin() + (t * 2.7).sin() * 0.6) * power;
            [' ', '·', '▄', '▄', '█'][((v + 1.0) * 2.0).clamp(0.0, 4.0) as usize]
        })
        .collect();
    b.text(x, y + 9, &wave, DIM);
    let count = format!("{}/{}", talk.at + 1, talk.lines.len());
    b.text(x, y + 10, "Enter: дальше   Esc: пропустить   F1: меню", MID);
    let end = x + text_w as i64 - count.chars().count() as i64;
    b.text(end, y + 10, &count, DIM);
    if let Some(text) = ui::consent(game) {
        b.text(x, y + 2, text, HIGH);
    }
}

/// Раскладка кузни.
struct Layout {
    list: Area,
    /// Строк на одно улучшение.
    step: usize,
    /// Слова Ириды внизу слева.
    note: Area,
    ship: Area,
}

const LIST_W: usize = 50;

impl Layout {
    fn new((w, h): (usize, usize)) -> Layout {
        let step = if h >= 36 { 2 } else { 1 };
        let tall = ALL.len() * step + 9;
        let list = Area {
            x: w.saturating_sub(LIST_W + 1),
            y: h.saturating_sub(tall) / 2,
            w: LIST_W,
            h: tall,
        };
        let note_h = (h * 2 / 5).min(20);
        let left = w.saturating_sub(LIST_W + 3);
        let note = Area {
            x: 1,
            y: h.saturating_sub(note_h + 1),
            w: left,
            h: note_h,
        };
        let ship = Area {
            x: 0,
            y: 0,
            w: left + 1,
            h: note.y,
        };
        Layout {
            list,
            step,
            note,
            ship,
        }
    }
    fn row(&self, i: usize) -> usize {
        // Строка «в бой» стоит отдельно.
        let gap = if i == ALL.len() { 3 } else { 0 };
        self.list.y + 3 + i * self.step + gap
    }
}

/// Строка кузни под курсором.
pub fn row_at(view: (usize, usize), (x, y): (u16, u16)) -> Option<usize> {
    let l = Layout::new(view);
    let inside = (l.list.x..l.list.x + l.list.w).contains(&(x as usize));
    (0..=ALL.len()).find(|&i| inside && l.row(i) == y as usize)
}

/// Пиксели кузни: ангар, корабль на стапеле рисует `exhibit`.
pub fn forge(
    game: &Game,
    row: usize,
    props: &mut Props,
    canvas: &mut Canvas,
    b: &mut Buffer,
    exhibit: impl FnOnce(&mut Canvas, Area, usize),
) {
    let l = Layout::new((b.w, b.h));
    let cog = (l.ship.w / 2, l.ship.h / 2);
    canvas.copy(props.hall(game, cog, true));
    exhibit(canvas, l.ship, stand(game));
    let cell = density(game.pixels);
    let brass = metal(game.mono);
    bezel(canvas, cell, l.list, &brass);
    bezel(canvas, cell, l.note, &brass);
    canvas.compose(game.pixels, b);

    let (x, y, w) = (l.list.x as i64, l.list.y as i64, l.list.w as i64);
    ui::fill(b, x + 1, y + 1, w - 2, l.list.h as i64 - 2);
    plate(b, x + 2, y, "КУЗНЯ", game.mono);
    let purse = format!("ТРОФЕИ {}", game.trophies);
    b.text(x + 2, y + 1, &purse, HIGH);
    let next = format!("впереди волна {}", game.wave + 1);
    b.text(x + w - 2 - next.chars().count() as i64, y + 1, &next, DIM);
    for (i, up) in ALL.into_iter().enumerate() {
        let level = game.levels[i];
        let price = forge::price(level);
        let rich = price.is_some_and(|p| p <= game.trophies);
        let bars: String = (0..MAX_LEVEL)
            .map(|n| if n < level { "██ " } else { "░░ " })
            .collect();
        let cost = price.map_or("предел".into(), |p| format!("{p}"));
        let line = format!(" {:<22}{:12} {cost:>8} ", up.name(), "");
        let at = l.row(i) as i64;
        let line: String = line.chars().take(w as usize - 4).collect();
        if i == row {
            b.inverse(x + 2, at, &format!("{line:<46}"), HIGH);
        } else {
            b.text(x + 2, at, &line, if rich { MID } else { DIM });
        }
        b.text(
            x + 25,
            at,
            bars.trim_end(),
            if i == row { HIGH } else { MID },
        );
    }
    let info = l.row(ALL.len()) as i64 - 2;
    let last = row >= ALL.len();
    if !last {
        let effect = ALL[row].effect(&game.hull(), game.levels[row]);
        b.text(x + 3, info, &effect, HIGH);
    }
    let go = match ui::consent(game) {
        Some(text) => format!("{:^46}", format!("++ В БОЙ: {text} ++")),
        None => format!("{:^46}", "++ В БОЙ ++"),
    };
    if last {
        b.inverse(x + 2, l.row(ALL.len()) as i64, &go, HIGH);
    } else {
        b.text(x + 2, l.row(ALL.len()) as i64, &go, MID);
    }
    let help = match ui::consent(game) {
        Some(_) => "W/S  Enter купить  Tab корабль  Esc готов  F1 меню",
        None => "W/S  Enter купить  Esc в бой  C верфь  F1 меню",
    };
    b.text(x + 3, y + l.list.h as i64 - 2, help, DIM);

    let (nx, ny) = (l.note.x, l.note.y);
    let (fw, fh) = face_size(l.note.h - 2, l.note.w / 2);
    let face = Area {
        x: nx + 1,
        y: ny + 1,
        w: fw,
        h: fh,
    };
    ui::fill(
        b,
        nx as i64 + 1,
        ny as i64 + 1,
        l.note.w as i64 - 2,
        l.note.h as i64 - 2,
    );
    props.portrait(game, Who::Iris, face, game.stage_age, false, b);
    let at = (nx + fw + 3) as i64;
    plate(b, at, ny as i64, Who::Iris.name(), game.mono);
    let words = if last {
        "Реактор прогрет, расчёты на местах. Возвращайтесь с железом, капитан."
    } else {
        ALL[row].about()
    };
    let width = l.note.w.saturating_sub(fw + 5).max(8);
    let room = l.note.h - 2;
    for (i, line) in wrap(words, width).iter().take(room).enumerate() {
        b.text(at, (ny + 2 + i).min(ny + room) as i64, line, HIGH);
    }
    // Паспорт корабля, если есть место.
    if room >= ALL.len() + 6 {
        let top = (ny + 1 + room - ALL.len()) as i64;
        b.text(at, top - 1, &game.base().name.to_uppercase(), MID);
        let hull = game.hull();
        for (i, up) in ALL.into_iter().enumerate() {
            let now = up.effect(&hull, game.levels[i]);
            let (what, value) = now.split_once(": ").unwrap_or((&now, ""));
            let value = value.split(" → ").next().unwrap_or(value);
            let dots = "·".repeat(20usize.saturating_sub(what.chars().count()));
            let ink = if i == row { HIGH } else { DIM };
            b.text(at, top + i as i64, &format!("{what} {dots} {value}"), ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portraits_file_holds_every_look() {
        assert_eq!(PORTRAITS.len(), FACE.0 * FACE.1 * 4 * 4 * LOOKS as usize);
    }

    #[test]
    fn forge_rows_answer_to_the_mouse() {
        for view in [(100, 30), (150, 45), (200, 55)] {
            let l = Layout::new(view);
            let bottom = l.list.y + l.list.h;
            assert!(
                bottom <= view.1 && l.row(ALL.len()) < bottom - 2,
                "{view:?}"
            );
            for i in 0..=ALL.len() {
                let at = (l.list.x as u16 + 5, l.row(i) as u16);
                assert_eq!(row_at(view, at), Some(i));
            }
            assert_eq!(row_at(view, (0, 0)), None);
        }
    }
}
