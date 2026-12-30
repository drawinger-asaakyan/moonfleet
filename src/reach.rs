//! Дорога через интернет без своего сервера. Каждый узнаёт свой внешний адрес у общедоступных
//! серверов STUN, игроки обмениваются кодами, и обе игры шлют пакеты навстречу друг другу:
//! так оба роутера считают пакеты напарника ответом и пропускают их.

use crate::net::random;
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Часть серверов в разных сетях закрыта, поэтому спрашиваем все сразу.
pub const SERVERS: &[&str] = &[
    "stun.cloudflare.com:3478",
    "stun.voip.blackberry.com:3478",
    "global.stun.twilio.com:3478",
    "stun.sipnet.ru:3478",
    "stun.l.google.com:19302",
    "stun.miwifi.com:3478",
];

const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const VERSION: u8 = 1;
/// Без похожих друг на друга букв и цифр.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_BYTES: usize = 15;

/// Как найти игрока: то, что спрятано в коде.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Invite {
    pub host: bool,
    /// Роутер даёт каждому собеседнику новый порт: напарник узнает его, только если его роутер добрее.
    pub strict: bool,
    pub public: SocketAddrV4,
    /// Адрес в домашней сети, если оба за одним роутером.
    pub local: SocketAddrV4,
}

fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0x4d46, |sum: u16, &b| {
        (sum.rotate_left(5) ^ b as u16).wrapping_mul(0x9e35)
    })
}

impl Invite {
    pub fn code(&self) -> String {
        let mut bytes = vec![VERSION << 2 | (self.strict as u8) << 1 | self.host as u8];
        for a in [self.public, self.local] {
            bytes.extend(a.ip().octets());
            bytes.extend(a.port().to_be_bytes());
        }
        bytes.extend(checksum(&bytes).to_be_bytes());
        let (mut code, mut held, mut bits) = (String::new(), 0u32, 0);
        for b in bytes {
            held = held << 8 | b as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                code.push(LETTERS[(held >> bits) as usize & 31] as char);
            }
        }
        code
    }

    /// Находит код в тексте: вокруг могут быть слова из переписки.
    pub fn find(text: &str) -> Option<Invite> {
        text.split_whitespace().find_map(Invite::parse)
    }

    fn parse(word: &str) -> Option<Invite> {
        let (mut bytes, mut held, mut bits) = (Vec::new(), 0u32, 0);
        for c in word.chars() {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let digit = LETTERS.iter().position(|&l| l as char == c)?;
            held = held << 5 | digit as u32;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                bytes.push((held >> bits) as u8);
            }
        }
        if bytes.len() != CODE_BYTES || bits != 0 {
            return None;
        }
        let (body, sum) = bytes.split_at(CODE_BYTES - 2);
        if checksum(body).to_be_bytes() != sum || body[0] >> 2 != VERSION {
            return None;
        }
        let address = |b: &[u8]| {
            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
            SocketAddrV4::new(ip, u16::from_be_bytes([b[4], b[5]]))
        };
        let invite = Invite {
            host: body[0] & 1 == 1,
            strict: body[0] & 2 == 2,
            public: address(&body[1..7]),
            local: address(&body[7..13]),
        };
        let ip = invite.public.ip();
        let usable = !(ip.is_broadcast() || ip.is_multicast() || ip.is_unspecified());
        (usable && invite.public.port() > 0).then_some(invite)
    }

    /// Куда стучаться к напарнику. Домашний адрес годится, только если роутер общий.
    pub fn paths(&self, me: &Invite) -> Vec<SocketAddr> {
        let mut paths = vec![SocketAddr::V4(self.public)];
        if self.public.ip() == me.public.ip() && self.local != self.public {
            paths.push(SocketAddr::V4(self.local));
        }
        paths
    }
}

fn question(id: &[u8; 12]) -> Vec<u8> {
    let mut packet = vec![0, 1, 0, 0];
    packet.extend(COOKIE);
    packet.extend(id);
    packet
}

/// Разбирает ответ STUN: номер вопроса и наш внешний адрес.
fn answer(packet: &[u8]) -> Option<([u8; 12], SocketAddrV4)> {
    if packet.len() < 20 || packet[..2] != [1, 1] || packet[4..8] != COOKIE {
        return None;
    }
    let id = packet[8..20].try_into().ok()?;
    let (mut rest, mut plain) = (&packet[20..], None);
    while rest.len() >= 4 {
        let kind = u16::from_be_bytes([rest[0], rest[1]]);
        let len = u16::from_be_bytes([rest[2], rest[3]]) as usize;
        let value = rest.get(4..4 + len)?;
        if len >= 8 && value[1] == 1 {
            let port = u16::from_be_bytes([value[2], value[3]]);
            let ip = [value[4], value[5], value[6], value[7]];
            match kind {
                // Адрес в ответе прикрыт, чтобы роутеры его не «поправили».
                0x20 => {
                    let ip: [u8; 4] = std::array::from_fn(|i| ip[i] ^ COOKIE[i]);
                    return Some((id, SocketAddrV4::new(ip.into(), port ^ 0x2112)));
                }
                1 => plain = Some((id, SocketAddrV4::new(ip.into(), port))),
                _ => {}
            }
        }
        rest = rest.get(4 + len.next_multiple_of(4)..).unwrap_or(&[]);
    }
    plain
}

/// Открытая дверь: сокет и адрес, по которому его видно снаружи.
pub struct Door {
    pub socket: UdpSocket,
    pub me: Invite,
    /// Ответившие серверы: им пишем, чтобы роутер не забыл о нас.
    alive: Vec<SocketAddr>,
}

impl Door {
    /// Занимает порт и узнаёт внешний адрес. Обычно меньше секунды, не дольше четырёх.
    pub fn open(port: u16, host: bool, servers: &[&str]) -> Result<Door, String> {
        // Постоянный порт удобнее роутеру, но при второй копии игры сойдёт любой.
        let any = Ipv4Addr::UNSPECIFIED;
        let socket = UdpSocket::bind((any, port))
            .or_else(|_| UdpSocket::bind((any, 0)))
            .map_err(|e| e.to_string())?;
        let (seen, alive) = ask(&socket, servers).map_err(|e| e.to_string())?;
        let public = *seen.first().ok_or(
            "не удалось узнать внешний адрес: нет интернета или его закрывает VPN либо брандмауэр",
        )?;
        let local = SocketAddrV4::new(
            home_address(alive[0]).unwrap_or(Ipv4Addr::LOCALHOST),
            socket.local_addr().map_err(|e| e.to_string())?.port(),
        );
        let me = Invite {
            host,
            strict: seen.iter().any(|a| *a != public),
            public,
            local,
        };
        Ok(Door { socket, me, alive })
    }

    /// Пока игроки пересылают коды, напоминает роутеру о себе.
    pub fn keep_open(&self) -> io::Result<Keeper> {
        let socket = self.socket.try_clone()?;
        let (alive, stop) = (self.alive.clone(), Arc::new(AtomicBool::new(false)));
        let flag = stop.clone();
        thread::spawn(move || {
            let mut next = Instant::now();
            while !flag.load(Ordering::Relaxed) {
                if Instant::now() >= next {
                    next += Duration::from_secs(8);
                    for server in &alive {
                        let _ = socket.send_to(&question(&fresh_id()), server);
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        Ok(Keeper(stop))
    }
}

/// Пока жив, дверь не закрывается.
pub struct Keeper(Arc<AtomicBool>);

impl Drop for Keeper {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn fresh_id() -> [u8; 12] {
    let mut id = [0; 12];
    id[..8].copy_from_slice(&random().to_be_bytes());
    id
}

/// Адрес этого компьютера в домашней сети. Ничего не отправляет.
fn home_address(towards: SocketAddr) -> Option<Ipv4Addr> {
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    probe.connect(towards).ok()?;
    match probe.local_addr().ok()? {
        SocketAddr::V4(a) => Some(*a.ip()),
        SocketAddr::V6(_) => None,
    }
}

/// Спрашивает все серверы сразу. Двух ответов достаточно, чтобы понять нрав роутера.
fn ask(socket: &UdpSocket, servers: &[&str]) -> io::Result<(Vec<SocketAddrV4>, Vec<SocketAddr>)> {
    let (found, names) = channel();
    for name in servers {
        // Имя закрытого сервера может искаться долго: у каждого свой поток.
        let (found, name) = (found.clone(), name.to_string());
        thread::spawn(move || {
            let address = name.to_socket_addrs().ok();
            let _ = found.send(address.and_then(|mut all| all.find(SocketAddr::is_ipv4)));
        });
    }
    drop(found);
    socket.set_read_timeout(Some(Duration::from_millis(40)))?;
    let began = Instant::now();
    let mut asked: HashMap<[u8; 12], (SocketAddr, Instant)> = HashMap::new();
    let (mut seen, mut alive, mut first) = (Vec::new(), Vec::new(), None);
    let mut buffer = [0; 1500];
    while alive.len() < 2 && began.elapsed() < Duration::from_secs(4) {
        // Второй ответ ждём недолго: он нужен только для предупреждения.
        if first.is_some_and(|t: Instant| t.elapsed() > Duration::from_millis(1500)) {
            break;
        }
        let long_ago = began - Duration::from_secs(1);
        for address in names.try_iter().flatten() {
            if !asked.values().any(|a| a.0 == address) {
                asked.insert(fresh_id(), (address, long_ago));
            }
        }
        for (id, (address, sent)) in &mut asked {
            if sent.elapsed() > Duration::from_millis(500) {
                *sent = Instant::now();
                let _ = socket.send_to(&question(id), *address);
            }
        }
        let Ok((n, _)) = socket.recv_from(&mut buffer) else {
            // Windows сразу сообщает о закрытых портах: не крутимся вхолостую.
            thread::sleep(Duration::from_millis(5));
            continue;
        };
        if let Some((id, address)) = answer(&buffer[..n]) {
            if let Some((server, _)) = asked.remove(&id) {
                seen.push(address);
                alive.push(server);
                first.get_or_insert(Instant::now());
            }
        }
    }
    socket.set_read_timeout(None)?;
    Ok((seen, alive))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invite() -> Invite {
        Invite {
            host: true,
            strict: false,
            public: "203.0.113.7:51820".parse().unwrap(),
            local: "192.168.0.21:7777".parse().unwrap(),
        }
    }

    #[test]
    fn code_survives_a_chat() {
        for (host, strict) in [(true, false), (false, true)] {
            let me = Invite {
                host,
                strict,
                ..invite()
            };
            let code = me.code();
            assert_eq!(code.len(), 24);
            assert_eq!(Invite::find(&code), Some(me));
            let chat = format!("лови код:  {} \r\n", code.to_lowercase());
            assert_eq!(Invite::find(&chat), Some(me));
        }
    }

    #[test]
    fn typos_are_noticed() {
        let code = invite().code();
        let mut missed = 0;
        for i in 0..code.len() {
            for l in LETTERS {
                let mut bad = code.clone().into_bytes();
                bad[i] = *l;
                let bad = String::from_utf8(bad).unwrap();
                missed += (bad != code && Invite::find(&bad).is_some()) as u32;
            }
        }
        assert_eq!(missed, 0);
        for text in ["", "192.168.1.5", &code[1..], &format!("{code}0"), "привет"] {
            assert_eq!(Invite::find(text), None);
        }
    }

    #[test]
    fn home_path_only_behind_one_router() {
        let (a, mut b) = (invite(), invite());
        b.local = "192.168.0.30:7778".parse().unwrap();
        assert_eq!(b.paths(&a), [b.public.into(), b.local.into()]);
        b.public = "198.51.100.9:7778".parse().unwrap();
        assert_eq!(b.paths(&a), [b.public.into()]);
    }

    #[test]
    fn broken_answers_do_not_crash() {
        let id = [7; 12];
        let mut good = vec![1, 1, 0, 12];
        good.extend(COOKIE);
        good.extend(id);
        good.extend([0, 0x20, 0, 8, 0, 1, 0x21 ^ 0x1e, 0x12 ^ 0x61]);
        good.extend([203 ^ 0x21, 0x12, 113 ^ 0xa4, 7 ^ 0x42]);
        let address = "203.0.113.7:7777".parse().unwrap();
        assert_eq!(answer(&good), Some((id, address)));
        for n in 0..good.len() {
            assert_eq!(answer(&good[..n]), None);
            for b in [0, 1, 255] {
                let mut bad = good.clone();
                bad[n] = b;
                let _ = answer(&bad);
            }
        }
    }
}
