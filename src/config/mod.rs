//! Loading and saving the application configuration.
//!
//! A stored file is never overwritten while it still holds anything this
//! version could not use. Before a save can replace an outdated, hand-edited
//! or damaged file with defaults, a byte-for-byte copy is kept beside it, so
//! the settings that were lost remain recoverable.

pub(crate) mod file;

use crate::models::AppConfig;
use anyhow::{Context, Result};
use std::borrow::Cow;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::thread::JoinHandle;
use toml::{Table, Value};

const CONFIG_FILE: &str = "config.toml";

/// Text parsed, in bytes, while looking for the readable start of a damaged
/// file. Each attempt parses what is left, so this bounds the time a hopeless
/// file can cost at startup whatever its size.
const PREFIX_PARSE_BUDGET: usize = 64 * 1024 * 1024;

/// So many settings are named in a notice; the others are counted.
const NOTICE_LIST_LIMIT: usize = 5;

/// What the application starts with.
#[derive(Default)]
pub struct LoadedConfig {
    pub config: AppConfig,
    /// For the user, if the file could not be used just as it was.
    pub notice: Option<String>,
}

impl LoadedConfig {
    fn defaults(notice: String) -> Self {
        let config = AppConfig::default();
        let notice = Some(notice);
        Self { config, notice }
    }
}

pub fn load_config() -> LoadedConfig {
    config_path().map_or_else(
        |error| LoadedConfig::defaults(format!("{error}. Default settings are in use.")),
        |path| load_config_from(&path),
    )
}

#[cfg(test)]
fn save_config_to(path: &Path, config: &AppConfig) -> Result<()> {
    file::replace(path, &toml::to_string_pretty(config)?)
        .with_context(|| format!("{} could not be written", path.display()))
}

enum SaverMessage {
    Save(PathBuf, String),
    Flush(SyncSender<()>),
    Stop,
}

/// Writes settings on a thread of its own, so saving never waits for the disk
/// in the middle of the interface. Only the newest write still waiting is kept.
#[derive(Default)]
pub struct ConfigSaver {
    sender: Option<Sender<SaverMessage>>,
    worker: Option<JoinHandle<()>>,
}

impl ConfigSaver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Write these settings as soon as the worker can. Fast enough to be
    /// called for a click; the disk work happens beside the window.
    pub fn save(&mut self, config: &AppConfig) -> Result<()> {
        let path = config_path()?;
        let text = toml::to_string_pretty(config)?;
        self.queue(path, text)
    }

    fn queue(&mut self, path: PathBuf, text: String) -> Result<()> {
        if self.sender.is_none() {
            let (sender, receiver) = channel();
            let worker = std::thread::Builder::new()
                .name("config-save".to_owned())
                .spawn(move || saver_worker(receiver))
                .context("The thread that saves the settings could not start")?;
            self.sender = Some(sender);
            self.worker = Some(worker);
        }
        self.sender
            .as_ref()
            .context("The thread that saves the settings is not running")?
            .send(SaverMessage::Save(path, text))
            .map_err(|_| anyhow::anyhow!("The thread that saves the settings stopped"))
    }

    /// Wait until everything saved so far is on the disk.
    pub fn flush(&mut self) {
        let Some(sender) = &self.sender else {
            return;
        };
        let (done, wait) = sync_channel(1);
        if sender.send(SaverMessage::Flush(done)).is_ok() {
            let _ = wait.recv();
        }
    }
}

impl Drop for ConfigSaver {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(SaverMessage::Stop);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn saver_worker(receiver: Receiver<SaverMessage>) {
    let mut pending: Option<(PathBuf, String)> = None;
    loop {
        match receiver.recv() {
            Ok(SaverMessage::Save(path, text)) => {
                pending = Some((path, text));
                while let Ok(message) = receiver.try_recv() {
                    match message {
                        SaverMessage::Save(path, text) => pending = Some((path, text)),
                        SaverMessage::Flush(done) => {
                            write_pending(&mut pending);
                            let _ = done.send(());
                        }
                        SaverMessage::Stop => {
                            write_pending(&mut pending);
                            return;
                        }
                    }
                }
            }
            Ok(SaverMessage::Flush(done)) => {
                write_pending(&mut pending);
                let _ = done.send(());
            }
            Ok(SaverMessage::Stop) | Err(_) => {
                write_pending(&mut pending);
                return;
            }
        }
    }
}

fn write_pending(pending: &mut Option<(PathBuf, String)>) {
    let Some((path, text)) = pending.take() else {
        return;
    };
    if let Err(error) = file::replace(&path, &text) {
        eprintln!("The settings could not be saved: {error}");
    }
}

fn config_path() -> Result<PathBuf> {
    Ok(config_root()
        .context("The configuration directory could not be determined")?
        .join("oxmameui")
        .join(CONFIG_FILE))
}

#[cfg(not(test))]
fn config_root() -> Option<PathBuf> {
    dirs::config_dir()
}

/// Tests that save the configuration must not replace the user's own.
#[cfg(test)]
fn config_root() -> Option<PathBuf> {
    static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let root = ROOT.get_or_init(|| tempfile::tempdir().unwrap());
    Some(root.path().to_path_buf())
}

fn load_config_from(path: &Path) -> LoadedConfig {
    let raw_bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Default::default(),
        Err(error) => {
            // It is there, so the next save must not take its place.
            let moved = copy_clause(&file::move_aside(path), "The file was moved to");
            return LoadedConfig::defaults(format!(
                "{CONFIG_FILE} could not be read ({error}), so default settings are in use. {moved}"
            ));
        }
    };

    let text = String::from_utf8_lossy(&raw_bytes);
    let invalid_utf8 = matches!(text, Cow::Owned(_));
    let assessment = parse_config(&text);
    if !invalid_utf8 && assessment.is_exact() {
        return LoadedConfig {
            config: assessment.config,
            notice: None,
        };
    }

    // Keep the copy now, before anything can save over the original.
    let preserved = file::keep_copy(path, &raw_bytes);
    let mut messages = Vec::new();
    if assessment.damaged {
        messages.push(format!(
            "{CONFIG_FILE} is damaged. Settings stored before the damage were kept and the rest were reset to their defaults."
        ));
    } else if invalid_utf8 {
        messages.push(format!(
            "{CONFIG_FILE} contained text that is not valid UTF-8."
        ));
    }
    if !assessment.reset.is_empty() {
        messages.push(format!(
            "These settings could not be read and were reset to their defaults: {}.",
            summarize_names(&assessment.reset)
        ));
    }
    if !assessment.unknown.is_empty() {
        messages.push(format!(
            "These settings are not known to this version and will be dropped when settings are next saved: {}.",
            summarize_names(&assessment.unknown)
        ));
    }
    messages.push(copy_clause(
        &preserved,
        "The file as it was found is kept as",
    ));
    LoadedConfig {
        config: assessment.config,
        notice: Some(messages.join(" ")),
    }
}

/// How the text of a configuration file was understood.
struct ConfigAssessment {
    config: AppConfig,
    /// The text stops being valid TOML at some point.
    damaged: bool,
    /// Settings reset to their defaults because this version cannot read them.
    reset: Vec<String>,
    /// Settings this version does not know; the next save drops them.
    unknown: Vec<String>,
}

impl ConfigAssessment {
    /// Whether saving the configuration again would lose nothing.
    fn is_exact(&self) -> bool {
        !self.damaged && self.reset.is_empty() && self.unknown.is_empty()
    }
}

fn parse_config(contents: &str) -> ConfigAssessment {
    let (table, damaged) = match toml::from_str::<Table>(contents) {
        Ok(table) => (table, false),
        Err(error) => (readable_prefix(contents, &error, PREFIX_PARSE_BUDGET), true),
    };

    let mut reset = Vec::new();
    let mut nothing_recovered = false;
    let direct = if damaged {
        table.clone().try_into::<AppConfig>()
    } else {
        toml::from_str::<AppConfig>(contents)
    };
    let config = direct.unwrap_or_else(|_| {
        let salvaged = keep_readable_entries(&table, &mut Vec::new(), &mut reset);
        // Each kept setting was read on its own. Should they still not read
        // together, nothing can be trusted; the copy keeps what was stored.
        salvaged.try_into::<AppConfig>().unwrap_or_else(|_| {
            nothing_recovered = true;
            reset = vec!["every setting".to_string()];
            AppConfig::default()
        })
    });

    let unknown = if nothing_recovered {
        Vec::new()
    } else {
        detect_unknown_settings(&table, &config, &reset)
    };
    ConfigAssessment {
        config: config.repaired(),
        damaged,
        reset,
        unknown,
    }
}

fn start_of_line(text: &str, position: usize) -> usize {
    text[..position]
        .rfind('\n')
        .map_or(0, |newline| newline + 1)
}

/// The settings stored before the point where the text stops being valid TOML.
fn readable_prefix(contents: &str, error: &toml::de::Error, mut budget: usize) -> Table {
    // Cut at the damage, back to the end of the previous complete line. A file
    // cut short by an interrupted write is recovered up to its last full line.
    // Damage inside a list that spans several lines only shows at the end of
    // the text, so the cut then steps back a line at a time until the list's
    // first line is gone.
    let mut end = contents.len();
    let mut error_span = error.span();
    loop {
        let mut damage = error_span.map_or(end, |span| span.start.min(end));
        while !contents.is_char_boundary(damage) {
            damage -= 1;
        }
        let cut = start_of_line(contents, damage);
        // A cut that removes nothing means the damage is at the very end:
        // drop the last line instead.
        end = if cut < end {
            cut
        } else {
            start_of_line(contents, end.saturating_sub(1))
        };
        if end == 0 || end > budget {
            break;
        }
        budget -= end;
        match toml::from_str::<Table>(&contents[..end]) {
            Ok(table) => return table,
            Err(next) => error_span = next.span(),
        }
    }

    // Otherwise what stands before the first table: the folders, the MAMEs and
    // the favorites.
    let single_table = |at: &usize| !contents[at + 1..].starts_with("[[");
    let end = (contents.match_indices("\n[").map(|(at, _)| at))
        .find(single_table)
        .unwrap_or(contents.len());
    toml::from_str(&contents[..end]).unwrap_or_default()
}

/// Keep every setting this version can read. Each one is tested on its own,
/// with all others at their defaults, so a single unreadable value cannot take
/// the rest of the file with it. Names of dropped settings go to `reset`.
fn keep_readable_entries(table: &Table, path: &mut Vec<String>, reset: &mut Vec<String>) -> Table {
    let mut kept = Table::new();
    for (key, value) in table {
        path.push(key.clone());
        if entry_reads_alone(path, value.clone()) {
            kept.insert(key.clone(), value.clone());
        } else {
            let reset_mark = reset.len();
            // Look inside for the part that is still readable.
            let narrowed = match value {
                Value::Table(inner) => {
                    Some(Value::Table(keep_readable_entries(inner, path, reset)))
                }
                Value::Array(items) => {
                    reset.push(path.join("."));
                    Some(Value::Array(
                        items
                            .iter()
                            .filter(|item| {
                                entry_reads_alone(path, Value::Array(vec![(*item).clone()]))
                            })
                            .cloned()
                            .collect(),
                    ))
                }
                _ => None,
            };
            match narrowed {
                Some(narrowed) if entry_reads_alone(path, narrowed.clone()) => {
                    kept.insert(key.clone(), narrowed);
                }
                // Nothing inside can be kept, for example a table where a
                // plain value belongs: the whole setting is reset.
                _ => {
                    reset.truncate(reset_mark);
                    reset.push(path.join("."));
                }
            }
        }
        path.pop();
    }
    kept
}

/// Whether `value` at `path` can be read with every other setting left out.
fn entry_reads_alone(path: &[String], value: Value) -> bool {
    let mut wrapped = value;
    for key in path.iter().rev() {
        let mut layer = Table::new();
        layer.insert(key.clone(), wrapped);
        wrapped = Value::Table(layer);
    }
    wrapped.try_into::<AppConfig>().is_ok()
}

/// Settings in the file that this version would not write back: the ones it
/// does not know. A setting that was reset is reported as such, not here.
fn detect_unknown_settings(table: &Table, config: &AppConfig, reset: &[String]) -> Vec<String> {
    let Ok(written) = Table::try_from(config) else {
        return Vec::new();
    };
    let reset_names: HashSet<&str> = reset.iter().map(String::as_str).collect();
    let mut unknown = Vec::new();
    scan_unknown_table(table, &written, &mut Vec::new(), &reset_names, &mut unknown);
    unknown.retain(|name| !is_retired(name));
    unknown
}

/// Settings of the interfaces that were removed. Losing them changes nothing,
/// so they are dropped without a warning.
const RETIRED_SETTINGS: &[&str] = &[
    "column_widths",
    "graphics_config",
    "hidden_categories",
    "theme",
    "view_mode",
    "filter_settings.apply_hidden_categories",
    "filter_settings.auto_expand_clones",
    "filter_settings.category",
    "filter_settings.catver_category",
    "filter_settings.cpu_filter",
    "filter_settings.device_filter",
    "filter_settings.other_filters.show_parents_only",
    "filter_settings.rom_set_type",
    "filter_settings.search_mode",
    "filter_settings.select_all_mode",
    "filter_settings.show_clones_in_merged",
    "filter_settings.show_clones_in_split",
    "filter_settings.show_favorites_only",
    "filter_settings.sound_filter",
    "filter_settings.status_filter",
    "filter_settings.status_filters",
    "preferences.auto_save",
    "preferences.clone_color",
    "preferences.confirm_exit",
    "preferences.fullscreen",
    "preferences.joystick_selection",
    // Read under its new name, `modern_games_only`.
    "preferences.modern_arcade_only",
    "preferences.performance.enable_fps_limit",
    "preferences.performance.enable_low_quality_mode",
    "preferences.performance.enable_search_cache",
    "preferences.performance.enable_virtual_scrolling",
    "preferences.performance.icon_cache_size",
    "preferences.performance.max_visible_items",
    "preferences.performance.search_debounce_ms",
    "preferences.performance.target_fps",
    "preferences.performance.virtual_scroll_buffer",
    "preferences.search_new_games",
    "preferences.show_fps",
    "preferences.ui_shell",
    "preferences.ui_shell_revision",
    "preferences.use_dock_layout",
    "preferences.use_mame_defaults",
    "preferences.version_mismatch_warning",
    "preferences.visible_columns",
    "preferences.vsync",
    // Settings of old interfaces and choices that no longer read anything.
    "show_filters",
    "use_mame_audit",
    "assume_merged_sets",
    "selected_rom",
    "mame_audit_times",
    "last_directories",
];

fn is_retired(name: &str) -> bool {
    // Of the shared options and of each game: current MAME refuses to start with it.
    RETIRED_SETTINGS.contains(&name) || name.ends_with(".miscellaneous.offscreen_reload")
}

fn scan_unknown_table(
    stored: &Table,
    written: &Table,
    path: &mut Vec<String>,
    reset: &HashSet<&str>,
    unknown: &mut Vec<String>,
) {
    for (key, value) in stored {
        path.push(key.clone());
        let name = path.join(".");
        if !reset.contains(name.as_str()) {
            match written.get(key) {
                Some(expected) => scan_unknown_value(value, expected, path, reset, unknown),
                // A known setting that is unset is left out when saving, so
                // an empty value is not a sign of an unknown one.
                None if value_is_empty(value) => {}
                None => unknown.push(name),
            }
        }
        path.pop();
    }
}

fn scan_unknown_value(
    stored: &Value,
    written: &Value,
    path: &mut Vec<String>,
    reset: &HashSet<&str>,
    unknown: &mut Vec<String>,
) {
    match (stored, written) {
        (Value::Table(stored), Value::Table(written)) => {
            scan_unknown_table(stored, written, path, reset, unknown);
        }
        (Value::Array(stored), Value::Array(written)) => {
            for (stored, written) in stored.iter().zip(written) {
                scan_unknown_value(stored, written, path, reset, unknown);
            }
        }
        _ => {}
    }
}

fn value_is_empty(value: &Value) -> bool {
    match value {
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Table(table) => table.is_empty(),
        _ => false,
    }
}

/// Name a few settings and count the rest.
fn summarize_names(names: &[String]) -> String {
    let (named, counted) = names.split_at(names.len().min(NOTICE_LIST_LIMIT));
    let mut text = named.join(", ");
    if !counted.is_empty() {
        text += &format!(" and {} more", counted.len());
    }
    text
}

fn copy_clause(kept: &io::Result<PathBuf>, kept_as: &str) -> String {
    let path = match kept {
        Ok(path) => path,
        Err(error) => return format!("A copy of the file could not be kept ({error})."),
    };
    let name = path.file_name().unwrap_or(path.as_os_str());
    format!("{kept_as} {}.", name.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::game_properties::{Resolution, ScreenSelection, VideoMode};
    use crate::models::{GameStats, MameExecutable, SortColumn, UI_SCALE_MAX, UI_SCALE_MIN};
    use std::fs;

    const EXECUTABLE_PATHS: [&str; 2] = ["/usr/bin/mame", "/opt/mame/mame"];

    fn mame_executable(path: &str) -> MameExecutable {
        MameExecutable {
            name: "MAME".into(),
            path: path.into(),
            version: "0.289".into(),
            total_games: 48_000,
            working_games: 40_000,
        }
    }

    /// Build a configuration with representative data in every section.
    fn populated_config() -> AppConfig {
        let mut config = AppConfig {
            mame_executables: EXECUTABLE_PATHS
                .iter()
                .map(|path| mame_executable(path))
                .collect(),
            rom_paths: vec!["/collection/arcade".into(), "/collection/more".into()],
            sort_column: SortColumn::Year,
            icon_size: 48,
            ..AppConfig::default()
        };

        config.favorite_games = ["galaga", "pacman"].map(String::from).into();
        let played = GameStats {
            total_play_time: 5400,
            play_count: 3,
            last_played: Some("2026-12-05T01:25:02Z".to_owned()),
        };
        config.game_stats = [("pacman".to_owned(), played)].into();
        config.preferences.modern_black_theme = true;
        config.filter_settings.search_text = "Pac".to_owned();

        let for_all = &mut config.default_game_properties;
        for_all.miscellaneous.aspect_ratio = (16, 9);
        for_all.miscellaneous.resolution = Resolution::Custom(640, 480);
        for_all.miscellaneous.screen_number = ScreenSelection::Screen(2);

        // Two games with settings of their own.
        let own = |change: fn(&mut crate::models::GameProperties)| {
            let mut properties = for_all.clone();
            change(&mut properties);
            properties
        };
        let pacman = own(|pacman| {
            pacman.miscellaneous.custom_args = "-bench 60".to_owned();
            pacman.sound.volume_attenuation = -6;
            pacman.display.video_mode = VideoMode::BGFX;
        });
        let galaga = own(|galaga| galaga.miscellaneous.custom_args = "-nothrottle".to_owned());
        let games = [("pacman", pacman), ("galaga", galaga)];
        config.game_properties = games.map(|(name, own)| (name.to_owned(), own)).into();

        config
    }

    /// Serialize a configuration as a table that compares equal for equal
    /// settings: arrays holding sets are sorted.
    fn canonical(config: &AppConfig) -> Table {
        let mut table = Table::try_from(config).unwrap();
        sort_set(&mut table, &["favorite_games"]);
        sort_set(&mut table, &["filter_settings", "selected_manufacturers"]);
        table
    }

    fn sort_set(table: &mut Table, path: &[&str]) {
        let (last, parents) = path.split_last().unwrap();
        if let Some(Value::Array(items)) = table_at(table, parents).get_mut(*last) {
            items.sort_by_key(|item| item.as_str().unwrap().to_string());
        }
    }

    fn table_at<'a>(table: &'a mut Table, path: &[&str]) -> &'a mut Table {
        path.iter().fold(table, |table, key| {
            table.get_mut(*key).unwrap().as_table_mut().unwrap()
        })
    }

    fn first_entry_at<'a>(table: &'a mut Table, path: &[&str], array: &str) -> &'a mut Table {
        table_at(table, path)
            .get_mut(array)
            .unwrap()
            .as_array_mut()
            .unwrap()[0]
            .as_table_mut()
            .unwrap()
    }

    fn sorted_names(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    fn stored_text(config: &AppConfig) -> String {
        toml::to_string_pretty(config).unwrap()
    }

    fn entries_in(directory: &Path) -> Vec<String> {
        sorted_names(
            fs::read_dir(directory)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect(),
        )
    }

    /// A temporary directory holding a configuration file, with conveniences
    /// for inspecting what was written beside it.
    struct ConfigDir {
        temp: tempfile::TempDir,
    }

    impl ConfigDir {
        fn new() -> Self {
            Self {
                temp: tempfile::tempdir().unwrap(),
            }
        }

        fn root(&self) -> &Path {
            self.temp.path()
        }

        fn file(&self) -> PathBuf {
            self.root().join(CONFIG_FILE)
        }

        fn entries(&self) -> Vec<String> {
            entries_in(self.root())
        }

        fn contains_file(&self, text: &str) -> PathBuf {
            let path = self.file();
            fs::write(&path, text).unwrap();
            path
        }
    }

    #[test]
    fn a_file_from_an_older_version_loads_without_loss() {
        // Each removal stands for a setting added after the file was written.
        fn remove_newer_settings(table: &mut Table) {
            table.remove("icon_size");
            table.remove("game_properties_window");
            table_at(table, &["default_game_properties", "display"]).remove("throttle");
            table_at(table, &["default_game_properties", "miscellaneous"])
                .remove("switch_resolutions_to_fit");
            table_at(table, &["game_properties", "pacman"]).remove("osd_options");
            table_at(table, &["game_properties", "galaga", "screen"]).remove("frame_skipping");
            table_at(table, &["preferences"]).remove("performance");
            table_at(table, &["preferences"]).remove("ui_scale");
            table_at(table, &["filter_settings"]).remove("year_from");
            first_entry_at(table, &[], "mame_executables").remove("version");
        }

        let original = populated_config();
        let mut stored = canonical(&original);
        remove_newer_settings(&mut stored);
        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert!(parsed.is_exact());
        assert!(parsed.reset.is_empty());

        // Every stored setting keeps the value the file had.
        let mut loaded = canonical(&parsed.config);
        remove_newer_settings(&mut loaded);
        assert_eq!(loaded, stored);

        // Settings that were not stored receive a fresh installation's values.
        let defaults = AppConfig::default();
        assert_eq!(parsed.config.icon_size, defaults.icon_size);
        assert_eq!(
            parsed.config.default_game_properties.display.throttle,
            defaults.default_game_properties.display.throttle
        );
        assert_eq!(parsed.config.mame_executables[0].version, "");
        assert_eq!(parsed.config.mame_executables[0].path, EXECUTABLE_PATHS[0]);
    }

    #[test]
    fn an_unreadable_value_resets_only_itself() {
        let original = populated_config();
        let mut stored = canonical(&original);

        // Each bad value represents a different way a setting can be
        // unreadable: another version's value, a mistyped value, an unknown
        // data-carrying enum variant, a tuple of the wrong arity, a table
        // where a scalar belongs, a scalar where a table belongs, and an
        // unusable item inside a list.
        stored.insert("sort_column".into(), "NoSuchColumn".into());
        stored.insert("icon_size".into(), "huge".into());
        stored.insert("sort_column".into(), Value::Table(Table::new()));
        stored.insert("game_properties_window".into(), "wide".into());
        table_at(&mut stored, &["game_properties", "pacman", "display"])
            .insert("video_mode".into(), "Quantum".into());
        let misc = table_at(&mut stored, &["default_game_properties", "miscellaneous"]);
        let mut hologram = Table::new();
        hologram.insert("Hologram".into(), 1.into());
        misc.insert("screen_number".into(), Value::Table(hologram));
        misc.insert("aspect_ratio".into(), Value::Array(vec![16.into()]));
        stored
            .get_mut("mame_executables")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push("not an executable".into());

        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert!(!parsed.damaged);
        assert!(parsed.unknown.is_empty());
        assert_eq!(
            sorted_names(parsed.reset),
            [
                "default_game_properties.miscellaneous.aspect_ratio",
                "default_game_properties.miscellaneous.screen_number",
                "game_properties.pacman.display.video_mode",
                "game_properties_window",
                "icon_size",
                "mame_executables",
                "sort_column",
            ]
        );

        // Only the rejected settings changed. Restoring their original values
        // reproduces the configuration that was stored.
        let defaults = AppConfig::default();
        let loaded = &parsed.config;
        assert_eq!(loaded.sort_column, defaults.sort_column);
        assert_eq!(loaded.icon_size, defaults.icon_size);
        assert_eq!(loaded.mame_executables.len(), 2);
        assert_eq!(
            loaded.game_properties["pacman"].display.video_mode,
            defaults.default_game_properties.display.video_mode
        );

        let mut restored = loaded.clone();
        restored.sort_column = original.sort_column;
        restored.icon_size = original.icon_size;
        restored
            .game_properties
            .get_mut("pacman")
            .unwrap()
            .display
            .video_mode = VideoMode::BGFX;
        restored.default_game_properties.miscellaneous.screen_number = ScreenSelection::Screen(2);
        restored.default_game_properties.miscellaneous.aspect_ratio = (16, 9);
        assert_eq!(canonical(&restored), canonical(&original));
    }

    #[test]
    fn one_unreadable_value_shared_by_many_games_keeps_the_rest_of_each() {
        let mut original = populated_config();
        let template = original.game_properties["pacman"].clone();
        for index in 0..300 {
            original
                .game_properties
                .insert(format!("game{index:03}"), template.clone());
        }
        let mut stored = canonical(&original);
        for (_, game) in table_at(&mut stored, &["game_properties"]).iter_mut() {
            table_at(game.as_table_mut().unwrap(), &["sound"])
                .insert("sound_mode".into(), "Tube".into());
        }

        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert_eq!(parsed.reset.len(), 302);
        assert!(
            parsed
                .reset
                .iter()
                .all(|name| name.ends_with(".sound.sound_mode"))
        );
        assert_eq!(parsed.config.game_properties.len(), 302);
        for (name, game) in &parsed.config.game_properties {
            let expected = &original.game_properties[name];
            assert_eq!(
                game.sound.volume_attenuation,
                expected.sound.volume_attenuation
            );
            assert_eq!(
                game.miscellaneous.custom_args,
                expected.miscellaneous.custom_args
            );
            assert_eq!(game.display.video_mode, expected.display.video_mode);
        }
        assert_eq!(parsed.config.favorite_games, original.favorite_games);
    }

    #[test]
    fn a_file_cut_short_keeps_what_was_written_before_the_cut() {
        let config = populated_config();
        let text = stored_text(&config);
        // Cut in the middle of a line of the last table, as an interrupted
        // write would.
        let last_table = text.rfind("\n[preferences").unwrap();
        let cut = last_table + text[last_table..].find(" = ").unwrap() + 2;

        let parsed = parse_config(&text[..cut]);

        assert!(parsed.damaged);
        assert!(parsed.reset.is_empty());
        let loaded = &parsed.config;
        assert_eq!(loaded.favorite_games, config.favorite_games);
        assert_eq!(loaded.rom_paths, config.rom_paths);
        assert_eq!(loaded.game_stats["pacman"].total_play_time, 5400);
        assert_eq!(
            loaded.game_properties["pacman"].sound.volume_attenuation,
            -6
        );
        assert_eq!(loaded.sort_column, SortColumn::Year);
    }

    #[test]
    fn a_file_cut_short_inside_a_list_keeps_what_was_written_before_the_list() {
        let mut config = populated_config();
        config.selected_mame_index = 1;
        let text = stored_text(&config);

        // Cut inside a list of the last table: everything before it survives.
        let opening = "lightgun_mappings = [\n";
        let cut = text.rfind(opening).unwrap() + opening.len();
        let parsed = parse_config(&text[..cut + 8]);
        assert!(parsed.damaged);
        assert_eq!(parsed.config.favorite_games, config.favorite_games);
        assert_eq!(parsed.config.rom_paths, config.rom_paths);
        assert_eq!(parsed.config.game_stats["pacman"].total_play_time, 5400);

        // Cut inside one of the first lists: only what precedes it survives.
        let opening = "favorite_games = [\n";
        let cut = text.find(opening).unwrap() + opening.len();
        let parsed = parse_config(&text[..cut + 6]);
        assert!(parsed.damaged);
        assert_eq!(parsed.config.rom_paths, config.rom_paths);
        assert!(parsed.config.favorite_games.is_empty());
        assert_eq!(parsed.config.selected_mame_index, 0);
    }

    #[test]
    fn a_long_damaged_part_costs_later_settings_but_not_the_first() {
        let config = populated_config();
        let endless = format!("\n[broken]\nlist = [\n{}", "1,\n".repeat(50));
        let damaged = stored_text(&config) + &endless;
        let error = toml::from_str::<Table>(&damaged).unwrap_err();
        let read = |budget| readable_prefix(&damaged, &error, budget);

        // Given the time to step back over the list, all before it is read.
        let whole = read(PREFIX_PARSE_BUDGET);
        assert_eq!(whole["broken"], Value::Table(Table::new()));
        assert!(whole.contains_key("game_stats"));

        // Otherwise it is what stands before the first table.
        let start = read(damaged.len() * 10);
        assert!(!start.contains_key("game_stats"));
        let start: AppConfig = start.try_into().unwrap();
        assert_eq!(start.favorite_games, config.favorite_games);
        assert_eq!(start.sort_column, SortColumn::Year);
        assert_eq!(start.rom_paths, config.rom_paths);
    }

    #[test]
    fn interface_size_defaults_to_normal_and_stays_within_bounds() {
        // A file written before the setting existed.
        let mut stored = canonical(&populated_config());
        table_at(&mut stored, &["preferences"]).remove("ui_scale");
        let parsed = parse_config(&toml::to_string(&stored).unwrap());
        assert!(parsed.is_exact());
        assert_eq!(parsed.config.preferences.ui_scale, 1.0);

        for (written, expected) in [
            (1.5, 1.5),
            (9.0, UI_SCALE_MAX),
            (0.1, UI_SCALE_MIN),
            (-3.0, UI_SCALE_MIN),
            (f64::NAN, 1.0),
        ] {
            table_at(&mut stored, &["preferences"]).insert("ui_scale".into(), written.into());
            let parsed = parse_config(&toml::to_string(&stored).unwrap());
            assert_eq!(
                parsed.config.preferences.clamped_ui_scale(),
                expected,
                "{written}"
            );
        }
    }

    #[test]
    fn settings_of_another_version_are_named_and_the_known_ones_kept() {
        let original = populated_config();
        let mut stored = canonical(&original);
        stored.insert("last_selected_game".into(), "pacman".into());
        stored.insert("window_maximized".into(), true.into());
        table_at(&mut stored, &["preferences"]).insert("future_flag".into(), 3.into());
        table_at(&mut stored, &["game_properties", "pacman", "display"])
            .insert("hdr".into(), true.into());
        // A known setting that is merely unset is not a sign of another version.
        stored.insert("extra_rom_dirs".into(), Value::Array(Vec::new()));

        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert!(!parsed.damaged);
        assert!(parsed.reset.is_empty());
        assert_eq!(
            sorted_names(parsed.unknown),
            [
                "game_properties.pacman.display.hdr",
                "last_selected_game",
                "preferences.future_flag",
                "window_maximized",
            ]
        );
        assert_eq!(canonical(&parsed.config), canonical(&original));
    }

    #[test]
    fn a_file_that_cannot_be_used_exactly_is_copied_before_anything_replaces_it() {
        let dir = ConfigDir::new();
        let mut stored = canonical(&populated_config());
        stored.insert("sort_column".into(), "NoSuchColumn".into());
        stored.insert("window_maximized".into(), true.into());
        let original = toml::to_string(&stored).unwrap();
        let path = dir.contains_file(&original);

        let loaded = load_config_from(&path);
        let notice = loaded.notice.expect("the user must be told");
        assert!(
            notice.contains("reset to their defaults: sort_column."),
            "{notice}"
        );
        assert!(notice.contains("next saved: window_maximized."), "{notice}");

        // Loading leaves the file alone and keeps one copy of it.
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let files = dir.entries();
        assert_eq!(files.len(), 2, "{files:?}");
        assert!(files[1].starts_with(file::COPY_PREFIX));
        let copy = dir.root().join(&files[1]);
        assert!(notice.contains(&files[1]), "{notice}");
        assert_eq!(fs::read_to_string(&copy).unwrap(), original);

        // Starting again without saving does not pile up identical copies.
        assert!(load_config_from(&path).notice.is_some());
        assert_eq!(dir.entries(), files);

        // Saving replaces the file; the copy still holds what was found.
        save_config_to(&path, &loaded.config).unwrap();
        assert_ne!(fs::read_to_string(&path).unwrap(), original);
        assert_eq!(fs::read_to_string(&copy).unwrap(), original);
        assert_eq!(dir.entries(), files);
        let reloaded = load_config_from(&path);
        assert_eq!(reloaded.notice, None);
        assert_eq!(canonical(&reloaded.config), canonical(&loaded.config));
    }

    #[test]
    fn tests_do_not_use_the_configuration_of_the_user() {
        let path = config_path().unwrap();
        assert!(!path.starts_with(dirs::config_dir().unwrap()));
    }

    #[test]
    fn a_missing_file_gives_default_settings_without_a_notice() {
        let dir = ConfigDir::new();
        let loaded = load_config_from(&dir.file());

        assert_eq!(loaded.notice, None);
        assert_eq!(canonical(&loaded.config), canonical(&AppConfig::default()));
        assert!(dir.entries().is_empty());
    }

    #[test]
    fn text_that_is_not_utf8_is_kept_as_found() {
        let dir = ConfigDir::new();
        let mut bytes = toml::to_string(&canonical(&populated_config()))
            .unwrap()
            .into_bytes();
        let position = bytes.windows(3).position(|text| text == b"Pac").unwrap();
        bytes[position] = 0xFF;
        let path = dir.file();
        fs::write(&path, &bytes).unwrap();

        let loaded = load_config_from(&path);
        let notice = loaded.notice.unwrap();
        assert!(notice.contains("not valid UTF-8"), "{notice}");
        assert_eq!(loaded.config.favorite_games.len(), 2);
        let files = dir.entries();
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(fs::read(dir.root().join(&files[1])).unwrap(), bytes);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_moved_aside() {
        let dir = ConfigDir::new();
        // A directory in place of the file cannot be read, whoever runs the
        // test, and stands for any file the application may not read.
        let path = dir.file();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("contents"), "kept").unwrap();

        let loaded = load_config_from(&path);
        let notice = loaded.notice.unwrap();
        assert!(notice.contains("could not be read"), "{notice}");
        assert!(!path.exists());

        let files = dir.entries();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].starts_with(file::COPY_PREFIX));
        assert!(notice.contains(&files[0]), "{notice}");
        assert_eq!(
            fs::read_to_string(dir.root().join(&files[0]).join("contents")).unwrap(),
            "kept"
        );

        // The next save writes a new file instead of failing.
        save_config_to(&path, &loaded.config).unwrap();
        assert_eq!(load_config_from(&path).notice, None);
    }

    #[test]
    fn saving_replaces_the_file_whole_and_leaves_nothing_behind() {
        let dir = ConfigDir::new();
        let path = dir.root().join("nested").join(CONFIG_FILE);
        let config = populated_config();

        save_config_to(&path, &config).unwrap();
        save_config_to(&path, &config).unwrap();
        assert_eq!(entries_in(path.parent().unwrap()), [CONFIG_FILE]);

        let loaded = load_config_from(&path);
        assert_eq!(loaded.notice, None);
        assert_eq!(canonical(&loaded.config), canonical(&config));
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_a_symbolic_link_and_the_permissions_of_its_target() {
        use std::os::unix::fs::PermissionsExt;

        let dir = ConfigDir::new();
        let dotfiles = dir.root().join("dotfiles");
        let config_home = dir.root().join("config");
        fs::create_dir_all(&dotfiles).unwrap();
        fs::create_dir_all(&config_home).unwrap();
        let target = dotfiles.join("oxmameui.toml");
        let path = config_home.join(CONFIG_FILE);
        fs::write(&target, "").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();

        let config = populated_config();
        save_config_to(&path, &config).unwrap();

        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(entries_in(&dotfiles), ["oxmameui.toml"]);
        assert_eq!(entries_in(&config_home), [CONFIG_FILE]);
        assert_eq!(
            canonical(&load_config_from(&path).config),
            canonical(&config)
        );
    }

    #[test]
    fn the_former_name_of_the_games_filter_is_read_without_a_warning() {
        let mut stored = Table::try_from(AppConfig::default()).unwrap();
        let preferences = stored["preferences"].as_table_mut().unwrap();
        preferences.remove("modern_games_only");
        preferences.insert("modern_arcade_only".into(), false.into());

        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert!(parsed.is_exact());
        assert!(!parsed.config.preferences.modern_games_only);
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_dangling_symbolic_link_keeps_the_link_and_creates_target() {
        use std::os::unix::fs::symlink;

        let dir = ConfigDir::new();
        let config_home = dir.root().join("config");
        let dotfiles = dir.root().join("dotfiles");
        fs::create_dir_all(&config_home).unwrap();
        fs::create_dir_all(&dotfiles).unwrap();
        let target = dotfiles.join("oxmameui.toml");
        let path = config_home.join(CONFIG_FILE);
        symlink(Path::new("../dotfiles/oxmameui.toml"), &path).unwrap();
        assert!(!target.exists());

        let config = populated_config();
        save_config_to(&path, &config).unwrap();

        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(target.is_file());
        assert_eq!(
            canonical(&load_config_from(&path).config),
            canonical(&config)
        );
        assert_eq!(entries_in(&config_home), [CONFIG_FILE]);
        assert_eq!(entries_in(&dotfiles), ["oxmameui.toml"]);
    }

    #[cfg(unix)]
    #[test]
    fn saving_does_not_follow_a_predictable_temporary_symbolic_link() {
        use std::os::unix::fs::symlink;

        let dir = ConfigDir::new();
        let path = dir.file();
        let victim = dir.root().join("victim");
        fs::write(&victim, "untouched").unwrap();
        let predictable = dir
            .root()
            .join(format!("{CONFIG_FILE}.tmp-{}", std::process::id()));
        symlink(&victim, &predictable).unwrap();

        save_config_to(&path, &populated_config()).unwrap();

        assert_eq!(fs::read_to_string(&victim).unwrap(), "untouched");
        assert!(fs::symlink_metadata(&path).unwrap().file_type().is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_backup_symlink_is_not_reused_as_the_preserved_copy() {
        use std::os::unix::fs::symlink;

        let dir = ConfigDir::new();
        let mut stored = canonical(&populated_config());
        stored.insert("sort_column".into(), "NoSuchColumn".into());
        let original = toml::to_string(&stored).unwrap();
        let path = dir.contains_file(&original);
        let decoy_name = format!("{}00000000-000000", file::COPY_PREFIX);
        let decoy = dir.root().join(&decoy_name);
        symlink(&path, &decoy).unwrap();

        let loaded = load_config_from(&path);
        assert!(loaded.notice.is_some());

        let files = dir.entries();
        assert_eq!(files.len(), 3, "{files:?}");
        let preserved = files
            .iter()
            .find(|name| *name != CONFIG_FILE && **name != decoy_name)
            .expect("a fresh regular backup beside the symbolic link");
        let preserved_path = dir.root().join(preserved);
        assert!(
            fs::symlink_metadata(&preserved_path)
                .unwrap()
                .file_type()
                .is_file()
        );
        assert_eq!(fs::read_to_string(&preserved_path).unwrap(), original);

        save_config_to(&path, &loaded.config).unwrap();
        assert_eq!(fs::read_to_string(&preserved_path).unwrap(), original);
    }

    #[test]
    fn settings_of_the_removed_interfaces_are_dropped_without_a_warning() {
        let original = populated_config();
        let mut stored = canonical(&original);
        stored.insert("theme".into(), "RetroAmber".into());
        stored.insert("view_mode".into(), "List".into());
        stored.insert("hidden_categories".into(), vec!["Mahjong"].into());
        table_at(&mut stored, &["filter_settings"]).insert("cpu_filter".into(), "Z80".into());
        let preferences = table_at(&mut stored, &["preferences"]);
        preferences.insert("ui_shell".into(), "LegacyDock".into());
        preferences.insert("use_dock_layout".into(), true.into());
        for retired in [
            ("show_filters", true.into()),
            ("use_mame_audit", true.into()),
            ("assume_merged_sets", true.into()),
            ("selected_rom", "pacman".into()),
        ] {
            stored.insert(retired.0.into(), retired.1);
        }
        stored.insert(
            "last_directories".into(),
            Value::Table(Table::from_iter([("roms".to_owned(), "/games".into())])),
        );
        stored.insert(
            "mame_audit_times".into(),
            Value::Table(Table::from_iter([("pacman".to_owned(), "2026".into())])),
        );
        table_at(&mut stored, &["default_game_properties", "miscellaneous"])
            .insert("offscreen_reload".into(), true.into());
        table_at(&mut stored, &["game_properties", "pacman", "miscellaneous"])
            .insert("offscreen_reload".into(), true.into());

        let parsed = parse_config(&toml::to_string(&stored).unwrap());

        assert!(parsed.is_exact(), "{:?}", parsed.unknown);
        assert_eq!(canonical(&parsed.config), canonical(&original));
    }

    #[test]
    fn the_background_saver_keeps_the_newest_settings_and_flushes_them() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let mut saver = ConfigSaver::new();
        saver.queue(path.clone(), "first = 1\n".to_owned()).unwrap();
        saver
            .queue(path.clone(), "second = 2\n".to_owned())
            .unwrap();
        saver.flush();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second = 2\n");

        saver.queue(path.clone(), "third = 3\n".to_owned()).unwrap();
        drop(saver);
        assert_eq!(fs::read_to_string(&path).unwrap(), "third = 3\n");
    }
}
