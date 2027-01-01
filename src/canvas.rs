use crate::config::Pixels;
use crate::screen::{Buffer, Cell, Rgb};

/// Пиксельная картинка, которую потом укладывают в клетки терминала.
#[derive(Default)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    px: Vec<Rgb>,
}

pub fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let f = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * k).round() as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// Меняет яркость; больше 1 тоже можно.
pub fn scale(c: Rgb, k: f64) -> Rgb {
    let f = |v: u8| (v as f64 * k).clamp(0.0, 255.0) as u8;
    (f(c.0), f(c.1), f(c.2))
}

/// Сложение света.
pub fn glow(a: Rgb, b: Rgb, k: f64) -> Rgb {
    let b = scale(b, k);
    (
        a.0.saturating_add(b.0),
        a.1.saturating_add(b.1),
        a.2.saturating_add(b.2),
    )
}

/// Пикселей в клетке по ширине и высоте.
pub fn density(mode: Pixels) -> (usize, usize) {
    match mode {
        Pixels::Octant => (2, 4),
        Pixels::Quadrant => (2, 2),
        Pixels::Half | Pixels::Auto => (1, 2),
    }
}

impl Canvas {
    pub fn reset(&mut self, w: usize, h: usize, color: Rgb) {
        (self.w, self.h) = (w, h);
        self.px.clear();
        self.px.resize(w * h, color);
    }
    pub fn copy(&mut self, other: &Canvas) {
        (self.w, self.h) = (other.w, other.h);
        self.px.clone_from(&other.px);
    }
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        self.px[y * self.w + x]
    }
    /// Меняет пиксель через функцию; всё, что за краем, отбрасывается.
    pub fn edit(&mut self, x: i64, y: i64, f: impl FnOnce(Rgb) -> Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let p = &mut self.px[y as usize * self.w + x as usize];
            *p = f(*p);
        }
    }
    pub fn set(&mut self, x: i64, y: i64, color: Rgb) {
        self.edit(x, y, |_| color);
    }

    /// Приводит всё к палитре; `mono`: к оттенкам зелёного люминофора.
    pub fn quantize(&mut self, mono: bool) {
        let table = lookup(mono);
        for p in &mut self.px {
            let (r, g, b) = (p.0 as usize >> 3, p.1 as usize >> 3, p.2 as usize >> 3);
            *p = table[r << 10 | g << 5 | b];
        }
    }

    /// Укладывает картинку в клетки: в каждой не больше двух цветов.
    pub fn compose(&self, mode: Pixels, out: &mut Buffer) {
        let (kw, kh) = density(mode);
        let n = kw * kh;
        for y in 0..out.h {
            for x in 0..out.w {
                let mut px = [(0, 0, 0); 8];
                for (row, slot) in px[..n].chunks_mut(kw).enumerate() {
                    let at = (y * kh + row) * self.w + x * kw;
                    slot.copy_from_slice(&self.px[at..at + kw]);
                }
                let (bits, on, off) = split(&px[..n]);
                let ch = glyph(bits, mode);
                out.put(
                    x,
                    y,
                    Cell {
                        ch,
                        fg: on,
                        bg: off,
                    },
                );
            }
        }
    }
}

fn glyph(bits: u8, mode: Pixels) -> char {
    match mode {
        Pixels::Octant => octant(bits),
        Pixels::Quadrant => QUADRANTS[bits as usize],
        _ => [' ', '▀', '▄', '█'][bits as usize],
    }
}

/// Клетка портрета: пиксели делятся на две группы, у каждой средний цвет.
pub fn blend_cell(px: &[Rgb], mode: Pixels) -> Cell {
    let mean = |bits: u8| {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for (_, p) in px.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1) {
            for (slot, v) in sum.iter_mut().zip([p.0, p.1, p.2]) {
                *slot += v as u32;
            }
            n += 1;
        }
        let f = |v: u32| (v / n.max(1)) as u8;
        (f(sum[0]), f(sum[1]), f(sum[2]))
    };
    let all = ((1u16 << px.len()) - 1) as u8;
    let farthest = |from: Rgb| {
        let far = px.iter().max_by_key(|p| distance(**p, from));
        *far.unwrap_or(&from)
    };
    let a = farthest(mean(all));
    let (mut a, mut b) = (a, farthest(a));
    let mut bits = 0;
    for _ in 0..2 {
        bits = (px.iter().enumerate())
            .filter(|(_, p)| distance(**p, a) < distance(**p, b))
            .fold(0u8, |bits, (i, _)| bits | 1 << i);
        if bits == 0 || bits == all {
            break;
        }
        (a, b) = (mean(bits), mean(all & !bits));
    }
    if bits == 0 || bits == all {
        let color = mean(all);
        return Cell {
            ch: ' ',
            fg: color,
            bg: color,
        };
    }
    // Фоном больший цвет, как и в остальной картинке.
    if bits.count_ones() as usize * 2 > px.len() {
        bits = all & !bits;
        (a, b) = (b, a);
    }
    Cell {
        ch: glyph(bits, mode),
        fg: a,
        bg: b,
    }
}

fn distance(a: Rgb, b: Rgb) -> i32 {
    let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
    2 * d(a.0, b.0) + 4 * d(a.1, b.1) + d(a.2, b.2)
}

/// Делит пиксели клетки на два цвета: маска первого, первый, второй.
/// Цвета берутся как есть, без смешивания, иначе края мылятся.
fn split(px: &[Rgb]) -> (u8, Rgb, Rgb) {
    // Разные цвета клетки, сколько раз встретились и в каких пикселях.
    let mut seen = [((0, 0, 0), 0i32, 0u8); 8];
    let mut n = 0;
    for (i, &p) in px.iter().enumerate() {
        let known = seen[..n].iter().position(|s| s.0 == p).unwrap_or(n);
        if known == n {
            seen[n] = (p, 0, 0);
            n += 1;
        }
        seen[known].1 += 1;
        seen[known].2 |= 1 << i;
    }
    let seen = &seen[..n];
    let most = seen.iter().max_by_key(|s| s.1).map_or(px[0], |s| s.0);
    if n == 1 {
        return (0, most, most);
    }
    // Второй цвет: частый и заметно другой.
    let other = seen.iter().max_by_key(|s| s.1 * distance(s.0, most));
    let other = other.map_or(most, |s| s.0);
    let mut bits = 0u8;
    for &(p, _, mask) in seen {
        if distance(p, other) < distance(p, most) {
            bits |= mask;
        }
    }
    // Фоном делаем больший цвет: по краям клетки не просвечивают щели.
    if bits.count_ones() as usize * 2 > px.len() {
        let all = (1u16 << px.len()) - 1;
        return (!bits & all as u8, most, other);
    }
    (bits, other, most)
}

/// Краски сцены. Всё нарисованное приводится к ним, поэтому полутонов и мыла нет.
const PALETTE: [Rgb; 76] = [
    // Зарево.
    (10, 10, 22),
    (22, 18, 32),
    (36, 24, 36),
    (54, 30, 34),
    (78, 40, 34),
    (108, 56, 36),
    (140, 76, 42),
    // Небо и горы.
    (4, 5, 12),
    (14, 16, 28),
    (24, 27, 42),
    (38, 41, 60),
    (58, 62, 86),
    // Сталь.
    (8, 10, 16),
    (34, 40, 52),
    (62, 70, 86),
    (100, 110, 126),
    (142, 152, 166),
    (204, 212, 220),
    (240, 246, 250),
    // Реголит.
    (28, 26, 30),
    (50, 47, 50),
    (76, 72, 72),
    (106, 101, 97),
    (138, 132, 124),
    (172, 165, 152),
    (220, 214, 200),
    // Ржавчина.
    (36, 20, 18),
    (74, 46, 38),
    (116, 76, 58),
    (156, 112, 86),
    (208, 168, 132),
    // Латунь.
    (52, 32, 18),
    (108, 68, 30),
    (164, 112, 48),
    (212, 162, 80),
    (250, 218, 140),
    // Огонь.
    (110, 24, 14),
    (170, 40, 24),
    (232, 62, 48),
    (226, 84, 24),
    (255, 134, 40),
    (255, 178, 62),
    (255, 220, 120),
    (255, 248, 205),
    // Форсаж и вода.
    (20, 32, 66),
    (30, 60, 112),
    (48, 100, 168),
    (64, 124, 190),
    (44, 28, 120),
    (60, 100, 240),
    (120, 200, 255),
    (228, 252, 255),
    // Стекло.
    (30, 84, 104),
    (54, 152, 184),
    (112, 224, 240),
    // Суша.
    (44, 58, 40),
    (74, 96, 58),
    (110, 134, 84),
    // Дюзы маневровых.
    (96, 118, 160),
    (170, 195, 230),
    // Когитатор.
    (3, 14, 7),
    (6, 22, 11),
    (14, 46, 22),
    (34, 104, 50),
    (62, 180, 86),
    (150, 255, 164),
    // Полосы и огни.
    (226, 178, 58),
    (90, 255, 150),
    (56, 54, 62),
    // Варп, см. `render::rift`.
    (255, 232, 255),
    (255, 142, 220),
    (226, 58, 184),
    (154, 62, 226),
    (94, 34, 166),
    (54, 18, 100),
    (28, 8, 54),
];

const PHOSPHOR: [Rgb; 7] = [
    (3, 14, 7),
    (8, 30, 15),
    (18, 58, 28),
    (34, 104, 50),
    (62, 180, 86),
    (108, 226, 128),
    (190, 255, 196),
];

/// Ближайшая краска для каждого цвета, огрублённого до 5 бит на канал.
fn lookup(mono: bool) -> &'static [Rgb] {
    use std::sync::OnceLock;
    static TABLES: [OnceLock<Vec<Rgb>>; 2] = [OnceLock::new(), OnceLock::new()];
    TABLES[mono as usize].get_or_init(|| {
        (0..1usize << 15)
            .map(|i| {
                let f = |shift: usize| {
                    let v = (i >> shift & 31) as u8;
                    v << 3 | v >> 2
                };
                let c = (f(10), f(5), f(0));
                if mono {
                    let light = 0.35 * c.0 as f64 + 0.5 * c.1 as f64 + 0.15 * c.2 as f64;
                    return PHOSPHOR[((light / 255.0).powf(0.6) * 6.99) as usize];
                }
                let near = PALETTE.iter().min_by_key(|&&p| distance(p, c));
                *near.unwrap_or(&c)
            })
            .collect()
    })
}

/// Бит 0: левый верхний, дальше слева направо и сверху вниз.
const QUADRANTS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

/// Знак Unicode 16 «BLOCK OCTANT» с таким же порядком битов.
/// Рисунки, которые в Unicode уже были, в новый ряд не вошли и стоят отдельно.
pub fn octant(bits: u8) -> char {
    static TABLE: std::sync::OnceLock<[char; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = ['\0'; 256];
        for (q, &ch) in QUADRANTS.iter().enumerate() {
            let part = |bit: usize, mask: usize| if q >> bit & 1 == 1 { mask } else { 0 };
            table[part(0, 0x05) | part(1, 0x0a) | part(2, 0x50) | part(3, 0xa0)] = ch;
        }
        for (mask, ch) in [
            (0x01, '\u{1cea8}'),
            (0x02, '\u{1ceab}'),
            (0x80, '\u{1cea0}'),
            (0x40, '\u{1cea3}'),
            (0x03, '\u{1fb82}'),
            (0xc0, '\u{2582}'),
            (0xfc, '\u{2586}'),
            (0x3f, '\u{1fb85}'),
            (0x14, '\u{1fbe6}'),
            (0x28, '\u{1fbe7}'),
        ] {
            table[mask] = ch;
        }
        for (code, ch) in (0x1cd00..).zip(table.iter_mut().filter(|c| **c == '\0')) {
            *ch = char::from_u32(code).unwrap_or(' ');
        }
        table
    })[bits as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Фиолетовый нужен только варпу: остальной картинке он достаться не должен.
    #[test]
    fn warp_paints_steal_nothing() {
        let (old, warp) = PALETTE.split_at(PALETTE.len() - 7);
        assert_eq!(warp[0], (255, 232, 255));
        let mut c = Canvas::default();
        c.reset(PALETTE.len(), 1, (0, 0, 0));
        c.px.copy_from_slice(&PALETTE);
        c.quantize(false);
        assert!(c.px[..old.len()].iter().all(|p| !warp.contains(p)));
        assert_eq!(&c.px[old.len()..], warp);
    }

    #[test]
    fn octants_match_unicode() {
        // BLOCK OCTANT-3, -23, -123, -4 и последний -2345678.
        for (bits, code) in [
            (0x04, 0x1cd00),
            (0x06, 0x1cd01),
            (0x07, 0x1cd02),
            (0x08, 0x1cd03),
            (0xfe, 0x1cde5),
        ] {
            assert_eq!(octant(bits) as u32, code);
        }
        assert_eq!(octant(0x0f), '▀');
        let unique: std::collections::HashSet<_> = (0..=255).map(octant).collect();
        assert_eq!(unique.len(), 256);
    }

    #[test]
    fn cells_keep_shape_and_colors() {
        let (red, blue) = ((255, 0, 0), (0, 0, 255));
        let mut c = Canvas::default();
        c.reset(2, 4, blue);
        c.set(0, 0, red);
        c.set(5, -1, red);
        let mut b = Buffer::new(1, 1);
        c.compose(Pixels::Octant, &mut b);
        let cell = b.get(0, 0);
        let expected = [('\u{1cea8}', red, blue), (octant(0xfe), blue, red)];
        assert!(expected.contains(&(cell.ch, cell.fg, cell.bg)), "{cell:?}");
        c.reset(2, 4, blue);
        c.compose(Pixels::Octant, &mut b);
        assert_eq!((b.get(0, 0).ch, b.get(0, 0).bg), (' ', blue));
    }
}
