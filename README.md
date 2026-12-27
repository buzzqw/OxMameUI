# 🕹️ OxMameUI

**Your arcade collection, finally dressed for the occasion.**

OxMameUI is a fast, modern frontend for MAME on Linux and Windows, written in Rust with egui.
It scans your ROM sets, keeps your artwork close, launches games with the right
options, and makes browsing tens of thousands of titles feel less like filing
taxes and more like walking into a very well-stocked arcade.

No ROMs or MAME binaries are bundled. If you have a MAME, OxMameUI finds it and
reads where your files are; if you have none, the first setup downloads it and
makes the folders. Add your ROMs and press Play.

📖 **New here? Read the [manual](docs/MANUAL.md)**: a step-by-step guide
with pictures, from an empty computer to the first game.

---

## ✨ Why you'll like it

- **Fast** — the library opens from a cache in under a second, and only the ROM
  files are read again when only they changed.
- **Ready in four steps** — a guided setup gets MAME, makes or finds its folder,
  downloads the extras you choose and shows where to put the ROMs.
- **Good-looking** — dark, pure black and light colours, six accents, and pages
  tinted by the artwork of the game.
- **All of MAME** — options for every game or just one, controls, ROM checks,
  downloads of pictures and data files, and MAME version management.
- **Made for the sofa too** — keyboard, gamepad or arcade stick, with a
  full-screen arcade mode on `F11`.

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
  hides computers, consoles and tools; **Hide slot machines** hides gambling.
- **Software lists** show the cartridges, disks and tapes known to MAME.

### Pictures and information

- Snapshots, title screens, flyers, cabinets, marquees, PCBs and icons, from
  folders or straight from MAME EXTRAs packs such as `snap.zip`.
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
- **BGFX** screen chains and **GLSL** shaders, as far as your MAME supports them.
- **Other MAME versions** can be downloaded beside the one you have, which
  is left untouched, on Linux and Windows.

### Check your ROMs

- Verify one game or all of them, pause, and export the results as text, CSV or
  HTML.
- **Find the right MAME version** compares your files with several MAME releases
  and shows which one fits best.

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

1. Start OxMameUI. The setup finds MAME, or gets it with **Download MAME**.
2. Choose the MAME folder. If you have none, `~/mame` is made for you with
   everything in it; if you do, its `mame.ini` says where things are.
3. Tick the pictures and data files you want, copy your ROMs in the `roms`
   folder and press **Finish**. The first scan takes longer: MAME has to list
   all its machines.
4. Pick a game, press **Play**, and try not to blame us for the next three hours
   disappearing.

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
| Arcade mode | `F11` | Start |
| Previous / next list in arcade mode | `Shift+Tab` / `Tab` | LB / RB |
| Interface size | `Ctrl +` / `Ctrl −` | — |
| Select several games | `Ctrl` or `Shift` click | — |
| Show all shortcuts | `F1` | — |

### Languages

The interface and its messages are available in English, Deutsch, Español,
Italiano and 中文. Choose the language in **Settings → Appearance → Language**.
Every language is a single YAML file: to add another one, copy
`assets/locales/en.yaml`, translate its values and put the file in
`~/.config/oxmameui/locales/` (or `~/.local/share/oxmameui/locales/`). It is
picked up at the next start without rebuilding. See
[docs/LANGUAGES.md](docs/LANGUAGES.md) for the format and font notes.

### Where things are on Linux

- Settings: `~/.config/oxmameui/config.toml`
- Extra languages: `~/.config/oxmameui/locales/*.yaml`
- Downloads, other MAME versions and caches: `~/.local/share/oxmameui/`
- ROMs, saves and pictures: the **MAME folder** in Settings, `~/mame` for a new
  setup

---

## 🧰 Troubleshooting

**MAME not found?**
Install it, set its path or download it in **Settings → MAME & ROMs**.

**No games showing up?**
Check the ROM folder in settings, make sure the archives are `.zip` ROM sets,
remove the filters above the list and press **Refresh** in the Library toolbar.

**A download failed?**
Open the **Activity** tab for the error message; check your connection and
retry. Partial downloads are cleaned up automatically.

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

# Build everything a GitHub release needs, then publish it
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
├── mame/           scanner, launcher, downloads, ROM set check, versions
├── models/         games, properties, filters and config types
├── ui/
│   ├── redesign/   the interface: pages, widgets, gamepad focus
│   ├── components/ game options, all MAME options, verification
│   └── panels/     search, icons, history, software lists
└── utils/          ROM/CHD and zip helpers
```

Contributions are welcome: fork it, make a branch, add tests where it makes
sense, and open a pull request. Keep it friendly and keep the arcade running.

---

## ❤️ Support OxMameUI

OxMameUI is a spare-time project kept alive by curiosity and caffeine. If it
makes your arcade cabinet (or your desktop) happier:

- **PayPal** — [Donate to OxMameUI](https://www.paypal.com/cgi-bin/webscr?cmd=_donations&business=azanzani@gmail.com&item_name=Support+OxMameUI+Project)
- **Ko-fi** — [ko-fi.com/buzzqw](https://ko-fi.com/buzzqw)

Every contribution helps. Can't donate? A GitHub star works too — it helps
other arcade fans find the project. ⭐

---

**Note**: OxMameUI is a MAME frontend, not MAME itself. It does not include
MAME, ROMs or copyrighted game artwork.
