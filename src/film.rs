//! Вступительный ролик: кадры и звук вшиты в игру, готовит их `art/film/film.py`.

use crate::audio::RATE;
use crate::canvas::{blend_cell, density};
use crate::config::Pixels;
use crate::music::{self, Source};
use crate::scenes::{green, resample, Area};
use crate::screen::{Buffer, Cell, Rgb};
use crate::ui::MID;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

/// Число кадров, длина каждого (0: такой же, как прошлый), сами кадры jpeg.
static REEL: &[u8] = include_bytes!("../assets/film.bin");
static SOUND: &[u8] = include_bytes!("../assets/film.mp3");
/// Субтитры: первый кадр, кадр после последнего, текст.
static WORDS: &str = include_str!("../assets/film.txt");
const SIZE: (usize, usize) = (320, 240);
const FPS: f64 = 24.0;
/// Столько звук идёт от микшера до ушей.
const LATENCY: Duration = Duration::from_millis(80);
/// Клавиша, которой запустили игру, ролик не пропускает.
const DEAF: Duration = Duration::from_millis(300);
/// Сколько секунд висит подсказка о пропуске.
const HINT_SECONDS: f64 = 4.0;
const HINT: &str = " Любая клавиша: пропустить ";
const YELLOW: Rgb = (255, 226, 60);
const BLACK: Rgb = (0, 0, 0);

/// Звук ролика целиком.
pub type Tape = Arc<Vec<[f32; 2]>>;

/// Звуковая дорожка. Пустая, если не прочиталась: ролик идёт молча.
pub fn tape() -> Tape {
    let mut out = Vec::with_capacity(RATE as usize * 36);
    if let Some(mut source) = music::embedded(SOUND) {
        out.extend(std::iter::from_fn(|| source.next()));
    }
    Arc::new(out)
}

fn number(at: usize) -> usize {
    let four = REEL[at * 4..at * 4 + 4].try_into().expect("четыре байта");
    u32::from_le_bytes(four) as usize
}

/// Где в `REEL` лежит каждый кадр.
fn index() -> Vec<(usize, usize)> {
    let count = number(0);
    let (mut from, mut last) = ((count + 1) * 4, (0, 0));
    (1..=count)
        .map(|i| {
            let size = number(i);
            if size > 0 {
                last = (from, from + size);
                from += size;
            }
            last
        })
        .collect()
}

/// Кадр точками по четыре байта, как их ждёт `resample`.
fn decode((from, to): (usize, usize)) -> Option<Vec<u8>> {
    let mut decoder = JpegDecoder::new(ZCursor::new(&REEL[from..to]));
    let rgb = decoder.decode().ok()?;
    let fits = decoder.dimensions() == Some(SIZE) && rgb.len() == SIZE.0 * SIZE.1 * 3;
    fits.then(|| {
        let spots = rgb.as_chunks::<3>().0.iter();
        spots.flat_map(|&[r, g, b]| [r, g, b, 0]).collect()
    })
}

/// Субтитр этого кадра.
fn words(frame: usize) -> Option<&'static str> {
    WORDS.lines().find_map(|line| {
        let mut parts = line.splitn(3, ' ');
        let from: usize = parts.next()?.parse().ok()?;
        let to: usize = parts.next()?.parse().ok()?;
        (from..to).contains(&frame).then(|| parts.next())?
    })
}

/// Что сейчас лежит в `cells`: кадр, окно и вид пикселей.
type Key = ((usize, usize), (usize, usize), Pixels, bool);

pub struct Film {
    start: Instant,
    delay: Duration,
    index: Vec<(usize, usize)>,
    key: Option<Key>,
    /// Готовые клетки картинки и её место в окне.
    cells: Vec<Cell>,
    area: Area,
}

impl Film {
    /// `voiced`: есть звук, картинка ждёт, пока он дойдёт до ушей.
    pub fn new(voiced: bool) -> Film {
        Film {
            start: Instant::now(),
            delay: if voiced { LATENCY } else { Duration::ZERO },
            index: index(),
            key: None,
            cells: Vec::new(),
            area: screen((0, 0)),
        }
    }

    pub fn age(&self) -> Duration {
        self.start.elapsed()
    }
    pub fn over(&self) -> bool {
        self.frame(self.age()) >= self.index.len()
    }
    /// Можно ли уже пропустить.
    pub fn listens(&self) -> bool {
        self.age() > DEAF
    }
    fn frame(&self, age: Duration) -> usize {
        (age.saturating_sub(self.delay).as_secs_f64() * FPS) as usize
    }

    pub fn draw(&mut self, pixels: Pixels, mono: bool, b: &mut Buffer) {
        self.draw_at(self.age(), pixels, mono, b);
    }

    /// Кадр для этого мига. Опоздавшие кадры пропускаются, звук не ждёт.
    pub fn draw_at(&mut self, age: Duration, pixels: Pixels, mono: bool, b: &mut Buffer) {
        b.clear();
        let Some(last) = self.index.len().checked_sub(1) else {
            return;
        };
        let frame = self.frame(age).min(last);
        let key = (self.index[frame], (b.w, b.h), pixels, mono);
        if self.key != Some(key) {
            self.key = Some(key);
            self.area = screen((b.w, b.h));
            self.cells = self.render(frame, pixels, mono).unwrap_or_default();
        }
        let at = self.area;
        for (i, cell) in self.cells.iter().enumerate() {
            b.put(at.x + i % at.w, at.y + i / at.w, *cell);
        }
        let wide = b.w as i64;
        let middle = |text: &str| (wide - text.chars().count() as i64) / 2;
        if let Some(text) = words(frame) {
            let text = format!(" {text} ");
            let y = at.y + at.h - (at.h / 9).max(2).min(at.h);
            b.print(middle(&text), y as i64, &text, YELLOW, BLACK);
        }
        if age.as_secs_f64() < HINT_SECONDS {
            b.print(middle(HINT), b.h as i64 - 1, HINT, MID, BLACK);
        }
    }

    fn render(&self, frame: usize, pixels: Pixels, mono: bool) -> Option<Vec<Cell>> {
        let at = self.area;
        if at.w == 0 || at.h == 0 {
            return None;
        }
        let source = decode(self.index[frame])?;
        let (kw, kh) = density(pixels);
        let whole = Area {
            x: 0,
            y: 0,
            w: SIZE.0,
            h: SIZE.1,
        };
        let face = resample(&source, SIZE.0, whole, at.w * kw, at.h * kh);
        let cell = |i: usize| {
            let (x, y) = (i % at.w * kw, i / at.w * kh);
            let mut px = [BLACK; 8];
            for (k, slot) in px[..kw * kh].iter_mut().enumerate() {
                let color = face.px[(y + k / kw) * face.w + x + k % kw].0;
                *slot = if mono { green(color) } else { color };
            }
            let cell = blend_cell(&px[..kw * kh], pixels);
            // Мелкая рябь цвета не видна, а терминалу её выводить.
            let calm = |c: Rgb| (c.0 & !3, c.1 & !3, c.2 & !3);
            Cell {
                ch: cell.ch,
                fg: calm(cell.fg),
                bg: calm(cell.bg),
            }
        };
        Some((0..at.w * at.h).map(cell).collect())
    }
}

/// Место экрана 4:3 посреди окна. Клетка вдвое выше своей ширины.
fn screen((w, h): (usize, usize)) -> Area {
    let wide = (h * 8 / 3).min(w);
    let tall = (wide * 3 / 8).min(h);
    Area {
        x: (w - wide) / 2,
        y: (h - tall) / 2,
        w: wide,
        h: tall,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen;

    #[test]
    fn every_frame_opens_and_the_sound_is_as_long() {
        let all = index();
        assert_eq!(all.last().unwrap().1, REEL.len());
        let mut once = all.clone();
        once.dedup();
        assert!(once.iter().all(|&at| decode(at).is_some()));
        let (film, tape) = (all.len() as f64 / FPS, tape());
        let sound = tape.len() as f64 / RATE as f64;
        assert!((film - sound).abs() < 0.2, "{film} {sound}");
        assert!(tape.iter().any(|s| s[0].abs() > 0.3));
    }

    #[test]
    fn subtitles_are_within_the_film_and_fit_the_smallest_window() {
        assert!(WORDS.lines().count() > 5);
        for line in WORDS.lines() {
            let from: usize = line.split(' ').next().unwrap().parse().unwrap();
            let text = words(from).unwrap();
            assert!(line.ends_with(text) && text.chars().count() < 60);
            assert!(from < index().len());
        }
        assert_eq!(words(0), None);
    }

    #[test]
    fn fits_any_window_and_stands_still_between_frames() {
        let mut film = Film::new(false);
        let at = Duration::from_secs_f64(8.5);
        for (w, h) in [(0, 0), (1, 1), (7, 40), (100, 30), (150, 45), (300, 20)] {
            for pixels in [Pixels::Octant, Pixels::Quadrant, Pixels::Half] {
                film.draw_at(at, pixels, false, &mut Buffer::new(w, h));
            }
        }
        let (mut out, mut b) = (Screen::new(), Buffer::new(150, 45));
        film.draw_at(at, Pixels::Octant, false, &mut b);
        let text: String = b.rows().collect();
        assert!(text.contains("проснись!") && !text.contains("пропустить"));
        out.diff(&b).unwrap();
        film.draw_at(at + Duration::from_millis(1), Pixels::Octant, false, &mut b);
        assert!(out.diff(&b).unwrap().is_empty());
        film.draw_at(Duration::from_secs(1), Pixels::Octant, true, &mut b);
        assert!(b.rows().any(|r| r.contains(HINT)));
        // После конца остаётся последний кадр.
        film.draw_at(Duration::from_secs(99), Pixels::Octant, false, &mut b);
    }
}
