//! Всё, что видно и слышно, но не влияет на бой: взрывы, искры, звуки, доклады.
//! В кооперативе создатель пересылает этот список напарнику.

use crate::audio::Sound;
use crate::vec2::Vec2;
use serde::{Deserialize, Serialize};

/// По сети число идёт половинной точностью.
mod short {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        (*v as f32).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        let v = f32::deserialize(d)?;
        // Огромные числа породили бы тысячи искр.
        if v.is_finite() {
            Ok(v.clamp(-1e4, 1e4) as f64)
        } else {
            Err(serde::de::Error::custom("не число"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fx {
    Cue {
        sound: Sound,
        at: Vec2,
        #[serde(with = "short")]
        gain: f64,
    },
    /// Взрыв с огнём, звуком и дрожью экрана.
    Explode {
        at: Vec2,
        drift: Vec2,
        #[serde(with = "short")]
        size: f64,
    },
    /// Только огонь.
    Puff {
        at: Vec2,
        drift: Vec2,
        #[serde(with = "short")]
        size: f64,
    },
    Burst {
        at: Vec2,
        amount: u16,
        #[serde(with = "short")]
        speed: f64,
    },
    Sparks {
        at: Vec2,
        back: Vec2,
        amount: u16,
    },
    Flash {
        at: Vec2,
        vel: Vec2,
    },
    Shake {
        at: Vec2,
        #[serde(with = "short")]
        power: f64,
    },
    /// Луч лазера.
    Beam {
        from: Vec2,
        to: Vec2,
    },
    /// Варп-прыжок корабля радиуса `size`.
    Warp {
        from: Vec2,
        to: Vec2,
        #[serde(with = "short")]
        size: f64,
    },
    /// Доклад в журнал.
    Say(String),
}

/// Кому показать.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum To {
    All,
    /// Только тому, чьё место сейчас обслуживается.
    Me,
    /// Только здесь: у напарника это уже показано или покажется само.
    Here,
}
