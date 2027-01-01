//! Раскраска корабля: выбор игрока, на бой не влияет. Все краски из палитры сцены (`canvas`).

use crate::screen::Rgb;
use serde::{Deserialize, Serialize};

/// Краски от тени к блику.
pub type Ramp = [Rgb; 5];

/// Номера в списках ниже. Ноль везде: как с завода.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Livery {
    pub hull: u8,
    pub stripe: u8,
    pub pattern: u8,
    pub emblem: u8,
    pub flame: u8,
}

pub const HULLS: [(&str, Ramp); 7] = [
    (
        "сталь",
        [
            (34, 40, 52),
            (62, 70, 86),
            (100, 110, 126),
            (142, 152, 166),
            (204, 212, 220),
        ],
    ),
    (
        "воронёный",
        [
            (8, 10, 16),
            (24, 27, 42),
            (38, 41, 60),
            (58, 62, 86),
            (100, 110, 126),
        ],
    ),
    (
        "кость",
        [
            (76, 72, 72),
            (138, 132, 124),
            (172, 165, 152),
            (220, 214, 200),
            (240, 246, 250),
        ],
    ),
    (
        "багрянец",
        [
            (36, 20, 18),
            (78, 40, 34),
            (110, 24, 14),
            (170, 40, 24),
            (232, 62, 48),
        ],
    ),
    (
        "лазурь",
        [
            (14, 16, 28),
            (20, 32, 66),
            (30, 60, 112),
            (48, 100, 168),
            (120, 200, 255),
        ],
    ),
    (
        "олива",
        [
            (28, 26, 30),
            (44, 58, 40),
            (74, 96, 58),
            (110, 134, 84),
            (172, 165, 152),
        ],
    ),
    (
        "латунь",
        [
            (52, 32, 18),
            (108, 68, 30),
            (164, 112, 48),
            (212, 162, 80),
            (250, 218, 140),
        ],
    ),
];

/// Цвет узора. У заводского он свой для каждого корабля.
pub const STRIPES: [(&str, Rgb); 9] = [
    ("заводской", (0, 0, 0)),
    ("алый", (232, 62, 48)),
    ("оранжевый", (255, 134, 40)),
    ("жёлтый", (226, 178, 58)),
    ("зелёный", (62, 180, 86)),
    ("бирюзовый", (112, 224, 240)),
    ("синий", (64, 124, 190)),
    ("белый", (240, 246, 250)),
    ("чёрный", (14, 16, 28)),
];

pub const PATTERNS: [&str; 7] = [
    "полосы на концах",
    "без узора",
    "полоса посередине",
    "косая разметка",
    "шашки",
    "камуфляж",
    "крашеное днище",
];

/// Знак 7 на 7 точек.
pub const EMBLEMS: [(&str, [&str; 7]); 7] = [
    ("нет", [""; 7]),
    (
        "шестерня",
        [
            "..#.#..", ".#####.", "###.###", ".#...#.", "###.###", ".#####.", "..#.#..",
        ],
    ),
    (
        "череп",
        [
            ".#####.", "#######", "#..#..#", "#######", ".##.##.", ".#####.", ".#.#.#.",
        ],
    ),
    (
        "орёл",
        [
            "...#...", "#..##.#", "##.#.##", "#######", ".#####.", "..###..", ".#.#.#.",
        ],
    ),
    (
        "крест",
        [
            "..###..", "...#...", "#..#..#", "#######", "#..#..#", "...#...", "..###..",
        ],
    ),
    (
        "звезда",
        [
            "...#...", "...#...", "#######", ".#####.", "..###..", ".##.##.", ".#...#.",
        ],
    ),
    (
        "молния",
        [
            "....##.", "...##..", "..##...", ".#####.", "...##..", "..##...", ".##....",
        ],
    ),
];

/// Струя: четыре цвета от края к середине и отсвет на грунте.
pub struct Flame {
    pub ramp: [Rgb; 4],
    pub light: Rgb,
}

const FLAMES: [(&str, Flame); 5] = [
    (
        "заводское",
        Flame {
            ramp: [
                (110, 24, 14),
                (226, 84, 24),
                (255, 178, 62),
                (255, 248, 205),
            ],
            light: (255, 150, 60),
        },
    ),
    (
        "плазма",
        Flame {
            ramp: [
                (20, 32, 66),
                (48, 100, 168),
                (112, 224, 240),
                (228, 252, 255),
            ],
            light: (70, 190, 230),
        },
    ),
    (
        "колдовское",
        Flame {
            ramp: [(14, 46, 22), (34, 104, 50), (62, 180, 86), (150, 255, 164)],
            light: (60, 220, 90),
        },
    ),
    (
        "багровое",
        Flame {
            ramp: [(36, 20, 18), (110, 24, 14), (170, 40, 24), (232, 62, 48)],
            light: (230, 50, 40),
        },
    ),
    (
        "белое",
        Flame {
            ramp: [
                (58, 62, 86),
                (96, 118, 160),
                (170, 195, 230),
                (240, 246, 250),
            ],
            light: (190, 205, 235),
        },
    ),
];

/// Заводской форсаж.
const BLUE: Flame = Flame {
    ramp: [
        (44, 28, 120),
        (60, 100, 240),
        (120, 200, 255),
        (240, 250, 255),
    ],
    light: (90, 140, 255),
};

/// Что в раскраске можно менять, по порядку строк на странице.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Hull,
    Stripe,
    Pattern,
    Emblem,
    Flame,
}

pub const PARTS: [Part; 5] = [
    Part::Hull,
    Part::Stripe,
    Part::Pattern,
    Part::Emblem,
    Part::Flame,
];

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Hull => "Корпус",
            Part::Stripe => "Цвет узора",
            Part::Pattern => "Узор",
            Part::Emblem => "Знак",
            Part::Flame => "Пламя",
        }
    }
    fn count(self) -> u8 {
        (match self {
            Part::Hull => HULLS.len(),
            Part::Stripe => STRIPES.len(),
            Part::Pattern => PATTERNS.len(),
            Part::Emblem => EMBLEMS.len(),
            Part::Flame => FLAMES.len(),
        }) as u8
    }
}

impl Livery {
    fn slot(&mut self, part: Part) -> &mut u8 {
        match part {
            Part::Hull => &mut self.hull,
            Part::Stripe => &mut self.stripe,
            Part::Pattern => &mut self.pattern,
            Part::Emblem => &mut self.emblem,
            Part::Flame => &mut self.flame,
        }
    }

    /// Чужие или устаревшие номера становятся заводскими.
    pub fn checked(mut self) -> Livery {
        for part in PARTS {
            let slot = self.slot(part);
            if *slot >= part.count() {
                *slot = 0;
            }
        }
        self
    }

    pub fn turn(&mut self, part: Part, up: bool) {
        let n = part.count();
        let slot = self.slot(part);
        *slot = (*slot + if up { 1 } else { n - 1 }) % n;
    }

    /// Раскраска из случайного числа.
    pub fn random(mut seed: u64) -> Livery {
        let mut livery = Livery::default();
        for part in PARTS {
            seed = crate::effects::hash(seed);
            *livery.slot(part) = (seed % part.count() as u64) as u8;
        }
        livery
    }

    /// Название выбранного.
    pub fn value(self, part: Part) -> &'static str {
        let l = self.checked();
        match part {
            Part::Hull => HULLS[l.hull as usize].0,
            Part::Stripe => STRIPES[l.stripe as usize].0,
            Part::Pattern => PATTERNS[l.pattern as usize],
            Part::Emblem => EMBLEMS[l.emblem as usize].0,
            Part::Flame => FLAMES[l.flame as usize].0,
        }
    }

    pub fn flame(self, boost: bool) -> Flame {
        let own = &FLAMES[self.checked().flame as usize].1;
        let [_, b, c, d] = own.ramp;
        match (boost, self.flame) {
            (false, _) => Flame { ..*own },
            (true, 0) => BLUE,
            // Своё пламя на форсаже раскаляется добела.
            (true, _) => Flame {
                ramp: [b, c, d, (255, 255, 255)],
                light: own.light,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_reachable_and_foreign_numbers_are_harmless() {
        for part in PARTS {
            let mut l = Livery::default();
            let mut names = std::collections::HashSet::new();
            for _ in 0..part.count() {
                assert_eq!(l, l.checked());
                names.insert(l.value(part));
                l.turn(part, true);
            }
            assert_eq!(l, Livery::default());
            assert_eq!(names.len(), part.count() as usize);
            l.turn(part, false);
            l.turn(part, true);
            assert_eq!(l, Livery::default());
        }
        let bad = Livery {
            hull: 200,
            flame: 99,
            stripe: 2,
            ..Livery::default()
        };
        let good = Livery {
            stripe: 2,
            ..Livery::default()
        };
        assert_eq!(bad.checked(), good);
        assert!((0..500).all(|i| Livery::random(i) == Livery::random(i).checked()));
        assert!(EMBLEMS[1..]
            .iter()
            .all(|e| e.1.iter().all(|r| r.len() == 7)));
    }
}
