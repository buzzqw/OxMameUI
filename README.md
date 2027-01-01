# 🕹️ OxMameUI

**Your arcade collection, finally dressed for the occasion.**

OxMameUI is a fast, modern frontend for MAME on Linux and Windows, written in Rust with egui.
It scans your ROM sets, keeps your artwork close, launches games with the right
options, makes browsing tens of thousands of titles feel less like filing
taxes and more like walking into a very well-stocked arcade, and speaks
English, German, Spanish, Italian and Chinese.

No ROMs or MAME binaries are bundled. On Linux OxMameUI uses the MAME installed
from your distribution's package manager; on Windows the first setup can
download the official release for you. It finds MAME and the folders your files
are in, or makes a new folder. Add your ROMs and press Play.

📖 **New here? Read the [manual](docs/MANUAL.md)**: a step-by-step guide
with pictures, from an empty computer to the first game.

[![Release](https://img.shields.io/github/v/release/buzzqw/OxMameUI)](https://github.com/buzzqw/OxMameUI/releases)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue.svg)](LICENSE)

---

## ✨ Why you'll like it

- **Fast** — the library opens from a cache in under a second, and only the ROM
  files are read again when only they changed.
- **Ready in four steps** — a guided setup finds MAME (or downloads it on
  Windows; on Linux it shows the command for your distribution), makes or finds
  its folder, downloads the extras you choose and shows where to put the ROMs.
- **Good-looking** — dark, pure black and light colours, six accents, and pages
  tinted by the artwork of the game.
- **All of MAME** — options for every game or just one, controls, ROM checks and
  downloads of pictures and data files. On Windows it can also manage several
  downloaded MAME versions.
- **Speaks your language** — English, Deutsch, Español, Italiano and 中文,
  including interface, messages, setup, settings and dialogs. Every language
  is a single YAML file, so adding another needs no code and no rebuild.
- **Made for the sofa too** — keyboard, gamepad or arcade stick, with remappable
  gamepad buttons, a
  full-screen arcade mode on `F11` or with `oxmameui --arcade`, with wheel
  logos and videos of the games if you have them. Its list, picture, texts and sounds
  can be [arranged to your taste](docs/MANUAL.md#how-it-looks-sounds-and-is-left).

---

## 🖼️ A quick look

![Home](screenshot/Home.png)

| Library | Game page |
| --- | --- |
| ![Library](screenshot/Library.png) | ![Game page](screenshot/Game_Details.png) |

| Arcade mode | Settings |
| --- | --- |
| ![Arcade mode](screenshot/Arcade_Mode.png) | ![Settings](screenshot/Images_and_Data.png) |

The first setup:

![First setup](screenshot/Setup_Wizard.png)

More in [`screenshot/`](screenshot): ROM check, controls and all
MAME options.

---

## 🎯 What it does

### Find something to play

- **Home** picks up your last game and shows recent games, favourites, a random
  pick and suggestions by genre.
- The **library** is a picture grid or a table, sorted by title, maker, year,
  genre or status. Other versions of a game sit under the main one.
- Search looks at titles, set names, makers and years together: "cave 1997"
  finds what Cave released in 1997.
- Filter by collection, genre, maker, year, working games or CHD. **Games only**
  hides computers, consoles and tools; **Hide slot machines** hides gambling, and
  **Hide electronic pocket games** hides Game & Watch and similar games, and
  **Hide adult games** what the genre file marks as mature.
- **Untick genres** in the sidebar to leave them out of the list.
- **Your own filters**: `capcom c:fighter` lists the fighting games of Capcom,
  `-c:chess` leaves out a category and `-sf2` a game. Save them with a name and use
  them again; [the manual](docs/MANUAL.md#your-own-filters) has the details.
- **How many players?** `p:2` finds the games for two or more.
- **Software lists** show the cartridges, disks and tapes known to MAME and can start
  them directly.

### Pictures and information

- Snapshots, title screens, flyers, cabinets, marquees, PCBs and icons, from
  folders or straight from MAME EXTRAs packs such as `snap.zip`.
- Wheel logos in the list of arcade mode, from your own folder. None yet?
  `oxmameui --make-wheels` cuts them out of your title screens, or draws the title.
- Videos of the games in arcade mode and in the library, from your own folder. They need
  `ffmpeg` or `mpv`. In arcade mode they can fill the screen behind the list.
- No videos yet? **Make a video** lets MAME record the demo of a game, or of all the games
  you select, and what you recorded while playing can be used too. This needs `ffmpeg`.
  `oxmameui --make-videos` does it for the whole library.
- Each game has a page with overview, media, history and ROM status.
- Snapshots, titles, flyers and icons can be downloaded from the settings, and
  so can `catver.ini`, history, cheats and other data files.

### Run MAME your way

- **One MAME folder** for ROMs, saves, controls and pictures. The places in your
  `mame.ini` and `ui.ini` are read for you, and the two files are never changed.
- **Options** for all games or for one: display, picture, speed, sound,
  controls, launch, renderer and system drivers. **All MAME options** has the
  rest, with a search.
- **Keyboard** for four players: click a key, press the new one.
- **Gun games** can be aimed with the mouse or with the arrow keys.
- **BGFX** screen chains and **GLSL** shaders, as far as your MAME supports them.
- **Other MAME versions** can be downloaded beside the one you have on Windows;
  on Linux OxMameUI uses the MAME installed by your distribution and shows the
  package manager command for it.

### Check your ROMs

- Verify one game or all of them, pause, and export the results as text, CSV or
  HTML.
- **Find the right MAME version** compares your files with several MAME releases
  and shows which one fits best.

### Speak your language

- Choose **English**, **Deutsch**, **Español**, **Italiano** or **中文** in
  **Settings → Appearance → Language**.
- Interface, messages, notifications, statuses, the setup wizard, settings and
  dialogs are translated. Chinese automatically uses a CJK font installed on
  the system, or the font named by `OXMAMEUI_CJK_FONT`.
- Add another language by translating one YAML file and putting it in
  `~/.config/oxmameui/locales/` (also `~/.local/share/oxmameui/locales/`).
  OxMameUI picks it up at the next start without rebuilding. The format is
  described in [docs/LANGUAGES.md](docs/LANGUAGES.md).

---

## 🚀 Install

### AppImage (easy mode)

Grab the latest AppImage from
[GitHub Releases](https://github.com/buzzqw/OxMameUI/releases):

```bash
chmod +x OxMameUI-*.AppImage
./OxMameUI-*.AppImage
```

### Linux without AppImage

Unpack `OxMameUI-*-linux.tar.gz` and run `oxmameui`. It needs glibc 2.35 or
newer.

### Linux on ARM (experimental)

For 64-bit ARM, such as a Raspberry Pi 4 or 5 with a 64-bit system, take
`OxMameUI-*-aarch64.AppImage` or `OxMameUI-*-aarch64-linux.tar.gz`. They need glibc 2.35
or newer and have not been tried on real hardware yet: tell us how it goes in an
[issue](https://github.com/buzzqw/OxMameUI/issues).

### Native packages (Debian, Ubuntu, Fedora)

Native packages are attached to the same GitHub release:

- **Debian 13 (trixie):** `OxMameUI-*-amd64-debian13.deb`
  ```bash
  sudo apt install ./OxMameUI-*-amd64-debian13.deb
  ```
- **Ubuntu 26.04 LTS:** `OxMameUI-*-amd64-ubuntu26.04.deb`
  ```bash
  sudo apt install ./OxMameUI-*-amd64-ubuntu26.04.deb
  ```
- **Fedora 45:** `OxMameUI-*-x86_64-fedora45.rpm`
  ```bash
  sudo dnf install ./OxMameUI-*-x86_64-fedora45.rpm
  ```

The packages install the program, desktop entry, icons and man page, and
recommend the `mame` package from the distribution repository.

### MAME on Linux

Install MAME with your distribution's package manager before starting the first
setup. OxMameUI does not download a Linux MAME binary: it uses the one installed
on the system, and the wizard and **Settings → MAME & ROMs** show the command for
the detected distribution.

| Distribution | Install MAME |
| --- | --- |
| Debian / Ubuntu / Linux Mint | `sudo apt update && sudo apt install mame` |
| Fedora | `sudo dnf install mame` |
| openSUSE | `sudo zypper install mame` |
| Arch Linux / Manjaro | `sudo pacman -S mame` |
| Gentoo | `sudo emerge --ask games-emulation/mame` |

On Debian and Ubuntu the MAME program is usually installed as
`/usr/games/mame`; if it is not found automatically, choose it with **Choose
it…** in the wizard or in **Settings → MAME & ROMs**.

### Windows

Unpack `OxMameUI-*-windows.zip` and run `oxmameui.exe`. **Download MAME** in the
first setup gets the official release; a MAME you already have is found in
`C:\mame` and the program folders. The Windows build is new: so far it has been
tried under Wine only.

### Build from source

Requirements: Rust 1.88+, Git, CMake, `pkg-config`, a C/C++ toolchain, MAME
0.200+ and the usual X11/XCB/Wayland development libraries.

```bash
git clone https://github.com/buzzqw/OxMameUI.git
cd OxMameUI
cargo build --release --locked
./target/release/oxmameui
```

Notes for Debian/Ubuntu, Fedora, Arch Linux and FreeBSD are in the [installation guide](docs/INSTALL.md).

---

## 🕹️ First run in 30 seconds

1. Start OxMameUI. The setup looks for MAME. On Windows it can get the official
   release with **Download MAME**; on Linux install it first with the command
   shown in the wizard (see [MAME on Linux](#mame-on-linux)), then press
   **Look again**.
2. Choose the MAME folder. If you have none, `~/mame` is made for you with
   everything in it; if you do, its `mame.ini` says where things are.
3. Tick the pictures and data files you want, copy your ROMs in the `roms`
   folder and press **Finish**. The first scan takes longer: MAME has to list
   all its machines.
4. Pick a game, press **Play**, and try not to blame us for the next three hours
   disappearing.

No ROMs at hand? The manual lists some [free and legal ones to test
with](docs/MANUAL.md#free-roms-to-test-with), from the official MAME site.

The [manual](docs/MANUAL.md) covers each step, the settings worth changing and
what to do when a game does not start.

---

## ⌨️ Controls at a glance

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Search | `Ctrl+F` or `/` | — |
| Move between games | Arrows | Stick / D-pad |
| Move faster | `Page Up` / `Page Down` | LT / RT |
| Play | `Enter` | A |
| Open the game's page | `I` | Y |
| Favourite | `Space` | X |
| Back / clear search | `Esc` | B |
| Open arcade mode, or go back to the library | `F11` | Start |
| Leave arcade mode, as chosen in the settings | `Esc` | B |
| Previous / next list in arcade mode | `Shift+Tab` / `Tab` | LB / RB |
| Interface size | `Ctrl +` / `Ctrl −` | — |
| Select several games | `Ctrl` or `Shift` click | — |
| Show all shortcuts, except in arcade mode | `F1` | — |

### Where things are on Linux

- Settings: `~/.config/oxmameui/config.toml`
- Extra languages: `~/.config/oxmameui/locales/*.yaml`
- Downloads, data files and caches: `~/.local/share/oxmameui/`
- ROMs, saves and pictures: the **MAME folder** in Settings, `~/mame` for a new
  setup

---

## 🧰 Troubleshooting

**MAME not found?**
On Linux install MAME with your distribution's package manager (see
[MAME on Linux](#mame-on-linux)), then press **Look again** in the wizard or in
**Settings → MAME & ROMs**. On Windows choose **Download MAME** in the wizard or
set the path in **Settings → MAME & ROMs**.

**No games showing up?**
Check the ROM folder in settings, make sure the archives are `.zip` ROM sets,
remove the filters above the list and press **Refresh** in the Library toolbar.

**A download failed?**
Open the **Activity** tab for the error message; check your connection and
retry. Partial downloads are cleaned up automatically.

**No videos?**
Install `ffmpeg` or `mpv` and choose the folder of the videos in **Settings → Images &
data**. [The manual](docs/MANUAL.md#videos-of-the-games) has the details.

**Something looks off after changing settings?**
Use the reset button of that page. A damaged settings file is set aside, never
overwritten.

**A game does not start?**
Run the program from a terminal to see what MAME says, or see [When something does not work](docs/MANUAL.md#when-something-does-not-work)
in the manual.

---

## 🛠️ Development

```bash
# Install Rust and the libraries, then build (Debian, Fedora, Arch)
./install-dev.sh

# Build the program and the AppImage ("binary" or "appimage" for just one)
./build.sh

# Build the AppImage and tar.gz for 64-bit ARM Linux
./build.sh arm

# Build native packages for Debian 13, Ubuntu 26.04 LTS and Fedora 45
./build.sh packages

# Build everything a GitHub release needs (including .deb and .rpm), then publish it
./build.sh release
./create-github-release.sh

# Build and run
cargo run --release --locked

# Run the test suite
cargo test --locked

# Lint and format
cargo clippy --all-targets --locked
cargo fmt --all -- --check
```

The code is organised into a few friendly neighbourhoods:

```text
src/
├── app/            application state and frame loop
├── config/         atomic TOML configuration load/save
├── i18n.rs         YAML language loading and translation
├── mame/           scanner, launcher, downloads, ROM set check, versions
├── models/         games, properties, filters and config types
├── ui/
│   ├── redesign/   the interface: pages, widgets, gamepad focus
│   ├── components/ game options, all MAME options, verification
│   └── panels/     search, icons, history, software lists
└── utils/          ROM/CHD and zip helpers

assets/locales/     built-in languages as YAML (en, de, es, it, zh)
```

Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Keep it friendly and
keep the arcade running.

---

## ❤️ Support OxMameUI

OxMameUI is a spare-time project kept alive by curiosity and caffeine. If it
makes your arcade cabinet (or your desktop) happier:

- **PayPal** — [Donate to OxMameUI](https://www.paypal.com/cgi-bin/webscr?cmd=_donations&business=azanzani@gmail.com&item_name=Support+OxMameUI+Project)
- **Ko-fi** — [ko-fi.com/buzzqw](https://ko-fi.com/buzzqw)

AI tools lent a hand with the development.

Every contribution helps. Can't donate? A GitHub star works too — it helps
other arcade fans find the project. ⭐

---

## 📜 License

OxMameUI is free software under the [GNU General Public License, version 3](LICENSE).
The license does not cover what others made: the Aileron font (CC0), the cheat collection
of Pugsy in `tests/cheat.7z`, and the games seen in the screenshots, which belong to their
owners.

**Note**: OxMameUI is a MAME frontend, not MAME itself. It does not include
MAME or ROMs.
