//! Настройки игрока из меню. Лежат отдельно от `config.toml`: тот с пояснениями и его правят руками.

use crate::config::{Config, Pixels, ZOOM_RANGE};
use crate::livery::Livery;
use crate::yard::Art;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Делений у громкости.
pub const LOUDEST: u8 = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Громкость от 0 до `LOUDEST`.
    pub music: u8,
    pub effects: u8,
    pub pixels: Pixels,
    pub zoom: f64,
    pub mono: bool,
    pub fps: bool,
    /// Показывать ролик при запуске.
    pub intro: bool,
    /// Узнавать при запуске, нет ли новой версии.
    pub updates: bool,
    /// Раскраска корабля. Таблица, поэтому в файле идёт последней.
    pub livery: Livery,
    /// Свои чертежи по имени корабля.
    pub designs: Designs,
}

pub type Designs = BTreeMap<String, Art>;

impl Settings {
    /// Пока игрок ничего не менял, всё берётся из `config.toml`.
    pub fn new(cfg: &Config) -> Settings {
        let level = |v: f64| (v * LOUDEST as f64).round() as u8;
        Settings {
            music: level(cfg.sound.music),
            effects: level(cfg.sound.volume),
            pixels: cfg.view.pixels,
            zoom: cfg.view.zoom,
            mono: false,
            fps: false,
            intro: true,
            updates: true,
            livery: Livery::default(),
            designs: Designs::new(),
        }
    }

    /// Чего в файле нет или что испорчено, остаётся как в `config.toml`.
    pub fn load(path: &Path, cfg: &Config) -> Settings {
        let base = Settings::new(cfg);
        let read = || {
            let text = std::fs::read_to_string(path).ok()?;
            let mut all = toml::Table::try_from(&base).ok()?;
            all.extend(text.parse::<toml::Table>().ok()?);
            all.try_into::<Settings>().ok()
        };
        let mut found = read().unwrap_or(base);
        found.music = found.music.min(LOUDEST);
        found.effects = found.effects.min(LOUDEST);
        found.livery = found.livery.checked();
        if !(ZOOM_RANGE.0..=ZOOM_RANGE.1).contains(&found.zoom) {
            found.zoom = cfg.view.zoom;
        }
        found
    }

    /// Громкость музыки и эффектов для микшера.
    pub fn volumes(&self) -> (f32, f32) {
        let share = |v: u8| v as f32 / LOUDEST as f32;
        (share(self.music), share(self.effects))
    }
}

pub fn path(config: Option<&Path>) -> Option<PathBuf> {
    match config {
        Some(config) => Some(config.with_extension("settings.toml")),
        None => Some(
            std::env::current_exe()
                .ok()?
                .with_file_name("settings.toml"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT;

    #[test]
    fn file_overrides_config_and_garbage_does_not() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let dir = std::env::temp_dir().join(format!("moonfleet-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = path(Some(&dir.join("my.toml"))).unwrap();
        assert_eq!(file, dir.join("my.settings.toml"));
        assert_eq!(Settings::load(&file, &cfg), Settings::new(&cfg));

        let mine = Settings {
            music: 3,
            pixels: Pixels::Half,
            zoom: 2.0,
            mono: true,
            intro: false,
            updates: false,
            livery: Livery::random(5),
            designs: [(cfg.ships[0].name.clone(), vec!["@O".into(), " V".into()])].into(),
            ..Settings::new(&cfg)
        };
        crate::save::store(&file, &mine).unwrap();
        assert_eq!(Settings::load(&file, &cfg), mine);
        // Файл от прежней версии: чего нет, берётся из config.toml.
        std::fs::write(
            &file,
            "music = 99\nzoom = 77.0\nold = 1\n[livery]\nhull = 2\nflame = 99\n",
        )
        .unwrap();
        let loaded = Settings::load(&file, &cfg);
        assert_eq!((loaded.music, loaded.zoom), (LOUDEST, cfg.view.zoom));
        assert_eq!((loaded.livery.hull, loaded.livery.flame), (2, 0));
        std::fs::write(&file, "мусор").unwrap();
        assert_eq!(Settings::load(&file, &cfg), Settings::new(&cfg));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
