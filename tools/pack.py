"""Собирает архивы для друзей, moonfleet-windows.zip (Windows) и moonfleet-linux.tar.gz: игра без музыки, сохранений и личных настроек.
Запуск из папки игры после сборки: python tools/pack.py"""
import io, pathlib, re, tarfile, zipfile
root = pathlib.Path(__file__).resolve().parent.parent
HELP = '''MOONFLEET

ЗАПУСК
1. Распакуйте папку целиком, не запускайте прямо из архива.
2. Откройте moonfleet.exe. Если Windows покажет синее окно «Система Windows защитила
   ваш компьютер»: «Подробнее», потом «Выполнить в любом случае». У игры нет платной
   подписи, поэтому Windows её не знает.
3. Лучше всего играть в Windows Terminal (в Windows 11 он уже есть), окно не меньше
   100x30. Мельче шрифт (Ctrl и минус): подробнее картинка.

КЛАВИШИ
WASD тяга, Пробел форсаж, мышь прицел, левая кнопка огонь, правая ракета,
X варп-прыжок к прицелу, C верфь, B мостик, Esc меню. Остальное: меню «Настройки»,
«Управление».
Ролик при запуске пропускает любая клавиша, выключается он в «Настройках».
Начните с пункта «Тренировочный ангар»: там можно попробовать любой корабль и лазер.

ИГРА ВДВОЁМ ЧЕРЕЗ ИНТЕРНЕТ
1. У обоих должна быть одна и та же версия игры, из одного архива.
2. Один: «Играть вдвоём», «Через интернет», «Создать игру». Другой: «Подключиться».
3. Каждый увидит свой код. Отправьте коды друг другу и вставьте чужой.
В коде ваш адрес в сети, поэтому отправляйте его только напарнику.
Не соединяется: выключите VPN или раздайте интернет с телефона.
В одной домашней сети проще: первый создаёт игру, второй вводит адрес с его экрана.

МУЗЫКА
Положите свои mp3 в папку music рядом с игрой. Без неё всё тоже работает.

ОБНОВИТЬ
Новую версию игра найдёт сама и напишет об этом в углу меню. Меню «Об игре», «Обновить».

УДАЛИТЬ
Удалите папку. Больше игра нигде ничего не хранит.
'''
# Для Linux отличаются только запуск и звук.
LINUX = 'MOONFLEET\n\n' + '''ЗАПУСК
Нужен 64-битный Linux не старше Ubuntu 22.04 или Debian 12.
1. Распакуйте: tar xzf moonfleet-linux.tar.gz
2. Запустите из терминала: ./moonfleet/moonfleet
Терминал нужен такой, который сообщает об отпускании клавиш: kitty, Ghostty, foot или
Alacritty. В GNOME Terminal и Konsole игра предупредит и пойдёт, но управление там хуже.
Самая чёткая картинка в kitty и Ghostty. Окно не меньше 100x30, мельче шрифт: подробнее.
Квадратики вместо картинки: нажмите G, пиксели станут крупнее.
Звук идёт через PipeWire, PulseAudio или ALSA, ставить ничего не надо.
Вставить код или адрес: Ctrl+Shift+V.

''' + HELP[HELP.index('КЛАВИШИ'):].replace('из одного архива', 'Windows и Linux играют вместе')
# Лицензии едут вместе с игрой.
legal = {f.name: f.read_bytes() for f in [root / 'LICENSE', root / 'NOTICE.md', root / 'docs' / 'THIRD_PARTY_LICENSES.txt']}
out = root / 'moonfleet-windows.zip'
with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    # Названия своих дорожек друзьям ни к чему: у них играет всё, что лежит в music.
    cfg = (root / 'config.toml').read_bytes().decode('utf8')
    cfg = re.sub(r'(?m)^(menu|forge|battle|boss) = \[".*?\]', r'\1 = []', cfg)
    z.writestr('moonfleet/config.toml', cfg.encode('utf8'))
    for f in [root / 'moonfleet.exe', *sorted(root.glob('*.cmd'))]:
        z.write(f, f'moonfleet/{f.name}')
    for name, text in legal.items():
        z.writestr(f'moonfleet/{name}', text)
    z.writestr('moonfleet/Прочти меня.txt', '\ufeff' + HELP.replace('\n', '\r\n'))
print(out.name, f'{out.stat().st_size / 1e6:.1f} МБ')
for i in zipfile.ZipFile(out).infolist(): print(' ', i.filename, i.file_size)
if (root / 'moonfleet').is_file():
    out = root / 'moonfleet-linux.tar.gz'
    with tarfile.open(out, 'w:gz', compresslevel=9) as t:
        for name, data, mode in [
            ('moonfleet', (root / 'moonfleet').read_bytes(), 0o755),
            ('config.toml', cfg.replace('\r\n', '\n').encode('utf8'), 0o644),
            ('Прочти меня.txt', LINUX.encode('utf8'), 0o644),
            *((name, text, 0o644) for name, text in legal.items()),
        ]:
            i = tarfile.TarInfo(f'moonfleet/{name}')
            i.size, i.mode, i.mtime = len(data), mode, int((root / 'moonfleet').stat().st_mtime)
            t.addfile(i, io.BytesIO(data))
            print(' ', i.name, i.size)
    print(out.name, f'{out.stat().st_size / 1e6:.1f} МБ')
