"""Живая проверка игры под Linux, около 45 с: python3 tools/play_linux.py [ИГРА] [ПАПКА для снимков]
Изображает терминал (с протоколом клавиш kitty и без него), нажимает клавиши, читает экран
и слушает звуковой сервер. Искать `!!`. Своих сохранений игрока не трогает."""
import array, ctypes as C, fcntl, math, os, pathlib, pty, re, select, struct, subprocess, sys
import tempfile, termios, threading, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXE = str(pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / 'moonfleet').resolve())
TMP = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp(prefix='moonfleet-'))
TMP.mkdir(parents=True, exist_ok=True)
W, H = 150, 45
CODES = {'enter': 13, 'esc': 27, 'tab': 9, 'shift': 57441}
bad = 0


def check(what, ok):
    global bad
    bad += not ok
    print(('' if ok else '!! ') + f'{what}: {bool(ok)}', flush=True)


class Game:
    def __init__(self, name, kitty, tools='', silent=False, args=()):
        self.kitty, self.cells, self.at = kitty, {}, [0, 0]
        self.ink, self.seen, self.rest = ((200,) * 3, (0,) * 3), b'', b''
        self.tail = b''
        cfg = (ROOT / 'config.toml').read_text('utf8')
        cfg = re.sub(r'(?m)^waves = .*$', 'waves = [[5], [2, 4]]', cfg)
        self.cfg = TMP / f'{name}.toml'
        self.cfg.write_text(cfg, 'utf8')
        for old in TMP.glob(f'{name}.s*.toml'):
            old.unlink()
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('4H', H, W, 0, 0))
        self.slave, self.before = slave, termios.tcgetattr(slave)
        env = {k: v for k, v in os.environ.items() if k not in ('NO_COLOR', 'TERM_PROGRAM', 'WT_SESSION')}
        env |= {'TERM': 'xterm-kitty' if kitty else 'xterm-256color', 'COLORTERM': 'truecolor'}
        env |= {'WAYLAND_DISPLAY': 'wayland-0', 'PATH': f'{tools}:{env["PATH"]}'} if tools else {}
        env |= {'PULSE_SERVER': 'unix:/nonexistent'} if silent else {}
        self.p = subprocess.Popen([EXE, '--config', str(self.cfg), *args], stdin=slave, stdout=slave,
                                  stderr=slave, env=env, start_new_session=True,
                                  preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))
        threading.Thread(target=self.listen, daemon=True).start()

    def send(self, text):
        os.write(self.master, text.encode() if isinstance(text, str) else text)

    def listen(self):
        while True:
            try:
                data = os.read(self.master, 65536)
            except OSError:
                return
            self.seen += data if len(self.seen) < 1 << 16 else b''
            self.tail = (self.tail + data)[-4096:]
            self.feed(data)

    def feed(self, data):
        data = self.rest + data
        token = re.compile(rb'\x1b\[([?<>=]?)([\d;:]*)([@-~])|\x1b\][^\x07]*\x07|[^\x1b]+')
        i = 0
        while m := token.match(data, i):
            i = m.end()
            if m[3]:
                self.order(m[1], m[2], m[3])
            elif data[m.start()] != 0x1b:
                try:
                    text = m[0].decode()
                except UnicodeDecodeError as e:
                    if i < len(data):
                        raise
                    i = m.start() + e.start
                    text = data[m.start():i].decode()
                    self.put(text)
                    break
                self.put(text)
        self.rest = data[i:]

    def put(self, text):
        for ch in text:
            self.cells[self.at[1], self.at[0]] = (ch, *self.ink)
            self.at[0] += 1

    def order(self, mark, args, what):
        n = [int(a or 0) for a in re.split(rb'[;:]', args)]
        if what == b'H':
            self.at = [(n + [1])[1] - 1, max(n[0], 1) - 1]
        elif what == b'J':
            self.cells.clear()
        elif what == b'm':
            while n:
                if n[0] in (38, 48) and n[1:2] == [2]:
                    i = n[0] == 48
                    self.ink = (self.ink[0], tuple(n[2:5])) if i else (tuple(n[2:5]), self.ink[1])
                    n = n[5:]
                else:
                    n = n[1:]
        elif what == b'u' and mark == b'?' and self.kitty:
            self.send('\x1b[?0u')
        elif what == b'c':
            self.send('\x1b[?62c')

    def text(self):
        cells = dict(self.cells)
        return '\n'.join(''.join(cells.get((y, x), ' ')[0] for x in range(W)) for y in range(H))

    def wait(self, what, limit=4):
        end = time.time() + limit
        while time.time() < end:
            if re.search(what, self.text()):
                return True
            time.sleep(.05)
        print(f'-- нет «{what}» за {limit} с\n{self.text()}')
        return False

    def key(self, name, down=True, mod=1):
        if self.kitty:
            self.send(f'\x1b[{CODES.get(name) or ord(name)};{mod}:{1 if down else 3}u')
        elif down:
            plain = {'enter': '\r', 'esc': '\x1b', 'tab': '\t'}.get(name, name)
            self.send(chr(ord(plain) & 31) if mod == 5 else plain)

    def tap(self, *names, mod=1):
        for name in names:
            self.key(name, True, mod)
            time.sleep(.05)
            self.key(name, False, mod)
            time.sleep(.15)

    def shot(self, name):
        cells = dict(self.cells)
        out = [f'{W} {H}']
        for y in range(H):
            for x in range(W):
                ch, fg, bg = cells.get((y, x), (' ', (0,) * 3, (0,) * 3))
                out.append(f'{ord(ch)} -1 ' + ' '.join(map(str, fg + bg)))
        (TMP / f'{name}.cells').write_text('\n'.join(out))

    def quit(self):
        self.tap('c', mod=5)
        try:
            code = self.p.wait(4)
        except subprocess.TimeoutExpired:
            self.p.kill()
            code = 'STILL RUNNING'
        time.sleep(.2)
        check(f'выход ({code})', code == 0)
        check('терминал как был', termios.tcgetattr(self.slave) == self.before)


def loudness(seconds=1.0):
    """Громкость того, что сейчас играет звуковой сервер. None: послушать не вышло."""
    class Spec(C.Structure):
        _fields_ = [('format', C.c_int), ('rate', C.c_uint32), ('channels', C.c_uint8)]
    try:
        pulse = C.CDLL('libpulse-simple.so.0')
    except OSError:
        return None
    pulse.pa_simple_new.restype = C.c_void_p
    pulse.pa_simple_new.argtypes = [C.c_char_p, C.c_char_p, C.c_int, C.c_char_p, C.c_char_p] + [C.c_void_p] * 4
    pulse.pa_simple_read.argtypes = [C.c_void_p, C.c_void_p, C.c_size_t, C.c_void_p]
    pulse.pa_simple_free.argtypes = [C.c_void_p]
    spec = Spec(3, 44100, 2)
    s = pulse.pa_simple_new(None, b'check', 2, b'@DEFAULT_MONITOR@', b'check', C.byref(spec), None, None, None)
    if not s:
        return None
    buf = C.create_string_buffer(int(44100 * seconds) * 4)
    ok = pulse.pa_simple_read(s, buf, len(buf), None) >= 0
    pulse.pa_simple_free(s)
    data = array.array('h', buf.raw)
    return math.sqrt(sum(v * v for v in data) / len(data)) if ok else None


def speed(g):
    m = re.search(r'X\s*([+-]?[\d.]+).*?Y\s*([+-]?[\d.]+)', g.text().split('\n')[3])
    return (float(m[1]), float(m[2])) if m else None


def modern():
    print('=== терминал с протоколом kitty')
    tools = TMP / 'bin'
    tools.mkdir(exist_ok=True)
    (tools / 'wl-paste').write_text('#!/bin/sh\nprintf 192.168.7.5\n')
    (tools / 'wl-paste').chmod(0o755)
    silence = loudness(.5)
    g = Game('kitty', True, str(tools))
    check('ролик, подсказка', g.wait('Любая клавиша: пропустить'))
    check('субтитр', g.wait('Далёкая луна', 6))
    film = loudness(.5)
    check(f'ролик слышно: {film}', film and film > 300)
    g.shot('film')
    g.tap('1')
    check('главное меню, ролик пропущен', g.wait('ГЛАВНОЕ МЕНЮ', 1))
    check('терминал попросили об отпусканиях', re.search(rb'\x1b\[>\d+u', g.seen))
    check('сразу включены мелкие пиксели', re.search('[\U0001CD00-\U0001CDE5]', g.text()))
    time.sleep(.5)
    g.shot('menu')
    g.tap('s', 'enter')
    g.wait('Подключиться')
    g.tap('s', 'enter')
    check('страница адреса', g.wait('Наберите адрес'))
    g.tap('v', mod=5)
    check('вставка через wl-paste', g.wait('192.168.7.5', 2))
    g.send('\x1b[200~10.1.2.3\n\x1b[201~')
    check('вставка терминалом заменяет прежнее', g.wait(r'10\.1\.2\.3', 2) and '192.168.7.5' not in g.text())
    g.tap('esc')
    g.tap('esc')
    check('снова меню', g.wait('ГЛАВНОЕ МЕНЮ'))
    for _ in range(3):
        g.tap('s')
    g.tap('enter')
    check('ангар', g.wait('ТРЕНИРОВОЧНЫЙ АНГАР'))
    g.tap('w', 'w', 'enter')
    check('мишени стоят', g.wait('МИШЕНЕЙ 2'))
    still = loudness(.5)
    a = speed(g)
    g.key('w'), g.key('d'), g.key('shift')
    time.sleep(1.2)
    b, loud = speed(g), loudness(.6)
    g.shot('flight')
    g.key('w', False), g.key('d', False), g.key('shift', False)
    time.sleep(.4)
    c = speed(g)
    time.sleep(.5)
    d = speed(g)
    check(f'две клавиши сразу разгоняют вбок и вверх {a} {b}', a and b and b[0] > a[0] + 1 and b[1] > a[1] + 1)
    check(f'отпущенная тяга молчит {c} {d}', c and d and abs(d[0] - c[0]) < 2)
    check(f'звук дошёл до сервера: до игры {silence}, в покое {still}, на форсаже {loud}', loud and loud > 50)
    check('ВОКС на связи', 'НЕТ СВЯЗИ' not in g.text())
    g.tap('x')
    check('прыжок', g.wait(r'ВАРП +░', 2))
    g.quit()
    check('режим клавиш возвращён', b'\x1b[<1u' in g.tail and b'\x1b[?2004l' in g.tail)


def plain():
    print('=== обычный терминал')
    g = Game('plain', False, silent=True)
    check('предупреждение об управлении', g.wait('не сообщает об отпускании'))
    check('советует терминалы Linux', 'kitty' in g.text())
    g.tap('enter')
    time.sleep(1)
    g.tap('1')
    check('главное меню', g.wait('ГЛАВНОЕ МЕНЮ'))
    g.shot('plain')
    g.tap('enter')
    check('выбор ячейки', g.wait('НОВАЯ ИГРА'))
    time.sleep(.7)  # без отпусканий клавиша считается зажатой 0.6 с
    g.tap('enter')
    check('разговор', g.wait('облик 1/4'))
    time.sleep(.6)
    g.tap('esc')
    check('бой', g.wait('ВЫСОТА'))
    check('без звукового сервера игра идёт молча', g.wait('НЕТ СВЯЗИ', 2))
    check('победа', g.wait('ВОЛНА ОТБИТА', 35))
    g.wait('Enter: дальше', 6)
    g.quit()
    save = TMP / 'plain.save.toml'
    check('кампания сохранилась', save.exists() and 'wave = 1' in save.read_text('utf8'))


def film():
    print('=== ролик до конца, потом без него')
    g = Game('film', True, silent=True)
    began = time.time()
    for text, at in ('Далёкая луна', 3.1), ('РАЗРУБИТЬ ИХ', 13.7), ('Мы ещё полетаем', 27.8), ('ГЛАВНОЕ МЕНЮ', 34.5):
        ok, late = g.wait(text, 15), time.time() - began - at
        check(f'{text}: позже расчёта на {late:.2f} с', ok and -.1 < late < .7)
    g.quit()
    text = g.cfg.with_suffix('.settings.toml')
    text.write_text('intro = false\n', 'utf8')
    g = Game('film2', True, silent=True, args=('--config', str(g.cfg)))
    time.sleep(1)
    check('выключен: заставка вместо ролика', 'пропустить' not in g.text() and 'ГЛАВНОЕ МЕНЮ' not in g.text())
    check('потом меню', g.wait('ГЛАВНОЕ МЕНЮ', 5))
    g.quit()


def pair():
    print('=== двое на одном компьютере')
    host = Game('host', True, silent=True, args=('--host', '--port', '7791'))
    time.sleep(1)
    mate = Game('mate', True, silent=True, args=('--join', '127.0.0.1:7791'))
    for g in host, mate:
        check('разговор у обоих', g.wait('облик 1/4', 8))
    time.sleep(1.2)
    for g in host, mate:
        g.tap('esc')
    for g in host, mate:
        check('бой, напарник на связи', g.wait(r'НАПАРНИК \d+%', 6))
    for g in mate, host:
        g.quit()


if len(sys.argv) > 3:
    {'modern': modern, 'plain': plain, 'pair': pair, 'film': film}[sys.argv[3]]()
    sys.exit(bad > 0)
# Все части сразу. Звук только у первой, поэтому громкость ей никто не портит.
parts = [subprocess.Popen([sys.executable, __file__, EXE, str(TMP), part], stdout=subprocess.PIPE, text=True)
         for part in ('modern', 'plain', 'pair', 'film')]
for part in parts:
    print(part.communicate()[0], end='')
bad = sum(part.returncode != 0 for part in parts)
print(f'снимки: {TMP} (python tools/cells.py)\nEND, частей с ошибками: {bad}')
sys.exit(bad > 0)
