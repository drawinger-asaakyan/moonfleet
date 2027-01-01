//! Музыка из папки `music` рядом с игрой. Файлы читает отдельный поток, микшер берёт готовое.

use crate::audio::RATE;
use crate::config::SoundConfig;
use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};

/// Что происходит на экране: у каждого настроения свои дорожки.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    Menu,
    /// Разговоры и кузня.
    Calm,
    Battle,
    /// Волна с флагманом.
    Boss,
}

const MOODS: usize = 4;
type Frame = [f32; 2];

/// Дорожка, отсчёт за отсчётом с частотой `RATE`. `None`: кончилась.
pub trait Source {
    fn next(&mut self) -> Option<Frame>;
}

type Opener = Box<dyn Fn(&Path) -> Option<Box<dyn Source>> + Send>;

/// Проигрыватель одного настроения: на паузе помнит место.
#[derive(Default)]
struct Deck {
    list: Vec<PathBuf>,
    at: usize,
    source: Option<Box<dyn Source>>,
    level: f32,
}

impl Deck {
    fn skip(&mut self) {
        self.at = (self.at + 1) % self.list.len().max(1);
        self.source = None;
    }

    fn next(&mut self, open: &Opener) -> Option<Frame> {
        // Испорченные файлы пропускаем; если такие все, молчим.
        for _ in 0..=self.list.len() {
            if self.source.is_none() {
                self.source = self.list.get(self.at).and_then(|path| open(path));
            }
            if let Some(frame) = self.source.as_mut().and_then(|s| s.next()) {
                return Some(frame);
            }
            self.skip();
        }
        self.list.clear();
        None
    }
}

/// Плавно переходит от одного настроения к другому.
struct Jukebox {
    decks: [Deck; MOODS],
    open: Opener,
    wave: Option<usize>,
}

/// Чего хочет игра.
#[derive(Clone, Copy, Default)]
struct Want {
    mood: Mood,
    wave: usize,
    skips: u32,
}

const FADE_SECONDS: f32 = 1.2;

impl Jukebox {
    fn new(lists: [Vec<PathBuf>; MOODS], open: Opener) -> Jukebox {
        Jukebox {
            decks: lists.map(|list| Deck {
                list,
                ..Deck::default()
            }),
            open,
            wave: None,
        }
    }

    /// Новая волна начинается со следующей дорожки.
    fn turn(&mut self, want: Want) {
        if want.mood == Mood::Battle && self.wave != Some(want.wave) {
            let deck = &mut self.decks[Mood::Battle as usize];
            if self.wave.is_some() && deck.level <= 0.0 {
                deck.skip();
            }
            self.wave = Some(want.wave);
        }
    }

    fn fill(&mut self, mood: Mood, out: &mut Vec<Frame>, frames: usize) {
        let step = 1.0 / (FADE_SECONDS * RATE as f32);
        for _ in 0..frames {
            let mut sum = [0.0; 2];
            for (i, deck) in self.decks.iter_mut().enumerate() {
                let goal = if i == mood as usize { step } else { -step };
                deck.level = (deck.level + goal).clamp(0.0, 1.0);
                if deck.level <= 0.0 {
                    continue;
                }
                if let Some(frame) = deck.next(&self.open) {
                    sum[0] += frame[0] * deck.level;
                    sum[1] += frame[1] * deck.level;
                }
            }
            out.push(sum);
        }
    }

    fn title(&self, mood: Mood) -> String {
        let deck = &self.decks[mood as usize];
        deck.list.get(deck.at).map_or(String::new(), |p| name(p))
    }
}

/// Название из имени файла, без номера в начале.
fn name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let cut = stem.trim_start_matches(|c: char| c.is_ascii_digit() || " .-_".contains(c));
    if cut.is_empty() { &stem } else { cut }.to_string()
}

/// Раздаёт файлы по настроениям. Чего нет в настройках, тому достаётся всё.
fn share(files: &[PathBuf], cfg: &SoundConfig) -> [Vec<PathBuf>; MOODS] {
    let pick = |names: &[String]| -> Vec<PathBuf> {
        (names.iter())
            .filter_map(|want| {
                let want = want.to_lowercase();
                files
                    .iter()
                    .find(|f| name(f).to_lowercase().contains(&want))
            })
            .cloned()
            .collect()
    };
    let or = |some: Vec<PathBuf>, other: &[PathBuf]| match some.is_empty() {
        true => other.to_vec(),
        false => some,
    };
    let battle = or(pick(&cfg.battle), files);
    [
        or(pick(&cfg.menu), files),
        or(pick(&cfg.forge), files),
        battle.clone(),
        or(pick(&cfg.boss), &battle),
    ]
}

/// Папка с музыкой: рядом с игрой, иначе в текущей папке.
fn files() -> Vec<PathBuf> {
    let beside = std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name("music"));
    for dir in [beside, Some(PathBuf::from("music"))].into_iter().flatten() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")))
            .collect();
        if !files.is_empty() {
            files.sort();
            return files;
        }
    }
    Vec::new()
}

/// Файл mp3.
struct Mp3 {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    channels: usize,
    /// Отсчётов файла на один наш.
    step: f64,
    at: f64,
    samples: Vec<f32>,
    ended: bool,
}

impl Mp3 {
    fn open(path: &Path) -> Option<Mp3> {
        Mp3::read(Box::new(File::open(path).ok()?))
    }

    fn read(source: Box<dyn MediaSource>) -> Option<Mp3> {
        let stream = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let reader = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .ok()?;
        let track = reader.default_track(TrackType::Audio)?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(
                track.codec_params.as_ref()?.audio()?,
                &AudioDecoderOptions::default(),
            )
            .ok()?;
        Some(Mp3 {
            track: track.id,
            reader,
            decoder,
            channels: 2,
            step: 1.0,
            at: 0.0,
            samples: Vec::new(),
            ended: false,
        })
    }

    /// Следующий кусок файла вместо сыгранного. false: файл кончился.
    fn load(&mut self) -> bool {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(Some(packet)) => packet,
                _ => return false,
            };
            if packet.track_id != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    let spec = audio.spec();
                    self.step = spec.rate() as f64 / RATE as f64;
                    self.channels = spec.channels().count().max(1);
                    let played = self.samples.len() / self.channels;
                    // Последний отсчёт остаётся: между ним и новым ещё считать середину.
                    let kept = played.min(1);
                    let tail = self.samples[(played - kept) * self.channels..].to_vec();
                    self.at -= (played - kept) as f64;
                    let mut fresh: Vec<f32> = Vec::new();
                    audio.copy_to_vec_interleaved(&mut fresh);
                    self.samples = tail;
                    self.samples.extend(fresh);
                    return true;
                }
                Err(Error::DecodeError(_) | Error::IoError(_)) => {}
                Err(_) => return false,
            }
        }
    }
}

impl Source for Mp3 {
    fn next(&mut self) -> Option<Frame> {
        while !self.ended && self.at + 1.0 >= (self.samples.len() / self.channels) as f64 {
            self.ended = !self.load();
        }
        if self.ended {
            return None;
        }
        let (i, k) = (self.at as usize, self.at.fract() as f32);
        self.at += self.step;
        let side = |s: usize| {
            let s = s.min(self.channels - 1);
            let (a, b) = (
                self.samples[i * self.channels + s],
                self.samples[(i + 1) * self.channels + s],
            );
            a + (b - a) * k
        };
        Some([side(0), side(1)])
    }
}

/// Запись mp3, вшитая в игру.
pub fn embedded(bytes: &'static [u8]) -> Option<impl Source> {
    Mp3::read(Box::new(std::io::Cursor::new(bytes)))
}

/// Сколько секунд в файле, его средняя и наибольшая громкость: для подбора уровня.
pub fn measure(path: &Path) -> Option<(f64, f64, f32)> {
    let mut file = Mp3::open(path)?;
    let (mut n, mut sum, mut peak) = (0u64, 0.0, 0.0f32);
    while let Some(frame) = file.next() {
        n += 1;
        sum += frame.iter().map(|v| (v * v) as f64).sum::<f64>() / 2.0;
        peak = frame.iter().fold(peak, |p, v| p.max(v.abs()));
    }
    Some((n as f64 / RATE as f64, (sum / n.max(1) as f64).sqrt(), peak))
}

/// Готовая музыка на четверть секунды вперёд.
pub type Ring = Arc<Mutex<VecDeque<Frame>>>;
const AHEAD: usize = RATE as usize / 4;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Пульт: игра говорит, что происходит, поток играет.
pub struct Music {
    pub ring: Ring,
    want: Arc<Mutex<Want>>,
    title: Arc<Mutex<String>>,
}

impl Music {
    /// None: музыки нет.
    pub fn start(cfg: &SoundConfig) -> Option<Music> {
        let files = files();
        if files.is_empty() {
            return None;
        }
        let lists = share(&files, cfg);
        let music = Music {
            ring: Ring::default(),
            want: Arc::default(),
            title: Arc::default(),
        };
        let (ring, want, title) = (
            Arc::downgrade(&music.ring),
            music.want.clone(),
            music.title.clone(),
        );
        std::thread::spawn(move || {
            let open: Opener = Box::new(|p| Some(Box::new(Mp3::open(p)?)));
            let mut box_ = Jukebox::new(lists, open);
            let (mut skips, mut fresh) = (0, Vec::new());
            // Кольцо отпустили: игра закрылась.
            while let Some(ring) = ring.upgrade() {
                let want = *lock(&want);
                box_.turn(want);
                if want.skips != skips {
                    skips = want.skips;
                    box_.decks[want.mood as usize].skip();
                }
                let free = AHEAD.saturating_sub(lock(&ring).len());
                if free > 0 {
                    box_.fill(want.mood, &mut fresh, free);
                    lock(&ring).extend(fresh.drain(..));
                    *lock(&title) = box_.title(want.mood);
                }
                drop(ring);
                std::thread::sleep(Duration::from_millis(15));
            }
        });
        Some(music)
    }

    pub fn play(&self, mood: Mood, wave: usize) {
        let mut want = lock(&self.want);
        (want.mood, want.wave) = (mood, wave);
    }
    pub fn skip(&self) {
        lock(&self.want).skips += 1;
    }
    pub fn title(&self) -> String {
        lock(&self.title).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tone(f32, usize);
    impl Source for Tone {
        fn next(&mut self) -> Option<Frame> {
            self.1 = self.1.checked_sub(1)?;
            Some([self.0; 2])
        }
    }

    /// Дорожка звучит числом из имени файла; `bad` не открывается.
    fn jukebox(lists: [&[&str]; MOODS], length: usize) -> Jukebox {
        let lists = lists.map(|l| l.iter().map(PathBuf::from).collect());
        let open: Opener = Box::new(move |p| {
            let level = p.file_stem()?.to_str()?.parse().ok()?;
            Some(Box::new(Tone(level, length)))
        });
        Jukebox::new(lists, open)
    }

    fn after(j: &mut Jukebox, mood: Mood, seconds: f32) -> f32 {
        let mut out = Vec::new();
        j.fill(mood, &mut out, (seconds * RATE as f32) as usize);
        let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
        assert!(jump.fold(0.0, f32::max) < 0.01, "щелчок");
        out.last().unwrap()[0]
    }

    #[test]
    fn moods_fade_into_each_other_and_waves_change_tracks() {
        let mut j = jukebox([&["1"], &["2"], &["3", "4"], &["5"]], usize::MAX);
        let want = |mood, wave| Want {
            mood,
            wave,
            skips: 0,
        };
        assert_eq!(after(&mut j, Mood::Menu, 2.0), 1.0);
        j.turn(want(Mood::Battle, 1));
        let middle = after(&mut j, Mood::Battle, 0.6);
        assert!((1.5..2.5).contains(&middle), "{middle}");
        assert_eq!(after(&mut j, Mood::Battle, 1.0), 3.0);
        // Повтор той же волны дорожку не меняет, новая меняет.
        j.turn(want(Mood::Battle, 1));
        assert_eq!(after(&mut j, Mood::Battle, 0.1), 3.0);
        assert_eq!(after(&mut j, Mood::Calm, 2.0), 2.0);
        j.turn(want(Mood::Battle, 2));
        assert_eq!(after(&mut j, Mood::Battle, 2.0), 4.0);
    }

    #[test]
    fn track_end_and_broken_files_do_not_stop_the_music() {
        let mut j = jukebox([&["1", "bad", "1"], &["bad"], &[], &[]], 1000);
        assert_eq!(after(&mut j, Mood::Menu, 2.0), 1.0);
        assert_eq!(after(&mut j, Mood::Calm, 2.0), 0.0);
        assert_eq!(after(&mut j, Mood::Boss, 2.0), 0.0);
    }

    #[test]
    fn files_are_shared_by_name() {
        let files = ["01. Roller.mp3", "02. Meet.mp3", "03. Hang.mp3"].map(PathBuf::from);
        let mut cfg = SoundConfig {
            menu: vec!["meet".into()],
            forge: vec!["нет такой".into()],
            battle: vec!["hang".into(), "roller".into()],
            boss: Vec::new(),
            ..SoundConfig::default()
        };
        let [menu, forge, battle, boss] = share(&files, &cfg);
        assert_eq!(menu, files[1..2]);
        assert_eq!(forge, files);
        assert_eq!(battle, [files[2].clone(), files[0].clone()]);
        assert_eq!(boss, battle);
        cfg.boss = vec!["Roller".into()];
        assert_eq!(share(&files, &cfg)[3], files[..1]);
        assert_eq!(name(&files[0]), "Roller");
        assert_eq!(name(Path::new("204.mp3")), "204");
    }
}
