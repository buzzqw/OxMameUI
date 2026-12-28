//! The folder where MAME keeps the user's files: ROMs, saves, pictures.
//!
//! A new user gets one with everything in it. Somebody who already has a MAME
//! keeps theirs: `mame.ini` and `ui.ini` say where things are, and those places
//! are copied once into OxMameUI's settings. The files are never written.

use crate::models::AppConfig;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Made in a new MAME folder.
const FOLDERS: [&str; 16] = [
    "roms", "artwork", "cfg", "cheat", "comments", "ctrlr", "diff", "flyers", "icons", "inp",
    "nvram", "samples", "snap", "software", "sta", "titles",
];

/// A setting of OxMameUI that holds a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Roms,
    Samples,
    Artwork,
    Controllers,
    Software,
    Cfg,
    Nvram,
    Input,
    State,
    Diff,
    Comments,
    Snapshots,
    Titles,
    Flyers,
    Icons,
    Cabinets,
    Marquees,
    Pcb,
    Cheats,
    Genres,
    History,
    MameInfo,
}

impl Slot {
    /// MAME writes there and makes the folder itself.
    fn is_saves(self) -> bool {
        matches!(
            self,
            Self::Cfg | Self::Nvram | Self::Input | Self::State | Self::Diff | Self::Comments
        )
    }

    /// Files for one MAME version, which OxMameUI can also download.
    fn is_data(self) -> bool {
        matches!(
            self,
            Self::Cheats | Self::Genres | Self::History | Self::MameInfo
        )
    }

    /// The setting, for all but the two that are lists.
    fn setting(self, config: &mut AppConfig) -> Option<&mut Option<PathBuf>> {
        Some(match self {
            Self::Roms | Self::Samples => return None,
            Self::Artwork => &mut config.artwork_path,
            Self::Controllers => &mut config.ctrlr_path,
            Self::Software => &mut config.sw_path,
            Self::Cfg => &mut config.cfg_path,
            Self::Nvram => &mut config.nvram_path,
            Self::Input => &mut config.input_path,
            Self::State => &mut config.state_path,
            Self::Diff => &mut config.diff_path,
            Self::Comments => &mut config.comment_path,
            Self::Snapshots => &mut config.snap_path,
            Self::Titles => &mut config.title_path,
            Self::Flyers => &mut config.flyer_path,
            Self::Icons => &mut config.icons_path,
            Self::Cabinets => &mut config.cabinet_path,
            Self::Marquees => &mut config.marquee_path,
            Self::Pcb => &mut config.pcb_path,
            Self::Cheats => &mut config.cheats_path,
            Self::Genres => &mut config.catver_ini_path,
            Self::History => &mut config.history_path,
            Self::MameInfo => &mut config.mameinfo_dat_path,
        })
    }

    fn current(self, config: &mut AppConfig) -> Option<PathBuf> {
        match self {
            Self::Roms => config.rom_paths.first().cloned(),
            Self::Samples => config.sample_paths.first().cloned(),
            _ => self.setting(config).and_then(|setting| setting.clone()),
        }
    }

    fn set(self, config: &mut AppConfig, paths: &[PathBuf]) {
        match self {
            Self::Roms => {
                config.rom_paths = paths.to_vec();
                config.rom_dirs = paths.to_vec();
            }
            Self::Samples => config.sample_paths = paths.to_vec(),
            _ => {
                if let Some(setting) = self.setting(config) {
                    *setting = paths.first().cloned();
                }
            }
        }
    }
}

/// Setting, name shown to the user, option of `mame.ini` or `ui.ini`, MAME's
/// default for it, and the file wanted in that folder, if not the folder.
const PLACES: [(Slot, &str, &str, &str, &str); 22] = [
    (Slot::Roms, "ROMs", "rompath", "roms", ""),
    (
        Slot::Snapshots,
        "Snapshots",
        "snapshot_directory",
        "snap",
        "",
    ),
    (
        Slot::Titles,
        "Title screens",
        "titles_directory",
        "titles",
        "",
    ),
    (Slot::Flyers, "Flyers", "flyers_directory", "flyers", ""),
    (Slot::Icons, "Icons", "icons_directory", "icons", ""),
    (
        Slot::Cabinets,
        "Cabinets",
        "cabinets_directory",
        "cabinets;cabdevs",
        "",
    ),
    (
        Slot::Marquees,
        "Marquees",
        "marquees_directory",
        "marquees",
        "",
    ),
    (Slot::Pcb, "PCB", "pcbs_directory", "pcb", ""),
    (Slot::Artwork, "Artwork", "artpath", "artwork", ""),
    (Slot::Samples, "Samples", "samplepath", "samples", ""),
    (Slot::Controllers, "Controllers", "ctrlrpath", "ctrlr", ""),
    (Slot::Software, "Software files", "swpath", "software", ""),
    (Slot::Cfg, "Controls (cfg)", "cfg_directory", "cfg", ""),
    (Slot::Nvram, "NVRAM", "nvram_directory", "nvram", ""),
    (Slot::State, "Save states", "state_directory", "sta", ""),
    (
        Slot::Input,
        "Input recordings",
        "input_directory",
        "inp",
        "",
    ),
    (Slot::Diff, "Disk changes", "diff_directory", "diff", ""),
    (
        Slot::Comments,
        "Comments",
        "comment_directory",
        "comments",
        "",
    ),
    (Slot::Cheats, "Cheats", "cheatpath", "cheat", ""),
    (
        Slot::Genres,
        "Genres",
        "categorypath",
        "folders;.",
        "catver.ini",
    ),
    (
        Slot::History,
        "History",
        "historypath",
        "history;dats;.",
        "history.xml",
    ),
    (
        Slot::MameInfo,
        "MAME info",
        "historypath",
        "history;dats;.",
        "mameinfo.dat",
    ),
];

/// A MAME that is already set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingSetup {
    /// Where MAME runs: relative places start here.
    pub folder: PathBuf,
    pub settings: PathBuf,
    /// There are ROMs or saves, not only the settings that MAME writes.
    pub in_use: bool,
}

/// One place read from a MAME setup.
#[derive(Debug, Clone)]
pub struct Place {
    slot: Slot,
    pub label: &'static str,
    pub paths: Vec<PathBuf>,
}

/// Which settings a set of places may replace.
#[derive(Clone, Copy)]
enum Replace<'a> {
    /// Only those that are empty.
    Unset,
    /// Also those in the MAME folder that is being left, unless a folder with
    /// something in it would give way to an empty one.
    Inside(&'a Path),
    /// All but the data files.
    All,
}

/// Where the settings files of this user's MAME are, the ones in use first.
pub fn find_setups(config: &AppConfig) -> Vec<ExistingSetup> {
    find_setups_in(config, home_folder().as_deref(), Path::new("/etc/mame"))
}

fn find_setups_in(config: &AppConfig, home: Option<&Path>, system: &Path) -> Vec<ExistingSetup> {
    let mut folders: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut add = |folder: &Path, settings: &Path| {
        let settings = settings.join("mame.ini");
        if settings.is_file() && folders.iter().all(|(_, known)| *known != settings) {
            folders.push((folder.to_path_buf(), settings));
        }
    };
    if let Some(mame) = config.mame_executables.get(config.selected_mame_index)
        && let Some(folder) = Path::new(&mame.path).parent()
        && !folder.as_os_str().is_empty()
    {
        add(folder, folder);
    }
    for folder in config.rom_paths.iter().filter_map(|path| path.parent()) {
        add(folder, folder);
    }
    if let Some(home) = home {
        add(&home.join("mame"), &home.join("mame"));
        add(&home.join(".mame"), &home.join(".mame"));
        // The settings of the system keep the files in `~/.mame`.
        add(&home.join(".mame"), system);
    }
    if cfg!(windows) {
        add(Path::new(r"C:\mame"), Path::new(r"C:\mame"));
    }
    let mut setups: Vec<ExistingSetup> = folders
        .into_iter()
        .map(|(folder, settings)| {
            let mut setup = ExistingSetup {
                folder,
                settings,
                in_use: false,
            };
            setup.in_use = read_places_in(&setup, home).iter().any(|place| {
                matches!(place.slot, Slot::Roms | Slot::Cfg | Slot::Nvram)
                    && place.paths.iter().any(|path| has_entries(path))
            });
            setup
        })
        .collect();
    setups.sort_by_key(|setup| !setup.in_use);
    setups
}

/// The setup in this folder, if it has a `mame.ini`.
pub fn setup_in(folder: &Path) -> Option<ExistingSetup> {
    let settings = folder.join("mame.ini");
    settings.is_file().then(|| ExistingSetup {
        folder: folder.to_path_buf(),
        settings,
        in_use: true,
    })
}

/// The settings MAME reads when it runs in this folder.
pub fn settings_for(folder: &Path, home: Option<&Path>) -> Option<PathBuf> {
    [
        Some(folder.join("mame.ini")),
        home.map(|home| home.join(".mame").join("mame.ini")),
        cfg!(unix).then(|| PathBuf::from("/etc/mame/mame.ini")),
    ]
    .into_iter()
    .flatten()
    .find(|settings| settings.is_file())
}

/// Where a MAME setup keeps things. Only what exists, but for the saves.
pub fn read_places(setup: &ExistingSetup) -> Vec<Place> {
    read_places_in(setup, home_folder().as_deref())
}

fn read_places_in(setup: &ExistingSetup, home: Option<&Path>) -> Vec<Place> {
    let folder = setup.folder.as_path();
    let mame = read_ini(&setup.settings);
    let text = |options: &HashMap<String, String>, name: &str, default: &str| {
        resolve(
            options.get(name).map_or(default, String::as_str),
            folder,
            home,
        )
    };
    let mut ui_folders = text(&mame, "inipath", "ini");
    ui_folders.push(folder.to_path_buf());
    ui_folders.extend(home.map(|home| home.join(".mame")));
    let ui = (ui_folders.iter())
        .map(|folder| folder.join("ui.ini"))
        .find(|path| path.is_file())
        .map(|path| read_ini(&path))
        .unwrap_or_default();

    PLACES
        .iter()
        .filter_map(|&(slot, label, name, default, file)| {
            let options = if mame.contains_key(name) { &mame } else { &ui };
            let mut paths = text(options, name, default);
            if slot.is_saves() {
                paths.truncate(1);
            } else if file.is_empty() {
                // Folders of the installed MAME are its own business.
                paths.retain(|path| path.is_dir() && !path.starts_with("/usr"));
            } else {
                paths.iter_mut().for_each(|path| path.push(file));
                paths.retain(|path| path.is_file());
            }
            // A cheat folder in OxMameUI's settings also turns cheats on.
            let off = slot == Slot::Cheats
                && (mame.get("cheat").map(String::as_str) != Some("1")
                    || !paths.first().is_some_and(|path| has_entries(path)));
            (!paths.is_empty() && !off).then_some(Place { slot, label, paths })
        })
        .collect()
}

/// `~/mame`, the folder offered to a new user.
pub fn default_folder() -> Option<PathBuf> {
    home_folder().map(|home| home.join("mame"))
}

/// Make a MAME folder with everything MAME and OxMameUI need in it, and use it.
pub fn create(folder: &Path, config: &mut AppConfig) -> std::io::Result<()> {
    make_folders(folder)?;
    let old = config.home_path.clone();
    adopt_places(folder, config, old.as_deref());
    Ok(())
}

fn make_folders(folder: &Path) -> std::io::Result<()> {
    if !folder.is_absolute() {
        return Err(std::io::Error::other("the folder needs a full path"));
    }
    for name in FOLDERS {
        std::fs::create_dir_all(folder.join(name))?;
    }
    Ok(())
}

/// Use the folders of `folder`, instead of those of the MAME folder used so far.
fn adopt_places(folder: &Path, config: &mut AppConfig, old: Option<&Path>) {
    let setup = ExistingSetup {
        folder: folder.to_path_buf(),
        settings: folder.join("mame.ini"),
        in_use: true,
    };
    let replace = old.map_or(Replace::Unset, Replace::Inside);
    apply(&read_places(&setup), config, replace);
    config.home_path = Some(folder.to_path_buf());
}

/// Use a MAME that is already set up, with the places it names.
pub fn adopt(setup: &ExistingSetup, config: &mut AppConfig) {
    apply(&read_places(setup), config, Replace::All);
    config.home_path = Some(setup.folder.clone());
}

/// Fill what an existing configuration does not say from the MAME setup it uses.
/// Returns that setup when there is something new to know about.
pub fn complete(config: &mut AppConfig) -> Option<ExistingSetup> {
    if config.home_path.is_some() || config.ini_path.is_some() {
        return None;
    }
    let setup = find_setups(config).into_iter().next()?;
    apply(&read_places(&setup), config, Replace::Unset);
    config.home_path = Some(setup.folder.clone());
    Some(setup)
}

/// Change the MAME folder in the settings. No file is moved.
pub fn change(folder: &Path, config: &mut AppConfig) -> std::io::Result<()> {
    if setup_in(folder).is_some() {
        let old = config.home_path.clone();
        adopt_places(folder, config, old.as_deref());
        return Ok(());
    }
    create(folder, config)
}

fn apply(places: &[Place], config: &mut AppConfig, replace: Replace<'_>) {
    for place in places {
        let slot = place.slot;
        let allowed = match (slot.current(config), replace) {
            (None, _) => true,
            (Some(_), Replace::Unset) => false,
            (Some(_), Replace::All) => !slot.is_data(),
            (Some(current), Replace::Inside(old)) => {
                current.starts_with(old)
                    && (slot.is_saves()
                        || place.paths.iter().any(|path| has_entries(path))
                        || !has_entries(&current))
            }
        };
        if allowed {
            slot.set(config, &place.paths);
        }
    }
}

fn has_entries(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// The names and values of a MAME settings file.
fn read_ini(path: &Path) -> HashMap<String, String> {
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let (name, value) = line.split_once(char::is_whitespace)?;
            let value = value.trim().trim_matches('"');
            (!value.is_empty()).then(|| (name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The folders of a value such as `$HOME/mame/roms;roms`.
/// Where MAME writes snapshots and videos, by its settings.
pub(super) fn snapshot_folders(
    settings: Option<&Path>,
    folder: &Path,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    let options = settings.map(read_ini).unwrap_or_default();
    let value = options.get("snapshot_directory");
    resolve(value.map_or("snap", String::as_str), folder, home)
}

fn resolve(value: &str, folder: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for part in value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let rest = (["$HOME", "${HOME}", "~"].iter())
            .find_map(|name| part.strip_prefix(name))
            .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
        let path = match (rest, home) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
            _ if part == "." => folder.to_path_buf(),
            _ => folder.join(part),
        };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// Tests must neither read nor write the user's own MAME.
pub(super) fn home_folder() -> Option<PathBuf> {
    if cfg!(test) {
        crate::utils::data_root()
    } else {
        dirs::home_dir()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A home with a MAME folder that is in use.
    fn home_with_mame() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let mame = temp.path().join("mame");
        for name in [
            "roms", "more", "titles", "flyers", "ini", "folders", "cheat",
        ] {
            fs::create_dir_all(mame.join(name)).unwrap();
        }
        fs::write(mame.join("roms/pong.zip"), "").unwrap();
        fs::write(mame.join("cheat/pong.xml"), "").unwrap();
        fs::write(mame.join("folders/catver.ini"), "").unwrap();
        fs::write(
            mame.join("mame.ini"),
            "# CORE\nrompath   $HOME/mame/roms;more;missing\ninipath $HOME/mame/ini\n\
             cfg_directory $HOME/saves/cfg\nartpath \"missing;/usr\"\nsamplepath\n",
        )
        .unwrap();
        fs::write(mame.join("ini/ui.ini"), "titles_directory titles\n").unwrap();
        (temp, mame)
    }

    #[test]
    fn a_setup_is_read_from_its_two_files() {
        let (temp, mame) = home_with_mame();
        let setups = find_setups_in(&AppConfig::default(), Some(temp.path()), Path::new("/none"));
        assert_eq!(setups.len(), 1);
        assert!(setups[0].in_use);

        let mut config = AppConfig::default();
        config.rom_paths.clear();
        let places = read_places_in(&setups[0], Some(temp.path()));
        apply(&places, &mut config, Replace::All);
        assert_eq!(config.rom_paths, [mame.join("roms"), mame.join("more")]);
        assert_eq!(config.title_path, Some(mame.join("titles")));
        // Not named anywhere, but it has the usual name.
        assert_eq!(config.flyer_path, Some(mame.join("flyers")));
        assert_eq!(
            config.catver_ini_path,
            Some(mame.join("folders/catver.ini"))
        );
        // MAME makes the folders of the saves itself.
        assert_eq!(config.cfg_path, Some(temp.path().join("saves/cfg")));
        assert_eq!(config.nvram_path, Some(mame.join("nvram")));
        // Missing, of the system, or not turned on.
        assert_eq!(config.artwork_path, None);
        assert_eq!(config.cheats_path, None);
    }

    #[test]
    fn settings_already_chosen_are_kept() {
        let (temp, mame) = home_with_mame();
        let setup = setup_in(&mame).unwrap();
        let mut config = AppConfig {
            rom_paths: vec!["/my/roms".into()],
            title_path: Some("/my/titles".into()),
            ..AppConfig::default()
        };
        let places = read_places_in(&setup, Some(temp.path()));
        apply(&places, &mut config, Replace::Unset);
        assert_eq!(config.rom_paths, [PathBuf::from("/my/roms")]);
        assert_eq!(config.title_path, Some("/my/titles".into()));
        assert_eq!(config.flyer_path, Some(mame.join("flyers")));

        // Reading the file again replaces them, but not downloaded data.
        config.catver_ini_path = Some("/my/catver.ini".into());
        apply(&places, &mut config, Replace::All);
        assert_eq!(config.title_path, Some(mame.join("titles")));
        assert_eq!(config.catver_ini_path, Some("/my/catver.ini".into()));
    }

    #[test]
    fn a_used_setup_comes_before_an_empty_one() {
        let (temp, mame) = home_with_mame();
        let own = temp.path().join(".mame");
        fs::create_dir(&own).unwrap();
        fs::write(own.join("mame.ini"), "rompath $HOME/.mame/roms\n").unwrap();
        let find = || find_setups_in(&AppConfig::default(), Some(temp.path()), Path::new("/none"));
        let folders: Vec<_> = find().into_iter().map(|setup| setup.folder).collect();
        assert_eq!(folders, [mame.clone(), own.clone()]);

        fs::remove_file(mame.join("roms/pong.zip")).unwrap();
        fs::create_dir(own.join("roms")).unwrap();
        fs::write(own.join("roms/pong.zip"), "").unwrap();
        assert_eq!(find()[0].folder, own);
        assert!(!find()[1].in_use);
    }

    #[test]
    fn a_new_folder_has_everything_in_it() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("my mame");
        let mut config = AppConfig::default();
        create(&folder, &mut config).unwrap();
        for name in FOLDERS {
            assert!(folder.join(name).is_dir(), "{name}");
        }
        assert_eq!(config.home_path, Some(folder.clone()));
        assert_eq!(config.rom_paths, [folder.join("roms")]);
        assert_eq!(config.flyer_path, Some(folder.join("flyers")));
        assert_eq!(config.state_path, Some(folder.join("sta")));
        // It would turn cheats on for nothing.
        assert_eq!(config.cheats_path, None);
        assert!(create(Path::new("relative"), &mut config).is_err());
    }

    #[test]
    fn changing_the_folder_does_not_lose_the_roms() {
        let temp = tempfile::tempdir().unwrap();
        let (one, two) = (temp.path().join("one"), temp.path().join("two"));
        let mut config = AppConfig::default();
        create(&one, &mut config).unwrap();
        fs::write(one.join("roms/pong.zip"), "").unwrap();
        config.title_path = Some("/elsewhere/titles".into());

        change(&two, &mut config).unwrap();
        assert_eq!(config.home_path, Some(two.clone()));
        assert_eq!(config.rom_paths, [one.join("roms")]);
        assert_eq!(config.cfg_path, Some(two.join("cfg")));
        assert_eq!(config.flyer_path, Some(two.join("flyers")));
        assert_eq!(config.title_path, Some("/elsewhere/titles".into()));

        fs::write(two.join("roms/pacman.zip"), "").unwrap();
        config.home_path = Some(one);
        change(&two, &mut config).unwrap();
        assert_eq!(config.rom_paths, [two.join("roms")]);
    }
}
