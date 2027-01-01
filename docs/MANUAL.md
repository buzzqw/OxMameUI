# OxMameUI manual

How to set up OxMameUI so that games are found, start, and keep their saves.
To install the program itself, see [Installation](INSTALL.md).

- [What you need](#what-you-need)
- [Step by step: from nothing to the first game](#step-by-step-from-nothing-to-the-first-game)
- [Free ROMs to test with](#free-roms-to-test-with)
- [The MAME folder](#the-mame-folder)
- [If you already use MAME](#if-you-already-use-mame)
- [ROMs, CHDs and samples](#roms-chds-and-samples)
- [Pictures and data files](#pictures-and-data-files)
- [Options of the games](#options-of-the-games)
- [Controls](#controls)
- [Finding games in the library](#finding-games-in-the-library)
- [Your own filters](#your-own-filters)
- [Checking your ROMs](#checking-your-roms)
- [Other MAME versions](#other-mame-versions)
- [Backup and moving to another computer](#backup-and-moving-to-another-computer)
- [When something does not work](#when-something-does-not-work)

## What you need

1. **OxMameUI**, which shows your games and starts them.
2. **MAME**, the program that runs them. On Windows OxMameUI can download it; on Linux install it from your distribution.
3. **ROMs**, the files of the games. OxMameUI neither includes nor downloads
   any. They must fit your MAME version: a set made for a very old or a much newer MAME
   can have missing files. If you have none, the MAME project offers
   [free ones to test with](#free-roms-to-test-with) on its own site.

## Step by step: from nothing to the first game

About ten minutes, most of it waiting for downloads. The pictures were made on
Linux; on Windows only the parts that install MAME are different, because there OxMameUI
can download it.

### 1. Start OxMameUI

- **Windows:** unpack the zip and open `oxmameui.exe`.
- **Linux:** make the AppImage executable and open it, or unpack the `tar.gz` and run
  `oxmameui`:

![The unpacked program](../screenshot/manual/start-program.png)

The setup opens by itself when no MAME is configured:

![The first window](../screenshot/manual/start-window.png)

If it does not, press **Set up** on the Home page.

### 2. Get MAME

OxMameUI looks for MAME by itself. If there is none, you see this:

![Step 1, no MAME found](../screenshot/manual/setup-1-no-mame.png)

- **Windows:** press **Download MAME**. It gets the newest official release.
- **Linux:** install MAME with your distribution's package manager. The wizard
  shows the command for the detected distribution (for example
  `sudo pacman -S mame` on Arch or `sudo apt install mame` on Debian/Ubuntu),
  or see the table in the [README](../README.md#mame-on-linux). After installing
  it, press **Look again**.
- **Other Linux distributions:** install the `mame` package with the package
  manager of your distribution, then press **Look again**.
- **MAME in an unusual place:** press **Choose it…** and pick the program.

When the path is green, MAME works. Press **Next**.

![Step 1, MAME is ready](../screenshot/manual/setup-1-ready.png)

### 3. Choose the MAME folder

This folder will hold your ROMs, saves and pictures.

**If you never used MAME**, OxMameUI offers `mame` in your home folder. Press
**Change…** for another place, for example a larger disk, then **Next**. The folder is
made with everything in it.

![Step 2, a new folder](../screenshot/manual/setup-2-new-folder.png)

**If you already use MAME**, it offers the folder you have and lists the places it
read. Check that **ROMs** is right, then press **Next**. Nothing is moved.

![Step 2, a folder that exists](../screenshot/manual/setup-2-existing.png)

If more than one is listed, choose the one with your ROMs.

### 4. Choose pictures and data

Tick what you want and press **Next**. The downloads go on while you continue.

![Step 3, pictures and data](../screenshot/manual/setup-3-extras.png)

- **Genres** and **History** are small and worth having.
- **Snapshots** are the pictures of the games in the library. They are large, but they
  make the biggest difference.
- Snapshots and title screens need the 7-Zip command (`7z`). Without it they cannot be
  ticked; you can get them later in Settings.

### 5. Add your games

![Step 4, no games yet](../screenshot/manual/setup-4-no-games.png)

**Press Open the folder.** Your file manager opens on the `roms` folder.

**Copy your ROMs in it.** Leave them zipped and do not rename them.

**No ROMs yet?** Press **Get free test games…**. It opens the page of the MAME project
with games that are free for non-commercial use. Download one there and copy it in the
folder.

More about them in [Free ROMs to test with](#free-roms-to-test-with).

![The roms folder with some games](../screenshot/manual/roms-folder.png)

**Come back to the setup.** The number of files goes up by itself.

![Step 4, games found](../screenshot/manual/setup-4-games.png)

If your ROMs are already somewhere else, press **Use another folder…** instead. They do
not need to be moved.

Press **Finish**. The first scan asks MAME for all its machines and can take a minute;
the next starts are much faster.

### 6. Play

The Home page shows your games. Press **Play**.

![Home](../screenshot/manual/home.png)

In the game, press `5` to insert a coin and `1` to start:

![Insert a coin, then play](../screenshot/manual/playing.png)

The arrows move, and `Ctrl`,
`Alt` and `Space` are the first three buttons. `Esc` goes back to OxMameUI.

### 7. Find your way in the library

![Library](../screenshot/manual/library.png)

- On the left: collections, filters and genres.
- In the middle: your games. One click selects a game, a double click plays it.
- On the right: the chosen game, with **Play**, **Options** and **Details**.
- After adding new ROMs, press the round arrow at the top (**Refresh**).

That is all you need to play. The rest of this manual explains the settings.

## Free ROMs to test with

You do not need a collection to check that everything works. The MAME project offers
some games for free download, with the permission of their owners, for
**non-commercial use**: **[ROMs for Free Download](https://www.mamedev.org/roms/)**.

Start with **Robby Roto**: it is played with a joystick or the arrows and needs no
other files.

| Game | Set | Controls | Notes |
| --- | --- | --- | --- |
| [The Adventures of Robby Roto!](https://www.mamedev.org/roms/robby/) (1981) | `robby` | Joystick, 1 button | The best first test |
| [Super Tank](https://www.mamedev.org/roms/supertnk/) (1981) | `supertnk` | Joystick, 1 button | |
| [Alien Arena](https://www.mamedev.org/roms/alienar/) (1985) | `alienar` | Joystick, 2 buttons | |
| [Star Fire](https://www.mamedev.org/roms/starfire/) (1979) | `starfire` | Stick, 1 button | |
| [FAX](https://www.mamedev.org/roms/fax/) (1983) | `fax` | 4 buttons | A quiz: tests the buttons |
| [Victory](https://www.mamedev.org/roms/victory/) (1982) | `victory` | Dial, 4 buttons | Tests a dial or the mouse |
| [Looping](https://www.mamedev.org/roms/looping/) (1982) | `looping` | Joystick, 2 buttons | MAME marks its sound as imperfect |
| [Gridlee](https://www.mamedev.org/roms/gridlee/) (1983) | `gridlee` | Trackball, 1 button | Sound imperfect; some sounds need samples |

The page of the MAME project has more games.

**Get free test games…**, in the last step of the setup, opens that page. Then:

1. Open the page of a game, tick the box to accept non-commercial use and download the
   zip.
2. Copy it in the `roms` folder without unpacking or renaming it: `robby.zip`.
3. Press the round arrow (**Refresh**) in the Library and search for `robby`.
4. Open its page: *ROM & status* should say *Ready*. **Verify ROM** checks what is
   inside the zip against your MAME version.
5. Press **Play**, then `5` for a coin and `1` to start. Check picture, sound and
   controls, and leave with `Esc`.

If this game works, OxMameUI and MAME are set up correctly, and a problem with another
game is most likely in its own files. If it does not, see
[When something does not work](#when-something-does-not-work).

These ROMs may be distributed **only by the MAME site**. Do not put them on other sites
or bundle them with other software. For this reason OxMameUI neither includes nor
downloads them.

## The MAME folder

One folder holds what belongs to you: ROMs, saves, controls and pictures. A new one
is `~/mame` on Linux and `C:\Users\<name>\mame` on Windows, unless you choose
another. MAME runs in it, so saves always end up in the same place.

![A new MAME folder](../screenshot/manual/mame-folder.png)

| Folder | What goes in it | Who fills it |
| --- | --- | --- |
| `roms` | The games, as `.zip` or `.7z` | You |
| `samples` | Recorded sounds that a few old games need | You |
| `artwork` | Bezels and backgrounds for MAME | You |
| `ctrlr` | Controller maps for MAME | You |
| `software` | Loose cartridges, disks and tapes | You |
| `cheat` | Cheat files you already have | You |
| `snap`, `titles`, `flyers`, `icons` | Pictures for the library | OxMameUI, or you |
| `wheel`, `videosnaps` | Logos and videos of the games | OxMameUI, or you |
| `cfg` | Keys and settings changed inside a game | MAME |
| `nvram` | Memory of the machines, often with high scores | MAME |
| `sta` | Save states | MAME |
| `inp`, `diff`, `comments` | Recordings, changes to disk images, debugger notes | MAME |

Change it in **Settings → MAME & ROMs → MAME folder**. OxMameUI never moves files:
to change folder, copy your files to the new one first, then choose it. A place
that you had set outside the old folder stays as it is.

## If you already use MAME

OxMameUI looks for `mame.ini` beside the MAME program, beside your ROM folder, in
`~/mame`, in `~/.mame` and in `/etc/mame` (on Windows also in `C:\mame`). It reads:

- from `mame.ini`: ROMs, samples, artwork, controller maps, snapshots and saves;
- from `ui.ini`: titles, flyers, icons, cabinets, marquees, PCBs, history and genres.

A picture folder that is not named in either file is still found if it has the usual
name, such as `flyers`.

After that:

- **The places are those in OxMameUI's Settings.** Changing a folder in `mame.ini`
  later has no effect until you press **Read mame.ini again**, which replaces the
  places in Settings with those in the file.
- **The other options are still read by MAME from `mame.ini`**: sound latency,
  plugins, menu style and so on. An option that you set in OxMameUI wins.
- OxMameUI **never changes** `mame.ini` or `ui.ini`.

![The MAME folder and Read mame.ini again](../screenshot/manual/mame-ini.png)

If you come from an older OxMameUI, this happens once at the first start. Only the
places that were not set are filled in.

## ROMs, CHDs and samples

![MAME & ROMs](../screenshot/MAME_and_ROMs.png)

**Settings → MAME & ROMs**

- **ROMs:** the folder with the sets. Leave them zipped and do not rename them: MAME
  knows a game by its file name, such as `pacman.zip`.
- **CHDs:** disk images, needed by some games from the late 1990s on. Each one is in
  a folder named after its game, such as `kinst/kinst.chd`. If they are inside the
  ROM folder there is nothing to set.
- **Other MAME folders:** software ROMs and the folders of the saves. Leave them as
  the setup made them unless you have a reason.

Some games also need other files: a **BIOS** (`neogeo.zip` for Neo Geo games), the
**parent set** (`sf2.zip` for its other versions) or the **device files** of their
circuit boards (`namco51.zip` and `namco54.zip` for Galaga). Put them in the same
folder. Without them the game is listed under *Missing ROMs*, and *ROM & status* on its
page names the files to add.

After adding or removing ROMs, press the round arrow (**Refresh**) in the Library.

## Pictures and data files

![Images & data](../screenshot/manual/images-and-data.png)

**Settings → Images & data**. Each row shows what you have, with **Browse…** to use
your own files and a button to download those that are available.

**Game pictures.** Files have the name of the set: `pacman.png` for `pacman.zip`.
Packs such as `snap.zip` or `icons.zip` work without unpacking them. Cabinets,
marquees and PCBs have to be downloaded by hand from the linked pages.

**Data files** should fit your MAME version, so choose MAME first.

| File | What it gives |
| --- | --- |
| `catver.ini` | Genres. Without it the genre filter is empty |
| `history.xml` | The story of the game, on its page |
| `mameinfo.dat`, `command.dat`, `gameinit.dat` | Technical notes, special moves, first start instructions |
| Cheats | The cheat collection of Pugsy, as `cheat.7z`. With this folder set, cheats are on |
| `hiscore.dat` | High score notes on the page of a game |

To use a cheat, press `Tab` in the game, open **Cheat Options** and switch it on with
the right arrow. The entry is there only for games that have cheats. If you already have
a `cheat.7z`, choose its folder in **Settings → Images & data** instead.

To keep the high scores of games that do not save them by themselves, MAME's
`hiscore` plugin must also be on: write `-plugin hiscore` in **Extra MAME arguments**
(**Settings → Games → Game defaults → Launch**). OxMameUI does not pass its own `hiscore.dat` to the
plugin, which uses the one installed with MAME.

### Videos of the games

A short video can take the place of the snapshot, in arcade mode and in the preview beside
the library. It starts half a second after a game is chosen, or sooner if you choose so,
and stops when you move on, start a game or use another window.

1. Install `ffmpeg` or `mpv`. With both, `ffmpeg` is used. On Windows its folder has to be
   in the `PATH`.
2. In **Settings → Images & data → Videos** choose the folder. Files have the name of the
   set, such as `pacman.mp4`; `mkv`, `webm`, `avi`, `m4v`, `mov`, `flv` and `mpg` work too.
   They have to be loose files, not in an archive. A folder named `videosnaps` in the MAME
   folder is found when you open that page.

**Settings → Appearance → Videos of the games** has a switch for arcade mode, one for the
library, the wait before a video, and its sound, which is off at first, with the volume.
The sound is played by `ffplay`, which often comes with
`ffmpeg`, or by `mpv`. On a slow computer or on battery, turn off the videos of the library.

#### Make them yourself

With `ffmpeg` installed, OxMameUI can make the videos.

- **From the demo of a game:** right-click it and choose **Make a video**, or use the button
  in the **Media** tab of its page. MAME records what the machine shows by itself, from its
  thirtieth second on. It works in the background, without a window, and takes about ten
  seconds, longer for 3D games. The new video replaces the one you have.
- **For many games:** select them in the library with `Ctrl` or `Shift` click and press
  **Make videos**. Those that have a video keep it. **Activity** shows how far it is and can
  stop it.
- **From what you play:** in a game, press Left Ctrl + Left Shift + F12 to start a recording
  and again to end it. MAME leaves it beside the snapshots without compression: about a
  gigabyte for each minute. In **Settings → Images & data**, below **Videos**, choose the
  recordings and press **Compress and use**. A game that has a video is not ticked, as it
  would be replaced. **Delete the recordings after the conversion** removes each original
  once its new video was checked.

**Seconds to keep**, in the same place, is the length of the videos made in either way.
While a video is made, keep a few gigabytes free on the disk with the videos.
Some games have no demo, or one without sound.

To make the demo videos of every ready-to-play game from a terminal, use
`oxmameui --make-videos --quit-when-done`. Add set names such as
`oxmameui --make-videos pacman galaga` for just those games, or `--force` to
replace videos that already exist. It needs `ffmpeg` in the `PATH`; on a
computer without a display run it with `xvfb-run -a`. A whole library takes many hours:
close the window to stop, and give the same command later to go on with the games that
have no video yet.

## Options of the games

There are two levels:

1. **For all games:** **Settings → Games**. It has three pages: *Game defaults*,
   *Video & shaders* and *Performance*.
2. **For one game:** right-click it in the Library, or open its page and choose
   **Game options**. A game with its own options no longer follows those for all
   games, until you press **Reset to shared options**.

![Options of one game](../screenshot/manual/game-options.png)

A good starting point:

| You want | Set |
| --- | --- |
| Games in full screen | *Game defaults → Display* → **Full screen** |
| The look of an old screen | *Video & shaders*: video mode **BGFX** and a screen chain such as `crt-geom` |
| Fewer problems on old graphics cards | Video mode **OpenGL**, or **Software** if that fails too |
| No tearing | *Speed & sync* → **Wait for vertical sync** |
| Quicker response to the controls | *Speed & sync* → **Reduce input delay** |
| Sound without crackling | *Sound*: raise the delay a little |
| To continue where you stopped | *Launch* → **Resume where you left off**, for games that support it |

**Automatic MAME performance**, in *Performance*, allows MAME to skip frames on slow
computers and uses OpenGL when the video mode is Automatic.

**All MAME options** has everything else, with a search. The search box of the
Settings finds them too. For an option that is nowhere, use **Extra MAME arguments**:
it wins over all the other pages.

To give every game the look of an old screen, set **Video mode** and the screen chain
here:

![Video & shaders](../screenshot/manual/video.png)

More on screen effects: [BGFX and GLSL](BGFX_GLSL_INTEGRATION.md).

## Controls

There are two ways. Choose one to avoid surprises.

- **In MAME.** Start a game and press `Tab`, then open the input settings. MAME keeps
  the keys in the `cfg` folder.
![The menu of MAME](../screenshot/manual/mame-menu.png)

- **In OxMameUI.** Open **Settings → Controls**, turn on **Play with these
  keys**, click a key and press the new one. While it is on, these keys replace the
  general ones of MAME. **Use MAME's keys** undoes it. The same page has the
  **Gamepad** section, where each button of a gamepad or arcade stick can be assigned
  to an interface action or turned off.

![Controls](../screenshot/manual/controls.png)

**Gun games** can be aimed with the mouse or with the arrow keys, whichever you prefer:
both work at the same time. The left button shoots. To use the arrow keys alone, turn off
**Settings → Controls → Aim with the mouse**. Games are recognised by their genre, so get
the genres first.

Some gun games, such as *Terminator 2*, have to be calibrated. The first time they show
**Calibrate guns**: aim at each target and shoot at it. Pulling the trigger without aiming
saves a wrong calibration, and the game does not ask again: see
[When something does not work](#when-something-does-not-work).

Useful keys of MAME, if you have not changed them: `5` inserts a coin, `1` starts,
`P` pauses, `Tab` opens the menu, `Esc` quits.

The keys of OxMameUI itself are shown by `F1`, and those of arcade mode at the bottom of
its screen.

## Finding games in the library

MAME knows tens of thousands of machines. The library normally shows those whose
files you have.

![Collections and filters](../screenshot/manual/filters.png)

- **Games only** leaves out computers, consoles and tools.
- **Hide slot machines** leaves out gambling.
- **Hide electronic pocket games** leaves out Game & Watch, Tiger and other games with a
  fixed LCD picture or lamps, mostly in black and white. Game Boy and other consoles stay.
- **Hide adult games** leaves out what `catver.ini` marks as mature, in arcade mode too.
  Favourites and games you have played still show.
- **Working games only** leaves out what MAME cannot run properly yet.
- **Hide systems without ROMs** leaves out machines that need no files.
- **Genre:** click a name to see only that genre. Remove its tick to leave the genre out
  of the list; **Tick all** and **Untick all** change them together.
- Search for several things at once: `cave 1997`.

If a game is missing, remove the filters above the list first.

## Your own filters

The search box of the Library can also choose categories and leave games out:

| Typed | What is listed |
| --- | --- |
| `capcom 1992` | Games with all these words in title, set name, maker or year |
| `c:shooter` | Only this category. With more than one `c:`, any of them is enough |
| `-c:chess` | Everything but the categories that contain *chess* |
| `-chesspro` | Everything but the game with exactly this set name or title, and its versions |
| `-*chess*` | Everything but the games with *chess* in their set name or title |
| `p:2` | Games for at least two players |
| `-p:3` | Games for fewer than three players |
| `-c:"board game"` | Quotes keep words with spaces together |

They can be used together: `capcom c:fighter -sf2`. Categories are those of `catver.ini`,
in English, such as *Board Game / Chess Machine*; without that file `c:` is left aside.

To create a filter and keep it:

1. In the Library, type in the search box at the top, such as `-c:chess`. The list changes
   at once.
2. In the sidebar, under **My filters**, press **Save the current search…**. It is there
   only while something is typed in the search box.
3. Give it a name and press **Save**.

The filter is now listed under **My filters**.

- **Use it:** click its name. Click again to stop using it.
- **Change it:** use it, edit the text in the search box and press **Save the changes**. A
  `*` after the name means that there are changes to save.
- **Rename, delete or save as new:** press **…** beside its name.

A saved filter holds the text of the search box only, not the other switches. In arcade
mode each saved filter is a list of its own.

## Arcade mode

`F11`, or Start on a gamepad, opens and leaves a full-screen list made for a sofa or a
cabinet. `Tab`, or LB and RB, goes through the lists: all games, favourites, those played
lately, your own filters and the genres.

- **Look for a game:** just type, such as `street`. The titles that begin with it come
  first, then those that have it further on or in the maker, year or set name. Backspace
  deletes a letter; `Esc`, or B on a gamepad, ends the search and shows all games again,
  at the one you had found. The search goes through all games, whatever the list, and understands the same as
  [your own filters](#your-own-filters), such as `c:shooter`. While you type, the space bar
  writes a space instead of marking a favourite.
- **Favourites:** the space bar, or X on a gamepad, adds the highlighted game to your
  favourites or removes it. `F2`, or Y, shows only the favourites, and all games when
  pressed again.
- **Open it at the start:** choose **Arcade mode** in **Settings → Appearance → Start on**,
  or start the program with `oxmameui --arcade`. To start a game directly, as from a
  desktop shortcut, use `oxmameui --game pacman` with the name of the set.
- **When nobody plays:** after a minute it shows a game by chance every few seconds. Press
  Enter to play the one on the screen. **Arcade mode shows other games when it is left
  alone**, in **Settings → Arcade mode**, turns this off.
- **Logos instead of titles:** in **Settings → Images & data → Wheel logos** choose a folder
  with the cut-out logo of each game, such as the wheel folder of another front-end. One
  named `wheel` in the MAME folder is found when you open that page. Files
  have the name of the set: `pacman.png`. A game without a logo keeps its title. The `logo`
  pack of MAME is something else: it has the screens with the logo of the maker.
  `oxmameui --make-wheels --quit-when-done` makes logos of every ready-to-play game: cut
  out of its title screen if the background has one colour, else the title is drawn. Add
  set names for just those games. Logos that you have are never replaced; `--force` makes
  again only those that OxMameUI made. Some cut-outs show the wrong part of the screen:
  put your own picture in their place.
- **Videos:** see [Videos of the games](#videos-of-the-games).

### How it looks, sounds and is left

**Settings → Arcade mode** has all of this. **See it now** opens arcade mode, and `F11`
brings you back to the page. At first everything is as it was in earlier versions.
**Reset arcade mode** goes back to that, and keeps the sound file you chose.

- **List of games:** left, middle, right, or a wheel on either side. The chosen game stands
  on a colored bar or is larger than the others, from 100 to 200 %.
- **Picture:** beside the list, or on the full screen behind it. **Whole** leaves room around
  most games, black or in the colors of the theme; **filled** cuts off the edges, except for
  upright games on a wide screen. With the list in the middle the picture always has the
  full screen. Marquees are shown only beside the list.
- **Texts:** hide the name of the list and the number of games, the name, maker,
  year and genre of the game, or the keys at the bottom. What you type to look for a game is always shown.
- **Sounds:** choose a file of your own, such as the noise of an arcade. It is played again
  and again, by `ffplay` or `mpv`, and stops during a game and behind other windows. It and
  the videos have a volume each.
- **Esc, or B on a gamepad:** goes to the library, closes OxMameUI, or shows a menu to do
  either or to shut down the computer. `F11`, or Start, always goes to the library, so the
  settings stay within reach. `Esc` does nothing for a moment after a game, as it may be the
  one that ended it. On Linux shutting down needs systemd.

## Checking your ROMs

![Check game files](../screenshot/Verification.png)

**Verification → Check game files** compares your files with what your MAME expects.
It lists the games with problems and the files they lack, and can save the results as
text, CSV or HTML.

The page of a game shows the result of its last check, also after a restart. When its files,
the ROM folders or MAME change, the game counts as not verified until it is checked again.
The list of the files at fault is not kept: save it if you need it.

If many sets are incomplete, the collection was probably made for another version.
**Verification → Find the right MAME version** compares it with several releases and
shows the one that fits best. On Windows it can also download that version; on
Linux install the matching MAME with your distribution's package manager.

![Find the right MAME version](../screenshot/manual/find-version.png)

## Other MAME versions

**On Linux** OxMameUI does not download or manage MAME versions: it uses the MAME
installed by your distribution, which also updates it. **Settings → MAME & ROMs → Other
MAME versions** only shows the command to install it on Debian/Ubuntu/Mint, Fedora,
openSUSE, Arch/Manjaro and Gentoo:

![The commands to install MAME on Linux](../screenshot/manual/other-versions.png)

**On Windows** the same section downloads a version and selects it. Any MAME that is
already on the computer is left alone, and so are your saves: they are in the MAME
folder, not with the program. Removing a downloaded version deletes only that program.

Save states usually work only with the version that made them.

## Backup and moving to another computer

Copy these two:

| | Linux | Windows |
| --- | --- | --- |
| ROMs, saves, pictures | the MAME folder, `~/mame` | the MAME folder, `C:\Users\<name>\mame` |
| Settings, favourites, play counts | `~/.config/oxmameui/` | `%APPDATA%\oxmameui\` |

Downloads, data files and the saved scan are in `~/.local/share/oxmameui/` on Linux
and in `%APPDATA%\oxmameui\` on Windows. They can be downloaded or made again.

If the new computer has other folders, set them again in **Settings → MAME & ROMs**.

## When something does not work

**“MAME not found”.** Run `mame -version` in a terminal. If it answers, choose that
program in **Settings → MAME & ROMs**. If not, MAME itself needs to be installed.

**No games.** Check that the dot beside **ROMs** is green, that the folder has `.zip`
files with their original names, then press **Refresh**. Remove the filters.

**A game does not start.** Try a [free test ROM](#free-roms-to-test-with) first: if that
works, the problem is in the files of the other game. Open its page and look at *ROM & status*. The usual reasons
are a missing BIOS or parent set, a missing CHD, or a set for another MAME version.
The page names the files that are missing. When it says *Ready*, **Verify ROM** checks
what is inside them. Otherwise start OxMameUI from a terminal to read the message of MAME.

![ROM and status of a game](../screenshot/manual/rom-status.png)

**Black screen or a strange picture.** Set the video mode of that game to **OpenGL**.
If that helps, the screen effect was the problem.

**The shots of a gun game do not land in the sight.** Its calibration is wrong. Close the
game, open the `nvram` folder in the MAME folder and rename the folder with the set name of
the game, such as `term2`. The next time the game asks for the calibration again: aim at
each target and shoot. The guns of both players may have to be calibrated. The high scores
and credits of that game start again too; the renamed folder still has the old ones.

**Saves or high scores are gone.** Check the **MAME folder** and *Other MAME folders*:
the saves are in `cfg`, `nvram` and `sta` of the folder used when they were made.
Copy them to the current one while no game is running.

**A video does not play, or has no sound.** Check that `ffmpeg` or `mpv` is installed and
that the file has the name of the set. The sound is off until you tick **Sound of the
videos** in **Settings → Appearance**. See [Videos of the games](#videos-of-the-games).

**A download fails.** The reason is in **Activity**. Downloads need `curl`; snapshots,
title screens and `mameinfo.dat` need `7z`.

![Activity](../screenshot/manual/activity.png)

**No genres.** Download `catver.ini` in **Settings → Images & data**.

**Start again from the beginning.** Close OxMameUI and rename `config.toml` in the
settings folder. The setup opens at the next start. ROMs and saves are not touched.
