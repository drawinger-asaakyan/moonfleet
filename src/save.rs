//! Сохранение кампании между запусками.

use crate::forge::{Levels, MAX_LEVEL};
use crate::story::{Looks, LOOKS};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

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

/// Файл рядом с игрой, а для своего файла настроек рядом с ним: это другая кампания.
pub fn path(config: Option<&Path>) -> Option<PathBuf> {
    match config {
        Some(config) => Some(config.with_extension("save.toml")),
        None => Some(std::env::current_exe().ok()?.with_file_name("save.toml")),
    }
}

/// Нет файла: `None`. Испорченный файл откладывается рядом, чтобы его не затереть.
pub fn load(path: &Path) -> Result<Option<Save>, String> {
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    Save::parse(&text).map(Some).inspect_err(|_| {
        let _ = std::fs::rename(path, path.with_extension("broken.toml"));
    })
}

/// Пишет рядом и подменяет: сбой посреди записи старое сохранение не испортит.
pub fn store(path: &Path, save: &Save) -> Result<(), String> {
    let text = toml::to_string(save).map_err(|e| e.to_string())?;
    let fresh = path.with_extension("new");
    std::fs::write(&fresh, text)
        .and_then(|()| std::fs::rename(&fresh, path))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_survives_and_broken_one_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("moonfleet-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = path(Some(&dir.join("my.toml"))).unwrap();
        assert_eq!(file, dir.join("my.save.toml"));
        assert_eq!(load(&file), Ok(None));

        let mut save = Save::new("Стриж", (7, 21, 130), [4, 0, 1, 2, 3, 0, 0, 1], true);
        save.looks = [0, 3, 1, 2];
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
