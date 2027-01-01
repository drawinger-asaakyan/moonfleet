<p align="center"><img src="docs/media/cover.jpg" alt="Moonfleet" width="100%"></p>

<p align="center"><b>Heavy ship combat above an airless moon. Entirely in your terminal.</b><br><a href="README.md">Русский</a> · English</p>

![Fighting a wave of enemies](docs/media/battle.gif)

This is neither a video nor a separate window: the picture is made of terminal characters, eight pixels in each. Ships break apart module by module, explosions dig craters into real terrain, and tech-priests talk to you between waves.

**The game itself is in Russian only.**

## Download

| | Windows 10 and 11 | Linux x64 |
|---|---|---|
| **Archive** | [**moonfleet-windows.zip**](https://github.com/drawinger-asaakyan/moonfleet/releases/latest/download/moonfleet-windows.zip) | [**moonfleet-linux.tar.gz**](https://github.com/drawinger-asaakyan/moonfleet/releases/latest/download/moonfleet-linux.tar.gz) |
| **Run** | unpack, open `moonfleet.exe` | `tar xzf moonfleet-linux.tar.gz`<br>`./moonfleet/moonfleet` |
| **Terminal** | Windows Terminal | kitty, Ghostty, foot or Alacritty |

The window must be at least 100x30; a smaller font gives a sharper picture. If you see boxes instead of graphics, press <kbd>G</kbd>. The executable is not signed, so Windows SmartScreen may warn you; checksums are in the release.

## Features

| | |
|---|---|
| ![Laser](docs/media/laser.gif)<br>A laser that cuts ships in half | ![Warp](docs/media/warp.gif)<br>Warp jumps that tear reality |
| ![Shipyard](docs/media/yard.png)<br>A shipyard: build ships out of modules | ![Bridge](docs/media/bridge.png)<br>A bridge to walk around and talk to the crew |

- Seven ships, ten enemy types, twelve waves and a flagship.
- Two-player co-op over LAN or the internet, with no server. Windows and Linux can play together.
- A training hangar, and your own mp3 files as the soundtrack.

## Controls

| Key | Action |
|---|---|
| <kbd>W</kbd> <kbd>A</kbd> <kbd>S</kbd> <kbd>D</kbd> / <kbd>Space</kbd> | thrust / boost |
| Mouse, left and right button | aim, fire, missile |
| <kbd>X</kbd> | warp jump to the crosshair |
| <kbd>C</kbd> / <kbd>B</kbd> / <kbd>Esc</kbd> | shipyard / bridge / menu |

## Build

With a recent stable [Rust](https://rustup.rs): `cargo run --release`.

## License

The code is [MIT](LICENSE). The artwork was made with the ChatGPT image generator and is not covered by MIT, see [NOTICE.md](NOTICE.md).

An unofficial, free fan project inspired by HighFleet and Warhammer 40,000. Not affiliated with or endorsed by Games Workshop, MicroProse or Konstantin Koshutin. All trademarks belong to their owners.
