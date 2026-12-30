//! Настоящая сеть под `net`: сокет UDP, адреса и нарочно плохая связь для проверок.

use crate::effects::Rng;
use crate::game::Game;
use crate::net::{random, Guest, Host, PORT};
use crate::physics::Command;
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{channel, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Пакет, который надо отправить не раньше срока.
type Late = (Instant, SocketAddr, Vec<u8>);

/// Искусственно плохая связь: `--net-test delay=150,jitter=30,loss=5,cut=20-35`.
/// Задержка в мс и в одну сторону, потери в процентах, обрыв в секундах от запуска.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trouble {
    pub delay: f64,
    pub jitter: f64,
    pub loss: f64,
    pub cut: Option<(f64, f64)>,
}

impl Trouble {
    pub fn parse(text: &str) -> Option<Trouble> {
        let mut t = Trouble::default();
        for part in text.split(',') {
            let (name, value) = part.split_once('=')?;
            let number = |v: &str| v.parse::<f64>().ok().filter(|v| (0.0..1e5).contains(v));
            match name {
                "delay" => t.delay = number(value)? / 1000.0,
                "jitter" => t.jitter = number(value)? / 1000.0,
                "loss" => t.loss = number(value)? / 100.0,
                "cut" => {
                    let (from, to) = value.split_once('-')?;
                    t.cut = Some((number(from)?, number(to)?));
                }
                _ => return None,
            }
        }
        Some(t)
    }
}

pub struct Wire {
    socket: UdpSocket,
    began: Instant,
    trouble: Trouble,
    rng: Rng,
    /// Нарочно задержанные пакеты: срок не привязан к кадрам.
    late: Option<Sender<Late>>,
}

impl Wire {
    /// `port` 0: любой свободный.
    pub fn open(port: u16, trouble: Trouble) -> io::Result<Wire> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
        socket.set_nonblocking(true)?;
        let late = match trouble.delay + trouble.jitter > 0.0 {
            true => Some(postman(socket.try_clone()?)),
            false => None,
        };
        Ok(Wire {
            socket,
            began: Instant::now(),
            trouble,
            rng: Rng::new(random()),
            late,
        })
    }

    pub fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn down(&self) -> bool {
        let now = self.now();
        (self.trouble.cut).is_some_and(|(from, to)| (from..to).contains(&now))
    }

    /// Всё, что пришло с прошлого раза.
    pub fn receive(&mut self) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut out = Vec::new();
        let mut buffer = [0u8; 2048];
        // Предел на случай, если нас заваливают мусором.
        for _ in 0..500 {
            match self.socket.recv_from(&mut buffer) {
                Ok((n, from)) => out.push((from, buffer[..n].to_vec())),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // Windows сообщает так о закрытом порте на той стороне: ждём дальше.
                Err(_) => {}
            }
        }
        if self.down() {
            out.clear();
        }
        out
    }

    pub fn send(&mut self, packets: Vec<(SocketAddr, Vec<u8>)>) {
        let t = self.trouble;
        for (to, bytes) in packets {
            if self.down() || (t.loss > 0.0 && self.rng.unit() < t.loss) {
                continue;
            }
            if let Some(late) = &self.late {
                let wait = Duration::from_secs_f64(t.delay + t.jitter * self.rng.unit());
                let _ = late.send((Instant::now() + wait, to, bytes));
            } else {
                // Непринятый пакет равен потерянному.
                let _ = self.socket.send_to(&bytes, to);
            }
        }
    }
}

/// Отправляет задержанные пакеты в срок. Живёт, пока открыта связь; нужен только проверкам.
fn postman(socket: UdpSocket) -> Sender<Late> {
    let (sender, inbox) = channel::<Late>();
    std::thread::spawn(move || {
        let mut late: Vec<Late> = Vec::new();
        loop {
            loop {
                match inbox.try_recv() {
                    Ok(packet) => late.push(packet),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            let now = Instant::now();
            late.retain(|(due, to, bytes)| {
                if *due <= now {
                    let _ = socket.send_to(bytes, to);
                }
                *due > now
            });
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    sender
}

/// Кто мы в этой игре.
enum Role {
    Host(Box<Host>),
    Guest(Box<Guest>),
}

/// Совместная игра: роль и её связь.
pub struct Session {
    role: Role,
    wire: Wire,
    trouble: Trouble,
}

impl Session {
    pub fn host(port: u16, config: String, trouble: Trouble) -> io::Result<Session> {
        let wire = Wire::open(port, trouble)?;
        let host = Host::new(config, invitations(port));
        Ok(Session {
            role: Role::Host(Box::new(host)),
            wire,
            trouble,
        })
    }

    pub fn join(address: SocketAddr, trouble: Trouble) -> io::Result<Session> {
        let wire = Wire::open(0, trouble)?;
        let guest = Guest::new(address, wire.now());
        Ok(Session {
            role: Role::Guest(Box::new(guest)),
            wire,
            trouble,
        })
    }

    pub fn is_guest(&self) -> bool {
        matches!(self.role, Role::Guest(_))
    }

    /// Можно записывать кампанию: у второго игрока она появляется после подключения.
    pub fn ready(&self) -> bool {
        match &self.role {
            Role::Host(_) => true,
            Role::Guest(guest) => guest.synced(),
        }
    }

    /// Раз в кадр, до шагов физики.
    pub fn receive(&mut self, game: &mut Game) {
        let now = self.wire.now();
        for (from, bytes) in self.wire.receive() {
            match &mut self.role {
                Role::Host(host) => host.receive(from, &bytes, now, game),
                Role::Guest(guest) => guest.receive(&bytes, now, game),
            }
        }
        match &mut self.role {
            Role::Host(host) => host.update(now, game),
            Role::Guest(guest) => {
                if guest.update(now, game) {
                    self.take_over(game);
                }
            }
        }
    }

    pub fn step(&mut self, game: &mut Game, cmd: Command) {
        match &mut self.role {
            Role::Host(host) => host.step(game, cmd),
            Role::Guest(guest) => guest.step(game, cmd),
        }
    }

    /// Раз в кадр, после шагов физики.
    pub fn send(&mut self, game: &mut Game) {
        let now = self.wire.now();
        let packets = match &mut self.role {
            Role::Host(host) => host.send(now, game),
            Role::Guest(guest) => guest.send(now),
        };
        self.wire.send(packets);
    }

    /// Прощается, чтобы напарник не ждал зря. Повтор на случай потери.
    pub fn close(&mut self) {
        let packets = match &self.role {
            Role::Host(host) => host.goodbye(),
            Role::Guest(guest) => guest.goodbye(),
        };
        for _ in 0..3 {
            for (to, bytes) in &packets {
                let _ = self.wire.socket.send_to(bytes, to);
            }
        }
    }

    /// Создатель пропал: игру ведёт бывший второй игрок, с начала волны.
    fn take_over(&mut self, game: &mut Game) {
        let (Role::Guest(guest), Some(save)) = (&self.role, game.coop_save()) else {
            return;
        };
        let config = guest.config().to_string();
        self.close();
        game.guest = false;
        game.paused = false;
        game.open_seat();
        game.coop_resume(&save);
        let mut host = Host::new(config, Vec::new());
        host.skip_lobby();
        self.role = Role::Host(Box::new(host));
        // На том же компьютере порт может быть занят: тогда играем без приглашений.
        match Wire::open(PORT, self.trouble) {
            Ok(wire) => {
                self.wire = wire;
                let at = invitations(PORT).into_iter().next().unwrap_or_default();
                game.tell(format!("ВЫ СОЗДАТЕЛЬ: {at}"));
            }
            Err(_) => game.tell("ВЫ ВЕДЁТЕ БОЙ ОДИН"),
        }
    }
}

/// Адреса этого компьютера, которые можно продиктовать напарнику.
fn invitations(port: u16) -> Vec<String> {
    let name = (std::env::var("COMPUTERNAME"))
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "localhost".into());
    let mut found: Vec<Ipv4Addr> = (name.as_str(), port)
        .to_socket_addrs()
        .into_iter()
        .flatten()
        .filter_map(|a| match a {
            SocketAddr::V4(a) => Some(*a.ip()),
            SocketAddr::V6(_) => None,
        })
        .filter(|ip| !ip.is_loopback() && !ip.is_link_local())
        .collect();
    // Домашняя сеть почти всегда 192.168: её первой.
    found.sort_by_key(|ip| (ip.octets()[0] != 192, *ip));
    found.dedup();
    found.truncate(4);
    let tail = if port == PORT {
        String::new()
    } else {
        format!(":{port}")
    };
    let mut lines: Vec<String> = found.iter().map(|ip| format!("{ip}{tail}")).collect();
    if lines.is_empty() {
        lines.push("адрес посмотрите командой ipconfig".into());
    }
    lines
}

/// Разбирает адрес создателя: `192.168.1.5`, `192.168.1.5:7000` или имя компьютера.
pub fn address(text: &str) -> Result<SocketAddr, String> {
    let text = text.trim();
    let full = if text.contains(':') {
        text.to_string()
    } else {
        format!("{text}:{PORT}")
    };
    // Пустое имя Windows считает этим же компьютером.
    (Some(&full).filter(|f| !f.starts_with(':')))
        .and_then(|f| f.to_socket_addrs().ok())
        .and_then(|mut all| all.find(SocketAddr::is_ipv4))
        .ok_or_else(|| format!("не понимаю адрес «{text}», нужен вид 192.168.1.5"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_trouble_are_parsed() {
        assert_eq!(address(" 10.0.0.2 "), Ok(([10, 0, 0, 2], PORT).into()));
        assert_eq!(address("10.0.0.2:80"), Ok(([10, 0, 0, 2], 80).into()));
        assert!(address(":7777").is_err());
        assert!(address("").is_err() && address("10.0.0.2:x").is_err());
        let t = Trouble::parse("delay=150,loss=5,cut=20-35").unwrap();
        assert_eq!((t.delay, t.loss, t.cut), (0.15, 0.05, Some((20.0, 35.0))));
        assert!(Trouble::parse("delay=x").is_none() && Trouble::parse("ping=1").is_none());
    }

    #[test]
    fn packets_cross_a_real_socket() {
        let mut a = Wire::open(0, Trouble::default()).unwrap();
        let mut b = Wire::open(0, Trouble::default()).unwrap();
        let to = |w: &Wire| {
            let port = w.socket.local_addr().unwrap().port();
            SocketAddr::from(([127, 0, 0, 1], port))
        };
        // Закрытый порт не должен мешать.
        a.send(vec![(([127, 0, 0, 1], 9).into(), vec![0])]);
        a.send(vec![(to(&b), b"abc".to_vec())]);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let got = b.receive();
        assert_eq!((got.len(), got[0].1.as_slice()), (1, b"abc".as_slice()));
        assert!(a.receive().is_empty());
    }

    /// Две игры через настоящие сокеты в настоящем времени: задержка не больше заданной с запасом.
    #[test]
    fn two_sessions_keep_the_asked_delay() {
        use crate::config::{Config, DEFAULT};
        let trouble = Trouble::parse("delay=25").unwrap();
        let mut host = Session::host(0, DEFAULT.into(), trouble).unwrap();
        let port = host.wire.socket.local_addr().unwrap().port();
        let mut guest = Session::join(([127, 0, 0, 1], port).into(), trouble).unwrap();
        let game = || Game::new(Config::parse(DEFAULT).unwrap(), (120, 40));
        let (mut h, mut g) = (game(), game());
        h.open_seat();
        h.begin_campaign();
        g.guest = true;
        let mut seen = Vec::new();
        for i in 0..240 {
            for (session, game) in [(&mut host, &mut h), (&mut guest, &mut g)] {
                session.receive(game);
                (0..2).for_each(|_| session.step(game, Command::default()));
                session.send(game);
            }
            if i % 30 == 0 {
                seen.push(g.ping.unwrap_or(-1.0) as i32);
            }
            std::thread::sleep(std::time::Duration::from_micros(16_600));
        }
        println!("{seen:?}");
        let ping = g.ping.unwrap();
        assert!(ping > 40.0 && ping < 130.0, "{ping} мс: {seen:?}");
    }
}
