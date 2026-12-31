"""Собирает ../assets/title.bin из art/src/title.png: картинка главного меню.

Запуск: python art/title.py. Нужен Pillow. На точку 4 байта: цвет и сила свечения.
"""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 640, 427
HERE = Path(__file__).parent
# Где картинка мерцает, в точках исходника: факелы, окна корабля, кузни, глаз.
BOXES = [(535, 228, 592, 335), (606, 228, 668, 325), (706, 228, 768, 335), (800, 228, 854, 300),
         (755, 55, 915, 120), (400, 395, 800, 605)]
EYE = (1048, 271, 24)


def main():
    art = Image.open(HERE / "src" / "title.png").convert("RGB")
    light = Image.new("L", art.size)
    draw = ImageDraw.Draw(light)
    for box in BOXES:
        draw.rectangle(box, fill=255)
    x, y, r = EYE
    draw.ellipse((x - r, y - r, x + r, y + r), fill=255)
    light = light.filter(ImageFilter.GaussianBlur(4))
    vivid = art.convert("HSV")
    for band, low in ((1, 130), (2, 150)):
        gate = vivid.getchannel(band).point(lambda v, low=low: max(0, min(255, (v - low) * 5)))
        light = ImageChops.multiply(light, gate)
    small = art.resize((W, H), Image.Resampling.LANCZOS)
    small.putalpha(light.resize((W, H), Image.Resampling.BOX))
    (HERE.parent / "assets" / "title.bin").write_bytes(small.tobytes())


if __name__ == "__main__":
    main()
