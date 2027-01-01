"""Музыка и звуки ролика: всё синтезировано, чужих записей нет. python music.py ВЫХОД.wav"""
import sys, wave
import numpy as np
SR, BPM = 44100, 132
BEAT = 60 / BPM; BAR = 4 * BEAT; BARS = 19
N = int(BAR * BARS * SR)
rng = np.random.default_rng(7)
mix = np.zeros((N, 2)); wet = np.zeros((N, 2))
hz = lambda m: 440 * 2 ** ((m - 69) / 12)

def put(sig, t, vol=1., pan=0., send=0.):
    i = int(t * SR)
    if i >= N: return
    sig = sig[:N - i]
    st = np.stack([sig * np.sqrt((1 - pan) / 2), sig * np.sqrt((1 + pan) / 2)], 1) * vol
    mix[i:i + len(sig)] += st
    if send: wet[i:i + len(sig)] += st * send

def low(x, f):
    "Мягкий срез верхов через спектр."
    X = np.fft.rfft(x); w = np.fft.rfftfreq(len(x), 1 / SR)
    return np.fft.irfft(X / (1 + (w / f) ** 4), len(x))

def high(x, f): return x - low(x, f)

def env(n, a, r, sus=1., d=.1):
    t = np.arange(n) / SR; T = n / SR
    return np.minimum(t / a, 1) * (sus + (1 - sus) * np.exp(-t / d)) * np.clip((T - t) / r, 0, 1)

def saw(f, n, vib=0., det=(0,)):
    t = np.arange(n) / SR; out = 0
    for c in det:
        ph = np.cumsum(f * 2 ** (c / 1200) * (1 + vib * np.clip(t * 3 - .5, 0, 1) * np.sin(2 * np.pi * 5.6 * t))) / SR + rng.random()
        ph %= 1; dt = f / SR
        s = 2 * ph - 1
        a = ph < dt; x = ph[a] / dt; s[a] -= 2 * x - x * x - 1
        a = ph > 1 - dt; x = (ph[a] - 1) / dt; s[a] -= x * x + 2 * x + 1
        out = out + s
    return out / len(det)

def kick():
    t = np.arange(int(.28 * SR)) / SR
    return np.sin(2 * np.pi * (48 * t + 9 * (1 - np.exp(-t * 38)))) * np.exp(-t * 13) + .3 * np.exp(-t * 400)
def snare():
    n = int(.3 * SR); t = np.arange(n) / SR
    gate = np.where(t < .19, 1, np.exp(-(t - .19) * 90))      # обрубленное эхо восьмидесятых
    return high(rng.normal(size=n), 900) * (np.exp(-t * 22) * .8 + .28 * gate) + np.sin(2 * np.pi * 190 * t) * np.exp(-t * 24) * .8
def hat(d): t = np.arange(int(.09 * SR)) / SR; return high(rng.normal(size=len(t)), 7500) * np.exp(-t * d)
def tom(f): t = np.arange(int(.35 * SR)) / SR; return np.sin(2 * np.pi * (f * t + f * .03 * (1 - np.exp(-t * 20)))) * np.exp(-t * 9)
def crash(): t = np.arange(int(2 * SR)) / SR; return high(rng.normal(size=len(t)), 4000) * np.exp(-t * 2.4)
K, S, H, O, C = kick(), snare(), hat(70), hat(25), crash()

# Аккорды по тактам: F G Em Am, самая «анимешная» последовательность.
Am, F, G, Em, CC, E = (45, [57, 60, 64]), (41, [57, 60, 65]), (43, [59, 62, 67]), (40, [55, 59, 64]), (48, [55, 60, 64]), (40, [56, 59, 64])
song = [None, Am, F, G, E, F, G, Em, Am, F, G, CC, E, F, G, F, G, Am, None]
for b, ch in enumerate(song):
    if not ch: continue
    t0 = b * BAR; root, notes = ch
    full, calm = 5 <= b < 15, b >= 15
    n = int(BAR * SR * 1.05)
    for k, m in enumerate(notes):                              # струнные
        put(low(saw(hz(m + 12), n, det=(-9, 0, 8)), 2600 if full else 1700) * env(n, .12, .25), t0, .085 if full else .12, (k - 1) * .6, .5)
    for s in range(16):                                        # переливы
        m = notes[[0, 1, 2, 1][s % 4]] + (24 if s % 8 > 3 else 12); q = int(.2 * SR); t = np.arange(q) / SR
        bell = np.sin(2 * np.pi * hz(m) * t + 1.6 * np.exp(-t * 14) * np.sin(2 * np.pi * hz(m) * 2 * t)) * np.exp(-t * 15)
        put(bell, t0 + s * BEAT / 4, .07 if full else .12, .5 * (-1) ** s, .6)
    for s in range(8):                                         # бас октавами
        if not full and s % 4: continue
        q = int((BEAT / 2 * .92 if full else BEAT * 1.8) * SR)
        put(np.tanh(low(saw(hz(root + 12 * (s % 2)), q), 900) * 2) * env(q, .004, .03, .6), t0 + s * BEAT / 2, .2)
    if full:
        for s in range(4):
            put(K, t0 + s * BEAT, .62); put(O, t0 + (s + .5) * BEAT, .1, .3)
            if s % 2: put(S, t0 + s * BEAT, .36, 0, .15)
        for s in range(16): put(H, t0 + s * BEAT / 4, .06 if s % 4 else .09, -.3)
        for s in (0, 1.5, 3):                                  # медь
            q = int(.22 * SR)
            for m in notes: put(low(saw(hz(m + 12), q, det=(-6, 6)), 3800) * env(q, .012, .08, .6), t0 + s * BEAT, .07, .2, .3)
    elif b in (3, 4): [put(K, t0 + s * BEAT, .4) for s in range(4)]
for b in (5, 7, 9, 11, 13, 15): put(C, b * BAR, .13, .1, .3)
for i in range(8): put(tom([190, 190, 150, 150, 120, 120, 90, 90][i]), 5 * BAR - BEAT * 2 + i * BEAT / 4, .5, .7 - .2 * i, .2)
for i in range(4): put(S, 11 * BAR - BEAT + i * BEAT / 4, .25 + .05 * i, 0, .1)

# Мелодия: (доля от начала припева, нота, длина в долях)
tune = [(0, 72, 1.5), (1.5, 74, .5), (2, 76, 1), (3, 77, 1), (4, 79, 1.5), (5.5, 77, .5), (6, 76, 1), (7, 74, 1),
        (8, 76, 1.5), (9.5, 71, .5), (10, 67, 1), (11, 71, 1), (12, 72, 3), (15, 69, .5), (15.5, 71, .5),
        (16, 72, 1.5), (17.5, 72, .5), (18, 74, 1), (19, 76, 1), (20, 74, 1.5), (21.5, 71, .5), (22, 79, 2),
        (24, 79, 1.5), (25.5, 76, .5), (26, 84, 2), (28, 83, 1.5), (29.5, 80, .5), (30, 76, 2),
        (32, 81, 1.5), (33.5, 79, .5), (34, 77, 1), (35, 76, 1), (36, 79, 2), (38, 83, 2)]
for s, m, d in tune:
    q = int(d * BEAT * SR * .97)
    x = np.tanh(low(saw(hz(m), q, .009, (-5, 5)), 4200) * 1.7) * env(q, .015, .05, .75, .3)
    put(x, 5 * BAR + s * BEAT, .17, -.1, .45)
for s, m, d in [(0, 72, 2), (2, 76, 2), (4, 74, 2), (6, 71, 2), (8, 69, 4)]:   # финал: музыкальная шкатулка
    t = np.arange(int(2.2 * SR)) / SR
    put((np.sin(2 * np.pi * hz(m + 12) * t) + .3 * np.sin(2 * np.pi * hz(m + 12) * 4 * t) * np.exp(-t * 9)) * np.exp(-t * 2.2), 15 * BAR + s * BEAT, .2, .1, .8)

# Звуки: время в тактах совпадает с film.py
def noise(d): return rng.normal(size=int(d * SR))
def swoosh(d, up=True):
    x = noise(d); n = len(x); t = np.linspace(0, 1, n); a, b = low(x, 500), high(x, 2500) * .6
    return ((a * (1 - t) * 2 + b * t) if up else (b * (1 - t) + a * t * 2)) * np.sin(np.pi * t) ** 2
def boom(d=1.8):
    t = np.arange(int(d * SR)) / SR
    return np.tanh((low(noise(d), 380) * 5 * np.exp(-t * 2.6) + np.sin(2 * np.pi * (70 * t - 14 * t * t)) * np.exp(-t * 3)) * 1.3)
put(tom(70), .02, .8); put(tom(110), .16, .5); put(high(noise(.9), 1500), .55, .07)        # кассета
put(swoosh(1.6), BAR * .6, .5, 0, .2)
put(swoosh(2.4, False), BAR * 1.2, .35, .3, .3)
t = np.arange(int(1.2 * SR)) / SR                                                       # блик глаза
put(sum(np.sin(2 * np.pi * f * t) for f in (2093, 3136, 4186)) * np.exp(-t * 5) / 3, BAR * 4.5, .2, .2, .9)
put(boom(1.4), BAR * 5, .35); put(swoosh(.5), BAR * 7.95, .5)
put(boom(1.5), BAR * 10.25, .45, -.2, .3)                                                # гром
t = np.arange(int(BAR * .75 * SR)) / SR; u = t / t[-1]                                    # заряд
put(np.sin(2 * np.pi * np.cumsum(180 + 1500 * u ** 2) / SR) * u * (.6 + .4 * np.sin(2 * np.pi * 30 * t)), BAR * 11, .15, -.3, .2)
t = np.arange(int(BAR * .5 * SR)) / SR                                                    # луч
put(np.tanh(saw(110, len(t), det=(-20, 0, 25)) * 2 + .6 * np.sin(2 * np.pi * np.cumsum(2400 * np.exp(-t * 3) + 300) / SR)) * np.exp(-t * 2.2), BAR * 11.75, .3, .1, .3)
put(boom(2.2), BAR * 12.5, .75, .2, .4)
put(boom(1.), BAR * 13.45, .3, .3, .2)
put(swoosh(.9), BAR * 14.05, .6); t = np.arange(int(1.1 * SR)) / SR
put(np.sin(2 * np.pi * np.cumsum(1700 * np.exp(-t * 5) + 60) / SR) * np.exp(-t * 3.2), BAR * 14.5, .35, 0, .5)
put(low(noise(BAR * 3), 420) * env(int(BAR * 3 * SR), 1., 1.5), BAR * 15, .5, 0, .2)       # ветер
put(tom(80), BAR * 18, .7); put(high(noise(BAR * .8), 1800) , BAR * 18.05, .035)

# Эхо, плёнка, громкость
ir_n = int(1.7 * SR); ir = rng.normal(size=(ir_n, 2)) * np.exp(-np.arange(ir_n) / SR * 3.6)[:, None]
L = 1 << int(np.ceil(np.log2(N + ir_n)))
rev = np.stack([np.fft.irfft(np.fft.rfft(wet[:, c], L) * np.fft.rfft(ir[:, c], L), L)[:N] for c in (0, 1)], 1)
out = mix + rev * .018
wow = np.arange(N) + 14 * np.sin(2 * np.pi * .7 * np.arange(N) / SR) + 2.5 * np.sin(2 * np.pi * 6.3 * np.arange(N) / SR)
out = np.stack([low(np.interp(wow, np.arange(N), out[:, c]), 13000) for c in (0, 1)], 1)
out += rng.normal(size=out.shape) * .0012
out = np.tanh(out / np.percentile(np.abs(out), 99.7) * .95) * .84
e = int(.5 * SR); out[-e:] *= np.linspace(1, 0, e)[:, None]
with wave.open(sys.argv[1], 'wb') as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes((out * 32767).astype('<i2').tobytes())
r = [np.sqrt((out[int(b * BAR * SR):int((b + 1) * BAR * SR)] ** 2).mean()) for b in range(BARS)]
print(f'{N / SR:.2f} с, громкость по тактам:', ' '.join(f'{x:.2f}' for x in r))
