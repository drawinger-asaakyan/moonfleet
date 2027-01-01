"""Ролик в духе OVA восьмидесятых. Кадры нарисовал ChatGPT (cels), движение, плёнка и титры отсюда.
python film.py КАДРЫ_ИГРЫ МУЗЫКА.wav ВЫХОД.mp4 [снимки: номера тактов через запятую]
Для вступления в игре: python film.py КАДРЫ_ИГРЫ МУЗЫКА.wav игра, без шума кассеты и с отдельными субтитрами."""
import os, sys, subprocess, pathlib
from multiprocessing import Pool
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
from scipy import ndimage as nd
HERE = pathlib.Path(__file__).resolve().parent
GAME = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else None
W, H, FPS = 960, 720, 24
CLEAN = len(sys.argv) > 3 and sys.argv[3] == 'игра' or 'FILM_CLEAN' in os.environ
BAR = 240 / 132; BARS = 19; TOTAL = int(BAR * BARS * FPS)
F = 'C:/Windows/Fonts/'
font = lambda n, s: ImageFont.truetype(F + n, s)
cache = {}
def cel(n):
    if n not in cache: cache[n] = Image.open(HERE / 'cels' / (n + '.png')).convert('RGB')
    return cache[n]
ease = lambda x: (lambda x: x * x * (3 - 2 * x))(min(max(x, 0), 1))
arr = lambda im: np.asarray(im, np.float32) / 255

def cam(im, cx=.5, cy=.5, zoom=1.):
    "Камера: окно 4:3 из кадра 3:2, центр в долях, zoom 1 значит вся высота."
    h = im.height / zoom; w = h * 4 / 3
    x = min(max(cx * im.width - w / 2, 0), im.width - w); y = min(max(cy * im.height - h / 2, 0), im.height - h)
    return arr(im.resize((W, H), Image.LANCZOS, box=(x, y, x + w, y + h)))

def ship_layers():
    "Корабль отдельно от города: по разнице кадра с кораблём и пустого."
    if 'ship' not in cache:
        a, b = arr(cel('warp0')), arr(cel('warp3')).copy()
        med = nd.median_filter(b, (25, 25, 1))
        cyan = nd.binary_dilation((b[..., 2] > b[..., 0] + .08) & (b[..., 2] > .35), iterations=4)
        cyan[:, :230] = False; cyan[240:] = False
        b[cyan] = med[cyan]
        m = np.abs(a - b).max(2) > .09
        m = nd.binary_fill_holes(nd.binary_closing(m, iterations=3))
        lab, n = nd.label(m); m = lab == 1 + np.argmax(nd.sum(m, lab, range(1, n + 1)))
        m = nd.gaussian_filter(nd.binary_erosion(m).astype(np.float32), .8)
        rgba = np.dstack([a, m]); cache['ship'] = Image.fromarray((rgba * 255).astype(np.uint8), 'RGBA'); cache['city'] = Image.fromarray((b * 255).astype(np.uint8))
    return cache['ship'], cache['city']

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
def flare(img, x, y, size, color, k):
    "Звезда-блик контровым светом."
    dx, dy = np.abs(xx - x), np.abs(yy - y)
    g = np.exp(-(dx / size) - (dy / 3.2)) + np.exp(-(dy / size) - (dx / 3.2)) + .8 * np.exp(-np.hypot(dx, dy) / (size * .22))
    return img + k * g[..., None] * np.array(color, np.float32)

def speed(img, cx, cy, rng, k=.75, col=(1, 1, 1)):
    "Линии скорости от точки."
    a = np.arctan2(yy - cy, xx - cx); r = np.hypot(xx - cx, yy - cy)
    n = 220; lines = rng.random(n) ** 5; inner = 250 + rng.random(n) * 260
    i = ((a + np.pi) / (2 * np.pi) * n).astype(int) % n; frac = np.abs(((a + np.pi) / (2 * np.pi) * n) % 1 - .5)
    m = (frac < lines[i] * .5) * np.clip((r - inner[i]) / 160, 0, 1) * k
    return img * (1 - m[..., None]) + m[..., None] * np.array(col, np.float32)

def text(img, s, y, size, fill=(255, 226, 60), f='arialbi.ttf', alpha=1., spacing=0):
    im = Image.new('L', (W, H)); ed = Image.new('L', (W, H)); fo = font(f, size)
    w = ImageDraw.Draw(im).textlength(s, fo); x = (W - w) / 2
    ImageDraw.Draw(im).text((x, y), s, 255, fo); ImageDraw.Draw(ed).text((x, y), s, 255, fo, stroke_width=3)
    a, e = arr(im)[..., None] * alpha, arr(ed)[..., None] * alpha
    return img * (1 - e) * (1 - a) + a * np.array(fill, np.float32) / 255

def game(n, zoom=1., cx=.5, cy=.5):
    im = Image.open(GAME / f'{n}_scr.png').convert('RGB'); w, h = im.width / zoom, im.height / zoom
    x = min(max(cx * im.width - w / 2, 0), im.width - w); y = min(max(cy * im.height - h / 2, 0), im.height - h)
    a = arr(im.resize((W, H), Image.BOX if zoom == 1 else Image.NEAREST, box=(x, y, x + w, y + h)))
    return a * (1 - .28 * (np.arange(H) % 4 > 1))[:, None, None] * 1.15      # строки кинескопа

def logo(img, wide, y, a, sweep):
    "Логотип шириной wide экрана, непрозрачность a; sweep от 0 до 1: по буквам бежит блик."
    lg = cel('logo'); z = W * wide / lg.width
    l = lg.resize((int(lg.width * z), int(lg.height * z)), Image.LANCZOS); lay = Image.new('RGB', (W, H)); lay.paste(l, ((W - l.width) // 2, int(H * y) - l.height // 2)); c = arr(lay)
    key = np.clip(c.max(2, keepdims=True) * 2.2, 0, 1)
    # Чёрная полоса горизонта внутри букв не должна просвечивать.
    key = nd.grey_closing(key[..., 0], (13, 1))[..., None]
    img = img * (1 - key * a) + c * a
    if 0 < sweep < 1: img += (np.exp(-((xx - .45 * yy + 400 - 1500 * sweep) / 38) ** 2) * (c.max(2) > .25) * .75 * a)[..., None]
    return img

def scene(f):
    b = f / FPS / BAR; rng = np.random.default_rng(f // 2); hold = lambda k: f // k
    sub = None; grain = 1.
    if b < 1:                                                  # кассета
        img = np.zeros((H, W, 3), np.float32); img[:] = (.02, .05, .62)
        d = Image.new('RGB', (W, H)); dr = ImageDraw.Draw(d); fo = font('consolab.ttf', 54)
        if b > .18: dr.text((70, 60), 'ВОСПР. ►', (255, 255, 255), fo)
        dr.text((70, 590), 'SP  0:00:%02d' % int(b * BAR), (255, 255, 255), fo); dr.text((560, 590), '12 МАР 1989', (255, 255, 255), font('consolab.ttf', 48))
        img = np.maximum(img, arr(d))
        if b > .72:
            s = nd.zoom(np.random.default_rng(f).random((H // 3, W // 12)), (3, 12), order=0).astype(np.float32)
            k = (b - .72) / .28; img = img * (1 - k) + s[..., None] * k * .55
        return img, None
    if b < 3:                                                  # корабль над городом-кузницей
        u = (b - 1) / 2; ship, city = ship_layers()
        bg = cam(city, .60 - .10 * u, .5, 1.05)
        z = 1.5 + .22 * u; bob = np.sin(f / 15) * 4
        s = ship.resize((int(ship.width * z), int(ship.height * z)), Image.LANCZOS)
        lay = Image.new('RGBA', (W, H)); lay.paste(s, (int(150 - 190 * u - 330 * (z - 1.5)), int(70 - 120 * u + bob)))
        l = arr(lay); glow = l[..., 0] * (l[..., 0] > .8) * (l[..., 1] > .45) * (l[..., 2] < .75)
        l[..., :3] *= (1 + .25 * (hold(2) % 2) * glow)[..., None]
        img = bg * (1 - l[..., 3:]) + l[..., :3] * l[..., 3:]
        img *= min(1, (b - 1) * 5)
        if .35 < u < .97: sub = 'Далёкая луна. Последняя кузница.'
    elif b < 5:                                                # Ирида
        u = (b - 3) / 2; i = 0 if b < 3.95 else 1 if b < 4.05 else 2 if b < 4.5 else 3 if b < 4.62 else 2
        img = cam(cel(f'iris{i}'), .49, .46, 1.02 + .5 * ease(u) * .6)
        img *= .55 + .45 * ease((b - 3.9) * 4) if b < 4.2 else 1
        k = np.exp(-max(b - 4.5, 0) * 7) * (b >= 4.5)
        if k > .02:
            z = 1.02 + .3 * ease(u); h = 416 / z; w = h * 4 / 3; x0 = .49 * 627 - w / 2; y0 = min(max(.46 * 416 - h / 2, 0), 416 - h)
            img = flare(img, (409 - x0) * W / w, (190 - y0) * H / h, 190 * k + 30, (.35, 1, 1), 1.3 * k)
        if .08 < u < .46: sub = 'Дух машины…'
        elif .5 < u < .95: sub = '…проснись!'
    elif b < 7:                                                # заставка с логотипом
        u = (b - 5) / 2; _, city = ship_layers()
        img = cam(city, .55, .32 - .1 * u, 1.3) * .5
        img = logo(img, .97 * (1 + 2.2 * (1 - ease(u * 7)) ** 2), .47, 1, (u - .3) / .35)
        img += max(0, 1 - u * 9) * .9
    elif b < 9:                                                # капитан
        u = (b - 7) / 2; i = 0 if b < 7.5 else 1 if b < 7.62 else (2, 3)[hold(5) % 2]
        z = 1.25 - .2 * ease(u * 1.5) if i < 2 else 1.1 + .12 * (u - .3)
        img = cam(cel(f'cap{i}'), .47 - (.06 if i > 1 else 0), .42, z)
        if b > 7.62: img = speed(img, W * .52, H * .42, rng, .55, (1, .93, .7)); img = np.roll(img, int(rng.integers(-5, 6) * np.exp(-(b - 7.62) * 4)), 0)
        if b < 7.5: sub = 'Канонир! «Гильотину» к бою!'
        elif b < 8.9: sub = 'РАЗРУБИТЬ ИХ!'
    elif b < 11:                                               # Мальвекс
        u = (b - 9) / 2; i = 0 if b < 9.6 else 1 if b < 10.1 else 2
        if b >= 10.25 and (b < 10.33 or 10.4 < b < 10.55): i = 3
        dy = 4 * (hold(3) % 2) if i > 1 else 0
        img = cam(cel(f'evil{i}'), .5, .40 - .02 * u + dy / 416, 1.1 + .28 * u)
        if i == 0: img *= .8
        if b < 9.95: sub = 'Кузница? Луна?..'
        elif b < 10.9: sub = 'Здесь всё принадлежит мне!'
    elif b < 13:                                               # выстрел
        if b < 11.75:                                          # заряд: наезд на орудие
            u = (b - 11) / .75; img = cam(cel('cut0'), .40 + .1 * u, .42, 1.9 - .55 * ease(u))
            z = 1.9 - .55 * ease(u); h = 414 / z; w = h * 4 / 3; x0 = min(max((.40 + .1 * u) * 627 - w / 2, 0), 627 - w); y0 = min(max(.42 * 414 - h / 2, 0), 414 - h)
            px, py = (307 - x0) * W / w, (167 - y0) * H / h
            img = flare(img, px, py, 40 + 90 * u + 14 * (hold(2) % 2), (.3, .95, 1), .5 + .7 * u)
            r = np.hypot(xx - px, yy - py); ring = (1 - (b * 5 % 1)) * 210
            img += (np.exp(-((r - ring) / 5) ** 2) * .5)[..., None] * np.array((.3, .9, 1), np.float32)
        elif b < 12.25:                                        # луч
            u = (b - 11.75) / .5; img = cam(cel('cut1'), .5 + .1 * u, .42, 1.12)
            img = np.roll(img, (int(rng.integers(-6, 7)), int(rng.integers(-8, 9))), (0, 1))
            img += (np.exp(-np.abs(yy - 360) / (70 + 20 * (hold(2) % 2))) * .28)[..., None] * np.array((.3, .9, 1), np.float32)
            img += max(0, 1 - u * 6) * .8
        elif b < 12.5: img = cam(cel('cut2'), .78, .40, 1.5)   # тишина, раскалённый шов
        else:
            u = (b - 12.5) / .5; img = cam(cel('cut3'), .74, .42, 1.45 - .2 * u)
            img = np.roll(img, (int(rng.integers(-12, 13) * (1 - u)), int(rng.integers(-12, 13) * (1 - u))), (0, 1))
            glow = nd.gaussian_filter(img, (26, 26, 0)) * (.9 + .25 * (hold(2) % 2)); img = img + glow * (1 - .5 * u)
            img += max(0, 1 - u * 5) * np.array((1, .85, .6), np.float32)
    elif b < 14:                                               # настоящая игра
        u = b - 13; n = int(14 + u * 44)
        img = game(f'hall{n:03}'); grain = .5
        if u < .9: sub = 'Кадры настоящей игры'
    elif b < 15:                                               # варп
        u = b - 14; i = 0 if u < .25 else 1 if u < .5 else 2 if u < .72 else 3
        img = cam(cel(f'warp{i}'), .5, .42, 1.08 + (.1 * u if i < 2 else .05))
        if i == 1: img = speed(img, W * .5, H * .42, rng, .6, (.7, 1, 1)); img = img + nd.gaussian_filter(img, (20, 20, 0)) * (.35 + .3 * (hold(2) % 2))
        if i == 2: img += max(0, 1 - (u - .5) * 9) * np.array((.75, 1, 1), np.float32)
    elif b < 18.02:                                            # финал
        u = (b - 15) / 3; img = cam(cel(f'end{(0, 1, 3, 2)[hold(4) % 4]}'), .40 + .24 * ease(u), .5, 1.0 + .03 * u)
        img *= min(1, (b - 15) * 3) * (1 - ease((b - 17.6) / .4))
        if .1 < u < .5: sub = 'Мы ещё полетаем, правда?'
        a = ease((u - .5) * 6) * (1 - ease((b - 17.6) / .3))
        if a > 0: img = logo(img, .68, .19, a, (u - .62) / .16)
    else:                                                      # кассета кончилась
        img = np.zeros((H, W, 3), np.float32); img[:] = (.02, .05, .62); d = Image.new('RGB', (W, H)); ImageDraw.Draw(d).text((70, 60), 'СТОП ■', (255, 255, 255), font('consolab.ttf', 54)); img = np.maximum(img, arr(d))
        if b < 18.15: img = np.repeat(np.random.default_rng(f).random((H, W // 8, 1)).astype(np.float32) * .6, 8, 1).repeat(3, 2)
        return img, None
    return film(img, f, grain), sub

def film(img, f, k):
    "Плёнка: ореол, дрожание в окне, зерно, пылинки, выцветшие краски."
    rng = np.random.default_rng(1000 + f); img = np.clip(img, 0, 1.3)
    hi = np.clip(img - .62, 0, 1); img = img + nd.gaussian_filter(hi, (11, 11, 0)) * .75 * k * np.array((1.15, .95, .85), np.float32)
    if CLEAN: return np.clip(img, 0, 1)                        # шум терминалу не по силам
    j = np.random.default_rng(f // 2).normal(size=2) * .7 * k; img = nd.shift(img, (j[0], j[1], 0), order=1, mode='nearest')
    g = nd.gaussian_filter(rng.normal(size=(H // 2, W // 2)).astype(np.float32), .6).repeat(2, 0).repeat(2, 1); img = img + g[..., None] * .032 * k
    for _ in range(rng.poisson(.5 * k)):
        x, y, r = rng.integers(0, W), rng.integers(0, H), rng.uniform(1, 2.6); img = np.where((np.hypot(xx - x, (yy - y) * rng.uniform(.5, 1.5)) < r)[..., None], rng.choice([.05, .9]), img)
    img = np.clip(img, 0, 1); img = img * .93 + .035
    vig = 1 - .30 * (((xx / W - .5) ** 2 + (yy / H - .5) ** 2) * 2) ** 1.2
    return img * vig[..., None] * np.array((1.03, 1, .95), np.float32)

def vhs(img, f):
    "Кассета: цвет размазан и сдвинут, строки дрожат, внизу шум головок."
    rng = np.random.default_rng(5000 + f); b = f / FPS / BAR; img = np.clip(img, 0, 1)
    y = img @ np.array((.299, .587, .114), np.float32); u, v = img[..., 2] - y, img[..., 0] - y
    blur = nd.uniform_filter1d(y, 3, axis=1); y = blur + .55 * (blur - nd.uniform_filter1d(blur, 9, axis=1))
    u, v = (np.roll(nd.uniform_filter(c, (3, 15)), 4, 1) * 1.12 for c in (u, v))
    y = y + rng.normal(size=(H, W // 3)).astype(np.float32).repeat(3, 1) * .016
    bad = max(0, 1 - abs(b - 1) * 7) + max(0, 1 - abs(b - 18.05) * 7) + .25 * max(0, 1 - abs(b - 9) * 20)
    sh = np.zeros(H); sh += nd.gaussian_filter1d(rng.normal(size=H), 2) * (.7 + 22 * bad)
    tail = np.arange(H) > H - 15; sh[tail] += np.linspace(4, 34, tail.sum())
    yb = (1 - (f % 260) / 70) * H; sh += 5 * np.exp(-((np.arange(H) - yb) / 9) ** 2)
    idx = np.clip(np.arange(W)[None] + sh[:, None].astype(int), 0, W - 1)
    y, u, v = (np.take_along_axis(c, idx, 1) for c in (y, u, v))
    n = (rng.random((H, W // 10)) > .86).repeat(10, 1)[:, :W]; band = tail | (np.abs(np.arange(H) - yb) < 3 + 60 * bad * (rng.random(H) > .5))
    y = np.where(n & band[:, None], np.maximum(y, .8), y)
    r, bl = y + v, y + u; g = (y - .299 * r - .114 * bl) / .587
    out = np.stack([r, g, bl], 2) * (1 - .05 * (np.arange(H) % 2))[:, None, None]
    return np.clip(out, 0, 1)

def frame(f):
    img, sub = scene(f)
    if sub: img = text(img, sub, 612, 46 if sub.isupper() else 40)
    im = Image.fromarray((vhs(img, f) * 255).astype(np.uint8))
    return im.resize((1440, 1080), Image.BICUBIC)
def small(f):
    "Кадр для игры: 320x240, без субтитров, помехи только на стыках с кассетой."
    import io
    img, sub = scene(f); b = f / FPS / BAR
    img = vhs(img, f) if b < 1.06 or b > 18 else np.clip(img, 0, 1)
    im = Image.fromarray((img * 255).astype(np.uint8)).resize((320, 240), Image.LANCZOS).filter(ImageFilter.UnsharpMask(.8, 60, 0))
    out = io.BytesIO(); im.save(out, 'JPEG', quality=58, optimize=True, subsampling=2)
    return out.getvalue(), sub

def for_game(music):
    "assets/film.bin: число кадров, длины (0: как прошлый), сами кадры. film.txt: субтитры."
    import imageio_ffmpeg, struct
    assets = HERE.parents[1] / 'assets'
    os.environ['FILM_CLEAN'] = '1'
    with Pool(8) as p: all_ = p.map(small, range(TOTAL), chunksize=8)
    jpg = [b'' if i and a[0] == all_[i - 1][0] else a[0] for i, a in enumerate(all_)]
    (assets / 'film.bin').write_bytes(struct.pack(f'<{TOTAL + 1}I', TOTAL, *map(len, jpg)) + b''.join(jpg))
    subs, start = [], 0
    for i in range(1, TOTAL + 1):
        if i == TOTAL or all_[i][1] != all_[start][1]:
            if all_[start][1]: subs.append(f'{start} {i} {all_[start][1]}')
            start = i
    (assets / 'film.txt').write_text('\n'.join(subs) + '\n', 'utf8', newline='\n')
    subprocess.run([imageio_ffmpeg.get_ffmpeg_exe(), '-y', '-loglevel', 'error', '-i', music, '-c:a', 'libmp3lame', '-b:a', '160k', '-map_metadata', '-1', '-write_xing', '1', str(assets / 'film.mp3')], check=True)
    print(TOTAL, 'кадров, повторов', jpg.count(b''), *(f'{f.name} {f.stat().st_size / 1e6:.2f} МБ' for f in assets.glob('film.*')))
    print('\n'.join(subs))

def raw(f): return frame(f).tobytes()

if __name__ == '__main__':
    if CLEAN: for_game(sys.argv[2]); sys.exit()
    if len(sys.argv) > 4:                                      # только снимки
        fs = [int(float(x) * BAR * FPS) for x in sys.argv[4].split(',')]; S = Image.new('RGB', (4 * 480, -(-len(fs) // 4) * 360))
        with Pool(8) as p:
            for i, im in enumerate(p.map(frame, fs)): S.paste(im.resize((480, 360)), (i % 4 * 480, i // 4 * 360))
        S.save(sys.argv[3]); sys.exit()
    import imageio_ffmpeg
    ff = subprocess.Popen([imageio_ffmpeg.get_ffmpeg_exe(), '-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', '1440x1080', '-r', str(FPS), '-i', '-', '-i', sys.argv[2],
                           '-c:v', 'libx264', '-crf', '19', '-preset', 'medium', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '192k', '-shortest', '-movflags', '+faststart', sys.argv[3]], stdin=subprocess.PIPE)
    with Pool(8) as p:
        for b in p.imap(raw, range(TOTAL), chunksize=4): ff.stdin.write(b)
    ff.stdin.close(); ff.wait(); print('готово', TOTAL / FPS)
