//! Кадры для гифок README, 15 в секунду: `cargo run --release --example reel -- ПАПКА`,
//! потом `python tools/gifs.py ПАПКА`.
use moonfleet::canvas::octant;
use moonfleet::combat::lead;
use moonfleet::config::{Config, DEFAULT};
use moonfleet::drill::{Conduct, Drill};
use moonfleet::game::Game;
use moonfleet::input::Key;
use moonfleet::physics::{Command, TICK_HZ};
use moonfleet::render::Renderer;
use moonfleet::screen::Buffer;
use moonfleet::vec2::v2;

const VIEW: (usize, usize) = (150, 45);
const FPS: u64 = 15;

struct Reel {
    dir: String,
    renderer: Renderer,
    frame: Buffer,
}

impl Reel {
    fn take(&mut self, name: &str, n: usize, g: &Game) {
        self.renderer.draw(g, &mut self.frame);
        let mut out = format!("{} {}\n", VIEW.0, VIEW.1);
        for i in 0..VIEW.0 * VIEW.1 {
            let c = self.frame.get(i % VIEW.0, i / VIEW.0);
            let bits = (0..=255u8).find(|&b| octant(b) == c.ch);
            let bits = bits.map_or(-1, |b| b as i32);
            let ((r, g, b), (x, y, z)) = (c.fg, c.bg);
            out += &format!("{} {bits} {r} {g} {b} {x} {y} {z}\n", c.ch as u32);
        }
        std::fs::write(format!("{}/{name}{n:03}.cells", self.dir), out).expect("не записать");
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("куда писать?");
    let mut reel = Reel {
        dir,
        renderer: Renderer::default(),
        frame: Buffer::new(VIEW.0, VIEW.1),
    };
    battle(&mut reel);
    laser(&mut reel);
    warp(&mut reel);
}

fn fly(g: &mut Game, cmd: Command) {
    (0..TICK_HZ / FPS).for_each(|_| g.step(cmd));
}

/// Настоящая волна, играет автопилот.
fn battle(reel: &mut Reel) {
    let mut cfg = Config::parse(DEFAULT).expect("config");
    cfg.battle.waves = vec![vec![2, 1, 1, 5, 5]];
    let mut g = Game::new(cfg, VIEW);
    g.boot = 0.0;
    g.press(Key::NextShip);
    g.ship.pos.y = g.terrain.height(g.ship.pos.x) + 70.0;
    for n in 0..420 {
        let target = g
            .nearest_enemy(g.ship.pos)
            .map(|e| (e.pos, lead(&g.ship, e)));
        g.trigger = target.is_some_and(|(at, _)| (at - g.ship.pos).len() < 130.0);
        g.aim_at = target.map(|(_, at)| at);
        if g.trigger && n % 22 == 0 {
            g.press(Key::Missile);
        }
        fly(&mut g, Command::default());
        reel.take("battle", n, &g);
    }
}

fn hall(foe: usize, count: usize, conduct: Conduct) -> Game {
    let cfg = Config::parse(DEFAULT).expect("config");
    let weapon = cfg.weapons.iter().position(|w| w.gun.beam > 0.0);
    let mut g = Game::new(cfg, VIEW);
    g.enter_hall(Drill {
        ship: 1,
        weapon,
        foe,
        count,
        conduct,
        safe: true,
    });
    g.boot = 0.0;
    (0..90).for_each(|_| g.step(Command::default()));
    g
}

/// «Гильотина» разрубает корабль.
fn laser(reel: &mut Reel) {
    let mut g = hall(2, 2, Conduct::Still);
    let mut fired = None;
    for n in 0..75 {
        if let (None, Some(e)) = (fired, g.enemies.first()) {
            g.aim_at = Some(e.ship.to_world(v2(1.5, 0.0)));
        }
        g.trigger = fired.is_none() && n > 6;
        for _ in 0..TICK_HZ / FPS {
            g.step(Command::default());
            if !g.effects.beams.is_empty() {
                fired = Some(n);
            }
        }
        reel.take("laser", n, &g);
    }
}

/// Прыжок туда и обратно.
fn warp(reel: &mut Reel) {
    let mut g = hall(1, 2, Conduct::Dodge);
    for n in 0..140 {
        let side = match n {
            10 => 1.0,
            106 => -1.0,
            _ => 0.0,
        };
        if side != 0.0 {
            g.aim_at = Some(g.ship.pos + v2(62.0 * side, -6.0 * side));
            g.press(Key::Warp);
        }
        fly(&mut g, Command::default());
        reel.take("warp", n, &g);
    }
}
