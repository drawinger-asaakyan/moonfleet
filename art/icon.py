"""Иконка moonfleet.exe: голова героя с мостика, из assets/bridge.bin в assets/icon.ico.

Запуск: python art/icon.py [файл для просмотра.png]. Потом пересобрать игру.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ASSETS = Path(__file__).resolve().parent.parent / "assets"
# Раскладка bridge.bin, как в src/deck/draw.rs: комната, луна, кадры героя.
SKIP = (724 * 241 + 503 * 104) * 4
W, H = 36, 46
FRAME = 8  # лицом к зрителю, стоит ровно
SIDE = 32  # родной размер иконки в пикселях рисунка


def head():
    data = np.frombuffer((ASSETS / "bridge.bin").read_bytes(), np.uint8)
    size = W * H * 4
    a = data[SKIP + FRAME * size :][:size].reshape(H, W, 4).copy()
    a[..., 3] = np.where(a[..., 3] > 0, 255, 0)
    rows = np.flatnonzero(a[..., 3].any(1))
    a = a[rows[0] : rows[0] + SIDE - 4]
    # Слева торчит труба ранца: левая половина головы берётся зеркалом правой.
    # Антенна (первые шесть строк) остаётся как есть.
    mid = W // 2
    a[6:, :mid] = a[6:, mid:][:, ::-1]
    # Вместо плеч снизу контур подбородка.
    ink = a[..., :3].sum(2).astype(int)
    chin = (a[-2, :, 3] > 0) & (ink[-2] > 200)
    a[-1] = 0
    a[-1, chin] = (20, 10, 16, 255)
    return a


def scaled(art, size):
    """Кратные размеры без сглаживания, остальные усреднением крупной копии."""
    if size % SIDE == 0:
        return art.resize((size, size), Image.NEAREST)
    big = art.resize((SIDE * 24, SIDE * 24), Image.NEAREST)
    return big.resize((size, size), Image.BOX)


def main():
    a = head()
    art = Image.new("RGBA", (SIDE, SIDE))
    art.paste(Image.fromarray(a), ((SIDE - W) // 2, 2))
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [scaled(art, s) for s in sizes]
    images[-1].save(ASSETS / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
    if len(sys.argv) > 1:
        sheet = Image.new("RGBA", (sum(sizes) + 10 * len(sizes), 270), (70, 76, 84, 255))
        x = 5
        for im in images:
            sheet.alpha_composite(im, (x, 5))
            x += im.width + 10
        sheet.save(sys.argv[1])


main()
