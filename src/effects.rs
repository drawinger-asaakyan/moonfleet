use crate::physics::{Ship, DT};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};

/// Дешёвый генератор для украшений; на физику не влияет.
pub struct Rng(u64);

pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl Rng {
    /// От 0 до 1.
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(1);
        (hash(self.0) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn new(seed: u64) -> Rng {
        Rng(hash(seed))
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Dust,
    Spark,
    Debris,
    /// Огненный шар.
    Fire,
    Smoke,
    /// Вспышка у дула и на броне.
    Flash,
    /// Варп-искра: светится и не падает.
    Ether,
}

/// Гаснущий след луча.
pub struct Beam {
    pub from: Vec2,
    pub to: Vec2,
    age: f64,
}

/// Варп-разлом: два конца прыжка. Рисует `render::rift`.
pub struct Rift {
    pub from: Vec2,
    pub to: Vec2,
    pub size: f64,
    /// Чтобы два прыжка не были одинаковы.
    pub seed: u64,
    age: f64,
}

const BEAM_LIFE: f64 = 0.5;

impl Beam {
    /// 1 в миг выстрела, 0 в конце.
    pub fn freshness(&self) -> f64 {
        1.0 - self.age / BEAM_LIFE
    }
}

impl Rift {
    /// Сколько висят облака, с.
    pub const LIFE: f64 = 2.2;

    pub fn age(&self) -> f64 {
        self.age
    }
    /// Куда прыгнули.
    pub fn dir(&self) -> Vec2 {
        let way = self.to - self.from;
        way * (1.0 / way.len().max(1e-9))
    }
}

pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    age: f64,
    life: f64,
    pub kind: Kind,
}

impl Particle {
    /// 1 у новой частицы, 0 у исчезающей.
    pub fn freshness(&self) -> f64 {
        1.0 - self.age / self.life
    }
}

pub struct Effects {
    pub particles: Vec<Particle>,
    pub beams: Vec<Beam>,
    pub rifts: Vec<Rift>,
    rng: Rng,
}

const MAX_PARTICLES: usize = 900;
/// Дальше этого струя грунт не трогает.
const DUST_RANGE: f64 = 45.0;

impl Default for Effects {
    fn default() -> Self {
        Effects {
            particles: Vec::new(),
            beams: Vec::new(),
            rifts: Vec::new(),
            rng: Rng(7),
        }
    }
}

impl Effects {
    fn spawn(&mut self, pos: Vec2, vel: Vec2, life: f64, kind: Kind) {
        if self.particles.len() < MAX_PARTICLES {
            self.particles.push(Particle {
                pos,
                vel,
                age: 0.0,
                life,
                kind,
            });
        }
    }

    pub fn burst(&mut self, at: Vec2, amount: usize, speed: f64) {
        for i in 0..amount {
            let vel = v2(self.rng.range(-1.0, 1.0), self.rng.range(0.1, 1.2)) * speed;
            let life = self.rng.range(0.6, 2.8);
            self.spawn(
                at,
                vel,
                life,
                if i % 3 == 0 {
                    Kind::Debris
                } else {
                    Kind::Spark
                },
            );
        }
    }

    pub fn beam(&mut self, from: Vec2, to: Vec2) {
        self.beams.push(Beam { from, to, age: 0.0 });
    }

    /// Прыжок: искры вихрем стягивает туда, где корабль исчез, и выбрасывает там, где появился.
    pub fn warp(&mut self, from: Vec2, to: Vec2, size: f64) {
        self.rifts.push(Rift {
            from,
            to,
            size,
            seed: hash((from.x * 8.0) as u64 ^ (to.y * 8.0) as u64),
            age: 0.0,
        });
        for i in 0..130 {
            let turn = self.rng.range(0.0, std::f64::consts::TAU);
            let (out, life) = (v2(1.0, 0.0).rotate(turn), self.rng.range(0.3, 1.3));
            let speed = self.rng.range(0.4, 1.8) * size;
            if i % 2 == 0 {
                let swirl = out * -speed + out.perp() * (speed * 0.9);
                let at = from + out * size * self.rng.range(0.9, 1.9);
                self.spawn(at, swirl, life * 0.7, Kind::Ether);
            } else {
                let swirl = out * (speed * 1.7) - out.perp() * (speed * 0.6);
                self.spawn(to + out * size * 0.4, swirl, life, Kind::Ether);
            }
        }
    }

    pub fn flash(&mut self, at: Vec2, vel: Vec2) {
        self.spawn(at, vel, 0.07, Kind::Flash);
    }

    /// Попадание: искры летят навстречу снаряду.
    pub fn sparks(&mut self, at: Vec2, back: Vec2, amount: usize) {
        self.flash(at, Vec2::ZERO);
        for _ in 0..amount {
            let turn = self.rng.range(-0.9, 0.9);
            let vel = back.rotate(turn) * self.rng.range(8.0, 40.0);
            let life = self.rng.range(0.2, 0.7);
            self.spawn(at, vel, life, Kind::Spark);
        }
    }

    pub fn explosion(&mut self, at: Vec2, vel: Vec2, size: f64) {
        for _ in 0..(size * 3.0) as usize {
            let out = v2(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0)).clamp_len(1.0);
            let life = self.rng.range(0.25, 0.8);
            self.spawn(
                at + out * size * 0.4,
                vel + out * size * 2.5,
                life,
                Kind::Fire,
            );
        }
        self.burst(at, (size * 5.0) as usize, 8.0 + size * 2.0);
    }

    /// Дымный след ракеты.
    pub fn trail(&mut self, at: Vec2, vel: Vec2) {
        let life = self.rng.range(0.5, 1.1);
        self.spawn(at, vel, life, Kind::Smoke);
    }

    /// Дым и огонь из пробоин.
    pub fn smoulder(&mut self, ship: &Ship) {
        // Края реза тоже дымят.
        if ship.design.cut.is_some() && self.rng.unit() < 0.06 {
            let i = (self.rng.unit() * ship.design.modules.len() as f64) as usize;
            let at = ship.to_world(ship.design.modules[i].pos);
            self.spawn(at, ship.vel * 0.4, 0.9, Kind::Smoke);
        }
        let holes = ship.destroyed.iter().filter(|d| **d).count();
        if holes == 0 || self.rng.unit() > 0.06 + holes as f64 * 0.012 {
            return;
        }
        let pick = (self.rng.unit() * holes as f64) as usize;
        let hole = (0..ship.destroyed.len())
            .filter(|&i| ship.destroyed[i])
            .nth(pick);
        if let Some(i) = hole {
            let at = ship.to_world(ship.design.modules[i].pos);
            let drift = v2(self.rng.range(-3.0, 3.0), self.rng.range(1.0, 7.0));
            let kind = if self.rng.unit() < 0.25 {
                Kind::Fire
            } else {
                Kind::Smoke
            };
            let life = self.rng.range(0.4, 1.6);
            self.spawn(at, ship.vel * 0.4 + drift, life, kind);
        }
    }

    /// Пыль, которую поднимают струи.
    pub fn dust(&mut self, ship: &Ship, terrain: &Terrain) {
        for i in 0..ship.design.main_engines {
            let level = ship.engines[i].level;
            if level < 0.05 {
                continue;
            }
            let nozzle = ship.to_world(ship.design.engines[i].pos);
            let jet = -ship.engine_force(i);
            let dir = jet * (1.0 / jet.len());
            if dir.y > -0.2 {
                continue;
            }
            let range = (nozzle.y - terrain.height(nozzle.x)) / -dir.y;
            let strength = level * (1.0 - range / DUST_RANGE);
            if range > 0.0 && self.rng.unit() < strength * 0.5 {
                let x = nozzle.x + dir.x * range;
                let side = if self.rng.unit() < 0.5 { -1.0 } else { 1.0 };
                let vel = v2(side * self.rng.range(8.0, 30.0), self.rng.range(1.0, 9.0))
                    * (0.4 + strength);
                let life = self.rng.range(0.5, 1.8);
                self.spawn(v2(x, terrain.height(x) + 0.5), vel, life, Kind::Dust);
            }
        }
    }

    pub fn step(&mut self, terrain: &Terrain, gravity: f64) {
        for p in &mut self.particles {
            if matches!(p.kind, Kind::Dust | Kind::Spark | Kind::Debris) {
                p.vel.y -= gravity * DT;
            }
            p.pos += p.vel * DT;
            p.age += DT;
            let ground = terrain.height(p.pos.x);
            if p.pos.y < ground {
                p.pos.y = ground;
                p.vel = v2(p.vel.x * 0.5, p.vel.y.abs() * 0.3);
            }
        }
        self.particles.retain(|p| p.age < p.life);
        self.beams.iter_mut().for_each(|b| b.age += DT);
        self.beams.retain(|b| b.age < BEAM_LIFE);
        self.rifts.iter_mut().for_each(|r| r.age += DT);
        self.rifts.retain(|r| r.age < Rift::LIFE);
    }
}
