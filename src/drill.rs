//! Тренировочный ангар: закрытый зал, где сами выбирают корабль, орудие и противника.

use crate::audio::Sound;
use crate::enemy::Orders;
use crate::fx::{Fx, To};
use crate::game::Game;
use crate::physics::{Command, Ship, DT};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};

/// Ширина и высота зала, м.
pub const HALL: Vec2 = v2(400.0, 150.0);
pub const MOST_FOES: usize = 4;
/// Через сколько после победы выходят новые враги, с.
const REST: f64 = 2.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conduct {
    /// Висят на месте.
    #[default]
    Still,
    /// Летают, но не стреляют.
    Dodge,
    Fight,
}

impl Conduct {
    pub const ALL: [Conduct; 3] = [Conduct::Still, Conduct::Dodge, Conduct::Fight];

    pub fn name(self) -> &'static str {
        match self {
            Conduct::Still => "висят мишенью",
            Conduct::Dodge => "уворачиваются",
            Conduct::Fight => "дерутся",
        }
    }
}

/// Что выбрано в ангаре.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drill {
    /// Номер корабля.
    pub ship: usize,
    /// Орудие на пробу из `[[weapons]]`; `None`: свои, как на верфи.
    pub weapon: Option<usize>,
    /// Номер врага с нуля.
    pub foe: usize,
    pub count: usize,
    pub conduct: Conduct,
    /// Корабль игрока не разбить.
    pub safe: bool,
}

impl Default for Drill {
    fn default() -> Self {
        Drill {
            ship: 0,
            weapon: None,
            foe: 1,
            count: 2,
            conduct: Conduct::Still,
            safe: true,
        }
    }
}

/// Тренировка идёт.
pub struct Session {
    pub drill: Drill,
    /// До следующих врагов и до нового корабля вместо разбитого, с.
    wait: f64,
    lost: f64,
}

impl Session {
    /// Мишень не стреляет и не улетает, что бы враг ни решил.
    pub(crate) fn tame(&self, orders: &mut Orders) {
        if self.drill.conduct == Conduct::Still {
            orders.command = Command::default();
        }
        if self.drill.conduct != Conduct::Fight {
            (orders.fire, orders.missile, orders.release) = (false, false, None);
        }
    }
}

impl Game {
    /// Превращает новую игру в тренировку.
    pub fn enter_hall(&mut self, drill: Drill) {
        self.training = true;
        (self.cfg.world.arena_width, self.cfg.world.arena_height) = (HALL.x, HALL.y);
        self.terrain = Terrain::hall(HALL);
        self.epoch += 1;
        self.set_drill(drill);
    }

    /// Новый выбор в ангаре: корабль и враги встают заново.
    pub fn set_drill(&mut self, mut drill: Drill) {
        drill.ship = drill.ship.min(self.cfg.ships.len() - 1);
        drill.foe = drill.foe.min(self.cfg.enemies.len().saturating_sub(1));
        drill.weapon = drill.weapon.filter(|&w| w < self.cfg.weapons.len());
        drill.count = drill.count.clamp(1, MOST_FOES);
        self.index = drill.ship;
        self.drill = Some(Session {
            drill,
            wait: 0.0,
            lost: 0.0,
        });
        self.fit.clear();
        self.refit_due = true;
        self.visit_yard();
        self.restart();
    }

    /// Где встаёт игрок: слева, чтобы враги были перед ним.
    pub(crate) fn drill_offset(&self) -> Option<f64> {
        self.drill.as_ref().map(|_| -HALL.x * 0.25)
    }

    /// Раз в шаг: погреба полны, новые враги вместо сбитых, новый корабль вместо разбитого.
    pub(crate) fn run_drill(&mut self) {
        let Some(mut s) = self.drill.take() else {
            return;
        };
        if self.ship.alive() {
            s.lost = 0.0;
            self.ship.resupply();
            if s.drill.safe {
                self.ship.repair();
            }
        } else {
            s.lost += DT;
            if s.lost > if s.drill.safe { 0.8 } else { 2.5 } {
                self.respawn();
            }
        }
        if self.enemies.iter().all(|e| !e.ship.alive()) && !self.cfg.enemies.is_empty() {
            s.wait -= DT;
            if s.wait <= 0.0 {
                s.wait = REST;
                self.line_up(s.drill.foe + 1, s.drill.count);
                self.toll(Sound::Chime, 0.7);
            }
        } else {
            s.wait = REST;
        }
        self.drill = Some(s);
        self.keep_inside();
    }

    /// Ставит врагов в ряды перед игроком. Крупных влезает меньше.
    fn line_up(&mut self, kind: usize, count: usize) {
        let mut size = 0.0;
        for i in 0..count {
            let wide = f64::max(size * 2.1, 55.0);
            let x = HALL.x * 0.25 + 90.0 + (i % 2) as f64 * wide + (i / 2) as f64 * 22.0;
            let y = HALL.y * 0.5 + (i / 2) as f64 * f64::max(size * 1.4, 36.0);
            let free = i == 0 || (x + size < HALL.x && y + size * 0.6 < HALL.y);
            if free {
                self.add_enemy(kind, v2(x, y));
                size = self.enemies.last().map_or(0.0, |e| e.ship.design.radius);
            }
        }
    }

    /// Стены и потолок отталкивают.
    fn keep_inside(&mut self) {
        let Some(hall) = self.terrain.hall else {
            return;
        };
        let mut knocks = Vec::new();
        let own = std::iter::once(&mut self.ship);
        for ship in own.chain(self.enemies.iter_mut().map(|e| &mut e.ship)) {
            knocks.extend(bounce(ship, hall));
        }
        for (at, speed) in knocks.into_iter().filter(|k| k.1 > 4.0) {
            let back = v2(hall.x / 2.0, hall.y / 2.0) - at;
            let back = back * (1.0 / back.len().max(1e-6));
            let amount = 6 + speed as u16 / 2;
            self.emit(Fx::Sparks { at, back, amount }, To::All);
            let power = (speed / 40.0).min(0.8);
            self.emit(
                Fx::Cue {
                    sound: Sound::Crunch(power as f32),
                    at,
                    gain: 0.5,
                },
                To::All,
            );
        }
    }
}

/// Возвращает корабль в зал. Место и скорость удара, если он был.
fn bounce(ship: &mut Ship, hall: Vec2) -> Option<(Vec2, f64)> {
    let (mut push, mut at) = (Vec2::ZERO, ship.pos);
    for c in &ship.design.contacts {
        let p = ship.to_world(*c);
        let over = v2(
            (-p.x).max(0.0) - (p.x - hall.x).max(0.0),
            -(p.y - hall.y).max(0.0),
        );
        if over.x.abs() > push.x.abs() {
            (push.x, at) = (over.x, p);
        }
        if over.y.abs() > push.y.abs() {
            (push.y, at) = (over.y, p);
        }
    }
    if push == Vec2::ZERO {
        return None;
    }
    ship.pos += push;
    let mut speed = 0.0f64;
    for (v, push) in [(&mut ship.vel.x, push.x), (&mut ship.vel.y, push.y)] {
        if push * *v < 0.0 {
            speed = speed.max(v.abs());
            *v *= -0.35;
        }
    }
    Some((at, speed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::input::Key;
    use crate::physics::TICK_HZ;
    use crate::yard;

    fn hall(drill: Drill) -> Game {
        let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
        g.enter_hall(drill);
        (0..10).for_each(|_| g.step(Command::default()));
        g
    }

    #[test]
    fn every_weapon_goes_on_every_ship() {
        let cfg = Config::parse(DEFAULT).unwrap();
        for ship in 0..cfg.ships.len() {
            for weapon in 0..cfg.weapons.len() {
                let g = hall(Drill {
                    ship,
                    weapon: Some(weapon),
                    ..Drill::default()
                });
                let glyph = cfg.weapons[weapon].glyph;
                let name = (&cfg.ships[ship].name, &cfg.weapons[weapon].name);
                assert!(
                    yard::faults(&cfg.ships[ship], &g.fit, &cfg).is_empty(),
                    "{name:?}"
                );
                let modules = &g.ship.design.modules;
                assert!(
                    modules.iter().any(|m| m.glyph == glyph),
                    "{name:?} {:?}",
                    g.fit
                );
                assert!(
                    modules.iter().all(|m| m.glyph != '='),
                    "{name:?} {:?}",
                    g.fit
                );
            }
        }
    }

    #[test]
    fn targets_hang_still_and_come_back() {
        let mut g = hall(Drill::default());
        assert_eq!(g.enemies.len(), 2);
        let places: Vec<Vec2> = g.enemies.iter().map(|e| e.ship.pos).collect();
        (0..5 * TICK_HZ).for_each(|_| g.step(Command::default()));
        for (e, at) in g.enemies.iter().zip(&places) {
            assert!((e.ship.pos - *at).len() < 6.0);
        }
        assert!(g.shells.is_empty() && g.missiles.is_empty());
        g.enemies.iter_mut().for_each(|e| e.ship.abandon());
        (0..20 * TICK_HZ).for_each(|_| g.step(Command::default()));
        assert_eq!(g.enemies.iter().filter(|e| e.ship.alive()).count(), 2);
        assert!(g.save().is_none());
    }

    #[test]
    fn walls_hold_and_the_ship_survives() {
        let mut g = hall(Drill::default());
        for thrust in [v2(-1.0, 0.0), v2(0.0, 1.0), v2(1.0, 0.3)] {
            (0..8 * TICK_HZ).for_each(|_| {
                g.step(Command {
                    thrust,
                    boost: true,
                })
            });
            let p = g.ship.pos;
            assert!(
                (0.0..HALL.x).contains(&p.x) && (0.0..HALL.y).contains(&p.y),
                "{p:?}"
            );
            assert!(g.leaving.is_none() && g.ship.alive());
        }
        let (rounds, full) = g.ship.rounds();
        assert_eq!(rounds, full);
    }

    #[test]
    fn fighting_targets_shoot_and_a_lost_ship_returns() {
        let mut g = hall(Drill {
            foe: 2,
            count: 4,
            conduct: Conduct::Fight,
            safe: false,
            ..Drill::default()
        });
        let mut shots = 0;
        let mut died = false;
        for _ in 0..90 * TICK_HZ {
            g.step(Command::default());
            shots = shots.max(g.shells.len());
            died |= !g.ship.alive();
        }
        assert!(shots > 0 && died);
        g.ship.abandon();
        (0..3 * TICK_HZ).for_each(|_| g.step(Command::default()));
        assert!(g.ship.alive());
        g.press(Key::NextShip);
        assert_eq!(g.ship_index(), 1);
    }
}
