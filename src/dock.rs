//! Экран верфи: список модулей, стапель с клетками, паспорт корабля. Правила сборки в `yard`.

use crate::config::Config;
use crate::game::Game;
use crate::render::{Slip, MIN_SIZE};
use crate::scenes::Area;
use crate::screen::{Buffer, Rgb};
use crate::ship::Design;
use crate::story::wrap;
use crate::ui::{self, DIM, HIGH, MID};
use crate::yard::{self, Art, Grid, Part, Specs};
use crossterm::event::{KeyCode, MouseButton, MouseEventKind};

const WARN: Rgb = (255, 134, 40);
/// Шагов назад.
const UNDO: usize = 200;

/// Чем закончилось нажатие.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Leave,
    Build { ship: usize, art: Art },
    Paint,
}

/// Кошелёк кампании. Вне кампании чертежи ничего не стоят.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Purse {
    pub trophies: u32,
    pub invested: u32,
}

pub struct Dock {
    cfg: Config,
    pub ship: usize,
    /// Посреди игры корабль меняют в самой игре.
    fixed: bool,
    purse: Option<Purse>,
    parts: Vec<Part>,
    part: usize,
    pub grid: Grid,
    old: Vec<Grid>,
    /// С чего начали: с этим сравнивается паспорт.
    start: Art,
    cursor: (usize, usize),
    mirror: bool,
    pub note: String,
    /// Esc нажат, но чертёж не собран: второй Esc бросает его.
    leaving: bool,
    pub faults: Vec<String>,
    was: Specs,
    now: Specs,
    dearer: i64,
    price: u32,
    /// Что-то поменялось: щелчок.
    pub clicked: bool,
}

/// Где что на экране.
struct Lay {
    left: Area,
    mid: Area,
    right: Area,
    /// Клеток терминала в клетке стапеля.
    cell: (usize, usize),
    /// Угол стапеля.
    at: (usize, usize),
}

/// Строк над списком модулей.
const LIST_TOP: usize = 2;

impl Dock {
    /// `designs`: чертёж этого корабля, если он есть.
    pub fn new(
        cfg: &Config,
        ship: usize,
        design: Option<&Art>,
        fixed: bool,
        purse: Option<Purse>,
    ) -> Dock {
        let base = &cfg.ships[ship];
        let grid = Grid::new(base, design.unwrap_or(&Art::new()));
        let mut dock = Dock {
            parts: yard::parts(base, cfg),
            cfg: cfg.clone(),
            ship,
            fixed,
            purse,
            part: 0,
            cursor: (grid.w / 2, grid.h / 2),
            start: grid.art(),
            grid,
            old: Vec::new(),
            mirror: true,
            note: String::new(),
            leaving: false,
            faults: Vec::new(),
            was: Specs::default(),
            now: Specs::default(),
            dearer: 0,
            price: 0,
            clicked: false,
        };
        dock.measure();
        dock.was = dock.now.clone();
        dock
    }

    fn measure(&mut self) {
        let (base, art) = (&self.cfg.ships[self.ship], self.grid.art());
        self.faults = if art.is_empty() {
            vec!["Стапель пуст".into()]
        } else {
            yard::faults(base, &art, &self.cfg)
        };
        self.now = if art.is_empty() {
            Specs::default()
        } else {
            yard::specs(&yard::build(base, &art, &self.cfg), &self.cfg)
        };
        self.dearer = yard::dearer(base, &art, &self.cfg);
        self.price = yard::surcharge(base, &art, &self.cfg);
    }

    /// Меняет стапель и помнит, как было.
    fn edit(&mut self, act: impl FnOnce(&mut Grid)) {
        let before = self.grid.clone();
        act(&mut self.grid);
        self.leaving = false;
        self.note.clear();
        if self.grid != before {
            self.old.push(before);
            if self.old.len() > UNDO {
                self.old.remove(0);
            }
            self.clicked = true;
            self.measure();
        }
    }

    /// Ставит выбранный модуль или убирает то, что под курсором.
    fn brush(&mut self, put: bool) {
        let (x, y) = self.cursor;
        let part = &self.parts[self.part];
        let (glyph, size, mirror) = (part.glyph, part.size, self.mirror);
        let long: Vec<char> = (self.parts.iter().filter(|p| p.size > 1))
            .map(|p| p.glyph)
            .collect();
        self.edit(|g| {
            let other = g.w - 1 - x;
            for x in [Some(x), mirror.then_some(other)].into_iter().flatten() {
                if put {
                    g.put(x, y, glyph, size, |c| long.contains(&c));
                } else {
                    g.erase(x, y, |c| long.contains(&c));
                }
            }
        });
    }

    fn pick(&mut self, step: usize) {
        self.part = (self.part + step) % self.parts.len();
        self.clicked = true;
    }

    fn walk(&mut self, dx: i64, dy: i64) {
        let go = |v: usize, d: i64, n: usize| (v as i64 + d).clamp(0, n as i64 - 1) as usize;
        self.cursor = (
            go(self.cursor.0, dx, self.grid.w),
            go(self.cursor.1, dy, self.grid.h),
        );
    }

    fn turn_ship(&mut self, step: usize) {
        if self.fixed {
            self.note = "Другой корабль выбирают в игре клавишей Tab".into();
        } else if self.changed() {
            self.note = "Сначала соберите этот корабль (Enter) или верните как было (Z)".into();
        } else {
            self.ship = (self.ship + step) % self.cfg.ships.len();
            // Чертёж другого корабля подставит тот, кто хранит чертежи.
            self.clicked = true;
        }
    }

    fn changed(&self) -> bool {
        self.grid.art() != self.start
    }

    fn finish(&mut self) -> Option<Done> {
        if let Some(fault) = self.faults.first() {
            self.note = fault.clone();
            return None;
        }
        if let Some(p) = self.purse {
            let have = p.trophies + p.invested;
            if self.price > have {
                self.note = format!("Не хватает трофеев: {}", self.price - have);
                return None;
            }
        }
        Some(Done::Build {
            ship: self.ship,
            art: self.grid.art(),
        })
    }

    /// `fresh`: клавишу нажали только что, а не держат.
    pub fn press(&mut self, code: KeyCode, fresh: bool) -> Option<Done> {
        let key = match code {
            KeyCode::Char(c) => c.to_lowercase().next().unwrap_or(c),
            KeyCode::Up => 'w',
            KeyCode::Down => 's',
            KeyCode::Left => 'a',
            KeyCode::Right => 'd',
            KeyCode::Backspace | KeyCode::Delete => 'x',
            _ if !fresh => return None,
            KeyCode::Tab => {
                self.turn_ship(1);
                return None;
            }
            KeyCode::BackTab => {
                self.turn_ship(self.cfg.ships.len() - 1);
                return None;
            }
            KeyCode::Enter => return self.finish(),
            KeyCode::Esc => {
                if !self.changed() || self.leaving {
                    return Some(Done::Leave);
                }
                self.leaving = true;
                self.note = "Чертёж не собран. Enter собрать, Esc ещё раз: бросить".into();
                return None;
            }
            _ => return None,
        };
        let last = self.parts.len() - 1;
        match key {
            'w' | 'ц' => self.walk(0, -1),
            's' | 'ы' => self.walk(0, 1),
            'a' | 'ф' => self.walk(-1, 0),
            'd' | 'в' => self.walk(1, 0),
            ' ' => self.brush(true),
            'x' | 'ч' => self.brush(false),
            'q' | 'й' => self.pick(last),
            'e' | 'у' => self.pick(1),
            'z' | 'я' => {
                if let Some(old) = self.old.pop() {
                    self.grid = old;
                    self.note.clear();
                    self.clicked = true;
                    self.measure();
                }
            }
            'm' | 'ь' if fresh => self.mirror = !self.mirror,
            'r' | 'к' if fresh => {
                let stock = Grid::new(&self.cfg.ships[self.ship], &[]);
                self.edit(|g| *g = stock);
            }
            'c' | 'с' if fresh => return Some(Done::Paint),
            _ => {}
        }
        None
    }

    pub fn mouse(&mut self, kind: MouseEventKind, view: (usize, usize), aim: (u16, u16)) {
        if view.0 < MIN_SIZE.0 || view.1 < MIN_SIZE.1 {
            return;
        }
        let l = self.lay(view);
        let (x, y) = (aim.0 as usize, aim.1 as usize);
        let last = self.parts.len() - 1;
        match kind {
            MouseEventKind::ScrollUp => return self.pick(last),
            MouseEventKind::ScrollDown => return self.pick(1),
            _ => {}
        }
        if (l.left.x..l.left.x + l.left.w).contains(&x) {
            let row = y.checked_sub(l.left.y + LIST_TOP);
            let row = row.filter(|&r| r < self.parts.len());
            if let (MouseEventKind::Down(MouseButton::Left), Some(row)) = (kind, row) {
                self.part = row;
                self.clicked = true;
            }
            return;
        }
        let (Some(dx), Some(dy)) = (x.checked_sub(l.at.0), y.checked_sub(l.at.1)) else {
            return;
        };
        let cell = (dx / l.cell.0, dy / l.cell.1);
        if cell.0 >= self.grid.w || cell.1 >= self.grid.h {
            return;
        }
        let moved = cell != self.cursor;
        self.cursor = cell;
        match kind {
            MouseEventKind::Down(MouseButton::Left) => self.brush(true),
            MouseEventKind::Down(MouseButton::Right) => self.brush(false),
            // Тянем только на новую клетку: иначе отмена полна пустых шагов.
            MouseEventKind::Drag(MouseButton::Left) if moved => self.brush(true),
            MouseEventKind::Drag(MouseButton::Right) if moved => self.brush(false),
            _ => {}
        }
    }

    fn lay(&self, (w, h): (usize, usize)) -> Lay {
        let (lw, rw) = if w >= 130 { (32, 36) } else { (28, 30) };
        let tall = h - 2;
        let area = |x, w| Area {
            x,
            y: 0,
            w,
            h: tall,
        };
        let mid = area(lw, w - lw - rw);
        // Самая крупная клетка, при которой стапель помещается.
        let fits =
            |c: &&(usize, usize)| self.grid.w * c.0 <= mid.w - 2 && self.grid.h * c.1 <= mid.h - 2;
        let cell = *[(4, 4), (2, 2), (1, 1)]
            .iter()
            .find(fits)
            .unwrap_or(&(1, 1));
        let at = (
            mid.x + (mid.w - self.grid.w * cell.0) / 2,
            mid.y + (mid.h - self.grid.h * cell.1) / 2,
        );
        Lay {
            left: area(0, lw),
            mid,
            right: area(w - rw, rw),
            cell,
            at,
        }
    }

    pub fn draw(&self, game: &Game, slip: &mut Slip, b: &mut Buffer) {
        if b.w < MIN_SIZE.0 || b.h < MIN_SIZE.1 {
            return ui::cramped(b, MIN_SIZE);
        }
        ui::blank(b);
        let l = self.lay((b.w, b.h));
        let base = &self.cfg.ships[self.ship];
        let other = if self.fixed {
            ""
        } else {
            " (Tab: другой)"
        };
        for (a, title) in [
            (&l.left, "МОДУЛИ".to_string()),
            (
                &l.mid,
                format!("ВЕРФЬ: {}{other}", base.name.to_uppercase()),
            ),
            (&l.right, "ПАСПОРТ".into()),
        ] {
            let (x, y, w, h) = (a.x as i64, a.y as i64, a.w as i64, a.h as i64);
            ui::frame(b, (x, y, w, h), game.mono);
            let middle = x + (w - 2 - title.chars().count() as i64) / 2;
            ui::plate(b, middle, y, &title, game.mono);
        }

        let design = Design::new(&yard::build(base, &self.grid.sheet(), &self.cfg), &self.cfg);
        let part = &self.parts[self.part];
        let mut ghost: Vec<_> = (self.grid.span(self.cursor.0, part.size))
            .map(|x| (x, self.cursor.1))
            .collect();
        if self.mirror {
            let twin: Vec<_> = ghost.iter().map(|c| (self.grid.w - 1 - c.0, c.1)).collect();
            ghost.extend(twin);
        }
        let marks = self.grid.centers(&design);
        let at = Area {
            x: l.at.0,
            y: l.at.1,
            w: self.grid.w * l.cell.0,
            h: self.grid.h * l.cell.1,
        };
        slip.draw(
            game,
            design,
            at,
            (self.grid.w, self.grid.h),
            &ghost,
            marks,
            b,
        );

        self.list(&l.left, b);
        self.passport(&l.right, b);

        let last = b.h as i64 - 1;
        let blank = " ".repeat(b.w);
        b.text(0, last - 1, &blank, DIM);
        b.text(0, last, &blank, DIM);
        let note = match self.faults.first() {
            _ if !self.note.is_empty() => &self.note,
            Some(fault) => fault,
            None => "",
        };
        let note: String = note.chars().take(b.w - 4).collect();
        b.centered(last - 1, &note, WARN);
        let mirror = if self.mirror { "есть" } else { "нет" };
        let help = if b.w >= 140 {
            format!("Мышь или WASD │ ЛКМ, Пробел ставить │ ПКМ, X убрать │ Колесо, Q/E модуль │ M зеркало: {mirror} │ Z отмена │ R завод │ C краска │ Enter собрать")
        } else {
            "ЛКМ/Пробел ставить  ПКМ/X убрать  Q/E модуль  M зеркало  Z назад  R завод  C краска  Enter собрать".to_string()
        };
        let help: String = help.chars().take(b.w - 2).collect();
        b.text(1, last, &help, MID);
    }

    fn list(&self, a: &Area, b: &mut Buffer) {
        let (x, w) = (a.x as i64 + 2, a.w - 4);
        b.text(x, a.y as i64 + 1, &format!("{:<1$}цена", "", w - 4), DIM);
        for (i, p) in self.parts.iter().enumerate() {
            let price = p.price * p.size as f64;
            let name: String = p.name.chars().take(w - 5).collect();
            let room = w - 5;
            let line = format!("{name:<room$}{price:>4.0} ");
            let y = (a.y + LIST_TOP + i) as i64;
            if i == self.part {
                b.inverse(x, y, &line, HIGH);
            } else {
                b.text(x, y, &line, MID);
            }
        }
        let top = a.y + LIST_TOP + self.parts.len() + 1;
        let room = (a.y + a.h - 1).saturating_sub(top);
        let about = wrap(&self.parts[self.part].about, w);
        for (i, line) in about.iter().take(room).enumerate() {
            b.text(x, (top + i) as i64, line, HIGH);
        }
    }

    fn passport(&self, a: &Area, b: &mut Buffer) {
        let (x, w) = (a.x as i64 + 2, a.w - 4);
        let (n, o) = (&self.now, &self.was);
        // Последнее: больше это лучше или хуже.
        let rows = [
            ("Масса, т", n.mass, o.mass, 0, -1.0),
            ("Тяга к весу", n.lift, o.lift, 2, 1.0),
            ("Скорость, м/с", n.speed, o.speed, 0, 1.0),
            ("Разгон вбок", n.side, o.side, 1, 1.0),
            ("Прочность", n.armour, o.armour, 0, 1.0),
            ("Висит, с", n.hover, o.hover, 0, 1.0),
            ("Орудий", n.guns as f64, o.guns as f64, 0, 1.0),
            ("Урон в секунду", n.fire, o.fire, 0, 1.0),
            ("Ракет", n.missiles as f64, o.missiles as f64, 0, 1.0),
            ("Щит", n.shield, o.shield, 0, 1.0),
            ("Ремонт в сек", n.repair, o.repair, 0, 1.0),
        ];
        let mut y = a.y as i64 + 2;
        for (name, now, was, digits, good) in rows {
            let gap = now - was;
            b.text(x, y, &format!("{name:<15}{now:>5.digits$}"), HIGH);
            if gap.abs() >= 0.5 * 0.1f64.powi(digits as i32) {
                let color = if gap * good > 0.0 { MID } else { WARN };
                let text = format!("{gap:+.digits$}");
                b.text(x + 21, y, &format!("{text:>5}"), color);
            }
            y += 1;
        }
        y += 1;
        let allowance = self.cfg.yard.allowance;
        b.text(
            x,
            y,
            &format!("{:<15}{:>+5}", "Дороже завода", self.dearer),
            HIGH,
        );
        b.text(
            x,
            y + 1,
            &format!("{:<15}{allowance:>5}", "Из них даром"),
            MID,
        );
        y += 2;
        if let Some(p) = self.purse {
            let have = p.trophies + p.invested;
            let ink = if self.price > have { WARN } else { HIGH };
            b.text(x, y, &format!("{:<15}{:>5}", "Доплата", self.price), ink);
            b.text(x, y + 1, &format!("{:<15}{have:>5}", "Есть трофеев"), MID);
            y += 2;
        }
        y += 1;
        b.text(x, y, "+", (255, 220, 60));
        b.text(x + 2, y, "центр масс", DIM);
        b.text(x + 14, y, "+", (90, 210, 255));
        b.text(x + 16, y, "тяга", DIM);
        y += 2;
        let bottom = (a.y + a.h - 1) as i64;
        let texts: Vec<(String, Rgb)> = match self.faults.is_empty() {
            true => vec![("Корабль готов: Enter".into(), HIGH)],
            false => self.faults.iter().map(|f| (f.clone(), WARN)).collect(),
        };
        for (text, ink) in texts {
            for line in wrap(&text, w) {
                if y < bottom {
                    b.text(x, y, &line, ink);
                    y += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT;

    fn dock(purse: Option<Purse>) -> Dock {
        let cfg = Config::parse(DEFAULT).unwrap();
        Dock::new(&cfg, 1, None, false, purse)
    }
    fn choose(d: &mut Dock, glyph: char) {
        while d.parts[d.part].glyph != glyph {
            d.press(KeyCode::Char('e'), false);
        }
    }

    #[test]
    fn mirrored_edit_undo_and_build() {
        let mut d = dock(None);
        let stock = d.grid.art();
        // Орудия «Молот» на оба борта верхней палубы.
        choose(&mut d, 'c');
        let row = (0..d.grid.h)
            .find(|&y| d.grid.sheet()[y].contains('^'))
            .unwrap();
        let left = d.grid.sheet()[row].find('^').unwrap();
        d.cursor = (left - 1, row);
        d.press(KeyCode::Char(' '), true);
        let line = d.grid.sheet()[row].trim().to_string();
        assert!(line.starts_with("cc^") && line.ends_with("^cc"), "{line}");
        assert!(
            d.faults.is_empty() && d.now.guns == d.was.guns + 2,
            "{:?}",
            d.faults
        );
        assert!(d.now.lift < d.was.lift && d.dearer > 0);
        let built = d.press(KeyCode::Enter, true);
        assert!(matches!(built, Some(Done::Build { ship: 1, art }) if art != stock));
        // Не собрано: первый Esc предупреждает.
        assert_eq!(d.press(KeyCode::Esc, true), None);
        assert_eq!(d.press(KeyCode::Esc, true), Some(Done::Leave));
        d.press(KeyCode::Char('я'), false);
        assert_eq!(d.grid.art(), stock);
        assert_eq!(d.press(KeyCode::Esc, true), Some(Done::Leave));
        // Без двигателей не выпустят.
        d.press(KeyCode::Char('r'), true);
        for y in 0..d.grid.h {
            for x in 0..d.grid.w {
                if d.grid.get(x, y) == 'V' {
                    d.cursor = (x, y);
                    d.press(KeyCode::Char('x'), false);
                }
            }
        }
        assert_eq!(d.press(KeyCode::Enter, true), None);
        assert!(d.note.contains("двигатель"));
    }

    #[test]
    fn poor_player_is_told_the_price() {
        let mut d = dock(Some(Purse {
            trophies: 5,
            invested: 0,
        }));
        choose(&mut d, 'S');
        d.cursor = (d.grid.w / 2 - 2, d.grid.h / 2);
        d.press(KeyCode::Char(' '), true);
        d.walk(-1, 0);
        d.press(KeyCode::Char(' '), true);
        d.walk(-1, 0);
        d.press(KeyCode::Char(' '), true);
        assert!(d.price > 5, "{}", d.price);
        // Двигателей под такой вес могло не хватить: цену всё равно проверяют.
        d.faults.clear();
        assert_eq!(d.press(KeyCode::Enter, true), None);
        assert!(d.note.contains("трофеев"), "{}", d.note);
    }

    #[test]
    fn mouse_paints_the_cell_under_it() {
        for view in [(100, 30), (150, 45), (240, 70)] {
            let mut d = dock(None);
            choose(&mut d, 'H');
            let l = d.lay(view);
            assert!(l.at.0 + d.grid.w * l.cell.0 < l.right.x);
            assert!(l.left.y + LIST_TOP + d.parts.len() + 4 < l.left.y + l.left.h);
            let aim = ((l.at.0 + 3 * l.cell.0) as u16, (l.at.1 + l.cell.1) as u16);
            d.mouse(MouseEventKind::Down(MouseButton::Left), view, aim);
            assert_eq!((d.cursor, d.grid.get(3, 1)), ((3, 1), 'H'));
            assert_eq!(d.grid.get(d.grid.w - 4, 1), 'H');
            d.mouse(MouseEventKind::Down(MouseButton::Right), view, aim);
            assert_eq!(d.grid.get(3, 1), ' ');
            let row = (3, (l.left.y + LIST_TOP + 2) as u16);
            d.mouse(MouseEventKind::Down(MouseButton::Left), view, row);
            assert_eq!(d.part, 2);
        }
    }
}
