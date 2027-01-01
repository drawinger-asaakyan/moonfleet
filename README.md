<p align="center"><img src="docs/media/cover.jpg" alt="Moonfleet" width="100%"></p>

<p align="center">
  <a href="https://github.com/drawinger-asaakyan/moonfleet/releases/latest"><img src="https://img.shields.io/github/v/release/drawinger-asaakyan/moonfleet?label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F&color=e2b23a" alt="Версия"></a>
  <a href="../../actions/workflows/check.yml"><img src="https://github.com/drawinger-asaakyan/moonfleet/actions/workflows/check.yml/badge.svg" alt="Проверка"></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20Linux-x64-3eb456" alt="Windows и Linux">
  <a href="LICENSE"><img src="https://img.shields.io/badge/%D0%BA%D0%BE%D0%B4-MIT-9a3ee2" alt="Код: MIT"></a>
</p>

<p align="center"><b>Бои тяжёлых кораблей над безвоздушной луной. Целиком в терминале.</b><br>Русский · <a href="README.en.md">English</a></p>

![Бой против волны врагов](docs/media/battle.gif)

Это не видео и не отдельное окно: картинка собрана из символов терминала, по восемь пикселей в каждом. Корабли разваливаются по модулям, взрывы роют воронки в настоящем рельефе, между волнами говорят техножрецы и работает кузня.

## Скачать

| | Windows 10 и 11 | Linux x64 |
|---|---|---|
| **Архив** | [**moonfleet-windows.zip**](https://github.com/drawinger-asaakyan/moonfleet/releases/latest/download/moonfleet-windows.zip) | [**moonfleet-linux.tar.gz**](https://github.com/drawinger-asaakyan/moonfleet/releases/latest/download/moonfleet-linux.tar.gz) |
| **Запуск** | распаковать, открыть `moonfleet.exe` | `tar xzf moonfleet-linux.tar.gz`<br>`./moonfleet/moonfleet` |
| **Терминал** | Windows Terminal | kitty, Ghostty, foot или Alacritty |

Окно нужно не меньше 100x30. Чем мельче шрифт (Ctrl и минус), тем подробнее картинка. Вместо неё квадратики: нажмите <kbd>G</kbd>.

> Windows может показать синее окно «Система Windows защитила ваш компьютер»: у игры нет платной подписи. Нажмите «Подробнее», потом «Выполнить в любом случае». Контрольные суммы архивов лежат в релизе.

## Что внутри

<table>
<tr>
<td width="50%"><img src="docs/media/laser.gif" alt="Лазер разрубает корабль"><br><b>Лазер «Гильотина».</b> Критический рез делит корабль на куски, и каждый падает сам по себе.</td>
<td width="50%"><img src="docs/media/warp.gif" alt="Варп-прыжок"><br><b>Варп-прыжок.</b> Рвёт реальность и переносит к прицелу, скорость сохраняется.</td>
</tr>
<tr>
<td><img src="docs/media/yard.png" alt="Верфь"><br><b>Верфь.</b> Корабль собирают из модулей: броня, двигатели, баки, орудия. Чертёж меняет массу, тягу и баланс.</td>
<td><img src="docs/media/bridge.png" alt="Мостик"><br><b>Мостик.</b> Между боями можно пройтись по кораблю и поговорить с экипажем.</td>
</tr>
<tr>
<td><img src="docs/media/talk.png" alt="Разговор с Мальвексом"><br><b>Сюжет.</b> Двенадцать волн, четыре собеседника и по четыре облика у каждого.</td>
<td><img src="docs/media/forge.png" alt="Кузня"><br><b>Кузня.</b> Трофеи уходят на щиты, броню, калибр и ракеты.</td>
</tr>
</table>

- **Семь кораблей и десять врагов**, от дронов до флагмана с ангаром.
- **Вдвоём по сети**, дома или через интернет, без сервера: достаточно обменяться кодами. Windows и Linux играют вместе.
- **Тренировочный ангар**, где любой корабль и оружие можно попробовать без риска.
- **Обновляется сама**: новая версия скачивается в фоне, пока вы играете.
- **Своя музыка**: положите mp3 в папку `music` рядом с игрой.

## Управление

| Клавиша | Действие |
|---|---|
| <kbd>W</kbd> <kbd>A</kbd> <kbd>S</kbd> <kbd>D</kbd> | тяга |
| <kbd>Space</kbd> | форсаж |
| Мышь, левая и правая кнопка | прицел, огонь, ракета |
| <kbd>X</kbd> | варп-прыжок к прицелу |
| <kbd>C</kbd> / <kbd>B</kbd> | верфь / мостик |
| <kbd>Esc</kbd> | меню |

Начните с пункта «Тренировочный ангар». Все клавиши, корабли, враги и игра вдвоём описаны в [руководстве](docs/guide.md).

## Собрать самому

```bash
git clone https://github.com/drawinger-asaakyan/moonfleet
cd moonfleet
cargo run --release
```

Нужен свежий стабильный [Rust](https://rustup.rs). Сборка архивов, проверки и устройство кода: [для разработчиков](docs/development.md). Как устроена сеть: [coop-design.md](docs/coop-design.md).

## Лицензия

- **Код**: [MIT](LICENSE).
- **Картинки** в `art`, `assets` и `docs/media` под MIT не попадают: персонажи и фоны нарисованы генератором изображений ChatGPT. Подробности в [NOTICE.md](NOTICE.md).
- **Библиотеки**: [тексты лицензий](docs/THIRD_PARTY_LICENSES.txt).

Неофициальный бесплатный фанатский проект, вдохновлённый HighFleet и Warhammer 40,000. Не связан с Games Workshop, MicroProse и Konstantin Koshutin и не одобрен ими. Все товарные знаки принадлежат их владельцам.
