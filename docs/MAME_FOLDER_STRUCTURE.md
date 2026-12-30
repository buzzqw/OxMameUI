# MAME folders and files

The first setup makes a folder with everything in it, or reads the places from the
`mame.ini` and `ui.ini` of the MAME you have. Files do not have to be in one folder. Set only what you use: an empty path
follows MAME's own default, or is not used. Changes are saved immediately.

## Settings → MAME & ROMs

| Setting | What it is | Passed to MAME as |
| --- | --- | --- |
| MAME executable | The MAME program to run | — |
| MAME folder | Where MAME runs and finds `mame.ini` | `-homepath` |
| ROMs | One or more folders of `.zip` sets | `-rompath` |
| CHDs | Folder of the disk images | `-rompath` |
| Software ROMs | Sets of the software lists, in folders such as `a2600/` | `-rompath` |
| Software files | Loose cartridges, disks and tapes | `-swpath` |
| Controls (cfg) | What MAME remembers of each game | `-cfg_directory` |
| NVRAM | High scores and settings kept by the machines | `-nvram_directory` |
| Input recordings | Recorded games | `-input_directory` |
| Save states | Saved games | `-state_directory` |
| Disk changes (diff) | What was written to the disk images | `-diff_directory` |
| Comments | Debugger comments | `-comment_directory` |

A folder that MAME writes to must be writable by your user.

## Settings → Images & data

**Game pictures:** snapshots, title screens, flyers, cabinets, marquees, PCBs and
icons. Files are named after the set: `pacman.png` for `pacman.zip`. MAME EXTRAs
packs work without unpacking them: `snap.zip`, `titles.zip`, `flyers.zip`,
`cabinets.zip`, `marquees.zip`, `pcb.zip` and `icons.zip`. The path can be the
pack, the folder that holds it, or the unpacked folder.

**Wheel logos** are the cut-out logos shown in the list of arcade mode, named the same way
and kept in any folder or in `wheel.zip`. They are not in MAME EXTRAs: its `logo.zip` has
the screens with the logo of the maker. `oxmameui --make-wheels` makes them from your title
screens, but only into a folder: unpack a `wheel.zip` first.

**Videos** are named the same way, such as `pacman.mp4`, and are always loose files.
`ffmpeg` or `mpv` has to be installed to see them.

**Data files:** `catver.ini` (genres), `history.xml`, `mameinfo.dat`,
`command.dat`, `hiscore.dat`, `gameinit.dat` and cheats. Only `catver.ini`
changes the library: without it there are no genres. `category.ini` from MAME
EXTRAs works too.

**Software lists:** the `hash/` folder of MAME, passed as `-hashpath`. Without
one, the lists installed with MAME are used. The preview only looks for the files
of each title; it does not check what is in them.

## Example

```text
mame/
├── roms/
├── chds/
├── software-roms/
│   ├── a2600/
│   └── nes/
├── hash/
├── snap/
├── titles/
├── flyers/
├── cabinets/
├── marquees/
├── wheel/
├── videosnaps/
├── pcb/
├── icons/
├── cheat/
├── catver.ini
├── history.xml
└── mameinfo.dat
```

## Quick checks

- **ROMs not found:** check the name of the set and the ROMs folders.
- **CHD not found:** each one goes in a folder named after its set, inside the
  CHDs folder.
- **No genres:** choose a valid `catver.ini`.
- **No pictures:** compare the file name with the name of the set.
- **Saves are lost:** check that the folder exists and is writable.

See also [MAME's own documentation](https://docs.mamedev.org/initialsetup/directorystructure.html).
