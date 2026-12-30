"""Собирает ../assets/portraits.bin из картинок art/src/<кто>-<облик>.png, по четыре облика на каждого.

Запуск: python art/faces.py [папка с картинками] [куда писать]. Нужен Pillow.
На каждую точку портрета 4 байта: цвет и сила свечения.
"""
import sys
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 264, 312
HERE = Path(__file__).parent
WHO, LOOKS = ("magos", "iris", "skull", "heretek"), 4  # порядок как в src/story.rs
# Для каждого облика: центр кадра по ширине, верх и высота кадра, затем светящиеся места (x, y, радиус).
# Всё в долях от размеров картинки, радиус в долях ширины.
FRAMES = {
    "magos-1": ((0.53, 0.02, 0.76), [(0.538, 0.301, 0.035), (0.65, 0.326, 0.035)]),
    "iris-1": ((0.44, 0.0, 0.72), [(0.506, 0.306, 0.055)]),
    "skull-1": ((0.5, 0.0, 0.95), [(0.516, 0.423, 0.065), (0.666, 0.432, 0.05), (0.48, 0.065, 0.055), (0.47, 0.658, 0.05)]),
    "heretek-1": ((0.48, 0.0, 0.76), [(0.393, 0.36, 0.06), (0.566, 0.32, 0.035), (0.37, 0.61, 0.05), (0.47, 0.65, 0.055), (0.73, 0.69, 0.05)]),
    "magos-2": ((0.48, 0.0, 0.8), []),
    "magos-4": ((0.5, 0.0, 0.8), [(0.501, 0.271, 0.055), (0.442, 0.336, 0.03), (0.584, 0.336, 0.03), (0.51, 0.807, 0.02)]),
    "iris-2": ((0.5, 0.0, 0.78), [(0.421, 0.296, 0.045)]),
    "iris-3": ((0.5, 0.0, 0.76), [(0.575, 0.253, 0.05)]),
    "iris-4": ((0.5, 0.0, 0.8), [(0.458, 0.37, 0.045), (0.715, 0.726, 0.04)]),
    "skull-4": ((0.5, 0.0, 1.0), [(0.497, 0.336, 0.045)]),
    "magos-3": ((0.5, 0.0, 0.78), [(0.4, 0.25, 0.035), (0.51, 0.222, 0.04)]),
    "skull-2": ((0.5, 0.0, 1.0), [(0.411, 0.42, 0.08), (0.65, 0.4, 0.07)]),
    "skull-3": ((0.5, 0.0, 1.0), [(0.446, 0.428, 0.06), (0.685, 0.46, 0.05)]),
    "heretek-2": ((0.5, 0.0, 0.8), [(0.414, 0.304, 0.03), (0.566, 0.27, 0.03), (0.605, 0.37, 0.06)]),
    "heretek-3": ((0.5, 0.0, 0.78), [(0.425, 0.36, 0.03), (0.566, 0.36, 0.03), (0.5, 0.505, 0.08)]),
    "heretek-4": ((0.5, 0.0, 0.95), [(0.45, 0.227, 0.035), (0.573, 0.209, 0.045), (0.513, 0.8, 0.13)]),
}


def portrait(path, frame, spots):
    art = Image.open(path).convert("RGBA")
    # Прозрачный фон заменяем тёмным.
    art = Image.alpha_composite(Image.new("RGBA", art.size, (16, 20, 28, 255)), art).convert("RGB")
    light = Image.new("L", art.size)
    for x, y, r in spots:
        cx, cy, r = x * art.width, y * art.height, r * art.width
        ImageDraw.Draw(light).ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
    if spots:
        light = light.filter(ImageFilter.GaussianBlur(min(r for *_, r in spots) * art.width / 3))
    # Мерцают только яркие насыщенные точки, кожа вокруг не темнеет.
    vivid = art.convert("HSV")
    for band, low in ((1, 130), (2, 110)):
        gate = vivid.getchannel(band).point(lambda v, low=low: max(0, min(255, (v - low) * 6)))
        light = ImageChops.multiply(light, gate)
    mid, top, tall = frame
    high = tall * art.height
    wide = high * W / H
    if wide > art.width:
        wide, high = art.width, art.width * H / W
    left = min(max(mid * art.width - wide / 2, 0), art.width - wide)
    upper = min(top * art.height, art.height - high)
    box = (left, upper, left + wide, upper + high)
    small = art.resize((W, H), Image.Resampling.LANCZOS, box)
    small.putalpha(light.resize((W, H), Image.Resampling.BOX, box))
    return small.tobytes()


def main():
    source = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "src"
    target = Path(sys.argv[2]) if len(sys.argv) > 2 else HERE.parent / "assets" / "portraits.bin"
    names = [f"{who}-{look}" for who in WHO for look in range(1, LOOKS + 1)]
    missing = [n for n in names if not (source / f"{n}.png").exists()]
    if missing:
        sys.exit(f"в {source} нет: {', '.join(missing)}")
    target.write_bytes(b"".join(portrait(source / f"{n}.png", *FRAMES[n]) for n in names))


if __name__ == "__main__":
    main()
