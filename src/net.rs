//! Кооператив по сети: пакеты, создатель игры и второй игрок.
//! Сами сокеты в `wire`, поэтому связь проверяется тестами без сети и без ожидания.

use crate::combat::Shell;
use crate::config::Config;
use crate::coop::{Act, Hold, Vote};
use crate::effects::Rng;
use crate::enemy::{rebuild, Enemy, Origin};
use crate::forge::{self, Levels, MAX_LEVEL};
use crate::fx::Fx;
use crate::game::{shot, Game, Stage};
use crate::livery::Livery;
use crate::missile::Missile;
use crate::physics::{Command, Ship, DT};
use crate::ship::{Cut, Design};
use crate::state::ShipState;
use crate::story::{self, Talk};
use crate::terrain::Patch;
use crate::vec2::{v2, Vec2};
use crate::yard::{self, Art};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::SocketAddr;

pub const PORT: u16 = 7777;
const MAGIC: [u8; 2] = *b"MF";
/// Меняется вместе с видом пакетов: разные версии игры не соединятся.
const PROTO: u16 = 4;
/// Столько тишины, и бой замирает, с.
const SILENCE: f64 = 1.0;
/// Столько ждём напарника, прежде чем разрешить играть без него, с.
const PATIENCE: f64 = 30.0;
/// Место занято, пока прежний игрок молчит меньше этого, с.
const OCCUPIED: f64 = 3.0;
/// Полезных байт в одном пакете: больше может не пролезть через роутер.
const PIECE: usize = 1150;
const HEADER: usize = 25;
const SNAPSHOT_PAUSE: f64 = 0.030;
const HELLO_PAUSE: f64 = 0.4;
/// Записей в одном пакете второго игрока и сколько их может ждать подтверждения.
const SENT_TICKS: usize = 100;
const MAX_TICKS: usize = 180;
/// Без новых записей напарник держит прежний приказ столько шагов, потом висит.
const COAST_TICKS: u32 = 30;
/// Сколько эффектов в одном снимке и сколько хранить.
const SENT_FX: usize = 100;
const KEPT_FX: usize = 600;
/// Кусков изрытого грунта в одном снимке: остальные придут со следующими.
const SENT_PATCHES: usize = 10;
/// Дальше мир вперёд не продлевается, шагов.
const MAX_LEAD: f64 = 60.0;

/// Случайное число: по нему различают игры и кампании.
pub fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let seed = std::collections::hash_map::RandomState::new();
    seed.build_hasher().finish()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Hello,
    Welcome,
    Refuse,
    Ticks,
    Snapshot,
    Bye,
}

const KINDS: [Kind; 6] = [
    Kind::Hello,
    Kind::Welcome,
    Kind::Refuse,
    Kind::Ticks,
    Kind::Snapshot,
    Kind::Bye,
];

/// Режет сообщение на пакеты. `token`: чей разговор, `host`: какая игра его ведёт.
fn cut(kind: Kind, token: u64, host: u64, id: u32, body: &impl Serialize) -> Vec<Vec<u8>> {
    let body = postcard::to_stdvec(body).unwrap_or_default();
    let count = body.len().div_ceil(PIECE).max(1);
    if count > u8::MAX as usize {
        return Vec::new();
    }
    (0..count)
        .map(|i| {
            let mut out = Vec::with_capacity(HEADER + PIECE);
            out.extend(MAGIC);
            out.push(kind as u8);
            out.extend(token.to_le_bytes());
            out.extend(host.to_le_bytes());
            out.extend(id.to_le_bytes());
            out.extend([i as u8, count as u8]);
            out.extend(body.chunks(PIECE).nth(i).unwrap_or_default());
            out
        })
        .collect()
}

struct Packet<'a> {
    kind: Kind,
    token: u64,
    host: u64,
    id: u32,
    part: usize,
    count: usize,
    body: &'a [u8],
}

impl Packet<'_> {
    fn parse(bytes: &[u8]) -> Option<Packet<'_>> {
        if bytes.len() < HEADER || bytes[..2] != MAGIC {
            return None;
        }
        let (part, count) = (bytes[23] as usize, bytes[24] as usize);
        (part < count).then_some(Packet {
            kind: *KINDS.get(bytes[2] as usize)?,
            token: u64::from_le_bytes(bytes[3..11].try_into().ok()?),
            host: u64::from_le_bytes(bytes[11..19].try_into().ok()?),
            id: u32::from_le_bytes(bytes[19..23].try_into().ok()?),
            part,
            count,
            body: &bytes[HEADER..],
        })
    }
}

/// Собирает сообщения одного вида. Новое вытесняет недособранное старое.
#[derive(Default)]
struct Assembler {
    id: u32,
    parts: Vec<Option<Vec<u8>>>,
}

impl Assembler {
    fn add<T: DeserializeOwned>(&mut self, p: &Packet) -> Option<T> {
        if p.id < self.id || (p.id == self.id && self.parts.is_empty() && self.id != 0) {
            return None;
        }
        if p.id > self.id || self.parts.len() != p.count {
            self.id = p.id;
            self.parts = vec![None; p.count];
        }
        self.parts[p.part] = Some(p.body.to_vec());
        if self.parts.iter().any(|p| p.is_none()) {
            return None;
        }
        let parts: Vec<Vec<u8>> = std::mem::take(&mut self.parts)
            .into_iter()
            .flatten()
            .collect();
        postcard::from_bytes(&parts.concat()).ok()
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    proto: u16,
}

#[derive(Serialize, Deserialize)]
struct Welcome {
    /// Настройки боя создателя, как в файле.
    config: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Refusal {
    Version,
    Busy,
}

/// Всё, что второй игрок сделал за один шаг физики.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Tick {
    /// Тяга в сотых долях.
    thrust: (i8, i8),
    boost: bool,
    trigger: bool,
    aim: Vec2,
    act: Option<Act>,
}

impl Tick {
    fn new(cmd: Command, trigger: bool, aim: Vec2, act: Option<Act>) -> Tick {
        let short = |v: f64| (v.clamp(-1.0, 1.0) * 100.0).round() as i8;
        // Ровно то, что дойдёт по сети: иначе предсказание разойдётся.
        let limit = |v: f64| v.clamp(-1e5, 1e5) as f32 as f64;
        Tick {
            thrust: (short(cmd.thrust.x), short(cmd.thrust.y)),
            boost: cmd.boost,
            trigger,
            aim: v2(limit(aim.x), limit(aim.y)),
            act,
        }
    }
    fn command(&self) -> Command {
        let long = |v: i8| (v as f64 / 100.0).clamp(-1.0, 1.0);
        Command {
            thrust: v2(long(self.thrust.0), long(self.thrust.1)),
            boost: self.boost,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Ticks {
    /// Номер первой записи.
    first: u32,
    list: Vec<Tick>,
    /// Последний увиденный эффект.
    fx: u32,
    /// Последняя увиденная правка грунта.
    ground: u32,
    /// Своя раскраска.
    livery: Livery,
    /// Свой чертёж для корабля с этим номером; пустой: заводской.
    wish: (u8, Art),
    /// Задержка, которую намерил второй игрок, мс.
    ping: u16,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum StageState {
    Fight,
    Talk { wave: u32, at: u8, age: f32 },
    Forge,
}

#[derive(Serialize, Deserialize)]
struct SeatState {
    index: u8,
    levels: Levels,
    fit: Art,
    invested: u32,
    trophies: u32,
    banked: u32,
    vote: Vote,
    hit: Option<(f32, f32)>,
    leaving: Option<f32>,
    ship: ShipState,
}

#[derive(Serialize, Deserialize)]
struct EnemyState {
    id: u32,
    origin: Origin,
    /// Корабль разрублен: что от него осталось.
    cut: Option<Cut>,
    ship: ShipState,
    lock: Option<Vec2>,
    burst: f32,
}

#[derive(Serialize, Deserialize)]
struct ShellState {
    pos: Vec2,
    vel: Vec2,
    damage: f32,
    friendly: bool,
}

#[derive(Serialize, Deserialize)]
struct MissileState {
    pos: Vec2,
    vel: Vec2,
    dir: Vec2,
    age: f32,
    friendly: bool,
    target: Option<u64>,
}

/// Бой целиком на один момент.
#[derive(Serialize, Deserialize)]
struct Snapshot {
    /// Шаг создателя и последняя запись второго игрока, учтённая к этому шагу.
    tick: u32,
    seen: u32,
    paused: bool,
    /// Создатель нас не слышит и ждёт.
    held: bool,
    coop_id: u32,
    stage: StageState,
    wave: u32,
    kills: u32,
    /// Волна и счёт к началу волны.
    checkpoint: (u32, u32),
    next_wave: Option<f32>,
    banner: f32,
    victory: bool,
    you: SeatState,
    host: SeatState,
    enemies: Vec<EnemyState>,
    shells: Vec<ShellState>,
    missiles: Vec<MissileState>,
    /// Номер первого эффекта в списке.
    fx_first: u32,
    fx: Vec<Fx>,
    ground: Vec<Patch>,
    /// Раскраска создателя.
    livery: Livery,
}

impl Snapshot {
    fn new(game: &Game, tick: u32, held: bool, peer: &Peer) -> Snapshot {
        let (seen, fx) = (peer.seen, &peer.fx);
        let mate = game.mate.as_ref().expect("место напарника открыто");
        let short = |v: Option<f64>| v.map(|v| v as f32);
        let pair = |v: Option<(f64, f64)>| v.map(|(a, b)| (a as f32, b as f32));
        Snapshot {
            tick,
            seen,
            paused: game.paused,
            held,
            coop_id: game.coop_id,
            stage: match &game.stage {
                Stage::Fight => StageState::Fight,
                Stage::Forge(_) => StageState::Forge,
                Stage::Talk(talk) => StageState::Talk {
                    wave: game.wave as u32,
                    at: talk.at as u8,
                    age: talk.age as f32,
                },
            },
            wave: game.wave as u32,
            kills: game.kills,
            checkpoint: (game.checkpoint.0 as u32, game.checkpoint.1),
            next_wave: short(game.next_wave),
            banner: game.wave_banner as f32,
            victory: game.interlude.is_some(),
            you: SeatState {
                index: mate.index as u8,
                levels: mate.levels,
                fit: mate.fit.clone(),
                invested: mate.invested,
                trophies: mate.trophies,
                banked: mate.banked,
                vote: mate.vote,
                hit: pair(mate.hit),
                leaving: short(mate.leaving),
                ship: ShipState::new(&mate.ship, true),
            },
            host: SeatState {
                index: game.index as u8,
                levels: game.levels,
                fit: game.fit.clone(),
                invested: game.invested,
                trophies: game.trophies,
                banked: game.checkpoint.2,
                vote: game.vote,
                hit: None,
                leaving: None,
                ship: ShipState::new(&game.ship, false),
            },
            enemies: (game.enemies.iter())
                .map(|e| EnemyState {
                    id: e.id as u32,
                    origin: e.origin,
                    cut: e.ship.design.cut.clone(),
                    ship: ShipState::new(&e.ship, false),
                    lock: e.lock,
                    burst: e.burst as f32,
                })
                .collect(),
            // Свои снаряды второй игрок считает сам.
            shells: (game.shells.iter().filter(|s| s.owner == 0))
                .map(|s| ShellState {
                    pos: s.pos,
                    vel: s.vel,
                    damage: s.damage as f32,
                    friendly: s.friendly,
                })
                .collect(),
            missiles: (game.missiles.iter())
                .map(|m| MissileState {
                    pos: m.pos,
                    vel: m.vel,
                    dir: m.dir,
                    age: m.age as f32,
                    friendly: m.friendly,
                    target: m.target,
                })
                .collect(),
            fx_first: fx.front().map_or(0, |f| f.0),
            fx: fx.iter().take(SENT_FX).map(|f| f.1.clone()).collect(),
            ground: game.terrain.news(peer.ground, SENT_PATCHES),
            livery: game.livery,
        }
    }
}

/// Второй игрок глазами создателя.
struct Peer {
    addr: SocketAddr,
    token: u64,
    heard: f64,
    /// Записи, которые ещё не пошли в дело.
    queue: VecDeque<(u32, Tick)>,
    seen: u32,
    last: Tick,
    starved: u32,
    /// Наименьшая длина очереди за последнее время: лишний запас только добавляет задержку.
    spare: usize,
    watch: u32,
    fx: VecDeque<(u32, Fx)>,
    fx_next: u32,
    /// Какую правку грунта он уже видел.
    ground: u32,
    ticks: Assembler,
}

impl Peer {
    /// Запись на этот шаг и действия, в том числе из пропущенных записей.
    fn next(&mut self) -> (Tick, Vec<Act>) {
        let mut acts = Vec::new();
        self.spare = self.spare.min(self.queue.len());
        self.watch += 1;
        let mut extra = 0;
        if self.queue.len() > COAST_TICKS as usize {
            extra = self.queue.len() - 4;
        } else if self.watch >= 120 {
            extra = if self.spare > 3 { self.spare - 2 } else { 0 };
            (self.watch, self.spare) = (0, usize::MAX);
        }
        for _ in 0..=extra {
            let Some((seq, tick)) = self.queue.pop_front() else {
                self.starved += 1;
                if self.starved > COAST_TICKS {
                    self.last = Tick {
                        aim: self.last.aim,
                        ..Tick::default()
                    };
                }
                break;
            };
            self.starved = 0;
            self.seen = seq;
            acts.extend(tick.act);
            self.last = tick;
        }
        (self.last, acts)
    }
}

/// Создатель игры: считает бой за двоих.
pub struct Host {
    id: u64,
    config: String,
    /// Что показать, пока никто не подключился.
    addresses: Vec<String>,
    waiting: bool,
    peer: Option<Peer>,
    tick: u32,
    sent: f64,
    snapshots: u32,
    outgoing: Vec<(SocketAddr, Vec<u8>)>,
}

impl Host {
    /// `config`: текст настроек, по нему второй игрок построит те же корабли.
    pub fn new(config: String, addresses: Vec<String>) -> Host {
        Host {
            id: random(),
            config,
            addresses,
            waiting: true,
            peer: None,
            tick: 0,
            sent: -1.0,
            snapshots: 0,
            outgoing: Vec::new(),
        }
    }

    /// Что показать под словами «ждём напарника».
    pub fn set_notes(&mut self, notes: Vec<String>) {
        self.addresses = notes;
    }

    /// Напарник на связи прямо сейчас.
    pub fn hears(&self, now: f64) -> bool {
        (self.peer.as_ref()).is_some_and(|peer| now - peer.heard < SILENCE)
    }

    /// Не ждать напарника у входа: игра уже идёт.
    pub fn skip_lobby(&mut self) {
        self.waiting = false;
    }

    pub fn receive(&mut self, from: SocketAddr, bytes: &[u8], now: f64, game: &mut Game) {
        let Some(p) = Packet::parse(bytes) else {
            return;
        };
        let known = self.peer.as_mut().filter(|peer| peer.token == p.token);
        match (p.kind, known) {
            (Kind::Hello, known) => {
                let hello: Option<Hello> = Assembler::default().add(&p);
                let version = hello.is_some_and(|h| h.proto == PROTO);
                let refusal = if !version {
                    Some(Refusal::Version)
                } else if let Some(peer) = known {
                    (peer.addr, peer.heard) = (from, now);
                    None
                } else if (self.peer.as_ref())
                    .is_some_and(|peer| game.mate_here() && now - peer.heard < OCCUPIED)
                {
                    Some(Refusal::Busy)
                } else {
                    self.peer = Some(Peer {
                        addr: from,
                        token: p.token,
                        heard: now,
                        queue: VecDeque::new(),
                        seen: 0,
                        last: Tick {
                            aim: game.ship.pos,
                            ..Tick::default()
                        },
                        starved: 0,
                        spare: usize::MAX,
                        watch: 0,
                        fx: VecDeque::new(),
                        fx_next: 1,
                        ground: 0,
                        ticks: Assembler::default(),
                    });
                    None
                };
                let parts = match refusal {
                    Some(why) => cut(Kind::Refuse, p.token, self.id, 1, &why),
                    None => {
                        let config = self.config.clone();
                        cut(Kind::Welcome, p.token, self.id, 1, &Welcome { config })
                    }
                };
                self.outgoing
                    .extend(parts.into_iter().map(|bytes| (from, bytes)));
            }
            (Kind::Ticks, Some(peer)) => {
                (peer.addr, peer.heard) = (from, now);
                let Some(ticks) = peer.ticks.add::<Ticks>(&p) else {
                    return;
                };
                let last = peer.queue.back().map_or(peer.seen, |t| t.0);
                let fresh = (ticks.first..).zip(ticks.list).filter(|t| t.0 > last);
                peer.queue.extend(fresh);
                peer.fx.retain(|f| f.0 > ticks.fx);
                peer.ground = ticks.ground;
                if let Some(m) = &mut game.mate {
                    m.livery = ticks.livery.checked();
                    if m.wish.as_ref() != Some(&ticks.wish) {
                        m.wish = Some(ticks.wish);
                        m.refit_due = true;
                    }
                }
                game.ping = Some(ticks.ping as f64);
                self.waiting = false;
                game.outbox.get_or_insert_default();
                game.seat_mate(true);
            }
            (Kind::Bye, Some(_)) => {
                self.peer = None;
                game.outbox = None;
                game.seat_mate(false);
            }
            _ => {}
        }
    }

    /// Раз в кадр: решает, стоит игра или идёт.
    pub fn update(&mut self, now: f64, game: &mut Game) {
        let silent = (self.peer.as_ref())
            .filter(|_| game.mate_here())
            .map(|peer| now - peer.heard)
            .filter(|t| *t > SILENCE);
        if std::mem::take(&mut game.go_alone) {
            self.waiting = false;
            if silent.is_some() {
                game.outbox = None;
                game.seat_mate(false);
            }
            game.hold = None;
            return;
        }
        game.hold = if self.waiting {
            let mut lines = vec!["ЖДЁМ НАПАРНИКА".to_string()];
            lines.extend(self.addresses.iter().cloned());
            lines.push("Enter: начать одному, он войдёт позже".into());
            lines.push("Esc: меню".into());
            Some(Hold {
                lines,
                can_go: true,
            })
        } else {
            silent.map(|t| lost("СВЯЗЬ С НАПАРНИКОМ ПОТЕРЯНА", t, "Enter: продолжить одному"))
        };
    }

    /// Один шаг боя.
    pub fn step(&mut self, game: &mut Game, cmd: Command) {
        if game.hold.is_some() {
            return;
        }
        if let Some(peer) = self.peer.as_mut().filter(|_| game.mate_here()) {
            let (tick, acts) = peer.next();
            // Прыгает туда, куда смотрел прицел в миг нажатия.
            if let Some(m) = &mut game.mate {
                (m.cmd, m.trigger, m.aim_at) = (tick.command(), tick.trigger, Some(tick.aim));
                m.shot_seed = peer.seen as u64;
            }
            for act in acts {
                game.as_mate(|g| g.act(act));
            }
        }
        game.step(cmd);
        self.tick += 1;
    }

    /// Пакеты к отправке.
    pub fn send(&mut self, now: f64, game: &mut Game) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut out = std::mem::take(&mut self.outgoing);
        let fresh = game.outbox.as_mut().map(std::mem::take).unwrap_or_default();
        let Some(peer) = self.peer.as_mut().filter(|_| game.mate_here()) else {
            return out;
        };
        for fx in fresh {
            peer.fx.push_back((peer.fx_next, fx));
            peer.fx_next += 1;
        }
        while peer.fx.len() > KEPT_FX {
            peer.fx.pop_front();
        }
        if now - self.sent >= SNAPSHOT_PAUSE {
            self.sent = now;
            self.snapshots += 1;
            let held = game.hold.is_some();
            let snapshot = Snapshot::new(game, self.tick, held, peer);
            let id = self.snapshots;
            let parts = cut(Kind::Snapshot, peer.token, self.id, id, &snapshot);
            out.extend(parts.into_iter().map(|bytes| (peer.addr, bytes)));
        }
        out
    }

    pub fn goodbye(&self) -> Vec<(SocketAddr, Vec<u8>)> {
        let Some(peer) = &self.peer else {
            return Vec::new();
        };
        let parts = cut(Kind::Bye, peer.token, self.id, 1, &());
        parts.into_iter().map(|bytes| (peer.addr, bytes)).collect()
    }
}

fn lost(title: &str, silent: f64, go: &str) -> Hold {
    let can_go = silent > PATIENCE;
    let rest = if can_go {
        go.to_string()
    } else {
        format!("ждём ещё {:.0} с", (PATIENCE - silent).ceil())
    };
    Hold {
        lines: vec![title.into(), rest, "Esc: меню".into()],
        can_go,
    }
}

/// Сглаживание: корабль рисуется не там, где он есть, а разница быстро тает.
#[derive(Clone, Copy, Default)]
struct Drift(Vec2);

impl Drift {
    /// Сдвигает корабль туда, где его только что видели.
    fn keep(&mut self, seen: Vec2, ship: &mut Ship) {
        let gap = seen - ship.pos;
        self.0 = if gap.len() < 20.0 { gap } else { Vec2::ZERO };
        ship.pos += self.0;
    }
    fn fade(&mut self, ship: &mut Ship) {
        let part = self.0 * (DT * 9.0);
        self.0 = self.0 - part;
        ship.pos += -part;
    }
}

/// Второй игрок: предсказывает свой корабль, остальное берёт у создателя.
pub struct Guest {
    host: SocketAddr,
    token: u64,
    /// Номер игры, в которую вошли.
    joined: Option<u64>,
    refused: Option<Refusal>,
    /// Настройки боя создателя: понадобятся, если вести игру придётся самому.
    config: String,
    /// Подсказки вместо адреса, пока нет связи.
    notes: Option<Vec<String>>,
    /// Создатель попрощался.
    left: bool,
    began: f64,
    heard: f64,
    greeted: f64,
    /// Получен хотя бы один снимок.
    synced: bool,
    seq: u32,
    /// Записи без подтверждения.
    history: VecDeque<(u32, Tick)>,
    packets: u32,
    tick: u32,
    /// Время мира, который сейчас на экране, в шагах создателя.
    clock: f64,
    fx_seen: u32,
    /// Последняя правка грунта от создателя, по его счёту.
    ground: u32,
    livery: Livery,
    wish: (u8, Art),
    ping: f64,
    own: Drift,
    mate: Drift,
    foes: Vec<(u64, Drift)>,
    /// Свои снаряды: видны сразу, урон считает создатель.
    tracers: Vec<Shell>,
    snapshots: Assembler,
    welcome: Assembler,
    /// Наибольшая поправка своего корабля за последнее время, м: для проверок.
    pub worst: f64,
}

impl Guest {
    pub fn new(host: SocketAddr, now: f64) -> Guest {
        Guest {
            host,
            token: random(),
            joined: None,
            refused: None,
            config: String::new(),
            notes: None,
            left: false,
            began: now,
            heard: now,
            greeted: -1.0,
            synced: false,
            seq: 0,
            history: VecDeque::new(),
            packets: 0,
            tick: 0,
            clock: 0.0,
            fx_seen: 0,
            ground: 0,
            livery: Livery::default(),
            wish: Default::default(),
            ping: 0.0,
            own: Drift::default(),
            mate: Drift::default(),
            foes: Vec::new(),
            tracers: Vec::new(),
            snapshots: Assembler::default(),
            welcome: Assembler::default(),
            worst: 0.0,
        }
    }

    pub fn config(&self) -> &str {
        &self.config
    }

    /// Игра через интернет: свои подсказки, пока соединения нет.
    pub fn set_notes(&mut self, notes: Vec<String>) {
        self.notes = Some(notes);
    }

    /// Создатель на связи прямо сейчас.
    pub fn hears(&self, now: f64) -> bool {
        self.joined.is_some() && now - self.heard < SILENCE
    }

    /// Есть что сохранять и с чем продолжать одному.
    pub fn synced(&self) -> bool {
        self.synced
    }

    pub fn receive(&mut self, from: SocketAddr, bytes: &[u8], now: f64, game: &mut Game) {
        let Some(p) = Packet::parse(bytes).filter(|p| p.token == self.token) else {
            return;
        };
        // Номер знает только наш создатель: отвечаем туда, откуда он дошёл.
        self.host = from;
        match p.kind {
            Kind::Refuse => self.refused = Assembler::default().add(&p),
            Kind::Welcome if self.joined != Some(p.host) => {
                let Some(welcome) = self.welcome.add::<Welcome>(&p) else {
                    return;
                };
                self.welcome = Assembler::default();
                match Config::parse(&welcome.config) {
                    Ok(cfg) => game.adopt(cfg),
                    Err(_) => {
                        self.refused = Some(Refusal::Version);
                        return;
                    }
                }
                // Другая игра: всё сначала, номера у неё свои.
                *self = Guest {
                    token: self.token,
                    joined: Some(p.host),
                    config: welcome.config,
                    notes: self.notes.take(),
                    began: self.began,
                    seq: self.seq,
                    ..Guest::new(self.host, now)
                };
            }
            // После прощания могут дойти застрявшие снимки: они уже ничего не значат.
            Kind::Snapshot if self.joined == Some(p.host) && !self.left => {
                self.heard = now;
                if let Some(snapshot) = self.snapshots.add::<Snapshot>(&p) {
                    self.accept(snapshot, game);
                }
            }
            Kind::Bye if self.joined == Some(p.host) => self.left = true,
            _ => {}
        }
    }

    /// Раз в кадр: решает, стоит игра или идёт. true: игрок решил продолжить один.
    pub fn update(&mut self, now: f64, game: &mut Game) -> bool {
        self.livery = game.livery;
        let own = game.designs.get(&game.base().name);
        if self.wish.0 as usize != game.index || own.unwrap_or(&Art::new()) != &self.wish.1 {
            self.wish = (game.index as u8, own.cloned().unwrap_or_default());
        }
        let silent = now - self.heard;
        let alone = std::mem::take(&mut game.go_alone);
        if alone && self.synced {
            game.hold = None;
            return true;
        }
        let go = "Enter: продолжить одному с начала волны";
        let quit = "Esc: меню".to_string();
        game.hold = if self.left {
            Some(Hold {
                lines: vec!["НАПАРНИК ЗАКРЫЛ ИГРУ".into(), go.into(), quit],
                can_go: self.synced,
            })
        } else if !self.synced {
            let mut lines = match &self.notes {
                Some(notes) => [&["ПОДКЛЮЧАЕМСЯ".to_string()], &notes[..]].concat(),
                None => vec![format!("ПОДКЛЮЧАЕМСЯ К {}", self.host)],
            };
            match self.refused {
                Some(Refusal::Version) => lines.push("у вас разные версии игры".into()),
                Some(Refusal::Busy) => lines.push("место занято, пробуем ещё".into()),
                None if self.notes.is_none() && now - self.began > 5.0 => {
                    lines.push("нет ответа: проверьте адрес и что игра создана".into());
                    lines.push("Windows создателя должна разрешить доступ к сети".into());
                }
                None => {}
            }
            lines.push(quit);
            Some(Hold {
                lines,
                can_go: false,
            })
        } else if silent > SILENCE {
            Some(lost("СВЯЗЬ ПОТЕРЯНА", silent, go))
        } else {
            game.hold.take().filter(|h| h.lines.len() == 1)
        };
        false
    }

    /// Один шаг: запоминает нажатия и сразу двигает свой корабль.
    pub fn step(&mut self, game: &mut Game, cmd: Command) {
        if !self.synced || game.hold.is_some() || self.history.len() >= MAX_TICKS {
            return;
        }
        self.seq += 1;
        let act = (!game.acts.is_empty()).then(|| game.acts.remove(0));
        let tick = Tick::new(cmd, game.trigger, game.aim_point(), act);
        self.history.push_back((self.seq, tick));
        self.clock += 1.0;
        if game.paused {
            return;
        }
        game.tick_scene();
        if !matches!(game.stage, Stage::Fight) {
            return;
        }
        let (quiet, from, ready) = (
            !game.ship.charging(),
            game.ship.pos,
            game.ship.warp_cooldown <= 0.0,
        );
        let shells = predict(game, self.seq, &tick);
        if act == Some(Act::Warp) && ready && game.ship.warp_cooldown > 0.0 {
            let (to, size) = (game.ship.pos, game.ship.design.radius);
            game.play(Fx::Warp { from, to, size });
        }
        if let Some(fx) = game.hum(quiet) {
            game.play(fx);
        }
        for s in &shells {
            for fx in shot(s, &game.terrain) {
                game.play(fx);
            }
        }
        // Луч бьёт сразу, лететь ему некуда.
        self.tracers
            .extend(shells.into_iter().filter(|s| s.beam <= 0.0));
        coast(game);
        self.fly_tracers(game);
        self.own.fade(&mut game.ship);
        if let Some(m) = &mut game.mate {
            self.mate.fade(&mut m.ship);
        }
        for (e, (_, drift)) in game.enemies.iter_mut().zip(&mut self.foes) {
            drift.fade(&mut e.ship);
        }
        smoke(game);
        game.tick_effects();
        game.follow();
    }

    /// Свои трассеры гаснут там, где во что-то попали.
    fn fly_tracers(&mut self, game: &mut Game) {
        let gravity = game.cfg.world.gravity;
        self.tracers.retain_mut(|s| {
            let from = s.advance(gravity);
            let hit = (game.enemies.iter())
                .any(|e| !e.ship.crashed && e.ship.trace(from, s.pos).is_some());
            !hit && s.pos.y > game.terrain.height(s.pos.x) && !s.expired()
        });
        game.shells.retain(|s| s.owner == 0);
        game.shells.extend(self.tracers.iter().copied());
    }

    fn accept(&mut self, s: Snapshot, game: &mut Game) {
        if self.synced && s.tick < self.tick {
            return;
        }
        let first = !self.synced;
        let known = |seat: &SeatState| {
            (seat.index as usize) < game.cfg.ships.len()
                && seat.levels.iter().all(|&l| l <= MAX_LEVEL)
                && {
                    let base = &game.cfg.ships[seat.index as usize];
                    let old = game.mate.as_ref().map(|m| &m.fit);
                    // Проверять чертёж дорого, а меняется он редко.
                    seat.fit == game.fit
                        || Some(&seat.fit) == old
                        || yard::faults(base, &seat.fit, &game.cfg).is_empty()
                }
        };
        if !known(&s.you) || !known(&s.host) {
            return;
        }
        (self.synced, self.tick) = (true, s.tick);
        while self.history.front().is_some_and(|t| t.0 <= s.seen) {
            self.history.pop_front();
        }
        let behind = self.history.len() as f64;
        self.ping += (behind * DT * 1000.0 - self.ping) * 0.1;
        game.ping = Some(self.ping);

        for patch in s.ground.iter().filter(|p| p.version > self.ground) {
            game.terrain.lay(patch);
        }
        self.ground = s
            .ground
            .last()
            .map_or(self.ground, |p| p.version.max(self.ground));

        // Общий ход игры.
        (game.wave, game.kills) = (s.wave as usize, s.kills);
        game.checkpoint = (s.checkpoint.0 as usize, s.checkpoint.1, s.you.banked);
        (game.paused, game.coop_id) = (s.paused, s.coop_id);
        game.next_wave = s.next_wave.map(f64::from);
        game.interlude = s.victory.then_some(1.0);
        game.wave_banner = s.banner as f64;
        game.hit = s.you.hit.map(|(a, b)| (a as f64, b as f64));
        game.leaving = s.you.leaving.map(f64::from);
        game.trophies = s.you.trophies;
        game.hold = s.held.then(|| Hold {
            lines: vec!["ВАС НЕ СЛЫШНО: ждём связь".into()],
            can_go: false,
        });
        set_stage(game, s.stage);

        // Корабли игроков.
        let seen = game.ship.pos;
        let rebuilt = (game.index, game.levels) != (s.you.index as usize, s.you.levels)
            || game.fit != s.you.fit
            || first;
        game.invested = s.you.invested;
        if rebuilt {
            (game.index, game.levels) = (s.you.index as usize, s.you.levels);
            game.fit = s.you.fit;
            game.refit();
        }
        s.you.ship.apply(&mut game.ship);
        let fight = matches!(game.stage, Stage::Fight) && !game.paused;
        if fight {
            for (seq, tick) in &self.history {
                predict(game, *seq, tick);
            }
        }
        if !first && !rebuilt {
            let gap = (game.ship.pos - seen).len();
            self.worst = self.worst.max(gap);
        }
        self.own.keep(seen, &mut game.ship);
        if first {
            self.own = Drift::default();
            game.open_seat();
        }
        if let Some(mut m) = game.mate.take() {
            let seen = m.ship.pos;
            m.invested = s.host.invested;
            let same = (m.index, m.levels) == (s.host.index as usize, s.host.levels);
            if first || !same || m.fit != s.host.fit {
                m.fit = s.host.fit;
                (m.index, m.levels) = (s.host.index as usize, s.host.levels);
                let plan = forge::apply(
                    &yard::build(&game.cfg.ships[m.index], &m.fit, &game.cfg),
                    &m.levels,
                );
                m.ship = Ship::new(Design::new(&plan, &game.cfg), seen, &game.cfg);
            }
            s.host.ship.apply(&mut m.ship);
            (m.trophies, m.banked, m.vote) = (s.host.trophies, s.host.banked, s.host.vote);
            m.livery = s.livery.checked();
            m.present = true;
            game.mate = Some(m);
            game.vote = s.you.vote;

            // Враги: старые переезжают, новые строятся по описанию.
            let mut old = std::mem::take(&mut game.enemies);
            let mut places = Vec::new();
            for state in s.enemies {
                let id = state.id as u64;
                let at = old.iter().position(|e| e.id == id);
                let before = at.map(|i| old.swap_remove(i));
                let seen = before.as_ref().map(|e| e.ship.pos);
                // Разрубленный корабль строится заново, уже куском.
                let same = before.filter(|e| e.ship.design.cut == state.cut);
                let mut enemy = match same {
                    Some(enemy) => enemy,
                    None if (1..=game.cfg.enemies.len()).contains(&state.origin.kind) => {
                        let ship = rebuild(state.origin, state.cut.as_ref(), &game.cfg);
                        let Some(ship) = ship else { continue };
                        let mut e = Enemy::new(ship, id);
                        e.origin = state.origin;
                        e
                    }
                    None => continue,
                };
                places.push((id, seen));
                if state.ship.apply(&mut enemy.ship) {
                    (enemy.lock, enemy.burst) = (state.lock, state.burst as f64);
                    game.enemies.push(enemy);
                } else {
                    places.pop();
                }
            }
            game.shells = (s.shells.into_iter())
                .map(|s| Shell {
                    pos: s.pos,
                    vel: s.vel,
                    damage: s.damage as f64,
                    friendly: s.friendly,
                    owner: 0,
                    age: 0.0,
                    beam: 0.0,
                })
                .collect();
            game.missiles = (s.missiles.into_iter())
                .map(|m| Missile {
                    pos: m.pos,
                    vel: m.vel,
                    dir: m.dir,
                    friendly: m.friendly,
                    target: m.target,
                    power: 1.0,
                    age: m.age as f64,
                })
                .collect();

            // Продлеваем мир до того же момента, что и свой корабль.
            let goal = s.tick as f64 + behind;
            let gap = goal - self.clock;
            self.clock = if gap.abs() > 24.0 || first {
                goal
            } else {
                self.clock + gap * 0.1
            };
            let lead = (self.clock - s.tick as f64).round().clamp(0.0, MAX_LEAD);
            if fight {
                (0..lead as u32).for_each(|_| coast(game));
            }
            if let Some(m) = &mut game.mate {
                self.mate
                    .keep(if first { m.ship.pos } else { seen }, &mut m.ship);
            }
            self.foes = (places.iter().zip(&mut game.enemies))
                .map(|((id, seen), e)| {
                    let mut drift = Drift::default();
                    drift.keep(seen.unwrap_or(e.ship.pos), &mut e.ship);
                    (*id, drift)
                })
                .collect();
        }
        if !matches!(game.stage, Stage::Fight) || game.enemies.is_empty() && game.wave_banner > 0.0
        {
            self.tracers.clear();
        }
        game.shells.extend(self.tracers.iter().copied());
        if first {
            game.camera = game.camera_goal();
        }
        for (n, fx) in (s.fx_first..).zip(s.fx) {
            if n > self.fx_seen {
                self.fx_seen = n;
                game.play(fx);
            }
        }
    }

    /// Пакеты к отправке, все создателю.
    pub fn send(&mut self, now: f64) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut out = Vec::new();
        let unsure = self.joined.is_none() || now - self.heard > SILENCE;
        if unsure && now - self.greeted > HELLO_PAUSE {
            self.greeted = now;
            out.extend(cut(Kind::Hello, self.token, 0, 1, &Hello { proto: PROTO }));
        }
        if let Some(host) = self.joined {
            self.packets += 1;
            let ticks = Ticks {
                first: self.history.front().map_or(self.seq + 1, |t| t.0),
                list: (self.history.iter().take(SENT_TICKS))
                    .map(|t| t.1)
                    .collect(),
                fx: self.fx_seen,
                ground: self.ground,
                livery: self.livery,
                wish: self.wish.clone(),
                ping: self.ping as u16,
            };
            out.extend(cut(Kind::Ticks, self.token, host, self.packets, &ticks));
        }
        out.into_iter().map(|bytes| (self.host, bytes)).collect()
    }

    pub fn goodbye(&self) -> Vec<(SocketAddr, Vec<u8>)> {
        let parts = cut(Kind::Bye, self.token, 0, 1, &());
        parts.into_iter().map(|bytes| (self.host, bytes)).collect()
    }
}

/// Шаг своего корабля: в том же порядке, что у создателя. Возвращает новые снаряды.
fn predict(game: &mut Game, seq: u32, tick: &Tick) -> Vec<Shell> {
    match tick.act {
        Some(Act::Computer) => game.ship.computer = !game.ship.computer,
        Some(Act::Engine(i)) => game.ship.toggle_engine(i as usize),
        Some(Act::Warp) => {
            game.jump(tick.aim);
        }
        _ => {}
    }
    game.ship.step(tick.command(), &game.cfg, &game.terrain);
    let (gravity, mut rng) = (game.cfg.world.gravity, Rng::new(seq as u64));
    let shells = (game.ship).operate_guns(tick.aim, tick.trigger, gravity, true, &mut rng);
    (shells.into_iter())
        .map(|s| Shell { owner: 1, ..s })
        .collect()
}

/// Чужие корабли, снаряды и ракеты летят дальше сами, пока нет нового снимка.
fn coast(game: &mut Game) {
    let gravity = game.cfg.world.gravity;
    let mut missiles = std::mem::take(&mut game.missiles);
    for m in &mut missiles {
        let target = if m.friendly {
            let mut marked = game.enemies.iter().filter(|e| Some(e.id) == m.target);
            marked.next().map(|e| &e.ship)
        } else {
            game.player(m.target)
        };
        m.advance(target.map(|s| (s.pos, s.vel)), gravity);
    }
    game.missiles = missiles;
    let mate = game.mate.as_mut().map(|m| &mut m.ship);
    for s in (game.enemies.iter_mut().map(|e| &mut e.ship)).chain(mate) {
        if s.crashed {
            continue;
        }
        if s.dead {
            s.vel.y -= gravity * DT;
        }
        s.pos += s.vel * DT;
        s.angle += s.spin * DT;
    }
    game.wave_banner = (game.wave_banner - DT).max(0.0);
    game.shells
        .iter_mut()
        .filter(|s| s.owner == 0)
        .for_each(|s| {
            s.advance(gravity);
        });
    let terrain = &game.terrain;
    game.shells.retain(|s| s.pos.y > terrain.height(s.pos.x));
}

/// Дым, пыль и следы ракет каждый рисует у себя.
fn smoke(game: &mut Game) {
    let mate = game.mate.as_ref().map(|m| &m.ship);
    let foes = game.enemies.iter().map(|e| &e.ship);
    for ship in std::iter::once(&game.ship).chain(mate).chain(foes) {
        game.effects.smoulder(ship);
        game.effects.dust(ship, &game.terrain);
    }
    for m in game.missiles.iter().filter(|m| m.burning()) {
        // Каждый третий шаг, как в среднем у создателя.
        if ((m.age / DT) as u64).is_multiple_of(3) {
            game.effects.trail(m.pos - m.dir * 2.0, m.dir * -12.0);
        }
    }
}

fn set_stage(game: &mut Game, stage: StageState) {
    match stage {
        StageState::Fight if !matches!(game.stage, Stage::Fight) => {
            game.enter(Stage::Fight);
            game.effects.particles.clear();
        }
        StageState::Forge if !matches!(game.stage, Stage::Forge(_)) => game.enter(Stage::Forge(0)),
        StageState::Talk { wave, at, age } => {
            let lines = story::scene(wave as usize, game.cfg.battle.waves.len());
            let at = (at as usize).min(lines.len() - 1);
            let age = if age.is_finite() { age as f64 } else { 0.0 };
            let same = matches!(&game.stage, Stage::Talk(t)
                if t.at == at && std::ptr::eq(t.lines, lines) && (t.age - age).abs() < 0.5);
            if !matches!(game.stage, Stage::Talk(_)) {
                game.enter(Stage::Talk(Talk::new(lines)));
            }
            if !same {
                game.stage = Stage::Talk(Talk { lines, at, age });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
