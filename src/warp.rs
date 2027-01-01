//! Мини варп-прыжок: корабль исчезает и появляется ближе к прицелу, сохраняя скорость.

use crate::fx::{Fx, To};
use crate::game::Game;
use crate::physics::Ship;
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};

/// Дальность прыжка, м.
pub const REACH: f64 = 75.0;
/// Короче прыгать незачем, м.
const SHORTEST: f64 = 12.0;
/// Сколько заряжается катушка, с.
pub const COOLDOWN: f64 = 6.0;

/// Поместится ли корабль в этом месте: не в грунте, не за краем и не внутри другого.
fn fits(ship: &Ship, at: Vec2, terrain: &Terrain, arena: Vec2, others: &[(Vec2, f64)]) -> bool {
    let r = ship.design.radius;
    let inside = (r..=arena.x - r).contains(&at.x) && at.y + r * 0.6 <= arena.y;
    let clear = ship.design.contacts.iter().all(|c| {
        let p = ship.to_world(*c) + at - ship.pos;
        p.y > terrain.height(p.x) + 1.0
    });
    inside && clear && (others.iter()).all(|(pos, size)| (at - *pos).len() > (r + size) * 0.85)
}

impl Game {
    /// Сдвигает корабль к точке. Возвращает, откуда и куда; `None`: некуда или рано.
    pub(crate) fn jump(&mut self, aim: Vec2) -> Option<(Vec2, Vec2)> {
        if !self.ship.alive() || self.ship.warp_cooldown > 0.0 {
            return None;
        }
        let from = self.ship.pos;
        let way = aim - from;
        let dir = way * (1.0 / way.len().max(1e-6));
        let others: Vec<(Vec2, f64)> = (self.enemies.iter().map(|e| &e.ship))
            .chain(self.mate_ship())
            .filter(|s| !s.crashed)
            .map(|s| (s.pos, s.design.radius))
            .collect();
        let arena = v2(self.cfg.world.arena_width, self.cfg.world.arena_height);
        let mut far = way.len().min(REACH);
        while far >= SHORTEST {
            let to = from + dir * far;
            if fits(&self.ship, to, &self.terrain, arena, &others) {
                self.ship.pos = to;
                self.ship.warp_cooldown = COOLDOWN;
                (self.ship.ground_time, self.ship.air_time) = (0.0, 1.0);
                return Some((from, to));
            }
            far -= 2.0;
        }
        None
    }

    pub(crate) fn warp(&mut self) {
        if self.paused || !self.ship.alive() {
            return;
        }
        let early = self.ship.warp_cooldown > 0.0;
        if let Some((from, to)) = self.jump(self.aim_point()) {
            let size = self.ship.design.radius;
            // Свой прыжок второй игрок уже увидел.
            let who = if self.swapped { To::Here } else { To::All };
            self.emit(Fx::Warp { from, to, size }, who);
        } else {
            self.tell(match early {
                true => "ВАРП-КАТУШКА ЕЩЁ КОПИТ ЗАРЯД",
                false => "ВАРП: НЕКУДА ПРЫГАТЬ",
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::input::Key;
    use crate::physics::{Command, TICK_HZ};

    fn game() -> Game {
        let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
        g.press(Key::Training);
        g.ship.pos = v2(600.0, 200.0);
        g.camera = g.ship.pos;
        g
    }

    #[test]
    fn jumps_to_the_aim_keeps_speed_and_recharges() {
        let mut g = game();
        g.ship.vel = v2(20.0, 5.0);
        g.aim_at = Some(v2(650.0, 210.0));
        g.press(Key::Warp);
        assert!((g.ship.pos - v2(650.0, 210.0)).len() < 1e-9);
        assert_eq!(g.ship.vel, v2(20.0, 5.0));
        g.press(Key::Warp);
        assert!((g.ship.pos - v2(650.0, 210.0)).len() < 1e-9);
        (0..COOLDOWN as u64 * TICK_HZ + 2).for_each(|_| g.step(Command::default()));
        // Дальше предела не прыгает.
        let from = g.ship.pos;
        g.aim_at = Some(from - v2(400.0, 0.0));
        g.press(Key::Warp);
        assert!(((from - g.ship.pos).len() - REACH).abs() < 1e-6);
    }

    #[test]
    fn never_lands_in_ground_walls_or_ships() {
        let mut g = game();
        let ground = g.terrain.height(600.0);
        g.ship.pos.y = ground + 40.0;
        g.aim_at = Some(v2(600.0, ground - 30.0));
        g.press(Key::Warp);
        let low = |g: &Game| {
            (g.ship.design.contacts.iter())
                .map(|c| g.ship.to_world(*c))
                .all(|p| p.y > g.terrain.height(p.x))
        };
        assert!(low(&g) && g.ship.pos.y < ground + 30.0);

        let mut g = game();
        g.add_enemy(3, v2(660.0, 200.0));
        g.aim_at = Some(v2(660.0, 200.0));
        g.press(Key::Warp);
        let gap = (g.ship.pos - v2(660.0, 200.0)).len();
        assert!(gap > g.enemies[0].ship.design.radius, "{gap}");

        let mut g = game();
        g.ship.pos.x = 30.0;
        g.aim_at = Some(v2(-100.0, 200.0));
        g.press(Key::Warp);
        assert!(g.ship.pos.x > 0.0);
    }
}
