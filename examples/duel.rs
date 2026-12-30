//! Бой с одним составом врагов много раз подряд, на каждом корабле игрока:
//! `cargo run --release --example duel -- 10 armor=3 count=5`.
//! Первым идёт состав волны через запятую, дальше пробные числа последнего врага из него.
use moonfleet::combat::lead;
use moonfleet::config::{Config, DEFAULT};
use moonfleet::effects::Rng;
use moonfleet::game::Game;
use moonfleet::input::Key;
use moonfleet::physics::Command;
use moonfleet::ship::ModuleKind;
use moonfleet::vec2::{v2, Vec2};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const ROUNDS: usize = 12;
const LIMIT: f64 = 300.0;
/// Новичок бьёт в середину корпуса с промахом 12 м и летает лениво.
/// Опытный метит в мостик с промахом 4 м и всё время лавирует.
/// Ракетчик летает как новичок, но ракеты пускает одну за другой.
const PILOTS: [(&str, f64, bool, u32); 3] = [
    ("новичок", 12.0, false, 480),
    ("опытный", 4.0, true, 480),
    ("ракетчик", 12.0, false, 110),
];

struct Bout {
    won: bool,
    crashed: bool,
    /// Главный враг упал, а не был разбит в воздухе.
    fell: bool,
    /// Погиб от потери мостика; иначе от взрывов баков и пробоин.
    bridge: bool,
    time: f64,
    /// Наименьшая прочность игрока и остаток прочности главного врага.
    hull: f64,
    boss: f64,
}

fn config(args: &[String]) -> Config {
    let mut cfg = Config::parse(DEFAULT).expect("config");
    let wave: Vec<usize> = (args.first().map_or("10", |s| s.as_str()).split(','))
        .map(|n| n.parse().expect("номер врага"))
        .collect();
    let boss = &mut cfg.enemies[wave[wave.len() - 1] - 1];
    for arg in args.iter().skip(1) {
        let (key, value) = arg.split_once('=').expect("имя=число");
        let x: f64 = value.parse().expect("число");
        let hangar = boss.hangar.as_mut();
        match key {
            "armor" => boss.armor = x,
            "thrust" => boss.thrust_to_weight = x,
            "damage" => boss.gun.damage = x,
            "reload" => boss.gun.reload = x,
            "missiles" => boss.missiles = x as u32,
            "missile_pause" => boss.missile_pause = x,
            "range" => boss.range = x,
            "count" => hangar.expect("ангар").count = x as u32,
            "pause" => hangar.expect("ангар").pause = x,
            _ => panic!("неизвестное число {key}"),
        }
    }
    cfg.battle.waves = vec![wave];
    cfg
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = config(&args);
    let ships = cfg.ships.len();
    let next = AtomicUsize::new(0);
    let bouts = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                if n >= ships * PILOTS.len() * ROUNDS {
                    break;
                }
                let (group, round) = (n / ROUNDS, n % ROUNDS);
                let pilot = PILOTS[group % PILOTS.len()];
                let bout = play(config(&args), pilot, group / PILOTS.len(), round as u64);
                bouts.lock().unwrap().push((group, bout));
            });
        }
    });
    let bouts = bouts.into_inner().unwrap();
    println!("{}", args.join(" "));
    for group in 0..ships * PILOTS.len() {
        let all: Vec<&Bout> = (bouts.iter().filter(|b| b.0 == group))
            .map(|b| &b.1)
            .collect();
        let (won, lost): (Vec<&Bout>, Vec<&Bout>) = all.iter().partition(|b| b.won);
        let mean = |list: &[&Bout], f: fn(&Bout) -> f64| {
            list.iter().map(|b| f(b)).sum::<f64>() / list.len().max(1) as f64
        };
        println!(
            "{:<24} {} | побед {:>2} из {ROUNDS} (упал {}, мостик {}), {:>3.0} с, корпус {:>3.0}% | поражений {:>2} (о грунт {}), {:>3.0} с, у врага {:>3.0}%",
            cfg.ships[group / PILOTS.len()].name,
            PILOTS[group % PILOTS.len()].0,
            won.len(),
            won.iter().filter(|b| b.fell).count(),
            won.iter().filter(|b| b.bridge).count(),
            mean(&won, |b| b.time),
            mean(&won, |b| b.hull * 100.0),
            lost.len(),
            lost.iter().filter(|b| b.crashed).count(),
            mean(&lost, |b| b.time),
            mean(&lost, |b| b.boss * 100.0),
        );
    }
}

/// Пилот держит дистанцию, качается, уходит от ракет и сбивает то, что подлетело близко.
fn play(
    cfg: Config,
    (_, miss, skilled, salvo): (&str, f64, bool, u32),
    ship: usize,
    seed: u64,
) -> Bout {
    let boss = *cfg.battle.waves[0].last().expect("враг") - 1;
    let boss = cfg.enemies[boss].name.clone();
    let mut g = Game::new(cfg, (150, 45));
    (0..ship).for_each(|_| g.press(Key::NextShip));
    let mut rng = Rng::new(seed * 7919 + 13);
    let (mut off, mut sway) = (Vec2::ZERO, Vec2::ZERO);
    let (mut began, mut hull, mut tick) = (0.0, 1.0f64, 0u32);
    let (mut rest, mut fell, mut bridge) = (1.0, false, false);
    loop {
        if tick.is_multiple_of(60) {
            off = v2(rng.range(-miss, miss), rng.range(-miss, miss));
        }
        if skilled && tick.is_multiple_of(150) {
            // Вверх и вниз вперемешку, чтобы упреждение врага не срабатывало.
            let up = if sway.y > 0.0 { -1.0 } else { 1.0 };
            sway = v2(rng.range(-25.0, 25.0), up * rng.range(35.0, 70.0));
        } else if !skilled && tick.is_multiple_of(200) {
            sway = v2(rng.range(-25.0, 25.0), rng.range(-30.0, 30.0));
        }
        tick += 1;
        if g.wave == 1 && began == 0.0 {
            began = g.time;
        }
        let me = g.ship.pos;
        let main = (g.enemies.iter()).find(|e| e.ship.design.cfg.name == boss && e.ship.alive());
        if let Some(e) = main {
            rest = e.ship.integrity();
        } else if g.wave == 1 {
            rest = 0.0;
            if let Some(e) = g.enemies.iter().find(|e| e.ship.design.cfg.name == boss) {
                fell |= !e.ship.dead;
                let mut parts = e.ship.design.modules.iter().zip(&e.ship.destroyed);
                bridge = parts.all(|(m, &gone)| gone || m.kind != ModuleKind::Bridge);
            }
        }
        // Место в бою: сбоку от главного врага и чуть выше него.
        let foe = main.map(|e| &e.ship).or_else(|| g.nearest_enemy(me));
        let mut goal = v2(600.0, 0.0);
        if let Some(foe) = foe {
            // Пушки с этого борта выбиты: облетает врага, чтобы повернуться другим.
            let working = |s: f64| {
                let guns = g.ship.design.guns.iter().enumerate();
                guns.filter(|(i, gun)| gun.side == s && g.ship.gun_works(*i))
                    .count()
            };
            let near = if me.x < foe.pos.x { -1.0 } else { 1.0 };
            let turn = working(-near) == 0 && working(near) > 0;
            let side = if turn { -near } else { near };
            let gap = if skilled { 90.0 } else { 70.0 } + foe.design.radius;
            goal = foe.pos + v2(side * gap, 15.0) + sway;
            if turn {
                goal.y = foe.pos.y + foe.design.radius + 60.0;
            }
        }
        let rocket = (g.missiles.iter())
            .filter(|m| !m.friendly)
            .map(|m| (m.pos, m.vel))
            .min_by(|a, b| (a.0 - me).len().total_cmp(&(b.0 - me).len()))
            .filter(|m| (m.0 - me).len() < 90.0);
        if let Some((at, _)) = rocket {
            let way = me - at;
            let across = v2(-way.y, way.x) * (1.0 / way.len().max(1e-6));
            goal = me + across * if across.y > 0.0 { 60.0 } else { -60.0 };
        }
        let ahead = [0.0, 1.0, 2.0]
            .map(|t| g.terrain.height(me.x + g.ship.vel.x * t))
            .into_iter()
            .fold(0.0, f64::max);
        goal.x = goal.x.clamp(80.0, g.cfg.world.arena_width - 80.0);
        goal.y = goal.y.clamp(ahead + 45.0, 330.0);
        let way = goal - me;
        let top = &g.ship.design.cfg;
        let hurry = if skilled { 1.5 } else { 0.6 };
        let speed = (way.len() * hurry).min((0.8 * top.side_accel * way.len()).sqrt());
        let thrust = way * ((speed / top.max_speed).min(1.0) / way.len().max(1e-6));

        // Стреляет по ракете, затем по близкому дрону, затем по главному врагу.
        let close = g.nearest_enemy(me).filter(|e| (e.pos - me).len() < 60.0);
        let at = match (rocket, close.or(foe)) {
            (Some((at, vel)), _) => {
                Some(at + (vel - g.ship.vel) * ((at - me).len() / top.gun.speed) + off * 0.5)
            }
            (None, Some(e)) => {
                let top = v2(0.0, e.design.rows as f64 * 2.0 - 4.0).rotate(e.angle);
                Some(lead(&g.ship, e) + if skilled { off + top } else { off })
            }
            _ => None,
        };
        let mark = foe.map(|e| e.pos);
        let cell = |at: Vec2| {
            let c = (at - g.camera) * (1.0 / g.zoom);
            let (x, y) = (75.0 + c.x, 22.5 - c.y / 2.0);
            ((0.0..150.0).contains(&x) && (0.0..45.0).contains(&y)).then_some((x as u16, y as u16))
        };
        let (gun, lock) = (at.and_then(cell), mark.and_then(cell));
        if let (true, Some(aim)) = (tick.is_multiple_of(salvo), lock) {
            g.aim = aim;
            g.press(Key::Missile);
        }
        g.trigger = gun.is_some();
        g.aim = gun.unwrap_or(g.aim);
        g.step(Command {
            thrust,
            boost: rocket.is_some() && g.ship.heat < 0.7,
        });
        let won = g.wave == 1 && g.next_wave.is_some();
        if g.wave == 1 && !won {
            hull = hull.min(g.ship.integrity());
        }
        let time = g.time - began;
        if won || !g.ship.alive() || g.time > LIMIT {
            return Bout {
                won,
                fell,
                bridge,
                crashed: !won && !g.ship.dead,
                time,
                hull,
                boss: rest,
            };
        }
    }
}
