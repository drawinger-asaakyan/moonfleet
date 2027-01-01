//! Отрисовка мостика: комната, космос за окнами, спрайты, свет и панель разговора.
//!
//! Всё рисуется на холсте в родных точках картинки и только потом ложится в клетки, поэтому
//! пиксели остаются ровными. Камера дробная, но на экран попадает целым числом точек.

use super::lines::{self, Voice};
use super::{ease, speaker, typed_lines, Chat, Deck, Face, Look, Pick, Spot, LOVE, ROOM, STRIDE};
use crate::canvas::{blend_cell, density, glow, mix, scale, Canvas};
use crate::effects::hash;
use crate::render::MIN_SIZE;
use crate::scenes::{face_size, green, Area, Props, Show};
use crate::screen::{Buffer, Rgb, SCAN};
use crate::story::Who;
use crate::ui::{self, DIM, HIGH, MID};

/// Картинки готовит `art/bridge.py`: комната, пейзаж, герой, экипаж. На точку цвет и признак:
/// 0 пусто, 1 обычная, 2-127 ровно светится, 128-255 дрожит, как огонь.
static ART: &[u8] = include_bytes!("../../assets/bridge.bin");
const MOON: (usize, usize) = (503, 104);
const HERO: (usize, usize) = (36, 46);
const CREW: (usize, usize) = (64, 64);
const HERO_FRAMES: usize = 18;
const ROOM_AT: usize = 0;
const MOON_AT: usize = ROOM_AT + ROOM.0 * ROOM.1 * 4;
const HERO_AT: usize = MOON_AT + MOON.0 * MOON.1 * 4;
const CREW_AT: usize = HERO_AT + HERO.0 * HERO.1 * 4 * HERO_FRAMES;

const WARM: Rgb = (255, 176, 88);
const CYAN: Rgb = (60, 220, 230);
const FOE: Rgb = (255, 122, 92);

/// Свет в комнате: где, радиус, цвет, сила, дрожит ли.
struct Lamp {
    at: (i64, i64),
    r: i64,
    color: Rgb,
    power: f64,
    fire: bool,
}

const fn lamp(x: i64, y: i64, r: i64, color: Rgb, power: f64, fire: bool) -> Lamp {
    Lamp {
        at: (x, y),
        r,
        color,
        power,
        fire,
    }
}

const LAMPS: [Lamp; 10] = [
    lamp(19, 44, 38, WARM, 0.34, true),
    lamp(196, 50, 38, WARM, 0.34, true),
    lamp(496, 50, 38, WARM, 0.34, true),
    lamp(645, 42, 38, WARM, 0.34, true),
    lamp(574, 40, 20, WARM, 0.26, true),
    lamp(553, 118, 15, WARM, 0.24, true),
    lamp(566, 124, 17, WARM, 0.26, true),
    lamp(620, 88, 16, WARM, 0.24, true),
    lamp(78, 99, 62, CYAN, 0.2, false),
    lamp(505, 104, 40, CYAN, 0.16, false),
];

fn texel(at: usize, w: usize, x: usize, y: usize) -> (Rgb, u8) {
    let i = at + (y * w + x) * 4;
    ((ART[i], ART[i + 1], ART[i + 2]), ART[i + 3])
}

/// Плавный шум от 0 до 1: дрожание огня.
fn flicker(t: f64, id: u64) -> f64 {
    let at = |i: f64| (hash(i as u64 * 131 + id) % 1000) as f64 / 1000.0;
    let i = t.floor();
    at(i) + (at(i + 1.0) - at(i)) * (t - i)
}

/// Картинка фигуры и как её показать.
struct Sprite {
    at: usize,
    size: (usize, usize),
    /// Середина ступней на полу.
    feet: (i64, i64),
    /// Точек над полом.
    lift: i64,
    flip: bool,
    /// Вдох: верх опускается на точку.
    breath: bool,
    /// Зажмуренные светящиеся глаза героя.
    shut: bool,
}

impl Sprite {
    /// Точка в кадре `x`, `y` на экране, с учётом вдоха и поворота.
    fn get(&self, x: i64, y: i64) -> Option<(Rgb, u8)> {
        let (w, h) = (self.size.0 as i64, self.size.1 as i64);
        let waist = h * 3 / 4;
        let y = if self.breath && y <= waist { y - 1 } else { y };
        if !(0..w).contains(&x) || !(0..h).contains(&y) {
            return None;
        }
        let x = if self.flip { w - 1 - x } else { x };
        let (color, kind) = texel(self.at, self.size.0, x as usize, y as usize);
        // Закрытый глаз: тонкая полоска вместо огонька.
        if self.shut && kind > 1 && (10..40).contains(&y) && y != 20 {
            return Some(((34, 26, 34), 1));
        }
        (kind > 0).then_some((color, kind))
    }
    fn corner(&self) -> (i64, i64) {
        let (w, h) = (self.size.0 as i64, self.size.1 as i64);
        (self.feet.0 - w / 2, self.feet.1 - h - self.lift)
    }
}

/// Значок в пузыре над головой.
const TALK: [&str; 5] = [".......", ".......", "#..#..#", ".......", "......."];
const HEART: [&str; 5] = [".#...#.", "###.###", ".#####.", "..###..", "...#..."];
const LOOK: [&str; 5] = ["...#...", "...#...", "...#...", ".......", "...#..."];

/// Холст и то, что не меняется от кадра к кадру.
#[derive(Default)]
pub struct Brush {
    props: Props,
    c: Canvas,
    /// Левый верхний угол экрана в комнате.
    corner: (i64, i64),
    /// Во сколько раз увеличено.
    zoom: usize,
    last: f64,
}

/// Увеличение в целое число раз, чтобы точки оставались квадратными.
fn zoom(view: (usize, usize)) -> usize {
    (view.0 * 2 / 300).min(view.1 * 4 / 180).max(1)
}

/// Строк в панели разговора.
fn panel(h: usize) -> usize {
    if h >= 40 {
        12
    } else {
        10
    }
}

/// Портрет и место для слов.
struct Lay {
    top: usize,
    face: Area,
    x: usize,
    w: usize,
}

fn lay((w, h): (usize, usize), left: bool) -> Lay {
    let rows = panel(h);
    let (fw, fh) = face_size((rows + 6).min(h / 2), w / 3);
    let top = h - rows;
    let face = Area {
        x: if left { 2 } else { w - fw - 2 },
        y: h - 1 - fh,
        w: fw,
        h: fh,
    };
    let wide = (w - fw - 8).min(84);
    Lay {
        top,
        face,
        x: if left { fw + 5 } else { w - fw - 5 - wide },
        w: wide,
    }
}

/// Какой вопрос под мышью.
pub fn row_at(chat: &Chat, view: (usize, usize), aim: (u16, u16)) -> Option<usize> {
    let l = lay(view, speaker(chat).left());
    let inside = (l.x..l.x + l.w).contains(&(aim.0 as usize));
    (aim.1 as usize).checked_sub(l.top + 2).filter(|_| inside)
}

impl Brush {
    /// Точка комнаты под клеткой экрана.
    pub fn world(&self, view: (usize, usize), aim: (u16, u16)) -> Option<(f64, f64)> {
        let (x, y) = (aim.0 as usize, aim.1 as usize);
        if self.zoom == 0 || x >= view.0 || y >= view.1 {
            return None;
        }
        let z = self.zoom;
        let x = ((x * 2 + 1) / z) as i64 + self.corner.0;
        let y = ((y * 4 + 2) / z) as i64 + self.corner.1;
        Some((x as f64, y as f64))
    }

    #[cfg(test)]
    pub fn screen(&self, _view: (usize, usize), at: (f64, f64)) -> (u16, u16) {
        let x = (at.0 as i64 - self.corner.0) * self.zoom as i64 / 2;
        let y = (at.1 as i64 - self.corner.1) * self.zoom as i64 / 4;
        (x as u16, y as u16)
    }

    /// Камера догоняет героя, в разговоре встаёт между собеседниками и выше панели.
    fn follow(&mut self, d: &mut Deck, (w, h): (usize, usize), covered: f64) {
        let (w, h) = (w as f64, h as f64 - covered);
        let mut to = (d.pos.0 + d.vel.0 * 0.3, d.pos.1);
        if let Some(chat) = &d.chat {
            let other = d.place(match chat.say().who {
                Voice::Crew(Who::Heretek) => Spot::Crew(Who::Heretek),
                Voice::Crew(who) if !chat.picking => Spot::Crew(who),
                _ => chat.with,
            });
            to = ((to.0 + other.0) / 2.0, (to.1 + other.1) / 2.0);
        }
        // Голограмма висит высоко, остальным хватает места над головой.
        let call = (d.chat.as_ref()).is_some_and(|c| c.with == Spot::Crew(Who::Heretek));
        let lift = if call { 0.75 } else { 0.7 };
        let fit = |want: f64, room: f64, size: f64| {
            if size >= room {
                (room - size) / 2.0
            } else {
                want.clamp(0.0, room - size)
            }
        };
        let x = fit(to.0 - w / 2.0, ROOM.0 as f64, w);
        let y = fit(to.1 - 24.0 - h * lift, ROOM.1 as f64, h);
        let dt = (d.time - self.last).clamp(0.0, 0.1);
        self.last = d.time;
        let cam = match d.camera {
            None => (x, y),
            Some(old) => (ease(old.0, x, 5.0, dt), ease(old.1, y, 5.0, dt)),
        };
        d.camera = Some(cam);
        // Отступ от героя округляется отдельно: на ровном ходу он постоянный и фигура не дрожит.
        let snap = |cam: f64, hero: f64| hero.round() as i64 + (cam - hero).round() as i64;
        self.corner = (snap(cam.0, d.pos.0), snap(cam.1, d.pos.1));
    }

    pub fn draw(&mut self, d: &mut Deck, look: Look, b: &mut Buffer) {
        if b.w < MIN_SIZE.0 || b.h < MIN_SIZE.1 {
            return ui::cramped(b, MIN_SIZE);
        }
        self.zoom = zoom((b.w, b.h));
        let z = self.zoom;
        let size = ((b.w * 2).div_ceil(z), (b.h * 4).div_ceil(z));
        // Панель выезжает с замедлением.
        let out = 1.0 - (1.0 - d.slide).powi(3);
        let rows = (panel(b.h) as f64 * out).round() as usize;
        self.follow(d, size, (rows * 4 / z) as f64);
        self.c.reset(size.0, size.1, (4, 4, 7));
        // Свет и механизмы живут на 12 кадрах в секунду, как нарисованная анимация.
        let t = (d.time * 12.0).floor() / 12.0;
        self.room(d, t);
        self.figures(d, look, t);
        self.hologram(d, look, t);
        self.lights(t);
        self.air(t);
        self.signs(d);
        self.fore();
        self.cells(look, b);
        self.words(d, look, rows, b);
    }

    /// Точка комнаты на холсте.
    fn dot(&mut self, x: i64, y: i64, f: impl FnOnce(Rgb) -> Rgb) {
        let (cx, cy) = self.corner;
        self.c.edit(x - cx, y - cy, f);
    }

    fn room(&mut self, d: &Deck, t: f64) {
        let (cx, cy) = self.corner;
        let sweep = (t * 22.0) as i64 % 90;
        let turn = d.spun;
        for sy in 0..self.c.h as i64 {
            let y = sy + cy;
            if !(0..ROOM.1 as i64).contains(&y) {
                continue;
            }
            // Голограмма проектора подрагивает строками.
            let torn = hash((t * 12.0) as u64 * 97 + y as u64 / 3).is_multiple_of(40) as i64;
            for sx in 0..self.c.w as i64 {
                let x = sx + cx;
                if !(0..ROOM.0 as i64).contains(&x) {
                    continue;
                }
                let ghost = (478..536).contains(&x) && (70..124).contains(&y);
                let from = if ghost { x + torn } else { x };
                let (mut color, mut kind) = texel(ROOM_AT, ROOM.0, from as usize, y as usize);
                if kind == 0 {
                    color = self.space(x, y, t);
                    kind = 1;
                }
                let color = match kind {
                    1 if turn > 0.0 && helm(x, y) => {
                        let (x, y) = spin(x, y, turn);
                        let (color, kind) = texel(ROOM_AT, ROOM.0, x as usize, y as usize);
                        if kind == 0 {
                            self.space(x, y, t)
                        } else {
                            color
                        }
                    }
                    1 => color,
                    2..=127 => {
                        // Волна света снизу вверх, на экранах бежит строка развёртки.
                        let wave = 0.9 + 0.16 * (t * 2.6 + y as f64 * 0.16).sin();
                        let scan = if (y + sweep) % 30 == 0 { 1.3 } else { 1.0 };
                        let hush = if ghost { 1.0 - d.call * 0.85 } else { 1.0 };
                        scale(color, wave * scan * hush)
                    }
                    _ => scale(color, 0.86 + 0.24 * flicker(t * 8.0, x as u64 / 24)),
                };
                self.c.set(sx, sy, color);
            }
        }
    }

    /// Вид из окна: звёзды почти неподвижны, луна внизу плывёт быстрее.
    fn space(&self, x: i64, y: i64, t: f64) -> Rgb {
        let cam = self.corner.0;
        let sway = (t * 0.5).sin() * 1.6;
        let u = (x - cam / 2) as f64 + t * 5.0;
        let v = y as f64 - 57.0 + sway;
        let mut color = None;
        if (0.0..MOON.1 as f64).contains(&v) {
            let u = (u as i64).rem_euclid(MOON.0 as i64) as usize;
            let (c, kind) = texel(MOON_AT, MOON.0, u, v as usize);
            if kind >= 128 {
                color = Some(scale(c, 0.85 + 0.3 * flicker(t * 5.0, u as u64 / 9)));
            } else if kind > 0 {
                color = Some(c);
            }
        }
        let color = color.unwrap_or_else(|| {
            let sx = x - cam * 7 / 10;
            let (dx, dy) = ((sx - 226) as f64, y as f64 - 60.0 + sway);
            let r = dx.hypot(dy) / 21.0;
            if r < 1.0 {
                return planet(dx, dy, r);
            }
            let sky = mix((7, 7, 20), (38, 18, 52), (y as f64 - 40.0) / 65.0);
            // Тонкое кольцо по наклонной.
            let ring = (dx * 0.28 + dy).abs();
            if ring < 1.0 && dx.abs() < 34.0 {
                return (128, 100, 84);
            }
            let id = hash(sx as u64 * 7919 + y as u64);
            if id.is_multiple_of(97) {
                let shine = 0.35 + 0.65 * flicker(t * 2.0, id >> 8);
                return mix(sky, (226, 226, 255), shine * (id >> 20 & 3) as f64 / 3.0);
            }
            sky
        });
        // Косые блики на стекле.
        let glare = (x + y).rem_euclid(74);
        if glare < 9 || glare == 12 {
            return glow(color, (70, 80, 110), 0.16);
        }
        color
    }

    fn figures(&mut self, d: &Deck, look: Look, t: f64) {
        let mut all: Vec<Sprite> = d
            .crew
            .iter()
            .map(|mate| {
                let slot = mate.who as usize * 4 + look.looks[mate.who as usize] as usize;
                let shut = d.blink(slot as u64 + 3);
                let hover = mate.who == Who::Skull;
                // Картинка капитана и КИРа смотрит вправо, Ириды влево.
                let right = mate.who != Who::Iris;
                let beat = t * 1.9 + slot as f64;
                Sprite {
                    at: CREW_AT + (slot * 2 + shut as usize) * CREW.0 * CREW.1 * 4,
                    size: CREW,
                    feet: (mate.at.0.round() as i64, mate.at.1.round() as i64),
                    lift: if hover {
                        9 + (t * 2.2).sin().round() as i64
                    } else {
                        0
                    },
                    flip: mate.right != right,
                    breath: !hover && beat.sin() > 0.35,
                    shut: false,
                }
            })
            .collect();
        let moving = d.vel != (0.0, 0.0);
        let row = match d.face {
            Face::Side => 0,
            Face::Front => 1,
            Face::Back => 2,
        };
        // В третьем кадре ноги рядом: в нём герой и стоит.
        let step = if moving {
            (d.way / STRIDE) as usize % 6
        } else {
            2
        };
        let feet = (d.pos.0.round() as i64, d.pos.1.round() as i64);
        all.push(Sprite {
            at: HERO_AT + (row * 6 + step) * HERO.0 * HERO.1 * 4,
            size: HERO,
            feet,
            lift: 0,
            flip: d.face == Face::Side && !d.right,
            breath: !moving && (t * 2.4).sin() > 0.3,
            shut: d.face != Face::Back && d.blink(0),
        });
        for s in &all {
            self.mirror(s);
        }
        for s in &all {
            self.shadow(s);
        }
        // Кто ближе к зрителю, тот поверх.
        all.sort_by_key(|s| s.feet.1);
        for s in &all {
            self.sprite(s);
            if d.mug && s.size == HERO {
                let side = if s.flip { -1 } else { 1 };
                let out = if d.face == Face::Side { 13 } else { 15 };
                if d.face != Face::Back {
                    self.mug(feet.0 + side * out - 2, feet.1 - 17, t);
                }
            }
        }
    }

    /// Отражение в натёртом полу.
    fn mirror(&mut self, s: &Sprite) {
        let (left, _) = s.corner();
        let h = s.size.1 as i64;
        for i in 0..26 {
            let y = s.feet.1 + i;
            if y >= ROOM.1 as i64 {
                break;
            }
            let row = h - 1 - (i - s.lift * 2).max(0) * 3 / 2;
            if i < s.lift * 2 {
                continue;
            }
            let fade = 0.26 * (1.0 - i as f64 / 26.0);
            for x in 0..s.size.0 as i64 {
                if let Some((color, _)) = s.get(x, row) {
                    self.dot(left + x, y, |p| mix(p, color, fade));
                }
            }
        }
    }

    fn shadow(&mut self, s: &Sprite) {
        let r = if s.size == HERO { 13 } else { 20 } - s.lift / 2;
        for y in -4..=4i64 {
            for x in -r..=r {
                let far = (x as f64 / r as f64).powi(2) + (y as f64 / 4.0).powi(2);
                if far <= 1.0 {
                    let k = if far < 0.5 { 0.45 } else { 0.66 };
                    self.dot(s.feet.0 + x, s.feet.1 - 1 + y, |p| scale(p, k));
                }
            }
        }
    }

    /// Фигура с оттенком от ближних ламп и светлой кромкой со стороны света.
    fn sprite(&mut self, s: &Sprite) {
        let (left, top) = s.corner();
        let mut light = [0.8, 0.77, 0.86];
        let mut best = (0.0, 0, WARM);
        for l in LAMPS.iter().filter(|l| l.r > 30) {
            let dx = l.at.0 - s.feet.0;
            let near = (1.0 - dx.abs() as f64 / 130.0).max(0.0);
            let k = near * l.power;
            for (slot, c) in light.iter_mut().zip([l.color.0, l.color.1, l.color.2]) {
                *slot += k * c as f64 / 255.0;
            }
            if k > best.0 {
                best = (k, dx.signum(), l.color);
            }
        }
        let light = light.map(|v| (v * 16.0).round() / 16.0);
        for y in 0..=s.size.1 as i64 {
            for x in 0..s.size.0 as i64 {
                let Some((color, kind)) = s.get(x, y) else {
                    continue;
                };
                let mut lit = color;
                if kind == 1 {
                    let f = |v: u8, k: f64| (v as f64 * k).min(255.0) as u8;
                    lit = (
                        f(color.0, light[0]),
                        f(color.1, light[1]),
                        f(color.2, light[2]),
                    );
                    if best.1 != 0 && s.get(x + best.1, y).is_none() {
                        lit = mix(lit, best.2, 0.25 + best.0);
                    } else if s.get(x, y - 1).is_none() {
                        lit = mix(lit, best.2, 0.12 + best.0 * 0.6);
                    }
                }
                self.dot(left + x, top + y, |_| lit);
            }
        }
    }

    fn mug(&mut self, x: i64, y: i64, t: f64) {
        const CUP: [&str; 5] = ["ooooo.", "#www##", "#www.#", "#www##", "#####."];
        for (dy, row) in CUP.iter().enumerate() {
            for (dx, ch) in row.chars().enumerate() {
                let color = match ch {
                    'o' => (92, 52, 30),
                    'w' => (238, 226, 204),
                    '#' => (46, 30, 34),
                    _ => continue,
                };
                self.dot(x + dx as i64, y + dy as i64, |_| color);
            }
        }
        for i in 0..4 {
            let rise = (t * 5.0) as i64 % 3 + i * 2;
            let sway = ((t * 3.0 + i as f64).sin() * 1.3).round() as i64;
            let fade = 0.5 - i as f64 * 0.1;
            self.dot(x + 2 + sway, y - 2 - rise, |p| {
                mix(p, (230, 224, 220), fade)
            });
        }
    }

    /// Мальвекс над проектором: свет без тени, полосы и обрывы строк.
    fn hologram(&mut self, d: &Deck, look: Look, t: f64) {
        if d.call <= 0.0 {
            return;
        }
        let slot = Who::Heretek as usize * 4 + look.looks[Who::Heretek as usize] as usize;
        let asleep = d.wave >= lines::PEACE || d.blink(slot as u64);
        let s = Sprite {
            at: CREW_AT + (slot * 2 + asleep as usize) * CREW.0 * CREW.1 * 4,
            size: CREW,
            feet: (505, 130),
            lift: (t * 1.4).sin().round() as i64,
            flip: d.pos.0 < 500.0,
            breath: false,
            shut: false,
        };
        let (left, top) = s.corner();
        for y in 0..CREW.1 as i64 {
            let id = hash((t * 12.0) as u64 * 53 + y as u64 / 4);
            // Проявляется снизу вверх и всё время чуть рвётся.
            if (CREW.1 as i64 - y) as f64 > d.call * 70.0 {
                continue;
            }
            let torn = if id.is_multiple_of(23) {
                (id >> 8 & 7) as i64 - 3
            } else {
                0
            };
            let power = if (y + (t * 12.0) as i64) % 3 == 0 {
                0.88
            } else {
                1.05
            };
            for x in 0..CREW.0 as i64 {
                let Some((c, _)) = s.get(x, y) else { continue };
                let v = (c.0 as f64 * 0.35 + c.1 as f64 * 0.5 + c.2 as f64 * 0.15) / 255.0;
                let tone = mix((14, 74, 92), (214, 255, 250), v.powf(0.7));
                let tone = mix(tone, c, 0.12);
                self.dot(left + x + torn, top + y, |p| {
                    mix(p, scale(tone, power), 0.92 * d.call)
                });
            }
        }
    }

    /// Ореолы ламп ступенями: мягкий градиент выбился бы из пиксельной картинки.
    fn lights(&mut self, t: f64) {
        for (i, l) in LAMPS.iter().enumerate() {
            let breath = if l.fire {
                0.8 + 0.4 * flicker(t * 7.0, i as u64 * 17)
            } else {
                1.0 + 0.16 * (t * 2.0).sin()
            };
            for dy in -l.r..=l.r {
                for dx in -l.r..=l.r {
                    let far = (dx as f64).hypot(dy as f64) / l.r as f64;
                    if far >= 1.0 {
                        continue;
                    }
                    let step = ((1.0 - far).powi(2) * 6.0).ceil() / 6.0;
                    let k = step * l.power * breath;
                    self.dot(l.at.0 + dx, l.at.1 + dy, |p| glow(p, l.color, k));
                }
            }
        }
    }

    /// Пылинки в свете ламп и пар над рекафом.
    fn air(&mut self, t: f64) {
        for i in 0..70u64 {
            let id = hash(i * 977 + 5);
            let fall = (id >> 12 & 255) as f64 / 255.0;
            let x = (id % ROOM.0 as u64) as f64 + (t * 0.4 + i as f64).sin() * 7.0;
            let y = ((id >> 24 & 255) as f64 - t * (1.5 + fall * 3.0)).rem_euclid(190.0) + 20.0;
            let (x, y) = (x as i64, y as i64);
            let near = (LAMPS.iter())
                .map(|l| 1.0 - (l.at.0 - x).abs() as f64 / 70.0)
                .fold(0.0, f64::max);
            let k = near * (0.3 + 0.5 * flicker(t * 1.5, i));
            self.dot(x, y, |p| glow(p, (255, 214, 150), k));
        }
        for i in 0..5 {
            let age = (t * 0.28 + i as f64 / 5.0).rem_euclid(1.0);
            let x = 173.0 + (age * 5.0 + i as f64).sin() * 4.0 + age * 9.0;
            let y = 88.0 - age * 52.0;
            let r = 1.5 + age * 3.5;
            for dy in -5..=5i64 {
                for dx in -5..=5i64 {
                    if (dx as f64).hypot(dy as f64) <= r {
                        let k = 0.22 * (1.0 - age);
                        self.dot(x as i64 + dx, y as i64 + dy, |p| mix(p, (226, 206, 192), k));
                    }
                }
            }
        }
    }

    fn bubble(&mut self, x: i64, y: i64, sign: &[&str; 5], ink: Rgb) {
        let (edge, paper) = ((40, 26, 38), (246, 236, 216));
        for dy in 0..9i64 {
            for dx in 0..11i64 {
                let corner = (dx == 0 || dx == 10) && (dy == 0 || dy == 8);
                let side = dx == 0 || dx == 10 || dy == 0 || dy == 8;
                let on = (2..7).contains(&dy)
                    && (2..9).contains(&dx)
                    && sign[dy as usize - 2].as_bytes()[dx as usize - 2] == b'#';
                let color = match () {
                    _ if corner => continue,
                    _ if side => edge,
                    _ if on => ink,
                    _ => paper,
                };
                self.dot(x - 5 + dx, y - 9 + dy, |_| color);
            }
        }
        for (dx, dy) in [(0, 0), (1, 0), (0, 1)] {
            self.dot(x + dx, y + dy, |_| if dy == 0 { paper } else { edge });
        }
    }

    /// Пузыри над головами.
    fn signs(&mut self, d: &Deck) {
        let hop = (d.time * 3.0).sin().round() as i64;
        for mate in &d.crew {
            let at = (mate.at.0.round() as i64, mate.at.1.round() as i64);
            let top = at.1 - if mate.who == Who::Skull { 60 } else { 66 };
            if d.time - mate.loved < LOVE {
                self.bubble(at.0, top + hop, &HEART, (222, 58, 74));
            } else if d.near == Some(Spot::Crew(mate.who)) {
                self.bubble(at.0, top + hop, &TALK, (60, 44, 60));
            }
        }
        let hero = (d.pos.0.round() as i64, d.pos.1.round() as i64);
        if matches!(d.near, Some(s) if !matches!(s, Spot::Crew(_))) {
            self.bubble(hero.0, hero.1 - 50 + hop, &LOOK, (198, 92, 30));
        }
    }

    /// Ближний план: тёмные кабели сверху едут быстрее комнаты. По краям темнее.
    fn fore(&mut self) {
        let (w, h) = (self.c.w as i64, self.c.h as i64);
        let shift = self.corner.0 * 3 / 2;
        let drop = -self.corner.1 * 3 / 2;
        for x in 0..w {
            let u = (x + shift) as f64;
            for (period, deep, thick) in [(230.0, 15.0, 3), (310.0, 24.0, 2)] {
                let p = (u / period).rem_euclid(1.0) * 2.0 - 1.0;
                let y = ((1.0 - p * p) * deep) as i64 + drop;
                for i in 0..thick {
                    let tone = if i == 0 { (30, 22, 30) } else { (12, 9, 14) };
                    self.c.set(x, y + i, tone);
                }
            }
        }
        for y in 0..h {
            for x in 0..w {
                let edge = (x.min(w - 1 - x) as f64 / (w as f64 * 0.12)).min(1.0);
                if edge < 1.0 {
                    let k = ((0.55 + 0.45 * edge) * 8.0).ceil() / 8.0;
                    self.c.edit(x, y, |p| scale(p, k));
                }
            }
        }
    }

    /// Холст в клетки: в каждой два усреднённых цвета.
    fn cells(&self, look: Look, b: &mut Buffer) {
        let (kw, kh) = density(look.pixels);
        let z = self.zoom;
        // Крупные пиксели собираются из нескольких точек.
        let (fx, fy) = (2 / kw, 4 / kh);
        for y in 0..b.h {
            for x in 0..b.w {
                let mut px = [(0, 0, 0); 8];
                for (i, slot) in px[..kw * kh].iter_mut().enumerate() {
                    let (mut sum, n) = ([0u32; 3], (fx * fy) as u32);
                    for j in 0..fx * fy {
                        let at = (
                            (x * 2 + i % kw * fx + j % fx) / z,
                            (y * 4 + i / kw * fy + j / fx) / z,
                        );
                        let c = self.c.get(at.0, at.1);
                        for (s, v) in sum.iter_mut().zip([c.0, c.1, c.2]) {
                            *s += v as u32;
                        }
                    }
                    let [r, g, b] = sum.map(|v| (v / n) as u8);
                    *slot = if look.mono {
                        green((r, g, b))
                    } else {
                        (r, g, b)
                    };
                }
                b.put(x, y, blend_cell(&px[..kw * kh], look.pixels));
            }
        }
    }

    fn words(&mut self, d: &Deck, look: Look, rows: usize, b: &mut Buffer) {
        if d.chat.is_none() {
            self.hints(d, look, b);
        }
        if rows == 0 {
            return;
        }
        let (w, h) = (b.w, b.h);
        let top = (h - rows) as i64;
        ui::frame(b, (0, top, w as i64, rows as i64), look.mono);
        if rows < panel(h) {
            return;
        }
        let Some(chat) = &d.chat else { return };
        let who = speaker(chat);
        let l = lay((w, h), who.left());
        let around = (
            l.face.x as i64 - 1,
            l.face.y as i64 - 1,
            l.face.w as i64 + 2,
            l.face.h as i64 + 2,
        );
        ui::frame(b, around, look.mono);
        let live = !chat.picking && !chat.finished();
        self.face(who, d, chat, look, l.face, live, b);

        let foe = who == Voice::Crew(Who::Heretek) && !look.mono;
        let ink = if foe { FOE } else { HIGH };
        let (x, y) = (l.x as i64, l.top as i64);
        ui::plate(b, x, y, who.name(), look.mono);
        if let (true, Some(mate)) = (chat.picking, chat.mate()) {
            b.text(x, y + 1, "О чём поговорим?", DIM);
            for (i, pick) in d.picks(mate).into_iter().enumerate() {
                let (text, seen) = match pick {
                    Pick::Topic(t) => (Deck::topic(mate, t).ask, d.known(mate, t)),
                    Pick::Treat => ("Угостить рекафом", false),
                    Pick::Bye => ("До встречи", false),
                };
                let mark = if seen { '·' } else { ' ' };
                let text = format!(" {}{mark} {text:<46}", i + 1);
                let row = y + 2 + i as i64;
                match (i == chat.row, seen) {
                    (true, _) => b.inverse(x, row, &text, HIGH),
                    (_, true) => b.text(x, row, &text, DIM),
                    _ => b.text(x, row, &text, MID),
                }
            }
            let help = "W/S выбор   Enter, 1-6   Esc: хватит";
            b.text(x, h as i64 - 2, help, DIM);
            return;
        }
        b.text(x, y + 1, who.rank(), DIM);
        let shown = typed_lines(chat.say().text, l.w, chat.typed());
        for (i, line) in shown.iter().enumerate() {
            b.text(x, y + 3 + i as i64, line, ink);
        }
        b.text(x, h as i64 - 2, "Enter, E: дальше   Esc: хватит", DIM);
        let count = format!("{}/{}", chat.at + 1, chat.lines.len());
        let end = (l.x + l.w - count.len()) as i64;
        b.text(end, h as i64 - 2, &count, DIM);
    }

    /// Портрет собеседника, а у духа машины его же пиксельное лицо крупно.
    #[allow(clippy::too_many_arguments)]
    fn face(
        &mut self,
        who: Voice,
        d: &Deck,
        chat: &Chat,
        look: Look,
        at: Area,
        live: bool,
        b: &mut Buffer,
    ) {
        if let Voice::Crew(who) = who {
            let show = Show {
                look: look.looks[who as usize],
                time: d.time,
                pixels: look.pixels,
                mono: look.mono,
                age: if who == Who::Heretek { chat.age } else { 1.0 },
                live,
            };
            return self.props.picture(who, show, at, b);
        }
        let (kw, kh) = density(look.pixels);
        let s = Sprite {
            at: HERO_AT + 8 * HERO.0 * HERO.1 * 4,
            size: HERO,
            feet: (0, 0),
            lift: 0,
            flip: false,
            breath: live && (d.time * 9.0).sin() > 0.0,
            shut: d.blink(0),
        };
        // Целое увеличение: точки крупные, но ровные.
        let size = (at.w as i64 * 2, at.h as i64 * 4);
        let k = (size.0 / 30).min(size.1 / 32).max(1);
        let from = (18 - size.0 / k / 2, -1);
        for cy in 0..at.h {
            for cx in 0..at.w {
                let mut px = [(0, 0, 0); 8];
                for (i, slot) in px[..kw * kh].iter_mut().enumerate() {
                    let x = (cx * 2 + i % kw * (2 / kw)) as i64;
                    let y = (cy * 4 + i / kw * (4 / kh)) as i64;
                    let (u, v) = (x.div_euclid(k) + from.0, y.div_euclid(k) + from.1);
                    let back = mix((52, 26, 34), (14, 12, 22), y as f64 / size.1 as f64);
                    let ray = (u + v).rem_euclid(9) < 2;
                    let back = if ray { glow(back, WARM, 0.06) } else { back };
                    let color = s.get(u, v).map_or(back, |p| p.0);
                    *slot = if look.mono { green(color) } else { color };
                }
                b.put(
                    at.x + cx,
                    at.y + cy,
                    blend_cell(&px[..kw * kh], look.pixels),
                );
            }
        }
    }

    /// Имя над тем, с кем можно заговорить, и строка клавиш внизу.
    fn hints(&self, d: &Deck, look: Look, b: &mut Buffer) {
        let last = b.h as i64 - 1;
        let help = if b.w < 120 {
            "WASD идти │ Shift бегом │ E поговорить │ C верфь │ Esc уйти"
        } else {
            "WASD, стрелки: идти │ Shift: бегом │ E, Enter: поговорить │ Мышь: идти туда │ C: верфь │ Esc: уйти"
        };
        b.print(0, last, &" ".repeat(b.w), DIM, SCAN[1]);
        b.print(2, last, help, MID, SCAN[1]);
        ui::plate(b, 2, 0, "МОСТИК", look.mono);
        let Some(spot) = d.near else { return };
        let at = d.place(spot);
        let over = match spot {
            Spot::Crew(Who::Skull) => 74.0,
            Spot::Crew(_) => 80.0,
            _ => at.1 - d.pos.1 + 64.0,
        };
        let z = self.zoom as i64;
        let x = (at.0.round() as i64 - self.corner.0) * z / 2;
        let y = ((at.1 - over).round() as i64 - self.corner.1) * z / 4;
        let (name, verb) = (spot.name(), format!(" E: {} ", spot.verb()));
        let wide = name.chars().count().max(verb.chars().count()) as i64 + 2;
        let left = (x - wide / 2).clamp(1, b.w as i64 - wide - 1);
        let y = y.clamp(1, b.h as i64 - 4);
        ui::plate(
            b,
            left + (wide - 2 - name.chars().count() as i64) / 2,
            y - 1,
            name,
            look.mono,
        );
        let at = left + (wide - verb.chars().count() as i64) / 2;
        b.text(at, y, &verb, HIGH);
    }
}

/// Колесо штурвала вместе с рукоятями.
const HUB: (i64, i64) = (353, 138);
fn helm(x: i64, y: i64) -> bool {
    (x - HUB.0).pow(2) + (y - HUB.1).pow(2) <= 15 * 15
}

/// Откуда взять точку повёрнутого колеса.
fn spin(x: i64, y: i64, left: f64) -> (i64, i64) {
    let a = (left * 4.0).sin() * left * 0.7;
    let (dx, dy) = ((x - HUB.0) as f64, (y - HUB.1) as f64);
    let (sin, cos) = a.sin_cos();
    let at = (dx * cos - dy * sin, dx * sin + dy * cos);
    (HUB.0 + at.0.round() as i64, HUB.1 + at.1.round() as i64)
}

/// Полосатая планета, свет слева сверху.
fn planet(dx: f64, dy: f64, r: f64) -> Rgb {
    let band = ((dy + (dx * 0.12).sin() * 1.5) * 0.55).sin();
    let paint = match () {
        _ if band > 0.5 => (214, 160, 112),
        _ if band > -0.2 => (176, 112, 78),
        _ => (132, 76, 62),
    };
    let lit = (-(dx + dy * 0.8) / 26.0 + 0.35).clamp(0.0, 1.0);
    let lit = (lit * 4.0).ceil() / 4.0;
    let rim = if r > 0.93 { 1.2 } else { 1.0 };
    mix((26, 16, 36), scale(paint, rim), lit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Pixels;

    #[test]
    fn art_file_holds_every_picture() {
        assert_eq!(ART.len(), CREW_AT + CREW.0 * CREW.1 * 4 * 32);
    }

    #[test]
    fn steady_walk_keeps_the_hero_still_on_screen() {
        let mut d = Deck::new();
        let look = Look {
            looks: [0; 4],
            pixels: Pixels::Octant,
            mono: false,
        };
        let mut b = Buffer::new(150, 45);
        d.stage((250.0, 210.0), None);
        let mut seen = Vec::new();
        for i in 0..180 {
            d.step(1.0 / 60.0, (1.0, 0.0), false);
            d.draw(look, &mut b);
            if i > 110 {
                seen.push(d.pos.0.round() as i64 - d.brush.corner.0);
            }
        }
        seen.dedup();
        assert!(seen.len() <= 2, "{seen:?}");
    }

    #[test]
    fn every_window_and_pixel_size_draws() {
        for view in [(100, 30), (150, 45), (240, 65), (400, 110)] {
            for pixels in [Pixels::Octant, Pixels::Quadrant, Pixels::Half] {
                let mut d = Deck::new();
                let look = Look {
                    looks: [3; 4],
                    pixels,
                    mono: pixels == Pixels::Half,
                };
                let mut b = Buffer::new(view.0, view.1);
                d.enter(5);
                for spot in [None, Some(Spot::Projector), Some(Spot::Samovar)] {
                    d.stage((505.0, 190.0), spot);
                    for _ in 0..40 {
                        d.step(0.05, (0.0, 0.0), false);
                    }
                    d.draw(look, &mut b);
                }
            }
        }
    }

    #[test]
    fn faces_and_words_do_not_collide() {
        for view in [(100, 30), (150, 45), (240, 65)] {
            for left in [true, false] {
                let l = lay(view, left);
                let free = if left {
                    l.face.x + l.face.w < l.x
                } else {
                    l.x + l.w < l.face.x
                };
                assert!(free && l.w >= 60 && l.x + l.w < view.0, "{view:?}");
            }
        }
    }
}
