//! What the parts of OxMameUI tell each other about, and what is saved.

pub mod config;
pub mod filters;
pub mod game;
pub mod game_properties;
pub mod keyboard;
pub mod query;
pub(crate) mod tables;

pub use config::*;
pub use filters::*;
pub use game::*;
pub use game_properties::*;
pub use query::GameQuery;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tables::settings;

/// How far the list of games is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoadingStage {
    /// Not asked for yet.
    Idle,
    /// MAME is telling which games it knows.
    LoadingMame,
    /// The files of the games are being looked for.
    ScanningRoms,
    Complete,
    Error,
}

settings! {
    /// How much a game was played.
    GameStats {
        play_count: u32 = 0,
        /// In the form of RFC 3339.
        last_played: Option<String> = None,
        /// In seconds.
        total_play_time: u32 = 0,
    }

    /// How the window looks and what the library shows.
    Preferences {
        /// Language of the interface and messages, by the code of its YAML file.
        language: String = "en".into(),
        window_width: f32 = 1280.0,
        window_height: f32 = 720.0,
        ui_scale: f32 = 1.0,
        modern_light_theme: bool = false,
        modern_black_theme: bool = false,
        modern_accent: String = "yellow".into(),
        modern_animations: bool = true,
        enable_toast_notifications: bool = true,
        modern_start_home: bool = true,
        /// Arcade mode as soon as the games are read, whatever the page above.
        start_in_arcade: bool = false,
        /// Arcade mode shows other games by itself when nobody touches it.
        arcade_attract: bool = true,
        /// Videos instead of snapshots, where there is one.
        arcade_videos: bool = true,
        library_videos: bool = true,
        video_sound: bool = false,
        /// How long the videos made here are.
        video_seconds: u32 = 30,
        /// Delete a recording of MAME once there is a small video of it.
        delete_recordings: bool = false,

        modern_collection: String = "available".into(),
        #[serde(alias = "modern_arcade_only")]
        modern_games_only: bool = true,
        modern_hide_gambling: bool = false,
        modern_hide_pocket: bool = false,
        modern_hide_mature: bool = false,
        modern_working_only: bool = false,
        /// Genres without a tick in the sidebar.
        #[serde(skip_serializing_if = "BTreeSet::is_empty")]
        hidden_genres: BTreeSet<String> = BTreeSet::new(),

        /// Pictures instead of a table.
        modern_grid: bool = true,
        modern_tile_width: f32 = 200.0,
        modern_tile_art: TileArt = TileArt::Screen,
        modern_show_preview: bool = true,
        modern_show_maker: bool = true,
        modern_show_year: bool = true,
        modern_show_set: bool = true,

        performance: PerformanceSettings = PerformanceSettings::default(),
    }

    PerformanceSettings {
        /// Start MAME with what makes games run well on slow computers.
        auto_mame_performance: bool = true,
        /// Read the icons of games when they come into view.
        enable_lazy_icons: bool = true,
    }
}

/// The picture that stands for a game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileArt {
    #[default]
    Screen,
    Title,
    Flyer,
}

/// What the library is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortColumn {
    #[default]
    Name,
    Manufacturer,
    Year,
    Category,
    Status,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

/// Bounds of the interface size. Beyond them the window stops being usable.
pub const UI_SCALE_MIN: f32 = 0.8;
pub const UI_SCALE_MAX: f32 = 2.5;

/// Interface sizes offered by name in the settings.
pub const UI_SCALE_PRESETS: [(&str, f32); 5] = [
    ("Normal", 1.0),
    ("Large", 1.25),
    ("Larger", 1.5),
    ("Huge", 1.75),
    ("Maximum", 2.0),
];

impl GameStats {
    /// The time played in words, once there is some.
    pub fn time_played(&self) -> Option<String> {
        let minutes = self.total_play_time / 60;
        Some(match (minutes / 60, minutes % 60) {
            _ if self.total_play_time == 0 => return None,
            (0, 0) => crate::tr!("less than a minute").to_owned(),
            (0, minutes) => crate::trf!("{} min", minutes),
            (hours, minutes) => crate::trf!("{} h {} min", hours, minutes),
        })
    }
}

impl Preferences {
    /// Whether the "Working games only" switch lets it show.
    pub fn shows_driver(&self, game: &Game) -> bool {
        !self.modern_working_only || game.driver_status != "preliminary"
    }

    /// Whether its genre has a tick in the sidebar.
    pub fn shows_genre(&self, game: &Game) -> bool {
        self.hidden_genres.is_empty() || !self.hidden_genres.contains(game.genre())
    }

    /// Whether one of the switches that hide slot machines, electronic pocket
    /// games and adult games is on for it.
    pub fn hides_kind(&self, game: &Game) -> bool {
        self.modern_hide_gambling && game.is_gambling()
            || self.modern_hide_pocket && game.is_pocket_game()
            || self.modern_hide_mature && game.is_mature()
    }

    /// Whether "Games only" and the switches that hide kinds let it show.
    /// Chips, boards and BIOS sets never do.
    pub fn shows_kind(&self, game: &Game) -> bool {
        if !game.is_machine() {
            return false;
        }
        if self.modern_games_only && !game.is_game() {
            return false;
        }
        !self.hides_kind(game)
    }

    /// The interface size, kept within usable bounds whatever was stored.
    pub fn clamped_ui_scale(&self) -> f32 {
        if self.ui_scale.is_finite() {
            self.ui_scale.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
        } else {
            1.0
        }
    }
}
