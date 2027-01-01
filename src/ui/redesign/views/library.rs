use crate::{tr, trf};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use super::super::fonts;
use super::super::state::{
    RedesignCollection, RedesignScreen, RedesignState, SidebarStats, TitleCount, YearDecade,
};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{
    checkbox_row, collapsible_header, download_status, format_count, section_header, text_link,
};
use super::library_table::parents_in_collection;
use crate::app::MameApp;
use crate::mame::download_queue::DownloadState;
use crate::mame::support_files::SupportFileKind;
use crate::models::{
    FilterSettings, Game, GameQuery, LoadingStage, SortColumn, SortDirection, TileArt,
};
use crate::ui::components::game_properties::PropertiesTab;
use eframe::egui;

/// What the search box covers, shown while it is empty.
pub const SEARCH_HINT: &str = "Search games, makers, years…";
/// What can be typed in the search box.
const SEARCH_HELP: &[(&str, &str)] = &[
    ("capcom 1992", "games with all these words"),
    ("c:shooter", "only this category"),
    ("-c:chess", "without this category"),
    ("-chesspro", "without the game of this name"),
    ("-*chess*", "without all names that contain it"),
    ("-c:\"board game\"", "quotes keep words together"),
];

#[derive(Default)]
pub struct LibraryAction {
    /// Show where game pictures come from.
    pub open_pictures_settings: bool,
    pub open_software_lists: bool,
    pub open_detail: Option<usize>,
    pub toggle_favorite: Option<String>,
    pub filters_changed: bool,
    /// Set by the empty state to offer a one-click way back to the full library.
    pub clear_filters: bool,
    /// Double click or context-menu Play for this game.
    pub play: Option<usize>,
    /// Context-menu options editor for this game, opened on the requested tab.
    pub open_properties: Option<(usize, PropertiesTab)>,
    /// Context-menu verification of just this game.
    pub verify: Option<usize>,
    /// Bulk-add (true) or bulk-remove (false) favorites for selected games.
    pub favorite_selection: Option<bool>,
    /// Record the demo of this game.
    pub make_video: Option<usize>,
    /// Record the demos of the selected games.
    pub make_selection_videos: bool,
    /// Chosen in the menu of arcade mode.
    pub exit: Option<super::cabinet_exit::ExitChoice>,
}

pub fn show(ctx: &egui::Context, app: &mut MameApp, state: &mut RedesignState) -> LibraryAction {
    let mut action = LibraryAction::default();
    let romless_before = app.config.filter_settings.hide_romless_systems;

    restore_saved_collection(app, state);
    reject_empty_default_collection(app, state);
    notice_romless_toggle_change(app, state);
    state.ensure_search_buf(&app.config.filter_settings.search_text);
    if search_needs_sync(
        &state.search_text_buf,
        &app.config.filter_settings.search_text,
        state.search_debounce_deadline,
    ) {
        // The query was typed while another screen showed the quick results.
        state.search_debounce_deadline = Some(0.0);
    }
    flush_search_debounce(ctx, app, state, &mut action);

    let viewport = ctx.available_rect();
    let compact = viewport.width() < COMPACT_LAYOUT_WIDTH;
    if !compact || state.narrow_sidebar_open {
        let sidebar_width = if compact {
            (viewport.width() * 0.42).clamp(200.0, RedesignTokens::SIDEBAR_WIDTH)
        } else {
            RedesignTokens::SIDEBAR_WIDTH
        };
        egui::SidePanel::left("redesign_sidebar")
            .exact_width(sidebar_width)
            .frame(
                egui::Frame::new()
                    .fill(RedesignTokens::BG_PANEL())
                    .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()))
                    .inner_margin(0.0),
            )
            .show(ctx, |ui| {
                render_sidebar(ui, app, state, &mut action);
            });
    }

    if app.config.filter_settings.hide_romless_systems != romless_before {
        action.filters_changed = true;
        state.note_romless_toggle(app.config.filter_settings.hide_romless_systems);
        app.game_index_manager.mark_cache_dirty();
        state.mark_table_dirty();
        state.mark_sidebar_stats_dirty();
        app.save_config();
        ctx.request_repaint();
    }

    synchronize_filter_settings(app, state, &mut action);

    if action.filters_changed || app.game_index_manager.is_cache_dirty() {
        app.update_filtered_games_cache();
        state.mark_table_dirty();
    }

    // Rebuild before the toolbar draws so the result count matches the table.
    if state.table_rows_dirty {
        super::library_table::rebuild_table_rows(app, state);
    }

    state.preview_visible = app.config.preferences.modern_show_preview
        && ctx.screen_rect().width() >= super::preview::MIN_WINDOW_WIDTH;
    super::preview::show(ctx, app, state, &mut action);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_ROOT())
                .inner_margin(0.0),
        )
        .show(ctx, |ui| {
            draw_library_toolbar(ui, app, state, &mut action, compact);
            if app.config.preferences.modern_grid {
                super::library_grid::show(ui, app, state, &mut action);
            } else {
                super::library_table::show_game_table(ui, app, state, &mut action);
            }
        });

    process_pending_open(ctx, state, &mut action);
    super::saved_filters::show_dialog(ctx, app, state);

    if action.clear_filters {
        clear_all_library_filters(app, state);
        action.filters_changed = true;
        app.update_filtered_games_cache();
        state.mark_table_dirty();
        ctx.request_repaint();
    }

    action
}

fn restore_saved_collection(app: &MameApp, state: &mut RedesignState) {
    if state.collection_restored {
        return;
    }
    state.collection_restored = true;
    state.collection = RedesignCollection::from_key(&app.config.preferences.modern_collection);
    state.mark_table_dirty();
}

/// "Available" is the default view, but it must not greet someone whose
/// ROMs were not found with an empty list.
fn reject_empty_default_collection(app: &MameApp, state: &mut RedesignState) {
    if state.collection_checked || app.games.is_empty() {
        return;
    }
    state.collection_checked = true;
    let collection = state.collection;
    let filters = &app.config.filter_settings;
    let preferences = &app.config.preferences;
    if collection == RedesignCollection::Available
        && !app.games.iter().any(|game| {
            collection.matches_status(game.status)
                && filters.rom_requirement_matches(game.requires_roms)
                && preferences.shows_kind(game)
                && preferences.shows_driver(game)
        })
    {
        state.collection = RedesignCollection::AllGames;
        state.mark_table_dirty();
    }
}

/// The option can change in the other shell while this view is inactive.
fn notice_romless_toggle_change(app: &mut MameApp, state: &mut RedesignState) {
    if state.note_romless_toggle(app.config.filter_settings.hide_romless_systems) {
        app.game_index_manager.mark_cache_dirty();
    }
}

/// A single click waits for the double-click window; if no second click
/// arrives (and the pointer did not move away) it opens the game page.
pub fn process_pending_open(
    ctx: &egui::Context,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    const MOVE_CANCEL_DISTANCE: f32 = 24.0;

    let Some(pending) = state.pending_open else {
        return;
    };
    let (now, pointer) = ctx.input(|input| (input.time, input.pointer.latest_pos()));
    if pointer.is_some_and(|pos| pos.distance(pending.click_pos) > MOVE_CANCEL_DISTANCE) {
        state.pending_open = None;
        return;
    }
    if now >= pending.deadline {
        state.pending_open = None;
        action.open_detail = Some(pending.game_index);
    } else {
        ctx.request_repaint_after(Duration::from_secs_f64((pending.deadline - now).max(0.0)));
    }
}

const TOOLBAR_HEIGHT: f32 = 34.0;
const COMPACT_LAYOUT_WIDTH: f32 = 720.0;
const SHORT_LIST_LIMIT: usize = 10;

/// What is listed and how it is shown, in one slim bar above the games.
fn draw_library_toolbar(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    compact: bool,
) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            // One height for everything in the bar.
            ui.spacing_mut().interact_size.y = TOOLBAR_HEIGHT;
            ui.spacing_mut().button_padding = egui::vec2(12.0, 0.0);
            if !state.search_in_topbar {
                ui.horizontal(|ui| {
                    if compact {
                        draw_filters_toggle(ui, state);
                    }
                    show_search_field(ui, state, ui.available_width().max(120.0));
                });
                ui.add_space(7.0);
            }
            ui.horizontal(|ui| {
                ui.set_min_height(TOOLBAR_HEIGHT);
                if compact && state.search_in_topbar {
                    draw_filters_toggle(ui, state);
                }
                if ui.available_width() > 560.0 {
                    let title = state
                        .selected_genre
                        .as_deref()
                        .unwrap_or_else(|| state.collection.label());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(title)
                                .font(fonts::bold(18.0))
                                .color(RedesignTokens::TEXT_BRIGHT()),
                        )
                        .selectable(false),
                    );
                    ui.add_space(4.0);
                }
                draw_result_count(ui, app, state);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    draw_refresh_button(ui, app);
                    draw_view_menu(ui, app, state);
                    draw_sort_control(ui, app, state);
                    draw_random_button(ui, state);
                    draw_view_switch(ui, app, state);
                });
            });
            draw_active_filter_chips(ui, app, state, action);
            draw_bulk_selection_bar(ui, state, action);
        });
}

fn toolbar_label(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .font(fonts::semibold(12.5))
        .color(RedesignTokens::TEXT_PRIMARY())
}

/// Pictures or list, side by side as one control.
fn draw_view_switch(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) {
    let grid = app.config.preferences.modern_grid;
    let mut chosen = grid;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Right to left, so the last one ends up on the left.
        for (value, label, hint, left) in [
            (false, "☰", tr!("List with all the details"), false),
            (true, "▦", tr!("Pictures"), true),
        ] {
            let selected = grid == value;
            let radius = RedesignTokens::RADIUS_MD;
            let button =
                egui::Button::new(egui::RichText::new(label).font(fonts::regular(16.0)).color(
                    if selected {
                        RedesignTokens::ACCENT_TEXT()
                    } else {
                        RedesignTokens::TEXT_SECONDARY()
                    },
                ))
                .fill(if selected {
                    RedesignTokens::ACCENT()
                } else {
                    RedesignTokens::BG_SURFACE()
                })
                .stroke(egui::Stroke::NONE)
                .corner_radius(egui::CornerRadius {
                    nw: if left { radius } else { 0 },
                    sw: if left { radius } else { 0 },
                    ne: if left { 0 } else { radius },
                    se: if left { 0 } else { radius },
                })
                .min_size(egui::vec2(38.0, TOOLBAR_HEIGHT));
            if ui.add(button).on_hover_text(hint).clicked() {
                chosen = value;
            }
        }
    });
    if chosen != grid {
        app.config.preferences.modern_grid = chosen;
        state.scroll_to_cursor = true;
        app.save_config();
    }
}

fn draw_random_button(ui: &mut egui::Ui, state: &mut RedesignState) {
    if ui
        .add_enabled(
            !state.table_rows.is_empty(),
            egui::Button::new(egui::RichText::new("🔀").font(fonts::regular(16.0)))
                .min_size(egui::vec2(38.0, TOOLBAR_HEIGHT)),
        )
        .on_hover_text(tr!("Pick a game at random from this list"))
        .clicked()
    {
        let pick = super::home::random_below(state.table_rows.len());
        state.cursor = state
            .table_rows
            .get(pick)
            .map(super::library_table::row_index);
        state.selected_games.clear();
        state.scroll_to_cursor = true;
    }
}

fn draw_filters_toggle(ui: &mut egui::Ui, state: &mut RedesignState) {
    let label = if state.narrow_sidebar_open {
        tr!("× Filters")
    } else {
        tr!("☰ Filters")
    };
    if ui
        .add_sized(
            [92.0, TOOLBAR_HEIGHT],
            egui::Button::new(
                egui::RichText::new(label)
                    .font(fonts::semibold(12.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            )
            .selected(state.narrow_sidebar_open),
        )
        .clicked()
    {
        state.narrow_sidebar_open = !state.narrow_sidebar_open;
    }
}

pub fn show_search_field(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    width: f32,
) -> egui::Response {
    ui.scope(|ui| {
        ui.visuals_mut().extreme_bg_color = RedesignTokens::input_background();
        ui.visuals_mut().widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG());
        let search = ui.add_sized(
            [width.max(100.0), TOOLBAR_HEIGHT],
            egui::TextEdit::singleline(&mut state.search_text_buf)
                .hint_text(
                    egui::RichText::new(crate::i18n::t(SEARCH_HINT))
                        .color(RedesignTokens::TEXT_MUTED()),
                )
                .font(egui::FontSelection::FontId(fonts::regular(13.5)))
                .vertical_align(egui::Align::Center)
                .margin(egui::Margin {
                    left: 34,
                    right: 10,
                    top: 0,
                    bottom: 0,
                }),
        );
        ui.painter().text(
            egui::pos2(search.rect.left() + 18.0, search.rect.center().y),
            egui::Align2::CENTER_CENTER,
            "🔍",
            fonts::regular(14.0),
            RedesignTokens::TEXT_MUTED(),
        );
        focus_search_if_requested(&search, state);
        state.search_had_focus = search.has_focus() || search.lost_focus();
        if search.changed() && state.screen == RedesignScreen::Library {
            state.search_debounce_deadline = Some(ui.input(|i| i.time) + 0.25);
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        search.on_hover_ui(|ui| {
            ui.set_max_width(420.0);
            ui.label(
                egui::RichText::new(tr!("Search or filter (Ctrl+F)")).font(fonts::semibold(13.0)),
            );
            for (typed, meaning) in SEARCH_HELP {
                ui.horizontal(|ui| {
                    ui.monospace(*typed);
                    ui.label(crate::i18n::t(meaning));
                });
            }
        })
    })
    .inner
}

/// Says how many sets are behind the listed games, when there are more.
fn versions_hint(count: TitleCount) -> Option<String> {
    (count.versions > count.titles).then(|| {
        trf!(
            "{} games, {} counting their other versions (clones)",
            format_count(count.titles),
            format_count(count.versions)
        )
    })
}

fn draw_result_count(ui: &mut egui::Ui, app: &MameApp, state: &RedesignState) {
    let mut hint = None;
    let text = match app.loading_stage {
        LoadingStage::LoadingMame => tr!("Loading MAME…").to_string(),
        LoadingStage::ScanningRoms => tr!("Scanning ROMs…").to_string(),
        LoadingStage::Error => tr!("Load failed").to_string(),
        LoadingStage::Idle | LoadingStage::Complete => {
            let count = state.listed;
            hint = versions_hint(count);
            if count.titles == 1 {
                tr!("1 game").to_string()
            } else {
                trf!("{} games", format_count(count.titles))
            }
        }
    };
    let label = ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(12.0))
            .color(RedesignTokens::TEXT_MUTED()),
    );
    if let Some(hint) = hint {
        label.on_hover_text(hint);
    }
}

fn draw_refresh_button(ui: &mut egui::Ui, app: &mut MameApp) {
    let busy = matches!(
        app.loading_stage,
        LoadingStage::LoadingMame | LoadingStage::ScanningRoms
    );
    let hint = if app.loaded_from_cache {
        tr!("Scan the ROM folders again. This list comes from the saved scan.")
    } else {
        tr!("Scan the ROM folders again")
    };
    let button = egui::Button::new(egui::RichText::new("↻").font(fonts::semibold(17.0)))
        .min_size(egui::vec2(38.0, TOOLBAR_HEIGHT));
    if ui.add_enabled(!busy, button).on_hover_text(hint).clicked() {
        app.on_refresh_clicked();
    }
}

fn draw_sort_control(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) {
    let previous_column = app.config.sort_column;
    let previous_direction = app.config.sort_direction;
    let arrow = match app.config.sort_direction {
        SortDirection::Ascending => "↑",
        SortDirection::Descending => "↓",
    };
    let latest_first = super::library_table::shows_latest_first(state);
    let selected = if latest_first {
        tr!("Last played ↓").to_string()
    } else {
        format!("{} {}", sort_column_label(app.config.sort_column), arrow)
    };
    let mut touched = false;
    ui.menu_button(toolbar_label(&selected), |ui| {
        ui.set_min_width(170.0);
        ui.spacing_mut().interact_size.y = 28.0;
        ui.add_space(4.0);
        if state.collection == RedesignCollection::Played
            && ui
                .selectable_label(latest_first, tr!("Last played"))
                .clicked()
        {
            state.latest_first = true;
            state.mark_table_dirty();
        }
        for column in [
            SortColumn::Name,
            SortColumn::Year,
            SortColumn::Manufacturer,
            SortColumn::Status,
        ] {
            touched |= ui
                .selectable_value(
                    &mut app.config.sort_column,
                    column,
                    sort_column_label(column),
                )
                .clicked();
        }
        ui.separator();
        touched |= ui
            .selectable_value(
                &mut app.config.sort_direction,
                SortDirection::Ascending,
                tr!("Ascending"),
            )
            .clicked();
        touched |= ui
            .selectable_value(
                &mut app.config.sort_direction,
                SortDirection::Descending,
                tr!("Descending"),
            )
            .clicked();
    })
    .response
    .on_hover_text(tr!("Sort order"));

    if touched && state.latest_first {
        state.latest_first = false;
        state.mark_table_dirty();
    }
    if app.config.sort_column != previous_column || app.config.sort_direction != previous_direction
    {
        state.mark_table_dirty();
        app.save_config();
    }
}

fn sort_column_label(column: SortColumn) -> &'static str {
    match column {
        SortColumn::Name => tr!("Title"),
        SortColumn::Year => tr!("Year"),
        SortColumn::Manufacturer => tr!("Maker"),
        SortColumn::Status => tr!("Status"),
        SortColumn::Category => tr!("Category"),
    }
}

/// Everything about how the games are drawn.
fn draw_view_menu(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) {
    let mut changed = false;
    let mut columns_changed = false;
    let config = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let button = egui::containers::menu::MenuButton::from_button(egui::Button::new(toolbar_label(
        tr!("View"),
    )))
    .config(config);
    button.ui(ui, |ui| {
        let preferences = &mut app.config.preferences;
        ui.set_min_width(210.0);
        ui.spacing_mut().interact_size.y = 26.0;
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            if preferences.modern_grid {
                section_header(ui, tr!("Picture"));
                for (art, label) in [
                    (TileArt::Screen, tr!("Game screen")),
                    (TileArt::Title, tr!("Title screen")),
                    (TileArt::Flyer, tr!("Flyer")),
                ] {
                    changed |= ui
                        .radio_value(&mut preferences.modern_tile_art, art, label)
                        .changed();
                }
                ui.add_space(6.0);
                section_header(ui, tr!("Size"));
                let slider = ui.add(
                    egui::Slider::new(
                        &mut preferences.modern_tile_width,
                        super::library_grid::TILE_WIDTHS,
                    )
                    .show_value(false),
                );
                state.scroll_to_cursor |= slider.changed();
                changed |= slider.drag_stopped() || (slider.changed() && !slider.dragged());
            } else {
                section_header(ui, tr!("Columns"));
                columns_changed |= ui
                    .checkbox(&mut preferences.modern_show_maker, tr!("Maker"))
                    .changed();
                columns_changed |= ui
                    .checkbox(&mut preferences.modern_show_year, tr!("Year"))
                    .changed();
                columns_changed |= ui
                    .checkbox(&mut preferences.modern_show_set, tr!("Set name"))
                    .changed();
            }
            ui.add_space(6.0);
            ui.separator();
            changed |= ui
                .checkbox(&mut preferences.modern_show_preview, tr!("Side panel"))
                .on_hover_text(tr!(
                    "Pictures and Play beside the games, when the window is wide enough"
                ))
                .changed();
        });
    });
    if columns_changed {
        state.mark_table_dirty();
    }
    if changed || columns_changed {
        app.save_config();
    }
}

enum ChipKind {
    Search,
    Collection,
    Genre,
    HiddenGenres,
    Maker,
    Year,
    Chd,
    Working,
    GamesOnly,
    NoGambling,
    NoPocket,
    NoMature,
    ShowingRomless,
}

fn draw_active_filter_chips(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let mut chips: Vec<(String, ChipKind)> = Vec::with_capacity(10);
    if !state.search_text_buf.trim().is_empty() {
        chips.push((
            trf!("Search: {}", state.search_text_buf.trim()),
            ChipKind::Search,
        ));
    }
    if !matches!(
        state.collection,
        RedesignCollection::AllGames | RedesignCollection::Available
    ) {
        chips.push((state.collection.label().to_string(), ChipKind::Collection));
    }
    if let Some(genre) = &state.selected_genre {
        chips.push((genre.clone(), ChipKind::Genre));
    } else if !app.config.preferences.hidden_genres.is_empty() {
        let hidden = app.config.preferences.hidden_genres.len();
        chips.push((trf!("Genres hidden: {}", hidden), ChipKind::HiddenGenres));
    }
    if let Some(maker) = &state.selected_manufacturer {
        chips.push((maker.clone(), ChipKind::Maker));
    }
    if let Some(decade) = state.year_decade {
        chips.push((decade.label(), ChipKind::Year));
    }
    if state.chd_only {
        chips.push((tr!("CHD games only").to_string(), ChipKind::Chd));
    }
    if app.config.preferences.modern_working_only {
        chips.push((tr!("Working games only").to_string(), ChipKind::Working));
    }
    if !state.collection.is_personal() {
        // Without genres "Games only" leaves nothing out: nothing to undo.
        if app.config.preferences.modern_games_only && app.config.catver_ini_path.is_some() {
            chips.push((tr!("Games only").to_string(), ChipKind::GamesOnly));
        }
        if app.config.preferences.modern_hide_gambling {
            chips.push((tr!("No slot machines").to_string(), ChipKind::NoGambling));
        }
        if app.config.preferences.modern_hide_pocket && app.config.catver_ini_path.is_some() {
            chips.push((tr!("No pocket games").to_string(), ChipKind::NoPocket));
        }
        if app.config.preferences.modern_hide_mature && app.config.catver_ini_path.is_some() {
            chips.push((tr!("No adult games").to_string(), ChipKind::NoMature));
        }
    }
    if !app.config.filter_settings.hide_romless_systems {
        chips.push((
            tr!("Including ROM-free systems").to_string(),
            ChipKind::ShowingRomless,
        ));
    }
    if chips.is_empty() {
        return;
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        ui.spacing_mut().interact_size.y = 26.0;
        for (mut label, kind) in chips {
            label.push_str("  ×");
            let response = ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(label)
                            .font(fonts::regular(11.5))
                            .color(RedesignTokens::TEXT_PRIMARY()),
                    )
                    .fill(RedesignTokens::BG_SURFACE())
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(0.0, 26.0))
                    .corner_radius(egui::CornerRadius::same(13)),
                )
                .on_hover_text(tr!("Remove this filter"));
            if response.clicked() {
                match kind {
                    ChipKind::Search => {
                        state.search_text_buf.clear();
                        app.config.filter_settings.search_text.clear();
                        state.search_debounce_deadline = None;
                        app.game_index_manager.mark_cache_dirty();
                    }
                    ChipKind::Collection => {
                        state.collection = RedesignCollection::AllGames;
                        apply_collection(&mut app.config.filter_settings, state.collection);
                        app.config.preferences.modern_collection =
                            state.collection.key().to_string();
                        app.game_index_manager.mark_cache_dirty();
                    }
                    ChipKind::Genre => state.selected_genre = None,
                    ChipKind::HiddenGenres => app.config.preferences.hidden_genres.clear(),
                    ChipKind::Maker => state.selected_manufacturer = None,
                    ChipKind::Working => app.config.preferences.modern_working_only = false,
                    ChipKind::GamesOnly => app.config.preferences.modern_games_only = false,
                    ChipKind::NoPocket => app.config.preferences.modern_hide_pocket = false,
                    ChipKind::NoMature => app.config.preferences.modern_hide_mature = false,
                    ChipKind::NoGambling => {
                        app.config.preferences.modern_hide_gambling = false;
                    }
                    ChipKind::Year => state.year_decade = None,
                    ChipKind::Chd => state.chd_only = false,
                    ChipKind::ShowingRomless => {
                        app.config.filter_settings.hide_romless_systems = true;
                        state.note_romless_toggle(true);
                    }
                }
                state.mark_table_dirty();
                state.mark_sidebar_stats_dirty();
                action.filters_changed = true;
                app.save_config();
            }
        }
    });
    if app.config.catver_ini_path.is_none() && GameQuery::names_categories(&state.search_text_buf) {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!(
                "Categories (c:) are left aside until you download the genres, in the sidebar."
            ))
            .size(12.0)
            .color(RedesignTokens::STATUS_NEUTRAL()),
        );
    }
}

fn draw_bulk_selection_bar(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let selected = state.selected_games.len();
    if selected == 0 {
        return;
    }
    ui.add_space(7.0);
    ui.separator();
    ui.add_space(5.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(trf!(
                "{} selected (Ctrl or Shift click to change)",
                selected
            ))
            .font(fonts::semibold(12.0))
            .color(RedesignTokens::ACCENT()),
        );
        if ui.small_button(tr!("Add to favorites")).clicked() {
            action.favorite_selection = Some(true);
        }
        if ui.small_button(tr!("Remove from favorites")).clicked() {
            action.favorite_selection = Some(false);
        }
        if ui
            .small_button(tr!("Make videos"))
            .on_hover_text(tr!("MAME records their demos in the background. It takes some seconds for each, longer for 3D games"))
            .clicked()
        {
            action.make_selection_videos = true;
        }
        if ui.small_button(tr!("Clear selection")).clicked() {
            state.selected_games.clear();
            state.selection_anchor = None;
        }
    });
}

fn clear_refinement_filters(app: &mut MameApp, state: &mut RedesignState) {
    state.selected_genre = None;
    state.selected_manufacturer = None;
    state.year_decade = None;
    state.chd_only = false;
    app.config.preferences.modern_working_only = false;
    app.config.preferences.hidden_genres.clear();
    // Hiding systems that need no ROM files is the default, so resetting
    // filters turns that option back on instead of disabling it.
    app.config.filter_settings.hide_romless_systems = true;
    state.note_romless_toggle(true);
    state.mark_table_dirty();
    state.mark_sidebar_stats_dirty();
}

fn clear_all_library_filters(app: &mut MameApp, state: &mut RedesignState) {
    state.collection = RedesignCollection::AllGames;
    app.config.preferences.modern_collection = state.collection.key().to_string();
    // Whatever was looked for may not be a game, or be a slot machine.
    app.config.preferences.modern_games_only = false;
    app.config.preferences.modern_hide_gambling = false;
    app.config.preferences.modern_hide_pocket = false;
    app.config.preferences.modern_hide_mature = false;
    state.mark_sidebar_stats_dirty();
    state.selected_games.clear();
    state.selection_anchor = None;
    state.search_text_buf.clear();
    state.search_debounce_deadline = None;
    clear_refinement_filters(app, state);
    // Unlike the sidebar controls, this runs after the normal filter sync, so
    // clear the stored predicates here before recomputing the cache.
    let filters = &mut app.config.filter_settings;
    filters.search_text.clear();
    filters.other_filters.show_chd_games = false;
    sync_manufacturer_and_year(filters, None, None);
    apply_collection(filters, state.collection);
    app.game_index_manager.mark_cache_dirty();
    state.mark_table_dirty();
    app.save_config();
}

fn focus_search_if_requested(search: &egui::Response, state: &mut RedesignState) {
    if state.take_search_focus_request() {
        search.request_focus();
    }
}

fn search_needs_sync(buffer: &str, applied: &str, deadline: Option<f64>) -> bool {
    deadline.is_none() && buffer != applied
}

fn flush_search_debounce(
    ctx: &egui::Context,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let Some(deadline) = state.search_debounce_deadline else {
        return;
    };
    let now = ctx.input(|input| input.time);
    if now < deadline {
        ctx.request_repaint_after(Duration::from_millis(50));
        return;
    }
    state.search_debounce_deadline = None;
    if app.config.filter_settings.search_text != state.search_text_buf {
        app.config.filter_settings.search_text = state.search_text_buf.clone();
        app.game_index_manager.mark_cache_dirty();
        state.mark_table_dirty();
        action.filters_changed = true;
        app.save_config();
    }
}

fn synchronize_filter_settings(
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    let filters = &mut app.config.filter_settings;
    let target_chd = state.chd_only;
    let chd_changed = filters.other_filters.show_chd_games != target_chd;

    let target_manufacturer = state.selected_manufacturer.as_deref();
    let manufacturer_changed = filters.manufacturer.as_str() != target_manufacturer.unwrap_or("")
        || manufacturer_selection_differs(filters, target_manufacturer);

    let target_decade = state.year_decade;
    let year_changed = year_selection_differs(filters, target_decade);

    let previous_favorites = filters.other_filters.show_favorites;
    let previous_available = filters.availability_filters.show_available;
    let previous_unavailable = filters.availability_filters.show_unavailable;

    filters.other_filters.show_chd_games = target_chd;
    sync_manufacturer_and_year(filters, target_manufacturer, target_decade);
    apply_collection(filters, state.collection);

    if chd_changed
        || manufacturer_changed
        || year_changed
        || previous_favorites != filters.other_filters.show_favorites
        || previous_available != filters.availability_filters.show_available
        || previous_unavailable != filters.availability_filters.show_unavailable
    {
        action.filters_changed = true;
        app.game_index_manager.mark_cache_dirty();
    }

    let collection = state.collection;
    let chd_only = state.chd_only;
    let decade = state.year_decade;
    // Move the values through the recording call so neither is cloned twice.
    let manufacturer = state.selected_manufacturer.take();
    let search_text = std::mem::take(&mut filters.search_text);
    state.mark_filters_synced(collection, chd_only, &manufacturer, decade, &search_text);
    state.selected_manufacturer = manufacturer;
    filters.search_text = search_text;
}

fn manufacturer_selection_differs(filters: &FilterSettings, manufacturer: Option<&str>) -> bool {
    match manufacturer {
        Some(name) => {
            filters.selected_manufacturers.len() != 1
                || !filters.selected_manufacturers.contains(name)
        }
        None => !filters.selected_manufacturers.is_empty(),
    }
}

fn year_selection_differs(filters: &FilterSettings, decade: Option<YearDecade>) -> bool {
    match decade {
        Some(decade) => {
            let (from, to) = decade.range();
            !matches_decimal(&filters.year_from, from) || !matches_decimal(&filters.year_to, to)
        }
        None => !filters.year_from.is_empty() || !filters.year_to.is_empty(),
    }
}

fn sync_manufacturer_and_year(
    fs: &mut FilterSettings,
    manufacturer: Option<&str>,
    year_decade: Option<YearDecade>,
) {
    let wanted_manufacturer = manufacturer.unwrap_or("");
    if fs.manufacturer != wanted_manufacturer {
        fs.manufacturer.clear();
        fs.manufacturer.push_str(wanted_manufacturer);
    }
    match manufacturer {
        Some(name) => {
            if fs.selected_manufacturers.len() != 1 || !fs.selected_manufacturers.contains(name) {
                fs.selected_manufacturers.clear();
                fs.selected_manufacturers.insert(name.to_string());
            }
        }
        None => fs.selected_manufacturers.clear(),
    }

    match year_decade {
        Some(decade) => {
            let (from, to) = decade.range();
            store_decimal(&mut fs.year_from, from);
            store_decimal(&mut fs.year_to, to);
        }
        None => {
            // Redesign exposes decade selection only, so do not retain an
            // invisible year range after its visible selection is cleared.
            fs.year_from.clear();
            fs.year_to.clear();
        }
    }
}

fn apply_collection(fs: &mut FilterSettings, collection: RedesignCollection) {
    let (show_available, show_unavailable, show_favorites) = match collection {
        // The table picks the played games out of everything.
        RedesignCollection::AllGames | RedesignCollection::Played => (true, true, false),
        RedesignCollection::Available => (true, false, false),
        RedesignCollection::Favorites => (true, true, true),
        // Missing and Issues share the broad unavailable pre-filter. Their
        // exact, disjoint statuses are enforced by the redesign table.
        RedesignCollection::Missing | RedesignCollection::Issues => (false, true, false),
    };
    fs.availability_filters.show_available = show_available;
    fs.availability_filters.show_unavailable = show_unavailable;
    fs.other_filters.show_favorites = show_favorites;
}

fn decimal_digits(value: u16) -> ([u8; 5], usize) {
    let mut digits = [0u8; 5];
    let mut cursor = digits.len();
    let mut remaining = value;
    loop {
        cursor -= 1;
        digits[cursor] = b'0' + (remaining % 10) as u8;
        remaining /= 10;
        if remaining == 0 {
            break;
        }
    }
    (digits, cursor)
}

fn store_decimal(out: &mut String, value: u16) {
    let (digits, start) = decimal_digits(value);
    out.clear();
    if let Ok(text) = std::str::from_utf8(&digits[start..]) {
        out.push_str(text);
    }
}

fn matches_decimal(text: &str, value: u16) -> bool {
    let (digits, start) = decimal_digits(value);
    text.as_bytes() == &digits[start..]
}

fn render_sidebar(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    refresh_sidebar_stats(app, state);
    // Take the stats out for the duration of the frame instead of cloning
    // every manufacturer and genre string on each repaint.
    let stats = std::mem::take(&mut state.sidebar_stats);

    ui.vertical(|ui| {
        let footer_height = if app.config.history_path.is_some() {
            0.0
        } else {
            40.0
        };
        let scroll_height = (ui.available_height() - footer_height).max(0.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), scroll_height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("redesign_sidebar_scroll")
                    .max_height(scroll_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        render_sidebar_scroll(ui, app, state, &stats, action);
                    });
            },
        );

        if footer_height > 0.0 {
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                if text_link(
                    ui,
                    tr!("Get the stories of the games"),
                    fonts::regular(12.0),
                    RedesignTokens::TEXT_MUTED(),
                )
                .on_hover_text(tr!("history.xml, in Settings"))
                .clicked()
                {
                    action.open_pictures_settings = true;
                }
            });
        }
    });

    state.sidebar_stats = stats;
}

fn render_sidebar_scroll(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    stats: &SidebarStats,
    action: &mut LibraryAction,
) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        section_header(ui, tr!("Collections"));
    });
    ui.add_space(4.0);
    let (favorites, played) = (stats.favorites.into(), stats.played.into());
    for (collection, symbol, count) in [
        (RedesignCollection::Available, "▶", stats.available),
        (RedesignCollection::Favorites, "★", favorites),
        (RedesignCollection::Played, "⟲", played),
        (RedesignCollection::AllGames, "▦", stats.all),
        (RedesignCollection::Missing, "✖", stats.missing),
        (RedesignCollection::Issues, "⚠", stats.issues),
    ] {
        let selected = state.collection == collection;
        let label = collection.label();
        let mut row = draw_filter_entry(ui, selected, Some(symbol), label, count.titles, 36.0);
        if let Some(hint) = versions_hint(count) {
            row = row.on_hover_text(hint);
        }
        if row.clicked() {
            state.collection = collection;
            state.latest_first = true;
            state.pending_open = None;
            app.config.preferences.modern_collection = collection.key().to_string();
            app.save_config();
            action.filters_changed = true;
            state.mark_table_dirty();
        }
    }

    super::saved_filters::show_section(ui, app, state);

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        section_header(ui, tr!("Filters"));
        let has_filters = state.selected_genre.is_some()
            || !app.config.preferences.hidden_genres.is_empty()
            || state.year_decade.is_some()
            || state.chd_only
            || app.config.preferences.modern_working_only
            || state.selected_manufacturer.is_some()
            || !app.config.filter_settings.hide_romless_systems;
        if has_filters {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                if text_link(
                    ui,
                    tr!("Reset"),
                    fonts::semibold(11.0),
                    RedesignTokens::STATUS_NEUTRAL(),
                )
                .clicked()
                {
                    clear_refinement_filters(app, state);
                    action.filters_changed = true;
                }
            });
        }
    });
    ui.add_space(4.0);

    let preferences = &mut app.config.preferences;
    // Without genres every machine counts as a game, but slot machines can
    // still be told by their titles.
    let has_genres = app.config.catver_ini_path.is_some();
    {
        let games_only = has_genres && checkbox_row(
            ui,
            &mut preferences.modern_games_only,
            tr!("Games only"),
            None,
        )
        .on_hover_text(
            tr!("Leaves out computers, consoles, instruments, tools and the like. Favorites and played games always show."),
        )
        .clicked();
        let no_gambling = checkbox_row(
            ui,
            &mut preferences.modern_hide_gambling,
            tr!("Hide slot machines"),
            None,
        )
        .on_hover_text(tr!(
            "Leaves out slot machines, casino and betting games. Pinball stays."
        ))
        .clicked();
        let no_pocket = has_genres && checkbox_row(
            ui,
            &mut preferences.modern_hide_pocket,
            tr!("Hide electronic pocket games"),
            None,
        )
        .on_hover_text(tr!(
            "Leaves out Game & Watch, Tiger and other games with a fixed LCD picture or lamps. Game Boy and other consoles stay."
        ))
        .clicked();
        let no_mature = has_genres && checkbox_row(
            ui,
            &mut preferences.modern_hide_mature,
            tr!("Hide adult games"),
            None,
        )
        .on_hover_text(tr!(
            "Leaves out the games that the genre file marks as mature, in arcade mode too. Favorites and played games always show."
        ))
        .clicked();
        if games_only || no_gambling || no_pocket || no_mature {
            action.filters_changed = true;
            state.mark_table_dirty();
            state.mark_sidebar_stats_dirty();
            app.save_config();
        }
    }
    if checkbox_row(
        ui,
        &mut app.config.preferences.modern_working_only,
        tr!("Working games only"),
        None,
    )
    .on_hover_text(tr!("Leaves out games MAME cannot run properly yet"))
    .clicked()
    {
        app.save_config();
        state.mark_table_dirty();
        state.mark_sidebar_stats_dirty();
    }
    if checkbox_row(
        ui,
        &mut app.config.filter_settings.hide_romless_systems,
        tr!("Hide systems without ROMs"),
        None,
    )
    .on_hover_text(tr!(
        "Hides machines that need no ROM files, such as Pong or the Atari 2600."
    ))
    .clicked()
    {
        action.filters_changed = true;
    }
    if checkbox_row(
        ui,
        &mut state.chd_only,
        tr!("CHD games only"),
        Some(stats.chd_count),
    )
    .clicked()
    {
        action.filters_changed = true;
    }

    render_genre_section(ui, app, state, &stats.genres, action);
    render_maker_section(ui, state, &stats.manufacturers, action);
    render_year_section(ui, state, &stats.decades, action);

    ui.add_space(12.0);
    if sidebar_link_row(ui, tr!("Software lists"))
        .on_hover_text(tr!(
            "Cartridges, disks and tapes for the computers and consoles in MAME"
        ))
        .clicked()
    {
        action.open_software_lists = true;
    }
    ui.add_space(8.0);
}

fn render_year_section(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    decades: &[YearDecade],
    action: &mut LibraryAction,
) {
    ui.add_space(8.0);
    let year_hint = state.year_decade.map(YearDecade::label);
    if collapsible_header(ui, tr!("Year"), &mut state.year_open, year_hint.as_deref()).clicked() {
        state.year_open = !state.year_open;
    }
    if !state.year_open {
        return;
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for decade in decades {
                    let selected = state.year_decade == Some(*decade);
                    let mut button = egui::Button::new(
                        egui::RichText::new(decade.label())
                            .font(fonts::regular(12.0))
                            .color(if selected {
                                RedesignTokens::TEXT_BRIGHT()
                            } else {
                                RedesignTokens::TEXT_SECONDARY()
                            }),
                    )
                    .selected(selected)
                    .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD));
                    if selected {
                        button =
                            button.stroke(egui::Stroke::new(1.0_f32, RedesignTokens::ACCENT()));
                    }
                    if ui.add(button).clicked() {
                        state.year_decade = if selected { None } else { Some(*decade) };
                        action.filters_changed = true;
                    }
                }
            });
        });
}

/// Makers, found by typing part of the name.
fn render_maker_section(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    makers: &[(String, usize)],
    action: &mut LibraryAction,
) {
    ui.add_space(8.0);
    if collapsible_header(
        ui,
        tr!("Maker"),
        &mut state.manufacturer_open,
        state.selected_manufacturer.as_deref(),
    )
    .clicked()
    {
        state.manufacturer_open = !state.manufacturer_open;
    }
    if !state.manufacturer_open {
        return;
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.maker_query)
                    .hint_text(tr!("Find a maker…"))
                    .margin(egui::Margin::symmetric(8, 5))
                    .desired_width(f32::INFINITY),
            );
        });

    let trimmed_query = state.maker_query.trim();
    let lower_query;
    let query = if trimmed_query.is_empty() {
        ""
    } else {
        lower_query = trimmed_query.to_lowercase();
        lower_query.as_str()
    };
    let selected_maker = state.selected_manufacturer.as_deref();
    let mut shown = [(0usize, false); SHORT_LIST_LIMIT];
    let mut shown_count = 0usize;
    if let Some(index) = makers
        .iter()
        .position(|(name, _)| Some(name.as_str()) == selected_maker)
    {
        shown[shown_count] = (index, true);
        shown_count += 1;
    }
    for (index, (name, _)) in makers.iter().enumerate() {
        if Some(name.as_str()) == selected_maker || !contains_maker(name, query) {
            continue;
        }
        shown[shown_count] = (index, false);
        shown_count += 1;
        if shown_count == SHORT_LIST_LIMIT {
            break;
        }
    }
    for &(index, selected) in &shown[..shown_count] {
        let (name, count) = &makers[index];
        if draw_filter_entry(ui, selected, None, name, *count, 30.0).clicked() {
            state.selected_manufacturer = if selected { None } else { Some(name.clone()) };
            action.filters_changed = true;
        }
    }
}

fn contains_maker(name: &str, lowered_query: &str) -> bool {
    if lowered_query.is_empty() {
        return true;
    }
    if name.is_ascii() && lowered_query.is_ascii() {
        let haystack = name.as_bytes();
        let needle = lowered_query.as_bytes();
        if needle.len() > haystack.len() {
            return false;
        }
        return haystack
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle));
    }
    name.to_lowercase().contains(lowered_query)
}

/// Genres listed before "Show all".
fn render_genre_section(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    genres: &[(String, usize)],
    action: &mut LibraryAction,
) {
    ui.add_space(8.0);
    if collapsible_header(
        ui,
        tr!("Genre"),
        &mut state.genre_open,
        state.selected_genre.as_deref(),
    )
    .clicked()
    {
        state.genre_open = !state.genre_open;
    }
    if !state.genre_open {
        return;
    }
    if app.config.catver_ini_path.is_none() {
        render_genre_download(ui, app);
        return;
    }
    let shown = if state.genre_show_all {
        genres.len()
    } else {
        SHORT_LIST_LIMIT
    };
    let hidden_before = app.config.preferences.hidden_genres.len();
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let link = |ui: &mut egui::Ui, label: &str| {
            let color = RedesignTokens::STATUS_NEUTRAL();
            text_link(ui, label, fonts::semibold(12.0), color).clicked()
        };
        let hidden = &mut app.config.preferences.hidden_genres;
        if link(ui, tr!("Tick all")) {
            hidden.clear();
        }
        ui.add_space(8.0);
        if link(ui, tr!("Untick all")) {
            hidden.extend(genres.iter().map(|(genre, _)| genre.clone()));
        }
    });
    for (index, (genre, count)) in genres.iter().enumerate() {
        let selected = state.selected_genre.as_ref() == Some(genre);
        // The chosen genre stays in view even when it is not a common one.
        if index >= shown && !selected {
            continue;
        }
        let mut row = ui.available_rect_before_wrap();
        row.max.y = row.min.y + 30.0;
        let entry = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.horizontal(|ui| {
                    ui.add_space(26.0);
                    draw_filter_entry(ui, selected, None, genre, *count, 30.0)
                })
                .inner
            })
            .inner
            .on_hover_text(tr!("Click to show only this genre"));
        let mut tick = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("genre_tick", genre))
                .max_rect(egui::Rect::from_min_size(
                    row.min + egui::vec2(12.0, 0.0),
                    egui::vec2(20.0, 30.0),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let hidden = &mut app.config.preferences.hidden_genres;
        let mut shown = !hidden.contains(genre);
        if (tick.checkbox(&mut shown, ""))
            .on_hover_text(tr!("Show the games of this genre in the list"))
            .changed()
        {
            if shown {
                hidden.remove(genre);
            } else {
                hidden.insert(genre.clone());
            }
        }
        if entry.clicked() {
            state.selected_genre = if selected { None } else { Some(genre.clone()) };
            state.mark_table_dirty();
            action.filters_changed = true;
        }
    }
    if app.config.preferences.hidden_genres.len() != hidden_before {
        // The ticks count again as soon as one is changed.
        state.selected_genre = None;
        state.mark_table_dirty();
        state.mark_sidebar_stats_dirty();
        action.filters_changed = true;
        app.save_config();
    }
    if genres.len() > SHORT_LIST_LIMIT {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            if state.genre_show_all {
                if text_link(
                    ui,
                    tr!("Show fewer"),
                    fonts::semibold(12.0),
                    RedesignTokens::STATUS_NEUTRAL(),
                )
                .clicked()
                {
                    state.genre_show_all = false;
                }
            } else {
                let label = trf!("Show all {}", genres.len());
                if text_link(
                    ui,
                    &label,
                    fonts::semibold(12.0),
                    RedesignTokens::STATUS_NEUTRAL(),
                )
                .clicked()
                {
                    state.genre_show_all = true;
                }
            }
        });
    }
}

/// MAME itself does not know genres; they come from a separate file.
fn render_genre_download(ui: &mut egui::Ui, app: &mut MameApp) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(tr!("Browse by genre with a small free download."))
                    .size(12.0)
                    .color(RedesignTokens::TEXT_MUTED()),
            );
            ui.add_space(4.0);
            let download = app.support_files.state(SupportFileKind::CatVer);
            let active = download.is_some_and(DownloadState::is_active);
            if let Some(download) = download {
                download_status(ui, download, RedesignTokens::ACCENT());
            }
            if !active
                && ui
                    .button(tr!("Get genres"))
                    .on_hover_text(tr!("Downloads catver.ini for your MAME version"))
                    .clicked()
            {
                let version = super::settings::active_mame_version(app).unwrap_or_default();
                if let Err(error) = app.support_files.start(&version, [SupportFileKind::CatVer]) {
                    app.notifications.error_detailed(tr!("Genres"), error);
                }
            }
        });
}

fn sidebar_link_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
    let color = if response.hovered() {
        RedesignTokens::TEXT_BRIGHT()
    } else {
        RedesignTokens::TEXT_SECONDARY()
    };
    ui.painter().text(
        rect.left_center() + egui::vec2(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        fonts::semibold(13.0),
        color,
    );
    ui.painter().text(
        rect.right_center() - egui::vec2(12.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        "›",
        fonts::semibold(16.0),
        color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One entry of the sidebar: quiet until it is the chosen one.
pub(super) fn draw_filter_entry(
    ui: &mut egui::Ui,
    selected: bool,
    symbol: Option<&str>,
    label: &str,
    count: impl Into<Option<usize>>,
    height: f32,
) -> egui::Response {
    let (row_rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    let rect = row_rect.shrink2(egui::vec2(8.0, 1.0));
    let accent = RedesignTokens::ACCENT();
    let lit = ui.ctx().animate_bool(response.id, selected);
    let painter = ui.painter();
    let fill = if response.hovered() && !selected {
        RedesignTokens::BG_HOVER()
    } else {
        accent.gamma_multiply(0.16 * lit)
    };
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(RedesignTokens::RADIUS_MD),
        fill,
    );
    let mut text_left = rect.left() + 10.0;
    if let Some(symbol) = symbol {
        painter.text(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            symbol,
            fonts::regular(14.0),
            RedesignTokens::mix(RedesignTokens::TEXT_MUTED(), accent, lit),
        );
        text_left += 24.0;
    }
    let count_galley = painter.layout_no_wrap(
        count
            .into()
            .map(format_count)
            .unwrap_or_else(|| "   ".into()),
        fonts::regular(11.5),
        RedesignTokens::TEXT_MUTED(),
    );
    let count_left = rect.right() - 8.0 - count_galley.size().x;
    let middle = rect.center().y;
    painter.galley(
        egui::pos2(count_left, middle - count_galley.size().y / 2.0),
        count_galley,
        RedesignTokens::TEXT_MUTED(),
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        if selected {
            fonts::semibold(13.5)
        } else {
            fonts::regular(13.5)
        },
        if selected {
            RedesignTokens::TEXT_BRIGHT()
        } else {
            RedesignTokens::TEXT_PRIMARY()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((count_left - text_left - 8.0).max(0.0));
    let label_galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(text_left, middle - label_galley.size().y / 2.0),
        label_galley,
        RedesignTokens::TEXT_PRIMARY(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Counts what a collection lists: its titles, and all their versions.
struct TitleCounter<'a> {
    collection: RedesignCollection,
    /// With their genres.
    parents: HashSet<(&'a str, &'a str)>,
    count: TitleCount,
}

impl<'a> TitleCounter<'a> {
    fn new(
        games: &'a [Game],
        collection: RedesignCollection,
        shown: &dyn Fn(&Game) -> bool,
    ) -> Self {
        Self {
            collection,
            parents: parents_in_collection(games, collection, shown),
            count: TitleCount::default(),
        }
    }

    /// Whether the game has a row of its own rather than one under its parent.
    fn lists_by_itself(&self, game: &Game) -> bool {
        self.collection.matches_status(game.status)
            && (!game.is_clone
                || game
                    .parent
                    .as_deref()
                    .is_none_or(|parent| !self.parents.contains(&(parent, game.genre()))))
    }

    fn add(&mut self, game: &Game) {
        self.count.titles += usize::from(self.lists_by_itself(game));
        self.count.versions += usize::from(self.collection.matches_status(game.status));
    }
}

/// How many games "Ready to play" lists. MAME's own list is far longer: it has
/// every machine it can emulate, with or without its files.
pub(crate) fn ready_to_play(app: &MameApp) -> usize {
    let filters = &app.config.filter_settings;
    let preferences = &app.config.preferences;
    let shown = |game: &Game| {
        filters.rom_requirement_matches(game.requires_roms)
            && preferences.shows_kind(game)
            && preferences.shows_genre(game)
            && preferences.shows_driver(game)
    };
    let mut counter = TitleCounter::new(&app.games, RedesignCollection::Available, &shown);
    for game in app.games.iter().filter(|game| shown(game)) {
        counter.add(game);
    }
    counter.count.titles
}

/// Count again when the games, the filters or the collection changed.
pub(crate) fn refresh_sidebar_stats(app: &MameApp, state: &mut RedesignState) {
    if state.sidebar_stats_dirty
        || state.sidebar_stats.genres_collection != state.collection
        || state.sidebar_stats.games_len != app.games.len()
    {
        rebuild_sidebar_stats(app, state);
    }
}

fn rebuild_sidebar_stats(app: &MameApp, state: &mut RedesignState) {
    let collection = state.collection;
    let personal = collection.is_personal();
    let filters = &app.config.filter_settings;
    let preferences = &app.config.preferences;
    let favorite_games = &app.config.favorite_games;
    let game_stats = &app.config.game_stats;

    let shown = |game: &Game| {
        filters.rom_requirement_matches(game.requires_roms)
            && preferences.shows_kind(game)
            && preferences.shows_driver(game)
    };
    let mut counts = [
        RedesignCollection::AllGames,
        RedesignCollection::Available,
        RedesignCollection::Missing,
        RedesignCollection::Issues,
    ]
    .map(|collection| TitleCounter::new(&app.games, collection, &shown));
    let current = (!personal).then(|| TitleCounter::new(&app.games, collection, &shown));
    let mut favorites = 0usize;
    let mut played = 0usize;
    let mut chd_count = 0usize;
    let mut manufacturer_counts: HashMap<&str, usize> = HashMap::new();
    let mut genre_counts: HashMap<&str, usize> = HashMap::new();

    for game in &app.games {
        let allowed =
            filters.rom_requirement_matches(game.requires_roms) && preferences.shows_driver(game);
        let is_favorite = allowed && favorite_games.contains(game.name.as_str());
        let was_played = allowed && game_stats.contains_key(game.name.as_str());
        // The genres themselves are counted with or without their ticks.
        let ticked = preferences.shows_genre(game);
        if is_favorite && ticked {
            favorites += 1;
        }
        if was_played && ticked {
            played += 1;
        }

        let in_all_scope = shown(game);
        if in_all_scope && ticked {
            for count in &mut counts {
                count.add(game);
            }
        }

        let in_collection = match collection {
            RedesignCollection::Favorites => is_favorite,
            RedesignCollection::Played => was_played,
            _ => in_all_scope,
        };
        // Clones are listed under their parent, so alone they add nothing.
        if !in_collection
            || current
                .as_ref()
                .is_some_and(|titles| !titles.lists_by_itself(game))
        {
            continue;
        }
        if game.requires_chd {
            chd_count += 1;
        }
        if !game.is_clone && !game.manufacturer.is_empty() {
            *manufacturer_counts
                .entry(game.manufacturer.as_str())
                .or_default() += 1;
        }
        let genre = game.genre();
        if !genre.is_empty() {
            *genre_counts.entry(genre).or_default() += 1;
        }
    }

    let mut manufacturers: Vec<(String, usize)> = manufacturer_counts
        .into_iter()
        .map(|(name, count)| (name.to_string(), count))
        .collect();
    manufacturers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut genres: Vec<(String, usize)> = genre_counts
        .into_iter()
        .map(|(name, count)| (name.to_string(), count))
        .collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let [all, available, missing, issues] = counts.map(|counter| counter.count);
    state.sidebar_stats = SidebarStats {
        all,
        available,
        favorites,
        played,
        missing,
        issues,
        chd_count,
        manufacturers,
        genres,
        genres_collection: collection,
        decades: YearDecade::choices().collect(),
        games_len: app.games.len(),
    };
    state.sidebar_stats_dirty = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::redesign::state::PendingOpen;

    fn render_search_frame(ctx: &egui::Context, state: &mut RedesignState) -> bool {
        let mut focused = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let search = ui.add(egui::TextEdit::singleline(&mut state.search_text_buf));
                focus_search_if_requested(&search, state);
                focused = ui.memory(|memory| memory.has_focus(search.id));
            });
        });
        focused
    }

    fn pending_open(game_index: usize, deadline: f64) -> PendingOpen {
        PendingOpen {
            game_index,
            deadline,
            click_pos: egui::pos2(10.0, 10.0),
        }
    }

    fn process_at(
        ctx: &egui::Context,
        state: &mut RedesignState,
        action: &mut LibraryAction,
        time: f64,
        pointer: egui::Pos2,
    ) -> Option<usize> {
        action.open_detail = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                time: Some(time),
                events: vec![egui::Event::PointerMoved(pointer)],
                ..Default::default()
            },
            |_| {},
        );
        process_pending_open(ctx, state, action);
        action.open_detail
    }

    #[test]
    fn text_typed_on_another_screen_is_applied_when_the_library_returns() {
        assert!(search_needs_sync("pac", "", None));
        assert!(!search_needs_sync("pac", "pac", None));
        // A pending debounce while typing in the library keeps its grace period.
        assert!(!search_needs_sync("pac", "", Some(0.25)));
        assert!(!search_needs_sync("", "", None));
    }

    #[test]
    fn pending_search_focus_is_applied_to_the_rendered_text_edit() {
        let ctx = egui::Context::default();
        let mut state = RedesignState::default();
        state.request_search_focus();

        assert!(render_search_frame(&ctx, &mut state));
        assert!(!state.search_focus_requested);
    }

    #[test]
    fn a_chosen_maker_and_decade_are_filters_until_taken_back() {
        let mut filters = FilterSettings::default();
        let untouched = filters.clone();
        sync_manufacturer_and_year(&mut filters, Some("Capcom"), YearDecade::from_year(1985));
        assert_eq!((&*filters.year_from, &*filters.year_to), ("1980", "1989"));
        assert_eq!(filters.manufacturer, "Capcom");
        assert_eq!(filters.selected_manufacturers, ["Capcom".to_owned()].into());
        sync_manufacturer_and_year(&mut filters, None, None);
        assert_eq!(filters, untouched);
    }

    #[test]
    fn delayed_single_click_opens_detail_only_after_the_double_click_window() {
        let ctx = egui::Context::default();
        let mut state = RedesignState::default();
        let mut action = LibraryAction::default();
        let pending = pending_open(7, 1.0);

        state.pending_open = Some(pending);
        assert_eq!(
            process_at(&ctx, &mut state, &mut action, 0.5, egui::pos2(12.0, 11.0)),
            None
        );
        assert!(state.pending_open.is_some());

        assert_eq!(
            process_at(&ctx, &mut state, &mut action, 1.05, egui::pos2(12.0, 11.0)),
            Some(7)
        );
        assert!(state.pending_open.is_none());

        // Moving the pointer away cancels the queued navigation, so the user
        // can click another control without being pulled into the detail page.
        state.pending_open = Some(pending);
        assert_eq!(
            process_at(
                &ctx,
                &mut state,
                &mut action,
                1.05,
                egui::pos2(300.0, 300.0)
            ),
            None
        );
        assert!(state.pending_open.is_none());
    }
}
