//! Main entry point for the full-window shell.

use super::state::{
    RedesignCollection, RedesignNavTab, RedesignScreen, RedesignState, SettingsSection,
};
use super::tokens::RedesignTokens;
use super::topbar;
use super::views;
use super::views::cabinet_exit::{ExitChoice, ExitMenu, leaving};
use super::views::library::LibraryAction;
use super::views::library_table::{CursorMove, cursor_position, fold_cursor, moved_cursor};
use super::views::quick_search::QuickAction;
use crate::app::MameApp;
use crate::models::{ArcadeExit, LoadingStage};
use crate::ui::components::game_properties::PropertiesTab;
use crate::ui::panels::{ambience, video_player};
use crate::utils::power;
use crate::{tr, trf};
use eframe::egui;

const TABLE_PAGE_ROWS: isize = 10;
const SCREEN_FADE_SECONDS: f64 = 0.16;

#[derive(Default)]
pub struct RedesignShell {
    pub state: RedesignState,
}

fn root_canvas(ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_ROOT())
                .inner_margin(0.0),
        )
        .show(ctx, add_contents);
}

fn software_lists_canvas(ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_ROOT())
                .inner_margin(egui::Margin::symmetric(24, 10)),
        )
        .show(ctx, add_contents);
}

impl RedesignShell {
    pub fn show(&mut self, ctx: &egui::Context, app: &mut MameApp) {
        self.show_screen(ctx, app);
        self.state.videos.end_pass();
        let wanted = ambience::wanted(
            &app.config.preferences.arcade,
            self.state.screen == RedesignScreen::Cabinet,
            app.running_games > 0,
            ctx.input(|input| input.focused),
        );
        (self.state.ambience).update(wanted, video_player::endless_sound);
    }

    fn show_screen(&mut self, ctx: &egui::Context, app: &mut MameApp) {
        let animations = app.config.preferences.modern_animations;
        if RedesignTokens::follow(&app.config.preferences) || !self.state.style_applied {
            RedesignTokens::apply(ctx, animations);
            self.state.style_applied = true;
        }

        if self.state.invalidate_on_games_reloaded(
            app.games.len(),
            app.games.as_ptr() as usize,
            app.loading_stage,
        ) {
            app.selected_game = None;
        }
        self.choose_start_page(app);
        self.start_arcade(ctx, app);

        if self.state.screen == RedesignScreen::Cabinet {
            let action = views::cabinet::show(ctx, app, &mut self.state);
            let exit = action.exit;
            self.apply_library_action(app, action);
            self.fade_in(ctx, animations);
            if let Some(exit) = exit {
                // The menu names the library, also after a look from the settings.
                self.state.cabinet.from_settings = false;
                self.leave_arcade(ctx, app, exit);
                // The key that chose it must not do anything on the next page.
            } else {
                self.process_shortcuts(ctx, app);
            }
            return;
        }

        self.show_shell_frame(ctx, app);
        self.show_overlays(ctx, app);
        self.fade_in(ctx, animations);
        self.process_shortcuts(ctx, app);
    }

    fn show_shell_frame(&mut self, ctx: &egui::Context, app: &mut MameApp) {
        let top_bar_action = egui::TopBottomPanel::top("redesign_topbar")
            .exact_height(RedesignTokens::TOP_BAR_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(RedesignTokens::BG_PANEL())
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| topbar::show_top_bar(ui, app, &mut self.state))
            .inner;
        self.apply_top_bar(ctx, app, top_bar_action);

        match self.state.screen {
            RedesignScreen::Cabinet => {}
            RedesignScreen::Home => {
                let action = views::home::show(ctx, app, &mut self.state);
                self.apply_library_action(app, action);
            }
            RedesignScreen::SoftwareLists => {
                software_lists_canvas(ctx, |ui| {
                    let back = super::widgets::text_link(
                        ui,
                        tr!("← Library"),
                        super::fonts::semibold(12.0),
                        RedesignTokens::TEXT_SECONDARY(),
                    );
                    if back.on_hover_text("Esc").clicked() {
                        self.state.screen = RedesignScreen::Library;
                    }
                    ui.add_space(6.0);
                    app.show_software_lists(ui);
                });
            }
            RedesignScreen::Library => {
                let action = views::library::show(ctx, app, &mut self.state);
                self.apply_library_action(app, action);
            }
            RedesignScreen::Detail => {
                root_canvas(ctx, |ui| {
                    let action = views::detail::show(ui, app, &mut self.state);
                    if action.back {
                        self.state.back_to_library();
                    }
                    if action.play
                        && let Some(index) = self.state.detail_game_index
                    {
                        app.launch_game_at_index(index);
                    }
                    if action.toggle_favorite
                        && let Some(index) = self.state.detail_game_index
                        && let Some(name) = app.games.get(index).map(|game| game.name.clone())
                    {
                        app.toggle_favorite(&name);
                    }
                    if action.configure
                        && let Some(index) = self.state.detail_game_index
                    {
                        app.open_game_properties_at(index, PropertiesTab::Display);
                    }
                    if action.verify
                        && let Some(index) = self.state.detail_game_index
                    {
                        self.verify_game_at(app, index);
                    }
                    if action.make_video
                        && let Some(index) = self.state.detail_game_index
                    {
                        app.make_videos(&[index]);
                    }
                });
            }
            RedesignScreen::Verification => {
                root_canvas(ctx, |ui| {
                    views::verification::show(ui, app, &mut self.state.rom_match_open);
                });
            }
            RedesignScreen::Activity => {
                views::library::refresh_sidebar_stats(app, &mut self.state);
                let ready = self.state.sidebar_stats.available.titles;
                root_canvas(ctx, |ui| {
                    views::activity::show(ui, app, ready);
                });
            }
            RedesignScreen::Settings => {
                root_canvas(ctx, |ui| {
                    let action = views::settings::show(
                        ui,
                        app,
                        &mut self.state.settings_section,
                        &mut self.state.settings_search,
                    );
                    if action.style_changed {
                        self.state.style_applied = false;
                    }
                    if let Some(tab) = action.open_default_properties {
                        app.open_default_game_properties(tab);
                    }
                    if let Some(search) = action.open_all_options {
                        app.dialog_manager
                            .open_advanced_settings(&app.config, search);
                    }
                    if action.open_rom_match {
                        self.state.navigate_to(RedesignNavTab::Verification);
                        self.state.rom_match_open = true;
                    }
                    if action.open_arcade {
                        views::cabinet::enter(ctx, app, &mut self.state);
                        self.state.cabinet.from_settings = true;
                    }
                    if !(action.save_config || action.rescan_needed) {
                        return;
                    }
                    self.state.artwork_loader.clear_cache();
                    if action.rescan_needed {
                        // The shell is not in its place while it draws, so
                        // its own state has to be told here.
                        app.on_directories_changed();
                        self.state.mark_table_dirty();
                        self.state.mark_sidebar_stats_dirty();
                    } else {
                        app.save_config();
                    }
                });
            }
        }
    }

    fn show_overlays(&mut self, ctx: &egui::Context, app: &mut MameApp) {
        if self.state.setup_open {
            let setup_action = views::setup::show(ctx, app, &mut self.state.setup);
            if setup_action.open_directories {
                self.state.setup_open = false;
                self.go_to_settings(SettingsSection::Mame);
            } else if setup_action.start_scan {
                self.state.setup_open = false;
                app.save_config();
                app.on_directories_changed();
            } else if setup_action.close {
                self.state.setup_open = false;
            }
            if !self.state.setup_open {
                self.state.setup = Default::default();
            }
        }

        if self.state.shortcuts_open {
            views::shortcuts::show(ctx, &mut self.state.shortcuts_open);
        }
    }

    /// Home, unless the user prefers the library.
    fn choose_start_page(&mut self, app: &mut MameApp) {
        if self.state.started {
            return;
        }
        self.state.started = true;
        self.state.arcade_wanted |= app.config.preferences.start_in_arcade;
        if app.config.preferences.modern_start_home && self.state.screen == RedesignScreen::Library
        {
            self.state.screen = RedesignScreen::Home;
        }
    }

    /// Arcade mode, if it was asked for at the start. It waits for the games,
    /// and gives way to the setup and to a page the user has opened meanwhile.
    fn start_arcade(&mut self, ctx: &egui::Context, app: &MameApp) {
        if !self.state.arcade_wanted {
            return;
        }
        let at_start = matches!(
            self.state.screen,
            RedesignScreen::Home | RedesignScreen::Library
        );
        if self.state.setup_open || !at_start || app.loading_stage == LoadingStage::Error {
            self.state.arcade_wanted = false;
        } else if app.loading_stage == LoadingStage::Complete {
            self.state.arcade_wanted = false;
            views::cabinet::enter(ctx, app, &mut self.state);
        }
    }

    fn leave_arcade(&mut self, ctx: &egui::Context, app: &mut MameApp, exit: ExitChoice) {
        match exit {
            ExitChoice::Library => views::cabinet::leave(ctx, &mut self.state),
            ExitChoice::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            ExitChoice::ShutDown => app.shut_down_computer(ctx),
            ExitChoice::Cancel => {}
        }
        ctx.request_repaint();
    }

    fn go_to_settings(&mut self, section: SettingsSection) {
        self.state.settings_section = section;
        self.state.navigate_to(RedesignNavTab::Settings);
    }

    fn begin_verification(&mut self, app: &mut MameApp, name: &str) {
        if let Some(game) = app.games.iter().find(|game| game.name == name) {
            app.rom_audit.check_one(&app.config, game);
        }
        self.state.navigate_to(RedesignNavTab::Verification);
        self.state.rom_match_open = false;
    }

    fn verify_game_at(&mut self, app: &mut MameApp, index: usize) {
        if let Some(name) = app.games.get(index).map(|game| game.name.clone()) {
            self.begin_verification(app, &name);
        }
    }

    fn apply_top_bar(
        &mut self,
        ctx: &egui::Context,
        app: &mut MameApp,
        action: topbar::TopBarAction,
    ) {
        if action.arcade_mode {
            views::cabinet::enter(ctx, app, &mut self.state);
        }
        if action.choose_mame {
            self.go_to_settings(SettingsSection::Mame);
        }
        let Some(search) = action.search else {
            return;
        };
        self.state.quick.open = false;
        // The box goes back to what the library is showing.
        let query = std::mem::replace(
            &mut self.state.search_text_buf,
            app.config.filter_settings.search_text.clone(),
        );
        match search {
            QuickAction::Close => {}
            QuickAction::Open(index) => {
                self.state.cursor = Some(index);
                self.state.open_detail(index);
            }
            QuickAction::ShowAll => {
                // What the filters leave out is only let in when it is what was
                // looked for.
                let best = self
                    .state
                    .quick
                    .best()
                    .and_then(|index| app.games.get(index));
                if let Some(game) = best {
                    let preferences = &mut app.config.preferences;
                    preferences.modern_games_only &= game.is_game();
                    preferences.modern_hide_gambling &= !game.is_gambling();
                    preferences.modern_hide_pocket &= !game.is_pocket_game();
                    preferences.modern_hide_mature &= !game.is_mature();
                    preferences.hidden_genres.remove(game.genre());
                    preferences.modern_working_only &= game.driver_status != "preliminary";
                }
                self.state.browse(
                    &mut app.config.preferences,
                    RedesignCollection::AllGames,
                    None,
                );
                app.save_config();
                self.state.set_search(&query);
            }
        }
    }

    /// A new screen comes up out of the background instead of cutting in.
    fn fade_in(&mut self, ctx: &egui::Context, animations: bool) {
        let now = ctx.input(|input| input.time);
        if self.state.shown_screen != Some(self.state.screen) {
            let first_screen = self.state.shown_screen.is_none();
            self.state.shown_screen = Some(self.state.screen);
            self.state.shown_since = if first_screen {
                now - SCREEN_FADE_SECONDS
            } else {
                now
            };
        }
        let elapsed = (now - self.state.shown_since).max(0.0);
        if !animations || elapsed >= SCREEN_FADE_SECONDS {
            return;
        }
        let veil =
            RedesignTokens::BG_ROOT().gamma_multiply(1.0 - (elapsed / SCREEN_FADE_SECONDS) as f32);
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("screen_fade"),
        ))
        .rect_filled(ctx.available_rect(), egui::CornerRadius::ZERO, veil);
        ctx.request_repaint();
    }

    /// Carry out what was asked for on a screen that shows games.
    fn apply_library_action(&mut self, app: &mut MameApp, action: LibraryAction) {
        if action.open_pictures_settings {
            self.go_to_settings(SettingsSection::Media);
        }
        if action.open_software_lists {
            self.state.screen = RedesignScreen::SoftwareLists;
        }
        if let Some(index) = action.open_detail {
            app.selected_game = Some(index);
            self.state.open_detail(index);
        }
        if let Some(name) = action.toggle_favorite {
            app.toggle_favorite(&name);
            self.state.mark_sidebar_stats_dirty();
        }
        if let Some(add) = action.favorite_selection {
            self.apply_favorite_selection(app, add);
        }
        if let Some(index) = action.play {
            app.launch_game_at_index(index);
        }
        if let Some((index, tab)) = action.open_properties {
            app.open_game_properties_at(index, tab);
        }
        if let Some(index) = action.verify {
            self.verify_game_at(app, index);
        }
        if let Some(index) = action.make_video {
            app.make_videos(&[index]);
        }
        if action.make_selection_videos {
            let mut chosen: Vec<usize> = self.state.selected_games.iter().copied().collect();
            chosen.sort_unstable();
            app.make_videos(&chosen);
        }
    }

    fn apply_favorite_selection(&mut self, app: &mut MameApp, add: bool) {
        let names: Vec<String> = self
            .state
            .selected_games
            .iter()
            .filter_map(|index| app.games.get(*index).map(|game| game.name.clone()))
            .collect();
        app.set_favorites_for(&names, add);
        app.log_activity(
            tr!("Favorites"),
            trf!(
                "{} {} games",
                if add { "Added" } else { "Removed" },
                names.len()
            ),
            true,
        );
        self.state.selected_games.clear();
        self.state.selection_anchor = None;
        self.state.mark_sidebar_stats_dirty();
    }

    fn process_shortcuts(&mut self, ctx: &egui::Context, app: &mut MameApp) {
        // While an input-binding field is waiting for a key, that key belongs
        // to the binding editor, not to library shortcuts.
        if crate::ui::components::keyboard_editor::keyboard_capture_active(ctx)
            && (self.state.screen == RedesignScreen::Settings
                || app.dialog_manager.is_any_dialog_open())
        {
            return;
        }
        let mut repaint_needed = false;
        let text_focused = ctx.memory(|memory| memory.focused().is_some());
        // A dialog, popup or the setup window owns the keys while it is open.
        let modal = self.state.setup_open
            || self.state.shortcuts_open
            || self.state.filter_dialog.is_some()
            || self.state.detail_zoom.is_some()
            || app.dialog_manager.is_any_dialog_open()
            || egui::Popup::is_any_open(ctx);
        let (mut play_detail, mut open_shortcuts, mut arcade_mode) = (false, false, false);
        let (mut escape_arcade, mut search_library) = (false, false);
        // Never call back into the context while `input` holds its lock;
        // doing so deadlocks the UI thread. Collect the need to repaint here
        // and request it after the closure returns.
        ctx.input(|input| {
            if input.modifiers.command_only() && input.key_pressed(egui::Key::F) {
                // With the box in the top bar it works from any screen.
                if self.state.screen == RedesignScreen::Cabinet {
                    search_library = true;
                } else if !self.state.search_in_topbar {
                    self.state.screen = RedesignScreen::Library;
                }
                self.state.request_search_focus();
                repaint_needed = true;
            }
            if !text_focused
                && !input.modifiers.any()
                && input.key_pressed(egui::Key::Slash)
                && matches!(
                    self.state.screen,
                    RedesignScreen::Library | RedesignScreen::Home
                )
            {
                // Home has no search box of its own when the top bar is too
                // narrow, so open the library where the field is drawn.
                if !self.state.search_in_topbar && self.state.screen == RedesignScreen::Home {
                    self.state.screen = RedesignScreen::Library;
                }
                self.state.request_search_focus();
                repaint_needed = true;
            }
            if !modal
                && !text_focused
                && !input.modifiers.any()
                && input.key_pressed(egui::Key::Space)
            {
                match self.state.screen {
                    RedesignScreen::Detail => {
                        if let Some(index) = self.state.detail_game_index
                            && let Some(name) = app.games.get(index).map(|game| game.name.clone())
                        {
                            app.toggle_favorite(&name);
                            self.state.mark_sidebar_stats_dirty();
                            repaint_needed = true;
                        }
                    }
                    RedesignScreen::Library if self.state.selected_games.len() <= 1 => {
                        let target = self
                            .state
                            .selected_games
                            .iter()
                            .next()
                            .copied()
                            .or(self.state.cursor)
                            .filter(|&index| {
                                cursor_position(&self.state.table_rows, Some(index)).is_some()
                            });
                        if let Some(index) = target
                            && let Some(name) = app.games.get(index).map(|game| game.name.clone())
                        {
                            app.toggle_favorite(&name);
                            self.state.mark_sidebar_stats_dirty();
                            repaint_needed = true;
                        }
                    }
                    _ => {}
                }
            }
            if !modal && !text_focused && self.state.screen == RedesignScreen::Detail {
                for (key, step) in [(egui::Key::ArrowLeft, -1), (egui::Key::ArrowRight, 1)] {
                    if input.key_pressed(key) && !input.modifiers.any() {
                        self.state.step_detail(step);
                        repaint_needed = true;
                    }
                }
                play_detail = input.key_pressed(egui::Key::Enter) && !input.modifiers.any();
            }
            // Arcade mode has its own list of keys and could not show this one.
            open_shortcuts = !modal
                && self.state.screen != RedesignScreen::Cabinet
                && input.key_pressed(egui::Key::F1);
            arcade_mode = !modal && input.key_pressed(egui::Key::F11);
            if !modal && input.key_pressed(egui::Key::Escape) {
                if self.state.screen == RedesignScreen::Detail {
                    self.state.back_to_library();
                    repaint_needed = true;
                } else if self.state.screen == RedesignScreen::Cabinet {
                    // Held down it would open and close the menu in turns.
                    if !views::cabinet::held(input, egui::Key::Escape) {
                        escape_arcade = self.state.cabinet.escape(input.time);
                    }
                    repaint_needed = true;
                } else if self.state.screen == RedesignScreen::SoftwareLists {
                    self.state.screen = RedesignScreen::Library;
                    repaint_needed = true;
                } else if self.state.screen == RedesignScreen::Library
                    && !self.state.search_text_buf.is_empty()
                {
                    self.state.search_text_buf.clear();
                    app.config.filter_settings.search_text.clear();
                    app.game_index_manager.mark_cache_dirty();
                    self.state.search_debounce_deadline = None;
                    self.state.mark_table_dirty();
                    app.save_config();
                    repaint_needed = true;
                }
            }
        });
        if search_library {
            self.state.cabinet.from_settings = false;
            self.leave_arcade(ctx, app, ExitChoice::Library);
        }
        if open_shortcuts {
            self.state.shortcuts_open = true;
            repaint_needed = true;
        }
        if (arcade_mode || escape_arcade) && app.running_games == 0 {
            if self.state.screen == RedesignScreen::Cabinet {
                let escape = escape_arcade && self.state.cabinet.has_games();
                match leaving(app.config.preferences.arcade.exit, escape) {
                    ArcadeExit::Library => self.leave_arcade(ctx, app, ExitChoice::Library),
                    ArcadeExit::Quit => self.leave_arcade(ctx, app, ExitChoice::Quit),
                    ArcadeExit::Menu => {
                        let menu = ExitMenu::new(power::can_shut_down());
                        self.state.cabinet.exit_menu = Some(menu);
                    }
                }
            } else {
                views::cabinet::enter(ctx, app, &mut self.state);
            }
            repaint_needed = true;
        }
        if play_detail && let Some(index) = self.state.detail_game_index {
            app.launch_game_at_index(index);
        }
        if self.state.screen == RedesignScreen::Home && !modal && !text_focused {
            let mut action = LibraryAction::default();
            repaint_needed |= views::home::keys(ctx, &mut self.state.home, &mut action);
            self.apply_library_action(app, action);
        }
        if self.state.screen == RedesignScreen::Library && !modal {
            repaint_needed |= self.handle_table_keys(ctx, app, text_focused);
        }
        if repaint_needed {
            ctx.request_repaint();
        }
    }

    /// Arrows, paging, Enter and `I` over the game table. Up, down and paging
    /// also work while typing in the search box.
    fn handle_table_keys(
        &mut self,
        ctx: &egui::Context,
        app: &mut MameApp,
        text_focused: bool,
    ) -> bool {
        let search_focused = self.state.search_had_focus;
        if text_focused && !search_focused {
            return false;
        }
        let typing = text_focused || search_focused;
        let grid = app.config.preferences.modern_grid;
        let columns = if grid {
            self.state.grid_columns.max(1) as isize
        } else {
            1
        };
        let page = if grid { columns * 3 } else { TABLE_PAGE_ROWS };
        let (step, fold, submit, details) = read_table_keys(ctx, grid, columns, page, typing);

        let mut changed = false;
        if let Some(step) = step {
            self.state.cursor = moved_cursor(&self.state.table_rows, self.state.cursor, step);
            self.state.selected_games.clear();
            self.state.scroll_to_cursor = true;
            changed = true;
        }
        if let Some(expand) = fold {
            fold_cursor(app, &mut self.state, expand);
            changed = true;
        }
        if submit || details {
            // Only a game that is listed now can be acted on. With the preview
            // open that is the one it shows.
            let listed =
                |index: usize| cursor_position(&self.state.table_rows, Some(index)).is_some();
            let selected = (!self.state.preview_visible)
                .then(|| {
                    self.state
                        .selected_games
                        .iter()
                        .copied()
                        .filter(|&index| listed(index))
                        .min()
                })
                .flatten();
            let target = selected
                .or(self.state.cursor.filter(|&index| listed(index)))
                .or_else(|| moved_cursor(&self.state.table_rows, None, CursorMove::First));
            if let Some(index) = target {
                if details {
                    self.state.open_detail(index);
                } else if typing {
                    // Enter that submits a search must not open or start a game.
                    self.state.cursor = Some(index);
                } else if !self.state.preview_visible {
                    self.state.open_detail(index);
                } else {
                    app.launch_game_at_index(index);
                }
                changed = true;
            }
        }
        changed
    }
}

fn read_table_keys(
    ctx: &egui::Context,
    grid: bool,
    columns: isize,
    page: isize,
    typing: bool,
) -> (Option<CursorMove>, Option<bool>, bool, bool) {
    use egui::Key;
    ctx.input(|input| {
        if input.modifiers.any() {
            return (None, None, false, false);
        }
        let mut step = [
            (Key::ArrowUp, CursorMove::By(-columns)),
            (Key::ArrowDown, CursorMove::By(columns)),
            (Key::PageUp, CursorMove::By(-page)),
            (Key::PageDown, CursorMove::By(page)),
        ]
        .into_iter()
        .find_map(|(key, movement)| input.key_pressed(key).then_some(movement));
        let mut fold = None;
        if !typing {
            if input.key_pressed(Key::Home) {
                step = Some(CursorMove::First);
            }
            if input.key_pressed(Key::End) {
                step = Some(CursorMove::Last);
            }
            for (key, open) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
                if !input.key_pressed(key) {
                    continue;
                }
                if grid {
                    step = Some(CursorMove::By(if open { 1 } else { -1 }));
                } else {
                    fold = Some(open);
                }
            }
        }
        // A held key must not start one MAME per repeat.
        let submit = input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        });
        let details = !typing && input.key_pressed(Key::I);
        (step, fold, submit, details)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RomStatus;
    use crate::testing::game;
    use eframe::egui::Key;

    struct Window {
        ctx: egui::Context,
        app: MameApp,
        shell: RedesignShell,
        time: f64,
    }

    impl Window {
        /// Shows the library with two games.
        fn open(exit: ArcadeExit) -> Self {
            let mut app = MameApp::for_tests(Default::default());
            app.games = vec![game("1942", "1942", "", ""), game("astro", "Astro", "", "")];
            for game in &mut app.games {
                game.status = RomStatus::Available;
            }
            app.loading_stage = LoadingStage::Complete;
            app.config.preferences.arcade.exit = exit;
            app.config.preferences.modern_start_home = false;
            // Without it Enter opens a page, which can be seen here.
            app.config.preferences.modern_show_preview = false;
            app.config.preferences.modern_animations = false;
            let ctx = egui::Context::default();
            RedesignTokens::install_fonts(&ctx);
            let mut shell = RedesignShell::default();
            shell.state.setup_open = false;
            let mut window = Self {
                ctx,
                app,
                shell,
                time: 10.0,
            };
            for _ in 0..3 {
                window.pass(Vec::new());
            }
            assert_eq!(window.shell.state.table_rows.len(), 2);
            window
        }

        fn pass(&mut self, events: Vec<egui::Event>) {
            self.time += 0.1;
            let modifiers = events.iter().find_map(|event| match event {
                egui::Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            let size = egui::vec2(1600.0, 900.0);
            let input = egui::RawInput {
                time: Some(self.time),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                modifiers: modifiers.unwrap_or_default(),
                events,
                ..Default::default()
            };
            let (shell, app) = (&mut self.shell, &mut self.app);
            let _ = self.ctx.run(input, |ctx| shell.show(ctx, app));
        }

        fn press_with(&mut self, key: Key, modifiers: egui::Modifiers) {
            for pressed in [true, false] {
                self.pass(vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }]);
            }
        }

        fn press(&mut self, key: Key) {
            self.press_with(key, egui::Modifiers::NONE);
        }

        fn screen(&self) -> RedesignScreen {
            self.shell.state.screen
        }
    }

    #[test]
    fn the_menu_goes_to_the_library_and_opens_no_game() {
        let mut window = Window::open(ArcadeExit::Menu);
        window.press(Key::F11);
        assert!(window.screen() == RedesignScreen::Cabinet);
        window.press(Key::Escape);
        assert!(window.shell.state.cabinet.exit_menu.is_some());
        // From the last choice round to the first.
        window.press(Key::ArrowDown);
        window.press(Key::Enter);
        assert!(window.screen() == RedesignScreen::Library);
        assert_eq!(window.app.running_games, 0);
    }

    #[test]
    fn f11_goes_to_the_library_even_if_escape_closes_the_program() {
        let mut window = Window::open(ArcadeExit::Quit);
        window.press(Key::F11);
        // There is no list of keys in arcade mode that could hold the others up.
        window.press(Key::F1);
        window.press(Key::F11);
        assert!(window.screen() == RedesignScreen::Library);
    }

    #[test]
    fn arcade_mode_goes_back_to_the_settings_only_when_opened_there() {
        let mut window = Window::open(ArcadeExit::Library);
        let open_from_settings = |window: &mut Window| {
            views::cabinet::enter(&window.ctx, &window.app, &mut window.shell.state);
            window.shell.state.cabinet.from_settings = true;
        };
        open_from_settings(&mut window);
        window.press(Key::F11);
        assert!(window.screen() == RedesignScreen::Settings);

        open_from_settings(&mut window);
        window.press_with(Key::F, egui::Modifiers::COMMAND);
        assert!(window.screen() == RedesignScreen::Library);
        window.press(Key::F11);
        window.press(Key::Escape);
        assert!(window.screen() == RedesignScreen::Library);
    }

    /// The menu names the library, wherever arcade mode was opened.
    #[test]
    fn the_menu_keeps_its_word_after_the_settings() {
        let mut window = Window::open(ArcadeExit::Menu);
        views::cabinet::enter(&window.ctx, &window.app, &mut window.shell.state);
        window.shell.state.cabinet.from_settings = true;
        window.press(Key::Escape);
        window.press(Key::ArrowDown);
        window.press(Key::Enter);
        assert!(window.screen() == RedesignScreen::Library);
    }
}
