//! Прогон боя автопилотом для подбора чисел: `cargo run --release --example balance`.
//! С аргументом `forge` играет кампанию и покупает улучшения.
use moonfleet::combat::lead;
use moonfleet::config::{Config, DEFAULT};
use moonfleet::effects::Rng;
use moonfleet::forge::{price, ALL};
use moonfleet::game::{Game, Stage};
use moonfleet::input::Key;
use moonfleet::physics::{Command, DT};
use moonfleet::vec2::v2;

fn main() {
    let cfg = Config::parse(DEFAULT).expect("config");
    // Промах игрока в метрах: хороший стрелок и новичок.
    let runs: Vec<_> = (0..cfg.ships.len())
        .flat_map(|ship| [5.0, 12.0].map(|miss| (miss, ship)))
        .collect();
    for part in runs.chunks(4) {
        let threads: Vec<_> = (part.iter().copied())
            .map(|(miss, ship)| std::thread::spawn(move || play(miss, ship)))
            .collect();
        for t in threads {
            println!("{}", t.join().expect("прогон"));
        }
    }
}

/// Всегда берёт самую дешёвую доступную ступень, слева направо.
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

fn play(miss: f64, ship: usize) -> String {
    let mut out = String::new();
    {
        {
            let mut g = Game::new(Config::parse(DEFAULT).expect("config"), (150, 45));
            (0..ship).for_each(|_| g.press(Key::NextShip));
            let forge = std::env::args().any(|a| a == "forge");
            if forge {
                g.begin_campaign();
            }
            let (mut rng, mut off, mut dodge) = (Rng::new(5), v2(0.0, 0.0), v2(0.0, 0.0));
            let (mut wave, mut began, mut low, mut time) = (0, 0.0, 1.0f64, 0.0);
            out += &format!("промах {miss:>2} м, корабль {}:", ship + 1);
            for tick in 0..(600.0 / DT) as u32 {
                match g.stage {
                    Stage::Fight => {}
                    Stage::Talk(_) => {
                        (0..60).for_each(|_| g.step(Command::default()));
                        g.press(Key::Quit);
                        continue;
                    }
                    Stage::Forge(_) => {
                        (0..60).for_each(|_| g.step(Command::default()));
                        shop(&mut g);
                        continue;
                    }
                }
                if tick % 60 == 0 {
                    off = v2(rng.range(-miss, miss), rng.range(-miss, miss));
                }
                if tick % 240 == 0 {
                    dodge = v2(rng.range(-0.7, 0.7), rng.range(-0.5, 0.6));
                    if g.ship.pos.y < 90.0 {
                        dodge.y = 0.5;
                    }
                    // Не улетать из боя.
                    if (g.ship.pos.x - 600.0).abs() > 250.0 {
                        dodge.x = 0.7 * (600.0 - g.ship.pos.x).signum();
                    }
                    if g.ship.pos.y > 250.0 {
                        dodge.y = -0.4;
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
                low = low.min(g.ship.integrity());
                g.step(Command {
                    thrust: dodge,
                    boost: false,
                });
                time += DT;
                if g.wave != wave {
                    (wave, began, low) = (g.wave, time, 1.0);
                }
                let rest = g.next_wave.is_some() || g.victorious();
                let won = wave > 0 && rest && low <= 1.0 && began > 0.0;
                if won {
                    out += &format!(" [{wave}: {:.0} с, {:.0}%]", time - began, low * 100.0);
                    began = 0.0;
                }
                if !g.ship.alive() {
                    let how = if g.ship.dead {
                        "сбит"
                    } else {
                        "разбился"
                    };
                    let (hull, spent) = (low * 100.0, time - began);
                    out += &format!(" {how} на {wave} волне за {spent:.0} с, корпус {hull:.0}%");
                    break;
                }
            }
        }
    }
    out
}
