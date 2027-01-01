//! Сохранение кампании между запусками.

use crate::forge::{Levels, MAX_LEVEL};
use crate::story::{Looks, LOOKS};
use crate::yard::Art;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const VERSION: u32 = 1;

/// Ход кампании. Незаконченный бой не хранится: волна начнётся заново.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    pub version: u32,
    /// Корабль по имени: порядок в config.toml может поменяться.
    pub ship: String,
    /// Сколько волн отбито.
    pub wave: usize,
    pub kills: u32,
    pub trophies: u32,
    pub levels: Levels,
    /// Разговор перед следующей волной уже был.
    pub talked: bool,
    /// Облики собеседников.
    #[serde(default)]
    pub looks: Looks,
    /// Чертёж, если корабль перестроен на верфи, и сколько трофеев в нём лежит.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fit: Art,
    #[serde(default, skip_serializing_if = "nothing")]
    pub invested: u32,
}

fn nothing(v: &u32) -> bool {
    *v == 0
}

impl Save {
    pub fn new(ship: &str, progress: (usize, u32, u32), levels: Levels, talked: bool) -> Save {
        let (wave, kills, trophies) = progress;
        Save {
            version: VERSION,
            ship: ship.into(),
            wave,
            kills,
            trophies,
            levels,
            talked,
            looks: Looks::default(),
            fit: Art::new(),
            invested: 0,
        }
    }

    fn parse(text: &str) -> Result<Save, String> {
        let save: Save = toml::from_str(text).map_err(|e| e.to_string())?;
        if save.version != VERSION {
            return Err(format!("версия {}", save.version));
        }
        if save.levels.iter().any(|&l| l > MAX_LEVEL) {
            return Err("неверная ступень улучшения".into());
        }
        if save.looks.iter().any(|&l| l >= LOOKS) {
            return Err("неверный облик".into());
        }
        Ok(save)
    }
}

/// Что у каждого из двоих своё.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatSave {
    pub ship: String,
    pub levels: Levels,
    pub trophies: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fit: Art,
    #[serde(default, skip_serializing_if = "nothing")]
    pub invested: u32,
}

/// Ход совместной кампании. Файл лежит у обоих, у каждого со своей стороны.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoopSave {
    pub version: u32,
    /// По номеру видно, та же ли это кампания.
    pub id: u32,
    pub wave: usize,
    pub kills: u32,
    pub talked: bool,
    #[serde(default)]
    pub looks: Looks,
    pub me: SeatSave,
    pub mate: SeatSave,
}

impl CoopSave {
    pub fn new(
        id: u32,
        (wave, kills): (usize, u32),
        talked: bool,
        looks: Looks,
        me: SeatSave,
        mate: SeatSave,
    ) -> CoopSave {
        CoopSave {
            version: VERSION,
            id,
            wave,
            kills,
            talked,
            looks,
            me,
            mate,
        }
    }

    /// Та же кампания глазами владельца файла.
    pub fn solo(&self) -> Save {
        let me = &self.me;
        let progress = (self.wave, self.kills, me.trophies);
        Save {
            looks: self.looks,
            fit: me.fit.clone(),
            invested: me.invested,
            ..Save::new(&me.ship, progress, me.levels, self.talked)
        }
    }

    fn parse(text: &str) -> Result<CoopSave, String> {
        let save: CoopSave = toml::from_str(text).map_err(|e| e.to_string())?;
        if save.version != VERSION {
            return Err(format!("версия {}", save.version));
        }
        let levels = save.me.levels.iter().chain(&save.mate.levels);
        if levels.into_iter().any(|&l| l > MAX_LEVEL) || save.looks.iter().any(|&l| l >= LOOKS) {
            return Err("неверная ступень или облик".into());
        }
        Ok(save)
    }
}

/// Сколько одиночных кампаний хранится сразу.
pub const SLOTS: usize = 3;

/// Что лежит в ячейке.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Empty,
    /// `at`: когда записана.
    Ready {
        save: Save,
        at: SystemTime,
    },
    Broken,
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Slot::Empty => f.write_str("пусто"),
            Slot::Broken => f.write_str("файл испорчен"),
            Slot::Ready { save, at } => {
                // Тип корабля в строку не влезает, хватит имени.
                let ship = save
                    .ship
                    .find('«')
                    .map_or(&save.ship[..], |i| &save.ship[i..]);
                let ago = at.elapsed().unwrap_or_default().as_secs() / 60;
                write!(
                    f,
                    "волна {} · {ship} · трофеев {} · ",
                    save.wave + 1,
                    save.trophies
                )?;
                match ago {
                    0 => f.write_str("только что"),
                    1..60 => write!(f, "{ago} мин назад"),
                    60..1440 => write!(f, "{} ч назад", ago / 60),
                    _ => write!(f, "{} дн назад", ago / 1440),
                }
            }
        }
    }
}

/// Смотрит в файл, ничего в нём не трогая.
pub fn peek(path: &Path) -> Slot {
    let Ok(bytes) = std::fs::read(path) else {
        return match path.exists() {
            true => Slot::Broken,
            false => Slot::Empty,
        };
    };
    let at = std::fs::metadata(path).and_then(|m| m.modified());
    match Save::parse(&String::from_utf8_lossy(&bytes)) {
        Ok(save) => Slot::Ready {
            save,
            at: at.unwrap_or(SystemTime::UNIX_EPOCH),
        },
        Err(_) => Slot::Broken,
    }
}

/// Освобождает ячейку: прежняя кампания остаётся рядом под именем `*.old-НОМЕР.toml`.
pub fn set_aside(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let free = (1..)
        .map(|n| path.with_extension(format!("old-{n}.toml")))
        .find(|p| !p.exists());
    std::fs::rename(path, free.unwrap_or_default()).map_err(|e| e.to_string())
}

/// Файл ячейки. Первая называется как раньше, когда ячеек не было.
pub fn slot_path(config: Option<&Path>, slot: usize) -> Option<PathBuf> {
    let first = path(config)?;
    if slot == 0 {
        return Some(first);
    }
    let name = first.file_name()?.to_string_lossy().into_owned();
    let name = name.replace("save.toml", &format!("save-{}.toml", slot + 1));
    Some(first.with_file_name(name))
}

/// Файл рядом с игрой, а для своего файла настроек рядом с ним: это другая кампания.
pub fn path(config: Option<&Path>) -> Option<PathBuf> {
    match config {
        Some(config) => Some(config.with_extension("save.toml")),
        None => Some(std::env::current_exe().ok()?.with_file_name("save.toml")),
    }
}

/// Файл совместной кампании: одиночную он не задевает.
pub fn coop_path(config: Option<&Path>) -> Option<PathBuf> {
    match config {
        Some(config) => Some(config.with_extension("coop.save.toml")),
        None => Some(
            std::env::current_exe()
                .ok()?
                .with_file_name("coop.save.toml"),
        ),
    }
}

/// Нет файла: `None`. Испорченный файл откладывается рядом, чтобы его не затереть.
pub fn load(path: &Path) -> Result<Option<Save>, String> {
    read(path, Save::parse)
}

pub fn load_coop(path: &Path) -> Result<Option<CoopSave>, String> {
    read(path, CoopSave::parse)
}

fn read<T>(path: &Path, parse: fn(&str) -> Result<T, String>) -> Result<Option<T>, String> {
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    parse(&text).map(Some).inspect_err(|_| {
        let _ = std::fs::rename(path, path.with_extension("broken.toml"));
    })
}

/// Пишет рядом и подменяет: сбой посреди записи старое сохранение не испортит.
pub fn store(path: &Path, save: &impl Serialize) -> Result<(), String> {
    let text = toml::to_string(save).map_err(|e| e.to_string())?;
    let fresh = path.with_extension("new");
    std::fs::write(&fresh, text)
        .and_then(|()| std::fs::rename(&fresh, path))
        .map_err(|e| e.to_string())
}

/// Чужая или более ранняя кампания не затирает прежнюю: та откладывается в `*.old-НОМЕР.save.toml`.
pub fn store_coop(path: &Path, save: &CoopSave) -> Result<(), String> {
    let other = |old: &CoopSave| old.id != save.id || old.wave > save.wave;
    if let Some(old) = load_coop(path).ok().flatten().filter(other) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let aside = name.replace(".save.toml", &format!(".old-{:08x}.save.toml", old.id));
        std::fs::rename(path, path.with_file_name(aside)).map_err(|e| e.to_string())?;
    }
    store(path, save)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_separate_files_and_nothing_is_lost() {
        let dir = std::env::temp_dir().join(format!("moonfleet-slots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("my.toml");
        let [a, b] = [0, 1].map(|i| slot_path(Some(&config), i).unwrap());
        assert_eq!(a, dir.join("my.save.toml"));
        assert_eq!(b, dir.join("my.save-2.toml"));
        assert_eq!(peek(&a), Slot::Empty);
        let save = |wave| Save::new("Лёгкий «Стриж»", (wave, 0, 7), Default::default(), true);
        for wave in [3, 4] {
            store(&a, &save(wave)).unwrap();
            let text = peek(&a).to_string();
            let wanted = format!("волна {} · «Стриж» · трофеев 7 · только что", wave + 1);
            assert_eq!(text, wanted);
            set_aside(&a).unwrap();
            assert_eq!(peek(&a), Slot::Empty);
        }
        set_aside(&a).unwrap();
        for (n, wave) in [(1, 3), (2, 4)] {
            let old = dir.join(format!("my.save.old-{n}.toml"));
            assert_eq!(load(&old), Ok(Some(save(wave))));
        }
        std::fs::write(&b, "мусор").unwrap();
        assert_eq!(peek(&b), Slot::Broken);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "мусор");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn file_survives_and_broken_one_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("moonfleet-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = path(Some(&dir.join("my.toml"))).unwrap();
        assert_eq!(file, dir.join("my.save.toml"));
        assert_eq!(load(&file), Ok(None));

        let mut save = Save::new("Стриж", (7, 21, 130), [4, 0, 1, 2, 3, 0, 0, 1], true);
        save.looks = [0, 3, 1, 2];
        (save.fit, save.invested) = (vec!["@O".into(), "VV".into()], 12);
        store(&file, &save).unwrap();
        store(&file, &save).unwrap();
        assert_eq!(load(&file), Ok(Some(save.clone())));

        let good = std::fs::read_to_string(&file).unwrap();
        for bad in [
            "мусор".to_string(),
            good.replace("version = 1", "version = 9"),
            good.replace("[4,", "[5,"),
            good.replace("[0, 3", "[0, 4"),
        ] {
            assert_ne!(bad, good);
            std::fs::write(&file, &bad).unwrap();
            assert!(load(&file).is_err());
            let aside = std::fs::read_to_string(file.with_extension("broken.toml")).unwrap();
            assert_eq!(aside, bad);
            assert_eq!(load(&file), Ok(None));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
