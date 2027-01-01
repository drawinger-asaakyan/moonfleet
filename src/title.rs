//! Рисует главное меню: картинка на весь экран, название игры, рамка с выбором. В паузе вместо картинки бой.

use crate::canvas::{blend_cell, density, mix, scale};
use crate::config::Pixels;
use crate::effects::hash;
use crate::game::Game;
use crate::menu::{self, Menu, Page};
use crate::render::{Fitting, MIN_SIZE};
use crate::scenes::{green, resample, Area, Face};
use crate::screen::{Buffer, Cell, Rgb};
use crate::ui::{self, DIM, HIGH, MID};
use std::collections::HashMap;

/// Картинку готовит `art/title.py`. На точку цвет и сила свечения.
static COVER: &[u8] = include_bytes!("../assets/title.bin");
const SIZE: (usize, usize) = (640, 427);
/// Откуда летят искры: сопла корабля, в долях картинки.
const JETS: [(f64, f64); 4] = [(0.469, 0.4), (0.53, 0.39), (0.614, 0.4), (0.69, 0.37)];
const SPARKS: u64 = 28;

/// Буквы названия, 5 на 7 точек.
const LOGO: [(char, [&str; 7]); 7] = [
    (
        'M',
        [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'N',
        [
            "#...#", "##..#", "##..#", "#.#.#", "#..##", "#..##", "#...#",
        ],
    ),
    (
        'F',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'T',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
    ),
];
const NAME: &str = "MOONFLEET";

/// Точка названия: буква, край или пусто. Снаружи буквы на точку вокруг тень.
fn logo(x: i64, y: i64) -> bool {
    if !(0..7).contains(&y) || x < 0 || x % 6 == 5 {
        return false;
    }
    let letter = NAME.chars().nth(x as usize / 6);
    let shape = LOGO.iter().find(|(c, _)| Some(*c) == letter);
    shape.is_some_and(|(_, rows)| rows[y as usize].as_bytes()[x as usize % 6] == b'#')
}

/// Картинка под размер окна; между кадрами меняются только светящиеся клетки.
#[derive(Default)]
pub struct Title {
    key: Option<(usize, usize, Pixels, bool)>,
    face: Option<Face>,
    part: (usize, usize),
    /// Ряд пикселей, ниже которого уже не корабль, а кузни.
    skyline: usize,
    cells: Vec<Cell>,
    alive: Vec<usize>,
    fitting: Fitting,
}

/// Клеток на точку названия по ширине.
fn letter(w: usize) -> usize {
    (w * 45 / 100 / (NAME.len() * 6)).max(1)
}

impl Title {
    fn prepare(&mut self, game: &Game, b: &Buffer) {
        let key = Some((b.w, b.h, game.pixels, game.mono));
        if self.key == key {
            return;
        }
        self.key = key;
        let (kw, kh) = density(game.pixels);
        let (w, h) = (b.w * kw, b.h * kh);
        // Клетка вдвое выше своей ширины. Картинка закрывает всё окно, лишнее срезаем снизу или слева.
        let (cw, ch) = (b.w, b.h * 2);
        let part = if cw * SIZE.1 > ch * SIZE.0 {
            (SIZE.0, (SIZE.0 * ch / cw).max(1))
        } else {
            ((SIZE.1 * cw / ch).max(1), SIZE.1)
        };
        let area = Area {
            x: SIZE.0 - part.0,
            y: 0,
            w: part.0,
            h: part.1,
        };
        let mut face = resample(COVER, SIZE.0, area, w, h);
        // Название прямо в картинку.
        let unit = letter(b.w);
        let (ux, uy) = (unit * kw, (unit * kh).div_ceil(2));
        let (left, top) = (3 * kw as i64, kh as i64);
        for y in 0..(9 * uy).min(h) {
            for x in 0..w {
                let lx = (x as i64 - left).div_euclid(ux as i64);
                let ly = (y as i64 - top).div_euclid(uy as i64);
                let spot = &mut face.px[y * w + x];
                if logo(lx, ly) {
                    // Латунь: светлый верх, тёмный низ.
                    let down = (y as i64 - top) as f64 / (7 * uy) as f64;
                    *spot = (mix((255, 226, 150), (150, 78, 30), down), 0);
                } else if (-1..=1).any(|dy| (-1..=1).any(|dx| logo(lx + dx, ly + dy))) {
                    *spot = (scale(spot.0, 0.2), 0);
                }
            }
        }
        let skyline = h * SIZE.1 * 42 / 100 / part.1;
        (self.part, self.skyline) = (part, skyline);
        self.alive.clear();
        self.cells.clear();
        for cell in 0..b.w * b.h {
            let px = Self::cell(&face, game, cell, (b.w, skyline), &HashMap::new());
            if px[..kw * kh].iter().any(|p| p.1 > 0) {
                self.alive.push(cell);
            }
            self.cells
                .push(blend_cell(&px.map(|p| p.0)[..kw * kh], game.pixels));
        }
        self.face = Some(face);
    }

    /// Пиксели одной клетки со свечением и искрами.
    fn cell(
        face: &Face,
        game: &Game,
        cell: usize,
        (wide, skyline): (usize, usize),
        sparks: &HashMap<(usize, usize), Rgb>,
    ) -> [(Rgb, u8); 8] {
        let (kw, kh) = density(game.pixels);
        let mut px = [((0, 0, 0), 0); 8];
        for (i, slot) in px[..kw * kh].iter_mut().enumerate() {
            let (x, y) = (cell % wide * kw + i % kw, cell / wide * kh + i / kw);
            let (mut color, light) = face.px[y * face.w + x];
            if light > 0 {
                let (t, at) = (game.time, x as f64 / face.w as f64 * 40.0);
                // Факелы над горизонтом дрожат быстро, окна и глаз дышат.
                let wave = if y < skyline {
                    0.14 * (t * 31.0 - y as f64 * 0.9 + at).sin() * (t * 13.0 + at).sin()
                } else {
                    0.13 * (t * 2.1 + at * 0.7).sin() - 0.05
                };
                let wave = (wave * 40.0).round() / 40.0;
                color = scale(color, 1.0 + wave * light as f64 / 255.0);
            }
            if let Some(spark) = sparks.get(&(x, y)) {
                color = *spark;
            }
            *slot = (if game.mono { green(color) } else { color }, light);
        }
        px
    }

    fn cover(&mut self, game: &Game, b: &mut Buffer) {
        self.prepare(game, b);
        let Some(face) = &self.face else { return };
        let (kw, kh) = density(game.pixels);
        let (w, h) = (b.w * kw, b.h * kh);
        let mut sparks = HashMap::new();
        for i in 0..SPARKS {
            let life = 1.6 + (hash(i) % 100) as f64 * 0.012;
            let run = game.time / life + (hash(i + 99) % 100) as f64 * 0.01;
            let (turn, age) = (run as u64, run.fract());
            let chance = hash(i * 7919 + turn);
            let (jx, jy) = JETS[(chance % 4) as usize];
            let side = ((chance >> 8 & 255) as f64 / 255.0 - 0.5) * 0.09;
            let (x, y) = (jx + side * age, jy + 0.05 + 0.24 * age * age + 0.03 * age);
            // Доли картинки переводим в пиксели окна.
            let cut = (SIZE.0 - self.part.0) as f64;
            let x = (x * SIZE.0 as f64 - cut) / self.part.0 as f64 * w as f64;
            let y = y * SIZE.1 as f64 / self.part.1 as f64 * h as f64;
            if x >= 0.0 && (x as usize) < w && (y as usize) < h {
                let at = (x as usize, y as usize);
                let under = face.px[at.1 * w + at.0].0;
                sparks.insert(at, mix((255, 176, 70), under, age));
            }
        }
        for y in 0..b.h {
            for x in 0..b.w {
                b.put(x, y, self.cells[y * b.w + x]);
            }
        }
        let wide = b.w;
        let lit = sparks.keys().map(|(x, y)| y / kh * wide + x / kw);
        for cell in self.alive.iter().copied().chain(lit) {
            let px = Self::cell(face, game, cell, (b.w, self.skyline), &sparks).map(|p| p.0);
            b.put(
                cell % b.w,
                cell / b.w,
                blend_cell(&px[..kw * kh], game.pixels),
            );
        }
    }

    /// Меню поверх картинки, а в паузе поверх уже нарисованной игры.
    pub fn draw(&mut self, menu: &Menu, game: &Game, playing: bool, b: &mut Buffer) {
        if b.w < MIN_SIZE.0 || b.h < MIN_SIZE.1 {
            return ui::cramped(b, MIN_SIZE);
        }
        if playing {
            for y in 0..b.h {
                for x in 0..b.w {
                    let c = b.get(x, y);
                    let (fg, bg) = (scale(c.fg, 0.35), scale(c.bg, 0.35));
                    b.put(x, y, Cell { fg, bg, ..c });
                }
            }
        } else {
            self.cover(game, b);
        }
        let sheet = menu.sheet();
        let at = place(menu, (b.w, b.h), playing);
        let (x, y) = (at.area.x as i64, at.area.y as i64);
        let (w, h) = (at.area.w as i64, at.area.h as i64);
        ui::frame(b, (x, y, w, h), game.mono);
        let middle = x + (w - 2 - sheet.title.chars().count() as i64) / 2;
        ui::plate(b, middle, y, sheet.title, game.mono);
        for (i, line) in sheet.lines.iter().enumerate() {
            let row = y + 2 + (i * at.gap) as i64;
            let text = format!(" {:<1$}", line.text, sheet.wide - 5);
            match line.row {
                Some(r) if r == menu.chosen() && line.on => b.inverse(x + 2, row, &text, HIGH),
                Some(_) if line.on => b.text(x + 2, row, &text, HIGH),
                Some(_) => b.text(x + 2, row, &text, DIM),
                None => b.text(x + 2, row, &text, MID),
            }
        }
        if let Some(show) = at.show {
            let (x, y) = (show.x as i64, show.y as i64);
            ui::frame(b, (x, y, show.w as i64, show.h as i64), game.mono);
            let inside = Area {
                x: show.x + 1,
                y: show.y + 1,
                w: show.w - 2,
                h: show.h - 2,
            };
            self.fitting.draw(game, menu.ship, inside, b);
        }
        if let (Some(at), Some(lines)) = (notice_area(menu, b.w, &at), menu::notice(&menu.news)) {
            let (x, y) = (at.x as i64, at.y as i64);
            ui::frame(b, (x, y, at.w as i64, at.h as i64), game.mono);
            ui::plate(b, x + (at.w as i64 - 12) / 2, y, "ОБНОВЛЕНИЕ", game.mono);
            b.text(x + 2, y + 1, &lines[0], HIGH);
            b.text(x + 2, y + 2, &lines[1], MID);
        }
        let help = match menu.page() {
            Page::Hangar => "Стрелки или W/S выбор │ A/D изменить │ Esc назад",
            Page::Settings => "Стрелки или W/S выбор │ A/D изменить │ Esc назад",
            Page::Address => "Наберите адрес │ Ctrl+V или правая кнопка: вставить │ Esc назад",
            Page::Internet { .. } => {
                "Ctrl+C: скопировать свой код │ Ctrl+V или правая кнопка: вставить │ Esc назад"
            }
            Page::Main => "Стрелки или W/S выбор │ Enter │ M звук",
            _ => "Стрелки или W/S выбор │ Enter │ Esc назад",
        };
        let last = b.h as i64 - 1;
        b.text(0, last, &" ".repeat(b.w), DIM);
        b.text(2, last, help, MID);
        if let Some(track) = menu.track.as_ref().filter(|t| !t.is_empty()) {
            let track = match game.muted {
                true => "звук выключен".to_string(),
                false => format!("♪ {track}"),
            };
            let room = b.w - help.chars().count() - 6;
            let track: String = track.chars().take(room).collect();
            b.text((b.w - track.chars().count() - 2) as i64, last, &track, MID);
        }
    }
}

struct Place {
    area: Area,
    /// Клеток от строки до строки.
    gap: usize,
    /// Окно примерки рядом с меню.
    show: Option<Area>,
}

fn place(menu: &Menu, (w, h): (usize, usize), playing: bool) -> Place {
    let sheet = menu.sheet();
    let n = sheet.lines.len();
    let top = if playing { 0 } else { letter(w) * 4 + 2 };
    let room = h - 1 - top;
    let roomy = matches!(menu.page(), Page::Main | Page::Pause) && n * 2 + 3 <= room;
    let gap = if roomy { 2 } else { 1 };
    let tall = (n - 1) * gap + 5;
    // В тесном окне рамка заходит на название.
    let y = top + room.saturating_sub(tall) / 2;
    let hangar = menu.page() == Page::Hangar;
    // Примерка занимает место справа, поэтому меню сдвигается влево.
    let wide = if hangar { w - 6 } else { sheet.wide };
    let wide = wide.min(sheet.wide + 81);
    let area = Area {
        x: if playing { (w - wide) / 2 } else { 3 },
        y: y.min((h - 1).saturating_sub(tall)),
        w: sheet.wide,
        h: tall,
    };
    let show = hangar.then(|| Area {
        x: area.x + area.w + 1,
        w: wide - area.w - 1,
        // Выше меню: корабль помещается точка в точку.
        y: top.max(1),
        h: h - 1 - top.max(1),
    });
    Place { area, gap, show }
}

/// Уведомление о новой версии: правый верхний угол, если там ничего не открыто.
fn notice_area(menu: &Menu, wide: usize, place: &Place) -> Option<Area> {
    let lines = menu::notice(&menu.news).filter(|_| menu.page() != Page::About)?;
    let w = lines.iter().map(|l| l.chars().count()).max()? + 4;
    let (x, y, h) = (wide.checked_sub(w + 1)?, 1, 4);
    let covers = |a: &Area| a.x + a.w > x && a.y < y + h;
    let free = !covers(&place.area) && !place.show.as_ref().is_some_and(covers);
    free.then_some(Area { x, y, w, h })
}

/// Мышь на уведомлении.
pub fn on_notice(menu: &Menu, view: (usize, usize), aim: (u16, u16), playing: bool) -> bool {
    if view.0 < MIN_SIZE.0 || view.1 < MIN_SIZE.1 {
        return false;
    }
    let (x, y) = (aim.0 as usize, aim.1 as usize);
    notice_area(menu, view.0, &place(menu, view, playing))
        .is_some_and(|a| (a.x..a.x + a.w).contains(&x) && (a.y..a.y + a.h).contains(&y))
}

/// Какая строка под мышью.
pub fn row_at(menu: &Menu, view: (usize, usize), aim: (u16, u16), playing: bool) -> Option<usize> {
    if view.0 < MIN_SIZE.0 || view.1 < MIN_SIZE.1 {
        return None;
    }
    let at = place(menu, view, playing);
    let (x, y) = (aim.0 as usize, aim.1 as usize);
    let inside = (at.area.x + 2..at.area.x + at.area.w - 2).contains(&x);
    let down = y.checked_sub(at.area.y + 2)?;
    let line = (inside && down % at.gap == 0).then_some(down / at.gap)?;
    menu.sheet().lines.get(line)?.row
}
