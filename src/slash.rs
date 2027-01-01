//! Луч прожигает корабль насквозь, а разрубленный распадается на куски.

use crate::physics::{Engine, Gun, Ship};
use crate::ship::{Cut, Design, ModuleKind};
use crate::vec2::{v2, Vec2};

/// Какую долю своей прочности модуль забирает у луча, сгорая.
const MELT: f64 = 0.35;
/// Во столько раз сильнее луч после мостика, бака или погреба: хватает, чтобы пройти
/// насквозь всё, кроме флагмана.
const CRITICAL: f64 = 7.0;
/// Флагман с ангаром одним выстрелом не взять.
const FLAGSHIP: f64 = 1.0;
/// Сколько силы остаётся на следующий корабль, не больше этой доли.
const PASS: f64 = 0.7;
/// Меньше стольких модулей: не кусок, а мусор.
const CRUMB: usize = 3;
const MAX_PARTS: usize = 5;
/// С меньшей долей модулей корабль уже не боец.
const CRIPPLED: f64 = 0.6;
/// С такой скоростью расходятся половины, м/с.
const PART_SPEED: f64 = 9.0;

/// Что луч сделал с кораблём.
#[derive(Debug, Default)]
pub struct Slash {
    /// Где прожжены модули.
    pub melted: Vec<Vec2>,
    /// Взорвавшиеся баки и погреба.
    pub blasts: Vec<Vec2>,
    /// Задето то, без чего корабль не живёт.
    pub critical: bool,
    /// Сколько силы осталось на следующие корабли.
    pub rest: f64,
    /// Модули на пути, в том числе разбитые раньше, и сам путь в осях корабля.
    path: Vec<usize>,
    line: (Vec2, Vec2),
    /// Столбец первого жизненно важного модуля: здесь корпус переломится.
    weak: usize,
}

/// Что откололось.
#[derive(Default)]
pub struct Severed {
    pub parts: Vec<Ship>,
    /// Слишком мелкие обломки: только место.
    pub crumbs: Vec<Vec2>,
}

impl Ship {
    /// Луч силы `power` по отрезку. `None`: мимо.
    pub fn slice(&mut self, from: Vec2, to: Vec2, power: f64) -> Option<Slash> {
        const STEP: f64 = 0.25;
        let way = to - from;
        let dir = way * (1.0 / way.len().max(1e-9));
        // Только часть пути возле корабля.
        let (mid, reach) = ((self.pos - from).dot(dir), self.design.radius + 6.0);
        let (start, end) = ((mid - reach).max(0.0), (mid + reach).min(way.len()));
        let mut path: Vec<(usize, Vec2)> = Vec::new();
        for k in 0..=((end - start).max(0.0) / STEP) as usize {
            let p = from + dir * (start + k as f64 * STEP);
            if let Some(i) = self.design.module_at(self.to_local(p)) {
                if path.iter().all(|(j, _)| *j != i) {
                    path.push((i, p));
                }
            }
        }
        if path.iter().all(|(i, _)| self.destroyed[*i]) {
            return None;
        }
        self.vel += dir * (power * 0.5 / self.mass());
        let mut slash = Slash {
            line: (self.to_local(from), dir.rotate(-self.angle)),
            path: path.iter().map(|p| p.0).collect(),
            ..Slash::default()
        };
        let mut left = self.absorb(power);
        let mut wounds = Vec::new();
        for (i, at) in path {
            if self.destroyed[i] {
                continue;
            }
            let hp = self.hp[i];
            if left < hp {
                wounds.push((i, left));
                left = 0.0;
                break;
            }
            wounds.push((i, hp));
            left -= hp * MELT;
            slash.melted.push(at);
            let vital = matches!(
                self.design.modules[i].kind,
                ModuleKind::Bridge | ModuleKind::Tank | ModuleKind::Magazine | ModuleKind::Silo
            );
            if vital && !slash.critical {
                slash.critical = true;
                slash.weak = self.design.modules[i].col;
                left *= match self.design.cfg.hangar {
                    Some(_) => FLAGSHIP,
                    None => CRITICAL,
                };
            }
        }
        slash.rest = left.min(power * PASS);
        slash.blasts = self.wound(wounds, false);
        Some(slash)
    }

    fn neighbours(&self, i: usize, diagonal: bool) -> impl Iterator<Item = usize> + '_ {
        let m = &self.design.modules[i];
        let (col, row) = (m.col as i64, m.row as i64);
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)));
        around
            .filter(move |&(dx, dy): &(i64, i64)| {
                let far = dx.abs() + dy.abs();
                far == 1 || (diagonal && far == 2)
            })
            .filter_map(move |(dx, dy)| {
                let (c, r) = (col + dx, row + dy);
                let inside =
                    c >= 0 && r >= 0 && c < self.design.cols as i64 && r < self.design.rows as i64;
                inside
                    .then(|| self.design.module_index(c as usize, r as usize))
                    .flatten()
            })
    }

    /// Какому куску принадлежит модуль и сколько всего кусков. Целые держатся сторонами.
    /// `without`: как если бы этого столбца не было.
    fn islands(&self, without: Option<usize>) -> (Vec<Option<usize>>, usize) {
        let n = self.design.modules.len();
        let whole = |i: usize| !self.destroyed[i] && Some(self.design.modules[i].col) != without;
        let mut owner: Vec<Option<usize>> = vec![None; n];
        let mut count = 0;
        for start in 0..n {
            if !whole(start) || owner[start].is_some() {
                continue;
            }
            owner[start] = Some(count);
            let mut queue = vec![start];
            while let Some(i) = queue.pop() {
                for j in self.neighbours(i, false) {
                    if whole(j) && owner[j].is_none() {
                        owner[j] = Some(count);
                        queue.push(j);
                    }
                }
            }
            count += 1;
        }
        (owner, count)
    }

    /// Срезало только верх или край: корпус ломается поперёк там, где задето важное.
    fn snap(&mut self, slash: &mut Slash) {
        let modules = &self.design.modules;
        // Ближний к месту попадания столбец, после которого отвалится кусок, а не крошка.
        let second = |c: usize| {
            let (owner, count) = self.islands(Some(c));
            let mut sizes = vec![0; count];
            owner.iter().flatten().for_each(|&k| sizes[k] += 1);
            sizes.sort_unstable();
            sizes.iter().rev().nth(1).copied().unwrap_or(0)
        };
        let enough = (self.destroyed.iter().filter(|d| !**d).count() / 4).max(CRUMB);
        let Some(weak) = (0..self.design.cols)
            .min_by_key(|&c| (enough.saturating_sub(second(c)), c.abs_diff(slash.weak)))
        else {
            return;
        };
        let column: Vec<usize> = (0..modules.len())
            .filter(|&i| modules[i].col == weak)
            .collect();
        if column.is_empty() {
            return;
        }
        slash.line = (modules[column[0]].pos, v2(0.0, -1.0));
        let wounds = column.iter().map(|&i| (i, self.hp[i])).collect();
        slash.path.extend(column);
        let blasts = self.wound(wounds, false);
        slash.blasts.extend(blasts);
    }

    /// Разбирает корабль на куски, если рез его разделил: сам остаётся той частью, где мостик.
    pub fn sever(&mut self, slash: &mut Slash) -> Severed {
        let n = self.design.modules.len();
        let (mut owner, mut count) = self.islands(None);
        let big = |owner: &[Option<usize>], count: usize| {
            let size = |k| owner.iter().filter(|o| **o == Some(k)).count();
            (0..count).filter(|&k| size(k) >= CRUMB).count()
        };
        let flagship = self.design.cfg.hangar.is_some();
        if slash.critical && !flagship && big(&owner, count) < 2 {
            self.snap(slash);
            (owner, count) = self.islands(None);
        }
        if count < 2 {
            return Severed::default();
        }
        // Разбитые раньше висят на том, кто рядом; прожжённые сейчас испарились.
        let mut edge: Vec<usize> = (0..n).filter(|&i| owner[i].is_some()).collect();
        while !edge.is_empty() {
            let mut next = Vec::new();
            for i in edge {
                for j in self.neighbours(i, false) {
                    if owner[j].is_none() && !slash.path.contains(&j) {
                        owner[j] = owner[i];
                        next.push(j);
                    }
                }
            }
            edge = next;
        }

        // Сколько целых модулей в каждом куске и есть ли там мостик.
        let (mut sizes, mut bridge) = (vec![0usize; count], vec![false; count]);
        for (i, k) in owner
            .iter()
            .enumerate()
            .filter_map(|(i, k)| Some((i, (*k)?)))
        {
            if !self.destroyed[i] {
                sizes[k] += 1;
                bridge[k] |= self.design.modules[i].kind == ModuleKind::Bridge;
            }
        }
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by_key(|&k| std::cmp::Reverse((bridge[k], sizes[k], count - k)));
        let whole = self.design.shared();
        let (at, along) = slash.line;
        let mut out = Severed::default();
        let mut main = None;
        for (rank, &k) in order.iter().enumerate() {
            let own: Vec<usize> = (0..n).filter(|&i| owner[i] == Some(k)).collect();
            let center = own
                .iter()
                .fold(Vec2::ZERO, |a, &i| a + self.design.modules[i].pos)
                * (1.0 / own.len() as f64);
            if rank > 0 && (own.len() < CRUMB || rank > MAX_PARTS) {
                out.crumbs.push(self.to_world(center));
                continue;
            }
            let side = match (center - at).dot(along.perp()) {
                d if d < 0.0 => -along.perp(),
                _ => along.perp(),
            };
            let (mut kept, mut stubs) = (
                vec![false; whole.modules.len()],
                vec![false; whole.modules.len()],
            );
            own.iter().for_each(|&i| kept[self.design.source[i]] = true);
            for &i in &slash.path {
                let near = self.neighbours(i, true).any(|j| owner[j] == Some(k));
                stubs[self.design.source[i]] = near && owner[i].is_none();
            }
            let mut scars = Vec::new();
            if let Some(old) = &self.design.cut {
                scars.clone_from(&old.scars);
                for (i, stub) in stubs.iter_mut().enumerate() {
                    let near = own.iter().any(|&j| {
                        let (a, b) = (&whole.modules[i], &self.design.modules[j]);
                        a.col.abs_diff(b.col) <= 1 && a.row.abs_diff(b.row) <= 1
                    });
                    *stub |= old.stub(i) && near;
                }
            }
            scars.push((at, side));
            let Some(design) = Design::part(&whole, Cut::new(&kept, &stubs, scars)) else {
                continue;
            };
            let mut piece = self.piece(design);
            let share = piece.mass() / self.mass();
            piece.vel += side.rotate(self.angle) * (PART_SPEED * (1.0 - share));
            let roll = if (center - at).dot(along) * side.cross(along) > 0.0 {
                1.0
            } else {
                -1.0
            };
            piece.spin += roll * 0.5 * (1.0 - share);
            if rank > 0 {
                piece.shield = 0.0;
                piece.abandon();
                out.parts.push(piece);
                continue;
            }
            let left = sizes[k] as f64 / whole.modules.len() as f64;
            if !piece.dead && (!bridge[k] || left < CRIPPLED) {
                piece.abandon();
            }
            main = Some(piece);
        }
        if let Some(main) = main {
            *self = main;
        }
        out
    }

    /// Тот же корабль, но только из модулей куска: они там же и летят так же.
    fn piece(&self, design: Design) -> Ship {
        let old: Vec<usize> = (design.source.iter())
            .filter_map(|p| self.design.source.binary_search(p).ok())
            .collect();
        let fuel = match self.design.fuel_capacity {
            full if full > 0.0 => self.fuel * design.fuel_capacity / full,
            _ => 0.0,
        };
        let props = design.mass_props(fuel);
        let destroyed: Vec<bool> = old.iter().map(|&i| self.destroyed[i]).collect();
        // Чей это был двигатель или орудие.
        let engines = (design.engines.iter())
            .map(|e| {
                let first = old[e.modules[0]];
                let mut groups = self.design.engines.iter();
                let before = groups.position(|e| e.modules.contains(&first));
                let mut engine = before.map_or(Engine::default(), |i| self.engines[i]);
                engine.broken = self.dead || e.modules.iter().any(|&m| destroyed[m]);
                engine
            })
            .collect();
        let guns = (design.guns.iter())
            .map(|g| {
                let first = old[g.modules[0]];
                let mut groups = self.design.guns.iter();
                let before = groups.position(|g| g.modules.contains(&first));
                before.map_or(Gun::default(), |i| self.guns[i])
            })
            .collect();
        let pos = self.pos + (props.com - self.props.com).rotate(self.angle);
        Ship {
            vel: self.vel + (pos - self.pos).perp() * self.spin,
            pos,
            fuel,
            props,
            engines,
            guns,
            hp: old.iter().map(|&i| self.hp[i]).collect(),
            destroyed,
            design,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::enemy::Origin;
    use crate::physics::{Command, TICK_HZ};
    use crate::terrain::Terrain;

    fn foe(cfg: &Config, kind: usize) -> Ship {
        let origin = Origin {
            kind,
            ..Origin::default()
        };
        Ship::new(origin.design(cfg), v2(600.0, 200.0), cfg)
    }

    fn lance(cfg: &Config) -> f64 {
        cfg.weapons
            .iter()
            .find(|w| w.gun.beam > 0.0)
            .unwrap()
            .gun
            .damage
    }

    #[test]
    fn a_shot_through_the_heart_cuts_ships_in_pieces() {
        let cfg = Config::parse(DEFAULT).unwrap();
        for kind in 1..=cfg.enemies.len() {
            let mut whole = foe(&cfg, kind);
            whole.shield = 0.0;
            let (mass, modules) = (whole.mass(), whole.design.modules.len());
            // Сверху вниз через середину мостика.
            let bridge = whole
                .design
                .modules
                .iter()
                .filter(|m| m.kind == ModuleKind::Bridge);
            let n = bridge.clone().count() as f64;
            let at = bridge.fold(Vec2::ZERO, |a, m| a + m.pos) * (1.0 / n);
            let top = whole.to_world(at) + v2(0.3, 60.0);
            let mut slash = whole.slice(top, top - v2(0.0, 150.0), lance(&cfg)).unwrap();
            assert!(slash.critical, "{kind}");
            let severed = whole.sever(&mut slash);
            let name = &cfg.enemies[kind - 1].name;
            println!(
                "{name}: {modules} модулей, кусков {}, жив {}",
                severed.parts.len(),
                whole.alive()
            );
            if modules >= 20 && kind < 9 {
                assert!(!severed.parts.is_empty(), "{name}");
                assert!(!whole.alive(), "{name}");
            }
            let sum: f64 = severed.parts.iter().map(|p| p.mass()).sum::<f64>() + whole.mass();
            assert!(sum <= mass + 1e-6, "{name}: {sum} {mass}");
            let terrain = Terrain::moon();
            for mut p in severed.parts.into_iter().chain([whole]) {
                for _ in 0..12 * TICK_HZ {
                    p.step(Command::default(), &cfg, &terrain);
                    assert!(p.pos.x.is_finite() && p.pos.y.is_finite(), "{name}");
                }
                assert!(p.crashed || p.alive(), "{name}");
            }
        }
    }

    /// Вдоль корабля резать дольше всего, но критический рез всё равно проходит.
    #[test]
    fn critical_cut_goes_all_the_way_along_the_hull() {
        let cfg = Config::parse(DEFAULT).unwrap();
        for kind in 1..=8 {
            let whole = foe(&cfg, kind);
            let vital = whole
                .design
                .modules
                .iter()
                .filter(|m| m.kind == ModuleKind::Tank);
            let Some(tank) = vital.min_by_key(|m| m.row) else {
                continue;
            };
            let at = whole.to_world(tank.pos);
            let mut s = whole.clone();
            s.shield = 0.0;
            let mut slash = s
                .slice(at - v2(90.0, 0.4), at + v2(90.0, 0.4), lance(&cfg))
                .unwrap();
            let name = &cfg.enemies[kind - 1].name;
            assert!(slash.critical, "{name}");
            assert!(slash.path.iter().all(|&i| s.destroyed[i]), "{name}");
            assert!(slash.rest > 0.0, "{name}");
            s.sever(&mut slash);
            assert!(!s.alive() || s.design.modules.len() < 14, "{name}");
        }
    }

    #[test]
    fn pieces_keep_their_places_and_can_be_rebuilt() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let mut s = foe(&cfg, 3);
        (s.angle, s.spin) = (0.3, 0.2);
        let before = s.clone();
        let mid = s.to_world(Vec2::ZERO);
        let mut slash = s
            .slice(mid + v2(0.5, 70.0), mid - v2(4.0, 70.0), 5000.0)
            .unwrap();
        let severed = s.sever(&mut slash);
        assert!(!severed.parts.is_empty());
        for p in severed.parts.iter().chain([&s]) {
            for (j, m) in p.design.modules.iter().enumerate() {
                let gap = p.to_world(m.pos) - before.to_world(m.pos);
                assert!(gap.len() < 1e-6);
                assert_eq!(before.design.modules[p.design.source[j]].pos, m.pos);
            }
            // По описанию второй игрок построит точно такой же кусок.
            let whole = before.design.shared();
            let copy = Design::part(&whole, p.design.cut.clone().unwrap()).unwrap();
            assert_eq!(copy.contacts, p.design.contacts);
            assert_eq!(copy.stamp, p.design.stamp);
        }
        // Второй рез делит уже половину.
        let mut half = s;
        let at = half.to_world(half.design.middle);
        let mut slash = half
            .slice(at - v2(80.0, 0.0), at + v2(80.0, 1.0), 5000.0)
            .unwrap();
        assert!(!half.sever(&mut slash).parts.is_empty());
        assert_eq!(half.design.cut.as_ref().unwrap().scars.len(), 2);
    }

    /// Куда бы ни попал критический рез, корабль крупнее дрона разваливается.
    #[test]
    fn every_critical_hit_breaks_the_hull() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let (mut hits, mut missed) = (0, 0);
        for kind in 1..=8 {
            let mut whole = foe(&cfg, kind);
            whole.shield = 0.0;
            if whole.design.modules.len() < 20 {
                continue;
            }
            for target in 0..whole.design.modules.len() {
                for turn in 0..8 {
                    let mut s = whole.clone();
                    let way = v2(90.0, 0.0).rotate(turn as f64 * 0.4);
                    let at = s.to_world(s.design.modules[target].pos);
                    let mut slash = s.slice(at - way, at + way, lance(&cfg)).unwrap();
                    let parts = s.sever(&mut slash).parts.len();
                    let name = &cfg.enemies[kind - 1].name;
                    hits += usize::from(slash.critical);
                    if slash.critical && parts == 0 {
                        missed += 1;
                        println!("{name} {target} {turn} осталось {}", s.design.modules.len());
                    }
                }
            }
        }
        assert_eq!(missed, 0, "из {hits}");
    }

    /// Флагман держит несколько выстрелов, но в конце концов и он разваливается.
    #[test]
    fn flagship_takes_several_shots() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let mut s = foe(&cfg, 10);
        let mut shots = 0;
        while s.alive() {
            shots += 1;
            let at = s.to_world(Vec2::ZERO);
            let mut slash = s.slice(at - v2(90.0, 9.0), at + v2(90.0, 9.0), lance(&cfg));
            s.sever(slash.as_mut().unwrap());
        }
        println!("выстрелов {shots}");
        assert!((2..=12).contains(&shots), "{shots}");
    }

    #[test]
    fn weak_beam_only_scratches() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let mut s = foe(&cfg, 3);
        let mid = s.to_world(Vec2::ZERO);
        let mut slash = s
            .slice(mid - v2(90.0, 0.0), mid + v2(90.0, 0.0), 30.0)
            .unwrap();
        assert!(slash.melted.is_empty() && !slash.critical && slash.rest == 0.0);
        assert!(s.sever(&mut slash).parts.is_empty() && s.design.cut.is_none());
        assert!(s
            .slice(mid + v2(-90.0, 60.0), mid + v2(90.0, 60.0), 500.0)
            .is_none());
    }
}
