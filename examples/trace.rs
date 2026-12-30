//! След одиночной кампании: `cargo run --release --example trace > след.txt`.
//! Два следа до и после правки должны совпасть до буквы, значит одиночная игра не изменилась.
use moonfleet::combat::lead;
use moonfleet::config::{Config, DEFAULT};
use moonfleet::effects::Rng;
use moonfleet::forge::{price, ALL};
use moonfleet::game::{Game, Stage};
use moonfleet::input::Key;
use moonfleet::physics::{Command, Ship, DT};
use moonfleet::vec2::{v2, Vec2};

struct Sum(u64);

impl Sum {
    fn add(&mut self, v: u64) {
        self.0 = (self.0 ^ v).wrapping_mul(0x0100_0000_01b3).rotate_left(17);
    }
    fn at(&mut self, v: Vec2) {
        self.add(v.x.to_bits());
        self.add(v.y.to_bits());
    }
    fn ship(&mut self, s: &Ship) {
        self.at(s.pos);
        self.at(s.vel);
        for v in [s.angle, s.spin, s.fuel, s.heat, s.shield] {
            self.add(v.to_bits());
        }
        s.hp.iter().for_each(|v| self.add(v.to_bits()));
        self.add(s.ammo as u64 + ((s.missiles as u64) << 32));
    }
    fn game(&mut self, g: &Game) {
        self.ship(&g.ship);
        g.enemies.iter().for_each(|e| self.ship(&e.ship));
        g.shells.iter().for_each(|s| self.at(s.pos));
        g.missiles.iter().for_each(|m| self.at(m.pos));
        g.effects.particles.iter().for_each(|p| self.at(p.pos));
        self.at(g.camera);
        self.add(g.shake.to_bits());
        g.cues.iter().for_each(|c| {
            self.add(c.gain.to_bits() as u64);
            self.add(c.pan.to_bits() as u64);
        });
        self.add(g.kills as u64 + ((g.trophies as u64) << 32));
        g.log.iter().for_each(|(t, s)| {
            self.add(t.to_bits());
            s.bytes().for_each(|b| self.add(b as u64));
        });
    }
}

fn shop(g: &mut Game) {
    loop {
        let best = (0..ALL.len())
            .filter_map(|i| Some((price(g.levels[i])?, i)))
            .min();
        let Some((_, i)) = best.filter(|b| b.0 <= g.trophies) else {
            break;
        };
        while !matches!(g.stage, Stage::Forge(row) if row == i) {
            g.press(Key::Down);
        }
        g.press(Key::Confirm);
    }
    g.press(Key::Quit);
}

fn main() {
    let cfg = Config::parse(DEFAULT).expect("config");
    let runs: Vec<_> = (0..cfg.ships.len())
        .map(|ship| (ship, cfg.clone()))
        .map(|(ship, cfg)| std::thread::spawn(move || fly(ship, cfg)))
        .collect();
    for run in runs {
        print!("{}", run.join().expect("прогон"));
    }
}

fn fly(ship: usize, cfg: Config) -> String {
    let mut out = String::new();
    {
        let mut g = Game::new(cfg.clone(), (150, 45));
        g.begin_campaign();
        (0..60).for_each(|_| g.step(Command::default()));
        g.press(Key::Quit);
        (0..ship).for_each(|_| g.press(Key::NextShip));
        let (mut rng, mut off, mut fly) = (Rng::new(5), Vec2::ZERO, Vec2::ZERO);
        let mut sum = Sum(ship as u64 + 1);
        let mut dead = 0.0;
        for tick in 0..(400.0 / DT) as u32 {
            match g.stage {
                Stage::Fight => {}
                Stage::Talk(_) if tick % 60 == 0 => g.press(Key::Confirm),
                Stage::Talk(_) => {}
                Stage::Forge(_) if tick % 60 == 0 => shop(&mut g),
                Stage::Forge(_) => {}
            }
            if tick % 60 == 0 {
                off = v2(rng.range(-5.0, 5.0), rng.range(-5.0, 5.0));
            }
            if tick % 240 == 0 {
                fly = v2(rng.range(-0.8, 0.8), rng.range(-0.5, 0.6));
                if g.ship.pos.y < 90.0 {
                    fly.y = 0.5;
                }
            }
            let at = g.nearest_enemy(g.ship.pos).map(|e| lead(&g.ship, e) + off);
            g.trigger = false;
            if let Some(at) = at {
                let c = (at - g.camera) * (1.0 / g.zoom);
                let (x, y) = (75.0 + c.x, 22.5 - c.y / 2.0);
                if (0.0..150.0).contains(&x) && (0.0..45.0).contains(&y) {
                    (g.aim, g.trigger) = ((x as u16, y as u16), true);
                }
            }
            if tick % 480 == 0 && g.trigger {
                g.press(Key::Missile);
            }
            g.step(Command {
                thrust: fly,
                boost: tick % 600 < 90,
            });
            dead = if g.ship.alive() { 0.0 } else { dead + DT };
            if dead > 6.0 {
                g.press(Key::Restart);
            }
            sum.game(&g);
            g.cues.clear();
            if tick % 600 == 0 {
                out += &format!(
                    "{ship} {:>3} с: волна {} сбито {} трофеи {} след {:016x}\n",
                    tick / 120,
                    g.wave,
                    g.kills,
                    g.trophies,
                    sum.0
                );
            }
        }
    }
    out
}
