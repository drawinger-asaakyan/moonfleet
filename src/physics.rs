use crate::config::Config;
use crate::ship::{Design, MassProps, ModuleKind};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};
use crate::yard;
use std::f64::consts::{PI, TAU};

pub const TICK_HZ: u64 = 120;
pub const DT: f64 = 1.0 / TICK_HZ as f64;
/// Через сколько секунд компьютер замечает отказ двигателя. До этого корабль кренится.
const FAILURE_NOTICE: f64 = 0.6;

/// Приказ кораблю на один шаг. Его одинаково может отдать игрок или ИИ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Command {
    /// Каждая ось от -1 до 1.
    pub thrust: Vec2,
    pub boost: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Engine {
    pub broken: bool,
    /// Доля номинальной тяги прямо сейчас; на форсаже больше 1.
    pub level: f64,
    /// Отклонение сопла от оси, рад.
    pub angle: f64,
    /// Сколько ещё компьютер считает сломанный двигатель исправным, с.
    pub(crate) unnoticed: f64,
    /// Заказанная сила, делённая на массу корабля.
    pub(crate) wanted: Vec2,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Gun {
    /// Поворот ствола от направления наружу, рад, в осях корабля.
    pub angle: f64,
    pub cooldown: f64,
    /// Снаряды в своём погребе; у штатных орудий погреб общий.
    pub ammo: u32,
    /// Сколько секунд копится луч.
    pub charge: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Удар с повреждением: точка и скорость.
    Hit(Vec2, f64),
    Crash(Vec2),
}

#[derive(Clone, Debug)]
pub struct Ship {
    pub design: Design,
    /// Центр масс.
    pub pos: Vec2,
    pub vel: Vec2,
    /// Положительный угол: против часовой стрелки.
    pub angle: f64,
    pub spin: f64,
    pub fuel: f64,
    pub heat: f64,
    pub overheated: bool,
    pub boosting: bool,
    pub computer: bool,
    pub crashed: bool,
    pub engines: Vec<Engine>,
    pub destroyed: Vec<bool>,
    /// Прочность модулей.
    pub hp: Vec<f64>,
    pub guns: Vec<Gun>,
    pub ammo: u32,
    pub missiles: u32,
    pub missile_cooldown: f64,
    /// Через сколько можно прыгнуть ещё раз.
    pub warp_cooldown: f64,
    /// Мостик или большая часть корпуса потеряны: корабль неуправляем и падает.
    pub dead: bool,
    /// Остаток пустотного щита.
    pub shield: f64,
    /// Сколько ещё светится щит после удара.
    pub shield_flash: f64,
    /// Через сколько щит начнёт наливаться.
    pub(crate) shield_wait: f64,
    pub(crate) props: MassProps,
    pub(crate) ground_time: f64,
    pub(crate) air_time: f64,
    pub(crate) hit_cooldown: f64,
    /// Корпус скользит по грунту: где и с какой скоростью.
    pub(crate) scrape: Option<(f64, f64)>,
}

fn full_guns(design: &Design) -> Vec<Gun> {
    let full = |g: &crate::ship::GunSpec| Gun {
        ammo: if g.shared { 0 } else { g.gun.ammo },
        ..Gun::default()
    };
    design.guns.iter().map(full).collect()
}

impl Ship {
    pub fn new(design: Design, pos: Vec2, cfg: &Config) -> Ship {
        let props = design.mass_props(design.fuel_capacity);
        let mut ship = Ship {
            pos,
            vel: Vec2::ZERO,
            angle: 0.0,
            spin: 0.0,
            fuel: design.fuel_capacity,
            heat: 0.0,
            overheated: false,
            boosting: false,
            computer: true,
            crashed: false,
            engines: vec![Engine::default(); design.engines.len()],
            destroyed: vec![false; design.modules.len()],
            hp: (design.modules.iter())
                .map(|m| m.kind.strength() * design.cfg.armor)
                .collect(),
            guns: full_guns(&design),
            ammo: design.cfg.gun.ammo,
            missiles: design.cfg.missiles,
            missile_cooldown: 0.0,
            warp_cooldown: 0.0,
            dead: false,
            shield: 0.0,
            shield_flash: 0.0,
            shield_wait: 0.0,
            props,
            ground_time: 0.0,
            air_time: 1.0,
            hit_cooldown: 0.0,
            scrape: None,
            design,
        };
        ship.shield = ship.shield_limit();
        // Появляемся уже с тягой висения, чтобы не проседать на старте.
        for _ in 0..20 {
            ship.control(Command::default(), cfg);
        }
        for i in 0..ship.engines.len() {
            let (level, angle) = ship.target(i);
            ship.engines[i].level = level;
            ship.engines[i].angle = angle;
        }
        ship
    }

    pub fn mass(&self) -> f64 {
        self.props.mass
    }
    pub fn inertia(&self) -> f64 {
        self.props.inertia
    }
    pub fn landed(&self) -> bool {
        self.ground_time > 0.2
    }
    /// Точка рисунка корабля в мировых координатах.
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        self.pos + (local - self.props.com).rotate(self.angle)
    }
    pub fn to_local(&self, world: Vec2) -> Vec2 {
        (world - self.pos).rotate(-self.angle) + self.props.com
    }
    /// Сила двигателя на корабль в мировых координатах.
    pub fn engine_force(&self, i: usize) -> Vec2 {
        let (e, spec) = (&self.engines[i], &self.design.engines[i]);
        spec.axis.rotate(e.angle + self.angle) * (e.level * spec.max_thrust)
    }
    /// Плечо тяги в осях корабля. Тяга приложена на высоте центра масс: иначе боковая
    /// тяга низких сопел сначала крутит корпус и корабль стартует не в ту сторону.
    fn thrust_arm(&self, i: usize) -> Vec2 {
        v2(self.design.engines[i].pos.x - self.props.com.x, 0.0)
    }
    /// Момент от реальной тяги всех двигателей.
    pub fn engine_torque(&self) -> f64 {
        (0..self.engines.len())
            .map(|i| {
                self.thrust_arm(i)
                    .rotate(self.angle)
                    .cross(self.engine_force(i))
            })
            .sum()
    }
    fn main_thrust(&self) -> f64 {
        if self.fuel <= 0.0 {
            return 0.0;
        }
        (0..self.design.main_engines)
            .filter(|&i| !self.engines[i].broken)
            .map(|i| self.design.engines[i].max_thrust)
            .sum()
    }
    /// Доступная сейчас тяга, делённая на текущий вес.
    pub fn thrust_to_weight(&self, cfg: &Config) -> f64 {
        self.main_thrust() * self.boost_factor(cfg) / (self.props.mass * cfg.world.gravity)
    }
    fn boost_factor(&self, cfg: &Config) -> f64 {
        if self.boosting {
            cfg.flight.boost_thrust
        } else {
            1.0
        }
    }

    pub fn toggle_engine(&mut self, i: usize) {
        if i >= self.design.main_engines || self.crashed || self.dead {
            return;
        }
        // Отстреленный двигатель на ходу не починить.
        if self.design.engines[i]
            .modules
            .iter()
            .any(|&m| self.hp[m] <= 0.0 || (self.engines[i].broken && self.torn(m)))
        {
            return;
        }
        let broken = !self.engines[i].broken;
        self.engines[i].broken = broken;
        self.engines[i].unnoticed = FAILURE_NOTICE;
        for &m in &self.design.engines[i].modules {
            self.destroyed[m] = broken;
        }
    }

    /// Один шаг длиной `DT`.
    pub fn step(&mut self, cmd: Command, cfg: &Config, terrain: &Terrain) -> Option<Event> {
        self.scrape = None;
        if self.crashed {
            self.settle(terrain);
            return None;
        }
        self.missile_cooldown = (self.missile_cooldown - DT).max(0.0);
        self.warp_cooldown = (self.warp_cooldown - DT).max(0.0);
        self.recover();
        self.props = self.design.mass_props(self.fuel);
        self.update_heat(cmd, cfg);
        let spin_accel = self.control(cmd, cfg);
        self.actuate(cfg);

        let mut force = v2(0.0, -cfg.world.gravity * self.props.mass);
        let mut burn = 0.0;
        for i in 0..self.engines.len() {
            let f = self.engine_force(i);
            force += f;
            burn += f.len();
        }
        let engine_accel = self.engine_torque() / self.props.inertia;
        let gyro = match spin_accel {
            Some(want) => {
                (want - engine_accel).clamp(-cfg.flight.gyro_accel, cfg.flight.gyro_accel)
            }
            None => 0.0,
        };
        self.vel += force * (DT / self.props.mass);
        self.spin += (engine_accel + gyro) * DT;
        self.pos += self.vel * DT;
        self.angle = (self.angle + self.spin * DT + PI).rem_euclid(TAU) - PI;
        self.fuel = (self.fuel - burn / cfg.flight.exhaust_velocity * DT).max(0.0);

        self.collide(cfg, terrain)
    }

    fn update_heat(&mut self, cmd: Command, cfg: &Config) {
        let f = &cfg.flight;
        self.boosting =
            cmd.boost && cmd.thrust != Vec2::ZERO && !self.overheated && self.fuel > 0.0;
        if self.boosting {
            self.heat += DT / f.heat_time;
            if self.heat >= 1.0 {
                self.heat = 1.0;
                self.overheated = true;
                self.boosting = false;
            }
        } else {
            self.heat = (self.heat - DT / f.cool_time).max(0.0);
            if self.heat < f.heat_unlock {
                self.overheated = false;
            }
        }
    }

    /// Распределяет тягу по двигателям. Возвращает желаемое угловое ускорение,
    /// None: стабилизация выключена (корабль стоит на грунте).
    fn control(&mut self, cmd: Command, cfg: &Config) -> Option<f64> {
        let (g, f) = (cfg.world.gravity, &cfg.flight);
        let boost = self.boost_factor(cfg);
        let input = v2(cmd.thrust.x.clamp(-1.0, 1.0), cmd.thrust.y.clamp(-1.0, 1.0));
        let idle = input == Vec2::ZERO;
        if idle && self.landed() {
            self.engines.iter_mut().for_each(|e| e.wanted = Vec2::ZERO);
            return None;
        }

        let side = self.design.cfg.side_accel * boost;
        let available = self.main_thrust() * boost / self.props.mass;
        let top: f64 = self.design.cfg.side_accel * 0.35 * boost;

        // Ускорение, которое должны дать двигатели.
        let push = if self.computer {
            let speed = self.design.cfg.max_speed * if self.boosting { f.boost_speed } else { 1.0 };
            let goal = input.clamp_len(1.0) * speed;
            let want = (goal - self.vel) * f.velocity_gain;
            let want = v2(
                want.x.clamp(-side, side),
                want.y.clamp(-(g + top), available),
            );
            fit_thrust(want, g, available)
        } else {
            let up = if input.y > 0.0 {
                input.y * available
            } else {
                input.y * top
            };
            v2(input.x * side, up).clamp_len(available.max(top))
        };

        // Лёгкий крен в сторону разгона.
        let lean =
            -(push.x / self.design.cfg.side_accel).clamp(-1.0, 1.0) * f.max_lean.to_radians();
        let k = f.attitude_rate;
        let spin_accel = (k * k * (lean - self.angle) - 2.0 * k * self.spin).clamp(-4.0, 4.0);

        if !self.computer && idle {
            // Свободный полёт: угол держат только маховики.
            self.engines.iter_mut().for_each(|e| e.wanted = Vec2::ZERO);
        } else {
            self.allocate(push.rotate(-self.angle), spin_accel, boost);
        }
        Some(spin_accel)
    }

    /// Подбирает вектор тяги каждого двигателя, чтобы сумма сил и моментов была ближе
    /// всего к заказу (метод наименьших квадратов с ограничениями на тягу и сопло).
    fn allocate(&mut self, push: Vec2, spin_accel: f64, boost: f64) {
        // Когда тяги на всё не хватает: сначала высота (вес 1), затем угол, затем бок.
        const TORQUE_WEIGHT: f64 = 0.1;
        const SIDE_WEIGHT: f64 = 0.3;
        let side_axis = v2(1.0, 0.0).rotate(-self.angle);
        let m = self.props.mass;
        let gyration = (self.props.inertia / m).sqrt();
        let arms: Vec<Vec2> = (0..self.engines.len())
            .map(|i| self.thrust_arm(i) * (1.0 / gyration))
            .collect();
        let limits: Vec<f64> = (self.design.engines.iter().zip(&self.engines))
            .map(|(s, e)| {
                if (e.broken && e.unnoticed <= 0.0) || self.fuel <= 0.0 {
                    0.0
                } else {
                    s.max_thrust * boost / m
                }
            })
            .collect();
        let step = 1.0
            / arms
                .iter()
                .map(|a| 1.0 + TORQUE_WEIGHT * a.dot(*a))
                .sum::<f64>();
        let torque_goal = spin_accel * gyration;

        // Небольшая утечка не даёт двигателям годами толкать друг против друга.
        self.engines
            .iter_mut()
            .for_each(|e| e.wanted = e.wanted * 0.99);
        for _ in 0..80 {
            let (mut force, mut torque) = (-push, -torque_goal);
            for (e, arm) in self.engines.iter().zip(&arms) {
                force += e.wanted;
                torque += arm.cross(e.wanted);
            }
            force += side_axis * (force.dot(side_axis) * (SIDE_WEIGHT - 1.0));
            for (i, e) in self.engines.iter_mut().enumerate() {
                let gradient = force + arms[i].perp() * (torque * TORQUE_WEIGHT);
                let spec = &self.design.engines[i];
                e.wanted = into_sector(
                    e.wanted - gradient * step,
                    spec.axis,
                    spec.gimbal,
                    limits[i],
                );
            }
        }
    }

    /// Заказанные доля тяги и угол сопла.
    fn target(&self, i: usize) -> (f64, f64) {
        let (e, spec) = (&self.engines[i], &self.design.engines[i]);
        let level = e.wanted.len() * self.props.mass / spec.max_thrust;
        if level < 1e-3 {
            return (0.0, e.angle);
        }
        (
            level,
            spec.axis.cross(e.wanted).atan2(spec.axis.dot(e.wanted)),
        )
    }

    fn actuate(&mut self, cfg: &Config) {
        let spool = DT / self.design.cfg.spool;
        let turn = cfg.flight.gimbal_rate.to_radians() * DT;
        for i in 0..self.engines.len() {
            let (level, angle) = self.target(i);
            let dead = self.engines[i].broken || self.fuel <= 0.0;
            let e = &mut self.engines[i];
            e.unnoticed = (e.unnoticed - DT).max(0.0);
            e.level = if dead {
                0.0
            } else {
                e.level + (level - e.level).clamp(-spool, spool)
            };
            e.angle += (angle - e.angle).clamp(-turn, turn);
        }
    }

    /// Обломок оседает, если грунт под ним выбило.
    fn settle(&mut self, terrain: &Terrain) {
        const SINK: f64 = 12.0;
        let gap = |c: &Vec2| {
            let p = self.to_world(*c);
            p.y - terrain.height(p.x)
        };
        let gap = self
            .design
            .contacts
            .iter()
            .map(gap)
            .fold(f64::MAX, f64::min);
        if gap > 0.0 && gap < f64::MAX {
            self.pos.y -= gap.min(SINK * DT);
        }
    }

    fn collide(&mut self, cfg: &Config, terrain: &Terrain) -> Option<Event> {
        self.hit_cooldown = (self.hit_cooldown - DT).max(0.0);
        let mut deepest: Option<(f64, Vec2)> = None;
        let mut touching = Vec::new();
        for c in &self.design.contacts {
            let p = self.to_world(*c);
            let depth = terrain.height(p.x) - p.y;
            if depth > 0.0 {
                touching.push(p - self.pos);
                if deepest.is_none_or(|(d, _)| depth > d) {
                    deepest = Some((depth, p));
                }
            }
        }
        let Some((depth, point)) = deepest else {
            self.air_time += DT;
            if self.air_time > 0.3 {
                self.ground_time = 0.0;
            }
            return None;
        };
        self.air_time = 0.0;
        // Крайних точек и самой глубокой хватает, чтобы опереть твёрдое тело. Десятки
        // соседних точек решатель за несколько проходов не сводит, и корабль подпрыгивает.
        let by_x = |a: &Vec2, b: &Vec2| a.x.total_cmp(&b.x);
        let ends = (
            touching.iter().copied().min_by(by_x),
            touching.iter().copied().max_by(by_x),
        );
        let mut supports: Vec<Vec2> = [ends.0, ends.1, Some(point - self.pos)]
            .into_iter()
            .flatten()
            .collect();
        supports.dedup();

        let speed_at = |s: &Ship, arm: Vec2| s.vel + arm.perp() * s.spin;
        let impact = speed_at(self, point - self.pos).len();
        if impact > cfg.world.crash_speed || self.dead {
            self.crashed = true;
            self.engines.iter_mut().for_each(|e| e.level = 0.0);
            return Some(Event::Crash(point));
        }
        let slide = (speed_at(self, point - self.pos).dot(-terrain.normal(point.x).perp())).abs();
        self.scrape = (slide > 3.0).then_some((point.x, slide));
        let hard = impact >= cfg.world.land_speed;
        let bounce = if hard { 0.35 } else { 0.0 };

        let normal = terrain.normal(point.x);
        let along = -normal.perp();
        let (inv_m, inv_i) = (1.0 / self.props.mass, 1.0 / self.props.inertia);
        for pass in 0..12 {
            for &arm in &supports {
                let vn = speed_at(self, arm).dot(normal);
                if vn >= 0.0 {
                    continue;
                }
                let e = if pass == 0 { bounce } else { 0.0 };
                let jn = -(1.0 + e) * vn / (inv_m + arm.cross(normal).powi(2) * inv_i);
                self.push(arm, normal * jn, inv_m, inv_i);
                let vt = speed_at(self, arm).dot(along);
                let jt = -vt / (inv_m + arm.cross(along).powi(2) * inv_i);
                self.push(arm, along * jt.clamp(-0.7 * jn, 0.7 * jn), inv_m, inv_i);
            }
        }
        self.pos.y += depth * 0.8;

        if self.vel.len() < 1.0 && self.spin.abs() < 0.3 {
            self.ground_time += DT;
        } else if hard {
            self.ground_time = 0.0;
        }
        if hard && self.hit_cooldown <= 0.0 {
            self.hit_cooldown = 0.5;
            self.damage(point, 2.5 + (impact - cfg.world.land_speed) * 0.5);
            return Some(Event::Hit(point, impact));
        }
        None
    }

    pub(crate) fn push(&mut self, arm: Vec2, impulse: Vec2, inv_m: f64, inv_i: f64) {
        self.vel += impulse * inv_m;
        self.spin += arm.cross(impulse) * inv_i;
    }

    fn damage(&mut self, point: Vec2, radius: f64) {
        for i in 0..self.design.modules.len() {
            if (self.to_world(self.design.modules[i].pos) - point).len() <= radius {
                self.destroyed[i] = true;
                self.hp[i] = 0.0;
            }
        }
        self.check_losses();
    }

    /// Последствия потери модулей: двигатели глохнут, без мостика корабль погибает.
    fn check_losses(&mut self) {
        for (e, spec) in self.engines.iter_mut().zip(&self.design.engines) {
            if !e.broken && spec.modules.iter().any(|&m| self.destroyed[m]) {
                e.broken = true;
                e.unnoticed = FAILURE_NOTICE;
            }
        }
        let bridge = |(_, m): &(usize, &crate::ship::Module)| m.kind == ModuleKind::Bridge;
        let mut bridges = self.design.modules.iter().enumerate().filter(bridge);
        let headless = bridges.clone().next().is_some() && bridges.all(|(i, _)| self.destroyed[i]);
        if !self.dead && (headless || self.integrity() < 0.4) {
            self.dead = true;
            self.computer = false;
            self.engines.iter_mut().for_each(|e| e.broken = true);
            // Обломок медленно заваливается.
            self.spin += 0.25 * if self.vel.x > 0.0 { -1.0 } else { 1.0 };
        }
    }
}

/// Повреждения от оружия.
impl Ship {
    pub fn alive(&self) -> bool {
        !self.dead && !self.crashed
    }
    /// Доля уцелевшей прочности.
    pub fn integrity(&self) -> f64 {
        let full: f64 = (self.design.whole().modules.iter())
            .map(|m| m.kind.strength() * self.design.cfg.armor)
            .sum();
        self.hp.iter().sum::<f64>() / full
    }

    /// Первый целый модуль на отрезке и точка попадания. Через пробоины снаряд пролетает.
    pub fn trace(&self, from: Vec2, to: Vec2) -> Option<(usize, Vec2)> {
        let path = to - from;
        let reach = self.design.radius + path.len() + 4.0;
        if (from - self.pos).len() > reach {
            return None;
        }
        let steps = (path.len() / 0.4).ceil().max(1.0);
        (0..=steps as usize).find_map(|k| {
            let p = from + path * (k as f64 / steps);
            let i = self.design.module_at(self.to_local(p))?;
            (!self.destroyed[i]).then_some((i, p))
        })
    }

    /// Попадание в модуль. Возвращает мировые точки, где взорвались баки.
    pub fn strike(&mut self, module: usize, damage: f64, impulse: Vec2) -> Vec<Vec2> {
        /// Урон соседям от осколков.
        const SPLASH: f64 = 0.25;
        self.vel += impulse * (1.0 / self.props.mass);
        let damage = self.absorb(damage);
        let mut queue = vec![(module, damage)];
        let near = self.near(self.design.modules[module].pos, 4.1);
        queue.extend(near.into_iter().map(|(j, _)| (j, damage * SPLASH)));
        self.wound_all(queue)
    }

    /// Взрыв рядом или внутри корабля: к краю радиуса урон спадает.
    pub fn blast(&mut self, at: Vec2, radius: f64, damage: f64) -> Vec<Vec2> {
        let near = self.near(self.to_local(at), radius);
        if near.is_empty() {
            return Vec::new();
        }
        let damage = self.absorb(damage);
        let hits = near
            .into_iter()
            .map(|(j, d)| (j, damage * (1.0 - d / radius)));
        self.wound_all(hits.collect())
    }

    /// Модули ближе `r` к точке рисунка и расстояния до них.
    fn near(&self, at: Vec2, r: f64) -> Vec<(usize, f64)> {
        (self.design.modules.iter().enumerate())
            .map(|(j, m)| (j, (m.pos - at).len()))
            .filter(|(_, d)| *d <= r)
            .collect()
    }

    /// Раздаёт урон модулям; взорвавшиеся баки ранят соседей.
    fn wound_all(&mut self, queue: Vec<(usize, f64)>) -> Vec<Vec2> {
        self.wound(queue, true)
    }

    /// `chain`: взрыв бака ранит соседей. Луч выжигает топливо, не раскидывая корпус.
    pub(crate) fn wound(&mut self, mut queue: Vec<(usize, f64)>, chain: bool) -> Vec<Vec2> {
        const TANK_BLAST: f64 = 25.0;
        const AMMO_BLAST: f64 = 45.0;
        let tanks = (self.design.modules.iter())
            .filter(|m| m.kind == ModuleKind::Tank)
            .count() as f64;
        let mut blasts = Vec::new();
        while let Some((i, d)) = queue.pop() {
            if self.hp[i] <= 0.0 {
                continue;
            }
            self.hp[i] = (self.hp[i] - d).max(0.0);
            // Оторванный модуль, который чинят, второй раз не взрывается.
            if self.hp[i] > 0.0 || self.destroyed[i] {
                continue;
            }
            self.destroyed[i] = true;
            let power = match self.design.modules[i].kind {
                ModuleKind::Tank if self.fuel > 0.0 => {
                    self.fuel = (self.fuel - self.design.fuel_capacity / tanks).max(0.0);
                    TANK_BLAST
                }
                ModuleKind::Silo if self.missiles > 0 => {
                    self.missiles = self.missiles.saturating_sub(yard::SILO);
                    AMMO_BLAST
                }
                ModuleKind::Magazine if self.rounds().0 > 0 => AMMO_BLAST,
                _ => 0.0,
            };
            if power > 0.0 {
                blasts.push(self.to_world(self.design.modules[i].pos));
                if chain {
                    let near = self.near(self.design.modules[i].pos, 4.5);
                    queue.extend(near.into_iter().map(|(j, _)| (j, power)));
                }
            }
        }
        self.check_losses();
        blasts
    }

    /// Полная прочность модуля.
    pub fn full(&self, module: usize) -> f64 {
        self.design.modules[module].kind.strength() * self.design.cfg.armor
    }

    /// Модуль разбит и ещё не починен до половины.
    fn torn(&self, module: usize) -> bool {
        self.hp[module] < self.full(module) * 0.5
    }

    /// Целых модулей этого вида.
    fn working(&self, kind: ModuleKind) -> f64 {
        (self.design.modules.iter().zip(&self.destroyed))
            .filter(|(m, broken)| m.kind == kind && !**broken)
            .count() as f64
    }

    /// Сколько щита держат кузня и целые генераторы.
    pub fn shield_limit(&self) -> f64 {
        self.design.cfg.shield + yard::GENERATOR * self.working(ModuleKind::Generator)
    }

    /// Щит принимает удар первым. Возвращает урон, который прошёл дальше.
    pub(crate) fn absorb(&mut self, damage: f64) -> f64 {
        const RECHARGE_DELAY: f64 = 4.0;
        if self.shield_limit() <= 0.0 || self.dead {
            return damage;
        }
        self.shield_wait = RECHARGE_DELAY;
        let taken = self.shield.min(damage);
        if taken > 0.0 {
            self.shield -= taken;
            self.shield_flash = 0.35;
        }
        damage - taken
    }

    /// Щит наливается, сервиторы чинят: сначала оторванное и нужное, потом самое раненое.
    fn recover(&mut self) {
        const RECHARGE_SECONDS: f64 = 6.0;
        self.shield_flash = (self.shield_flash - DT).max(0.0);
        self.shield_wait = (self.shield_wait - DT).max(0.0);
        let limit = self.shield_limit();
        if self.shield_wait <= 0.0 && !self.dead {
            self.shield = (self.shield + limit / RECHARGE_SECONDS * DT).min(limit);
        }
        let servitors =
            self.design.cfg.servitors + yard::WORKSHOP * self.working(ModuleKind::Workshop);
        if servitors <= 0.0 || self.dead {
            return;
        }
        let need = |i: usize| {
            let share = self.hp[i] / self.full(i);
            let vital = !matches!(
                self.design.modules[i].kind,
                ModuleKind::Hull | ModuleKind::Tank | ModuleKind::Armor
            );
            // Меньше: важнее. Целому модулю помощь не нужна.
            (share < 0.999).then_some(share + if vital { 0.0 } else { 1.0 })
        };
        let worst = (0..self.hp.len())
            .filter_map(|i| Some((i, need(i)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = worst else { return };
        let torn = self.torn(i);
        self.hp[i] = (self.hp[i] + servitors * DT).min(self.full(i));
        if !torn || self.torn(i) {
            return;
        }
        // Дошли до половины: модуль снова в строю.
        self.destroyed[i] = false;
        for (e, spec) in self.engines.iter_mut().zip(&self.design.engines) {
            if spec.modules.contains(&i) && spec.modules.iter().all(|&m| !self.destroyed[m]) {
                e.broken = false;
            }
        }
    }

    /// Экипаж покинул корабль: он падает.
    pub fn abandon(&mut self) {
        self.dead = true;
        self.computer = false;
        self.engines.iter_mut().for_each(|e| e.broken = true);
    }

    /// Полные баки и погреба.
    pub fn resupply(&mut self) {
        self.fuel = self.design.fuel_capacity;
        self.ammo = self.design.cfg.gun.ammo;
        self.missiles = self.design.cfg.missiles;
        for (g, spec) in self.guns.iter_mut().zip(&self.design.guns) {
            g.ammo = if spec.shared { 0 } else { spec.gun.ammo };
        }
    }

    /// Ремонт и заправка между волнами.
    pub fn repair(&mut self) {
        for (i, m) in self.design.modules.iter().enumerate() {
            self.hp[i] = m.kind.strength() * self.design.cfg.armor;
            self.destroyed[i] = false;
        }
        self.engines.iter_mut().for_each(|e| e.broken = false);
        self.resupply();
        self.shield = self.shield_limit();
    }
}

/// Уменьшает манёвр так, чтобы вместе с компенсацией веса он укладывался в тягу.
fn fit_thrust(want: Vec2, g: f64, available: f64) -> Vec2 {
    let weight = v2(0.0, g);
    // Снижение разгружает двигатели, поэтому вниз разрешено всегда.
    if (want + weight).len() <= available || want.y <= -g {
        return want + weight;
    }
    if g >= available {
        return v2(0.0, available);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if (want * mid + weight).len() <= available {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    want * lo + weight
}

/// Ближайшая точка сектора: отклонение от оси не больше `half`, длина не больше `max`.
fn into_sector(f: Vec2, axis: Vec2, half: f64, max: f64) -> Vec2 {
    let angle = axis.cross(f).atan2(axis.dot(f));
    if angle.abs() <= half {
        return f.clamp_len(max);
    }
    let edge = axis.rotate(half * angle.signum());
    edge * f.dot(edge).clamp(0.0, max)
}

/// Превращает реальное время в целое число шагов физики.
/// Счёт в целых единицах, поэтому результат не зависит от разбиения на кадры.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    /// Наносекунды, умноженные на `TICK_HZ`.
    acc: u64,
}

impl Clock {
    const TICK: u64 = 1_000_000_000;

    pub fn advance(&mut self, elapsed: std::time::Duration) -> u32 {
        // После долгой паузы (свёрнутое окно) не догоняем больше четверти секунды.
        let ns = (elapsed.as_nanos() as u64).min(250_000_000);
        self.acc += ns * TICK_HZ;
        let ticks = self.acc / Self::TICK;
        self.acc %= Self::TICK;
        ticks as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Корабль с щитом и сервиторами на стапеле.
    fn fitted(shield: f64, servitors: f64) -> (Ship, Config, Terrain) {
        let cfg = Config::parse(crate::config::DEFAULT).unwrap();
        let mut plan = cfg.ships[0].clone();
        (plan.shield, plan.servitors) = (shield, servitors);
        let terrain = Terrain::moon();
        let at = v2(600.0, terrain.height(600.0) + 90.0);
        (Ship::new(Design::new(&plan, &cfg), at, &cfg), cfg, terrain)
    }

    #[test]
    fn shield_takes_the_blow_and_recharges() {
        let (mut s, cfg, terrain) = fitted(60.0, 0.0);
        s.strike(0, 40.0, Vec2::ZERO);
        assert!(s.integrity() > 0.9999 && s.shield == 20.0);
        s.strike(0, 30.0, Vec2::ZERO);
        assert!(s.integrity() < 1.0 && s.shield == 0.0);
        for _ in 0..3 * TICK_HZ {
            s.step(Command::default(), &cfg, &terrain);
        }
        assert_eq!(s.shield, 0.0);
        for _ in 0..8 * TICK_HZ {
            s.step(Command::default(), &cfg, &terrain);
        }
        assert!(s.shield > 59.0);
    }

    #[test]
    fn servitors_bring_a_lost_engine_back() {
        let (mut s, cfg, terrain) = fitted(0.0, 20.0);
        let module = s.design.engines[0].modules[0];
        s.strike(module, 60.0 * s.design.cfg.armor, Vec2::ZERO);
        assert!(s.engines[0].broken && s.alive());
        // Клавишей недочиненный двигатель не запустить.
        s.toggle_engine(0);
        assert!(s.engines[0].broken);
        for _ in 0..40 * TICK_HZ {
            s.step(Command::default(), &cfg, &terrain);
        }
        assert!(!s.engines[0].broken && s.integrity() > 0.999);
    }
}
