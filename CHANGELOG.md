# OxMameUI Changelog

Notable changes are recorded here. Dates for tagged releases follow the Git tag dates.

## [Unreleased]

## [1.0.39] - 2027-01-01

### Added

- **Settings → Arcade mode**, a page of its own. Nothing changes until you choose
  something else there, and **See it now** shows the result:
  - **List of games:** on the left, in the middle, on the right, or bent like a wheel
    on either side. The chosen game can be enlarged, up to twice its size, instead of
    standing on a colored bar.
  - **Picture:** the video or snapshot can fill the screen behind the list, whole or
    cut to fit, with black or the colors of the theme around it.
  - **Texts:** the name of the list with the number of games, the name, maker, year and
    genre of the game, and the keys at the bottom can be hidden.
  - **Sounds:** a sound file of your own can play in the background, with its own volume.
  - **Esc, or B on a gamepad,** can go to the library, close OxMameUI, or show a menu
    that can also shut down the computer. `F11` always goes to the library.
- The volume of the videos and the wait before they start can be chosen.

### Changed

- The switches for videos in arcade mode and for showing other games when it is left
  alone are on the new page.

### Fixed

- A search typed or cleared just before closing the window is no longer forgotten.
- The Esc that ends a game no longer leaves arcade mode as well.
- `F1` in arcade mode no longer keeps Esc and `F11` from working.
- `Ctrl+F` in arcade mode brings the window back to its size before the library opens.

### Security

- Updated `zbus` to 5.19.3 for RUSTSEC-2026-0752, a deadlock in D-Bus services on Linux.

## [1.0.33] - 2026-12-31

### Fixed

- Demo videos and converted recordings have the proportions of the real screen,
  which MAME is asked for. Before, games with unusual pixels, such as those of
  the Mega Play, came out much too wide or too narrow.
- Demo videos of games that change their resolution, such as Golden Axe: The
  Revenge of Death Adder, are no longer cut off or left with a black band.

## [1.0.32] - 2026-12-31

### Fixed

- Demo videos of machines drawn as artwork, such as chess computers, no longer
  fail with "It took too long". Their huge pictures are recorded at a smaller
  size, which also needs far less space on the disk.

## [1.0.31] - 2026-12-30

### Added

- **Command line video batches:** `oxmameui --make-videos [SET...]` makes the
  demo video of every ready-to-play game, or of the named sets. `--force`
  replaces videos that already exist and `--quit-when-done` closes the window
  when the batch has finished.
- **Wheel logos made from the title screens:** `oxmameui --make-wheels [SET...]`
  cuts the logo of every ready-to-play game, or of the named sets, out of its
  title screen. Where that is not possible, it draws the title. Logos that came
  from elsewhere are never replaced; `--force` makes only its own again.

### Security

- Updated `zbus` and `zvariant`, used to talk to the desktop on Linux, for
  RUSTSEC-2026-0740 and RUSTSEC-2026-0741.

## [1.0.28] - 2026-12-30

### Added

- `--game <set>` starts a game directly once the library is ready, for desktop
  shortcuts and cabinet scripts.
- A game can use one of the other configured MAME copies through
  `game_preferred_mame` in the settings.
- Software list entries can be started directly from their table with the
  **Play** button.
- Gamepad and arcade-stick buttons can be assigned to interface actions in
  **Settings → Controls**.
- **Check for updates** in **Settings → Appearance** reports a newer OxMameUI
  or MAME release.
- Downloaded files are checked against published SHA-256 digests where the
  source provides one (GitHub MAME releases and the pinned cheat packs).

### Changed

- The library keeps the lower-case texts of the games once, so searching, quick
  search, arcade mode and sorting no longer rebuild them on every keystroke or
  filter change.
- The startup cache is read and fingerprinted on a background thread, so the
  window appears immediately.
- History and the other DAT files are parsed off the interface and each file is
  indexed once instead of being read again for every game.
- Downloaded MAME copies are sized in the background when the settings page
  opens.
- Settings are written on a background thread; only the newest pending write is
  kept, and it is flushed when the program closes.

### Fixed

- The startup cache now notices folders used as uncompressed ROM sets, so
  adding or removing them rescans the library instead of reusing a stale cache.
- Artwork and support archives are extracted with per-file and total size limits.

### Removed

- Legacy settings that no longer controlled anything (`show_filters`,
  `use_mame_audit`, `assume_merged_sets`, `selected_rom`, `mame_audit_times`,
  `last_directories`) are dropped silently from older configuration files.

## [1.0.25] - 2026-12-29

### Added

- Typing in arcade mode looks for games: `street` shows only those. `Esc` or deleting the
  letters brings all games back.
- `F2`, or Y on a gamepad, shows the favorites in arcade mode, and all games again. The
  hints at the bottom say what the space bar does: add to or remove from the favorites.
- **Hide adult games** in the library leaves out what `catver.ini` marks as mature, in
  arcade mode too.
- The results of the ROM check are kept for the next start. A game has to be checked again
  only when its files, the ROM folders or MAME change.

### Changed

- **Get free test games…** in the setup opens the page of the MAME project instead of
  downloading the games, which may be distributed by that site only.

### Fixed

- CHDs in a folder of their own, chosen in **Settings → MAME & ROMs → CHDs**, are found.
  Before, their games were listed as missing a CHD, though MAME could start them.
- Arcade mode and the suggestions of the Home page have one version of a game whose main
  set is not ready, such as *Street Fighter III 3rd Strike (NO CD)* without the CHD.

## [1.0.24] - 2026-12-28

There is no 1.0.23.

### Added

- Arcade mode shows the logo of a game instead of its title, from a folder with wheel logos
  chosen in **Settings → Images & data**. A game without a logo keeps its title.
- Videos of the games take the place of the snapshot in arcade mode and in the preview of
  the library, half a second after a game is chosen. They need `ffmpeg` or `mpv` and a
  folder with a video for each game. Their sound is off until it is turned on in
  **Settings → Appearance**.
- OxMameUI can make these videos. **Make a video**, with a right click on a game or on its
  page, lets MAME record the demo in the background; with several games selected, **Make
  videos** does it for those without one. It needs `ffmpeg`.
- Videos recorded while playing, with Left Ctrl + Left Shift + F12 in MAME, are listed in
  **Settings → Images & data**. They can be made small and used, and the large originals
  deleted.

### Security

- `serde_json` and `zbus` are updated to versions without known vulnerabilities.

### Packaging

- AppImage and tar.gz for 64-bit ARM Linux, still experimental. They were added to the
  1.0.22 release too.

## [1.0.22] - 2026-12-28

### Added

- `oxmameui --arcade` opens arcade mode at once; **Settings → Appearance → Start on** can
  make it the usual start. `--help` and `--version` are understood too.
- Left alone for a minute, arcade mode shows other games by itself. It can be turned off in
  **Settings → Appearance**.
- Saved filters are lists of arcade mode.
- `p:2` in the search box finds games for at least two players, `-p:3` those for fewer
  than three.
- The page of a game tells how many can play and how long you have played it.

### Changed

- OxMameUI is released under the GNU General Public License, version 3.
- An option that is not known is refused instead of ignored.
- The machines are read from MAME once again after the update, to learn the players.

## [1.0.20] - 2026-12-28

### Added

- The search box of the library understands categories (`c:shooter`), and leaves out
  categories (`-c:chess`), single games (`-chesspro`) and names (`-*chess*`).
- Searches can be saved as filters with a name, used again, changed, renamed and deleted.
- Every genre in the sidebar has a tick: without it, its games are not listed.
- **Hide electronic pocket games** leaves out Game & Watch, Tiger and similar games.
- Gun games can be aimed with the mouse as well as with the arrow keys. It can be turned
  off in **Settings → Controls**.

### Fixed

- A version of another genre than its parent is now listed in its own genre. Before, about
  a hundred of them could not be found there.

## [1.0.19] - 2026-12-28

### Added

- The last step of the setup can download a few free games from the official MAME
  site, after accepting their conditions, to check that everything works.
- The manual links to ROMs that can be downloaded for free from the official MAME
  site, with the steps to check that everything works.

### Fixed

- The pictures of the manual no longer show the MAME download on Linux, which was
  removed in 1.0.16, and the manual tells Linux and Windows apart where MAME is
  installed.

## [1.0.16] - 2026-12-27

### Changed

- On Linux, MAME is now installed and updated with the distribution's package
  manager. The first setup shows the command for the detected distribution and
  **Settings → MAME & ROMs** lists commands for Debian/Ubuntu/Mint, Fedora,
  openSUSE, Arch/Manjaro and Gentoo.
- Automatic MAME download is available on Windows only. The Arch Linux package
  downloader on Linux was removed because its binary needed Arch libraries that
  are not present on other distributions.
- The README, installation guide and manual document MAME installation on each
  supported Linux distribution.
- The ROM version check still compares against MAME releases, but on Linux it no
  longer offers to download MAME.

### Fixed

- Downloading MAME on Linux no longer fails with missing shared libraries such
  as `libutf8proc.so.3` on Debian, Ubuntu, Fedora, openSUSE or other systems.

### Packaging

- Native build packages: `.deb` for Debian 13 and Ubuntu 26.04 LTS, and `.rpm`
  for Fedora 45, built in their own distribution containers and included by
  `./build.sh release`.

## [1.0.15] - 2026-12-27

### Added

- The interface and messages can be shown in English, German, Italian, Spanish
  and Chinese, chosen in Settings → Appearance → Language.
- Every language is a YAML file: adding or fixing one in `~/.config/oxmameui/locales/`
  is enough, without rebuilding. See `docs/LANGUAGES.md`.
- Chinese text falls back to a CJK font installed on the system, or to the font
  named by `OXMAMEUI_CJK_FONT`.

## [1.0.14] - 2026-12-26

### Added

- A new icon: the joystick of an ox.

### Changed

- The text is set in Aileron, a font in the public domain (CC0).
- Starting games, reading the machines of MAME, looking for ROMs, checking files, the
  settings, icons and genres have new code. Settings saved before are still read.
- The check of all games runs several at once.

### Fixed

- Histories keep characters such as `&` and quotation marks.
- The command shown for a game is split and quoted just as it is run.

## [1.0.13] - 2026-12-26

### Changed

- The manual has a picture for every step.

### Fixed

- A game is no longer *Ready* when the BIOS, parent set or device files it needs are
  missing, such as `namco51.zip` for Galaga. Its page names the files to add.
- A few computers and consoles whose ROMs are all there are no longer *Missing*.
- The cheats download gets the complete collection of Pugsy, for over 40,000 machines.
  The old one had 71, with Chinese texts. Download it again to replace it.

## [1.0.10] - 2026-12-26

### Added

- The manual has a step-by-step guide with pictures.

### Fixed

- The first scan no longer ends with **Load failed** when MAME had already listed its
  machines before a ROM folder was chosen.
- Genres downloaded during the setup are shown at once, not after another scan.

## [1.0.9] - 2026-12-26

### Added

- A guided setup in four steps: MAME, its folder, pictures and data, ROMs. Without a
  MAME folder it makes one, `mame` in your home folder unless you choose another,
  with the folders for ROMs, saves, controls and pictures inside.
- If you already have a MAME, its `mame.ini` and `ui.ini` say where your files are.
  The setup shows those places before using them, and never changes the two files.
- **MAME folder** in Settings → MAME & ROMs, with **Read mame.ini again**. An
  existing configuration gets its MAME folder at the next start, and only the
  places that were not set yet.
- A [manual](docs/MANUAL.md).
- **Download MAME** in the first window gets the newest version with one click, on
  Windows too, where the official releases can now be installed and changed from
  Settings → MAME & ROMs.
- The settings search also finds the single MAME options and the pages of the game
  options.

### Changed

- MAME always runs in the MAME folder. Settings, high scores and saves no longer
  depend on where OxMameUI was started from.
- The artwork and controller folders are added to those that came with MAME instead
  of replacing them.
- A downloaded MAME is kept only if it starts on this computer; otherwise the
  message says what is missing.

### Fixed

- BGFX screen effects work when `mame.ini` lists more than one BGFX folder, as the
  one of Arch Linux does. MAME gave BGFX up without a message.
- The version of a MAME that was just installed on Arch Linux is recognised. Its first
  start prints other text before it, and data files could not be downloaded.
- `hiscore.dat` is described as what it is: notes on the page of a game. MAME saves
  high scores with its own copy.
- **Do not save** for NVRAM no longer prevents games from starting, and the option
  `-offscreen_reload`, which current MAME refuses, is gone.

### Removed

- Recipes for Arch, Debian and RPM packages. The packages are the AppImage and the
  tar.gz for Linux and the zip for Windows.

## [1.0.8] - 2026-12-26

### Fixed

- After a scan, the message says how many games are ready to play, the same number
  as in the library, and not how many machines MAME can emulate. Activity shows
  both.
- Running the tests no longer replaces the startup cache of the installed program.

## [1.0.7] - 2026-12-26

### Fixed

- The game's page shows how many times it was played; it always said 0.
- The **Browse** buttons in **All MAME options** no longer end outside the window.

### Changed

- README and folder guide rewritten for the current interface, with new
  screenshots.

### Removed

- Old demos and shader files that the program never used, and MAME settings files
  that had ended up in the repository.

## [1.0.6] - 2026-12-26

### Added

- **All MAME options** in Settings → Game defaults: recording, vector screens,
  input devices, plugins, scripts, network and the rest, with a search.
- **Other MAME folders** in Settings → MAME & ROMs, for saves, controls, NVRAM and
  software, and a switch for notifications in Appearance.

### Changed

- When only ROM files or folders changed, the library reads just those. MAME is
  asked for its list of machines again only when MAME or the category file is
  another one. **Rebuild now** in Settings still reads everything.
- The library opens faster and keeps one copy of the game list in memory, not
  three.
- **Working games only** is remembered between sessions.

### Fixed

- The counts follow **Working games only**, and the number above the list agrees
  with the one beside the collection.
- **Ready to play** no longer lists or counts clones whose ROMs are missing.
- **Refresh** notices that MAME itself was updated.

### Removed

- The old **Dock** and **Classic** interfaces, with their themes, the fuzzy,
  regex and full-text searches, the hidden categories and the CPU, device and
  sound filters. Their settings are ignored; everything else is kept.
- The "Virtual scrolling" switch, which did nothing: the library always draws only
  the visible rows.
- About 19,000 lines of code, and the `tantivy`, `egui_dock`, `fuzzy-matcher`,
  `thiserror` and `lazy_static` dependencies.

## [1.0.5] - 2026-12-26

The version now follows the number shown in the application: `1.0.<commits>`.

### Added

- **Windows program**, built from Linux by `./build.sh windows`. It looks for MAME
  where Windows users keep it and opens no console windows. MAME itself comes
  from mamedev.org: the automatic installer is for Linux only.
- A plain Linux `tar.gz` beside the AppImage, and `./build.sh release`, which
  makes every file of a GitHub release.
- `build.sh` builds the program and the AppImage of the current checkout, using a
  container for the AppImage when the system's glibc is too new. It also adds the
  program to the applications menu.
- **Home page**: pick up the last game, keep playing, favorites, a random pick
  and a row of suggestions per genre. Settings → Appearance can start on the
  library instead.
- **Picture grid** in the library, with screens, title screens or flyers in
  three sizes and Play and the star on hover. The table is one click away.
- **Games only** filter, on by default, that leaves out computers, consoles,
  tools and the like, **Hide slot machines**, **Working games only**, a maker filter,
  the **Played** collection and a random game button.
- The top bar shows the **OxMameUI version**, `1.0.` and the number of commits
  behind the build.
- **Search from any screen** in the top bar, with pictures of the best matches
  while typing. "pacman" also finds "Pac-Man".
- **Arcade mode** (`F11`): a full-screen game chooser for the sofa or a cabinet.
- **Gamepads and arcade sticks** drive the whole modern interface. They need
  libudev on Linux, which the packages now ask for.
- **Colors from the games**: the side panel, the game page, Home and arcade mode
  take the color of the game's picture. Settings → Appearance has a pure black
  theme, six main colors and a switch for the short animations.
- Previous and next game on the game page, the list of keys (`F1`), the MAME
  version in the top bar and the software lists in the modern interface.
- Calmer look: one main color for actions and selections, green and red only for
  status, no column rules, and drawn title cards for games without a picture.
- **Game options redesigned.** The editor opens centered at a size that suits
  the window, with eight short pages, aligned rows, a fixed footer and a button
  that returns to the shared options. Cheats, rewind, resume, skipping the
  information screen and the debugging switches can now be set here per game.
- **More game options reach MAME.** Gamma, brightness, contrast, scaling, fixed
  scale, overlay effect, view, monitor sync, audio delay, PulseAudio and
  PortAudio, OpenGL and GLSL options were saved but never passed on. Switching
  off proportions, samples, sleep or "start maximized" now also works, and a
  180° rotation is no longer a 90° one.
- Controls that had no effect were removed from the editor: Size, Refresh,
  Select Effect, triple buffering, the second frame-skipping group and the
  full-screen color sliders. The GLSL presets, which named files that do not
  exist, are gone too; the shader slots remain.
- mameinfo.dat is downloaded from its author's new home on GitHub, in the version nearest to the active MAME. MAMEinfo, command and gameinit texts now belong to the exact set instead of one whose name starts the same way.
- **Parallel downloads**: every data file and artwork pack has its own Download button, progress and outcome. Up to four of each kind run at once, the rest wait, and none of them locks the others or the library.
- **Genre filter** in the library sidebar, with counts for the open collection, a removable chip and a **Get genres** button when no catver.ini is set. A new catver.ini updates the loaded games in place instead of rescanning everything.
- **No more settings inside settings.** Edit in Settings → Games opens only the
  chosen page, without the same list of pages again. Everything about controls
  is in Settings → Controls and no longer also under Games.
- The `install*.sh` scripts set up a development environment and are now called
  `install-dev*.sh`.
- **Settings regrouped** into MAME & ROMs, Images & data, Games (defaults, video & shaders, performance), Controls and Appearance. Search results scroll to the right heading; the comparison with MAME versions moved to Verification → Find the right MAME version.
- The key editor shows Players 1 and 2 first, turns itself on when a key is changed and points out keys assigned twice.
- **Preview panel** beside the library on windows 1100 points or wider: marquee, snapshot, facts, Play, Favorite, Options and Details. A click highlights a game, a double click starts it; the Preview button turns the panel off and restores click-to-open.
- **Keyboard browsing** of the library: arrows, Page Up/Down, Home/End, Left/Right for clones, Enter to play (open the details when the preview is off) and `I` for details.
- Column headers sort the table, the library opens on the last used collection (Available the first time), and sorting a full MAME list allocates far less.
- Clearer Activity and Verification screens (restarting a running check now asks first), and a game page whose artwork uses the whole width.
- **Input settings / MAME keyboard defaults**: new Settings → Controls page and Controls page in the properties editor map P1–P4 directions, buttons 1–8, Start and Coin to MAME keycodes, grouped into one column per player (wrapping responsively on narrow windows). Clicking a key field and pressing the desired key assigns it directly (for example `A`); `Esc` cancels capture, and the small arrow menu remains for modifier keys and unbound controls. Enabled bindings are written to a managed `oxmameui.cfg` controller and launched with `-ctrlrpath … -ctrlr oxmameui`; disabling the option leaves MAME's own `default.cfg` untouched. Per-game overrides work through the same editor.
- **Cheat file and support-file paths**: Settings → Images & data now exposes **Cheat files folder**, hiscore.dat, catver.ini, history.xml, command.dat, gameinit.dat and mameinfo.dat, with version-aware one-click downloads for the active MAME release (CatVer, Gaming History, official hiscore.dat, gameinit/command, modern cheat XML pack). Downloaded paths are filled automatically and CatVer triggers a rescan; unavailable sources such as mameinfo.dat report a clear message.
- **Guided first-run setup**: a three-step modern setup window replaces the finder dialogs on first launch, with automatic MAME detection, browsing, ROM-folder selection, optional support-file shortcut and Start scanning.
- **Library productivity**: removable active-filter chips, Ctrl/Shift multi-selection with a bulk favorites bar, a Columns menu (Maker/Year/Set), selected-row highlight and cache badge.
- **Game detail tabs**: sticky Play/Favorite/Game options/Verify bar, Overview / Media / History / ROM & status tabs, explanatory ROM status including CHD/verification/last played, and an enlarged artwork preview.
- **Modern properties dialog grouping**: seven tabs are combined into Video, Screen & Audio, Controls and Launch & Advanced.
- **Settings search, reset buttons and save feedback**: searchable settings index, per-section reset actions, path validation dots, transient Saved badge and startup-cache management.
- **Activity center**: new Activity tab showing current scan, MAME download, support download, ROM check and verification tasks with progress/actions and a recent-activity history.
- **Installed MAME manager**: downloaded MAME copies are listed with disk usage and path plus Use/Remove actions; ROM set check now lists partial/missing sets and ROM counts for each checked version.
- **Modern light palette** in Settings → Appearance and keyboard shortcuts Enter (open details), Space (favorite), `/` (search), plus tooltips on primary controls.
- **Automatic MAME version installer** in Settings → MAME & ROMs: picks a release from the Arch Linux Archive (0.258–0.289), downloads it with progress, extracts it into OxMameUI's own data folder with a path-aware wrapper, selects it and reloads the library. The system MAME installation is untouched.
- **ROM set version check** in Verification → Find the right MAME version: reads CRC32s from the configured ROM ZIPs, compares them with cached official MAME driver data for several releases, shows progress while downloading/parsing data, ranks complete sets, matched ROMs and missing ROMs, highlights the best release and can download/use it in one click. The same page has a **Game previews, posters & artwork** section with one-click public downloads for Snapshots, Title screens, Flyers and Icons, saved directly into the configured MAME folders, plus source links for Cabinets, Marquees and PCB packs.
- **Startup cache**: the last completed MAME + ROM scan is saved atomically under the data folder and reused when the MAME executable, category file and ROM files have the same fingerprint. Any ROM addition, removal or replacement invalidates it; Refresh always rescans.
- **Game defaults page** in Settings with category buttons (video, audio, controller/input, screen, miscellaneous, OpenGL/BGFX/advanced, SDL) that open the full default-game editor, plus a summary of current defaults.
- **Game table interactions**: double-click launches the game; right-click opens a game-specific menu with Play, Open details, Controller & input, Audio, Video & display, Screen & refresh, All game options, favorites and Verify ROM. Single-click still opens details after the double-click window.
- **Automatic fallback icons**: games without an EXTRAs icon immediately show their own snapshot, title screen or marquee (then icon when it arrives), instead of a blank square.
- The modern full-window interface (Library, Game details, Verification, Settings) is now the default; the old dock-panel and classic-menu layouts remain opt-in with `ui_shell` in `config.toml`. One-time migration moves configurations still on the old dock default to the modern interface, while later legacy choices are remembered.
- The library has one slim toolbar with search, matching-game count, sorting by title/year/maker/status, and Refresh. Empty results offer **Clear search & filters**.
- Game details can open the per-game **Game options** editor and **Verify ROM** now verifies the selected game. `Esc` returns to the library.
- **Settings → Games → Video & shaders** edits MAME's default video mode and BGFX screen chain directly instead of only reporting them.
- Settings directories are grouped into three cards and rarely used artwork/data fields are collapsed.
- Artwork and icons are read straight from the packs of the MAME EXTRAs: `snap.zip`, `titles.zip`, `cabinets.zip`, `flyers.zip`, `marquees.zip`, `pcb.zip`, and `icons.zip`. A location may be the pack itself, the folder that holds it, or the folder it would be extracted to. A folder of per-game files still works as before.
- Categories are also read from a folder-format file such as the `category.ini` of the MAME EXTRAs, in addition to `catver.ini`.
- An interface size setting makes all text, lists and pictures larger, from Normal (100%) to Maximum (200%). It is in the redesign's Appearance settings, and a size chosen with Ctrl + or Ctrl − in any shell is now remembered.
- The redesign's search box matches the title, set name, manufacturer and year. Every word must be found, so "cave 1997" lists what Cave released in 1997.

### Changed

- The game table's manufacturer column is capped at 128 px on wide windows and labelled **MAKER**, giving the spare width to titles.
- The library search field moved from the narrow sidebar into the main toolbar, sidebar filters are compact, and the result count reflects the current collection and search.
- The modern game table scrollbar uses a subdued dark handle instead of a bright white bar.
- Artwork is read and decoded on a background thread, so a slow drive no longer freezes the window; the panel shows that an image is loading. Large images are scaled down, and the memory held by loaded artwork is bounded.
- Artwork that was missing is looked for again when its location is changed.
- The redesign library table no longer redraws continuously for machines without an icon, and falls back to a snapshot only once the icon is known to be missing.
- Updated the locked dependency graph for advisories published since v0.1.8: `zip` 9.7 (the newest series that supports Rust 1.88), `zstd`, `url`, and `rustix`, and replaced three yanked releases.
- Replaced the unmaintained `chrono` dependency with `time`; last-played timestamps are now stored in UTC.
- Recorded three maintenance-only advisory exceptions for the `zvariant` crates merged into `zbus` 6; see `docs/DEPENDENCY_REVIEW.md`.

### Fixed

- **The counts beside the collections are the games listed**, not every set with
  its clones; the tooltip gives both numbers.
- Without a category file **Games only** hid most of the library. Unknown machines
  now count as games, and slot machines can still be hidden.
- Arcade games that catver.ini files under "Misc." (coin pushers, darts, response
  games and others) are no longer hidden by **Games only**, and gambling boards
  are hidden with the slot machines.
- A clone whose parent is missing its CHD, or is hidden by a filter, has its own
  row. Before, it was counted but could not be reached.
- A set whose ROMs are all in its parent, BIOS or device sets is no longer
  reported as missing.
- Device and BIOS sets no longer appear among the games or in quick search.
- The window has its icon and name on Wayland.
- Running the test suite no longer overwrites the settings of the user.
- `Ctrl`/`Cmd`+`F` and `Esc` no longer risk freezing the window: the shortcut handler requested a repaint while holding egui's input lock. Repaint requests now happen after the input closure returns.
- A launch that MAME rejects is no longer silent: OxMameUI shows MAME's exit code and its own explanation, such as an unknown option or missing files. These failures are shown even when toast notifications are turned off.
- A run that does not exit successfully is no longer counted as a play.
- Play time is measured until MAME exits instead of until the window next redraws, and the window is woken when a game ends.
- A configuration file that this version cannot read in full no longer costs the rest of the settings. Settings missing from an older file take their defaults, an unreadable value resets only itself, and a damaged file keeps everything stored before the damage. Previously only paths and MAME executables survived.
- Before a file that could not be used exactly as written can be replaced, a copy is kept beside it as `config.toml.backup-<date>-<time>`, and a notice names the copy and the settings affected. This includes files written by another version with settings this one does not know.
- The configuration is written to a temporary file and renamed into place, so an interrupted save can no longer leave a partial file. A symbolic link and the file's permissions are preserved.
- A configuration file that cannot be read is moved aside instead of being silently replaced by default settings.
- Three Advanced MAME Settings options now pass the names MAME accepts: `-exit_after_playback`, `-artwork_crop`, and `-filter` replace `-exit_after`, `-crop`, and `-bilinear`, which MAME rejected as unknown. The artwork crop and filter rows moved to the Artwork and Video Options pages.
