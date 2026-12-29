//! Everything OxMameUI remembers between two starts.

use super::game_properties::GameProperties;
use super::tables::settings;
use super::{FilterSettings, GameStats, Preferences, SortColumn, SortDirection};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::path::PathBuf;

const ICON_SIZES: RangeInclusive<u32> = 4..=512;

settings! {
    /// The size and place of a window.
    WindowSettings {
        width: f32 = 600.0,
        height: f32 = 550.0,
        =>
        pos_x pos_y: Option<f32>;
    }

    /// A MAME that was found or chosen.
    MameExecutable {
        name: String = String::new(),
        path: String = String::new(),
        version: String = String::new(),
        total_games: usize = 0,
        working_games: usize = 0,
    }

    /// A search with a name, to use it again.
    SavedFilter {
        name: String = String::new(),
        query: String = String::new(),
    }

    AppConfig {
        selected_mame_index: usize = 0,
        filter_settings: FilterSettings = Default::default(),
        sort_column: SortColumn = Default::default(),
        sort_direction: SortDirection = Default::default(),
        default_game_properties: GameProperties = Default::default(),
        show_filters: bool = false,
        show_rom_icons: bool = true,
        icon_size: u32 = 32,
        max_cached_icons: usize = 500,
        use_mame_audit: bool = false,
        assume_merged_sets: bool = false,
        game_properties_window: WindowSettings = Default::default(),
        preferences: Preferences = Default::default(),
        =>
        mame_executables: Vec<MameExecutable>;
        rom_dirs rom_paths sample_paths extra_rom_dirs software_rom_paths
        extra_asset_dirs: Vec<PathBuf>;
        artwork_path snap_path cabinet_path title_path flyer_path marquee_path
        wheel_path video_path pcb_path cheats_path icons_path ctrlr_path crosshair_path font_path
        plugins_path language_path sw_path hash_path ini_path home_path history_path
        mameinfo_dat_path hiscore_dat_path gameinit_dat_path command_dat_path
        catver_ini_path cfg_path nvram_path input_path state_path diff_path
        comment_path bgfx_path: Option<PathBuf>;
        saved_filters: Vec<SavedFilter>;
        active_filter: Option<String>;
        game_preferred_mame: HashMap<String, usize>;
        favorite_games: HashSet<String>;
        game_stats: HashMap<String, GameStats>;
        game_properties: HashMap<String, GameProperties>;
        selected_rom: Option<String>;
        mame_audit_times: HashMap<String, String>;
        last_directories: HashMap<String, PathBuf>;
    }
}

impl AppConfig {
    /// Where the files of games are: the folders with ROMs, then those with CHDs.
    pub fn game_folders(&self) -> impl Iterator<Item = &PathBuf> {
        self.rom_paths.iter().chain(&self.extra_rom_dirs)
    }

    /// The MAME that is used, if one was chosen.
    pub fn mame(&self) -> Option<&MameExecutable> {
        self.mame_executables.get(self.selected_mame_index)
    }

    /// Use another program in place of the chosen MAME.
    pub fn replace_mame(&mut self, path: &str, version: &str) {
        let index = self.selected_mame_index;
        let mame = match self.mame_executables.get_mut(index) {
            Some(mame) => mame,
            None => {
                let name = "MAME".to_owned();
                self.add_mame(MameExecutable {
                    name,
                    ..Default::default()
                })
            }
        };
        (mame.path, mame.version) = (path.to_owned(), version.to_owned());
    }

    /// Use a MAME that was downloaded. Returns whether it was not used before.
    pub fn use_downloaded_mame(&mut self, path: &str, version: &str) -> bool {
        let was_used = self.mame().is_some_and(|mame| mame.path == path);
        let known = self
            .mame_executables
            .iter()
            .position(|mame| mame.path == path);
        if let Some(known) = known {
            self.selected_mame_index = known;
        } else {
            self.add_mame(MameExecutable {
                name: crate::trf!("MAME {} (downloaded)", version),
                path: path.to_owned(),
                version: version.to_owned(),
                ..Default::default()
            });
        }
        !was_used
    }

    fn add_mame(&mut self, mame: MameExecutable) -> &mut MameExecutable {
        self.selected_mame_index = self.mame_executables.len();
        self.mame_executables.push(mame);
        &mut self.mame_executables[self.selected_mame_index]
    }

    /// Take a MAME off the list. The chosen one stays chosen.
    pub fn forget_mame(&mut self, path: &str) {
        let chosen = self.mame().map(|mame| mame.path.clone());
        self.mame_executables.retain(|mame| mame.path != path);
        let still = |mame: &MameExecutable| Some(&mame.path) == chosen.as_ref();
        self.selected_mame_index = self.mame_executables.iter().position(still).unwrap_or(0);
    }

    /// Put right what a file changed by hand can have made unusable.
    pub fn repaired(mut self) -> Self {
        let last = self.mame_executables.len().saturating_sub(1);
        if !self.mame_executables.is_empty() {
            self.selected_mame_index = self.selected_mame_index.min(last);
        }
        self.icon_size = self.icon_size.clamp(*ICON_SIZES.start(), *ICON_SIZES.end());

        let window = &mut self.game_properties_window;
        let first = WindowSettings::default();
        make_a_length(&mut window.width, first.width);
        make_a_length(&mut window.height, first.height);
        for place in [&mut window.pos_x, &mut window.pos_y] {
            *place = place.filter(|place| place.is_finite());
        }

        let preferences = &mut self.preferences;
        let first = Preferences::default();
        make_a_length(&mut preferences.window_width, first.window_width);
        make_a_length(&mut preferences.window_height, first.window_height);
        make_a_length(&mut preferences.modern_tile_width, first.modern_tile_width);
        preferences.ui_scale = preferences.clamped_ui_scale();
        self
    }
}

fn make_a_length(value: &mut f32, otherwise: f32) {
    if !(value.is_finite() && *value > 0.0) {
        *value = otherwise;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(config: &AppConfig) -> toml::Table {
        toml::Table::try_from(config).unwrap()
    }

    #[test]
    fn the_chosen_mame_is_the_one_that_was_named_last() {
        let mut config = AppConfig::default();
        assert!(config.mame().is_none());
        config.replace_mame("/usr/bin/mame", "0.280");
        config.replace_mame("/usr/games/mame", "0.281");
        assert_eq!(config.mame_executables.len(), 1);
        assert_eq!(config.mame().unwrap().version, "0.281");

        assert!(config.use_downloaded_mame("/new", "0.289"));
        assert!(!config.use_downloaded_mame("/new", "0.289"));
        assert_eq!(config.mame().unwrap().name, "MAME 0.289 (downloaded)");
        assert!(config.use_downloaded_mame("/newer", "0.290"));
        config.forget_mame("/new");
        assert_eq!(config.mame().unwrap().path, "/newer");
        assert_eq!(config.selected_mame_index, 1);
        config.forget_mame("/newer");
        assert_eq!(config.mame().unwrap().path, "/usr/games/mame");

        // A list that was changed by hand can lack the chosen one.
        config.selected_mame_index = 7;
        assert!(config.use_downloaded_mame("/newest", "0.291"));
        assert_eq!(config.mame().unwrap().path, "/newest");
    }

    #[test]
    fn what_is_saved_comes_back() {
        let played = GameStats {
            play_count: 7,
            last_played: Some("2025-01-02".to_owned()),
            total_play_time: 123,
        };
        let mut config = AppConfig {
            mame_executables: vec![MameExecutable {
                path: "/opt/mame".to_owned(),
                total_games: 42,
                ..MameExecutable::default()
            }],
            rom_paths: vec!["/games".into(), "/more games".into()],
            snap_path: Some("/pictures".into()),
            sort_column: SortColumn::Year,
            sort_direction: SortDirection::Descending,
            favorite_games: HashSet::from(["pacman".to_owned()]),
            game_stats: HashMap::from([("pacman".to_owned(), played)]),
            game_preferred_mame: HashMap::from([("pacman".to_owned(), 2)]),
            last_directories: HashMap::from([("roms".to_owned(), "/games".into())]),
            ..AppConfig::default()
        };
        config.filter_settings.hide_romless_systems = false;
        config.preferences.ui_scale = 1.5;
        let mut own = GameProperties::default();
        own.sound.sample_rate = 8000;
        config.game_properties.insert("galaga".to_owned(), own);

        let text = toml::to_string_pretty(&config).unwrap();
        let read: AppConfig = toml::from_str(&text).unwrap();
        assert_eq!(read, config);
        assert_eq!(read.clone().repaired(), config);
    }

    #[test]
    fn what_is_absent_is_not_saved_and_gets_its_first_value() {
        let table = saved(&AppConfig::default());
        for (name, value) in &table {
            let nothing = value.as_array().is_some_and(Vec::is_empty);
            assert!(!nothing, "{name} is saved for nothing");
        }
        assert!(!table.contains_key("snap_path") && !table.contains_key("game_stats"));

        let mut table = saved(&AppConfig {
            rom_paths: vec!["/games".into()],
            ..AppConfig::default()
        });
        let filters = table["filter_settings"].as_table_mut().unwrap();
        assert!(filters.remove("hide_romless_systems").is_some());
        table.remove("preferences");
        let read: AppConfig = table.try_into().unwrap();
        assert!(read.filter_settings.hide_romless_systems);
        assert_eq!(read.preferences, Preferences::default());
        assert_eq!(read.rom_paths, [PathBuf::from("/games")]);
    }

    #[test]
    fn unusable_values_are_put_right() {
        let mut config = AppConfig {
            mame_executables: vec![MameExecutable::default()],
            selected_mame_index: 99,
            icon_size: 0,
            ..AppConfig::default()
        };
        config.game_properties_window.width = -10.0;
        config.game_properties_window.pos_x = Some(f32::INFINITY);
        config.preferences.window_width = 0.0;
        config.preferences.modern_tile_width = f32::NAN;
        config.preferences.ui_scale = f32::INFINITY;
        let expected = AppConfig {
            mame_executables: vec![MameExecutable::default()],
            icon_size: 4,
            ..AppConfig::default()
        };
        assert_eq!(config.repaired(), expected);

        let mut large = AppConfig::default();
        large.preferences.ui_scale = 40.0;
        assert_eq!(
            large.repaired().preferences.ui_scale,
            crate::models::UI_SCALE_MAX
        );
    }
}
