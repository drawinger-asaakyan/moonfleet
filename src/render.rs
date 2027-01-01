use crate::canvas::{density, glow, mix, scale, Canvas};
use crate::combat::{beam_end, lead};
use crate::effects::{hash, Kind};
use crate::game::{Game, Stage};
use crate::hall;
use crate::livery::Livery;
use crate::physics::Ship;
use crate::scenes::{self, Area, Props};
use crate::screen::{Buffer, Rgb};
use crate::ship::Design;
use crate::sprite::Sprite;
use crate::terrain::PADS;
use crate::ui;
use crate::vec2::{v2, Vec2};
use crate::yard::{self, Art};
use std::collections::HashMap;
use std::rc::Rc;

pub const MIN_SIZE: (usize, usize) = (100, 30);

const RED: Rgb = (232, 62, 48);
const SKY: Rgb = (4, 5, 12);

/// Перевод мировых метров в пиксели холста.
struct View {
    left: f64,
    top: f64,
    /// Размер пикселя в метрах.
    px: Vec2,
    center: Vec2,
}

impl View {
    fn new(game: &Game) -> View {
        let (kw, kh) = density(game.pixels);
        let px = v2(game.zoom / kw as f64, game.zoom * 2.0 / kh as f64);
        // Привязка к целому пикселю: при движении камеры узор не мерцает.
        let snap = |v: f64, step: f64| (v / step).round() * step;
        // Дрожь от взрывов.
        let shiver = |f: f64| game.shake * (game.time * f).sin();
        let at = game.camera + v2(shiver(83.0), shiver(61.0));
        View {
            left: snap(at.x - game.view.0 as f64 * game.zoom / 2.0, px.x),
            top: snap(at.y + game.view.1 as f64 * game.zoom, px.y),
            px,
            center: game.camera,
        }
    }
    fn pixel(&self, p: Vec2) -> (i64, i64) {
        (
            ((p.x - self.left) / self.px.x).floor() as i64,
            ((self.top - p.y) / self.px.y).floor() as i64,
        )
    }
    /// Середина пикселя.
    fn world(&self, x: i64, y: i64) -> Vec2 {
        v2(
            self.left + (x as f64 + 0.5) * self.px.x,
            self.top - (y as f64 + 0.5) * self.px.y,
        )
    }
    /// Пиксели, которые задевает круг.
    fn around(&self, at: Vec2, r: f64, c: &Canvas) -> impl Iterator<Item = (i64, i64)> {
        let (x0, y0) = self.pixel(at + v2(-r, r));
        let (x1, y1) = self.pixel(at + v2(r, -r));
        let xs = x0.max(0)..(x1 + 1).min(c.w as i64);
        (y0.max(0)..(y1 + 1).min(c.h as i64)).flat_map(move |y| xs.clone().map(move |x| (x, y)))
    }
}

/// Положение корабля, подогнанное к сетке пикселей, и крен ступенями: рисунок не плывёт.
struct Pose {
    middle: Vec2,
    angle: f64,
}

impl Pose {
    fn new(s: &Ship, view: &View) -> Pose {
        const STEP: f64 = 2.0;
        let at = s.to_world(Vec2::ZERO);
        let snap = |v: f64, from: f64, px: f64| from + ((v - from) / px).round() * px;
        Pose {
            middle: v2(
                snap(at.x, view.left, view.px.x),
                snap(at.y, view.top, view.px.y),
            ),
            angle: (s.angle.to_degrees() / STEP).round() * STEP.to_radians(),
        }
    }
    fn to_world(&self, local: Vec2) -> Vec2 {
        self.middle + local.rotate(self.angle)
    }
    fn to_local(&self, world: Vec2) -> Vec2 {
        (world - self.middle).rotate(-self.angle)
    }
}

/// Рисует игру; холст и рисунок корабля живут между кадрами.
#[derive(Default)]
pub struct Renderer {
    canvas: Canvas,
    sprites: HashMap<(u64, Livery), Rc<Sprite>>,
    boot_total: f64,
    soil: Soil,
    planet: Decal,
    ridges: [Ridge; 2],
    props: Props,
    /// Для каких настроек боя нарисованы корабли.
    epoch: u32,
}

impl Renderer {
    pub fn draw(&mut self, game: &Game, b: &mut Buffer) {
        if self.epoch != game.epoch {
            self.epoch = game.epoch;
            self.sprites.clear();
        }
        self.scene(game, b);
        if b.w >= MIN_SIZE.0 && b.h >= MIN_SIZE.1 && game.boot <= 0.0 {
            ui::hold(game, b);
        }
    }

    fn scene(&mut self, game: &Game, b: &mut Buffer) {
        if b.w < MIN_SIZE.0 || b.h < MIN_SIZE.1 {
            return ui::cramped(b, MIN_SIZE);
        }
        if game.boot > 0.0 {
            self.boot_total = self.boot_total.max(game.boot);
            let (kw, kh) = density(game.pixels);
            self.canvas.reset(b.w * kw, b.h * kh, SKY);
            ui::emblem(game, &mut self.canvas);
            self.canvas.compose(game.pixels, b);
            ui::boot(game, b, self.boot_total);
            return;
        }
        match &game.stage {
            Stage::Fight => {}
            Stage::Talk(talk) => {
                return scenes::talk(game, talk, &mut self.props, &mut self.canvas, b);
            }
            Stage::Forge(row) => {
                let sprite = self.sprite(&game.ship, false, game.livery);
                let show = |c: &mut Canvas, at, floor| exhibit(game, &sprite, c, at, floor);
                scenes::forge(game, *row, &mut self.props, &mut self.canvas, b, show);
                return;
            }
        }
        self.paint(game, (b.w, b.h));
        ui::panels(game, &mut self.canvas);
        ui::radar(game, &mut self.canvas);
        self.canvas.compose(game.pixels, b);
        ui::draw(game, b);
    }

    /// Рисунок корабля, один раз на каждый чертёж и раскраску.
    fn sprite(&mut self, s: &Ship, enemy: bool, livery: Livery) -> Rc<Sprite> {
        // Перебор раскрасок и чертежей не должен копиться без конца.
        if self.sprites.len() > 64 {
            self.sprites.clear();
        }
        let key = (s.design.stamp, livery);
        let sprite = (self.sprites)
            .entry(key)
            .or_insert_with(|| Rc::new(Sprite::new(&s.design, enemy, livery)));
        sprite.clone()
    }

    /// Только картинка, без текста.
    pub fn paint(&mut self, game: &Game, cells: (usize, usize)) -> &Canvas {
        // Сначала враги, корабль игрока поверх.
        let ships: Vec<_> = painted(game)
            .map(|(s, enemy, livery)| (s, enemy, livery, self.sprite(s, enemy, livery)))
            .collect();
        let (kw, kh) = density(game.pixels);
        let c = &mut self.canvas;
        c.reset(cells.0 * kw, cells.1 * kh, SKY);
        let view = View::new(game);
        let tops = dig(game, &view, &mut self.soil, (c.w, c.h));
        if let Some(size) = game.terrain.hall {
            hall::draw(size, view.px, |x, y| view.world(x, y), c);
        } else {
            sky(&view, c);
            stars(game, &view, c);
            planet(&view, &mut self.planet, c);
            mountains(&view, &mut self.ridges, &tops, c);
            ground(game, &view, &self.soil, &tops, c);
            border(game, &view, c);
        }
        for (s, enemy, livery, sprite) in &ships {
            let pose = Pose::new(s, &view);
            flames(game.time, s, *livery, &pose, &view, &tops, c);
            nozzles(s, &pose, &view, c);
            barrels(s, &pose, &view, c);
            ship(s, game.time, sprite, &pose, &view, c);
            bubble(s, &pose, &view, c);
            if *enemy && s.alive() {
                brackets(s, &view, c);
            }
        }
        beams(game, &view, c);
        charges(game, &view, c);
        lances(game, &view, c);
        rifts(game, &view, c);
        missiles(game, &view, c);
        shells(game, &view, c);
        particles(game, &view, c);
        velocity(&game.ship, &view, c);
        lead_mark(game, &view, c);
        reticle(game, c, (kw as i64, kh as i64));
        c.quantize(game.mono);
        c
    }
}

/// Все корабли с их раскраской: враги, напарник и свой поверх всех.
fn painted(game: &Game) -> impl Iterator<Item = (&Ship, bool, Livery)> {
    let mate = game.mate.as_ref().map_or(Livery::default(), |m| m.livery);
    (game.enemies.iter())
        .map(|e| (&e.ship, true, Livery::default()))
        .chain(game.mate_ship().map(move |s| (s, false, mate)))
        .chain([(&game.ship, false, game.livery)])
}

fn unit(key: u64) -> f64 {
    (hash(key) >> 11) as f64 / (1u64 << 53) as f64
}

fn key(x: i64, y: i64, salt: u64) -> u64 {
    (x as u64) << 32 ^ (y as u64 & 0xffff_ffff) ^ salt << 56
}

/// Упорядоченный растр: превращает плавный переход в пиксельный узор.
fn dither(x: i64, y: i64) -> f64 {
    const BAYER: [f64; 16] = [
        0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
    ];
    (BAYER[(y.rem_euclid(4) * 4 + x.rem_euclid(4)) as usize] + 0.5) / 16.0
}

/// Ступени яркости вместо плавного перехода.
fn steps(v: f64, n: f64, threshold: f64) -> f64 {
    (v * n + threshold).floor() / n
}

fn stars(game: &Game, view: &View, c: &mut Canvas) {
    const TILE: i64 = 14;
    // Параллакс, яркость, доля плиток со звездой.
    for (layer, (depth, light, share)) in [(0.03, 0.4, 0.55), (0.08, 0.7, 0.25), (0.16, 1.0, 0.07)]
        .into_iter()
        .enumerate()
    {
        let salt = layer as u64 + 1;
        let ox = (view.left * depth / view.px.x).floor() as i64;
        let oy = (-view.top * depth / view.px.y).floor() as i64;
        for ty in oy.div_euclid(TILE)..=(oy + c.h as i64).div_euclid(TILE) {
            for tx in ox.div_euclid(TILE)..=(ox + c.w as i64).div_euclid(TILE) {
                let h = hash(key(tx, ty, salt));
                if (h % 1000) as f64 >= share * 1000.0 {
                    continue;
                }
                let x = tx * TILE + (h >> 10) as i64 % TILE - ox;
                let y = ty * TILE + (h >> 20) as i64 % TILE - oy;
                // Нижние тонут в зареве.
                if y > c.h as i64 / 2 && layer == 0 {
                    continue;
                }
                let tint =
                    [(200, 215, 255), (255, 240, 215), (255, 205, 170)][(h >> 30) as usize % 3];
                let phase = (h >> 34) as f64 % 6.0;
                // Мерцают только яркие.
                let twinkle = match layer {
                    2 => 0.85 + 0.15 * (game.time * 2.0 + phase).sin().signum(),
                    _ => 1.0,
                };
                c.set(x, y, scale(tint, light * twinkle));
                if layer == 2 && h >> 50 & 3 == 0 {
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        c.set(x + dx, y + dy, scale(tint, 0.3));
                    }
                }
            }
        }
    }
}

/// Пыльное зарево над горизонтом: снизу ржавое, вверху чёрное.
fn sky(view: &View, c: &mut Canvas) {
    const RAMP: [Rgb; 8] = [
        (140, 76, 42),
        (108, 56, 36),
        (78, 40, 34),
        (54, 30, 34),
        (36, 24, 36),
        (22, 18, 32),
        (10, 10, 22),
        SKY,
    ];
    for y in 0..c.h as i64 {
        // Небо сдвигается медленнее грунта.
        let p = view.world(0, y).y;
        let high = p - (view.center.y - 75.0).max(0.0) * 0.75;
        let level = ((high - 48.0) / 21.0).clamp(0.0, 6.99);
        let (low, share) = (level as usize, level.fract());
        for x in 0..c.w as i64 {
            let next = usize::from(share > dither(x, y));
            c.set(x, y, RAMP[low + next]);
        }
    }
}

/// Рисунок, который хранится между кадрами: точки от левого верхнего угла.
#[derive(Default)]
struct Decal {
    key: (usize, usize, u64, u64),
    dots: Vec<(i64, i64, Rgb)>,
}

/// Родная планета над горизонтом, почти неподвижна.
fn planet(view: &View, decal: &mut Decal, c: &mut Canvas) {
    let size = v2(c.w as f64 * view.px.x, c.h as f64 * view.px.y);
    let r = size.y * 0.17;
    let key = (c.w, c.h, view.px.x.to_bits(), view.px.y.to_bits());
    if decal.key != key {
        decal.key = key;
        let half = ((r * 1.1 / view.px.x) as i64, (r * 1.1 / view.px.y) as i64);
        decal.dots.clear();
        for y in -half.1..=half.1 {
            for x in -half.0..=half.0 {
                let p = v2(x as f64 * view.px.x, -y as f64 * view.px.y) * (1.0 / r);
                decal.dots.extend(planet_dot(p).map(|color| (x, y, color)));
            }
        }
    }
    let at = v2(
        view.left + size.x * 0.76 - view.center.x * 0.015,
        view.top - size.y * 0.24 - view.center.y * 0.015,
    );
    let (cx, cy) = view.pixel(at);
    for &(x, y, color) in &decal.dots {
        c.set(cx + x, cy + y, color);
    }
}

/// Мир-кузница: ржавые материки, огни ульев на ночной стороне.
fn planet_dot(p: Vec2) -> Option<Rgb> {
    let d = p.len();
    if d > 1.0 {
        return (d < 1.05 && p.y - p.x > 0.0).then_some((108, 56, 36));
    }
    let z = (1.0 - d * d).sqrt();
    let light = (p.y * 0.55 - p.x * 0.6 + z * 0.58).max(0.0);
    // Широта наклонена, облака тянутся полосами.
    let (lat, lon) = (p.y * 0.92 + p.x * 0.38, p.x * 0.92 - p.y * 0.38);
    let swirl = (lat * 13.0 + (lon * 4.0 + lat * 5.0).sin() * 1.3).sin();
    let land = noise(lon * 4.0 / (z + 0.35) + 9.0, lat * 5.0, 21) * 0.65
        + noise(lon * 11.0 / (z + 0.35), lat * 12.0, 22) * 0.35;
    let paint = if swirl > 0.72 {
        (208, 168, 132)
    } else if land > 0.62 {
        (74, 46, 38)
    } else if land > 0.45 {
        (156, 112, 86)
    } else {
        (164, 112, 48)
    };
    let lit = steps(light, 4.0, 0.7);
    let city = light < 0.12 && land > 0.5 && noise(lon * 31.0, lat * 31.0, 23) > 0.74;
    Some(if city {
        (255, 178, 62)
    } else {
        mix((8, 9, 18), paint, lit * 0.85)
    })
}

/// Постройка на хребте: высота над грунтом в точке `x` от середины.
fn building(kind: u64, seed: u64, x: f64) -> f64 {
    let u = x.abs();
    match kind {
        // Собор-кузница: неф, башня со шпилем и две малые.
        0 | 1 => {
            let nave = if u < 15.0 { 11.0 - u * 0.25 } else { 0.0 };
            let spire = |at: f64, half: f64, tall: f64, slope: f64| {
                let v = (u - at).abs();
                if v < half {
                    tall + (half - v) * slope
                } else {
                    0.0
                }
            };
            let main = spire(0.0, 3.5, 24.0, 7.5);
            let side = spire(12.0, 1.8, 17.0, 6.5);
            let rib = spire(18.0, 0.9, 7.0, 4.0);
            nave.max(main).max(side).max(rib)
        }
        // Улей: уступы и антенны.
        2 => {
            let step = ((20.0 - u) / 3.0).floor().max(0.0) * 5.2;
            let mast = unit(hash(seed ^ (x / 0.9).floor() as i64 as u64)) > 0.86;
            if step > 0.0 && mast {
                step + 8.0
            } else {
                step
            }
        }
        // Трубы литейной.
        3 | 4 => {
            let hall: f64 = if u < 14.0 { 7.0 } else { 0.0 };
            let stack = [(-9.0, 21.0), (0.0, 29.0), (8.0, 17.0)]
                .into_iter()
                .filter(|(at, _)| (x - at).abs() < 1.6)
                .map(|(_, tall)| tall)
                .fold(0.0, f64::max);
            hall.max(stack)
        }
        _ => 0.0,
    }
}

/// Дальние хребты с кузницами. Столбцы хранятся: верхний пиксель и цвета под ним.
#[derive(Default)]
struct Ridge {
    px: (f64, f64),
    columns: HashMap<i64, (i64, Vec<Rgb>)>,
}

fn mountains(view: &View, layers: &mut [Ridge; 2], tops: &[Top], c: &mut Canvas) {
    let looks = [
        // Глубина, подножие, высота, тело, склон к свету, кромка.
        (
            0.12,
            56.0,
            22.0,
            [(54, 30, 34), (78, 40, 34), (108, 56, 36)],
        ),
        (0.3, 40.0, 18.0, [(22, 18, 32), (36, 24, 36), (78, 40, 34)]),
    ];
    let mid = v2(
        view.left + c.w as f64 * view.px.x / 2.0,
        view.top - c.h as f64 * view.px.y / 2.0,
    );
    for (n, ((depth, base, tall, paint), ridge)) in looks.into_iter().zip(layers).enumerate() {
        if ridge.px != (view.px.x, view.px.y) {
            ridge.px = (view.px.x, view.px.y);
            ridge.columns.clear();
        }
        // Точка слоя, видимая в середине экрана, тоже привязана к пикселю.
        let ox = ((mid.x * (depth - 1.0) + view.left) / view.px.x).round() as i64;
        let oy = (((45.0 - mid.y) * (1.0 - depth) + view.top) / view.px.y).round() as i64;
        for x in 0..c.w as i64 {
            let (top, colors) = (ridge.columns)
                .entry(ox + x)
                .or_insert_with(|| ridge_column(ox + x, n, (depth, base, tall), &paint, view.px));
            let from = oy - *top;
            let end = tops[x as usize].pixel.min(c.h as i64);
            for y in from.max(0)..end {
                let color = colors.get((y - from) as usize);
                c.set(x, y, *color.unwrap_or(&paint[0]));
            }
        }
    }
}

fn ridge_column(
    x: i64,
    layer: usize,
    (depth, base, tall): (f64, f64, f64),
    paint: &[Rgb; 3],
    px: Vec2,
) -> (i64, Vec<Rgb>) {
    const TILE: f64 = 74.0;
    let hill = |x: f64| {
        let fold = |f: f64, p: f64| 1.0 - (x * f + p).sin().abs();
        base + tall * (fold(0.021, depth * 9.0) * 0.6 + fold(0.057, 1.0) * 0.28)
            + 1.6 * fold(0.31, 2.0)
    };
    let wx = (x as f64 + 0.5) * px.x;
    let tile = (wx / TILE).floor();
    let seed = hash(key(tile as i64, layer as i64, 31));
    let middle = (tile + 0.5) * TILE + (unit(seed) - 0.5) * 22.0;
    let grow = if layer == 0 { 1.0 } else { 0.8 };
    let place = (wx - middle) / grow;
    let kind = seed >> 8 & 7;
    let height = |dx: f64| building(kind, seed, place + dx) * grow;
    let (ground, wall) = (hill(wx), height(0.0));
    // Дома стоят на ровном фундаменте.
    let foot = hill(middle).min(ground + 3.0);
    let top = if wall > 0.0 {
        ground.max(foot + wall)
    } else {
        ground
    };
    // Чем круче склон к свету, тем глубже подсветка.
    let reach = ((hill(wx + 3.0) - hill(wx - 3.0)) * 2.5).clamp(0.0, 12.0);
    let lit_wall = wall > height(px.x) + 0.1;
    let count = ((top - base + 14.0) / px.y).max(0.0) as i64;
    let colors = (0..count).map(|i| {
        let deep = (i as f64 + 0.5) * px.y;
        let y = top - deep;
        if y > ground {
            // Окна светятся редкими рядами.
            let (col, row) = ((wx / 1.0).floor() as i64, (y / 2.0).floor() as i64);
            let h = hash(key(col, row, 40 + layer as u64));
            let inside = height(1.1) > y - foot && height(-1.1) > y - foot;
            if deep > 2.0 && inside && row % 2 == 0 && h.is_multiple_of(4) {
                return if h >> 9 & 3 == 0 {
                    (255, 178, 62)
                } else {
                    (164, 112, 48)
                };
            }
            // Устья труб раскалены.
            if matches!(kind, 3 | 4) && wall > 10.0 && deep < 1.6 {
                return (226, 84, 24);
            }
            return if deep < 0.6 || lit_wall {
                paint[2]
            } else {
                paint[0]
            };
        }
        let deep = ground - y;
        if deep < 1.0 {
            paint[2]
        } else if deep < reach {
            paint[1]
        } else {
            paint[0]
        }
    });
    ((top / px.y).ceil() as i64, colors.collect())
}

/// Плавный шум от 0 до 1.
fn noise(x: f64, y: f64, salt: u64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - ix), ease(y - iy));
    let at = |dx, dy| unit(key(ix as i64 + dx, iy as i64 + dy, salt));
    let row = |dy| at(0, dy) + (at(1, dy) - at(0, dy)) * fx;
    row(0) + (row(1) - row(0)) * fy
}

/// Свет струи на грунте: место и сила.
fn jet_light(game: &Game) -> Vec<(f64, f64, Rgb)> {
    painted(game)
        .flat_map(|(s, _, livery)| (0..s.design.main_engines).map(move |i| (s, livery, i)))
        .filter_map(|(s, livery, i)| {
            let level = s.engines[i].level;
            let nozzle = s.to_world(s.design.engines[i].pos);
            let force = s.engine_force(i);
            let len = force.len();
            if level < 0.05 || force.y < 0.2 * len {
                return None;
            }
            let range = (nozzle.y - game.terrain.height(nozzle.x)) * len / force.y;
            let power = level * (1.0 - range / 50.0);
            let tint = livery.flame(level > 1.0).light;
            (power > 0.0).then_some((nozzle.x - force.x / len * range, power, tint))
        })
        .collect()
}

/// Столбец грунта: готовые цвета сверху вниз. Считается один раз, пока рядом не рванёт.
struct Column {
    /// Номер верхнего пикселя от нулевой высоты вверх.
    top: i64,
    wx: f64,
    h: f64,
    /// Высота до боя: слои в стенках воронки остаются на своих местах.
    virgin: f64,
    soot: f64,
    version: u32,
    sun: f64,
    colors: Vec<Rgb>,
}

/// Рисунок грунта меняется редко, поэтому хранится между кадрами.
#[derive(Default)]
struct Soil {
    px: (f64, f64),
    columns: HashMap<i64, Column>,
}

impl Soil {
    fn new_column(game: &Game, view: &View, x: i64) -> Column {
        let wx = view.world(x, 0).x;
        let h = game.terrain.height(wx);
        Column {
            top: (h / view.px.y).ceil() as i64,
            wx,
            h,
            virgin: game.terrain.virgin(wx),
            soot: game.terrain.soot(wx),
            version: game.terrain.version_at(wx),
            sun: (1.0 + game.terrain.slope(wx) * 0.45).clamp(0.55, 1.4),
            colors: Vec::new(),
        }
    }
}

impl Column {
    fn deep(&self, i: usize, px: f64) -> f64 {
        (self.h - (self.top as f64 - i as f64 - 0.5) * px).max(0.0)
    }
    /// Дописывает столбец до нужной глубины.
    fn dig(&mut self, count: usize, px: f64) {
        for i in self.colors.len()..count {
            let (wx, deep) = (self.wx, self.deep(i, px));
            let surface = deep;
            // Выброшенный наверх грунт светлый, как верхний слой.
            let deep = (deep + self.virgin - self.h).max(0.0);
            // Слои грунта повторяют рельеф и слегка волнистые.
            let blob = noise(wx / 5.0, deep / 3.0, 3) * 0.6 + noise(wx / 1.7, deep / 1.3, 4) * 0.4;
            let fade = (-deep / 13.0).exp();
            let tone = (0.2 + 0.62 * fade) * (0.68 + 0.6 * blob);
            let mut color = mix((20, 19, 27), (186, 180, 170), steps(tone, 6.0, 0.5));
            if let Some(light) = stone(wx, deep) {
                color = scale(color, light);
            }
            if i == 0 {
                color = scale((214, 208, 196), self.sun);
            } else if surface < 1.6 {
                color = scale(color, self.sun);
            }
            // Копоть: сверху сплошная, вглубь рассыпается точками.
            let burn = self.soot * (1.25 - surface / 2.6);
            let x = (wx / px).floor() as i64;
            if burn > 0.3 + 0.4 * dither(x, self.top - i as i64) {
                color = scale(color, 0.36);
            }
            self.colors.push(color);
        }
    }
}

/// Верх грунта в столбце экрана: высота в метрах и пиксель.
struct Top {
    h: f64,
    pixel: i64,
}

fn dig(game: &Game, view: &View, soil: &mut Soil, (w, h): (usize, usize)) -> Vec<Top> {
    if soil.px != (view.px.x, view.px.y) || soil.columns.len() > 20_000 {
        *soil = Soil {
            px: (view.px.x, view.px.y),
            columns: HashMap::new(),
        };
    }
    let left = (view.left / view.px.x).round() as i64;
    let top = (view.top / view.px.y).round() as i64;
    (0..w as i64)
        .map(|x| {
            let column = (soil.columns)
                .entry(left + x)
                .or_insert_with(|| Soil::new_column(game, view, x));
            if column.version != game.terrain.version_at(column.wx) {
                *column = Soil::new_column(game, view, x);
            }
            let pixel = top - column.top;
            column.dig((h as i64 - pixel).max(0) as usize, view.px.y);
            Top { h: column.h, pixel }
        })
        .collect()
}

fn ground(game: &Game, view: &View, soil: &Soil, tops: &[Top], c: &mut Canvas) {
    let lights = jet_light(game);
    let left = (view.left / view.px.x).round() as i64;
    for (x, top) in (0..).zip(tops) {
        let Some(column) = soil.columns.get(&(left + x)) else {
            continue;
        };
        let from = top.pixel;
        let count = (c.h as i64 - from).max(0) as usize;
        let skip = (-from).max(0) as usize;
        for (i, &color) in column.colors.iter().enumerate().take(count).skip(skip) {
            c.set(x, from + i as i64, color);
        }
        for &(at, power, tint) in &lights {
            let side = (column.wx - at).powi(2) / 160.0;
            if side >= 5.0 {
                continue;
            }
            for i in skip..count {
                let deep = column.deep(i, view.px.y);
                let far = side + deep * deep / 14.0;
                if far >= 5.0 {
                    break;
                }
                let k = steps((-far).exp() * power * 0.75, 4.0, 0.5);
                c.edit(x, from + i as i64, |old| glow(old, tint, k));
            }
        }
    }
    beacons(game, view, c);
}

/// Камни и каверны в толще: множитель яркости.
fn stone(wx: f64, deep: f64) -> Option<f64> {
    let (tx, ty) = ((wx / 5.0).floor() as i64, (deep / 4.0).floor() as i64);
    let h = hash(key(tx, ty, 7));
    if h.is_multiple_of(3) {
        return None;
    }
    let r = 0.5 + unit(h) * 1.1;
    let at = v2(1.6 + unit(h ^ 1) * 1.8, 1.7 + unit(h ^ 2) * 0.6);
    let p = v2(wx - tx as f64 * 5.0, deep - ty as f64 * 4.0) - at;
    (p.len() < r).then(|| {
        let toward_sun = (-p.x - p.y) / r;
        // Каждый четвёртый не камень, а пустота: тень наоборот.
        let toward_sun = if h >> 20 & 3 == 0 {
            -toward_sun
        } else {
            toward_sun
        };
        if toward_sun > 0.5 {
            1.45
        } else if toward_sun < -0.4 {
            0.55
        } else {
            1.08
        }
    })
}

/// Огни по краям посадочных площадок.
fn beacons(game: &Game, view: &View, c: &mut Canvas) {
    for (pad, &(at, half, _)) in PADS.iter().enumerate() {
        for i in -2..=2 {
            let x = at + half * i as f64 / 2.0;
            let foot = game.terrain.height(x);
            let on = (game.time * 1.5 + i as f64 * 0.2 + pad as f64 * 0.3).fract() < 0.5;
            let (px, py) = view.pixel(v2(x, foot + 1.6));
            let base = view.pixel(v2(x, foot)).1;
            for y in py + 1..base {
                c.set(px, y, (110, 112, 120));
            }
            let lamp = if i % 2 == 0 {
                (255, 90, 60)
            } else {
                (90, 255, 150)
            };
            c.set(px, py, if on { lamp } else { scale(lamp, 0.3) });
            if on {
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1)] {
                    c.edit(px + dx, py + dy, |old| glow(old, lamp, 0.3));
                }
            }
        }
    }
}

/// Пунктир по краям арены.
fn border(game: &Game, view: &View, c: &mut Canvas) {
    let w = &game.cfg.world;
    let dash = |v: f64| v.rem_euclid(6.0) < 3.5;
    for edge in [0.0, w.arena_width] {
        let (x, _) = view.pixel(v2(edge, 0.0));
        let ground = game.terrain.height(edge);
        for y in 0..c.h as i64 {
            let p = view.world(x, y);
            if p.y < w.arena_height && p.y > ground && dash(p.y) {
                c.set(x, y, scale(RED, 0.8));
                c.edit(x - 1, y, |old| glow(old, RED, 0.2));
                c.edit(x + 1, y, |old| glow(old, RED, 0.2));
            }
        }
    }
    let y = view.pixel(v2(0.0, w.arena_height)).1;
    for x in 0..c.w as i64 {
        let p = view.world(x, y);
        if (0.0..w.arena_width).contains(&p.x) && dash(p.x) {
            c.set(x, y, scale(RED, 0.8));
            c.edit(x, y + 1, |old| glow(old, RED, 0.2));
        }
    }
}

/// Сопло двигателя: откуда растёт, куда смотрит, полуширина и длина.
struct Bell {
    root: Vec2,
    dir: Vec2,
    half: f64,
    len: f64,
}

fn bell(s: &Ship, pose: &Pose, i: usize) -> Bell {
    let spec = &s.design.engines[i];
    let n = spec.modules.len() as f64;
    let main = i < s.design.main_engines;
    let dir = (spec.axis * -1.0).rotate(s.engines[i].angle + pose.angle);
    let (root, half, len) = if main {
        (spec.pos + v2(0.0, 1.0), 0.55 + n * 0.55, 2.1 + n * 0.35)
    } else {
        (spec.pos + v2(0.0, 0.2), 0.35 * n, 0.4)
    };
    Bell {
        root: pose.to_world(root),
        dir,
        half,
        len,
    }
}

fn nozzles(s: &Ship, pose: &Pose, view: &View, c: &mut Canvas) {
    for i in 0..s.design.main_engines {
        let n = bell(s, pose, i);
        let engine = &s.engines[i];
        for (x, y) in view.around(n.root, n.len + n.half, c) {
            let p = view.world(x, y) - n.root;
            let (along, across) = (p.dot(n.dir) / n.len, n.dir.cross(p) / n.half);
            if !(-0.1..1.0).contains(&along) {
                continue;
            }
            let width = 0.45 + 0.55 * along.max(0.0).sqrt();
            let side = across / width;
            if side.abs() > 1.0 {
                continue;
            }
            // Металл в три тона, у среза раскалён.
            let mut color = match side {
                v if v < -0.55 => (62, 70, 86),
                v if v < 0.2 => (142, 152, 166),
                _ => (100, 110, 126),
            };
            if engine.broken || s.crashed {
                color = (34, 40, 52);
            } else if along > 0.7 && engine.level > 0.2 {
                color = if engine.level > 1.0 {
                    (255, 178, 62)
                } else {
                    (226, 84, 24)
                };
            }
            c.set(x, y, color);
        }
    }
}

fn flames(
    time: f64,
    s: &Ship,
    livery: Livery,
    pose: &Pose,
    view: &View,
    tops: &[Top],
    c: &mut Canvas,
) {
    if s.crashed {
        return;
    }
    let frame = (time * 30.0) as i64;
    for i in 0..s.engines.len() {
        let level = s.engines[i].level;
        if level < 0.03 {
            continue;
        }
        let main = i < s.design.main_engines;
        let fire = livery.flame(main && s.boosting && level > 1.0);
        let n = bell(s, pose, i);
        let flicker = 0.9 + 0.1 * unit(key(frame, i as i64, 9));
        let reach = flicker
            * if main {
                (4.0 + 15.0 * level) * (0.7 + 0.3 * n.half)
            } else {
                2.0 + 6.0 * level
            };
        let from = n.root + n.dir * (n.len * 0.9);
        for (x, y) in view.around(from + n.dir * (reach / 2.0), reach / 2.0 + n.half * 2.0, c) {
            let world = view.world(x, y);
            let p = world - from;
            let (along, across) = (p.dot(n.dir), n.dir.cross(p));
            let t = along / reach;
            if !(0.0..1.0).contains(&t) || across.abs() > n.half * 1.9 {
                continue;
            }
            // В пустоте струя сперва расширяется, потом тает.
            let half = n.half * (0.8 + 1.1 * t.sqrt()) * (1.0 - t).sqrt();
            let q = across.abs() / half.max(0.01);
            if q > 1.0 || world.y < tops[x as usize].h {
                continue;
            }
            let lumps = unit(key(
                (along * 1.4) as i64 - frame,
                (across * 1.6).floor() as i64,
                10 + i as u64,
            ));
            // Скачки уплотнения: светлые ромбы вдоль оси.
            let wave = (along / (n.half * 1.5) * std::f64::consts::PI)
                .sin()
                .max(0.0);
            let heat = (1.0 - q * q) * (1.0 - t).powf(0.7)
                + 0.35 * wave * (1.0 - q) * (1.0 - t)
                + (lumps - 0.5) * 0.28;
            let ramp: [Rgb; 4] = if !main {
                [
                    (40, 52, 80),
                    (96, 118, 160),
                    (170, 195, 230),
                    (235, 245, 255),
                ]
            } else {
                fire.ramp
            };
            if heat < 0.14 {
                continue;
            }
            // Четыре чистых цвета без переходов.
            c.set(x, y, ramp[((heat * 4.6) as usize).min(3)]);
        }
    }
}

/// Полупрозрачного нет: редкое облако рисуется через пиксель.
fn particles(game: &Game, view: &View, c: &mut Canvas) {
    let puff = |c: &mut Canvas, at: Vec2, r: f64, thick: f64, color: Rgb| {
        for (x, y) in view.around(at, r, c) {
            let q = (view.world(x, y) - at).len() / r;
            if q < 1.0 && (1.0 - q * q) * thick > dither(x, y) {
                c.set(x, y, color);
            }
        }
    };
    for p in &game.effects.particles {
        let k = p.freshness();
        match p.kind {
            Kind::Dust => puff(c, p.pos, 0.8 + (1.0 - k) * 2.4, k, (150, 142, 128)),
            Kind::Smoke => {
                let color = if k > 0.6 { (92, 88, 92) } else { (56, 54, 62) };
                puff(c, p.pos, 0.8 + (1.0 - k) * 2.2, 0.3 + k, color);
            }
            Kind::Ether => {
                let (x, y) = view.pixel(p.pos);
                let (tx, ty) = view.pixel(p.pos - p.vel * 0.03);
                c.set(tx, ty, if k > 0.5 { PLASMA[1] } else { PLASMA[2] });
                c.set(x, y, if k > 0.5 { PLASMA[0] } else { PLASMA[1] });
            }
            Kind::Flash => puff(c, p.pos, 1.6, 4.0, (255, 248, 205)),
            Kind::Fire => {
                let r = 0.9 + (1.0 - k) * 2.6;
                for (x, y) in view.around(p.pos, r, c) {
                    let q = (view.world(x, y) - p.pos).len() / r;
                    // Середина горячее, край рваный и быстро остывает.
                    let hot = k * (1.25 - 0.6 * q * q) - 0.16 * dither(x, y);
                    let tint = match hot {
                        _ if q >= 1.0 || hot < 0.08 => continue,
                        h if h > 0.75 => (255, 248, 205),
                        h if h > 0.45 => (255, 178, 62),
                        h if h > 0.24 => (226, 84, 24),
                        _ => (110, 24, 14),
                    };
                    c.set(x, y, tint);
                }
            }
            Kind::Spark => {
                let (x, y) = view.pixel(p.pos);
                let hot = k > 0.5;
                let (head, tail) = if hot {
                    ((255, 248, 205), (255, 178, 62))
                } else {
                    ((226, 84, 24), (110, 24, 14))
                };
                let (tx, ty) = view.pixel(p.pos - p.vel * 0.02);
                c.set(tx, ty, tail);
                c.set(x, y, head);
            }
            Kind::Debris => {
                let (x, y) = view.pixel(p.pos);
                c.set(
                    x,
                    y,
                    if k > 0.4 {
                        (142, 152, 166)
                    } else {
                        (62, 70, 86)
                    },
                );
                if k > 0.6 {
                    c.set(x + 1, y, (62, 70, 86));
                }
            }
        }
    }
}

/// Для каждого пикселя экрана берём ровно одну точку рисунка: без сглаживания.
fn ship(s: &Ship, time: f64, sprite: &Sprite, pose: &Pose, view: &View, c: &mut Canvas) {
    for (x, y) in view.around(pose.middle, s.design.radius + 5.0, c) {
        let local = pose.to_local(view.world(x, y));
        if let Some(color) = sprite.at(local).and_then(|c| damage(s, time, local, c)) {
            c.set(x, y, color);
        }
    }
}

/// Пустотный щит виден, пока держит удар.
fn bubble(s: &Ship, pose: &Pose, view: &View, c: &mut Canvas) {
    if s.shield_flash <= 0.0 || s.crashed {
        return;
    }
    let (a, b) = (s.design.cols as f64 + 6.0, s.design.rows as f64 * 2.0 + 6.0);
    let power = s.shield_flash / 0.35;
    for (x, y) in view.around(pose.middle, a.max(b) + 1.0, c) {
        let p = pose.to_local(view.world(x, y));
        let q = (p.x / a).hypot(p.y / b);
        if !(0.80..1.0).contains(&q) {
            continue;
        }
        // К краю поле плотнее, внутрь рассыпается точками.
        if (q - 0.80) / 0.20 * power > dither(x, y) * 0.9 {
            let tint = if q > 0.95 {
                (150, 226, 255)
            } else {
                (52, 118, 196)
            };
            c.edit(x, y, |old| mix(old, tint, 0.75));
        }
    }
}

/// Корабль на стапеле в кузне и искры сварки.
fn exhibit(game: &Game, sprite: &Sprite, c: &mut Canvas, at: Area, floor: usize) {
    let s = &game.ship;
    let (kw, kh) = density(game.pixels);
    let size = v2(s.design.cols as f64 * 2.0, s.design.rows as f64 * 4.0);
    let room = v2(at.w as f64 - 4.0, (floor.saturating_sub(3)) as f64);
    // Самый крупный масштаб, при котором корабль помещается; метров на клетку.
    let fits = |z: &&f64| size.x / **z <= room.x && size.y / (**z * 2.0) <= room.y;
    let zoom = *[0.25, 0.5, 1.0, 2.0].iter().find(fits).unwrap_or(&2.0);
    let px = v2(zoom / kw as f64, zoom * 2.0 / kh as f64);
    // Опоры стоят на полу, середина корабля над серединой стапеля.
    let view = View {
        left: -((at.w * kw / 2) as f64) * px.x,
        top: (floor * kh) as f64 * px.y - size.y / 2.0 - 1.5,
        px,
        center: Vec2::ZERO,
    };
    let pose = Pose {
        middle: Vec2::ZERO,
        angle: 0.0,
    };
    nozzles(s, &pose, &view, c);
    barrels(s, &pose, &view, c);
    ship(s, game.time, sprite, &pose, &view, c);
    if game.mono {
        c.quantize(true);
    }
    // Сервитор варит то тут, то там.
    let spot = (game.time * 0.7) as u64;
    let module = &s.design.modules[hash(spot) as usize % s.design.modules.len()];
    if (game.time * 0.7).fract() > 0.6 {
        return;
    }
    let (x, y) = view.pixel(module.pos);
    let tick = (game.time * 24.0) as u64;
    for i in 0..9u64 {
        let h = hash(tick / 2 * 31 + i);
        let fall = (h >> 8 & 7) as i64;
        let color = [(255, 255, 240), (255, 214, 120), (255, 150, 60)][(fall / 3) as usize];
        c.set(x + (h & 7) as i64 - 3, y + fall - 1, color);
    }
}

/// Корабль на примерке раскраски: свой холст, работающие двигатели.
#[derive(Default)]
pub struct Fitting {
    key: Option<(String, Option<Art>, Livery)>,
    model: Option<(Ship, Sprite)>,
    canvas: Canvas,
}

impl Fitting {
    pub fn draw(&mut self, game: &Game, plan: usize, at: Area, b: &mut Buffer) {
        let Some(plan) = game.cfg.ships.get(plan) else {
            return;
        };
        let art = game.designs.get(&plan.name);
        let key = Some((plan.name.clone(), art.cloned(), game.livery));
        if self.key != key {
            let plan = yard::build(plan, art.unwrap_or(&Art::new()), &game.cfg);
            let design = Design::new(&plan, &game.cfg);
            let sprite = Sprite::new(&design, false, game.livery);
            self.model = Some((Ship::new(design, Vec2::ZERO, &game.cfg), sprite));
            self.key = key;
        }
        let Some((s, sprite)) = &mut self.model else {
            return;
        };
        // Обычный ход, потом форсаж: видно оба пламени.
        s.boosting = game.time.rem_euclid(5.0) > 3.5;
        let level = if s.boosting { 1.3 } else { 0.55 };
        let main = s.design.main_engines;
        for (i, e) in s.engines.iter_mut().enumerate() {
            (e.level, e.angle) = (if i < main { level } else { 0.0 }, 0.0);
        }
        let (kw, kh) = density(game.pixels);
        let c = &mut self.canvas;
        c.reset(at.w * kw, at.h * kh, SKY);
        // Сверху поле под антенны, снизу под пламя.
        let size = v2(s.design.cols as f64 * 2.0, s.design.rows as f64 * 4.0);
        let (above, below) = (4.0, 12.0);
        let fits = |z: &&f64| {
            size.x + 4.0 <= at.w as f64 * **z && size.y + above + below <= at.h as f64 * **z * 2.0
        };
        let zoom = *[0.5, 1.0, 2.0].iter().find(fits).unwrap_or(&2.0);
        let px = v2(zoom / kw as f64, zoom * 2.0 / kh as f64);
        let spare = at.h as f64 * zoom * 2.0 - size.y - above - below;
        let snap = |v: f64, step: f64| (v / step).round() * step;
        let view = View {
            left: snap(-(at.w as f64) * zoom / 2.0, px.x),
            top: snap(size.y / 2.0 + above + spare.max(0.0) / 2.0, px.y),
            px,
            center: Vec2::ZERO,
        };
        let pose = Pose {
            middle: Vec2::ZERO,
            angle: 0.0,
        };
        let far = || Top {
            h: f64::MIN,
            pixel: i64::MAX,
        };
        let tops: Vec<Top> = (0..c.w).map(|_| far()).collect();
        stars(game, &view, c);
        flames(game.time, s, game.livery, &pose, &view, &tops, c);
        nozzles(s, &pose, &view, c);
        barrels(s, &pose, &view, c);
        ship(s, game.time, sprite, &pose, &view, c);
        c.quantize(game.mono);
        let mut cells = Buffer::new(at.w, at.h);
        c.compose(game.pixels, &mut cells);
        for y in 0..at.h {
            for x in 0..at.w {
                b.put(at.x + x, at.y + y, cells.get(x, y));
            }
        }
    }
}

/// Стапель верфи: клетки, корабль по чертежу, даже недоделанный, и пометки.
#[derive(Default)]
pub struct Slip {
    key: Option<(u64, Livery)>,
    model: Option<(Ship, Sprite)>,
    canvas: Canvas,
}

impl Slip {
    /// `ghost`: клетки под курсором, `marks`: центр масс и середина тяги, в клетках стапеля.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        game: &Game,
        design: Design,
        at: Area,
        (cols, rows): (usize, usize),
        ghost: &[(usize, usize)],
        marks: [Option<(f64, f64)>; 2],
        b: &mut Buffer,
    ) {
        let key = Some((design.stamp, game.livery));
        if self.key != key {
            let sprite = Sprite::new(&design, false, game.livery);
            let bare = design.modules.is_empty();
            self.model = (!bare).then(|| (Ship::new(design, Vec2::ZERO, &game.cfg), sprite));
            self.key = key;
        }
        let (kw, kh) = density(game.pixels);
        let c = &mut self.canvas;
        c.reset(at.w * kw, at.h * kh, SKY);
        // Пикселей в клетке стапеля.
        let (cw, ch) = ((c.w / cols) as i64, (c.h / rows) as i64);
        for y in 0..c.h as i64 {
            for x in 0..c.w as i64 {
                let (col, row) = (x / cw, y / ch);
                let axis = (2 * col + 1 - cols as i64).abs() <= 1;
                c.set(
                    x,
                    y,
                    match ((col + row) % 2 == 0, axis) {
                        (true, true) => (20, 52, 40),
                        (false, true) => (15, 42, 32),
                        (true, false) => (12, 30, 26),
                        (false, false) => (7, 20, 18),
                    },
                );
            }
        }
        let size = v2(cols as f64 * 2.0, rows as f64 * 4.0);
        let view = View {
            left: -size.x / 2.0,
            top: size.y / 2.0,
            px: v2(2.0 / cw as f64, 4.0 / ch as f64),
            center: Vec2::ZERO,
        };
        let pose = Pose {
            middle: Vec2::ZERO,
            angle: 0.0,
        };
        if let Some((s, sprite)) = &mut self.model {
            nozzles(s, &pose, &view, c);
            barrels(s, &pose, &view, c);
            ship(s, game.time, sprite, &pose, &view, c);
        }
        let bright = game.time.rem_euclid(0.8) < 0.5;
        for &(col, row) in ghost {
            let (x0, y0) = (col as i64 * cw, row as i64 * ch);
            for y in y0..y0 + ch {
                for x in x0..x0 + cw {
                    let edge = x == x0 || y == y0 || x == x0 + cw - 1 || y == y0 + ch - 1;
                    if edge {
                        c.edit(x, y, |old| {
                            mix(old, ui::HIGH, if bright { 0.85 } else { 0.45 })
                        });
                    }
                }
            }
        }
        for (mark, color) in marks.into_iter().zip([(255, 220, 60), (90, 210, 255)]) {
            let Some((x, y)) = mark else { continue };
            let (x, y) = ((x * cw as f64) as i64, (y * ch as f64) as i64);
            for d in -2..=2 {
                c.set(x + d, y, color);
                c.set(x, y + d, color);
            }
        }
        if game.mono {
            c.quantize(true);
        }
        let mut cells = Buffer::new(at.w, at.h);
        c.compose(game.pixels, &mut cells);
        for y in 0..at.h {
            for x in 0..at.w {
                b.put(at.x + x, at.y + y, cells.get(x, y));
            }
        }
    }
}

/// Копоть у раненых модулей, дыры с тлеющими краями у разбитых. None: здесь дыра.
fn damage(s: &Ship, time: f64, local: Vec2, color: Rgb) -> Option<Rgb> {
    let module = s.design.module_at(local);
    let burn = || {
        noise(
            (local.x * 2.0).floor() / 2.6,
            (local.y * 2.0).floor() / 2.6,
            11,
        )
    };
    if !s.crashed && !module.is_some_and(|i| s.destroyed[i]) {
        let Some(i) = module else { return Some(color) };
        let full = s.full(i);
        let wound = 1.0 - s.hp[i] / full;
        // Чем сильнее ранен модуль, тем больше пятно копоти.
        return Some(if wound > 0.05 && burn() < wound * 0.8 {
            scale(color, 0.45)
        } else {
            color
        });
    }
    // Двигатели не дырявим: по ним видно, какой отказал.
    let shot = module.is_some_and(|i| {
        s.hp[i] <= 0.0
            && s.engines
                .iter()
                .zip(&s.design.engines)
                .all(|(_, e)| !e.modules.contains(&i))
    });
    let burn = burn();
    if burn < 0.34 {
        (!shot).then_some((14, 12, 14))
    } else if burn < 0.46 {
        let pulse = 0.6 + 0.4 * (time * 3.0 + local.x).sin();
        Some(scale((240, 96, 30), pulse))
    } else {
        Some(scale(color, 0.4))
    }
}

/// Стволы орудий, повёрнутые к цели.
fn barrels(s: &Ship, pose: &Pose, view: &View, c: &mut Canvas) {
    for (i, spec) in s.design.guns.iter().enumerate() {
        if s.crashed || spec.modules.iter().any(|&m| s.destroyed[m]) {
            continue;
        }
        let (from, dir) = (
            pose.to_world(spec.pos),
            v2(spec.side, 0.0).rotate(s.guns[i].angle + pose.angle),
        );
        // После выстрела ствол откатывается.
        let kick = (s.guns[i].cooldown / spec.gun.reload).clamp(0.0, 1.0);
        let len = spec.barrel + 1.0 - kick * 0.7;
        let half = 0.32 + spec.gun.damage.min(260.0) * 0.003;
        for (x, y) in view.around(from + dir * (len / 2.0), len / 2.0 + 1.0, c) {
            let p = view.world(x, y) - from;
            let (along, across) = (p.dot(dir), dir.cross(p));
            if (0.0..len).contains(&along) && across.abs() < half.max(view.px.y * 0.6) {
                let color = if along > len - 0.6 {
                    (62, 70, 86)
                } else if across * dir.x > 0.0 {
                    (204, 212, 220)
                } else {
                    (100, 110, 126)
                };
                c.set(x, y, color);
            }
        }
    }
}

/// Зелёные уголки захвата вокруг врага.
fn brackets(s: &Ship, view: &View, c: &mut Canvas) {
    let half = v2(s.design.cols as f64 + 4.0, s.design.rows as f64 * 2.0 + 4.0);
    let (x0, y0) = view.pixel(s.pos + v2(-half.x, half.y));
    let (x1, y1) = view.pixel(s.pos + v2(half.x, -half.y));
    for i in 0..4 {
        for y in [y0, y1] {
            c.set(x0 + i, y, ui::MID);
            c.set(x1 - i, y, ui::MID);
        }
        for x in [x0, x1] {
            c.set(x, y0 + i, ui::MID);
            c.set(x, y1 - i, ui::MID);
        }
    }
}

/// Луч снайпера: пунктир, а перед выстрелом сплошной.
fn beams(game: &Game, view: &View, c: &mut Canvas) {
    let step = view.px.x.min(view.px.y);
    for e in &game.enemies {
        let Some(at) = e.lock else { continue };
        let from = e.ship.pos;
        let way = at - from;
        let steps = (way.len() / step) as i64;
        let run = (game.time * 30.0) as i64;
        for i in 0..steps {
            if e.firing_soon() || (i + run).rem_euclid(8) < 3 {
                let (x, y) = view.pixel(from + way * (i as f64 / steps as f64));
                c.set(x, y, RED);
            }
        }
    }
}

/// Плазма: от белой середины к краю.
const PLASMA: [Rgb; 4] = [
    (240, 252, 255),
    (120, 226, 255),
    (64, 128, 232),
    (36, 48, 128),
];

/// Пиксели отрезка по одному на каждый шаг вдоль него, с расстоянием от начала.
fn trail(view: &View, from: Vec2, to: Vec2, mut dot: impl FnMut(f64, i64, i64)) {
    let (way, step) = (to - from, view.px.x.min(view.px.y));
    let steps = (way.len() / step).ceil().max(1.0) as i64;
    for i in 0..=steps {
        let part = i as f64 / steps as f64;
        let (x, y) = view.pixel(from + way * part);
        dot(part * way.len(), x, y);
    }
}

/// Лазер копит заряд: прицельная нить и разгорающийся сгусток на конце ствола.
fn charges(game: &Game, view: &View, c: &mut Canvas) {
    let run = game.time * 60.0;
    for (ship, _, _) in painted(game).filter(|(s, _, _)| s.alive()) {
        for (i, spec) in ship.design.guns.iter().enumerate() {
            if ship.guns[i].charge <= 0.0 || spec.gun.beam <= 0.0 {
                continue;
            }
            let share = ship.charge(i).min(1.0);
            let (from, dir) = (ship.muzzle(i), ship.barrel(i));
            let to = beam_end(from, dir, spec.gun.beam, &game.terrain);
            trail(view, from, to, |d, x, y| {
                if (d - run).rem_euclid(9.0) < 1.5 + share * 5.0 {
                    c.set(x, y, if share > 0.8 { PLASMA[1] } else { PLASMA[2] });
                }
            });
            let r = 0.6 + share * 2.2;
            for (x, y) in view.around(from, r, c) {
                let q = (view.world(x, y) - from).len() / r;
                let flicker = 0.25 * unit(key(x, y, (game.time * 30.0) as u64));
                match q + flicker {
                    q if q < 0.45 => c.set(x, y, PLASMA[0]),
                    q if q < 0.75 => c.set(x, y, PLASMA[1]),
                    q if q < 1.0 => c.set(x, y, PLASMA[2]),
                    _ => {}
                }
            }
        }
    }
}

/// Луч: толстый в миг выстрела, потом сужается и рассыпается точками.
fn lances(game: &Game, view: &View, c: &mut Canvas) {
    for b in &game.effects.beams {
        let k = b.freshness().max(0.0);
        let way = b.to - b.from;
        let side = way.perp() * (1.0 / way.len().max(1e-9));
        let half = 0.3 + 1.9 * k * k;
        let px = view.px.x.min(view.px.y);
        let lanes = (half / px).ceil() as i64;
        for lane in -lanes..=lanes {
            let off = lane as f64 * px;
            let q = off.abs() / half;
            if q > 1.0 {
                continue;
            }
            let tone = match q + (1.0 - k) * 0.9 {
                t if t < 0.45 => PLASMA[0],
                t if t < 0.85 => PLASMA[1],
                t if t < 1.3 => PLASMA[2],
                _ => PLASMA[3],
            };
            trail(view, b.from + side * off, b.to + side * off, |_, x, y| {
                if k > 0.45 || unit(key(x, y, 51)) < k * 2.2 {
                    c.set(x, y, tone);
                }
            });
        }
    }
}

/// Варп-прыжок: кольцо схлопывается там, где корабль был, и расходится там, где он теперь.
fn rifts(game: &Game, view: &View, c: &mut Canvas) {
    for r in &game.effects.rifts {
        let k = r.freshness().max(0.0);
        trail(view, r.from, r.to, |d, x, y| {
            if unit(key((d * 2.0) as i64, 0, 52)) < k * 0.8 {
                c.set(x, y, if k > 0.6 { PLASMA[1] } else { PLASMA[2] });
            }
        });
        for (at, size) in [(r.from, r.size * k), (r.to, r.size * (1.7 - 0.9 * k))] {
            let thick = 0.8 + 1.8 * k;
            for (x, y) in view.around(at, size + thick, c) {
                let gap = ((view.world(x, y) - at).len() - size).abs() / thick;
                if gap < 1.0 && (1.0 - gap * 0.5) * k * 1.6 > dither(x, y) {
                    c.set(x, y, PLASMA[((gap + 1.0 - k) * 2.0).min(3.0) as usize]);
                }
            }
        }
    }
}

/// Ракеты: корпус, нос и факел.
fn missiles(game: &Game, view: &View, c: &mut Canvas) {
    let step = view.px.x.min(view.px.y);
    for m in &game.missiles {
        let nose = if m.friendly { (255, 220, 120) } else { RED };
        let mut dot = |d: f64, color: Rgb| {
            let (x, y) = view.pixel(m.pos + m.dir * d);
            c.set(x, y, color);
            c.set(x, y + 1, color);
        };
        if m.burning() {
            let flicker = 2.0 + 2.0 * unit(key((game.time * 40.0) as i64, 0, 12));
            let mut d = 0.0;
            while d < flicker {
                let color = match d / flicker {
                    t if t < 0.35 => (255, 248, 205),
                    t if t < 0.7 => (255, 178, 62),
                    _ => (226, 84, 24),
                };
                dot(-1.5 - d, color);
                d += step;
            }
        }
        let mut d = -1.5;
        while d <= 1.5 {
            dot(d, if d > 0.8 { nose } else { (204, 212, 220) });
            d += step;
        }
    }
}

/// Трассеры: яркая голова и гаснущий след.
fn shells(game: &Game, view: &View, c: &mut Canvas) {
    for shell in &game.shells {
        let (tint, tail_tint) = if shell.friendly {
            ((255, 220, 120), (164, 112, 48))
        } else {
            (RED, (110, 24, 14))
        };
        let tail = 2.5 + shell.damage * 0.06;
        let back = shell.vel * (-1.0 / shell.vel.len().max(1e-9));
        let step = view.px.x.min(view.px.y);
        let n = (tail / step) as i64;
        for i in (0..=n).rev() {
            let (x, y) = view.pixel(shell.pos + back * (i as f64 * step));
            let color = if i * 2 > n { tail_tint } else { tint };
            c.set(x, y, color);
            // Крупный калибр толще.
            if shell.damage > 30.0 {
                c.set(x, y + 1, color);
            }
        }
        let (x, y) = view.pixel(shell.pos);
        c.set(x, y, (255, 252, 230));
    }
}

/// Кружок упреждения: сюда надо целиться, чтобы попасть в ближайшего к прицелу врага.
fn lead_mark(game: &Game, view: &View, c: &mut Canvas) {
    if !game.ship.alive() {
        return;
    }
    if let Some(enemy) = game.nearest_enemy(game.aim_point()) {
        let at = lead(&game.ship, enemy);
        for i in 0..12 {
            let turn = v2(3.0, 0.0).rotate(i as f64 * std::f64::consts::TAU / 12.0);
            let (x, y) = view.pixel(at + turn);
            c.set(x, y, ui::HIGH);
        }
    }
}

/// Точки от борта в сторону движения: чем быстрее, тем длиннее.
fn velocity(s: &Ship, view: &View, c: &mut Canvas) {
    let speed = s.vel.len();
    if speed < 2.0 || s.crashed {
        return;
    }
    let dir = s.vel * (1.0 / speed);
    let start = s.design.radius + 4.0;
    let mut d = 0.0;
    while d <= speed * 0.6 {
        let (x, y) = view.pixel(s.pos + dir * (start + d));
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            c.set(x + dx, y + dy, ui::MID);
        }
        d += 4.0;
    }
}

/// Прицел: четыре уголка и точка.
fn reticle(game: &Game, c: &mut Canvas, cell: (i64, i64)) {
    let (x, y) = (
        game.aim.0 as i64 * cell.0 + cell.0 / 2,
        game.aim.1 as i64 * cell.1 + cell.1 / 2,
    );
    // Пиксели бывают вытянутыми, поэтому высоту берём из формы клетки.
    let (rx, ry) = (cell.0 * 2, cell.1);
    c.set(x, y, ui::HIGH);
    for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        for i in 0..(rx / 2).max(1) {
            c.set(x + sx * (rx - i), y + sy * ry, ui::HIGH);
        }
        for i in 0..(ry / 2).max(1) {
            c.set(x + sx * rx, y + sy * (ry - i), ui::HIGH);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Pixels, DEFAULT};
    use crate::input::Key;
    use crate::physics::{Command, TICK_HZ};

    fn game(view: (usize, usize)) -> Game {
        let mut g = Game::new(Config::parse(DEFAULT).unwrap(), view);
        g.pixels = Pixels::Octant;
        g.press(Key::Training);
        g
    }

    #[test]
    fn every_hull_module_is_covered() {
        for ships in 0..Config::parse(DEFAULT).unwrap().ships.len() {
            let mut g = game((160, 60));
            (0..ships).for_each(|_| g.press(Key::NextShip));
            let sprite = Sprite::new(&g.ship.design, false, Livery::default());
            for m in &g.ship.design.modules {
                assert!(sprite.at(m.pos + v2(0.1, 1.0)).is_some() || "=^V".contains(m.glyph));
            }
        }
    }

    #[test]
    fn small_window_asks_to_grow() {
        let mut b = Buffer::new(80, 24);
        Renderer::default().draw(&game((80, 24)), &mut b);
        assert!(b.rows().any(|r| r.contains("Увеличьте окно")));
    }

    #[test]
    fn every_pixel_mode_and_zoom_draws() {
        let mut r = Renderer::default();
        let mut g = game((100, 30));
        for _ in 0..3 {
            g.press(Key::Pixels);
            for key in [Key::ZoomIn, Key::ZoomOut] {
                (0..30).for_each(|_| g.press(key));
                let mut b = Buffer::new(100, 30);
                r.draw(&g, &mut b);
                assert!(b.rows().any(|row| row.contains("СКОРОСТЬ")));
            }
        }
    }

    #[test]
    fn fresh_crater_replaces_the_stored_ground() {
        let mut g = game((120, 40));
        g.ship.pos.x = 560.0;
        g.camera = v2(600.0, g.terrain.height(600.0) + 10.0);
        let shot = |r: &mut Renderer, g: &Game| {
            let c = r.paint(g, g.view);
            (0..c.w * c.h)
                .map(|i| c.get(i % c.w, i / c.w))
                .collect::<Vec<_>>()
        };
        let mut r = Renderer::default();
        let clean = shot(&mut r, &g);
        g.terrain.crater(600.0, 7.0, 1.0);
        let dug = shot(&mut r, &g);
        let changed = clean.iter().zip(&dug).filter(|(a, b)| a != b).count();
        assert!(changed > 150, "{changed}");
        assert_eq!(dug, shot(&mut Renderer::default(), &g));
        g.terrain.heal();
        assert_eq!(clean, shot(&mut r, &g));
    }

    #[test]
    fn flames_follow_thrust() {
        let mut g = game((120, 40));
        let mut r = Renderer::default();
        let mut light = |g: &Game| {
            let c = r.paint(g, g.view);
            let sum = |p: Rgb| p.0 as u64 + p.1 as u64 + p.2 as u64;
            (0..c.w * c.h)
                .map(|i| sum(c.get(i % c.w, i / c.w)))
                .sum::<u64>()
        };
        for _ in 0..TICK_HZ / 2 {
            g.step(Command {
                thrust: v2(0.0, 1.0),
                boost: true,
            });
        }
        let boosted = light(&g);
        g.ship.engines.iter_mut().for_each(|e| e.level = 0.0);
        let dark = light(&g);
        assert!(boosted > dark + 50_000, "{boosted} {dark}");
    }
}
