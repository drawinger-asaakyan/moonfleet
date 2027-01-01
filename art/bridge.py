"""Собирает ../assets/bridge.bin: мостик, пейзаж за окнами, ходьба героя и экипаж.

Запуск: python art/bridge.py [папка для просмотра]. Нужны Pillow и numpy. Картинки из ChatGPT, промты в prompts.md.

Генератор рисует «пиксели» по 3-5 точек и не совсем ровно, поэтому обычное уменьшение даёт мыло.
Здесь сетка подгоняется к границам цветов, и каждая клетка берёт самый частый цвет палитры из своих точек.
На точку 4 байта: цвет и признак. 0: пусто (стекло, фон), 1: обычная точка,
2-127: ровно светится (экраны, реактор, глаза), 128-255: дрожит, как огонь (лампы, свечи).
"""
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).parent
# Размеры должны совпадать с src/deck/art.rs.
ROOM = (724, 241)
MOON = (543, 104)
SEAM = 40
HERO, HERO_STEP = (36, 46), 5.2
CREW, CREW_STEP = (64, 64), 5.05


def load(name):
    return np.asarray(Image.open(HERE / "src" / f"{name}.png").convert("RGB")).astype(int)


def magenta(a):
    """Фон-ключ вместе с размытой каймой."""
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    return (r > 120) & (b > 120) & (np.minimum(r, b) - g > 90) & (abs(r - b) < 70)


def reduce(a, colors):
    """Номера красок и сама палитра; ключ получает номер -1."""
    key = magenta(a)
    solid = a[~key].astype(np.uint8)
    img = Image.fromarray(solid.reshape(1, -1, 3))
    small = img.quantize(colors, Image.Quantize.MEDIANCUT, kmeans=3, dither=Image.Dither.NONE)
    palette = np.array(small.getpalette()[: colors * 3]).reshape(-1, 3)
    index = np.full(key.shape, -1)
    index[~key] = np.asarray(small).reshape(-1)
    return index, palette


def cuts(power, step, n, start):
    """Линии сетки: `n` клеток от `start`, каждая проходит по самой заметной границе рядом с собой."""
    near = max(1, round(step * 0.25))
    steps = range(round(step) - near, round(step) + near + 1)
    size = len(power)
    best = {start + d: (0.0, None) for d in range(-near, near + 1)}
    trail = [best]
    for i in range(1, n + 1):
        after = {}
        for at, (sum_, _) in best.items():
            for d in steps:
                to = at + d
                # Сетка не уплывает от ровной дальше, чем на клетку.
                if abs(to - start - i * step) > step:
                    continue
                edge = power[to] if 0 <= to < size else 0.0
                score = sum_ + edge - 0.12 * (d - step) ** 2
                if to not in after or score > after[to][0]:
                    after[to] = (score, at)
        best = after
        trail.append(best)
    at = max(best, key=lambda k: best[k][0])
    line = [at]
    for level in reversed(trail[1:]):
        at = level[at][1]
        line.append(at)
    return np.array(line[::-1])


def edges(a, axis):
    """Сила границ перед каждой строкой или столбцом, среднее около единицы."""
    d = np.minimum(np.abs(np.diff(a, axis=axis)).sum(2), 240).mean(1 - axis)
    d = d - np.convolve(d, np.ones(9) / 9, "same")
    d = np.concatenate([[0.0], d])
    return d / (d.std() + 1e-6)


def grid(a, index, palette, left, top, step, size):
    """Самый частый цвет в каждой клетке сетки. Края клетки смазаны и весят меньше."""
    (w, h), (rows, cols) = size, index.shape
    xs, ys = cuts(edges(a, 1), step, w, left), cuts(edges(a, 0), step, h, top)

    def place(line, full):
        at = np.searchsorted(line, np.arange(full), "right") - 1
        inside = (at >= 0) & (at < len(line) - 1)
        cell = at.clip(0, len(line) - 2)
        gap = np.minimum(np.arange(full) - line[cell], line[cell + 1] - 1 - np.arange(full))
        return cell, np.where(inside, np.where((gap == 0) & (step > 3.5), 0.3, 1.0), 0.0)

    (cx, wx), (cy, wy) = place(xs, cols), place(ys, rows)
    kinds = len(palette) + 1
    slot = (cy[:, None] * w + cx[None, :]) * kinds + index + 1
    votes = np.bincount(slot.ravel(), (wy[:, None] * wx[None, :]).ravel(), w * h * kinds)
    votes = votes.reshape(h, w, kinds)
    best = votes.argmax(-1)
    out = np.zeros((h, w, 4), np.uint8)
    solid = (best > 0) & (votes.sum(-1) > 0)
    out[solid, :3] = palette[best[solid] - 1]
    out[solid, 3] = 1
    # Тёмный контур у самого края подкрашен ключом: возвращаем ему настоящий цвет.
    empty = np.pad(~solid, 1, constant_values=False)
    beside = empty[:-2, 1:-1] | empty[2:, 1:-1] | empty[1:-1, :-2] | empty[1:-1, 2:]
    c = out[..., :3].astype(int)
    stained = np.minimum(c[..., 0], c[..., 2]) > c[..., 1] + 8
    rim = solid & beside & stained & (c.max(-1) < 130)
    out[rim, :3] = palette[palette.sum(1).argmin()]
    return out


# Где в комнате огонь: лампы и свечи. Левый верхний и правый нижний угол.
FLAMES = [
    (8, 24, 31, 56), (185, 24, 208, 62), (485, 24, 508, 62), (634, 24, 657, 56),
    (564, 26, 590, 52), (548, 104, 560, 126), (558, 112, 573, 140), (609, 76, 632, 97),
]


def shine(px, flames=()):
    """Признак свечения по цвету: холодное по оттенку, огонь только в своих местах."""
    c = px[..., :3].astype(int)
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    solid = px[..., 3] > 0
    cool = solid & (np.maximum(g, b) > 130) & (np.maximum(g, b) - r > 60) & (g > 90)
    power = (np.maximum(g, b) - 130).clip(0, 125)
    px[..., 3] = np.where(cool, 2 + power, px[..., 3])
    for x0, y0, x1, y1 in flames:
        part, at = c[y0:y1, x0:x1], px[y0:y1, x0:x1]
        fire = (part[..., 0] > 200) & (part[..., 1] > 150)
        at[..., 3] = np.where(fire & (at[..., 3] > 0), 128 + (part.sum(-1) - 350).clip(0, 381) // 3, at[..., 3])


def loop(px, n=SEAM):
    """Правый край переходит в левый: рассыпью точек, без мутных смешений."""
    out = px[:, n:].copy()
    bayer = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16
    h = px.shape[0]
    share = np.linspace(0, 1, n)[None, :]
    take = share > np.tile(bayer, (h // 4 + 1, n // 4 + 1))[:h, :n]
    out[:, -n:][take] = px[:, :n][take]
    return out


def bounds(mask):
    ys, xs = np.flatnonzero(mask.any(1)), np.flatnonzero(mask.any(0))
    return xs[0], ys[0], xs[-1] + 1, ys[-1] + 1


def sprite(a, step, size, feet=None, closed=None):
    """Фигура из куска листа: середина по ширине, ноги на общей линии `feet`."""
    a = np.pad(a, ((PAD, PAD), (PAD, PAD), (0, 0)), constant_values=0)
    a[:PAD], a[-PAD:], a[:, :PAD], a[:, -PAD:] = KEY, KEY, KEY, KEY
    index, palette = reduce(a, 28)
    left, _, right, bottom = bounds(index >= 0)
    low = bottom if feet is None else feet + PAD
    middle = (left + right) / 2 if feet is None else a.shape[1] / 2
    start = (round(middle - size[0] * step / 2), round(low - size[1] * step))
    out = grid(a, index, palette, *start, step, size)
    if closed is None:
        return out
    # Второй кадр по той же сетке и теми же красками: меняются только глаза.
    other = np.full_like(a, KEY)
    other[PAD:-PAD, PAD:-PAD] = closed
    gap = ((other[:, :, None, :] - palette[None, None]) ** 2).sum(-1)
    second = np.where(index >= 0, gap.argmin(-1), -1)
    blink = grid(a, second, palette, *start, step, size)
    moved = np.abs(blink[..., :3].astype(int) - out[..., :3]).sum(-1) > 110
    moved &= (out[..., 3] > 0) & (blink[..., 3] > 0)
    # Одинокие отличия у краёв: шум генератора, а не веки.
    near = np.pad(moved, 1).astype(int)
    crowd = sum(near[1 + y : near.shape[0] - 1 + y, 1 + x : near.shape[1] - 1 + x] for y in (-1, 0, 1) for x in (-1, 0, 1))
    moved &= crowd >= 3
    both = out.copy()
    both[moved] = blink[moved]
    return out, both


PAD = 80
KEY = (255, 0, 255)


def room():
    a = load("bridge")
    out = grid(a, *reduce(a, 96), 0, 0, 3, ROOM)
    shine(out, FLAMES)
    return out


def moon():
    a = load("moon")
    out = grid(a, *reduce(a, 32), 0, 724 - MOON[1] * 4, 4, MOON)
    out = loop(out)
    lit = (out[..., 0] > 190) & (out[..., 1] > 110)
    out[..., 3] = np.where(lit & (out[..., 3] > 0), 200, out[..., 3])
    return out


def hero():
    a = load("hero")
    frames = []
    for row, feet in enumerate((290, 612, 962)):
        for col in range(6):
            part = a[row * 341 : row * 341 + 341, col * 256 : col * 256 + 256]
            frames.append(sprite(part, HERO_STEP, HERO, feet - row * 341))
            shine(frames[-1])
    return frames


def person(job):
    """Один из экипажа: глаза открыты и закрыты."""
    row, col = job
    # Линии между рядами: фигуры стоят не ровно по четвертям.
    rows = (0, 313, 652, 930, 1254)
    cut = np.s_[rows[row] : rows[row + 1], round(col * 313.5) : round(col * 313.5 + 313.5)]
    frames = sprite(load("crew")[cut], CREW_STEP, CREW, closed=load("crew-blink")[cut])
    for f in frames:
        shine(f)
    return frames


def preview(folder, parts):
    back = np.array((96, 110, 130))
    for name, frames, cols in parts:
        h, w = frames[0].shape[:2]
        rows = -(-len(frames) // cols)
        sheet = Image.new("RGB", (w * cols, h * rows))
        for i, f in enumerate(frames):
            rgb = np.where(f[..., 3:] > 0, f[..., :3], back).astype(np.uint8)
            sheet.paste(Image.fromarray(rgb), (i % cols * w, i // cols * h))
        k = 2 if w > 300 else 4
        sheet.resize((sheet.width * k, sheet.height * k), Image.Resampling.NEAREST).save(Path(folder) / f"{name}.png")


def main():
    with ProcessPoolExecutor(6) as pool:
        room_, moon_, hero_ = pool.submit(room), pool.submit(moon), pool.submit(hero)
        pairs = list(pool.map(person, [(row, col) for row in range(4) for col in range(4)]))
        crew = [f for pair in pairs for f in pair]
        parts = [("room", [room_.result()], 1), ("moon", [moon_.result()], 1), ("hero", hero_.result(), 6), ("crew", crew, 8)]
    if len(sys.argv) > 1:
        preview(sys.argv[1], parts)
    data = b"".join(f.tobytes() for _, frames, _ in parts for f in frames)
    (HERE.parent / "assets" / "bridge.bin").write_bytes(data)


if __name__ == "__main__":
    main()
