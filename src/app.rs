//! The application: its state, the frame, and what happens when something that
//! runs beside the window is done.

use crate::{tr, trf};
mod loading;

use crate::mame::GameExit;
use crate::models::*;
use crate::ui::DialogManager;
use crate::ui::notifications::NotificationManager;
use crate::ui::panels::{GameIndexManager, HistoryPanel, IconCache, SoftwareBrowser};
use crate::ui::redesign::{RedesignScreen, RedesignShell, tokens::RedesignTokens};
use eframe::egui;
use loading::Loading;
use std::collections::HashMap;
use std::mem;
use std::sync::mpsc;
use std::time::Duration;

/// Count a game that was played. One that failed is not counted; the reason
/// is returned.
fn record_game_exit(config: &mut AppConfig, exit: &GameExit) -> Option<String> {
    if exit.failure.is_some() {
        return exit.failure.clone();
    }

    use time::format_description::well_known::Rfc3339;
    let played = config.game_stats.entry(exit.rom_name.clone()).or_default();
    played.play_count = played.play_count.saturating_add(1);
    let seconds = exit.play_time.as_secs().try_into().unwrap_or(u32::MAX);
    played.total_play_time = played.total_play_time.saturating_add(seconds);
    if let Ok(now) = time::OffsetDateTime::now_utc().format(&Rfc3339) {
        played.last_played = Some(now);
    }
    None
}

pub struct MameApp {
    pub config: AppConfig,
    config_saver: crate::config::ConfigSaver,
    pub updates: crate::update_check::UpdateChecker,
    /// A game named on the command line, started once the library is ready.
    startup_game: Option<String>,
    /// Videos asked for when the program was started.
    startup_videos: Option<crate::mame::BatchRequest>,
    /// Whether a batch of videos from the command line is still running.
    video_batch_quit: Option<bool>,
    /// The same two for wheel logos.
    startup_wheels: Option<crate::mame::BatchRequest>,
    wheel_batch_quit: Option<bool>,
    /// The library, and which game of it is chosen.
    pub games: Vec<Game>,
    /// The texts of `games` in lower case, worked out once for searching and
    /// sorting.
    pub search_index: Vec<crate::models::GameSearch>,
    pub selected_game: Option<usize>,
    pub all_manufacturers: Vec<String>,
    /// Which of the games are shown.
    pub game_index_manager: GameIndexManager,

    /// How far the library is read. The machines of MAME are in
    /// `game_metadata` until their files were looked for.
    pub loading_stage: LoadingStage,
    pub loading_progress: (usize, usize),
    loading: Option<Loading>,
    pub game_metadata: HashMap<String, Game>,
    /// The MAME and category file the machines were read from.
    pub metadata_source: Option<String>,
    /// The category file changed and the loaded games still show the old one.
    pub categories_outdated: bool,
    /// The library is that of the last start.
    pub loaded_from_cache: bool,

    pub redesign_shell: RedesignShell,
    pub dialog_manager: DialogManager,
    pub notifications: NotificationManager,
    pub history_panel: HistoryPanel,
    software_browser: SoftwareBrowser,
    pub icons: IconCache,
    pub gamepad: crate::ui::gamepad::Gamepad,
    pub activity_log: Vec<ActivityRecord>,
    /// The interface size last handed to egui, to tell a change made with
    /// egui's own zoom shortcuts from one made in the settings.
    applied_ui_scale: Option<f32>,

    /// Games started from here that have not ended yet, and how those that end
    /// tell it. They wake the window, which sleeps while nothing moves.
    pub running_games: usize,
    game_exit_tx: mpsc::Sender<GameExit>,
    game_exit_rx: mpsc::Receiver<GameExit>,
    repaint_ctx: egui::Context,

    pub mame_versions: crate::mame::version_manager::MameVersionManager,
    pub media_packs: crate::mame::media_packs::MediaPacksManager,
    pub game_videos: crate::mame::game_videos::GameVideos,
    pub game_wheels: crate::mame::game_wheels::GameWheels,
    pub support_files: crate::mame::support_files::SupportFilesManager,
    pub rom_check: crate::mame::romset_check::RomSetCheckManager,
    rom_check_was_running: bool,
    pub rom_audit: crate::mame::audit::RomAudit,
    /// Up to where the results of `rom_audit` were given to the games.
    applied_verification_revision: Option<u64>,
}

/// One completed background job shown in the Activity center.
#[derive(Debug, Clone)]
pub struct ActivityRecord {
    pub title: String,
    pub detail: String,
    pub success: bool,
}

impl MameApp {
    /// The application with nothing loaded and nothing running.
    fn with_config(config: AppConfig, ctx: &egui::Context) -> Self {
        let (game_exit_tx, game_exit_rx) = mpsc::channel();
        Self {
            config,
            config_saver: crate::config::ConfigSaver::new(),
            updates: crate::update_check::UpdateChecker::default(),
            startup_game: None,
            startup_videos: None,
            video_batch_quit: None,
            startup_wheels: None,
            wheel_batch_quit: None,
            games: Vec::new(),
            search_index: Vec::new(),
            selected_game: None,
            all_manufacturers: Vec::new(),
            game_index_manager: GameIndexManager::new(),

            loading_stage: LoadingStage::Idle,
            loading_progress: (0, 0),
            loading: None,
            game_metadata: HashMap::new(),
            metadata_source: None,
            categories_outdated: false,
            loaded_from_cache: false,

            redesign_shell: RedesignShell::default(),
            dialog_manager: DialogManager::default(),
            notifications: NotificationManager::new(),
            history_panel: HistoryPanel::new(),
            software_browser: SoftwareBrowser::default(),
            icons: IconCache::default(),
            gamepad: Default::default(),
            activity_log: Vec::new(),
            applied_ui_scale: None,

            running_games: 0,
            game_exit_tx,
            game_exit_rx,
            repaint_ctx: ctx.clone(),

            mame_versions: crate::mame::version_manager::MameVersionManager::new(),
            media_packs: crate::mame::media_packs::MediaPacksManager::new(),
            game_videos: Default::default(),
            game_wheels: Default::default(),
            support_files: crate::mame::support_files::SupportFilesManager::new(),
            rom_check: crate::mame::romset_check::RomSetCheckManager::new(),
            rom_check_was_running: false,
            rom_audit: Default::default(),
            applied_verification_revision: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn for_tests(config: AppConfig) -> Self {
        Self::with_config(config, &egui::Context::default())
    }

    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        let ctx = &context.egui_ctx;
        let saved = crate::config::load_config();
        let language = crate::i18n::set_language(&saved.config.preferences.language);
        let mut app = Self::with_config(saved.config, ctx);
        app.config.preferences.language = language;
        // Before anything is drawn, as the styles name these fonts.
        RedesignTokens::install_fonts(ctx);
        let gamepad_settings = app.config.preferences.gamepad.clone();
        app.gamepad = crate::ui::gamepad::Gamepad::start(ctx, &gamepad_settings);

        // Settings that could not be read must not vanish silently, even when
        // the user wants no other messages.
        if let Some(notice) = saved.notice {
            eprintln!("Configuration: {notice}");
            app.notifications
                .error_detailed(tr!("Configuration"), notice);
        }

        if app.config.mame_executables.is_empty() {
            app.redesign_shell.state.setup_open = true;
        } else if let Some(setup) = crate::mame::mame_home::complete(&mut app.config) {
            // The settings are from before the folders of MAME were shown.
            app.save_config();
            let detail = trf!("Places read from {}", setup.settings.display());
            app.notifications
                .success(tr!("MAME folder"), detail.clone());
            app.log_activity(tr!("MAME folder"), detail, true);
        }
        app.load_at_start();
        app
    }

    /// The games are others than before.
    pub fn build_game_index(&mut self) {
        self.refresh_search_index();
        self.game_index_manager
            .update_favorites(&self.config.favorite_games);
        self.applied_verification_revision = None;
        self.rom_audit.games_loaded(&self.config, &self.games);
        self.library_changed();
    }

    /// Work out the lower-case texts of the games again.
    pub fn refresh_search_index(&mut self) {
        self.search_index = self
            .games
            .iter()
            .map(crate::models::GameSearch::new)
            .collect();
    }

    fn ensure_search_index(&mut self) {
        if self.search_index.len() != self.games.len() {
            self.refresh_search_index();
        }
    }

    /// The title of a game in lower case, from the prepared texts.
    pub fn title_lower(&self, index: usize) -> std::borrow::Cow<'_, str> {
        if let Some(search) = self.search_index.get(index) {
            std::borrow::Cow::Borrowed(search.title.as_str())
        } else {
            std::borrow::Cow::Owned(
                self.games
                    .get(index)
                    .map_or_else(String::new, |game| game.description.to_lowercase()),
            )
        }
    }

    /// Choose the games to show, after the filters changed.
    pub fn update_filtered_games_cache(&mut self) {
        self.ensure_search_index();
        (self.game_index_manager).set_has_categories(self.config.catver_ini_path.is_some());
        self.game_index_manager.update_filtered_games_cache(
            &self.games,
            &self.search_index,
            &self.config.filter_settings,
        );
    }

    /// Keep a short newest-first history of finished background jobs.
    pub fn log_activity(
        &mut self,
        title: impl Into<String>,
        detail: impl Into<String>,
        success: bool,
    ) {
        self.activity_log.insert(
            0,
            ActivityRecord {
                title: title.into(),
                detail: detail.into(),
                success,
            },
        );
        self.activity_log.truncate(30);
    }
}

impl MameApp {
    fn apply_support_file(
        &mut self,
        kind: crate::mame::support_files::SupportFileKind,
        path: std::path::PathBuf,
        note: &str,
    ) {
        use crate::mame::support_files::SupportFileKind;
        let saved = path.display().to_string();
        match kind {
            SupportFileKind::CatVer => {
                self.config.catver_ini_path = Some(path);
                self.categories_outdated = true;
            }
            SupportFileKind::History => self.config.history_path = Some(path),
            SupportFileKind::Cheats => self.config.cheats_path = Some(path),
            SupportFileKind::Hiscore => self.config.hiscore_dat_path = Some(path),
            SupportFileKind::GameInit => self.config.gameinit_dat_path = Some(path),
            SupportFileKind::Command => self.config.command_dat_path = Some(path),
            SupportFileKind::MameInfo => self.config.mameinfo_dat_path = Some(path),
        }
        if matches!(
            kind,
            SupportFileKind::History
                | SupportFileKind::Hiscore
                | SupportFileKind::GameInit
                | SupportFileKind::Command
                | SupportFileKind::MameInfo
        ) {
            self.history_panel.clear_cache();
        }
        self.save_config();
        self.log_activity(
            trf!("Downloaded {}", kind.label()),
            format!("{note} — {saved}"),
            true,
        );
        if self.config.preferences.enable_toast_notifications {
            self.notifications
                .success(trf!("{} ready", kind.label()), trf!("Saved to {}", saved));
        }
    }

    fn apply_media_pack(
        &mut self,
        kind: crate::mame::media_packs::MediaPackKind,
        path: std::path::PathBuf,
        note: &str,
    ) {
        use crate::mame::media_packs::MediaPackKind;
        let saved = path.display().to_string();
        match kind {
            MediaPackKind::Snap => self.config.snap_path = Some(path),
            MediaPackKind::Titles => self.config.title_path = Some(path),
            MediaPackKind::Icons => {
                self.config.icons_path = Some(path);
                self.icons.clear_cache();
            }
            MediaPackKind::Flyers => self.config.flyer_path = Some(path),
            MediaPackKind::Cabinets => self.config.cabinet_path = Some(path),
            MediaPackKind::Marquees => self.config.marquee_path = Some(path),
            MediaPackKind::Wheels => self.config.wheel_path = Some(path),
            MediaPackKind::Videos => self.config.video_path = Some(path),
            MediaPackKind::Pcb => self.config.pcb_path = Some(path),
        }
        self.media_packs.invalidate_inventory();
        self.redesign_shell.state.artwork_loader.clear_cache();
        self.save_config();
        self.log_activity(
            trf!("Downloaded {}", kind.label()),
            format!("{note} — {saved}"),
            true,
        );
        if self.config.preferences.enable_toast_notifications {
            self.notifications
                .success(trf!("{} ready", kind.label()), trf!("Saved to {}", saved));
        }
    }

    /// A downloaded (or already local) MAME version is ready: register it,
    /// select it and reload the library only when the active executable changed.
    fn on_downloaded_mame_ready(&mut self, version: &str, path: &str) {
        self.log_activity(
            tr!("MAME version"),
            trf!("MAME {} installed and selected", version),
            true,
        );
        let changed = self.config.use_downloaded_mame(path, version);
        self.save_config();
        if changed {
            self.on_directories_changed();
        }
    }

    /// Open the per-game options editor at the requested category.
    pub fn open_game_properties_at(
        &mut self,
        idx: usize,
        tab: crate::ui::components::game_properties::PropertiesTab,
    ) {
        let Some(game) = self.games.get(idx) else {
            return;
        };
        let dialog =
            crate::ui::components::game_properties::GamePropertiesDialog::new_for_tab_with_config(
                Some(game),
                &self.config,
                tab,
            );
        self.dialog_manager.open_game_properties(dialog);
    }

    /// Open the editor for the defaults applied to every game.
    pub fn open_default_game_properties(
        &mut self,
        tab: crate::ui::components::game_properties::PropertiesTab,
    ) {
        let dialog =
            crate::ui::components::game_properties::GamePropertiesDialog::new_for_tab_with_config(
                None,
                &self.config,
                tab,
            );
        self.dialog_manager.open_game_properties(dialog);
    }

    /// The machine that owns a software list: its own name, or the start of
    /// its name before the kind of media (`a800_flop` belongs to `a800`).
    fn machine_for_software(&self, list: &str) -> Option<usize> {
        let find = |name: &str| {
            self.games
                .iter()
                .position(|game| game.is_machine() && game.name.eq_ignore_ascii_case(name))
        };
        if let Some(index) = find(list) {
            return Some(index);
        }
        (list.match_indices('_').rev()).find_map(|(at, _)| find(&list[..at]))
    }

    /// Start a cartridge, disk or tape from the software lists page.
    fn launch_software(&mut self, request: crate::ui::panels::software_browser::SoftwareLaunch) {
        let Some(machine) = self.machine_for_software(&request.list) else {
            self.notifications.error_detailed(
                tr!("Launch failed"),
                format!("{}: {}", tr!("not found"), request.list),
            );
            return;
        };
        let Some(game) = self.games.get(machine) else {
            return;
        };
        let (exits, ctx) = (self.game_exit_tx.clone(), self.repaint_ctx.clone());
        let started = crate::mame::launch_software_monitored(
            game,
            &request.list,
            &request.software,
            &self.config,
            move |exit| {
                let _ = exits.send(exit);
                ctx.request_repaint();
            },
        );
        match started {
            Ok(()) => {
                self.running_games += 1;
                if self.config.preferences.enable_toast_notifications {
                    self.notifications.info(tr!("Launching"), request.title);
                }
            }
            Err(error) => {
                eprintln!("{} could not be started: {error:#}", request.software);
                let message = format!("{}\n{error:#}", request.title);
                self.notifications
                    .error_detailed(tr!("Launch failed"), message);
            }
        }
    }

    /// Ask for a game to start when the library has been read.
    pub fn request_startup_game(&mut self, game: Option<String>) {
        self.startup_game = game;
    }

    /// Ask for demo videos to be made once the library has been read.
    pub fn request_startup_videos(&mut self, request: Option<crate::mame::BatchRequest>) {
        self.startup_videos = request;
    }

    fn poll_startup_videos(&mut self) {
        if self.startup_videos.is_none() {
            return;
        }
        match self.loading_stage {
            LoadingStage::Complete => {
                if let Some(request) = self.startup_videos.take() {
                    self.start_video_batch(request);
                }
            }
            LoadingStage::Error | LoadingStage::Idle if !self.is_loading() => {
                let request = self.startup_videos.take().unwrap_or_default();
                eprintln!(
                    "The library could not be read, so no demo videos were made. Check the MAME and ROM settings."
                );
                self.notifications.error_detailed(
                    tr!("Videos"),
                    tr!("The library could not be read").to_owned(),
                );
                if request.quit_when_done {
                    self.repaint_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            _ => {}
        }
    }

    /// Choose the games of a command line batch of videos, and notes about
    /// those left out.
    fn choose_video_batch(&self, request: &crate::mame::BatchRequest) -> (Vec<usize>, Vec<String>) {
        use crate::mame::{game_videos, media_packs};
        let folder = media_packs::target_for(media_packs::MediaPackKind::Videos, &self.config);
        self.choose_batch(request, |game| {
            !request.force && game_videos::has_video(&folder, &game.name)
        })
    }

    /// Choose the games of a command line batch, without those that have a
    /// video already.
    fn choose_batch(
        &self,
        request: &crate::mame::BatchRequest,
        has_video: impl Fn(&Game) -> bool,
    ) -> (Vec<usize>, Vec<String>) {
        let mut notes = Vec::new();
        if request.games.is_empty() {
            let filters = &self.config.filter_settings;
            let preferences = &self.config.preferences;
            let ready = |game: &Game| {
                game.status == RomStatus::Available
                    && filters.rom_requirement_matches(game.requires_roms)
                    && preferences.shows_kind(game)
                    && preferences.shows_driver(game)
                    && preferences.shows_genre(game)
            };
            let games = crate::models::one_of_each(&self.games, ready)
                .into_iter()
                .filter(|&index| !has_video(&self.games[index]))
                .collect();
            return (games, notes);
        }
        let mut chosen = Vec::new();
        for wanted in &request.games {
            let found = self.games.iter().enumerate().find(|(_, game)| {
                game.name.eq_ignore_ascii_case(wanted)
                    || game.description.eq_ignore_ascii_case(wanted)
            });
            let Some((index, game)) = found else {
                notes.push(format!("Game not found: {wanted}"));
                continue;
            };
            if game.status != RomStatus::Available {
                notes.push(format!("Skipping {wanted}: ROMs are not ready"));
                continue;
            }
            if has_video(game) {
                notes.push(format!("Skipping {wanted}: a video exists already"));
                continue;
            }
            chosen.push(index);
        }
        chosen.sort_unstable();
        chosen.dedup();
        (chosen, notes)
    }

    fn start_video_batch(&mut self, request: crate::mame::BatchRequest) {
        if crate::ui::panels::video_player::ffmpeg().is_none() {
            let message =
                tr!("ffmpeg is needed to make videos. Install it and try again.").to_string();
            eprintln!("{message}");
            self.notifications.error_detailed(tr!("Videos"), message);
            if request.quit_when_done {
                self.repaint_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        let (indices, notes) = self.choose_video_batch(&request);
        for note in notes {
            eprintln!("{note}");
        }
        if indices.is_empty() {
            let message =
                tr!("These games have a video already, or their ROMs are missing").to_string();
            eprintln!("{message}");
            self.notifications.info(tr!("Videos"), message);
            if request.quit_when_done {
                self.repaint_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        let games: Vec<&Game> = indices
            .iter()
            .filter_map(|&index| self.games.get(index))
            .collect();
        eprintln!("Making videos of {} games, one at a time...", games.len());
        self.video_batch_quit = Some(request.quit_when_done);
        let message = trf!("To make, in the background: {}", games.len());
        self.notifications.info(tr!("Videos"), message);
        self.game_videos.record_demos(&self.config, games);
    }

    /// Ask for wheel logos to be made once the library has been read.
    pub fn request_startup_wheels(&mut self, request: Option<crate::mame::BatchRequest>) {
        self.startup_wheels = request;
    }

    fn poll_startup_wheels(&mut self) {
        if self.startup_wheels.is_none() {
            return;
        }
        let is_ready = self.loading_stage == LoadingStage::Complete;
        let has_failed = matches!(self.loading_stage, LoadingStage::Error | LoadingStage::Idle)
            && !self.is_loading();
        if !is_ready && !has_failed {
            return;
        }
        let Some(request) = self.startup_wheels.take() else {
            return;
        };
        let started = if is_ready {
            self.start_wheel_batch(&request)
        } else {
            Err(anyhow::anyhow!(tr!("The library could not be read")))
        };
        if let Err(error) = started {
            eprintln!("No wheel logos were made: {error:#}");
            self.notifications
                .error_detailed(tr!("Wheel logos"), format!("{error:#}"));
            if request.quit_when_done {
                self.repaint_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn start_wheel_batch(&mut self, request: &crate::mame::BatchRequest) -> anyhow::Result<()> {
        // Logos that exist are looked for while the work goes on.
        let (indices, notes) = self.choose_batch(request, |_| false);
        for note in notes {
            eprintln!("{note}");
        }
        let games: Vec<Game> = indices
            .iter()
            .filter_map(|&index| self.games.get(index).cloned())
            .collect();
        if games.is_empty() {
            anyhow::bail!("No game is ready to play");
        }
        eprintln!("Making wheel logos of {} games...", games.len());
        self.game_wheels.start(&self.config, games, request.force)?;
        self.wheel_batch_quit = Some(request.quit_when_done);
        Ok(())
    }

    fn on_wheels_made(&mut self, outcome: crate::mame::game_wheels::Outcome) {
        for (game, reason) in &outcome.failed {
            eprintln!("No wheel logo of {game}: {reason}");
        }
        eprintln!(
            "Wheel logos made: {} ({} cut out, {} drawn), left alone: {}, failed: {}",
            outcome.made(),
            outcome.cut_out,
            outcome.drawn,
            outcome.kept,
            outcome.failed.len()
        );
        let message = trf!("Wheel logos made: {}", outcome.made());
        if outcome.made() > 0 {
            self.config.wheel_path.get_or_insert(outcome.folder);
            self.save_config();
            self.media_packs.invalidate_inventory();
            self.redesign_shell.state.artwork_loader.clear_cache();
            self.log_activity(tr!("Wheel logos"), message.clone(), true);
        }
        if let Some((game, reason)) = outcome.failed.first() {
            let text = format!("{game}: {reason}");
            self.log_activity(tr!("Wheel logos"), text.clone(), false);
            self.notifications.error_detailed(tr!("Wheel logos"), text);
        } else if self.config.preferences.enable_toast_notifications {
            self.notifications.success(tr!("Wheel logos"), message);
        }
        if self.wheel_batch_quit.take() == Some(true) {
            self.repaint_ctx
                .send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn launch_startup_game(&mut self) {
        if self.startup_game.is_none() || self.loading_stage != LoadingStage::Complete {
            return;
        }
        let Some(wanted) = self.startup_game.take() else {
            return;
        };
        let found = self.games.iter().position(|game| {
            game.name.eq_ignore_ascii_case(&wanted)
                || game.description.eq_ignore_ascii_case(&wanted)
        });
        match found {
            Some(index) => self.launch_game_at_index(index),
            None => {
                eprintln!("Game not found: {wanted}");
                self.notifications.error_detailed(
                    tr!("Launch failed"),
                    format!("{}: {wanted}", tr!("not found")),
                );
            }
        }
    }

    pub fn launch_game_at_index(&mut self, index: usize) {
        let Some(game) = self.games.get(index) else {
            return;
        };
        let (exits, ctx) = (self.game_exit_tx.clone(), self.repaint_ctx.clone());
        let started = crate::mame::launch_game_monitored(game, &self.config, move |exit| {
            // Nobody listens any more if the window was closed.
            let _ = exits.send(exit);
            ctx.request_repaint();
        });
        match started {
            Ok(()) => {
                self.running_games += 1;
                if self.config.preferences.enable_toast_notifications {
                    self.notifications
                        .info(tr!("Launching"), game.description.clone());
                }
            }
            // Shown even if the user wants no messages, as nothing else tells.
            Err(error) => {
                eprintln!("{} could not be started: {error:#}", game.name);
                let message = format!("{}\n{error:#}", game.description);
                self.notifications
                    .error_detailed(tr!("Launch failed"), message);
            }
        }
    }

    /// Record the demos of these games. Of several games, those that have a
    /// video keep it.
    pub fn make_videos(&mut self, indices: &[usize]) {
        if crate::ui::panels::video_player::ffmpeg().is_none() {
            let message = tr!("ffmpeg is needed to make videos. Install it and try again.");
            self.notifications.error_detailed(tr!("Videos"), message);
            return;
        }
        use crate::mame::{game_videos, media_packs};
        let folder = media_packs::target_for(media_packs::MediaPackKind::Videos, &self.config);
        let games = indices.iter().filter_map(|&index| self.games.get(index));
        let games: Vec<_> = games
            .filter(|game| game.status == crate::models::RomStatus::Available)
            .filter(|game| indices.len() == 1 || !game_videos::has_video(&folder, &game.name))
            .collect();
        let message = if games.is_empty() {
            tr!("These games have a video already, or their ROMs are missing").to_string()
        } else {
            trf!("To make, in the background: {}", games.len())
        };
        self.notifications.info(tr!("Videos"), message);
        self.game_videos.record_demos(&self.config, games);
    }

    fn on_videos_made(&mut self, outcome: crate::mame::game_videos::Outcome) {
        let crate::mame::game_videos::Outcome {
            made,
            failed,
            folder,
        } = outcome;
        if made > 0 {
            self.config.video_path.get_or_insert(folder);
            self.save_config();
            self.media_packs.invalidate_inventory();
            self.redesign_shell.state.videos.look_again();
            let message = trf!("Videos made: {}", made);
            self.log_activity(tr!("Videos"), message.clone(), true);
            if self.config.preferences.enable_toast_notifications {
                self.notifications.success(tr!("Videos"), message);
            }
        }
        for (title, reason) in &failed {
            self.log_activity(tr!("Videos"), format!("{title}: {reason}"), false);
        }
        if let Some((title, reason)) = failed.first() {
            let mut message = format!("{title}\n{reason}");
            if failed.len() > 1 {
                message += "\n";
                message += &trf!("{} more: see Activity", failed.len() - 1);
            }
            self.notifications
                .error_detailed(tr!("The video could not be made"), message);
        }
    }

    /// The interface size can be set in two places: in the settings, and with
    /// the keys of egui (Ctrl +, Ctrl - and Ctrl 0). Bring them together, and
    /// return whether the keys were used, so that it has to be saved.
    fn sync_ui_scale(&mut self, ctx: &egui::Context) -> bool {
        // The keys change it by a tenth; less is rounding.
        let differ = |one: f32, other: f32| (one - other).abs() > 0.005;
        let zoom = ctx.zoom_factor();
        let by_keys = self.applied_ui_scale.is_some_and(|set| differ(set, zoom));
        let preferences = &mut self.config.preferences;
        if by_keys {
            preferences.ui_scale = zoom;
        }
        preferences.ui_scale = preferences.clamped_ui_scale();
        if differ(preferences.ui_scale, zoom) {
            ctx.set_zoom_factor(preferences.ui_scale);
        }
        self.applied_ui_scale = Some(preferences.ui_scale);
        by_keys
    }

    /// Handle the MAME processes that exited since the last frame: count the
    /// successful runs as plays and report the others.
    pub fn process_game_exits(&mut self) {
        let exits: Vec<GameExit> = self.game_exit_rx.try_iter().collect();
        for exit in exits {
            self.running_games = self.running_games.saturating_sub(1);
            // One may have been made in the game.
            self.game_videos.forget_recordings();
            self.redesign_shell.state.mark_sidebar_stats_dirty();
            self.redesign_shell.state.mark_table_dirty();
            // Arcade mode has no mouse to bring the window back with.
            if self.redesign_shell.state.screen == RedesignScreen::Cabinet {
                self.repaint_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            match record_game_exit(&mut self.config, &exit) {
                None => self.save_config(),
                Some(reason) => {
                    let game = self
                        .games
                        .iter()
                        .find(|game| game.name == exit.rom_name)
                        .map_or(exit.rom_name.as_str(), |game| game.description.as_str());
                    eprintln!("{game} ({}): {reason}", exit.rom_name);
                    self.notifications
                        .error_detailed(tr!("MAME reported an error"), format!("{game}\n{reason}"));
                }
            }
        }
    }

    /// Poll the ROM set check and report its outcome once when it finishes.
    /// A completion can be observed either after the check was already running
    /// on an earlier frame or after it finished during the frame it was started.
    fn poll_rom_check(&mut self) -> bool {
        self.rom_check.poll();
        if self.rom_check.is_running() {
            let changed = !self.rom_check_was_running;
            self.rom_check_was_running = true;
            return changed;
        }
        if !self.rom_check_was_running {
            return false;
        }
        self.rom_check_was_running = false;
        match &self.rom_check.status {
            crate::mame::romset_check::RomCheckStatus::Done => {
                let detail = self
                    .rom_check
                    .results
                    .first()
                    .map(|best| {
                        trf!(
                            "Best match: MAME {} ({} of {} sets complete)",
                            best.version,
                            best.full_matches,
                            best.checked_sets
                        )
                    })
                    .unwrap_or_else(|| tr!("Check completed").to_string());
                self.log_activity(tr!("ROM set check"), detail, true);
            }
            crate::mame::romset_check::RomCheckStatus::Failed(error) => {
                let message = trf!("Failed: {}", error);
                self.log_activity(tr!("ROM set check"), message, false);
            }
            _ => {}
        }
        true
    }
}

impl MameApp {
    pub fn save_config(&mut self) {
        if let Err(error) = self.config_saver.save(&self.config) {
            eprintln!("The settings could not be saved: {error:#}");
        }
    }

    /// Turn the computer off. If the system refuses, the window stays.
    pub fn shut_down_computer(&mut self, ctx: &egui::Context) {
        // The system may end the program before the window is closed.
        self.save_config();
        self.config_saver.flush();
        match crate::utils::power::shut_down() {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(error) => self.notifications.error_detailed(
                tr!("The computer could not be shut down"),
                format!("{error:#}"),
            ),
        }
    }

    /// Make these games favorites, or not any more.
    pub fn set_favorites_for(&mut self, games: &[String], favorite: bool) {
        let favorites = &mut self.config.favorite_games;
        let before = favorites.len();
        if favorite {
            favorites.extend(games.iter().cloned());
        } else {
            for game in games {
                favorites.remove(game);
            }
        }
        if favorites.len() != before {
            self.game_index_manager.update_favorites(favorites);
            self.library_changed();
            self.save_config();
        }
    }

    pub fn toggle_favorite(&mut self, game: &str) {
        let is_favorite = self.config.favorite_games.contains(game);
        self.set_favorites_for(&[game.to_owned()], !is_favorite);
    }

    /// Take over what the check of the game files found since the last frame.
    pub fn update_game_verification_statuses(&mut self) {
        self.rom_audit.collect();
        let revision = Some(self.rom_audit.revision());
        if self.applied_verification_revision == revision {
            return;
        }
        self.applied_verification_revision = revision;
        for game in &mut self.games {
            let status = self.rom_audit.verdict(&game.name);
            if game.verification_status != Some(status) {
                game.update_verification_status(status);
            }
        }
    }
}

impl MameApp {
    /// What a scan found, with the number shown beside "Ready to play".
    fn library_summary(&self) -> String {
        match crate::ui::redesign::ready_to_play(self) {
            0 => tr!("No games ready to play in your ROM folders").to_string(),
            1 => tr!("1 game ready to play").to_string(),
            count => trf!(
                "{} games ready to play",
                crate::ui::redesign::widgets::format_count(count)
            ),
        }
    }

    fn show_screen(&mut self, ctx: &egui::Context) {
        let mut shell = mem::take(&mut self.redesign_shell);
        shell.show(ctx, self);
        self.redesign_shell = shell;
    }
}

/// Frame loop and input handling for the application.
impl eframe::App for MameApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // While a game runs, or another window is in front, the pad is not ours.
        let accept = raw_input.focused && self.running_games == 0;
        let lists = self.redesign_shell.state.screen == RedesignScreen::Cabinet;
        self.gamepad.feed(raw_input, accept, lists);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.gamepad
            .update_settings(&self.config.preferences.gamepad);
        self.updates.poll();
        if self.updates.is_busy() {
            ctx.request_repaint_after(crate::update_check::POLL_INTERVAL);
        }
        if self.sync_ui_scale(ctx) {
            self.save_config();
        }
        if self.follow_background_work() {
            ctx.request_repaint_after(SOON);
        }
        self.poll_startup_videos();
        self.poll_startup_wheels();
        self.launch_startup_game();
        self.process_game_exits();
        self.update_game_verification_statuses();
        if self.rom_audit.keep_verdicts() {
            ctx.request_repaint_after(SOON);
        }
        self.icons.update(ctx, &self.config);

        self.show_screen(ctx);
        if self.dialog_manager.render_dialogs(ctx, &mut self.config) {
            self.save_config();
        }

        // What was started from the screen just now must be looked after too.
        if self.poll_rom_check() {
            ctx.request_repaint();
        }
        let auditing = self.rom_audit.is_running() && !self.rom_audit.is_paused();
        if auditing || self.rom_check.is_running() || self.is_loading() {
            ctx.request_repaint_after(SOON);
        }
        self.notifications.show(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // A search still waiting for the debounce must not be lost when the
        // window closes straight after typing or clearing it.
        let state = &self.redesign_shell.state;
        if state.search_debounce_deadline.is_some()
            && self.config.filter_settings.search_text != state.search_text_buf
        {
            self.config.filter_settings.search_text = state.search_text_buf.clone();
            self.save_config();
        }
        self.config_saver.flush();
        self.rom_audit.finish();
    }
}

/// When to look again at work that goes on in the background.
const SOON: Duration = Duration::from_millis(100);

impl MameApp {
    /// Take what finished in the background, whatever screen is open. Returns
    /// whether something did, or still goes on.
    fn follow_background_work(&mut self) -> bool {
        let mut active = self.follow_loading();
        if let Some((version, path)) = self.mame_versions.poll() {
            self.on_downloaded_mame_ready(&version, &path);
            active = true;
        }
        for (kind, path, note) in self.support_files.poll() {
            self.apply_support_file(kind, path, &note);
            active = true;
        }
        let found = self.media_packs.found_unset(&self.config);
        if !found.is_empty() {
            for (setting, path) in found {
                *setting(&mut self.config) = Some(path);
            }
            self.save_config();
        }
        for (kind, path, note) in self.media_packs.poll() {
            self.apply_media_pack(kind, path, &note);
            active = true;
        }
        if let Some(outcome) = self.game_videos.poll() {
            let made = outcome.made;
            let failed = outcome.failed.len();
            self.on_videos_made(outcome);
            if let Some(quit_when_done) = self.video_batch_quit.take() {
                eprintln!("Demo videos made: {made}, failed: {failed}");
                if quit_when_done {
                    self.repaint_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            active = true;
        }
        if let Some(outcome) = self.game_wheels.poll() {
            self.on_wheels_made(outcome);
            active = true;
        }
        active |= self.poll_rom_check();
        // Loading may have begun with the old file, so it has to end first.
        if self.categories_outdated
            && !self.is_loading()
            && self.loading_stage == LoadingStage::Complete
        {
            self.refresh_categories();
            active = true;
        }
        // Not at every key while the user types.
        let index = &self.game_index_manager;
        if index.is_cache_dirty() && index.last_filter_update.elapsed() > SOON / 10 {
            self.update_filtered_games_cache();
            active = true;
        }
        active
            || self.is_loading()
            || self.mame_versions.is_busy()
            || self.mame_versions.is_installed_scanning()
            || self.support_files.is_running()
            || self.media_packs.is_running()
            || self.game_videos.is_busy()
            || self.game_wheels.is_running()
            || self.media_packs.is_inventory_scanning()
            || self.rom_check.is_running()
    }
}

impl MameApp {
    pub fn show_software_lists(&mut self, ui: &mut egui::Ui) {
        let request = self.software_browser.show(ui, &self.config);
        if let Some(request) = request {
            self.launch_software(request);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(config: AppConfig) -> MameApp {
        MameApp::for_tests(config)
    }

    fn test_app_with_library(config: AppConfig, games: Vec<Game>) -> MameApp {
        let mut app = test_app(config);
        app.games = games;
        app.loading_stage = LoadingStage::Complete;
        app.build_game_index();
        app
    }

    fn fixture_game(name: &str, title: &str, maker: &str, year: &str) -> Game {
        let mut game = crate::testing::game(name, title, maker, year);
        game.driver = "fixture.cpp".into();
        game
    }

    fn mame_executable(name: &str, path: impl Into<String>, version: &str) -> MameExecutable {
        MameExecutable {
            name: name.to_string(),
            path: path.into(),
            version: version.to_string(),
            total_games: 0,
            working_games: 0,
        }
    }

    fn run_raw<T>(
        ctx: &egui::Context,
        input: egui::RawInput,
        mut draw: impl FnMut(&egui::Context) -> T,
    ) -> (egui::FullOutput, T) {
        let mut result = None;
        let output = ctx.run(input, |ctx| {
            result = Some(draw(ctx));
        });
        (output, result.expect("frame closure must run"))
    }

    fn run_pass<T>(
        ctx: &egui::Context,
        size: egui::Vec2,
        time: f64,
        events: Vec<egui::Event>,
        draw: impl FnMut(&egui::Context) -> T,
    ) -> (egui::FullOutput, T) {
        run_raw(
            ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(time),
                events,
                ..Default::default()
            },
            draw,
        )
    }

    fn pointer_frame(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn key_press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn text_center_in_shape<P: Fn(&str) -> bool>(
        shape: &egui::Shape,
        matches: &P,
    ) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if matches(&text.galley.job.text) => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .rev()
                .find_map(|child| text_center_in_shape(child, matches)),
            _ => None,
        }
    }

    fn topmost_text_center<P: Fn(&str) -> bool>(
        output: &egui::FullOutput,
        matches: P,
    ) -> Option<egui::Pos2> {
        output
            .shapes
            .iter()
            .rev()
            .find_map(|clipped| text_center_in_shape(&clipped.shape, &matches))
    }

    fn text_center(output: &egui::FullOutput, fragment: &str) -> Option<egui::Pos2> {
        topmost_text_center(output, |text| text.contains(fragment))
    }

    fn game_exit(seconds: u64, failure: Option<&str>) -> GameExit {
        GameExit {
            rom_name: "pacman".to_owned(),
            play_time: Duration::from_secs(seconds),
            failure: failure.map(str::to_owned),
        }
    }

    #[test]
    fn only_successful_runs_are_recorded_as_plays() {
        let mut config = AppConfig::default();
        let rejected = game_exit(1, Some("unknown option"));
        let reason = record_game_exit(&mut config, &rejected);
        assert_eq!(reason.as_deref(), Some("unknown option"));
        assert!(config.game_stats.is_empty());

        let played = game_exit(90, None);
        assert_eq!(record_game_exit(&mut config, &played), None);
        assert_eq!(record_game_exit(&mut config, &played), None);
        let stats = config
            .game_stats
            .get("pacman")
            .expect("successful runs must be counted");
        assert_eq!(stats.play_count, 2);
        assert_eq!(stats.total_play_time, 180);
        assert!(stats.last_played.is_some());
    }

    #[test]
    fn a_failed_exit_reported_by_a_watcher_is_not_counted() {
        let mut app = test_app(AppConfig::default());
        app.game_exit_tx
            .send(game_exit(2, Some("Required files are missing")))
            .unwrap();
        app.process_game_exits();
        assert!(app.config.game_stats.is_empty());
        assert!(app.game_exit_rx.try_recv().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_that_mame_rejects_wakes_the_ui_and_is_not_counted() {
        let workspace = tempfile::tempdir().unwrap();
        let stub = workspace.path().join("mame-stub");
        crate::testing::write_executable_script(&stub, "#!/bin/sh\nexit 6\n");
        let mut app = test_app(AppConfig {
            mame_executables: vec![mame_executable(
                "Test MAME",
                stub.to_string_lossy().into_owned(),
                "test",
            )],
            ..Default::default()
        });
        app.games = vec![fixture_game("pacman", "Pac-Man", "Namco", "1980")];

        let (wake_tx, wake_rx) = mpsc::channel();
        app.repaint_ctx.set_request_repaint_callback(move |_| {
            let _ = wake_tx.send(());
        });
        app.launch_game_at_index(0);
        wake_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("a rejected launch must wake an idle window when it exits");
        app.process_game_exits();
        assert!(app.config.game_stats.is_empty());
    }

    #[test]
    fn interface_size_follows_the_setting_and_remembers_keyboard_zoom() {
        let mut config = AppConfig::default();
        config.preferences.ui_scale = 1.5;
        let mut app = test_app(config);
        let ctx = egui::Context::default();
        let apply_ui_pass = |app: &mut MameApp| {
            run_raw(&ctx, egui::RawInput::default(), |ctx| {
                app.sync_ui_scale(ctx)
            })
            .1
        };

        assert!(!apply_ui_pass(&mut app));
        assert!(!apply_ui_pass(&mut app));
        assert_eq!(ctx.zoom_factor(), 1.5);

        app.config.preferences.ui_scale = 2.0;
        assert!(!apply_ui_pass(&mut app));
        assert!(!apply_ui_pass(&mut app));
        assert_eq!(ctx.zoom_factor(), 2.0);

        ctx.set_zoom_factor(1.7);
        assert!(apply_ui_pass(&mut app));
        assert_eq!(app.config.preferences.ui_scale, 1.7);
        assert!(!apply_ui_pass(&mut app));
        assert_eq!(ctx.zoom_factor(), 1.7);

        ctx.set_zoom_factor(0.3);
        assert!(apply_ui_pass(&mut app));
        assert_eq!(app.config.preferences.ui_scale, crate::models::UI_SCALE_MIN);
        assert!(!apply_ui_pass(&mut app));
        assert_eq!(ctx.zoom_factor(), crate::models::UI_SCALE_MIN);
    }

    #[test]
    fn the_redesign_library_still_lists_games_at_the_largest_interface_size() {
        let mut config = AppConfig::default();
        config.preferences.ui_scale = crate::models::UI_SCALE_PRESETS
            .iter()
            .map(|(_, preset)| *preset)
            .fold(1.0_f32, f32::max);
        let largest_scale = config.preferences.ui_scale;
        let mut app = test_app_with_library(
            config,
            vec![fixture_game("ddonpach", "DoDonPachi", "Cave", "1997")],
        );
        let context = egui::Context::default();
        crate::ui::redesign::fonts::install(&context);

        let mut latest = None;
        for frame in 0..4 {
            let (output, ()) = run_pass(
                &context,
                egui::vec2(1200.0, 800.0) / largest_scale,
                f64::from(frame) * 0.05,
                Vec::new(),
                |ctx| {
                    app.sync_ui_scale(ctx);
                    app.show_screen(ctx);
                },
            );
            latest = Some(output);
        }
        assert_eq!(context.zoom_factor(), largest_scale);
        let output = latest.expect("frames were rendered");
        assert!(
            text_center(&output, "DoDonPachi").is_some(),
            "game title missing from the library at {largest_scale}x"
        );
    }

    #[test]
    fn escape_returns_from_detail_and_ctrl_f_opens_library_search_without_deadlock() {
        use crate::ui::redesign::RedesignNavTab;

        let config = AppConfig::default();
        let mut app = test_app_with_library(
            config,
            vec![fixture_game("ddonpach", "DoDonPachi", "Cave", "1997")],
        );
        app.redesign_shell.state.open_detail(0);
        let context = egui::Context::default();
        crate::ui::redesign::fonts::install(&context);

        let send_frame =
            |app: &mut MameApp, time: f64, modifiers: egui::Modifiers, events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 800.0),
                    )),
                    time: Some(time),
                    modifiers,
                    events,
                    ..Default::default()
                };
                let _ = run_raw(&context, input, |ctx| app.show_screen(ctx));
            };

        send_frame(
            &mut app,
            0.05,
            egui::Modifiers::NONE,
            vec![key_press(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert_eq!(app.redesign_shell.state.screen, RedesignScreen::Library);

        app.redesign_shell
            .state
            .navigate_to(RedesignNavTab::Settings);
        send_frame(
            &mut app,
            0.10,
            egui::Modifiers::COMMAND,
            vec![key_press(egui::Key::F, egui::Modifiers::COMMAND)],
        );
        assert_eq!(app.redesign_shell.state.screen, RedesignScreen::Settings);
        assert!(app.redesign_shell.state.take_search_focus_request());
    }

    #[test]
    fn verification_statuses_apply_on_revision_change_and_after_rebuilding_the_library() {
        let mut app = test_app_with_library(
            AppConfig::default(),
            vec![fixture_game("pacman", "Pac-Man", "Namco", "1980")],
        );
        app.update_game_verification_statuses();
        assert_eq!(
            app.games[0].verification_status,
            Some(VerificationStatus::NotVerified)
        );

        let audit = crate::mame::audit::Audit {
            set: "pacman".into(),
            title: "Pac-Man".into(),
            verdict: VerificationStatus::Verified,
            missing: Vec::new(),
            wrong: Vec::new(),
            extra: Vec::new(),
            missing_disks: Vec::new(),
            failure: None,
        };
        app.rom_audit.add(audit, None);
        app.update_game_verification_statuses();
        assert_eq!(
            app.games[0].verification_status,
            Some(VerificationStatus::Verified)
        );

        app.games = vec![fixture_game("pacman", "Pac-Man", "Namco", "1980")];
        app.build_game_index();
        app.update_game_verification_statuses();
        assert_eq!(
            app.games[0].verification_status,
            Some(VerificationStatus::Verified),
            "newly loaded games must receive the current verification state"
        );
    }

    #[test]
    fn finished_rom_check_is_logged_once_even_after_a_fast_run() {
        use crate::mame::romset_check::RomCheckStatus;

        let mut app = test_app(AppConfig::default());
        app.rom_check.status = RomCheckStatus::Running;
        assert!(app.poll_rom_check());
        assert!(app.rom_check_was_running);

        app.rom_check.status = RomCheckStatus::Failed("boom".into());
        assert!(app.poll_rom_check());
        assert!(!app.rom_check_was_running);
        assert_eq!(app.activity_log.len(), 1);
        assert!(!app.activity_log[0].success);
        assert!(!app.poll_rom_check());
        assert_eq!(app.activity_log.len(), 1);
    }

    #[test]
    fn the_romless_switch_filters_the_list_and_the_counts_and_is_saved() {
        use crate::ui::redesign::{RedesignState, test_library as library};

        let media = fixture_game("media", "Audit Needs ROMs", "Audit", "1990");
        let mut rom_free = media.clone();
        rom_free.name = "romfree".into();
        rom_free.description = "Audit ROM Free".into();
        rom_free.requires_roms = false;
        let config = AppConfig {
            show_rom_icons: false,
            favorite_games: ["media".to_string(), "romfree".to_string()].into(),
            ..Default::default()
        };
        let mut app = test_app_with_library(config, vec![media, rom_free]);
        let context = egui::Context::default();
        RedesignTokens::install_fonts(&context);
        RedesignTokens::apply(&context, true);
        let mut state = RedesignState::default();
        let mut time = 0.0;
        let mut render = |app: &mut MameApp, state: &mut RedesignState, events| {
            time += 0.05;
            run_pass(&context, egui::vec2(1200.0, 900.0), time, events, |ctx| {
                library::show(ctx, app, state);
            })
            .0
        };

        let _ = render(&mut app, &mut state, Vec::new());
        for hidden in [true, false, true] {
            let output = render(&mut app, &mut state, Vec::new());
            let expected: &[usize] = if hidden { &[0] } else { &[0, 1] };
            assert_eq!(app.config.filter_settings.hide_romless_systems, hidden);
            assert_eq!(app.game_index_manager.get_filtered_games(), expected);
            assert!(text_center(&output, "Audit Needs ROMs").is_some());
            assert_eq!(text_center(&output, "Audit ROM Free").is_some(), !hidden);
            assert_eq!(state.sidebar_stats.all, expected.len().into());
            assert_eq!(state.sidebar_stats.available, expected.len().into());
            assert_eq!(
                crate::ui::redesign::ready_to_play(&app),
                state.sidebar_stats.available.titles
            );
            assert_eq!(state.sidebar_stats.favorites, expected.len());
            assert_eq!(state.table_rows.len(), expected.len());

            let switch = text_center(&output, "Hide systems without ROMs").unwrap();
            let _ = render(&mut app, &mut state, pointer_frame(switch, true));
            let _ = render(&mut app, &mut state, pointer_frame(switch, false));
        }
    }

    /// Draw the library until the rows and numbers are those of the filters.
    fn library_rows(
        context: &egui::Context,
        app: &mut MameApp,
        state: &mut crate::ui::redesign::RedesignState,
        time: &mut f64,
    ) -> usize {
        for _ in 0..3 {
            *time += 0.05;
            let _ = run_pass(
                context,
                egui::vec2(1200.0, 900.0),
                *time,
                Vec::new(),
                |ctx| {
                    crate::ui::redesign::test_library::show(ctx, app, state);
                },
            );
        }
        state.table_rows.len()
    }

    /// Every game must be listed under a genre, a genre must list as many as it
    /// says, and without its tick exactly those must be gone.
    fn check_genres(games: Vec<Game>) -> usize {
        use crate::ui::redesign::RedesignState;

        let mut config = AppConfig {
            show_rom_icons: false,
            catver_ini_path: Some("catver.ini".into()),
            ..Default::default()
        };
        config.preferences.modern_games_only = false;
        config.preferences.modern_collection = "all".into();
        config.filter_settings.hide_romless_systems = false;
        let mut app = test_app_with_library(config, games);
        let context = egui::Context::default();
        RedesignTokens::install_fonts(&context);
        RedesignTokens::apply(&context, true);
        let mut state = RedesignState::default();
        let mut time = 0.0;
        let all = library_rows(&context, &mut app, &mut state, &mut time);
        let genres = state.sidebar_stats.genres.clone();
        assert_eq!(state.sidebar_stats.all.titles, all);
        assert_eq!(genres.iter().map(|(_, count)| count).sum::<usize>(), all);
        for (genre, count) in &genres {
            state.selected_genre = Some(genre.clone());
            state.mark_table_dirty();
            let listed = library_rows(&context, &mut app, &mut state, &mut time);
            assert_eq!(listed, *count, "only {genre}");

            state.selected_genre = None;
            app.config.preferences.hidden_genres = [genre.clone()].into();
            state.mark_table_dirty();
            state.mark_sidebar_stats_dirty();
            let listed = library_rows(&context, &mut app, &mut state, &mut time);
            assert_eq!(listed, all - count, "without {genre}");
            assert_eq!(state.sidebar_stats.all.titles, listed, "without {genre}");
            assert_eq!(state.sidebar_stats.genres, genres, "without {genre}");
            app.config.preferences.hidden_genres.clear();
        }
        genres.len()
    }

    #[test]
    fn every_game_is_listed_in_its_genre_and_goes_with_its_tick() {
        let game = |name: &str, category: &str, parent: Option<&str>| Game {
            category: category.into(),
            parent: parent.map(Into::into),
            is_clone: parent.is_some(),
            ..fixture_game(name, name, "Capcom", "1994")
        };
        let genres = check_genres(vec![
            game("armwar", "Fighter / 2.5D", None),
            game("armwaru", "Fighter / 2.5D", Some("armwar")),
            // A version of another genre has a row of its own.
            game("pgear", "Platform / Fighter Scrolling", Some("armwar")),
            game("chesspro", "Board Game / Chess Machine", None),
        ]);
        assert_eq!(genres, 3);
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_MAME to MAME and OXMAMEUI_TEST_CATVER to its catver.ini"]
    fn every_machine_of_native_mame_is_listed_in_its_genre() {
        let mame = std::env::var("OXMAMEUI_TEST_MAME").expect("set OXMAMEUI_TEST_MAME");
        let file = std::env::var_os("OXMAMEUI_TEST_CATVER").expect("set OXMAMEUI_TEST_CATVER");
        let categories = crate::mame::Categories::read(file.as_ref()).unwrap();
        let mut games = crate::mame::scan_games(&mame, Some(&categories)).unwrap();
        games.sort_by(|a, b| a.name.cmp(&b.name));
        let without = games.iter().filter(|game| game.genre().is_empty()).count();
        assert_eq!(without, 0);
        let left_out = |text: &str| {
            let left_out = GameQuery::parse(text, true).left_out(&games);
            let chess = |game: &&Game| game.category.to_lowercase().contains("chess");
            let expected = games.iter().filter(chess).count();
            (left_out.len(), expected)
        };
        let (gone, chess) = left_out("-c:chess");
        assert!(gone == chess && chess > 400, "{gone} {chess}");
        println!(
            "{} machines, {} genres",
            games.len(),
            check_genres(games.clone())
        );
    }

    #[test]
    fn software_lists_find_their_machine_by_name_or_media_prefix() {
        let app = test_app_with_library(
            AppConfig::default(),
            vec![
                fixture_game("a800", "Atari 800", "Atari", "1979"),
                fixture_game("nes", "Nintendo Entertainment System", "Nintendo", "1983"),
            ],
        );
        assert_eq!(app.machine_for_software("nes"), Some(1));
        assert_eq!(app.machine_for_software("a800_flop"), Some(0));
        assert_eq!(app.machine_for_software("a800_flop_orig"), Some(0));
        assert_eq!(app.machine_for_software("unknown_flop"), None);
    }

    #[test]
    fn video_batches_choose_ready_games_and_honour_force_and_names() {
        use crate::mame::BatchRequest;
        let folder = tempfile::tempdir().unwrap();
        let config = AppConfig {
            video_path: Some(folder.path().to_path_buf()),
            ..AppConfig::default()
        };
        let mut clone = fixture_game("pacman_clone", "Pac-Man Clone", "Namco", "1980");
        clone.is_clone = true;
        clone.parent = Some("pacman".to_owned());
        let mut missing = fixture_game("missing", "Missing", "Test", "1990");
        missing.status = RomStatus::Missing;
        let mut computer = fixture_game("computer", "Computer", "Test", "1980");
        computer.category = "Computer / Home System".to_owned();
        let app = test_app_with_library(
            config,
            vec![
                fixture_game("pacman", "Pac-Man", "Namco", "1980"),
                clone,
                fixture_game("galaga", "Galaga", "Namco", "1981"),
                missing,
                computer,
            ],
        );

        let all = BatchRequest::default();
        let (chosen, notes) = app.choose_video_batch(&all);
        assert!(notes.is_empty());
        let names: Vec<_> = chosen
            .iter()
            .map(|&index| app.games[index].name.as_str())
            .collect();
        assert_eq!(names, ["pacman", "galaga"]);

        // An existing video is kept unless --force is given.
        std::fs::write(folder.path().join("pacman.mp4"), b"video").unwrap();
        let (chosen, _) = app.choose_video_batch(&all);
        assert_eq!(
            chosen
                .iter()
                .map(|&index| app.games[index].name.as_str())
                .collect::<Vec<_>>(),
            ["galaga"]
        );
        let forced = BatchRequest {
            force: true,
            ..BatchRequest::default()
        };
        assert_eq!(app.choose_video_batch(&forced).0.len(), 2);

        let named = BatchRequest {
            games: vec![
                "Pac-Man".into(),
                "missing".into(),
                "pacman".into(),
                "nope".into(),
                "Galaga".into(),
            ],
            force: false,
            quit_when_done: false,
        };
        let (chosen, notes) = app.choose_video_batch(&named);
        assert_eq!(
            chosen
                .iter()
                .map(|&index| app.games[index].name.as_str())
                .collect::<Vec<_>>(),
            ["galaga"]
        );
        assert_eq!(notes.len(), 4);
        assert!(notes.iter().any(|note| note.contains("nope")));
        assert!(notes.iter().any(|note| note.contains("missing")));
        assert!(notes.iter().any(|note| note.contains("video exists")));
    }

    #[test]
    fn settings_open_the_window_with_every_mame_option() {
        use crate::ui::redesign::RedesignNavTab;

        let mut app = test_app(AppConfig::default());
        app.redesign_shell.state.started = true;
        app.redesign_shell
            .state
            .navigate_to(RedesignNavTab::Settings);
        app.redesign_shell.state.settings_section =
            crate::ui::redesign::test_settings_section_defaults();
        let context = egui::Context::default();
        crate::ui::redesign::fonts::install(&context);
        let mut time = 0.0;
        let mut frame = |app: &mut MameApp, events| {
            time += 0.05;
            run_pass(&context, egui::vec2(1200.0, 1400.0), time, events, |ctx| {
                app.show_screen(ctx)
            })
            .0
        };
        let _ = frame(&mut app, Vec::new());
        let output = frame(&mut app, Vec::new());
        let row = text_center(&output, "All MAME options").expect("a row for every option");
        let edit = text_center(&output, "Edit…").expect("an edit button");
        let row = egui::pos2(edit.x, row.y + 8.0);
        let _ = frame(&mut app, pointer_frame(row, true));
        let _ = frame(&mut app, pointer_frame(row, false));
        assert!(app.dialog_manager.is_any_dialog_open());
    }
}
