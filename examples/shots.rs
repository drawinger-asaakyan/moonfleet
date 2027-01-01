//! Снимки сцен в PPM и замер отрисовки, без терминала: `cargo run --release --example shots -- ПАПКА`.
use moonfleet::canvas::{octant, Canvas};
use moonfleet::combat::lead;
use moonfleet::config::{Config, Pixels, DEFAULT};
use moonfleet::coop::Hold;
use moonfleet::deck::{Deck, Look, Spot};
use moonfleet::dock::{Dock, Purse};
use moonfleet::drill::{Conduct, Drill};
use moonfleet::enemy::Enemy;
use moonfleet::game::{Game, Stage};
use moonfleet::input::Key;
use moonfleet::livery::Livery;
use moonfleet::menu::{Code, Menu, Page, Why};
use moonfleet::physics::{Command, Ship};
use moonfleet::render::{Renderer, Slip};
use moonfleet::save::{Save, Slot};
use moonfleet::screen::{Buffer, Screen};
use moonfleet::settings::Settings;
use moonfleet::ship::Design;
use moonfleet::story::{self, Talk, Who};
use moonfleet::title::Title;
use moonfleet::update::{News, Version};
use moonfleet::vec2::v2;
use std::io::Write;
use std::time::{Instant, SystemTime};

/// Целится с упреждением в ближайшего врага и стреляет.
fn autopilot(game: &mut Game) {
    let target = game.nearest_enemy(game.ship.pos);
    let Some(at) = target.map(|e| lead(&game.ship, e)) else {
        game.trigger = false;
        return;
    };
    let cell = (at - game.camera) * (1.0 / game.zoom);
    let (w, h) = (game.view.0 as f64, game.view.1 as f64);
    let (x, y) = (w / 2.0 + cell.x, h / 2.0 - cell.y / 2.0);
    game.trigger = (0.0..w).contains(&x) && (0.0..h).contains(&y);
    game.aim = (x.clamp(0.0, w - 1.0) as u16, y.clamp(0.0, h - 1.0) as u16);
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    // Второй аргумент live: кадры идут в настоящий терминал, отчёт в файл.
    // Третий, любой: крупные пиксели.
    let live = std::env::args().nth(2).is_some_and(|a| a == "live");
    let view = match crossterm::terminal::size() {
        Ok((w, h)) if live => (w as usize, h as usize),
        _ => (150, 45),
    };
    // Второй аргумент decks: только мостик.
    if std::env::args().nth(2).is_some_and(|a| a == "decks") {
        return decks(&dir);
    }
    // arms: лазер, разрубание, прыжок и ангар.
    if std::env::args().nth(2).is_some_and(|a| a == "arms") {
        return arms(&dir);
    }
    // film: кадры для ролика, 24 в секунду.
    if std::env::args().nth(2).is_some_and(|a| a == "film") {
        return film(&dir);
    }
    // intro: вступительный ролик, снимки и нагрузка на терминал.
    if std::env::args().nth(2).is_some_and(|a| a == "intro") {
        return intro(&dir);
    }
    let mut report = format!("{}x{} клеток\n", view.0, view.1);
    for (name, ship, height, thrust, boost, ticks) in [
        ("light", 0, 40.0, v2(0.0, 0.0), false, 60),
        ("medium", 1, 60.0, v2(1.0, 0.0), true, 130),
        ("heavy", 2, 34.0, v2(0.0, 0.0), false, 40),
        ("fight_light", 0, 80.0, v2(0.0, 0.0), false, 1330),
        ("fight_medium", 1, 80.0, v2(0.0, 0.0), false, 2700),
        ("fight_heavy", 2, 80.0, v2(0.0, 0.0), false, 6400),
        ("crash", 1, 60.0, v2(0.0, -1.0), true, 420),
    ] {
        let mut game = Game::new(Config::parse(DEFAULT).expect("config"), view);
        game.pixels = match std::env::args().nth(3) {
            Some(_) => Pixels::Half,
            None => Pixels::Octant,
        };
        (0..ship).for_each(|_| game.press(Key::NextShip));
        if !name.starts_with("fight") {
            game.press(Key::Training);
        }
        game.ship.pos.y = game.terrain.height(game.ship.pos.x) + height;
        let (mut renderer, mut screen) = (Renderer::default(), Screen::new());
        let mut frame = Buffer::new(view.0, view.1);
        let (mut bytes, mut slowest, start) = (0, 0.0f64, Instant::now());
        let mut spent = [0.0f64; 3];
        for _ in 0..ticks / 2 {
            let one = Instant::now();
            if start.elapsed().as_secs() > 25 {
                report += "слишком медленно, прервано\n";
                break;
            }
            if name.starts_with("fight") {
                autopilot(&mut game);
            }
            if name.starts_with("fight") && game.time % 3.0 < 0.02 {
                game.press(Key::Missile);
            }
            let mut lap = Instant::now();
            let mut mark = |slot: &mut f64| {
                *slot += lap.elapsed().as_secs_f64() * 1000.0;
                lap = Instant::now();
            };
            (0..2).for_each(|_| game.step(Command { thrust, boost }));
            mark(&mut spent[0]);
            renderer.draw(&game, &mut frame);
            mark(&mut spent[1]);
            let out = screen.diff(&frame).expect("diff");
            mark(&mut spent[2]);
            bytes += out.len();
            if live {
                let mut terminal = std::io::stdout().lock();
                terminal
                    .write_all(out)
                    .and_then(|()| terminal.flush())
                    .expect("write");
            }
            slowest = slowest.max(one.elapsed().as_secs_f64());
        }
        let frames = ticks as f64 / 2.0;
        if game.wave > 0 {
            report += &format!(
                "волна {}, сбито {}, корпус {:.0}%, снарядов {}\n",
                game.wave,
                game.kills,
                game.ship.integrity() * 100.0,
                game.ship.ammo
            );
        }
        report += &format!(
            "{name}: физика {:.2}, картинка {:.2}, вывод {:.2}, всего {:.2} мс на кадр, худший {:.2} мс, {:.0} КБ на кадр\n",
            spent[0] / frames,
            spent[1] / frames,
            spent[2] / frames,
            start.elapsed().as_secs_f64() * 1000.0 / frames,
            slowest * 1000.0,
            bytes as f64 / frames / 1024.0
        );
        if live {
            continue;
        }
        save(&dir, name, renderer.paint(&game, view));
    }
    if !live {
        roster(&dir);
        marks(&dir);
        report += &screens(&dir, view);
        report += &menus(&dir, view);
        docks(&dir);
        decks(&dir);
    }
    if live {
        std::fs::write(format!("{dir}/live.txt"), report).expect("write");
    } else {
        print!("{report}");
    }
}

/// Экраны целиком, вместе с текстом: клетки в файл, рисует их уже кто-то другой.
fn screens(dir: &str, view: (usize, usize)) -> String {
    let mut report = String::new();
    for (name, view, wave, talk_line) in [
        ("talk_magos", view, 0, Some(0)),
        ("talk_iris", view, 0, Some(1)),
        ("talk_skull", view, 0, Some(2)),
        ("talk_heretek", view, 2, Some(0)),
        ("talk_small", (100, 30), 2, Some(0)),
        ("forge", view, 3, None),
        ("forge_small", (100, 30), 3, None),
        ("fight", view, 7, None),
        ("coop_fight", view, 7, None),
        ("coop_lost", view, 7, None),
        ("coop_talk", (100, 30), 0, Some(1)),
        ("coop_forge", (100, 30), 3, None),
    ] {
        let fight = name.ends_with("fight") || name == "coop_lost";
        let mut game = Game::new(Config::parse(DEFAULT).expect("config"), view);
        game.pixels = Pixels::Octant;
        game.begin_campaign();
        if name.starts_with("coop") {
            game.open_seat();
            let mate = game.mate.as_mut().expect("место");
            mate.present = true;
            mate.ship.pos += v2(35.0, 12.0);
            game.ping = Some(42.0);
        }
        game.wave = wave;
        game.trophies = 140;
        if !fight {
            game.levels = [2, 1, 0, 3, 1, 0, 0, 4];
        }
        game.stage = match talk_line {
            _ if fight => Stage::Fight,
            None => Stage::Forge(1),
            Some(at) => {
                let mut talk = Talk::new(story::scene(wave, 12));
                talk.at = at;
                Stage::Talk(talk)
            }
        };
        let (mut renderer, mut screen) = (Renderer::default(), Screen::new());
        let mut frame = Buffer::new(view.0, view.1);
        let frames = if fight { 900 } else { 240 };
        let (mut spent, mut bytes) = (0.0, 0);
        for _ in 0..frames {
            if fight {
                autopilot(&mut game);
            }
            (0..2).for_each(|_| game.step(Command::default()));
            let start = Instant::now();
            renderer.draw(&game, &mut frame);
            bytes += screen.diff(&frame).expect("diff").len();
            spent += start.elapsed().as_secs_f64() * 1000.0;
        }
        if name == "coop_lost" {
            game.hold = Some(Hold {
                lines: ["СВЯЗЬ ПОТЕРЯНА", "ждём ещё 12 с", "Esc: выйти"]
                    .map(String::from)
                    .to_vec(),
                can_go: false,
            });
            renderer.draw(&game, &mut frame);
        }
        report += &format!(
            "{name}: {:.2} мс и {:.0} КБ на кадр\n",
            spent / frames as f64,
            bytes as f64 / 1024.0 / frames as f64
        );
        cells(dir, name, &frame);
    }
    report
}

fn cells(dir: &str, name: &str, frame: &Buffer) {
    let mut out = format!("{} {}\n", frame.w, frame.h);
    for y in 0..frame.h {
        for x in 0..frame.w {
            let c = frame.get(x, y);
            let bits = (0..=255u8).find(|&b| octant(b) == c.ch);
            out += &format!(
                "{} {} {} {} {} {} {} {}\n",
                c.ch as u32,
                bits.map_or(-1, |b| b as i32),
                c.fg.0,
                c.fg.1,
                c.fg.2,
                c.bg.0,
                c.bg.1,
                c.bg.2
            );
        }
    }
    std::fs::write(format!("{dir}/{name}.cells"), out).expect("write");
}

/// Главное меню и пауза поверх боя.
fn menus(dir: &str, big: (usize, usize)) -> String {
    let cfg = Config::parse(DEFAULT).expect("config");
    let mut report = String::new();
    let small = (100, 30);
    for (name, page, view, pixels) in [
        ("menu_main", Page::Main, big, Pixels::Octant),
        ("menu_wide", Page::Main, (240, 65), Pixels::Octant),
        ("menu_small", Page::Main, small, Pixels::Octant),
        ("menu_half", Page::Main, big, Pixels::Half),
        ("menu_slots", Page::Slots(Why::New), big, Pixels::Octant),
        (
            "menu_net",
            Page::Internet { host: true },
            small,
            Pixels::Octant,
        ),
        ("menu_settings", Page::Settings, small, Pixels::Octant),
        ("menu_controls", Page::Controls, small, Pixels::Octant),
        ("menu_hangar", Page::Hangar, big, Pixels::Octant),
        ("menu_hangar_small", Page::Hangar, small, Pixels::Octant),
        ("menu_pause", Page::Pause, big, Pixels::Octant),
        ("menu_about", Page::About, small, Pixels::Octant),
        ("menu_notice", Page::Main, small, Pixels::Octant),
        ("menu_notice_pause", Page::Pause, small, Pixels::Octant),
    ] {
        let mut game = Game::new(cfg.clone(), view);
        game.pixels = pixels;
        let slot = |wave| Slot::Ready {
            save: Save::new(&cfg.ships[0].name, (wave, 9, 140), [0; 8], true),
            at: SystemTime::now(),
        };
        let slots = vec![slot(6), slot(2), Slot::Empty];
        let mut menu = Menu::new(page, slots, Settings::new(&cfg));
        menu.current = Some(0);
        menu.ships = cfg.ships.iter().map(|s| s.name.clone()).collect();
        if page == Page::Hangar {
            (menu.ship, game.livery) = (1, Livery::random(4));
            menu.settings.livery = game.livery;
        }
        menu.track = Some("Meet Matt Stryker".into());
        if name.contains("about") || name.contains("notice") {
            menu.news = Version::parse("1.2.0").map_or(News::Unknown, News::Found);
        }
        menu.code = Code::Ready {
            code: "0123456789ABCDEFGHJKMNPQ".into(),
            strict: false,
        };
        let playing = page == Page::Pause;
        let mut renderer = Renderer::default();
        let (mut cover, mut screen) = (Title::default(), Screen::new());
        let mut frame = Buffer::new(view.0, view.1);
        let (mut spent, mut bytes, mut first) = (0.0, 0, 0.0);
        for i in 0..240 {
            game.time += 1.0 / 60.0;
            if playing {
                renderer.draw(&game, &mut frame);
            }
            let start = Instant::now();
            cover.draw(&menu, &game, playing, &mut frame);
            let out = screen.diff(&frame).expect("diff").len();
            let took = start.elapsed().as_secs_f64() * 1000.0;
            if i == 0 {
                first = took;
            } else {
                spent += took;
                bytes += out;
            }
        }
        report += &format!(
            "{name}: первый кадр {first:.0} мс, дальше {:.2} мс и {:.1} КБ\n",
            spent / 239.0,
            bytes as f64 / 1024.0 / 239.0
        );
        cells(dir, name, &frame);
    }
    report
}

fn save(dir: &str, name: &str, c: &Canvas) {
    let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
    for i in 0..c.w * c.h {
        let p = c.get(i % c.w, i / c.w);
        out.extend([p.0, p.1, p.2]);
    }
    std::fs::write(format!("{dir}/{name}.ppm"), out).expect("write");
}

/// Верфь: заводской корабль, перестроенный, с ошибкой, в тесном окне. И бой на перестроенном.
fn docks(dir: &str) {
    let cfg = Config::parse(DEFAULT).expect("config");
    let art = |rows: &[&str]| rows.iter().map(|r| r.to_string()).collect::<Vec<_>>();
    let custom = art(&[
        "           S@@S           ",
        "     cc####H@@H####cc     ",
        " aHHHHHMMAHOOOOHAMMHHHHHa ",
        "ggg##HHOOOOOOOOOOOOHH##ggg",
        "   HHHH##RHHHHHHR##HHHH   ",
        "    WW    VV  VV    WW    ",
    ]);
    let broken = art(&["@@   =", "OO    ", "V     "]);
    for (name, ship, design, view, pixels) in [
        ("dock_stock", 0, None, (150, 45), Pixels::Octant),
        ("dock_custom", 1, Some(&custom), (150, 45), Pixels::Octant),
        ("dock_wide", 1, Some(&custom), (240, 65), Pixels::Octant),
        ("dock_small", 2, None, (100, 30), Pixels::Octant),
        ("dock_half", 1, Some(&custom), (120, 30), Pixels::Half),
        ("dock_broken", 1, Some(&broken), (150, 45), Pixels::Octant),
    ] {
        let mut game = Game::new(cfg.clone(), view);
        game.pixels = pixels;
        let purse = (ship == 1).then_some(Purse {
            trophies: 90,
            invested: 0,
        });
        let dock = Dock::new(&cfg, ship, design, true, purse);
        let mut frame = Buffer::new(view.0, view.1);
        dock.draw(&game, &mut Slip::default(), &mut frame);
        cells(dir, name, &frame);
    }
    let mut game = Game::new(cfg.clone(), (150, 45));
    game.pixels = Pixels::Octant;
    game.press(Key::NextShip);
    game.designs.insert(cfg.ships[1].name.clone(), custom);
    game.order_refit();
    let mut renderer = Renderer::default();
    let mut frame = Buffer::new(150, 45);
    for _ in 0..1150 {
        autopilot(&mut game);
        game.step(Command::default());
    }
    renderer.draw(&game, &mut frame);
    cells(dir, "dock_fight", &frame);
}

/// Раскраски на всех кораблях и изрытый грунт.
fn marks(dir: &str) {
    let cfg = Config::parse(DEFAULT).expect("config");
    for i in 0..cfg.ships.len() {
        let mut game = Game::new(cfg.clone(), (70, 24));
        game.pixels = Pixels::Octant;
        game.press(Key::Training);
        (0..i).for_each(|_| game.press(Key::NextShip));
        let n = i as u8;
        game.livery = Livery {
            hull: n,
            stripe: (n + 1) % 9,
            pattern: (n + 2) % 7,
            emblem: 1 + n % 6,
            flame: n % 5,
        };
        (0..60).for_each(|_| game.step(Command::default()));
        game.camera = game.ship.pos;
        let name = format!("paint{}", i + 1);
        save(dir, &name, Renderer::default().paint(&game, (70, 24)));
    }
    let mut game = Game::new(cfg, (150, 45));
    game.pixels = Pixels::Octant;
    game.press(Key::Training);
    let r = |damage: f64| 1.2 + damage.sqrt() * 0.2;
    for (x, r) in [
        (545.0, r(12.0)),
        (550.0, r(12.0)),
        (561.0, r(42.0)),
        (572.0, r(260.0)),
        (590.0, 4.5),
        (615.0, 7.5),
        (645.0, 10.8),
    ] {
        game.terrain.crater(x, r, 0.9);
    }
    (0..120).for_each(|i| game.terrain.scrape(662.0 + i as f64 * 0.1, 1.6, 0.03));
    game.camera = v2(605.0, 40.0);
    save(dir, "ground", Renderer::default().paint(&game, (150, 45)));
}

/// Все враги на одном снимке и каждый корабль игрока на своём.
fn roster(dir: &str) {
    let cfg = Config::parse(DEFAULT).expect("config");
    let new_game = |view| {
        let mut game = Game::new(cfg.clone(), view);
        game.pixels = Pixels::Octant;
        game.press(Key::Training);
        game
    };
    let mut game = new_game((210, 60));
    game.ship.pos = v2(600.0, 330.0);
    let (mut x, mut y) = (510.0, 245.0);
    for (i, e) in cfg.enemies.iter().enumerate() {
        let design = Design::new(e, &cfg);
        let half = design.cols as f64 + 6.0;
        if x + half * 2.0 > 700.0 {
            (x, y) = (510.0, y - 42.0);
        }
        let ship = Ship::new(design, v2(x + half, y), &cfg);
        x += half * 2.0;
        game.enemies.push(Enemy::new(ship, i as u64));
    }
    game.camera = v2(600.0, 210.0);
    save(dir, "enemies", Renderer::default().paint(&game, (210, 60)));
    for i in 0..cfg.ships.len() {
        let mut game = new_game((70, 24));
        (0..i).for_each(|_| game.press(Key::NextShip));
        (0..60).for_each(|_| game.step(Command::default()));
        game.camera = game.ship.pos;
        let name = format!("ship{}", i + 1);
        save(dir, &name, Renderer::default().paint(&game, (70, 24)));
    }
}

/// Мостик: прогулка, разговоры, мелкие и крупные пиксели, разные окна.
/// Новое оружие и ангар по кадрам.
fn arms(dir: &str) {
    let mut renderer = Renderer::default();
    let mut frame = Buffer::new(150, 45);
    let mut draw = |name: &str, g: &Game| {
        renderer.draw(g, &mut frame);
        cells(dir, name, &frame);
    };
    let hall = |ship, foe, count, conduct| {
        let cfg = Config::parse(DEFAULT).unwrap();
        let weapon = cfg.weapons.iter().position(|w| w.gun.beam > 0.0);
        let mut g = Game::new(cfg, (150, 45));
        g.enter_hall(Drill {
            ship,
            weapon,
            foe,
            count,
            conduct,
            safe: true,
        });
        g.boot = 0.0;
        g
    };
    let fly = |g: &mut Game, ticks: usize| (0..ticks).for_each(|_| g.step(Command::default()));
    for (n, (ship, foe)) in [(1, 2), (2, 9), (0, 1)].into_iter().enumerate() {
        let mut g = hall(ship, foe, 2, Conduct::Still);
        fly(&mut g, 90);
        draw(&format!("hall{n}"), &g);
        let body = |g: &Game| g.enemies[0].ship.to_world(v2(1.5, 0.0));
        g.trigger = true;
        for _ in 0..700 {
            g.aim_at = Some(body(&g));
            fly(&mut g, 1);
            if g.ship.charge(0) > 0.7 {
                draw(&format!("charge{n}"), &g);
            }
            if !g.effects.beams.is_empty() {
                break;
            }
        }
        fly(&mut g, 4);
        draw(&format!("cut{n}a"), &g);
        g.trigger = false;
        fly(&mut g, 30);
        draw(&format!("cut{n}b"), &g);
        fly(&mut g, 60);
        draw(&format!("cut{n}c"), &g);
        fly(&mut g, 90);
        draw(&format!("cut{n}d"), &g);
    }
    let mut g = hall(1, 0, 4, Conduct::Dodge);
    fly(&mut g, 100);
    g.aim_at = Some(g.ship.pos + v2(70.0, 25.0));
    g.press(Key::Warp);
    // Весь переход: от вспышки до тающих облаков.
    for (i, ticks) in [2, 5, 7, 8, 10, 16, 28, 44, 70].into_iter().enumerate() {
        fly(&mut g, ticks);
        draw(&format!("warp_{i}"), &g);
    }
}

fn intro(dir: &str) {
    use moonfleet::film::{self, Film};
    use std::time::Duration;
    let start = Instant::now();
    let seconds = film::tape().len() as f64 / 44_100.0;
    println!("звук {seconds:.1} с, прочитан за {:.0?}", start.elapsed());
    for (w, h, pixels) in [
        (150, 45, Pixels::Octant),
        (150, 45, Pixels::Half),
        (250, 70, Pixels::Octant),
    ] {
        let (mut film, mut screen) = (Film::new(false), Screen::new());
        let mut b = Buffer::new(w, h);
        let (mut bytes, mut most, mut slowest) = (0, 0, Duration::ZERO);
        for n in 0..829 {
            let one = Instant::now();
            film.draw_at(
                Duration::from_secs_f64((n as f64 + 0.5) / 24.0),
                pixels,
                false,
                &mut b,
            );
            let out = screen.diff(&b).unwrap().len();
            slowest = slowest.max(one.elapsed());
            (bytes, most) = (bytes + out, most.max(out));
            if h == 45 && pixels == Pixels::Octant && n % 50 == 10 {
                cells(dir, &format!("intro{n:03}"), &b);
            }
        }
        println!(
            "{w}x{h}: {:.1} МБ/с, до {} КБ на кадр, худший кадр {slowest:.1?}",
            bytes as f64 / 1e6 / (829.0 / 24.0),
            most / 1000,
        );
    }
}

fn film(dir: &str) {
    let mut renderer = Renderer::default();
    let mut frame = Buffer::new(120, 45);
    let mut take = |name: &str, n: usize, g: &Game| {
        renderer.draw(g, &mut frame);
        cells(dir, &format!("{name}{n:03}"), &frame);
    };
    // Бой над луной: автопилот, с середины волны.
    let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (120, 45));
    g.press(Key::NextShip);
    g.ship.pos.y = g.terrain.height(g.ship.pos.x) + 80.0;
    for n in 0..540 {
        autopilot(&mut g);
        if g.time % 3.0 < 0.04 {
            g.press(Key::Missile);
        }
        (0..5).for_each(|_| g.step(Command::default()));
        if n >= 300 {
            take("moon", n - 300, &g);
        }
    }
    // Лазер разрубает корабль, потом прыжок.
    let cfg = Config::parse(DEFAULT).unwrap();
    let weapon = cfg.weapons.iter().position(|w| w.gun.beam > 0.0);
    let mut g = Game::new(cfg, (120, 45));
    g.enter_hall(Drill {
        ship: 1,
        weapon,
        foe: 2,
        count: 2,
        conduct: Conduct::Still,
        safe: true,
    });
    g.boot = 0.0;
    (0..90).for_each(|_| g.step(Command::default()));
    let mut fired = false;
    for n in 0..120 {
        if let (false, Some(e)) = (fired, g.enemies.first()) {
            g.aim_at = Some(e.ship.to_world(v2(1.5, 0.0)));
        }
        g.trigger = !fired;
        for _ in 0..5 {
            g.step(Command::default());
            fired |= !g.effects.beams.is_empty();
        }
        if n == 80 {
            g.aim_at = Some(g.ship.pos + v2(60.0, 20.0));
            g.press(Key::Warp);
        }
        take("hall", n, &g);
    }
}

fn decks(dir: &str) {
    let crew = |who| Some(Spot::Crew(who));
    for (name, at, spot, wave, look, view, pixels, secs) in [
        (
            "deck_walk",
            (300.0, 190.0),
            None,
            4,
            0,
            (150, 45),
            Pixels::Octant,
            1.2,
        ),
        (
            "deck_reactor",
            (62.0, 183.0),
            None,
            4,
            0,
            (150, 45),
            Pixels::Octant,
            1.0,
        ),
        (
            "deck_iris",
            (176.0, 196.0),
            crew(Who::Iris),
            4,
            0,
            (150, 45),
            Pixels::Octant,
            3.0,
        ),
        (
            "deck_magos",
            (366.0, 198.0),
            crew(Who::Magos),
            9,
            1,
            (150, 45),
            Pixels::Octant,
            6.0,
        ),
        (
            "deck_skull",
            (586.0, 205.0),
            crew(Who::Skull),
            0,
            1,
            (150, 45),
            Pixels::Octant,
            6.0,
        ),
        (
            "deck_call",
            (512.0, 190.0),
            Some(Spot::Projector),
            5,
            0,
            (150, 45),
            Pixels::Octant,
            5.0,
        ),
        (
            "deck_spirit",
            (182.0, 190.0),
            Some(Spot::Samovar),
            5,
            0,
            (150, 45),
            Pixels::Octant,
            4.0,
        ),
        (
            "deck_wide",
            (420.0, 210.0),
            None,
            4,
            2,
            (240, 65),
            Pixels::Octant,
            1.0,
        ),
        (
            "deck_huge",
            (560.0, 185.0),
            None,
            4,
            3,
            (320, 90),
            Pixels::Octant,
            1.0,
        ),
        (
            "deck_small",
            (380.0, 205.0),
            crew(Who::Magos),
            4,
            0,
            (100, 30),
            Pixels::Octant,
            5.0,
        ),
        (
            "deck_half",
            (300.0, 210.0),
            None,
            4,
            0,
            (150, 45),
            Pixels::Half,
            1.0,
        ),
    ] {
        let mut deck = Deck::new();
        let mut frame = Buffer::new(view.0, view.1);
        let look = Look {
            looks: [look; 4],
            pixels,
            mono: false,
        };
        deck.enter(wave);
        deck.stage(at, spot);
        let started = Instant::now();
        let n = (secs * 60.0) as usize;
        for i in 0..n {
            let stick = if spot.is_none() && i + 20 > n {
                (1.0, 0.0)
            } else {
                (0.0, 0.0)
            };
            deck.step(1.0 / 60.0, stick, false);
            deck.draw(look, &mut frame);
        }
        let ms = started.elapsed().as_secs_f64() * 1e3 / n as f64;
        println!("{name}: кадр {ms:.2} мс");
        cells(dir, name, &frame);
    }
}
