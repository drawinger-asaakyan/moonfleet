//! Встреча двух игр без экрана: `meet host|join СЕКУНД СЕРВЕР...`. Печатает свой код, ждёт код
//! напарника на входе, играет и пишет итог. Нужна `tools/nat.sh`.

use moonfleet::config::{Config, DEFAULT};
use moonfleet::game::Game;
use moonfleet::input::Key;
use moonfleet::physics::Command;
use moonfleet::reach::{Door, Invite};
use moonfleet::wire::{Session, Trouble};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let host = args[0] == "host";
    let seconds: f64 = args[1].parse().expect("секунды");
    let servers: Vec<&str> = args[2..].iter().map(String::as_str).collect();
    let door = Door::open(7777, host, &servers).expect("дверь");
    let keeper = door.keep_open().expect("сторож");
    println!("{}", door.me.code());
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).expect("код");
    let mate = Invite::find(&line).expect("код напарника");
    drop(keeper);
    let strict = door.me.strict;
    let mut session = Session::meet(door, mate, DEFAULT.into(), Trouble::default()).expect("связь");
    let mut game = Game::new(Config::parse(DEFAULT).expect("config"), (120, 40));
    game.guest = !host;
    if host {
        game.open_seat();
        game.begin_campaign();
    }
    let (began, mut met, mut held) = (Instant::now(), None, false);
    while began.elapsed().as_secs_f64() < seconds {
        session.receive(&mut game);
        let joined = game.hold.is_none() && game.mate_here();
        if joined && met.is_none() {
            met = Some(began.elapsed().as_secs_f64());
            game.press(Key::Quit);
        }
        // Второй заканчивает на две секунды раньше: конец не смотрим.
        if began.elapsed().as_secs_f64() < seconds - 3.0 {
            held = joined && game.time > 1.0;
        }
        for _ in 0..2 {
            session.step(&mut game, Command::default());
        }
        session.send(&mut game);
        std::thread::sleep(Duration::from_millis(16));
    }
    match met {
        Some(t) => println!(
            "встретились за {t:.1} с, задержка {:.0} мс, играли: {held}, строгий: {strict}",
            game.ping.unwrap_or(-1.0)
        ),
        None => println!("не встретились, строгий: {strict}"),
    }
}
