//! Reads the list of games: first the machines that MAME knows, then which of
//! them have their files in the ROM folders. Both happen on other threads.

use super::MameApp;
use crate::mame::{Categories, scan_games, session_cache};
use crate::models::{AppConfig, Game, LoadingStage};
use crate::utils::rom_files::look_for_files;
use crate::{tr, trf};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// What the thread reports. All but `Looked` are the last thing it says.
pub enum Report {
    /// What the startup cache had, or nothing if it is no longer usable.
    Cache(Option<session_cache::CachedScan>),
    /// All machines of MAME, or why it could not tell.
    Machines(anyhow::Result<Vec<Game>>),
    /// How many games were looked for, and of how many.
    Looked(usize, usize),
    /// All games, with the state of their files.
    Games(Vec<Game>),
}

/// The part of loading that goes on.
pub struct Loading {
    pub reports: Receiver<Report>,
    /// The folders or MAME were changed after it began, so what it finds is of
    /// no use any more.
    pub outdated: bool,
}

/// Games by their short name, as the search for files wants them.
fn by_name(games: impl IntoIterator<Item = Game>) -> HashMap<String, Game> {
    let named = games.into_iter().map(|game| (game.name.clone(), game));
    named.collect()
}

/// The MAME that is used, if there is one.
fn chosen_mame(config: &AppConfig) -> Option<&str> {
    let mame = config.mame_executables.get(config.selected_mame_index)?;
    Some(mame.path.as_str()).filter(|path| !path.is_empty())
}

fn rom_folders(config: &AppConfig) -> Vec<PathBuf> {
    let folders = config.game_folders().filter(|folder| folder.is_dir());
    folders.cloned().collect()
}

fn read_machines(mame: &str, category_file: Option<PathBuf>) -> anyhow::Result<Vec<Game>> {
    let categories = category_file.and_then(|file| {
        // The games are of use without genres too.
        Categories::read(&file)
            .inspect_err(|error| eprintln!("No genres from {}: {error}", file.display()))
            .ok()
    });
    scan_games(mame, categories.as_ref())
}

impl MameApp {
    /// Show the games of the last time if nothing changed since, and read
    /// again only what did. Reading and fingerprinting the cache happen on a
    /// thread, so the window shows itself while they go on.
    pub(super) fn load_at_start(&mut self) {
        if chosen_mame(&self.config).is_none() {
            return;
        }
        if self.config.rom_paths.is_empty() {
            self.read_mame();
            return;
        }
        let config = self.config.clone();
        self.start(LoadingStage::LoadingMame, move |sender| {
            let _ = sender.send(Report::Cache(session_cache::load(&config)));
        });
    }

    fn take_startup_cache(&mut self, cached: Option<session_cache::CachedScan>) {
        use session_cache::CachedScan;
        let (cached, is_current) = match cached {
            Some(CachedScan::Complete(cached)) => (cached, true),
            Some(CachedScan::RomsChanged(cached)) if self.has_rom_folder() => (cached, false),
            _ => {
                self.read_mame();
                return;
            }
        };
        self.metadata_source = Some(session_cache::mame_fingerprint(&self.config));
        self.games = cached.games;
        self.all_manufacturers = cached.manufacturers;
        self.build_game_index();
        if is_current {
            self.loading_stage = LoadingStage::Complete;
            self.loaded_from_cache = true;
            self.log_activity(tr!("Startup cache"), self.library_summary(), true);
        } else {
            self.look_for_roms();
        }
    }

    pub(super) fn has_rom_folder(&self) -> bool {
        !rom_folders(&self.config).is_empty()
    }

    /// Whether the machines at hand are those of the chosen MAME, with the
    /// genres of the chosen file. Then only the ROMs need to be looked for.
    fn machines_are_current(&self) -> bool {
        let source = || session_cache::mame_fingerprint(&self.config);
        (!self.games.is_empty() || !self.game_metadata.is_empty())
            && self.metadata_source.as_ref() == Some(&source())
    }

    fn start(&mut self, stage: LoadingStage, work: impl FnOnce(Sender<Report>) + Send + 'static) {
        let (sender, reports) = channel();
        self.loading_stage = stage;
        self.loading_progress = (0, 0);
        self.loading = Some(Loading {
            reports,
            outdated: false,
        });
        std::thread::spawn(move || work(sender));
    }

    /// Ask MAME for its machines, and look for their files after that.
    pub(super) fn read_mame(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let Some(mame) = chosen_mame(&self.config).map(str::to_owned) else {
            return;
        };
        let categories = self.config.catver_ini_path.clone();
        self.metadata_source = Some(session_cache::mame_fingerprint(&self.config));
        self.start(LoadingStage::LoadingMame, move |sender| {
            let _ = sender.send(Report::Machines(read_machines(&mame, categories)));
        });
    }

    /// Look which of the known machines have their files. The games on screen
    /// stay there until it is done.
    fn look_for_roms(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let folders = rom_folders(&self.config);
        let mut machines = std::mem::take(&mut self.game_metadata);
        if machines.is_empty() {
            machines = by_name(self.games.iter().cloned());
        }
        if folders.is_empty() || machines.is_empty() {
            self.game_metadata = machines;
            self.loading_stage = LoadingStage::Error;
            return;
        }
        self.start(LoadingStage::ScanningRoms, move |sender| {
            let report = |done, of| {
                let _ = sender.send(Report::Looked(done, of));
            };
            let games = look_for_files(machines.into_values().collect(), &folders, report);
            let _ = sender.send(Report::Games(games));
        });
    }

    /// Take what the thread has found since the last frame. Returns whether
    /// one was at work.
    pub(super) fn follow_loading(&mut self) -> bool {
        let Some(loading) = self.loading.take() else {
            return false;
        };
        let end = loop {
            match loading.reports.try_recv() {
                Ok(Report::Looked(done, of)) => self.loading_progress = (done, of),
                Ok(end) => break Some(end),
                Err(TryRecvError::Disconnected) => break None,
                Err(TryRecvError::Empty) => {
                    self.loading = Some(loading);
                    return true;
                }
            }
        };
        self.loading_progress = (0, 0);
        self.loading_stage = LoadingStage::Idle;
        if loading.outdated {
            self.read_mame();
            return true;
        }
        match end {
            Some(Report::Cache(cached)) => self.take_startup_cache(cached),
            Some(Report::Machines(Ok(machines))) => self.take_machines(machines),
            Some(Report::Games(games)) => self.take_games(games),
            Some(Report::Machines(Err(error))) => {
                self.loading_failed(&trf!("Failed: {}", format!("{error:#}")))
            }
            Some(Report::Looked(..)) | None => {
                self.loading_failed(tr!("Background scan ended unexpectedly"));
            }
        }
        true
    }

    fn loading_failed(&mut self, reason: &str) {
        eprintln!("The games could not be read. {reason}");
        self.loading_stage = LoadingStage::Error;
        self.log_activity(tr!("Library scan"), reason, false);
    }

    fn take_machines(&mut self, machines: Vec<Game>) {
        let makers = machines.iter().map(|game| game.manufacturer.as_str());
        let mut makers: Vec<&str> = makers.filter(|maker| !maker.is_empty()).collect();
        makers.sort_unstable();
        makers.dedup();
        self.all_manufacturers = makers.into_iter().map(str::to_owned).collect();
        self.game_metadata = by_name(machines);
        if self.config.rom_paths.is_empty() {
            self.loading_stage = LoadingStage::Complete;
        } else {
            self.look_for_roms();
        }
    }

    fn take_games(&mut self, games: Vec<Game>) {
        self.games = games;
        self.selected_game = (self.selected_game).filter(|index| *index < self.games.len());
        self.loading_stage = LoadingStage::Complete;
        self.loaded_from_cache = false;
        self.save_session();
        self.build_game_index();
        self.game_index_manager.mark_cache_dirty();
        let summary = self.library_summary();
        self.log_activity(tr!("Library scan"), summary.clone(), true);
        if self.config.preferences.enable_toast_notifications {
            self.notifications.success(tr!("Library ready"), summary);
        }
    }

    /// Keep the games for the next start.
    fn save_session(&self) {
        session_cache::save_after_scan(
            self.config.clone(),
            self.games.clone(),
            self.all_manufacturers.clone(),
        );
    }

    /// The user wants the library to be read again.
    pub fn on_refresh_clicked(&mut self) {
        if self.machines_are_current() {
            self.look_for_roms();
        } else {
            self.read_mame();
        }
    }

    /// Another MAME or other folders were chosen.
    pub fn on_directories_changed(&mut self) {
        self.save_config();
        self.software_browser.reload();
        self.selected_game = None;
        self.loaded_from_cache = false;

        let games = std::mem::take(&mut self.games);
        if let Some(loading) = &mut self.loading {
            loading.outdated = true;
            self.game_metadata.clear();
        } else {
            if self.has_rom_folder() && !games.is_empty() {
                self.game_metadata = by_name(games);
            }
            if self.has_rom_folder() && self.machines_are_current() {
                self.look_for_roms();
            } else {
                self.game_metadata.clear();
                self.loading_stage = LoadingStage::Idle;
                self.read_mame();
            }
        }

        self.game_index_manager.reset();
        self.icons.clear_cache();
        self.redesign_shell.state.artwork_loader.clear_cache();
        self.library_changed();
    }

    /// Another category file was chosen: give the games on screen their new
    /// genres. Neither MAME nor the files of the games are read for that.
    pub(super) fn refresh_categories(&mut self) {
        self.categories_outdated = false;
        let Some(file) = &self.config.catver_ini_path else {
            return;
        };
        let categories = match Categories::read(file) {
            Ok(categories) => categories,
            Err(error) => {
                let reason = format!("{}: {error}", file.display());
                self.notifications.error_detailed(tr!("Genres"), reason);
                return;
            }
        };
        // Before the first search for files the games are only in the metadata.
        for game in self.games.iter_mut().chain(self.game_metadata.values_mut()) {
            if let Some(genre) = categories.genre_of(&game.name, game.parent.as_deref()) {
                game.category = genre.to_owned();
            }
        }
        self.refresh_search_index();
        self.metadata_source = Some(session_cache::mame_fingerprint(&self.config));
        self.game_index_manager.mark_cache_dirty();
        self.library_changed();
        if !self.games.is_empty() {
            self.save_session();
        }
        let summary = trf!("{} categories read", categories.len());
        self.log_activity(tr!("Genres"), summary, true);
    }

    /// Have the table and the numbers beside it made again.
    pub(super) fn library_changed(&mut self) {
        self.redesign_shell.state.mark_table_dirty();
        self.redesign_shell.state.mark_sidebar_stats_dirty();
    }

    /// Whether the interface has to look again soon for what is loading.
    pub(super) fn is_loading(&self) -> bool {
        self.loading.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MameExecutable, RomStatus};
    use std::time::{Duration, Instant};

    /// An application with this MAME and a ROM folder with these files.
    fn app_with(mame: &str, files: &[&str]) -> (tempfile::TempDir, MameApp) {
        let folder = tempfile::tempdir().unwrap();
        for file in files {
            std::fs::write(folder.path().join(file), "zip").unwrap();
        }
        let config = AppConfig {
            mame_executables: vec![MameExecutable {
                path: mame.to_owned(),
                ..Default::default()
            }],
            rom_paths: vec![folder.path().to_owned()],
            ..Default::default()
        };
        (
            folder,
            MameApp::with_config(config, &eframe::egui::Context::default()),
        )
    }

    fn games(names: &[&str]) -> Vec<Game> {
        let game = |name: &&str| crate::testing::game(name, name, "Namco", "1980");
        names.iter().map(game).collect()
    }

    /// Have `app` believe that its MAME was read already.
    fn machines_were_read(app: &mut MameApp) {
        app.metadata_source = Some(session_cache::mame_fingerprint(&app.config));
        app.loading_stage = LoadingStage::Complete;
    }

    fn wait(app: &mut MameApp) {
        let start = Instant::now();
        while app.follow_loading() {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Put `reports` where a thread would have sent them.
    fn receive(app: &mut MameApp, stage: LoadingStage, reports: Vec<Report>) {
        app.start(stage, |_| {});
        let (sender, receiver) = channel();
        for report in reports {
            sender.send(report).unwrap();
        }
        app.loading.as_mut().unwrap().reports = receiver;
    }

    #[test]
    fn a_failed_mame_is_reported_and_can_be_tried_again() {
        let (_folder, mut app) = app_with("/nowhere/mame", &[]);
        for tries in 1..3 {
            app.on_refresh_clicked();
            assert_eq!(app.loading_stage, LoadingStage::LoadingMame);
            wait(&mut app);
            assert_eq!(app.loading_stage, LoadingStage::Error);
            assert_eq!(app.activity_log.len(), tries);
            assert!(!app.activity_log[0].success);
        }
    }

    #[test]
    fn a_thread_that_ends_without_a_result_is_a_failure() {
        let (_folder, mut app) = app_with("mame", &[]);
        receive(
            &mut app,
            LoadingStage::ScanningRoms,
            vec![Report::Looked(3, 9)],
        );
        assert!(app.follow_loading());
        assert_eq!(app.loading_stage, LoadingStage::Error);
        assert_eq!(app.loading_progress, (0, 0));
        assert!(!app.is_loading());
        assert!(!app.activity_log[0].success);
    }

    #[test]
    fn only_one_thread_loads_at_a_time() {
        let (_folder, mut app) = app_with("mame", &[]);
        let (sender, reports) = channel();
        app.start(LoadingStage::ScanningRoms, |_| {});
        app.loading.as_mut().unwrap().reports = reports;
        sender.send(Report::Looked(1, 2)).unwrap();
        app.on_refresh_clicked();
        app.follow_loading();
        assert_eq!(app.loading_stage, LoadingStage::ScanningRoms);
        assert_eq!(app.loading_progress, (1, 2));
        assert!(app.is_loading());
    }

    #[test]
    fn what_was_found_in_folders_that_changed_since_is_not_taken() {
        let (_folder, mut app) = app_with("/nowhere/mame", &[]);
        let found = Report::Games(games(&["pacman"]));
        receive(&mut app, LoadingStage::ScanningRoms, vec![found]);
        app.on_directories_changed();
        assert_eq!(app.loading_stage, LoadingStage::ScanningRoms);
        assert!(app.follow_loading());
        assert!(app.games.is_empty());
        assert_eq!(app.loading_stage, LoadingStage::LoadingMame);
        assert!(!app.loading.as_ref().unwrap().outdated);
    }

    #[test]
    fn a_folder_that_changes_is_looked_at_without_reading_mame_again() {
        // Reading this MAME would fail.
        for shown in [false, true] {
            let (_folder, mut app) = app_with("/nowhere/mame", &["pacman.zip"]);
            let known = games(&["pacman", "galaga"]);
            if shown {
                app.games = known;
            } else {
                // MAME was read when there was no folder yet.
                app.game_metadata = by_name(known);
            }
            machines_were_read(&mut app);
            app.on_directories_changed();
            assert_eq!(app.loading_stage, LoadingStage::ScanningRoms);
            wait(&mut app);
            assert_eq!(app.loading_stage, LoadingStage::Complete);
            assert_eq!(app.games.len(), 2);
            for game in &app.games {
                let is_there = game.status == RomStatus::Available;
                assert_eq!(is_there, game.name == "pacman");
            }

            // Another MAME has other machines.
            app.config.mame_executables[0].path = "/elsewhere/mame".to_owned();
            app.on_directories_changed();
            assert_eq!(app.loading_stage, LoadingStage::LoadingMame);
            assert!(app.games.is_empty());
        }
    }

    #[test]
    fn a_disk_in_the_folder_for_chds_is_found() {
        let (_roms, mut app) = app_with("/no/such/mame", &["area51.zip"]);
        let disks = tempfile::tempdir().unwrap();
        std::fs::create_dir(disks.path().join("area51")).unwrap();
        std::fs::write(disks.path().join("area51/area51.chd"), "").unwrap();
        app.games = games(&["area51"]);
        app.games[0].requires_chd = true;
        app.games[0].chd_name = Some("area51".to_owned());
        machines_were_read(&mut app);
        app.on_refresh_clicked();
        wait(&mut app);
        assert_eq!(app.games[0].status, RomStatus::ChdMissing);

        app.config.extra_rom_dirs = vec![disks.path().to_owned()];
        app.on_directories_changed();
        wait(&mut app);
        assert_eq!(app.games[0].status, RomStatus::Available);
    }

    #[test]
    fn makers_are_listed_once_and_the_files_are_looked_for_next() {
        let (folder, mut app) = app_with("mame", &[]);
        let mut found = games(&["pacman", "galaga", "pong"]);
        found[1].manufacturer.clear();
        found[2].manufacturer = "Atari".to_owned();
        app.take_machines(found.clone());
        assert_eq!(app.all_manufacturers, ["Atari", "Namco"]);
        assert_eq!(app.loading_stage, LoadingStage::ScanningRoms);
        wait(&mut app);
        assert_eq!(app.games.len(), 3);

        // The folder is gone, so the machines wait for another.
        drop(folder);
        app.take_machines(found.clone());
        assert_eq!(app.loading_stage, LoadingStage::Error);
        assert_eq!(app.game_metadata.len(), 3);
        app.config.rom_paths.clear();
        app.take_machines(found);
        assert_eq!(app.loading_stage, LoadingStage::Complete);
    }

    #[test]
    fn the_games_that_are_there_are_counted_not_all_of_mames() {
        let (_folder, mut app) = app_with("mame", &[]);
        let none = "No games ready to play in your ROM folders";
        assert_eq!(app.library_summary(), none);
        let mut found = games(&["here", "version", "absent"]);
        found[1].is_clone = true;
        found[1].parent = Some("here".to_owned());
        found[2].status = RomStatus::Missing;
        app.selected_game = Some(5);
        receive(
            &mut app,
            LoadingStage::ScanningRoms,
            vec![Report::Games(found)],
        );
        app.follow_loading();
        assert_eq!(app.games.len(), 3);
        assert_eq!(app.selected_game, None);
        assert_eq!(app.library_summary(), "1 game ready to play");
    }

    #[test]
    fn new_genres_reach_all_games_that_are_known() {
        let (folder, mut app) = app_with("mame", &[]);
        let file = folder.path().join("catver.ini");
        std::fs::write(&file, "[Category]\npacman=Maze / Collect\n").unwrap();
        app.config.catver_ini_path = Some(file);
        app.game_metadata = by_name(games(&["pacman", "galaga"]));
        let before = app.game_metadata["galaga"].category.clone();
        app.refresh_categories();
        assert_eq!(app.game_metadata["pacman"].category, "Maze / Collect");
        assert_eq!(app.game_metadata["galaga"].category, before);
        assert!(app.activity_log[0].detail.starts_with("1 categories"));
    }
}
