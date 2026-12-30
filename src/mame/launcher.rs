//! Builds the command that starts a game: MAME, where it runs, the folders and
//! the options.

use super::launch_options::{automatic_performance, launch_options};
use super::monitor::{GameExit, start_monitored};
use super::{mame_home, version_manager};
use crate::models::game_properties::VideoMode;
use crate::models::{AppConfig, AutoInputDevice, Game};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Start a game. `on_exit` is called on another thread when it ends.
pub fn launch_game_monitored(
    game: &Game,
    config: &AppConfig,
    on_exit: impl FnOnce(GameExit) + Send + 'static,
) -> Result<()> {
    Ok(start_monitored(
        build_launch_command(game, config)?,
        &game.name,
        on_exit,
    )?)
}

/// Start a cartridge, disk or tape of a software list on its machine.
pub fn launch_software_monitored(
    machine: &Game,
    list: &str,
    software: &str,
    config: &AppConfig,
    on_exit: impl FnOnce(GameExit) + Send + 'static,
) -> Result<()> {
    Ok(start_monitored(
        build_software_command(machine, list, software, config)?,
        &format!("{list}:{software}"),
        on_exit,
    )?)
}

/// Several folders as one value, the way MAME wants them.
fn join_paths<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) -> OsString {
    let paths: Vec<OsString> = paths.into_iter().map(|path| path.as_ref().into()).collect();
    paths.join(";".as_ref())
}

/// Cut what the user typed into arguments, as a shell does: quotes keep words
/// together, and a backslash before a quote or a space takes its meaning. All
/// other backslashes stay, as folders on Windows are full of them.
fn split_custom_args(typed: &str) -> Vec<String> {
    let mut args = Vec::new();
    // Nothing between two arguments; `""` is one that is empty.
    let mut arg: Option<String> = None;
    let mut inside: Option<char> = None;
    let mut rest = typed.chars().peekable();
    while let Some(char) = rest.next() {
        let special = |next: &char| match inside {
            Some(quote) => quote == '"' && *next == '"',
            None => matches!(next, '"' | '\'') || next.is_whitespace(),
        };
        let taken = match char {
            '\\' => Some(rest.next_if(special).unwrap_or(char)),
            _ if inside == Some(char) => {
                inside = None;
                None
            }
            '"' | '\'' if inside.is_none() => {
                inside = Some(char);
                None
            }
            _ if inside.is_none() && char.is_whitespace() => {
                args.extend(arg.take());
                continue;
            }
            _ => Some(char),
        };
        arg.get_or_insert_default().extend(taken);
    }
    args.extend(arg);
    args
}

/// Where MAME runs. It reads `mame.ini` there, and keeps settings, high scores
/// and saves in folders below it unless that file says otherwise.
struct WorkingPlace {
    directory: Option<PathBuf>,
    /// The `mame.ini` MAME finds, which also says where its other files are.
    settings: Option<PathBuf>,
}

/// Always choose the same place, wherever OxMameUI itself was started from:
/// saves would otherwise end up in a different folder each time.
fn working_place(config: &AppConfig, executable: &str, home: Option<&Path>) -> WorkingPlace {
    let executable = Path::new(executable);
    let relative = |path: &Path| path.is_relative() && path.components().count() > 1;
    if relative(executable) || config.rom_paths.iter().any(|path| path.is_relative()) {
        return WorkingPlace {
            directory: None,
            settings: Some("mame.ini".into()),
        };
    }
    let found = |directory: Option<&Path>, folder: &Path| {
        let settings = folder.join("mame.ini");
        settings.is_file().then(|| WorkingPlace {
            directory: directory.map(Path::to_path_buf),
            settings: Some(settings),
        })
    };
    if let Some(folder) = config.home_path.as_ref().filter(|path| path.is_dir()) {
        let settings = match &config.ini_path {
            Some(chosen) => Some(chosen.join("mame.ini")),
            None => mame_home::settings_for(folder, home),
        };
        return WorkingPlace {
            directory: Some(folder.clone()),
            settings,
        };
    }
    if let Some(chosen) = &config.ini_path {
        return WorkingPlace {
            directory: home.map(Path::to_path_buf),
            settings: Some(chosen.join("mame.ini")),
        };
    }
    let beside_program = executable.parent().and_then(|path| found(Some(path), path));
    // `~/.mame` is where MAME looks by itself.
    let own = || home.and_then(|home| found(Some(home), &home.join(".mame")));
    let beside_roms = || {
        (config.rom_paths.iter())
            .filter_map(|path| path.parent())
            .find_map(|path| found(Some(path), path))
    };
    if let Some(place) = beside_program.or_else(own).or_else(beside_roms) {
        return place;
    }

    let downloaded = version_manager::downloaded_windows_folder(executable).is_some();
    let directory = if cfg!(windows) && !downloaded {
        // MAME for Windows keeps everything beside the program.
        executable.parent().filter(|path| path.is_dir())
    } else {
        // Saves made before OxMameUI had a folder for them.
        home.filter(|home| home.join("nvram").is_dir())
    };
    WorkingPlace {
        directory: directory.map(Path::to_path_buf).or_else(files_folder),
        settings: None,
    }
}

/// OxMameUI's own folder for the saves of a MAME without settings. It is not
/// inside a downloaded MAME, so removing that version keeps them.
fn files_folder() -> Option<PathBuf> {
    let folder = crate::utils::data_root()?
        .join("oxmameui")
        .join("mame-files");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// MAME reads several BGFX folders separated by `;` as one name and gives BGFX
/// up, though packages for Linux write them so. Name one: the last that has the
/// chosen effect, since the one installed with MAME comes after the user's, whose
/// effects may be too old for this MAME.
fn single_bgfx_folder(place: &WorkingPlace, home: Option<&Path>, chain: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(place.settings.as_ref()?).ok()?;
    let value = text.lines().find_map(|line| {
        let (name, value) = line.trim().split_once(char::is_whitespace)?;
        (name == "bgfx_path").then(|| value.trim().trim_matches('"'))
    })?;
    if !value.contains(';') {
        return None;
    }
    let folders: Vec<PathBuf> = value
        .split(';')
        .map(|folder| match (folder.strip_prefix("$HOME/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => place.directory.clone().unwrap_or_default().join(folder),
        })
        .filter(|folder| folder.join("chains").is_dir())
        .collect();
    let chain = format!(
        "chains/{}.json",
        if chain.is_empty() { "default" } else { chain }
    );
    (folders.iter().rev())
        .find(|folder| folder.join(&chain).is_file())
        .or(folders.last())
        .cloned()
}

/// The folder of a MAME that keeps its own data beside the program, as on
/// Windows, when it runs in another one and would not find them.
fn data_beside_program<'a>(executable: &'a Path, place: &WorkingPlace) -> Option<&'a Path> {
    if let Some(folder) = version_manager::downloaded_windows_folder(executable) {
        return Some(folder);
    }
    let folder = executable.parent()?;
    let elsewhere = place.directory.as_deref() != Some(folder);
    (elsewhere && place.settings.is_none() && folder.join("plugins").is_dir()).then_some(folder)
}

/// A folder that came with this MAME, whose files the user's own add to.
fn own_folder(executable: &Path, name: &str) -> Option<PathBuf> {
    if executable.starts_with("/usr") {
        return installed_folder(name);
    }
    let folder = executable.parent()?;
    [
        folder.join(name),
        // Downloaded by OxMameUI on Linux: `bin/mame` is beside `usr`.
        folder.join("../usr/lib/mame").join(name),
    ]
    .into_iter()
    .find(|folder| folder.is_dir())
}

/// A folder of the MAME installed by the system.
fn installed_folder(name: &str) -> Option<PathBuf> {
    [
        "/usr/lib/mame",
        "/usr/share/mame",
        "/usr/local/share/mame",
        "/usr/share/games/mame",
    ]
    .iter()
    .map(|root| Path::new(root).join(name))
    .find(|folder| folder.is_dir())
}

/// The whole command for a game.
fn build_launch_command(game: &Game, config: &AppConfig) -> Result<Command> {
    build_command(game, None, config)
}

fn build_software_command(
    machine: &Game,
    list: &str,
    software: &str,
    config: &AppConfig,
) -> Result<Command> {
    build_command(machine, Some((list, software)), config)
}

fn build_command(
    game: &Game,
    software: Option<(&str, &str)>,
    config: &AppConfig,
) -> Result<Command> {
    let rom_name = game.name.as_str();
    let properties_key = rom_name;
    // A game may name another of the configured MAME copies; otherwise the
    // chosen one is used.
    let mame = config
        .game_preferred_mame
        .get(properties_key)
        .and_then(|&index| config.mame_executables.get(index))
        .or_else(|| config.mame_executables.get(config.selected_mame_index))
        .context("No MAME executable configured")?;
    let program = Path::new(&mame.path);
    let home = mame_home::home_folder();
    let place = working_place(config, &mame.path, home.as_deref());
    let properties =
        (config.game_properties.get(properties_key)).unwrap_or(&config.default_game_properties);

    let mut command = crate::utils::process::command(program);
    if let Some(folder) = &place.directory {
        command.current_dir(folder);
    }
    // The last of two equal options counts, so what is more special is later.
    add_folders_of_program(&mut command, program, &place);
    command.args(rom_search_args(config));
    add_folders_for_saves(&mut command, config, &place);
    command.args(launch_options(properties));
    let misc = &properties.miscellaneous;
    if misc.aim_with_mouse {
        // The keys keep working beside it.
        if game.is_gun_game() {
            command.arg("-mouse");
        } else if misc.lightgun_device == AutoInputDevice::Keyboard {
            command.args(["-lightgun_device", "mouse"]);
        }
    }
    if config.preferences.performance.auto_mame_performance {
        command.args(automatic_performance(properties));
    }
    if let Some(cheats) = existing(&config.cheats_path) {
        if !properties.miscellaneous.cheat {
            command.arg("-cheat");
        }
        command.arg("-cheatpath").arg(cheats);
    }
    add_artwork(&mut command, config, program);
    add_controllers(&mut command, config, program, properties_key);
    if !config.sample_paths.is_empty() {
        command
            .arg("-samplepath")
            .arg(join_paths(&config.sample_paths));
    }
    for (option, folder) in [
        ("-crosshairpath", &config.crosshair_path),
        ("-fontpath", &config.font_path),
        ("-pluginspath", &config.plugins_path),
        ("-languagepath", &config.language_path),
        ("-swpath", &config.sw_path),
        ("-hashpath", &config.hash_path),
    ] {
        if let Some(folder) = existing(folder) {
            command.arg(option).arg(folder);
        }
    }

    let bgfx = &properties.advanced.bgfx_settings;
    let bgfx_folder = bgfx.bgfx_path.as_ref().filter(|path| !path.is_empty());
    if properties.display.video_mode == VideoMode::BGFX
        && bgfx_folder.is_none()
        && let Some(folder) = single_bgfx_folder(&place, home.as_deref(), &bgfx.screen_chains)
    {
        command.arg("-bgfx_path").arg(folder);
    }
    // Without settings, the MAME of the system does not know where its own
    // folders are. A downloaded one was told above.
    if program.starts_with("/usr") && place.settings.is_none() {
        for (option, name, is_chosen) in [
            ("-pluginspath", "plugins", config.plugins_path.is_some()),
            ("-bgfx_path", "bgfx", bgfx.bgfx_path.is_some()),
            ("-languagepath", "language", config.language_path.is_some()),
            ("-hashpath", "hash", config.hash_path.is_some()),
        ] {
            if let Some(folder) = installed_folder(name).filter(|_| !is_chosen) {
                command.arg(option).arg(folder);
            }
        }
    }

    command.args(split_custom_args(&properties.miscellaneous.custom_args));
    command.arg(rom_name);
    if let Some((list, software)) = software {
        command.arg(format!("{list}:{software}"));
    }
    if cfg!(debug_assertions) {
        eprintln!("Starting {command:?}");
    }
    Ok(command)
}

/// All folders in which MAME may have left what the user recorded.
pub(super) fn snapshot_folders(config: &AppConfig) -> Vec<PathBuf> {
    let home = mame_home::home_folder();
    let mut folders: Vec<PathBuf> = config.snap_path.iter().cloned().collect();
    folders.extend(config.home_path.iter().map(|folder| folder.join("snap")));
    if let Some(mame) = config.mame() {
        let place = working_place(config, &mame.path, home.as_deref());
        if let Some(folder) = &place.directory {
            let settings = place.settings.as_deref();
            folders.extend(mame_home::snapshot_folders(
                settings,
                folder,
                home.as_deref(),
            ));
        }
    }
    let mut known = std::collections::HashSet::new();
    folders.retain(|folder| {
        folder.is_dir() && known.insert(folder.canonicalize().unwrap_or_else(|_| folder.clone()))
    });
    folders
}

/// Records the first seconds of a game in `work`, as fast as it can and without
/// a window, sound or anybody's keys. The saves of the user are only read.
pub(super) fn demo_command(
    game: &Game,
    config: &AppConfig,
    work: &Path,
    file: &str,
    seconds: u32,
) -> Result<Command> {
    // Nobody plays, and the file with the keys belongs to a game that is played.
    let mut without_keys = config.clone();
    let mut properties = (config.game_properties.get(&game.name))
        .unwrap_or(&config.default_game_properties)
        .clone();
    properties.osd_options.use_keyboard_bindings = false;
    (without_keys.game_properties).insert(game.name.clone(), properties);
    let mut command = build_launch_command(game, &without_keys)?;
    let mame = config.mame().context("No MAME executable configured")?;
    let own = working_place(config, &mame.path, mame_home::home_folder().as_deref()).directory;
    for (name, chosen, saved) in [
        ("cfg", &config.cfg_path, format!("{}.cfg", game.name)),
        ("nvram", &config.nvram_path, game.name.clone()),
    ] {
        let to = work.join(name);
        std::fs::create_dir_all(&to)?;
        let from = chosen
            .clone()
            .or(own.as_ref().map(|folder| folder.join(name)));
        // Without them a machine may ask to be set up first.
        if let Some(from) = from {
            copy_all(&from.join(&saved), &to.join(&saved))?;
        }
    }
    for name in ["cfg", "nvram", "state", "input", "diff", "comment"] {
        command
            .arg(format!("-{name}_directory"))
            .arg(work.join(name));
    }
    // The last of two equal options counts.
    command.arg("-homepath").arg(work);
    command.arg("-snapshot_directory").arg(work);
    command.args(["-video", "none", "-sound", "none", "-snapsize", "auto"]);
    command.args(["-nothrottle", "-noautoframeskip", "-frameskip", "0"]);
    command.args(["-skip_gameinfo", "-noplugins", "-nocheat", "-noautosave"]);
    for device in ["keyboard", "mouse", "lightgun", "joystick"] {
        command.args([&format!("-{device}provider"), "none"]);
    }
    // Even without video MAME opens a window and takes the keys from ours.
    command.arg("-window");
    if !cfg!(windows) {
        command.args(["-videodriver", "dummy"]);
    }
    command.args(["-seconds_to_run", &seconds.to_string()]);
    command.args(["-aviwrite", file]);
    Ok(command)
}

/// Copy a file, or a folder with its files, if it is there.
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_file() {
        std::fs::copy(from, to)?;
    } else if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in from.read_dir()? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
    }
    Ok(())
}

fn existing(path: &Option<PathBuf>) -> Option<&Path> {
    path.as_deref().filter(|path| path.exists())
}

/// Name the folders that came with a MAME which would not find them itself.
fn add_folders_of_program(command: &mut Command, program: &Path, place: &WorkingPlace) {
    let Some(folder) = data_beside_program(program, place) else {
        return;
    };
    for (option, name) in [
        ("-artpath", "artwork"),
        ("-bgfx_path", "bgfx"),
        ("-ctrlrpath", "ctrlr"),
        ("-hashpath", "hash"),
        ("-languagepath", "language"),
        ("-pluginspath", "plugins"),
    ] {
        command.arg(option).arg(folder.join(name));
    }
}

/// Name the folders MAME writes to.
fn add_folders_for_saves(command: &mut Command, config: &AppConfig, place: &WorkingPlace) {
    // Settings kept elsewhere name another folder for new snapshots.
    if let (Some(folder), Some(settings)) = (&config.home_path, &place.settings)
        && place.directory.as_ref() == Some(folder)
        && !settings.starts_with(folder)
    {
        command.arg("-snapshot_directory").arg(folder.join("snap"));
    }
    for (name, folder) in [
        ("cfg", &config.cfg_path),
        ("nvram", &config.nvram_path),
        ("input", &config.input_path),
        ("state", &config.state_path),
        ("diff", &config.diff_path),
        ("comment", &config.comment_path),
    ] {
        if let Some(folder) = folder {
            command.arg(format!("-{name}_directory")).arg(folder);
        }
    }
}

/// Artwork the user has, with MAME's own overlay effects behind it.
fn add_artwork(command: &mut Command, config: &AppConfig, program: &Path) {
    let folders: Vec<PathBuf> = match &config.artwork_path {
        Some(chosen) if chosen.exists() => std::iter::once(chosen.clone())
            .chain(own_folder(program, "artwork"))
            .collect(),
        Some(_) => return,
        None => {
            let beside = program.parent().map(|folder| folder.join("artwork"));
            beside
                .filter(|folder| folder.exists())
                .into_iter()
                .collect()
        }
    };
    if !folders.is_empty() {
        command.arg("-artpath").arg(join_paths(folders));
    }
}

/// The folders with controller files, and the one with the keys chosen here.
fn add_controllers(command: &mut Command, config: &AppConfig, program: &Path, rom_name: &str) {
    let properties =
        (config.game_properties.get(rom_name)).unwrap_or(&config.default_game_properties);
    let keys = &properties.osd_options;
    let with_keys = if keys.use_keyboard_bindings {
        // Without the keys the game can still be played with others.
        super::input_ctrlr::write_ctrlr(config, keys).unwrap_or_else(|error| {
            eprintln!("The keys could not be written for MAME: {error:#}");
            None
        })
    } else {
        None
    };
    let uses_keys = with_keys.is_some();
    // The first folder with a file of the wanted name counts.
    let mut folders: Vec<PathBuf> = with_keys.into_iter().collect();
    folders.extend(existing(&config.ctrlr_path).map(Path::to_path_buf));
    if folders.is_empty() {
        return;
    }
    folders.extend(own_folder(program, "ctrlr"));
    command.arg("-ctrlrpath").arg(join_paths(folders));
    if uses_keys {
        command.args(["-ctrlr", super::input_ctrlr::CTRLR_NAME]);
    }
}

/// Where MAME looks for games and settings. The check of the game files uses
/// the same, so that it looks at the files that a game would be started with.
pub(crate) fn rom_search_args(config: &AppConfig) -> Vec<OsString> {
    let roms = [
        &config.rom_paths,
        &config.extra_rom_dirs,
        &config.software_rom_paths,
    ];
    let roms = join_paths(roms.into_iter().flatten());
    let known = [
        ("-rompath", Some(roms).filter(|roms| !roms.is_empty())),
        ("-inipath", existing(&config.ini_path).map(OsString::from)),
        ("-homepath", existing(&config.home_path).map(OsString::from)),
    ];
    known
        .into_iter()
        .filter_map(|(option, value)| Some([option.into(), value?]))
        .flatten()
        .collect()
}

/// Where MAME looks for each game, as it was when this was made. A check that
/// goes on in the background does not notice when the settings change.
pub(crate) struct VerificationSearchPaths {
    for_all: Vec<OsString>,
    /// From the arguments typed for all games, and for single ones instead.
    typed: Vec<OsString>,
    typed_for: HashMap<String, Vec<OsString>>,
}

impl VerificationSearchPaths {
    pub(crate) fn new(config: &AppConfig) -> Self {
        let typed = |properties: &crate::models::GameProperties| {
            search_args_typed(&properties.miscellaneous.custom_args)
        };
        let single = config.game_properties.iter();
        Self {
            for_all: rom_search_args(config),
            typed: typed(&config.default_game_properties),
            typed_for: single
                .map(|(name, own)| (name.clone(), typed(own)))
                .collect(),
        }
    }

    pub(crate) fn for_game(&self, game: &str) -> Vec<OsString> {
        let typed = self.typed_for.get(game).unwrap_or(&self.typed);
        [self.for_all.as_slice(), typed].concat()
    }
}

/// Those of the typed arguments that say where to look. The others would make
/// MAME do something, such as play a game for a minute.
fn search_args_typed(typed: &str) -> Vec<OsString> {
    const WITH_FOLDER: [&str; 6] = [
        "-rompath",
        "-rp",
        "-biospath",
        "-bp",
        "-inipath",
        "-homepath",
    ];
    const ALONE: [&str; 4] = ["-readconfig", "-rc", "-noreadconfig", "-norc"];
    let mut found = Vec::new();
    let mut args = split_custom_args(typed).into_iter();
    while let Some(arg) = args.next() {
        let has_folder = WITH_FOLDER.contains(&arg.as_str());
        if has_folder || ALONE.contains(&arg.as_str()) {
            found.push(arg.into());
        }
        if has_folder {
            found.extend(args.next().map(OsString::from));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with(program: &str) -> AppConfig {
        AppConfig {
            mame_executables: vec![crate::models::MameExecutable {
                path: program.to_owned(),
                ..Default::default()
            }],
            ..AppConfig::default()
        }
    }

    fn named(name: &str) -> Game {
        Game {
            name: name.into(),
            ..Game::default()
        }
    }

    fn args_for(game: &str, config: &AppConfig) -> Vec<String> {
        let command = build_launch_command(&named(game), config).unwrap();
        let args = command
            .get_args()
            .map(|arg| arg.to_str().unwrap().to_owned());
        args.collect()
    }

    fn value<'a>(args: &'a [String], option: &str) -> Option<&'a str> {
        let at = args.iter().position(|arg| arg == option)?;
        args.get(at + 1).map(String::as_str)
    }

    #[test]
    fn a_demo_is_recorded_away_from_the_files_of_the_user() {
        let folder = tempfile::tempdir().unwrap();
        let own = |name: &str| folder.path().join("own").join(name);
        std::fs::create_dir_all(own("nvram/pacman")).unwrap();
        std::fs::write(own("nvram/pacman/chip"), "saved").unwrap();
        let mut config = AppConfig {
            nvram_path: Some(own("nvram")),
            cfg_path: Some(own("cfg")),
            ..config_with("/opt/mame/mame")
        };
        let options = &mut config.default_game_properties.osd_options;
        options.use_keyboard_bindings = true;
        let work = folder.path().join("work");
        let command = demo_command(&named("pacman"), &config, &work, "demo.avi", 60).unwrap();
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap().to_owned())
            .collect();
        // The last of two equal options counts.
        let last = |option: &str| {
            let at = args.iter().rposition(|arg| arg == option)?;
            args.get(at + 1).cloned()
        };
        for name in ["cfg", "nvram", "state", "input", "diff", "comment"] {
            let chosen = last(&format!("-{name}_directory"));
            assert_eq!(chosen.as_deref(), work.join(name).to_str());
        }
        assert_eq!(last("-snapshot_directory").as_deref(), work.to_str());
        assert_eq!(last("-video").as_deref(), Some("none"));
        assert_eq!(last("-seconds_to_run").as_deref(), Some("60"));
        assert_eq!(last("-ctrlr"), None);
        let copied = std::fs::read_to_string(work.join("nvram/pacman/chip"));
        assert_eq!(copied.unwrap(), "saved");
    }

    #[test]
    fn typed_arguments_are_cut_like_in_a_shell() {
        for (typed, args) in [
            ("", vec![]),
            ("  -a   b ", vec!["-a", "b"]),
            (
                r#"-rp "/my games" -x '' "#,
                vec!["-rp", "/my games", "-x", ""],
            ),
            (r#"a"b c"d"#, vec!["ab cd"]),
            (
                r#"/my\ games \"q\" "say \"hi\"""#,
                vec!["/my games", "\"q\"", "say \"hi\""],
            ),
            (
                r"C:\MAME\roms 'C:\my games\'",
                vec![r"C:\MAME\roms", r"C:\my games\"],
            ),
            (r#""it's" 'a "b"'"#, vec!["it's", "a \"b\""]),
        ] {
            assert_eq!(split_custom_args(typed), args, "{typed}");
        }
    }

    #[test]
    fn a_game_has_its_own_arguments_and_comes_last() {
        let mut config = config_with("mame");
        config.default_game_properties.miscellaneous.custom_args = "-bench 10".to_owned();
        let mut own = config.default_game_properties.clone();
        own.miscellaneous.custom_args = "-bench '60'".to_owned();
        config.game_properties.insert("pacman".to_owned(), own);
        for (game, seconds) in [("pacman", "60"), ("galaga", "10")] {
            let args = args_for(game, &config);
            assert_eq!(args[args.len() - 3..], ["-bench", seconds, game]);
        }
        config.mame_executables.clear();
        assert!(build_launch_command(&named("pacman"), &config).is_err());
    }

    #[test]
    fn a_software_item_is_started_on_its_machine_with_its_list() {
        let config = config_with("mame");
        let args = build_software_command(&named("a2600"), "a2600", "adventp", &config)
            .unwrap()
            .get_args()
            .map(|arg| arg.to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(args[args.len() - 2..], ["a2600", "a2600:adventp"]);
    }

    #[test]
    fn a_game_may_use_another_configured_mame_copy() {
        let mut config = config_with("mame-one");
        config.mame_executables.push(crate::models::MameExecutable {
            path: "mame-two".to_owned(),
            ..Default::default()
        });
        config.game_preferred_mame.insert("pacman".to_owned(), 1);
        let chosen = build_launch_command(&named("pacman"), &config).unwrap();
        assert_eq!(chosen.get_program(), "mame-two");
        // Another game still uses the chosen MAME, and a bad index is ignored.
        let chosen = build_launch_command(&named("galaga"), &config).unwrap();
        assert_eq!(chosen.get_program(), "mame-one");
        config.game_preferred_mame.insert("galaga".to_owned(), 9);
        let chosen = build_launch_command(&named("galaga"), &config).unwrap();
        assert_eq!(chosen.get_program(), "mame-one");
    }

    #[test]
    fn the_mouse_aims_in_gun_games_unless_switched_off() {
        let mut config = config_with("mame");
        let gun = Game {
            category: "Shooter / Gun".into(),
            ..named("term2")
        };
        let args = |game: &Game, config: &AppConfig| -> Vec<String> {
            let command = build_launch_command(game, config).unwrap();
            (command.get_args())
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        };
        assert!(args(&gun, &config).contains(&"-mouse".to_owned()));
        let others = args(&named("pacman"), &config);
        assert!(!others.contains(&"-mouse".to_owned()));
        assert_eq!(value(&others, "-lightgun_device"), Some("mouse"));

        let misc = &mut config.default_game_properties.miscellaneous;
        misc.aim_with_mouse = false;
        assert!(!args(&gun, &config).contains(&"-mouse".to_owned()));
        assert_eq!(
            value(&args(&named("pacman"), &config), "-lightgun_device"),
            None
        );
    }

    #[test]
    fn cheats_are_switched_on_once() {
        let cheats = tempfile::tempdir().unwrap();
        let mut config = config_with("mame");
        config.cheats_path = Some(cheats.path().to_path_buf());
        for chosen in [false, true] {
            config.default_game_properties.miscellaneous.cheat = chosen;
            let args = args_for("pacman", &config);
            assert_eq!(args.iter().filter(|arg| *arg == "-cheat").count(), 1);
            assert_eq!(value(&args, "-cheatpath"), cheats.path().to_str());
        }
    }

    #[test]
    fn games_are_looked_for_in_all_folders_in_order() {
        let folder = tempfile::tempdir().unwrap();
        let there = folder.path().join("my settings");
        std::fs::create_dir(&there).unwrap();
        let mut config = AppConfig {
            rom_paths: vec!["/first one".into(), "/second".into()],
            extra_rom_dirs: vec!["/third".into()],
            software_rom_paths: vec!["/fourth".into()],
            ini_path: Some(there.clone()),
            home_path: Some(folder.path().join("absent")),
            ..AppConfig::default()
        };
        let roms = OsString::from("/first one;/second;/third;/fourth");
        let expected = ["-rompath".into(), roms, "-inipath".into(), there.into()];
        assert_eq!(rom_search_args(&config), expected);

        config = AppConfig::default();
        assert!(rom_search_args(&config).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn folders_need_no_readable_name() {
        use std::os::unix::ffi::OsStringExt;
        let odd = OsString::from_vec(b"/odd \xff name".to_vec());
        let mut config = config_with("mame");
        config.rom_paths = vec![odd.clone().into()];
        config.sample_paths = vec![odd.clone().into()];
        let command = build_launch_command(&named("pacman"), &config).unwrap();
        assert_eq!(command.get_args().filter(|arg| *arg == odd).count(), 2);
    }

    #[test]
    fn a_check_looks_where_the_game_would_but_does_nothing_else() {
        let typed = "-bench 60 -rompath a -plugin hiscore -rp b -biospath c -bp d -inipath e \
             -homepath f -readconfig -norc -rc -noreadconfig -autoboot_script boot.lua -http";
        let expected = "-rompath a -rp b -biospath c -bp d -inipath e -homepath f \
             -readconfig -norc -rc -noreadconfig";
        let expected: Vec<_> = expected.split_whitespace().collect();
        assert_eq!(search_args_typed(typed), expected);

        let mut config = AppConfig {
            rom_paths: vec!["games".into()],
            ..AppConfig::default()
        };
        let mut own = config.default_game_properties.clone();
        config
            .game_properties
            .insert("galaga".to_owned(), own.clone());
        own.miscellaneous.custom_args = "-bp mine -bench 60".to_owned();
        config.game_properties.insert("pacman".to_owned(), own);
        let typed = &mut config.default_game_properties.miscellaneous.custom_args;
        *typed = "-rp other -norc".to_owned();
        let paths = VerificationSearchPaths::new(&config);
        for (game, more) in [
            ("pacman", vec!["-bp", "mine"]),
            ("dkong", vec!["-rp", "other", "-norc"]),
            ("galaga", vec![]),
        ] {
            let expected = [vec!["-rompath", "games"], more].concat();
            assert_eq!(paths.for_game(game), expected, "{game}");
        }
    }

    #[test]
    fn chosen_keys_come_before_other_controller_files() {
        let folder = tempfile::tempdir().unwrap();
        let mine = folder.path().join("mine");
        std::fs::create_dir(&mine).unwrap();
        let mut config = config_with("mame");
        config.cfg_path = Some(folder.path().join("cfg"));
        config.ctrlr_path = Some(mine.clone());
        let args = args_for("pong", &config);
        assert_eq!(value(&args, "-ctrlrpath"), mine.to_str());
        assert_eq!(value(&args, "-ctrlr"), None);

        let keys = &mut config.default_game_properties.osd_options;
        keys.use_keyboard_bindings = true;
        let key = "KEYCODE_P".to_owned();
        keys.keyboard_bindings.insert("P1_BUTTON1".to_owned(), key);
        let args = args_for("pong", &config);
        assert_eq!(value(&args, "-ctrlr"), Some("oxmameui"));
        let folders: Vec<_> = value(&args, "-ctrlrpath").unwrap().split(';').collect();
        assert_eq!(folders[1], mine.to_str().unwrap());
        let file = Path::new(folders[0]).join("oxmameui.cfg");
        assert!(std::fs::read_to_string(file).unwrap().contains("KEYCODE_P"));
    }

    /// The MAME to test with, and folders of its own.
    fn installed_mame() -> (tempfile::TempDir, AppConfig) {
        let mame = std::env::var("OXMAMEUI_TEST_MAME").expect("set OXMAMEUI_TEST_MAME");
        let folder = tempfile::tempdir().unwrap();
        let mut config = config_with(&mame);
        config.home_path = Some(folder.path().to_path_buf());
        for (name, path) in [
            ("cfg", &mut config.cfg_path),
            ("nvram", &mut config.nvram_path),
            ("input", &mut config.input_path),
            ("state", &mut config.state_path),
            ("diff", &mut config.diff_path),
            ("comment", &mut config.comment_path),
        ] {
            *path = Some(folder.path().join(name));
        }
        (folder, config)
    }

    fn play(game: &str, config: &AppConfig) -> GameExit {
        let (sender, end) = std::sync::mpsc::channel();
        launch_game_monitored(&named(game), config, move |exit| sender.send(exit).unwrap())
            .unwrap();
        end.recv_timeout(std::time::Duration::from_secs(30))
            .unwrap()
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_MAME to an installed MAME executable"]
    fn native_mame_plays_a_game_and_says_what_it_does_not_know() {
        let (_folder, mut config) = installed_mame();
        let mut own = config.default_game_properties.clone();
        own.miscellaneous.custom_args = "-noreadconfig -bench 1".to_owned();
        config.game_properties.insert("pong".to_owned(), own);
        assert_eq!(play("pong", &config).failure, None);

        let typed = &mut config.default_game_properties.miscellaneous.custom_args;
        *typed = "-noreadconfig -no_such_option".to_owned();
        config.game_properties.clear();
        let failure = play("pong", &config).failure.unwrap();
        assert!(
            failure.contains("unknown option: -no_such_option"),
            "{failure}"
        );
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_MAME to an installed MAME executable"]
    fn native_mame_knows_the_options_of_the_command() {
        let (_folder, mut config) = installed_mame();
        let misc = &mut config.default_game_properties.miscellaneous;
        (misc.exit_after, misc.bilinear, misc.crop) = (true, true, true);
        misc.nvram_save = crate::models::NvramSaveMode::None;
        // With a command that lists, MAME reads the options and plays nothing.
        misc.custom_args = "-listfull".to_owned();
        let answer = build_launch_command(&named("pong"), &config)
            .unwrap()
            .output()
            .unwrap();
        let messages = String::from_utf8_lossy(&answer.stderr);
        assert!(answer.status.success(), "{messages}");
    }

    #[test]
    fn the_folders_that_came_with_mame_are_found() {
        let temp = tempfile::tempdir().unwrap();
        let windows = temp.path().join("win");
        let linux = temp.path().join("linux");
        std::fs::create_dir_all(windows.join("artwork")).unwrap();
        std::fs::create_dir_all(linux.join("bin")).unwrap();
        std::fs::create_dir_all(linux.join("usr/lib/mame/artwork")).unwrap();
        let find = |program: &Path| own_folder(program, "artwork");
        assert_eq!(
            find(&windows.join("mame.exe")),
            Some(windows.join("artwork"))
        );
        let found = find(&linux.join("bin/mame")).unwrap();
        assert!(found.ends_with("usr/lib/mame/artwork"));
        assert_eq!(own_folder(&windows.join("mame.exe"), "ctrlr"), None);
    }

    #[test]
    fn mame_always_runs_where_its_settings_are() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let mame = home.join("mame");
        let program = temp.path().join("program");
        for folder in [&mame.join("roms"), &home.join(".mame"), &program] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let executable = program.join("mame").display().to_string();
        let mut config = config_with(&executable);
        config.rom_paths = vec![mame.join("roms")];
        let place = |config: &AppConfig| {
            let place = working_place(config, &executable, Some(&home));
            (place.directory, place.settings)
        };

        if cfg!(not(windows)) {
            // Saves have their own folder, unless there are some already.
            assert_eq!(place(&config), (files_folder(), None));
            std::fs::create_dir(home.join("nvram")).unwrap();
            assert_eq!(place(&config), (Some(home.clone()), None));
        }
        for (folder, expected) in [
            (&mame, &mame),
            (&home.join(".mame"), &home),
            (&program, &program),
        ] {
            let settings = folder.join("mame.ini");
            std::fs::write(&settings, "").unwrap();
            assert_eq!(place(&config), (Some(expected.clone()), Some(settings)));
        }

        // The MAME folder of the settings comes before what is found.
        config.home_path = Some(mame.clone());
        let expected = (Some(mame.clone()), Some(mame.join("mame.ini")));
        assert_eq!(place(&config), expected);
        config.home_path = None;

        // A folder chosen in OxMameUI wins, and relative paths keep their base.
        config.ini_path = Some(mame.clone());
        let expected = (Some(home.clone()), Some(mame.join("mame.ini")));
        assert_eq!(place(&config), expected);
        config.rom_paths = vec!["roms".into()];
        assert_eq!(place(&config).0, None);
    }

    #[test]
    fn only_one_of_several_bgfx_folders_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let settings = temp.path().join("mame.ini");
        let place = WorkingPlace {
            directory: Some(temp.path().to_path_buf()),
            settings: Some(settings.clone()),
        };
        let folder = |line: &str, chain: &str| {
            std::fs::write(&settings, format!("video auto\n{line}\n")).unwrap();
            single_bgfx_folder(&place, Some(temp.path()), chain)
        };
        for name in ["user", "system"] {
            std::fs::create_dir_all(temp.path().join(name).join("chains")).unwrap();
        }
        std::fs::write(temp.path().join("user/chains/mine.json"), "{}").unwrap();
        for name in ["user", "system"] {
            std::fs::write(temp.path().join(name).join("chains/hlsl.json"), "{}").unwrap();
        }
        let (user, system) = (temp.path().join("user"), temp.path().join("system"));
        let both = "bgfx_path  $HOME/user;system;none";
        assert_eq!(folder(both, "hlsl"), Some(system.clone()));
        assert_eq!(folder(both, "mine"), Some(user));
        assert_eq!(folder(both, "default"), Some(system));
        assert_eq!(folder("bgfx_path  $HOME/user", "hlsl"), None);
        assert_eq!(folder("bgfx_path  one;three", "hlsl"), None);
    }

    #[test]
    fn a_downloaded_windows_mame_finds_its_own_data() {
        let folder = crate::utils::data_root()
            .unwrap()
            .join("oxmameui/mame/0.289");
        let executable = folder.join("mame.exe");
        let command =
            build_launch_command(&named("pong"), &config_with(&executable.to_string_lossy()))
                .unwrap();
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap().to_owned())
            .collect();
        for (option, name) in [("-pluginspath", "plugins"), ("-hashpath", "hash")] {
            let expected = folder.join(name).display().to_string();
            assert_eq!(value(&args, option), Some(expected.as_str()));
        }
        // Not inside the version, which can be removed.
        assert_eq!(command.get_current_dir(), files_folder().as_deref());
    }
}
