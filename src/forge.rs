//! Кузня: улучшения корабля за трофеи между волнами.

use crate::config::{GunConfig, ShipConfig};

pub const MAX_LEVEL: u8 = 4;
/// Цена первой ступени, каждая следующая дороже на столько же.
const PRICE: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Plates,
    Shield,
    Servitors,
    Caliber,
    Litany,
    Spirit,
    Silos,
    Plasma,
}

pub const ALL: [Upgrade; 8] = [
    Upgrade::Plates,
    Upgrade::Shield,
    Upgrade::Servitors,
    Upgrade::Caliber,
    Upgrade::Litany,
    Upgrade::Spirit,
    Upgrade::Silos,
    Upgrade::Plasma,
];

/// Купленные ступени в порядке `ALL`.
pub type Levels = [u8; ALL.len()];

impl Upgrade {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plates => "АДАМАНТИЕВЫЕ ПЛИТЫ",
            Self::Shield => "ПУСТОТНЫЙ ЩИТ",
            Self::Servitors => "СЕРВИТОРЫ-РЕМОНТНИКИ",
            Self::Caliber => "СВЯЩЕННЫЙ КАЛИБР",
            Self::Litany => "ЛИТАНИЯ ПЕРЕЗАРЯДКИ",
            Self::Spirit => "ДУХ ПРИЦЕЛА",
            Self::Silos => "РАКЕТНЫЕ ШАХТЫ",
            Self::Plasma => "ПЛАЗМЕННЫЕ КАТУШКИ",
        }
    }

    /// Что скажет о нём Ирида.
    pub fn about(self) -> &'static str {
        match self {
            Self::Plates => "Плиты с павшего титана. Каждую я простучала молотком и простила ей прошлое.",
            Self::Shield => "Поле глотает снаряды и само наливается, если четыре секунды не трогать. О грунт не поможет.",
            Self::Servitors => "Шестеро, бывшие грешники. Чинят в бою и ставят на место даже оторванное. Не разговаривайте с ними.",
            Self::Caliber => "Снаряды с гравировкой. Текст короткий, зато еретик успевает прочесть.",
            Self::Litany => "Заряжающие поют на полтона выше, и орудия торопятся. Уши я им уже сняла.",
            Self::Spirit => "Быстрее снаряд, теснее разброс, полнее погреба. Дух прицела просит не моргать.",
            Self::Silos => "Лишние шахты и злее боеголовки. Освящены дважды, на случай осечки.",
            Self::Plasma => "Катушки греются, зато корабль прыгает как молодой. Держитесь за поручень веры.",
        }
    }

    /// Характеристика до и после покупки.
    pub fn effect(self, ship: &ShipConfig, level: u8) -> String {
        let show = |level: u8| {
            let mut levels = Levels::default();
            levels[self as usize] = level;
            let s = apply(ship, &levels);
            match self {
                Self::Plates => format!("{:.0}%", 100.0 * s.armor),
                Self::Shield => format!("{:.0}", s.shield),
                Self::Servitors => format!("{:.0}/с", s.servitors),
                Self::Caliber => format!("{:.1}", s.gun.damage),
                Self::Litany => format!("{:.0}/мин", 60.0 / s.gun.reload),
                Self::Spirit => format!("{:.0} м/с", s.gun.speed),
                Self::Silos => format!("{} шт", s.missiles),
                Self::Plasma => format!("{:.2} g", s.thrust_to_weight),
            }
        };
        let what = match self {
            Self::Plates => "прочность",
            Self::Shield => "поглощает урона",
            Self::Servitors => "ремонт прочности",
            Self::Caliber => "урон снаряда",
            Self::Litany => "темп стрельбы",
            Self::Spirit => "скорость снаряда",
            Self::Silos => "ракеты",
            Self::Plasma => "тяга к весу",
        };
        if level >= MAX_LEVEL {
            format!("{what}: {}", show(level))
        } else {
            format!("{what}: {} → {}", show(level), show(level + 1))
        }
    }
}

/// Сколько стоит следующая ступень. None: дальше некуда.
pub fn price(level: u8) -> Option<u32> {
    (level < MAX_LEVEL).then(|| PRICE * (level as u32 + 1))
}

/// Корабль со всеми купленными улучшениями.
pub fn apply(base: &ShipConfig, levels: &Levels) -> ShipConfig {
    let mut s = base.clone();
    let guns = |s: &mut ShipConfig, f: &dyn Fn(&mut GunConfig)| {
        f(&mut s.gun);
        let arms = s.fitout.iter_mut().flat_map(|y| &mut y.arms);
        arms.for_each(|w| f(&mut w.gun));
    };
    for (up, &level) in ALL.iter().zip(levels) {
        let n = level as f64;
        match up {
            Upgrade::Plates => s.armor *= 1.0 + 0.12 * n,
            Upgrade::Shield => s.shield += 60.0 * n,
            Upgrade::Servitors => s.servitors += 5.0 * n,
            Upgrade::Caliber => guns(&mut s, &|g| g.damage *= 1.0 + 0.12 * n),
            Upgrade::Litany => guns(&mut s, &|g| g.reload *= 0.91f64.powf(n)),
            Upgrade::Spirit => {
                guns(&mut s, &|g| {
                    g.speed *= 1.0 + 0.07 * n;
                    g.spread *= 0.8f64.powf(n);
                    g.ammo = (g.ammo as f64 * (1.0 + 0.15 * n)) as u32;
                });
            }
            Upgrade::Silos => {
                s.missiles += (base.missiles / 4).max(1) * level as u32;
                s.missile_power *= 1.0 + 0.12 * n;
            }
            Upgrade::Plasma => {
                s.thrust_to_weight *= 1.0 + 0.06 * n;
                s.side_accel *= 1.0 + 0.07 * n;
                s.max_speed *= 1.0 + 0.05 * n;
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};

    #[test]
    fn every_upgrade_changes_the_ship_at_every_level() {
        for ship in &Config::parse(DEFAULT).unwrap().ships {
            for (i, up) in ALL.into_iter().enumerate() {
                assert_eq!(up as usize, i);
                for level in 0..MAX_LEVEL {
                    let text = up.effect(ship, level);
                    let (old, new) = text.split_once(": ").unwrap().1.split_once(" → ").unwrap();
                    assert_ne!(old, new, "{} {level}: {text}", ship.name);
                }
                assert!(price(MAX_LEVEL).is_none());
            }
            let same = apply(ship, &Levels::default());
            assert_eq!(format!("{same:?}"), format!("{ship:?}"));
        }
    }
}
