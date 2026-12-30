use moonfleet::config::{Config, DEFAULT};
use moonfleet::physics::{Clock, Command, Event, Ship, DT, TICK_HZ};
use moonfleet::ship::Design;
use moonfleet::terrain::Terrain;
use moonfleet::vec2::{v2, Vec2};
use std::time::Duration;

const SHIPS: usize = 3;
const IDLE: Command = Command {
    thrust: Vec2::ZERO,
    boost: false,
};

fn cfg() -> Config {
    Config::parse(DEFAULT).unwrap()
}
fn ship(cfg: &Config, i: usize, height: f64) -> Ship {
    Ship::new(Design::new(&cfg.ships[i], cfg), v2(0.0, height), cfg)
}
fn go(x: f64, y: f64) -> Command {
    Command {
        thrust: v2(x, y),
        boost: false,
    }
}
fn run(s: &mut Ship, cfg: &Config, cmd: Command, seconds: f64) {
    for _ in 0..(seconds / DT).round() as usize {
        s.step(cmd, cfg, &Terrain::flat());
    }
}

#[test]
fn healthy_ship_hovers_without_input() {
    let cfg = cfg();
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 200.0);
        run(&mut s, &cfg, IDLE, 20.0);
        assert!(
            (s.pos - v2(0.0, 200.0)).len() < 0.5,
            "{}: {:?}",
            s.design.cfg.name,
            s.pos
        );
        assert!(
            s.vel.len() < 0.05 && s.angle.abs() < 0.01,
            "{:?} {}",
            s.vel,
            s.angle
        );
    }
}

#[test]
fn free_fall_without_computer() {
    let cfg = cfg();
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 390.0);
        s.computer = false;
        run(&mut s, &cfg, IDLE, 1.0); // тяга висения спадает
        let before = s.vel.y;
        run(&mut s, &cfg, IDLE, 5.0);
        assert!(
            (before - s.vel.y - 30.0).abs() < 1e-6,
            "{}",
            before - s.vel.y
        );
    }
}

#[test]
fn horizontal_speed_persists_without_thrust() {
    let cfg = cfg();
    let mut s = ship(&cfg, 0, 390.0);
    s.computer = false;
    run(&mut s, &cfg, IDLE, 1.0);
    s.vel.x = 25.0;
    run(&mut s, &cfg, IDLE, 5.0);
    assert!((s.vel.x - 25.0).abs() < 1e-9);
}

#[test]
fn computer_cancels_speed() {
    let cfg = cfg();
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 200.0);
        s.vel = v2(20.0, 0.0);
        run(&mut s, &cfg, IDLE, 12.0);
        assert!(s.vel.len() < 0.1, "{:?}", s.vel);
        assert!((s.pos.y - 200.0).abs() < 5.0, "{:?}", s.pos);
    }
}

#[test]
fn losing_outer_engine_creates_torque() {
    let cfg = cfg();
    for i in 0..SHIPS {
        for (engine, sign) in [(0, 1.0), (3, -1.0)] {
            let mut s = ship(&cfg, i, 200.0);
            assert!(s.engine_torque().abs() / s.mass() < 0.5);
            s.toggle_engine(engine);
            s.step(IDLE, &cfg, &Terrain::flat());
            // Нет левого двигателя: правые поворачивают корабль против часовой стрелки.
            assert!(
                s.engine_torque() * sign / s.mass() > 1.0,
                "{}",
                s.engine_torque()
            );
            run(&mut s, &cfg, IDLE, 1.0);
            assert!(
                (s.angle * sign).to_degrees() > 0.4,
                "крен {}",
                s.angle.to_degrees()
            );
        }
    }
}

#[test]
fn light_survives_engine_loss_heavy_falls() {
    let cfg = cfg();
    let mut light = ship(&cfg, 0, 200.0);
    light.toggle_engine(0);
    run(&mut light, &cfg, IDLE, 10.0);
    assert!(
        light.vel.len() < 1.0 && light.angle.abs() < 0.3,
        "{:?} {}",
        light.vel,
        light.angle
    );

    let mut heavy = ship(&cfg, 2, 390.0);
    heavy.toggle_engine(0);
    run(&mut heavy, &cfg, IDLE, 6.0);
    assert!(heavy.vel.y < -3.0, "{:?}", heavy.vel);
    assert!(
        heavy.angle.to_degrees() > 2.0 && heavy.vel.x > 0.2,
        "кренится и сносится"
    );
}

#[test]
fn dead_ship_and_empty_ship_fall() {
    let cfg = cfg();
    let mut s = ship(&cfg, 1, 390.0);
    (0..4).for_each(|i| s.toggle_engine(i));
    run(&mut s, &cfg, IDLE, 2.0);
    assert!(s.vel.y < -11.0);

    let mut s = ship(&cfg, 0, 390.0);
    s.fuel = 0.0;
    run(&mut s, &cfg, go(0.0, 1.0), 2.0);
    assert!(s.vel.y < -11.0);
}

#[test]
fn ships_reach_speed_and_handle_differently() {
    let cfg = cfg();
    let mut after_two_seconds = Vec::new();
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 200.0);
        run(&mut s, &cfg, go(1.0, 0.0), 0.5);
        assert!(s.vel.x > 0.3, "старт не в ту сторону: {}", s.vel.x);
        run(&mut s, &cfg, go(1.0, 0.0), 1.5);
        after_two_seconds.push(s.vel.x);
        assert!(
            s.angle < -0.1 && s.angle > -20f64.to_radians(),
            "крен {}",
            s.angle
        );
        run(&mut s, &cfg, go(1.0, 0.0), 12.0);
        let max = cfg.ships[i].max_speed;
        assert!((s.vel.x - max).abs() < max * 0.03, "{} из {max}", s.vel.x);
        assert!((s.pos.y - 200.0).abs() < 5.0, "высота {}", s.pos.y);
        assert!(s.angle.abs() < 0.05);
    }
    assert!(
        after_two_seconds[0] > 1.5 * after_two_seconds[1],
        "{after_two_seconds:?}"
    );
    assert!(
        after_two_seconds[1] > 1.5 * after_two_seconds[2],
        "{after_two_seconds:?}"
    );
}

#[test]
fn boost_is_stronger_overheats_and_recovers() {
    let cfg = cfg();
    let boost = Command {
        thrust: v2(1.0, 1.0),
        boost: true,
    };
    let (mut fast, mut slow) = (ship(&cfg, 1, 100.0), ship(&cfg, 1, 100.0));
    run(&mut fast, &cfg, boost, 3.0);
    run(&mut slow, &cfg, go(1.0, 1.0), 3.0);
    assert!(fast.boosting && fast.vel.x > slow.vel.x * 1.3 && fast.vel.y > slow.vel.y * 1.2);
    run(&mut fast, &cfg, boost, 3.5);
    assert!(fast.overheated && !fast.boosting);
    run(&mut fast, &cfg, boost, 3.0);
    assert!(fast.overheated, "выше 40% форсаж ещё закрыт");
    run(&mut fast, &cfg, IDLE, 2.0);
    assert!(!fast.overheated);
}

#[test]
fn fuel_burn_makes_ship_lighter() {
    let cfg = cfg();
    let mut s = ship(&cfg, 0, 100.0);
    let (mass, fuel) = (s.mass(), s.fuel);
    run(&mut s, &cfg, IDLE, 5.0);
    let slow_burn = fuel - s.fuel;
    let fuel = s.fuel;
    run(&mut s, &cfg, go(0.0, 1.0), 1.0);
    assert!(s.mass() < mass && slow_burn > 0.0);
    assert!((fuel - s.fuel) > slow_burn / 5.0 * 1.3);
}

/// Сбрасывает корабль без тяги так, чтобы низ коснулся грунта с заданной скоростью.
fn drop_at(speed: f64, i: usize) -> (Ship, Option<Event>) {
    let cfg = cfg();
    let mut s = ship(&cfg, i, 0.0);
    let bottom = s
        .design
        .contacts
        .iter()
        .map(|c| s.to_world(*c).y)
        .fold(f64::MAX, f64::min);
    s.pos.y = -bottom + 0.05;
    s.computer = false;
    s.vel.y = -speed;
    s.engines.iter_mut().for_each(|e| e.level = 0.0);
    let mut event = None;
    for _ in 0..TICK_HZ * 5 {
        let e = s.step(IDLE, &cfg, &Terrain::flat());
        event = event.or(e);
    }
    (s, event)
}

#[test]
fn touchdown_depends_on_speed() {
    for i in 0..SHIPS {
        let (s, e) = drop_at(3.0, i);
        assert!(
            e.is_none() && s.landed() && !s.crashed && s.vel.len() < 0.2,
            "{e:?} {:?}",
            s.vel
        );
        assert!(s.destroyed.iter().all(|d| !d));

        let (s, e) = drop_at(10.0, i);
        assert!(matches!(e, Some(Event::Hit(..))) && !s.crashed, "{e:?}");
        let rows = s.design.rows;
        let broken: Vec<_> = (0..s.destroyed.len()).filter(|&m| s.destroyed[m]).collect();
        assert!(!broken.is_empty());
        assert!(broken.iter().all(|&m| s.design.modules[m].row >= rows / 2));

        let (s, e) = drop_at(20.0, i);
        assert!(matches!(e, Some(Event::Crash(_))) && s.crashed);
    }
}

#[test]
fn landed_ship_idles_and_takes_off_again() {
    let cfg = cfg();
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 30.0);
        for _ in 0..TICK_HZ * 60 {
            // Осторожный пилот: коротко прижимает корабль вниз.
            let cmd = if s.vel.y > -2.5 && !s.landed() {
                go(0.0, -0.1)
            } else {
                IDLE
            };
            s.step(cmd, &cfg, &Terrain::flat());
        }
        assert!(
            s.landed() && !s.crashed && s.destroyed.iter().all(|d| !d),
            "{:?} {:?}",
            s.pos,
            s.vel
        );
        let fuel = s.fuel;
        run(&mut s, &cfg, IDLE, 5.0);
        assert_eq!(s.fuel, fuel, "на грунте двигатели молчат");
        let y = s.pos.y;
        run(&mut s, &cfg, go(0.0, 1.0), 3.0);
        assert!(s.pos.y > y + 3.0 && !s.landed());
    }
}

#[test]
fn result_does_not_depend_on_fps() {
    let cfg = cfg();
    let script = |tick: u64| match tick / 90 {
        0 => go(1.0, 1.0),
        1 => Command {
            thrust: v2(1.0, 0.0),
            boost: true,
        },
        2 => go(-1.0, -1.0),
        _ => IDLE,
    };
    let fly = |fps: u64| {
        let (mut s, mut clock, mut tick) = (ship(&cfg, 0, 200.0), Clock::default(), 0);
        let second = 1_000_000_000u64;
        for frame in 0..fps * 6 {
            let dt = (frame + 1) * second / fps - frame * second / fps;
            for _ in 0..clock.advance(Duration::from_nanos(dt)) {
                s.step(script(tick), &cfg, &Terrain::flat());
                tick += 1;
            }
        }
        (tick, s.pos, s.vel, s.angle, s.fuel)
    };
    let reference = fly(60);
    assert_eq!(reference.0, 6 * TICK_HZ);
    for fps in [24, 30, 47, 144] {
        assert_eq!(fly(fps), reference, "{fps} FPS");
    }
}

#[test]
fn bad_config_is_rejected() {
    for (from, to) in [
        ("gravity = 6.0", "gravity = 0.0"),
        ("^#@@#^", "^#@X#^"),
        ("spool = 0.15", "spol = 0.15"),
    ] {
        assert!(
            Config::parse(&DEFAULT.replacen(from, to, 1)).is_err(),
            "{to}"
        );
    }
}

#[test]
fn shells_pass_through_the_aim_point() {
    use moonfleet::combat::aim_direction;
    for (target, vel) in [
        (v2(150.0, 20.0), v2(0.0, 0.0)),
        (v2(-90.0, -60.0), v2(30.0, 10.0)),
        (v2(5.0, 200.0), v2(-40.0, 0.0)),
    ] {
        let dir = aim_direction(Vec2::ZERO, vel, target, 160.0, 6.0);
        let start = vel + dir * 160.0;
        let closest = (0..4000)
            .map(|i| i as f64 * 0.001)
            .map(|t| (start * t + v2(0.0, -3.0 * t * t) - target).len())
            .fold(f64::MAX, f64::min);
        assert!(closest < 0.5, "{target:?}: {closest}");
    }
}

#[test]
fn guns_fire_only_from_the_facing_side() {
    let cfg = cfg();
    let mut rng = moonfleet::effects::Rng::new(1);
    for i in 0..SHIPS {
        let mut s = ship(&cfg, i, 200.0);
        let ammo = s.ammo;
        let mut shells = Vec::new();
        for _ in 0..TICK_HZ {
            shells.extend(s.operate_guns(v2(100.0, 200.0), true, 6.0, true, &mut rng));
        }
        assert!(!shells.is_empty() && shells.iter().all(|s| s.vel.x > 100.0));
        assert_eq!(s.ammo, ammo - shells.len() as u32);
        s.ammo = 0;
        s.guns.iter_mut().for_each(|g| g.cooldown = 0.0);
        assert!(s
            .operate_guns(v2(100.0, 200.0), true, 6.0, true, &mut rng)
            .is_empty());
    }
}

#[test]
fn hits_break_modules_and_open_holes() {
    let cfg = cfg();
    let mut s = ship(&cfg, 0, 200.0);
    let (from, to) = (s.pos + v2(-40.0, 0.0), s.pos + v2(40.0, 0.0));
    let (first, at) = s.trace(from, to).unwrap();
    s.strike(first, 1e4, Vec2::ZERO);
    assert!(s.destroyed[first] && s.integrity() < 1.0);
    let (second, deeper) = s.trace(from, to).unwrap();
    assert!(second != first && deeper.x > at.x);
    // Попадание в двигатель глушит его, и клавиша ремонта не помогает.
    let engine = s.design.engines[0].modules[0];
    s.strike(engine, 1e4, Vec2::ZERO);
    assert!(s.engines[0].broken);
    s.toggle_engine(0);
    assert!(s.engines[0].broken);
    s.repair();
    assert!(!s.engines[0].broken && s.integrity() > 0.999);
}

#[test]
fn bad_waves_are_rejected() {
    let bad = DEFAULT.replace("waves = [[1],", "waves = [[99],");
    assert!(Config::parse(&bad).unwrap_err().contains("waves"));
}

#[test]
fn ships_bounce_off_each_other_and_break_on_ramming() {
    use moonfleet::collision::collide;
    let cfg = cfg();
    let meet = |speed: f64| {
        let (mut a, mut b) = (ship(&cfg, 0, 200.0), ship(&cfg, 1, 200.0));
        b.pos.x = 60.0;
        a.vel.x = speed;
        let momentum = a.vel * a.mass() + b.vel * b.mass();
        let mut hardest = 0.0f64;
        for _ in 0..(120.0 / speed / DT) as usize {
            a.pos += a.vel * DT;
            b.pos += b.vel * DT;
            hardest = hardest.max(collide(&mut a, &mut b).map_or(0.0, |r| r.speed));
        }
        let after = a.vel * a.mass() + b.vel * b.mass();
        assert!((after - momentum).len() < 1e-6 * momentum.len());
        assert!(a.vel.x < b.vel.x && a.pos.x < b.pos.x, "прошли насквозь");
        assert!((hardest - speed).abs() < speed * 0.2, "{hardest}");
        (a.integrity(), b.integrity())
    };
    assert_eq!(meet(3.0), (1.0, 1.0));
    let (light, medium) = meet(25.0);
    assert!(light < 0.95 && medium < 1.0 && light < medium);
}

#[test]
fn every_player_ship_hovers_and_reaches_its_speed() {
    let cfg = cfg();
    for i in 0..cfg.ships.len() {
        let mut s = ship(&cfg, i, 200.0);
        run(&mut s, &cfg, go(0.0, 0.0), 5.0);
        assert!((s.pos.y - 200.0).abs() < 1.0 && s.angle.abs() < 0.02);
        run(&mut s, &cfg, go(1.0, 0.0), 14.0);
        let max = cfg.ships[i].max_speed;
        let name = &cfg.ships[i].name;
        assert!((s.vel.x - max).abs() < max * 0.05, "{name}: {}", s.vel.x);
        assert!((s.pos.y - 200.0).abs() < 8.0, "{name}: {}", s.pos.y);
    }
}

#[test]
fn ram_hull_hits_harder_and_suffers_less() {
    use moonfleet::collision::collide;
    let cfg = cfg();
    let hit = |ram: f64| {
        let mut own = cfg.ships[4].clone();
        own.ram = ram;
        let mut a = Ship::new(Design::new(&own, &cfg), v2(0.0, 200.0), &cfg);
        let mut b = ship(&cfg, 1, 200.0);
        b.pos.x = 60.0;
        a.vel.x = 30.0;
        for _ in 0..(3.0 / DT) as usize {
            a.pos += a.vel * DT;
            b.pos += b.vel * DT;
            collide(&mut a, &mut b);
        }
        (a.integrity(), b.integrity())
    };
    let (plain, strong) = (hit(1.0), hit(4.0));
    assert!(
        strong.0 > plain.0 && strong.1 < plain.1,
        "{plain:?} {strong:?}"
    );
}
