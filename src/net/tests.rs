//! Две игры в одном тесте, между ними сеть с задержкой, потерями и обрывами. Время условное.

use super::*;
use crate::combat::lead;
use crate::config::DEFAULT;
use crate::forge::ALL;
use crate::input::Key;

const FRAME: f64 = 1.0 / 60.0;

struct World {
    host: Host,
    guest: Guest,
    h: Game,
    g: Game,
    now: f64,
    /// Пакеты в пути: когда дойдут, создателю ли.
    wire: Vec<(f64, bool, Vec<u8>)>,
    delay: f64,
    jitter: f64,
    loss: f64,
    down: bool,
    rng: Rng,
    /// Приказы игроков.
    fly: [Command; 2],
    /// Оба целятся в ближайшего врага и стреляют.
    fight: bool,
    biggest: usize,
}

fn addr(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn new_game() -> Game {
    let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
    g.open_seat();
    g.begin_campaign();
    g
}

fn aim(g: &mut Game) {
    g.trigger = false;
    let Some(at) = (g.nearest_enemy(g.ship.pos)).map(|e| lead(&g.ship, e)) else {
        return;
    };
    let c = (at - g.camera) * (1.0 / g.zoom);
    let (x, y) = (75.0 + c.x, 22.5 - c.y / 2.0);
    if (0.0..150.0).contains(&x) && (0.0..45.0).contains(&y) {
        (g.aim, g.trigger) = ((x as u16, y as u16), true);
    }
}

impl World {
    fn new(delay_ms: f64, loss: f64) -> World {
        let mut w = World {
            host: Host::new(DEFAULT.into(), vec!["адрес".into()]),
            guest: Guest::new(addr(1), 0.0),
            h: new_game(),
            g: Game::new(Config::parse(DEFAULT).unwrap(), (150, 45)),
            now: 0.0,
            wire: Vec::new(),
            delay: delay_ms / 1000.0,
            jitter: delay_ms / 5000.0,
            loss,
            down: false,
            rng: Rng::new(9),
            fly: [Command::default(); 2],
            fight: false,
            biggest: 0,
        };
        w.g.guest = true;
        w
    }

    fn post(&mut self, packets: Vec<(SocketAddr, Vec<u8>)>, to_host: bool) {
        for (_, bytes) in packets {
            assert!(bytes.len() <= 1200);
            if bytes[2] == Kind::Snapshot as u8 {
                self.biggest = self.biggest.max(bytes.len() * bytes[24] as usize);
            }
            if self.down || self.rng.unit() < self.loss {
                continue;
            }
            let late = self.delay + self.rng.unit() * self.jitter;
            self.wire.push((self.now + late, to_host, bytes));
        }
    }

    fn frame(&mut self) {
        self.now += FRAME;
        let now = self.now;
        let (due, rest) = (self.wire.drain(..)).partition(|p: &(f64, bool, _)| p.0 <= now);
        self.wire = rest;
        for (_, to_host, bytes) in due {
            if to_host {
                self.host.receive(addr(2), &bytes, now, &mut self.h);
            } else {
                self.guest.receive(addr(1), &bytes, now, &mut self.g);
            }
        }
        self.host.update(now, &mut self.h);
        self.guest.update(now, &mut self.g);
        if self.fight {
            aim(&mut self.h);
            aim(&mut self.g);
        }
        for _ in 0..2 {
            self.host.step(&mut self.h, self.fly[0]);
            self.guest.step(&mut self.g, self.fly[1]);
        }
        let out = self.host.send(now, &mut self.h);
        self.post(out, false);
        let out = self.guest.send(now);
        self.post(out, true);
        self.h.cues.clear();
        self.g.cues.clear();
    }

    fn run(&mut self, seconds: f64) {
        (0..(seconds / FRAME).round() as usize).for_each(|_| self.frame());
    }

    /// Пропускает разговор и доводит обоих до боя.
    fn joined(delay_ms: f64, loss: f64) -> World {
        let mut w = World::new(delay_ms, loss);
        w.run(3.0);
        w.g.press(Key::Quit);
        w.h.press(Key::Quit);
        w.run(1.0 + delay_ms / 300.0);
        assert!(matches!(w.h.stage, Stage::Fight) && matches!(w.g.stage, Stage::Fight));
        w
    }

    fn mate(&mut self) -> &mut Ship {
        &mut self.h.mate.as_mut().unwrap().ship
    }

    fn win(&mut self) {
        while self.h.enemies.is_empty() {
            self.frame();
        }
        (self.h.enemies.iter_mut()).for_each(|e| e.ship.dead = true);
        self.run(0.5);
        assert!(self.h.victorious() && self.g.victorious());
    }
}

/// Насколько картина второго игрока расходится с настоящей, когда всё успокоилось.
fn gap(w: &World) -> f64 {
    let mate = w.h.mate_ship().unwrap();
    let own = (w.g.ship.pos - mate.pos).len();
    own.max((w.g.mate_ship().unwrap().pos - w.h.ship.pos).len())
}

#[test]
fn two_ships_fly_in_one_battle() {
    for (delay, loss) in [(0.0, 0.0), (25.0, 0.0), (75.0, 0.05), (150.0, 0.1)] {
        let mut w = World::joined(delay, loss);
        w.guest.worst = 0.0;
        for i in 0..16 {
            let turn = i as f64;
            w.fly[0].thrust = v2(turn.sin(), 0.3);
            w.fly[1] = Command {
                thrust: v2((turn * 1.7).cos(), (turn * 0.9).sin() * 0.6),
                boost: i % 3 == 0,
            };
            w.run(0.25);
        }
        // Свой корабль слушается сразу: поправки почти незаметны.
        assert!(w.guest.worst < 2.5, "{delay} мс: рывок {}", w.guest.worst);
        w.fly = [Command::default(); 2];
        w.run(3.0);
        assert!(gap(&w) < 0.5, "{delay} мс: расхождение {}", gap(&w));
    }
}

#[test]
fn own_ship_answers_before_the_host_does() {
    let mut w = World::joined(300.0, 0.0);
    let before = w.g.ship.vel.x;
    w.fly[1].thrust = v2(1.0, 0.0);
    w.run(0.2);
    assert!(w.g.ship.vel.x > before + 0.5);
    assert!(w.h.mate_ship().unwrap().vel.x.abs() < 0.1);
}

#[test]
fn second_player_hits_what_he_sees() {
    for (delay, loss) in [(0.0, 0.0), (75.0, 0.05), (150.0, 0.1)] {
        let mut w = World::joined(delay, loss);
        while w.h.enemies.is_empty() {
            w.frame();
        }
        w.run(1.0);
        // Создатель не стреляет, бьёт только второй.
        w.h.cfg.battle.waves = vec![vec![1]];
        let mut spent = 0;
        for _ in 0..(40.0 / FRAME) as usize {
            aim(&mut w.g);
            w.frame();
            w.h.ship.repair();
            w.mate().shield = 0.0;
            spent += w.g.shells.iter().filter(|s| s.owner == 1).count();
            if w.h.kills > 0 {
                break;
            }
        }
        assert!(spent > 0 && w.h.kills == 1, "{delay} мс: не попал");
    }
}

#[test]
fn world_ahead_matches_the_real_one() {
    let mut w = World::joined(75.0, 0.02);
    while w.h.enemies.is_empty() {
        w.frame();
    }
    w.run(2.0);
    // Где враг будет у создателя, когда до него дойдёт это нажатие.
    let (seq, seen) = (w.guest.seq, w.g.enemies[0].ship.pos);
    while w.host.peer.as_ref().unwrap().seen < seq {
        w.frame();
    }
    let miss = (w.h.enemies[0].ship.pos - seen).len();
    assert!(miss < 2.0, "{miss}");
}

#[test]
fn break_freezes_both_and_the_battle_goes_on() {
    let mut w = World::joined(25.0, 0.0);
    while w.h.enemies.is_empty() {
        w.frame();
    }
    w.run(1.0);
    w.down = true;
    w.run(2.0);
    assert!(w.h.hold.is_some() && w.g.hold.is_some());
    let place = (w.h.ship.pos, w.h.enemies[0].ship.pos, w.h.time);
    w.run(5.0);
    assert_eq!(
        place,
        (w.h.ship.pos, w.h.enemies[0].ship.pos, w.h.time),
        "мир должен стоять"
    );
    // Раньше 30 с одному не продолжить.
    w.h.press(Key::Confirm);
    w.run(0.1);
    assert!(w.h.hold.is_some() && w.h.mate_here());
    w.down = false;
    w.run(1.0);
    assert!(w.h.hold.is_none() && w.g.hold.is_none());
    assert!(w.h.time > place.2 && w.h.enemies.len() == 1);
    w.run(2.0);
    assert!(gap(&w) < 1.0, "{}", gap(&w));
}

#[test]
fn host_goes_on_alone_and_the_mate_returns() {
    let mut w = World::joined(25.0, 0.0);
    w.down = true;
    w.run(32.0);
    let hold = w.h.hold.clone().unwrap();
    assert!(hold.can_go && w.g.hold.as_ref().unwrap().can_go);
    w.h.press(Key::Confirm);
    w.run(1.0);
    assert!(w.h.hold.is_none() && !w.h.mate_here());
    let time = w.h.time;
    w.run(1.0);
    assert!(w.h.time > time + 0.9);
    w.down = false;
    w.run(1.5);
    assert!(w.h.mate_here() && w.g.hold.is_none());
    w.run(2.0);
    assert!(gap(&w) < 1.0, "{}", gap(&w));
}

#[test]
fn second_player_can_take_over() {
    let mut w = World::joined(25.0, 0.0);
    w.win();
    w.down = true;
    w.run(32.0);
    w.g.press(Key::Confirm);
    assert!(w.guest.update(w.now, &mut w.g));
    // Его копия кампании: он на первом месте, создатель на втором.
    let (mine, theirs) = (w.g.coop_save().unwrap(), w.h.coop_save().unwrap());
    assert_eq!((mine.id, mine.wave), (theirs.id, 1));
    assert_eq!((&mine.me, &mine.mate), (&theirs.mate, &theirs.me));
    let mut alone = new_game();
    alone.coop_resume(&mine);
    assert_eq!((alone.wave, alone.trophies), (1, 60));
    assert_eq!(alone.coop_save().unwrap(), mine);
}

#[test]
fn goodbye_does_not_make_anyone_wait() {
    let mut w = World::joined(25.0, 0.0);
    let bye = w.guest.goodbye();
    w.post(bye, true);
    w.host
        .receive(addr(2), &w.wire.last().unwrap().2.clone(), w.now, &mut w.h);
    assert!(!w.h.mate_here());
    w.host.update(w.now, &mut w.h);
    assert!(w.h.hold.is_none());

    let mut w = World::joined(25.0, 0.0);
    let bye = w.host.goodbye();
    w.guest.receive(addr(1), &bye[0].1, w.now, &mut w.g);
    w.guest.update(w.now, &mut w.g);
    assert!(w.g.hold.as_ref().unwrap().can_go);
}

#[test]
fn restarted_second_player_gets_his_place_back() {
    let mut w = World::joined(25.0, 0.0);
    w.win();
    w.h.mate.as_mut().unwrap().levels[2] = 3;
    w.guest = Guest::new(addr(1), w.now);
    w.g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
    w.g.guest = true;
    w.wire.clear();
    w.run(6.0);
    assert!(w.g.hold.is_none() && w.h.hold.is_none(), "{:?}", w.g.hold);
    assert_eq!((w.g.levels[2], w.g.trophies, w.g.wave), (3, 60, 1));
}

#[test]
fn restarted_host_is_joined_again() {
    let mut w = World::joined(25.0, 0.0);
    w.win();
    let save = w.h.coop_save().unwrap();
    w.host = Host::new(DEFAULT.into(), Vec::new());
    w.h = new_game();
    w.h.coop_resume(&save);
    w.wire.clear();
    w.run(4.0);
    assert!(w.g.hold.is_none() && w.h.mate_here(), "{:?}", w.g.hold);
    assert!(matches!(w.g.stage, Stage::Talk(_)) && w.g.trophies == 60);
}

#[test]
fn talk_waits_for_both() {
    let mut w = World::new(25.0, 0.05);
    w.run(2.0);
    let at = |g: &Game| match &g.stage {
        Stage::Talk(t) => (t.at, t.finished()),
        _ => (99, false),
    };
    assert_eq!((at(&w.h).0, at(&w.g).0), (0, 0));
    // Первое нажатие допечатывает, второе согласие; нужен и второй игрок.
    for _ in 0..3 {
        w.h.press(Key::Confirm);
        w.run(0.4);
    }
    assert_eq!(at(&w.h), (0, true));
    assert_eq!(w.g.mate.as_ref().unwrap().vote, Vote::Next);
    w.g.press(Key::Confirm);
    w.run(0.4);
    assert_eq!((at(&w.h).0, at(&w.g).0), (1, 1));
    // Один пропускает, другой дочитывает.
    w.g.press(Key::Quit);
    let mut presses = 0;
    while matches!(w.h.stage, Stage::Talk(_)) {
        w.h.press(Key::Confirm);
        w.run(0.5);
        presses += 1;
        assert!(presses < 30);
    }
    assert!(presses > 1 && matches!(w.g.stage, Stage::Fight));
}

#[test]
fn forge_has_two_purses_and_one_door() {
    let mut w = World::joined(25.0, 0.0);
    w.win();
    w.run(4.0);
    w.h.press(Key::Quit);
    w.g.press(Key::Quit);
    w.run(1.0);
    assert!(matches!(w.h.stage, Stage::Forge(0)) && matches!(w.g.stage, Stage::Forge(0)));
    assert_eq!((w.h.trophies, w.g.trophies), (60, 60));
    w.g.press(Key::Down);
    w.g.press(Key::Confirm);
    w.g.press(Key::NextShip);
    w.run(0.5);
    let mate = w.h.mate.as_ref().unwrap();
    assert_eq!((mate.levels[1], mate.trophies, w.h.trophies), (1, 30, 60));
    assert_eq!((w.g.levels[1], w.g.trophies, w.h.levels[1]), (1, 30, 0));
    assert_eq!(w.g.base().name, w.g.cfg.ships[1].name);
    assert!(mate.ship.design.cfg.shield > 0.0 && w.g.ship.design.cfg.shield > 0.0);
    // Дороже кошелька не купить.
    w.g.press(Key::Confirm);
    w.run(0.5);
    assert_eq!(w.g.levels[1], 1);

    w.g.press(Key::Quit);
    w.run(1.0);
    assert!(matches!(w.h.stage, Stage::Forge(_)));
    while !matches!(w.h.stage, Stage::Forge(row) if row == ALL.len()) {
        w.h.press(Key::Down);
    }
    w.h.press(Key::Confirm);
    w.run(0.5);
    assert!(matches!(w.h.stage, Stage::Fight) && matches!(w.g.stage, Stage::Fight));
    assert!(w.h.next_wave.is_some() && w.g.next_wave.is_some());
}

#[test]
fn fallen_player_watches_and_comes_back() {
    let mut w = World::joined(25.0, 0.0);
    while w.h.enemies.is_empty() {
        w.frame();
    }
    w.mate().abandon();
    w.run(12.0);
    assert!(w.g.ship.crashed && w.h.ship.alive() && w.h.wave == 1);
    let look = (w.g.camera - w.h.ship.pos).len();
    assert!(look < 90.0, "камера в {look} м от напарника");
    // Повтор волны рано: бой идёт.
    w.g.press(Key::Restart);
    w.run(0.5);
    assert_eq!(w.h.enemies.len(), 1);
    w.win();
    assert!(w.g.ship.alive() && w.g.ship.integrity() > 0.99);
}

#[test]
fn wave_repeats_when_both_are_down() {
    let mut w = World::joined(25.0, 0.0);
    w.win();
    w.run(4.0);
    w.h.press(Key::Quit);
    w.g.press(Key::Quit);
    w.run(1.0);
    w.h.press(Key::Quit);
    w.g.press(Key::Quit);
    w.run(7.0);
    assert_eq!((w.h.wave, w.g.wave), (2, 2));
    w.h.enemies[0].ship.dead = true;
    w.run(0.3);
    assert!(w.g.trophies > 60);
    let saved = w.h.coop_save();
    w.mate().abandon();
    w.h.ship.abandon();
    w.run(12.0);
    assert!(w.h.ship.crashed && w.g.ship.crashed);
    w.g.press(Key::Restart);
    w.run(0.5);
    assert_eq!((w.h.wave, w.h.trophies, w.g.trophies), (1, 60, 60));
    assert!(w.g.ship.alive() && w.h.ship.alive() && w.g.enemies.is_empty());
    assert_eq!(w.h.coop_save(), saved);
}

#[test]
fn either_player_can_pause() {
    let mut w = World::joined(50.0, 0.05);
    w.g.press(Key::Pause);
    w.run(0.5);
    assert!(w.h.paused && w.g.paused);
    let (time, place) = (w.h.time, w.g.ship.pos);
    w.run(2.0);
    assert!(w.h.time == time && w.g.ship.pos == place);
    w.h.press(Key::Pause);
    w.run(0.5);
    assert!(!w.h.paused && !w.g.paused && w.h.time > time);
}

#[test]
fn single_campaign_file_is_never_written_from_coop() {
    let w = World::joined(25.0, 0.0);
    assert!(w.h.save().is_none() && w.g.save().is_none());
    assert!(w.h.coop_save().is_some());
}

#[test]
fn strangers_and_garbage_are_ignored() {
    let mut w = World::joined(25.0, 0.0);
    let mut rng = Rng::new(3);
    let sample = w.guest.send(w.now).pop().unwrap().1;
    let snapshot = loop {
        w.now += 0.05;
        if let Some(p) = w.host.send(w.now, &mut w.h).pop() {
            break p.1;
        }
    };
    for i in 0..4000 {
        for (bytes, to_host) in [(&sample, true), (&snapshot, false)] {
            let mut bad = bytes.clone();
            for _ in 0..=i % 4 {
                let at = (rng.unit() * bad.len() as f64) as usize;
                bad[at] = (rng.unit() * 256.0) as u8;
            }
            bad.truncate((rng.unit() * 2.0 * bad.len() as f64) as usize);
            if to_host {
                w.host.receive(addr(2), &bad, w.now, &mut w.h);
            } else {
                w.guest.receive(addr(1), &bad, w.now, &mut w.g);
            }
        }
        if i % 40 == 0 {
            w.frame();
        }
    }
    assert!(w.h.ship.pos.x.is_finite() && w.g.ship.pos.x.is_finite());

    // Третьему места нет, чужая версия не войдёт.
    let mut w = World::joined(25.0, 0.0);
    let mut third = Guest::new(addr(1), 0.0);
    let hello = third.send(1.0).remove(0).1;
    w.host.receive(addr(3), &hello, w.now, &mut w.h);
    let answer = w.host.send(w.now, &mut w.h);
    third.receive(addr(1), &answer[0].1, 1.0, &mut w.g);
    assert_eq!(third.refused, Some(Refusal::Busy));
    let old = cut(Kind::Hello, 77, 0, 1, &Hello { proto: 0 });
    w.host.receive(addr(3), &old[0], w.now, &mut w.h);
    let answer = w.host.send(w.now, &mut w.h);
    let p = Packet::parse(&answer[0].1).unwrap();
    assert_eq!(Assembler::default().add(&p), Some(Refusal::Version));
    assert!(w.h.mate_here());
}

/// Кампания автопилотом по плохой связи: ничего не ломается, картины сходятся.
#[test]
fn campaign_survives_a_bad_line() {
    let mut w = World::joined(75.0, 0.05);
    w.fight = true;
    let mut steer = Rng::new(4);
    let mut waves = 0;
    for tick in 0..(150.0 / FRAME) as usize {
        w.frame();
        if tick % 40 == 0 {
            for g in [&mut w.h, &mut w.g] {
                match g.stage {
                    Stage::Fight if !g.anyone_alive() => g.press(Key::Restart),
                    Stage::Fight if tick % 200 == 0 => g.press(Key::Missile),
                    Stage::Fight => {}
                    Stage::Talk(_) => g.press(Key::Quit),
                    Stage::Forge(row) => {
                        let rich = forge::price(g.levels[row.min(7)]);
                        let buys = rich.is_some_and(|p| p <= g.trophies);
                        g.press(if buys { Key::Confirm } else { Key::Quit });
                    }
                }
            }
        }
        if tick % 90 == 0 {
            for (i, g) in [&w.h, &w.g].into_iter().enumerate() {
                let up = if g.ship.pos.y < 90.0 { 0.5 } else { -0.1 };
                w.fly[i].thrust = v2(steer.range(-0.7, 0.7), up);
            }
        }
        waves = waves.max(w.h.wave);
        assert!(w.h.hold.is_none(), "связь сочли потерянной");
    }
    println!("волна {waves}, самый большой снимок {} байт", w.biggest);
    assert!(waves >= 3, "дошли только до {waves} волны");
    assert_eq!(
        (w.g.wave, w.g.levels),
        (w.h.wave, w.h.mate.as_ref().unwrap().levels)
    );
}

/// Очередь записей не копит лишнюю задержку.
#[test]
fn delay_stays_close_to_the_real_one() {
    for delay in [0.0, 25.0, 75.0, 150.0] {
        let mut w = World::joined(delay, 0.03);
        w.run(4.0);
        let (ping, real) = (w.guest.ping, delay * 2.0 + w.jitter * 1000.0);
        println!("связь {real} мс, на экране {ping:.0} мс");
        assert!(ping < real + 90.0, "{delay}: {ping}");
        // Окно создателя подвисло: запас должен рассосаться.
        for _ in 0..40 {
            w.now += FRAME;
            let now = w.now;
            w.guest.update(now, &mut w.g);
            (0..2).for_each(|_| w.guest.step(&mut w.g, Command::default()));
            let out = w.guest.send(now);
            w.post(out, true);
        }
        w.run(5.0);
        assert!(w.guest.ping < real + 90.0, "{delay}: {}", w.guest.ping);
    }
}

/// Пакет, застрявший в пути, приходит после прощания и не отменяет его.
#[test]
fn late_packets_do_not_undo_goodbye() {
    let mut w = World::joined(25.0, 0.0);
    let snapshot = loop {
        w.now += 0.05;
        if let Some(p) = w.host.send(w.now, &mut w.h).pop() {
            break p.1;
        }
    };
    let bye = w.host.goodbye().remove(0).1;
    w.guest.receive(addr(1), &bye, w.now, &mut w.g);
    w.guest.receive(addr(1), &snapshot, w.now, &mut w.g);
    w.guest.update(w.now, &mut w.g);
    assert_eq!(w.g.hold.as_ref().unwrap().lines[0], "НАПАРНИК ЗАКРЫЛ ИГРУ");

    let mut w = World::joined(25.0, 0.0);
    w.guest.step(&mut w.g, Command::default());
    let input = w.guest.send(w.now).pop().unwrap().1;
    let bye = w.guest.goodbye().remove(0).1;
    w.host.receive(addr(2), &bye, w.now, &mut w.h);
    w.host.receive(addr(2), &input, w.now, &mut w.h);
    w.host.update(w.now, &mut w.h);
    assert!(!w.h.mate_here() && w.h.hold.is_none());
}

#[test]
fn craters_and_paint_reach_the_other_player() {
    let mut w = World::joined(75.0, 0.1);
    let paint = |seed| Livery::random(seed);
    (w.h.livery, w.g.livery) = (paint(1), paint(2));
    // Больше кусков, чем влезает в один снимок.
    for i in 0..40 {
        w.h.terrain.crater(100.0 + i as f64 * 25.0, 6.0, 1.0);
    }
    w.run(2.0);
    let same = |w: &World| {
        (0..2400).all(|i| {
            let x = i as f64 * 0.5;
            (w.h.terrain.height(x), w.h.terrain.soot(x))
                == (w.g.terrain.height(x), w.g.terrain.soot(x))
        })
    };
    assert!(same(&w) && w.g.terrain.soot(100.0) > 0.9);
    let mate = |g: &Game| g.mate.as_ref().unwrap().livery;
    assert_eq!((mate(&w.h), mate(&w.g)), (paint(2), paint(1)));

    // Вошедший заново видит то же поле боя.
    w.guest = Guest::new(addr(1), w.now);
    w.g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
    w.g.guest = true;
    w.wire.clear();
    w.run(6.0);
    assert!(same(&w) && w.g.terrain.soot(100.0) > 0.9);
    w.h.terrain.heal();
    w.run(2.0);
    assert!(same(&w) && w.g.terrain.soot(100.0) == 0.0);
}

#[test]
fn rebuilt_ships_reach_the_other_player() {
    let mut w = World::joined(75.0, 0.1);
    let plan = |g: &Game, glyphs: &str| {
        let base = &g.cfg.ships[0];
        let mut art: Vec<String> = base.art.iter().map(|l| l.replace('^', "#")).collect();
        art.insert(0, format!("{glyphs:^12}"));
        assert!(yard::faults(base, &art, &g.cfg).is_empty());
        (base.name.clone(), art)
    };
    w.h.next_wave = Some(90.0);
    let ((name, cheap), (_, dear)) = (plan(&w.h, "cc##cc"), plan(&w.h, "SSS"));
    w.h.designs.insert(name.clone(), cheap.clone());
    w.h.order_refit();
    w.g.designs.insert(name.clone(), cheap.clone());
    w.run(2.0);
    for g in [&w.h, &w.g] {
        let m = g.mate.as_ref().unwrap();
        assert_eq!((&g.fit, &m.fit), (&cheap, &cheap));
        assert_eq!((g.ship.guns.len(), m.ship.guns.len()), (6, 6));
    }
    // Дорогой чертёж второму не по карману, потом хватает.
    w.g.designs.insert(name.clone(), dear.clone());
    w.run(2.0);
    assert_eq!(w.g.fit, cheap);
    let price = yard::surcharge(&w.h.cfg.ships[0], &dear, &w.h.cfg);
    w.h.mate.as_mut().unwrap().trophies = price + 3;
    w.g.designs.insert(name.clone(), Vec::new());
    w.run(1.0);
    assert!(w.g.fit.is_empty());
    w.g.designs.insert(name, dear.clone());
    w.run(1.0);
    assert_eq!((&w.g.fit, w.g.trophies, w.g.invested), (&dear, 3, price));
    // Сохранение и негодный чертёж.
    assert_eq!(w.h.coop_save().unwrap().mate.fit, dear);
    w.g.designs
        .insert(w.g.base().name.clone(), vec!["VVV".into()]);
    w.run(1.0);
    assert_eq!(w.g.fit, dear);
}

/// Ставит врага `kind` перед напарником и разрубает его лучом напарника.
fn cut_in_half(w: &mut World, kind: usize) -> usize {
    let lance = w.h.cfg.weapons.iter().position(|x| x.gun.beam > 0.0);
    let gun = w.h.cfg.weapons[lance.unwrap()].gun;
    w.h.enemies.clear();
    w.h.next_wave = Some(1e6);
    let at = w.mate().pos + v2(70.0, 90.0);
    w.h.add_enemy(kind, at);
    w.h.enemies[0].ship.shield = 0.0;
    let bridge = w.h.enemies[0].ship.clone();
    let m = (bridge.design.modules.iter())
        .find(|m| m.kind == crate::ship::ModuleKind::Bridge)
        .unwrap();
    let from = bridge.to_world(m.pos) + v2(0.0, 40.0);
    w.h.lance(Shell {
        pos: from,
        vel: v2(0.0, -gun.speed),
        damage: gun.damage * 3.0,
        friendly: true,
        owner: 1,
        age: 0.0,
        beam: gun.beam,
    });
    w.h.enemies.len()
}

#[test]
fn severed_ships_look_the_same_to_both() {
    for kind in [2, 3, 10] {
        let mut w = World::joined(60.0, 0.05);
        let n = cut_in_half(&mut w, kind);
        assert!(n > 1, "враг {kind}: кусков {n}");
        w.run(0.6);
        for e in w.h.enemies.iter().filter(|e| !e.ship.crashed) {
            let twin = w.g.enemies.iter().find(|t| t.id == e.id);
            let twin = twin.unwrap_or_else(|| panic!("нет куска {} врага {kind}", e.id));
            assert_eq!(twin.ship.design.stamp, e.ship.design.stamp);
            let (a, b) = (&twin.ship.design, &e.ship.design);
            assert_eq!(a.contacts.len(), b.contacts.len());
            let far = (twin.ship.pos - e.ship.pos).len();
            assert!(far < 12.0, "враг {kind}: {far}");
        }
        println!(
            "враг {kind}: кусков {n}, самый большой снимок {}",
            w.biggest
        );
    }
}

#[test]
fn mate_warps_at_once_and_agrees_with_the_host() {
    let mut w = World::joined(120.0, 0.0);
    let from = w.g.ship.pos;
    w.g.aim = (110, 8);
    let goal = w.g.aim_point();
    w.g.press(Key::Warp);
    w.run(1.5 * FRAME);
    // У себя прыгает сразу, не дожидаясь ответа.
    assert!(
        (w.g.ship.pos - from).len() > 15.0,
        "{:?} {goal:?}",
        w.g.ship.pos
    );
    w.run(1.0);
    assert!((w.mate().pos - from).len() > 15.0);
    assert!(gap(&w) < 3.0, "{}", gap(&w));
    assert!(w.g.ship.warp_cooldown > 3.0 && w.mate().warp_cooldown > 3.0);
}
