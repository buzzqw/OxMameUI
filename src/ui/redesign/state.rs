//! Transient interface state owned by the modern redesign shell.

use crate::{tr, trf};
use std::collections::HashSet;

use crate::models::{LoadingStage, RomStatus};
use crate::ui::panels::artwork_loader::ArtworkLoader;
use crate::ui::panels::video_player::VideoPlayer;
use eframe::egui;

/// Top-level page displayed by the redesign shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RedesignScreen {
    #[default]
    Library,
    Home,
    Detail,
    SoftwareLists,
    /// Distraction-free arcade view intended for gamepads and distance viewing.
    Cabinet,
    Verification,
    Activity,
    Settings,
}

/// Sections of a single game's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailTab {
    #[default]
    Overview,
    Media,
    History,
    Rom,
}

/// Entries shown in the primary navigation bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedesignNavTab {
    Home,
    Library,
    Verification,
    Activity,
    Settings,
}

/// Named, persistent views over the game collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RedesignCollection {
    #[default]
    AllGames,
    Available,
    Favorites,
    /// Previously started games, ordered with the most recently played first.
    Played,
    Missing,
    Issues,
}

impl RedesignCollection {
    /// Identifier persisted in the configuration file.
    pub fn key(self) -> &'static str {
        match self {
            Self::AllGames => "all",
            Self::Available => "available",
            Self::Favorites => "favorites",
            Self::Played => "played",
            Self::Missing => "missing",
            Self::Issues => "issues",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "all" => Self::AllGames,
            "available" => Self::Available,
            "favorites" => Self::Favorites,
            "played" => Self::Played,
            "missing" => Self::Missing,
            "issues" => Self::Issues,
            _ => Self::Available,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AllGames => tr!("All games"),
            Self::Available => tr!("Ready to play"),
            Self::Favorites => tr!("Favorites"),
            Self::Played => tr!("Played"),
            Self::Missing => tr!("Missing ROMs"),
            Self::Issues => tr!("With problems"),
        }
    }

    /// Hand-curated or history-based views that ignore the general filters,
    /// including the clone collapsing rule.
    pub fn is_personal(self) -> bool {
        matches!(self, Self::Favorites | Self::Played)
    }

    /// Whether games with files in this state are in it. The favorites and the
    /// games played are chosen by the user, whatever their state.
    pub fn matches_status(self, status: RomStatus) -> bool {
        use RomStatus::{Available, Missing, Unknown};
        match self {
            Self::Available => status == Available,
            Self::Missing => status == Missing,
            // All that is there but not as it should be.
            Self::Issues => !matches!(status, Available | Missing | Unknown),
            Self::AllGames | Self::Favorites | Self::Played => true,
        }
    }
}

/// The pages of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Mame,
    Media,
    Appearance,
    Arcade,
    Input,
    Defaults,
    Performance,
    Shaders,
}

/// Ten years, by the first of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YearDecade(u16);

impl YearDecade {
    /// Those that a library can be narrowed down to.
    pub fn choices() -> impl Iterator<Item = Self> {
        (1960..2030).step_by(10).map(Self)
    }

    pub fn label(self) -> String {
        trf!("{}s", self.0)
    }

    /// The first and the last year.
    pub fn range(self) -> (u16, u16) {
        (self.0, self.0 + 9)
    }
}

/// Internal signature of the filters most recently copied into the filter
/// engine; used to skip redundant synchronisation work.
#[derive(Default, Clone, PartialEq, Eq)]
struct SyncedFilterKey {
    collection: RedesignCollection,
    chd_only: bool,
    manufacturer: Option<String>,
    decade: Option<YearDecade>,
    search: String,
}

/// How many games a collection lists, and how many with all their clones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TitleCount {
    pub titles: usize,
    pub versions: usize,
}

impl From<usize> for TitleCount {
    fn from(count: usize) -> Self {
        Self {
            titles: count,
            versions: count,
        }
    }
}

/// Aggregated counts shown beside the sidebar entries.
#[derive(Default, Clone)]
pub struct SidebarStats {
    pub all: TitleCount,
    pub available: TitleCount,
    pub favorites: usize,
    pub played: usize,
    pub missing: TitleCount,
    pub issues: TitleCount,
    pub chd_count: usize,
    pub manufacturers: Vec<(String, usize)>,
    /// Genres present in the current collection, most frequent first.
    pub genres: Vec<(String, usize)>,
    pub genres_collection: RedesignCollection,
    pub decades: Vec<YearDecade>,
    pub games_len: usize,
}

/// One displayed row of the library table. Clones are nested below their
/// parent when collapsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableRow {
    Parent { index: usize, clone_count: usize },
    Clone { index: usize },
}

/// Delayed single-click navigation: waits for the double-click interval to
/// expire so a double click can launch the game instead of opening its page.
#[derive(Debug, Clone, Copy)]
pub struct PendingOpen {
    pub game_index: usize,
    pub deadline: f64,
    pub click_pos: egui::Pos2,
}

/// State shared by all screens of the redesign shell.
pub struct RedesignState {
    pub screen: RedesignScreen,
    pub setup_open: bool,
    pub setup: super::views::setup::SetupState,
    pub detail_game_index: Option<usize>,
    pub detail_tab: DetailTab,
    /// Artwork opened in the enlarged preview: (label, texture).
    pub detail_zoom: Option<(String, egui::TextureHandle)>,
    pub collection: RedesignCollection,
    pub collection_restored: bool,
    /// Whether the restored collection was checked against the loaded games.
    pub collection_checked: bool,
    /// Number of games observed on the previous frame; the sidebar is omitted
    /// on narrow windows, so its counters cannot detect a reload.
    tracked_game_count: usize,
    /// Identity of the game storage last seen, to notice a same-length reload.
    tracked_games_identity: usize,
    /// Loading stage on the previous frame.
    tracked_loading_stage: LoadingStage,
    /// Last `hide_romless_systems` value announced to the view; cannot rely on
    /// sidebar stats because the sidebar is not rendered on narrow windows.
    tracked_hide_romless_systems: Option<bool>,
    /// Highlighted table game, also used by the preview panel.
    pub cursor: Option<usize>,
    /// One-shot request to scroll the highlighted row into view.
    pub scroll_to_cursor: bool,
    /// Whether the preview panel was drawn during the last library frame.
    pub preview_visible: bool,
    /// Whether the search box held focus this frame, making Enter its key.
    pub search_had_focus: bool,
    pub filter_dialog: Option<super::views::saved_filters::FilterDialog>,
    /// Its text box has to get the focus.
    pub filter_dialog_opened: bool,
    pub selected_manufacturer: Option<String>,
    pub selected_genre: Option<String>,
    pub year_decade: Option<YearDecade>,
    pub chd_only: bool,
    pub manufacturer_open: bool,
    pub year_open: bool,
    pub genre_open: bool,
    /// Show every genre rather than only the most frequent ones.
    pub genre_show_all: bool,
    /// Text narrowing the manufacturer list in the sidebar.
    pub maker_query: String,
    /// Exclude games whose emulation is not usable yet.
    /// Played collection keeps newest-first ordering until the user sorts it.
    pub latest_first: bool,
    /// The start page has been chosen.
    pub started: bool,
    /// There is room for the search box in the top bar.
    pub search_in_topbar: bool,
    pub quick: super::views::quick_search::QuickSearch,
    pub home: super::views::home::HomeState,
    pub cabinet: super::views::cabinet::CabinetState,
    pub ambience: crate::ui::panels::ambience::Ambience,
    /// Arcade mode opens as soon as the games are read.
    pub arcade_wanted: bool,
    /// Columns per row and scroll position of the picture grid.
    pub grid_columns: usize,
    pub grid_offset: f32,
    pub grid_viewport: f32,
    pub shortcuts_open: bool,
    /// Screen that "back" returns to from a game page.
    pub detail_from: RedesignScreen,
    /// Previously shown screen and the timestamp it appeared, for the fade.
    pub shown_screen: Option<RedesignScreen>,
    pub shown_since: f64,
    /// On narrow windows the library sidebar becomes an on-demand drawer.
    pub narrow_sidebar_open: bool,
    pub expanded_parents: HashSet<String>,
    /// Indices selected with Ctrl/Shift click for bulk actions.
    pub selected_games: HashSet<usize>,
    pub selection_anchor: Option<usize>,
    pub settings_section: SettingsSection,
    /// Verification is showing the MAME version comparison.
    pub rom_match_open: bool,
    pub settings_search: String,
    /// One-shot focus request answered by whichever search field is visible.
    pub search_focus_requested: bool,
    pub style_applied: bool,
    /// Flattened table rows, rebuilt whenever filtering changes.
    pub table_rows: Vec<TableRow>,
    /// Matching sets represented by `table_rows`, including clones collapsed
    /// under their parent; shown on the library toolbar.
    pub listed: TitleCount,
    pub table_rows_dirty: bool,
    /// Single-click navigation waiting out the double-click window.
    pub pending_open: Option<PendingOpen>,
    /// Sidebar totals, rebuilt when the game list changes.
    pub sidebar_stats: SidebarStats,
    pub sidebar_stats_dirty: bool,
    /// Local search buffer, debounced before reaching the filter settings.
    pub search_text_buf: String,
    search_buffer_ready: bool,
    pub search_debounce_deadline: Option<f64>,
    /// Fingerprint of the last filter settings handed to the filter engine.
    synced_filters: SyncedFilterKey,
    /// Texture cache for artwork drawn by the redesign shell.
    pub artwork_loader: ArtworkLoader,
    /// The video of the highlighted game.
    pub videos: VideoPlayer,
}

impl Default for RedesignState {
    fn default() -> Self {
        Self {
            screen: RedesignScreen::default(),
            setup_open: false,
            setup: Default::default(),
            detail_game_index: None,
            detail_tab: DetailTab::default(),
            detail_zoom: None,
            collection: RedesignCollection::default(),
            collection_restored: false,
            collection_checked: false,
            tracked_game_count: 0,
            tracked_games_identity: 0,
            tracked_loading_stage: LoadingStage::Idle,
            tracked_hide_romless_systems: None,
            cursor: None,
            scroll_to_cursor: false,
            preview_visible: false,
            search_had_focus: false,
            filter_dialog: None,
            filter_dialog_opened: false,
            selected_manufacturer: None,
            selected_genre: None,
            year_decade: None,
            chd_only: false,
            manufacturer_open: false,
            year_open: true,
            genre_open: true,
            genre_show_all: false,
            maker_query: String::new(),
            latest_first: true,
            started: false,
            search_in_topbar: false,
            quick: Default::default(),
            home: Default::default(),
            cabinet: Default::default(),
            ambience: Default::default(),
            arcade_wanted: false,
            grid_columns: 1,
            grid_offset: 0.0,
            grid_viewport: 0.0,
            shortcuts_open: false,
            detail_from: RedesignScreen::Library,
            shown_screen: None,
            shown_since: 0.0,
            narrow_sidebar_open: false,
            expanded_parents: HashSet::new(),
            selected_games: HashSet::new(),
            selection_anchor: None,
            settings_section: SettingsSection::default(),
            rom_match_open: false,
            settings_search: String::new(),
            search_focus_requested: false,
            style_applied: false,
            table_rows: Vec::new(),
            listed: TitleCount::default(),
            table_rows_dirty: true,
            pending_open: None,
            sidebar_stats: SidebarStats::default(),
            sidebar_stats_dirty: true,
            search_text_buf: String::new(),
            search_buffer_ready: false,
            search_debounce_deadline: None,
            synced_filters: SyncedFilterKey::default(),
            artwork_loader: ArtworkLoader::default(),
            videos: VideoPlayer::default(),
        }
    }
}

impl RedesignState {
    pub fn active_nav_tab(&self) -> RedesignNavTab {
        match self.screen {
            RedesignScreen::Home => RedesignNavTab::Home,
            RedesignScreen::Library
            | RedesignScreen::Detail
            | RedesignScreen::SoftwareLists
            | RedesignScreen::Cabinet => RedesignNavTab::Library,
            RedesignScreen::Verification => RedesignNavTab::Verification,
            RedesignScreen::Activity => RedesignNavTab::Activity,
            RedesignScreen::Settings => RedesignNavTab::Settings,
        }
    }

    pub fn open_detail(&mut self, game_index: usize) {
        self.pending_open = None;
        if self.screen != RedesignScreen::Detail {
            self.detail_from = match self.screen {
                RedesignScreen::Home => RedesignScreen::Home,
                _ => RedesignScreen::Library,
            };
        }
        self.detail_game_index = Some(game_index);
        self.detail_tab = DetailTab::default();
        self.detail_zoom = None;
        self.screen = RedesignScreen::Detail;
    }

    pub fn back_to_library(&mut self) {
        self.pending_open = None;
        self.detail_zoom = None;
        self.screen = self.detail_from;
        self.scroll_to_cursor = true;
    }

    /// Open the library in a collection, clearing every other filter.
    pub fn browse(
        &mut self,
        preferences: &mut crate::models::Preferences,
        collection: RedesignCollection,
        genre: Option<String>,
    ) {
        self.collection = collection;
        self.collection_restored = true;
        self.collection_checked = true;
        self.latest_first = true;
        preferences.modern_collection = collection.key().to_string();
        self.selected_genre = genre;
        self.selected_manufacturer = None;
        self.year_decade = None;
        self.chd_only = false;
        self.set_search("");
        self.cursor = None;
        self.selected_games.clear();
        self.selection_anchor = None;
        self.scroll_to_cursor = true;
        self.mark_table_dirty();
        self.mark_sidebar_stats_dirty();
        self.navigate_to(RedesignNavTab::Library);
    }

    /// Replace the search text; the library applies it on its next frame.
    pub fn set_search(&mut self, text: &str) {
        self.search_text_buf = text.to_string();
        self.search_buffer_ready = true;
        self.search_debounce_deadline = Some(0.0);
    }

    /// Move to the game before or after the open one in library order.
    pub fn step_detail(&mut self, step: isize) {
        use super::views::library_table::{CursorMove, moved_cursor};
        let next = moved_cursor(
            &self.table_rows,
            self.detail_game_index,
            CursorMove::By(step),
        );
        if let Some(index) = next {
            self.detail_game_index = Some(index);
            self.cursor = Some(index);
            self.detail_zoom = None;
        }
    }

    pub fn navigate_to(&mut self, tab: RedesignNavTab) {
        self.pending_open = None;
        self.screen = match tab {
            RedesignNavTab::Home => RedesignScreen::Home,
            RedesignNavTab::Library => RedesignScreen::Library,
            RedesignNavTab::Verification => RedesignScreen::Verification,
            RedesignNavTab::Activity => RedesignScreen::Activity,
            RedesignNavTab::Settings => RedesignScreen::Settings,
        };
    }

    pub fn mark_table_dirty(&mut self) {
        self.table_rows_dirty = true;
    }

    pub fn mark_sidebar_stats_dirty(&mut self) {
        self.home.stale = true;
        self.cabinet.invalidate();
        self.sidebar_stats_dirty = true;
    }

    pub fn ensure_search_buf(&mut self, current: &str) {
        if !self.search_buffer_ready {
            self.search_text_buf = current.to_string();
            self.search_buffer_ready = true;
        }
    }

    pub fn request_search_focus(&mut self) {
        self.search_focus_requested = true;
    }

    pub fn take_search_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.search_focus_requested)
    }

    /// Notice a reload even when it leaves the same number of games in the
    /// list, or when a load finishes.
    pub(crate) fn invalidate_on_games_reloaded(
        &mut self,
        games_len: usize,
        games_identity: usize,
        stage: LoadingStage,
    ) -> bool {
        let completed =
            stage == LoadingStage::Complete && self.tracked_loading_stage != LoadingStage::Complete;
        let changed = self.tracked_game_count != games_len
            || self.tracked_games_identity != games_identity
            || completed;
        self.tracked_game_count = games_len;
        self.tracked_games_identity = games_identity;
        self.tracked_loading_stage = stage;
        if changed {
            self.reset_game_dependent_state();
        }
        changed
    }

    fn reset_game_dependent_state(&mut self) {
        self.mark_table_dirty();
        self.mark_sidebar_stats_dirty();
        self.cursor = None;
        self.scroll_to_cursor = false;
        self.selected_games.clear();
        self.selection_anchor = None;
        self.pending_open = None;
        self.detail_game_index = None;
        self.detail_zoom = None;
        self.synced_filters = SyncedFilterKey::default();
        self.quick.invalidate_games();
    }

    /// Track the ROM-free-system toggle without needing the sidebar to be
    /// visible. Returns whether it changed.
    pub(crate) fn note_romless_toggle(&mut self, hide_romless: bool) -> bool {
        if self.tracked_hide_romless_systems == Some(hide_romless) {
            return false;
        }
        self.tracked_hide_romless_systems = Some(hide_romless);
        self.mark_table_dirty();
        self.mark_sidebar_stats_dirty();
        true
    }

    pub fn mark_filters_synced(
        &mut self,
        collection: RedesignCollection,
        chd_only: bool,
        manufacturer: &Option<String>,
        year_decade: Option<YearDecade>,
        search_text: &str,
    ) {
        self.synced_filters = SyncedFilterKey {
            collection,
            chd_only,
            manufacturer: manufacturer.clone(),
            decade: year_decade,
            search: search_text.to_string(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingOpen, RedesignCollection, RedesignState, YearDecade};
    use crate::models::{LoadingStage, RomStatus};

    impl YearDecade {
        pub fn from_year(year: u16) -> Option<Self> {
            let holds = |decade: &Self| (decade.0..=decade.range().1).contains(&year);
            Self::choices().find(holds)
        }
    }

    const ISSUE_STATUSES: [RomStatus; 5] = [
        RomStatus::ChdMissing,
        RomStatus::ChdRequired,
        RomStatus::Incorrect,
        RomStatus::NotWorking,
        RomStatus::Preliminary,
    ];

    fn decade_from(year: u16) -> YearDecade {
        YearDecade::from_year(year).expect("year inside the filter range")
    }

    #[test]
    fn decades_cover_the_fixed_filter_range() {
        let sixties = decade_from(1965);
        let twenties = decade_from(2029);

        assert_eq!(sixties.label(), "1960s");
        assert_eq!(sixties.range(), (1960, 1969));
        assert_eq!(twenties.label(), "2020s");
        assert_eq!(twenties.range(), (2020, 2029));
        assert_eq!(
            YearDecade::choices()
                .map(YearDecade::label)
                .collect::<Vec<_>>(),
            [
                "1960s", "1970s", "1980s", "1990s", "2000s", "2010s", "2020s"
            ]
        );

        for year in 1960..=2029 {
            let decade = YearDecade::from_year(year).expect("inside range");
            assert_eq!(decade.label(), format!("{}s", year / 10 * 10));
            assert_eq!(decade.range().0, year / 10 * 10);
        }
        assert_eq!(YearDecade::from_year(1959), None);
        assert_eq!(YearDecade::from_year(2030), None);
    }

    #[test]
    fn missing_and_issue_statuses_stay_in_separate_collections() {
        let missing = RedesignCollection::Missing;
        let issues = RedesignCollection::Issues;

        assert!(missing.matches_status(RomStatus::Missing));
        assert!(!issues.matches_status(RomStatus::Missing));

        for status in ISSUE_STATUSES {
            assert!(
                issues.matches_status(status),
                "{status:?} belongs to issues"
            );
            assert!(!missing.matches_status(status), "{status:?} is not missing");
        }

        for status in [RomStatus::Available, RomStatus::Unknown] {
            assert!(!issues.matches_status(status));
            assert!(!missing.matches_status(status));
        }
    }

    #[test]
    fn reloading_games_clears_stale_indices_and_selection() {
        let mut state = RedesignState {
            cursor: Some(3),
            selection_anchor: Some(3),
            pending_open: Some(PendingOpen {
                game_index: 3,
                deadline: 1.0,
                click_pos: egui::pos2(1.0, 1.0),
            }),
            detail_game_index: Some(3),
            ..Default::default()
        };
        state.selected_games.insert(3);

        state.invalidate_on_games_reloaded(10, 0x1000, LoadingStage::Complete);

        assert_eq!(state.cursor, None);
        assert!(state.selected_games.is_empty());
        assert_eq!(state.selection_anchor, None);
        assert!(state.pending_open.is_none());
        assert_eq!(state.detail_game_index, None);
        assert!(state.table_rows_dirty);
        assert!(state.sidebar_stats_dirty);
        assert!(state.home.stale);

        // Same length but a different game list must invalidate as well.
        state.cursor = Some(1);
        state.invalidate_on_games_reloaded(10, 0x2000, LoadingStage::Complete);
        assert_eq!(state.cursor, None);

        // Unchanged list leaves the state alone.
        state.cursor = Some(1);
        state.invalidate_on_games_reloaded(10, 0x2000, LoadingStage::Complete);
        assert_eq!(state.cursor, Some(1));

        // Completing a reload with the same storage identity still counts.
        state.invalidate_on_games_reloaded(10, 0x2000, LoadingStage::ScanningRoms);
        state.cursor = Some(1);
        state.invalidate_on_games_reloaded(10, 0x2000, LoadingStage::Complete);
        assert_eq!(state.cursor, None);
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn romless_toggle_notice_fires_once_per_change() {
        let mut state = RedesignState::default();
        state.sidebar_stats_dirty = false;
        state.table_rows_dirty = false;
        state.home.stale = false;

        assert!(state.note_romless_toggle(true));
        assert!(state.sidebar_stats_dirty && state.table_rows_dirty && state.home.stale);

        state.sidebar_stats_dirty = false;
        state.table_rows_dirty = false;
        state.home.stale = false;
        assert!(!state.note_romless_toggle(true));
        assert!(!state.sidebar_stats_dirty && !state.table_rows_dirty && !state.home.stale);

        assert!(state.note_romless_toggle(false));
        assert!(state.sidebar_stats_dirty && state.table_rows_dirty);
    }

    #[test]
    fn focus_request_is_taken_only_once() {
        let mut state = RedesignState::default();

        assert!(!state.take_search_focus_request());
        state.request_search_focus();
        assert!(state.take_search_focus_request());
        assert!(!state.take_search_focus_request());
    }
}
