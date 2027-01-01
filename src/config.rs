use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT: &str = include_str!("../config.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub world: World,
    pub flight: Flight,
    #[serde(default)]
    pub view: ViewConfig,
    #[serde(default)]
    pub sound: SoundConfig,
    #[serde(default)]
    pub battle: Battle,
    pub ships: Vec<ShipConfig>,
    #[serde(default)]
    pub enemies: Vec<ShipConfig>,
    #[serde(default)]
    pub yard: YardConfig,
    /// Орудия, которые можно поставить на верфи.
    #[serde(default)]
    pub weapons: Vec<Weapon>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct YardConfig {
    /// На сколько трофеев дороже заводского может быть корабль без доплаты.
    pub allowance: u32,
}

/// Орудие с верфи.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weapon {
    /// Буква в чертеже, строчная латинская.
    pub glyph: char,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// Клеток в ряд.
    pub size: usize,
    pub tons: f64,
    pub price: f64,
    /// `ammo` здесь на один ствол.
    pub gun: GunConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    pub gravity: f64,
    pub arena_width: f64,
    pub arena_height: f64,
    pub exit_seconds: f64,
    pub land_speed: f64,
    pub crash_speed: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    pub velocity_gain: f64,
    pub max_lean: f64,
    pub attitude_rate: f64,
    pub gyro_accel: f64,
    pub gimbal: f64,
    pub gimbal_rate: f64,
    pub boost_thrust: f64,
    pub boost_speed: f64,
    pub heat_time: f64,
    pub cool_time: f64,
    pub heat_unlock: f64,
    pub exhaust_velocity: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ViewConfig {
    pub zoom: f64,
    pub pixels: Pixels,
}

impl Default for ViewConfig {
    fn default() -> Self {
        ViewConfig {
            zoom: 1.0,
            pixels: Pixels::Auto,
        }
    }
}

/// Сколько пикселей рисовать в одной клетке терминала.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pixels {
    #[default]
    Auto,
    Octant,
    Quadrant,
    Half,
}

/// Допустимый масштаб, метров на клетку.
pub const ZOOM_RANGE: (f64, f64) = (0.5, 3.0);
/// Масштабы, при которых точка рисунка корабля точно ложится в пиксели.
pub const ZOOM_STEPS: [f64; 3] = [0.5, 1.0, 2.0];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipConfig {
    pub name: String,
    pub mass: f64,
    pub thrust_to_weight: f64,
    pub side_accel: f64,
    pub max_speed: f64,
    pub spool: f64,
    pub fuel_fraction: f64,
    /// Множитель прочности модулей.
    #[serde(default = "one")]
    pub armor: f64,
    #[serde(default)]
    pub gun: GunConfig,
    #[serde(default)]
    pub missiles: u32,
    /// Короткое описание для журнала.
    #[serde(default)]
    pub about: String,
    /// Цвет полос на корпусе.
    #[serde(default)]
    pub paint: Option<[u8; 3]>,
    /// Во сколько раз корабль сильнее бьёт корпусом и слабее страдает от удара.
    #[serde(default = "one")]
    pub ram: f64,
    #[serde(default)]
    pub tactic: Tactic,
    /// На каком расстоянии держится враг; ноль: по размеру кораблей.
    #[serde(default)]
    pub range: f64,
    #[serde(default = "missile_pause")]
    pub missile_pause: f64,
    /// Урон взрыва при гибели или ударе о корабль.
    #[serde(default)]
    pub warhead: f64,
    #[serde(default)]
    pub hangar: Option<Hangar>,
    /// Сколько урона поглощает пустотный щит.
    #[serde(default)]
    pub shield: f64,
    /// Сколько прочности в секунду возвращают сервиторы прямо в бою.
    #[serde(default)]
    pub servitors: f64,
    /// Множитель урона ракет.
    #[serde(default = "one")]
    pub missile_power: f64,
    /// Трофеи за победу над этим врагом.
    #[serde(default = "bounty")]
    pub bounty: u32,
    pub art: Vec<String>,
    /// Корабль перестроен на верфи.
    #[serde(skip)]
    pub fitout: Option<crate::yard::Fitout>,
}

fn one() -> f64 {
    1.0
}
fn bounty() -> u32 {
    30
}
fn missile_pause() -> f64 {
    11.0
}

/// Как враг ведёт бой.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tactic {
    #[default]
    Duel,
    Ram,
    Sniper,
    Bomber,
}

/// Ангар: какого врага (номер с единицы) выпускает, сколько всего и как часто.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hangar {
    pub enemy: usize,
    pub count: u32,
    pub pause: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GunConfig {
    pub damage: f64,
    pub reload: f64,
    pub speed: f64,
    pub ammo: u32,
    /// Снарядов за выстрел.
    pub pellets: u32,
    /// Разброс в каждую сторону, градусов.
    pub spread: f64,
    /// Дальность луча, м. Ноль: обычный снаряд.
    pub beam: f64,
    /// Сколько секунд держать спуск до выстрела.
    pub charge: f64,
}

impl Default for GunConfig {
    fn default() -> Self {
        GunConfig {
            damage: 15.0,
            reload: 0.25,
            speed: 160.0,
            ammo: 400,
            pellets: 1,
            spread: 0.5,
            beam: 0.0,
            charge: 0.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Battle {
    /// Номера врагов (с единицы) по волнам. Пусто: врагов нет.
    pub waves: Vec<Vec<usize>>,
    pub pause: f64,
    pub enemy_error: f64,
    pub missile_damage: f64,
    /// Во сколько раз враги прочнее, когда игроков двое.
    pub coop_armor: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SoundConfig {
    /// Громкость эффектов.
    pub volume: f64,
    /// Громкость музыки.
    pub music: f64,
    /// Какие дорожки где играют: части имён файлов из папки `music`.
    pub menu: Vec<String>,
    pub forge: Vec<String>,
    pub battle: Vec<String>,
    pub boss: Vec<String>,
}

impl Default for SoundConfig {
    fn default() -> Self {
        SoundConfig {
            volume: 0.6,
            music: 0.6,
            menu: Vec::new(),
            forge: Vec::new(),
            battle: Vec::new(),
            boss: Vec::new(),
        }
    }
}

impl Default for Battle {
    fn default() -> Self {
        Battle {
            waves: Vec::new(),
            pause: 5.0,
            enemy_error: 0.09,
            missile_damage: 110.0,
            coop_armor: 1.5,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Явный путь, иначе config.toml рядом с игрой или в текущей папке, иначе встроенный.
    pub fn load(explicit: Option<PathBuf>) -> Result<Config, String> {
        Config::load_text(explicit).map(|(cfg, _)| cfg)
    }

    /// Вместе с текстом файла: его отправляют второму игроку.
    pub fn load_text(explicit: Option<PathBuf>) -> Result<(Config, String), String> {
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("config.toml")));
        let path = explicit.or_else(|| {
            [beside_exe, Some(PathBuf::from("config.toml"))]
                .into_iter()
                .flatten()
                .find(|p| p.is_file())
        });
        match path {
            None => Ok((Config::parse(DEFAULT)?, DEFAULT.into())),
            Some(p) => {
                let text =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                let cfg = Config::parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
                Ok((cfg, text))
            }
        }
    }

    fn validate(&self) -> Result<(), String> {
        let (w, f) = (&self.world, &self.flight);
        let mut positive = vec![
            ("world.gravity", w.gravity),
            ("world.arena_width", w.arena_width),
            ("world.arena_height", w.arena_height),
            ("world.land_speed", w.land_speed),
            ("flight.velocity_gain", f.velocity_gain),
            ("flight.attitude_rate", f.attitude_rate),
            ("flight.gimbal_rate", f.gimbal_rate),
            ("flight.boost_thrust", f.boost_thrust),
            ("flight.boost_speed", f.boost_speed),
            ("flight.heat_time", f.heat_time),
            ("flight.cool_time", f.cool_time),
            ("flight.exhaust_velocity", f.exhaust_velocity),
            ("battle.pause", self.battle.pause),
            ("battle.missile_damage", self.battle.missile_damage),
            ("battle.coop_armor", self.battle.coop_armor),
        ];
        for s in self.ships.iter().chain(&self.enemies) {
            positive.extend([
                ("ships.mass", s.mass),
                ("ships.thrust_to_weight", s.thrust_to_weight),
                ("ships.side_accel", s.side_accel),
                ("ships.max_speed", s.max_speed),
                ("ships.spool", s.spool),
                ("ships.armor", s.armor),
                ("ships.ram", s.ram),
                ("ships.missile_pause", s.missile_pause),
                ("ships.gun.damage", s.gun.damage),
                ("ships.gun.reload", s.gun.reload),
                ("ships.gun.speed", s.gun.speed),
            ]);
        }
        if let Some((name, v)) = positive.iter().find(|(_, v)| !v.is_finite() || *v <= 0.0) {
            return Err(format!("{name} должно быть больше нуля, а задано {v}"));
        }
        for s in self.ships.iter().chain(&self.enemies) {
            for (name, v) in [
                ("range", s.range),
                ("warhead", s.warhead),
                ("gun.spread", s.gun.spread),
            ] {
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("{}: {name} не может быть меньше нуля", s.name));
                }
            }
            if !(1..=50).contains(&s.gun.pellets) {
                return Err(format!("{}: gun.pellets должно быть от 1 до 50", s.name));
            }
            let Some(h) = &s.hangar else { continue };
            let carried = h.enemy.checked_sub(1).and_then(|i| self.enemies.get(i));
            if carried.is_none_or(|c| c.hangar.is_some()) {
                return Err(format!(
                    "{}: hangar.enemy должен быть номером врага без своего ангара",
                    s.name
                ));
            }
            if !h.pause.is_finite() || h.pause <= 0.0 {
                return Err(format!("{}: hangar.pause должно быть больше нуля", s.name));
            }
        }
        for (i, w) in self.weapons.iter().enumerate() {
            let g = &w.gun;
            let numbers = [w.tons, w.price, g.damage, g.reload, g.speed];
            let good = numbers.iter().all(|v| v.is_finite() && *v > 0.0)
                && w.glyph.is_ascii_lowercase()
                && self.weapons[..i].iter().all(|o| o.glyph != w.glyph)
                && (1..=4).contains(&w.size)
                && (1..=50).contains(&g.pellets)
                && [g.spread, g.beam, g.charge]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.0);
            if !good {
                return Err(format!("weapons, {}: проверьте букву и числа", w.name));
            }
        }
        if w.crash_speed <= w.land_speed {
            return Err("world.crash_speed должно быть больше land_speed".into());
        }
        if !(0.0..=90.0).contains(&f.gimbal) {
            return Err("flight.gimbal должно быть от 0 до 90".into());
        }
        if !(ZOOM_RANGE.0..=ZOOM_RANGE.1).contains(&self.view.zoom) {
            return Err(format!(
                "view.zoom должно быть от {} до {}",
                ZOOM_RANGE.0, ZOOM_RANGE.1
            ));
        }
        if self.ships.is_empty() {
            return Err("нужен хотя бы один корабль".into());
        }
        if !(0.0..=1.0).contains(&self.sound.volume) {
            return Err("sound.volume должно быть от 0 до 1".into());
        }
        if !(0.0..=1.0).contains(&self.sound.music) {
            return Err("sound.music должно быть от 0 до 1".into());
        }
        let error = self.battle.enemy_error;
        if !error.is_finite() || error < 0.0 {
            return Err("battle.enemy_error не может быть меньше нуля".into());
        }
        for &n in self.battle.waves.iter().flatten() {
            if n == 0 || n > self.enemies.len() {
                return Err(format!(
                    "battle.waves: врага {n} нет, описано {}",
                    self.enemies.len()
                ));
            }
        }
        for s in self.ships.iter().chain(&self.enemies) {
            if !(0.0..0.95).contains(&s.fuel_fraction) {
                return Err(format!(
                    "{}: fuel_fraction должно быть от 0 до 0.95",
                    s.name
                ));
            }
            if let Some(c) = s
                .art
                .iter()
                .flat_map(|l| l.chars())
                .find(|c| !" #@O=V^".contains(*c))
            {
                return Err(format!("{}: неизвестный модуль '{c}'", s.name));
            }
            for (need, what) in [('V', "двигателя V"), ('O', "бака O")] {
                if !s.art.iter().any(|l| l.contains(need)) {
                    return Err(format!("{}: в рисунке нет {what}", s.name));
                }
            }
        }
        Ok(())
    }
}
