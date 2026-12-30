//! Virtual-scrolled game table for the redesign library view.

use super::super::fonts;
use super::super::state::{PendingOpen, RedesignCollection, RedesignState, TableRow, TitleCount};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{
    Fit, genre_symbol, paint_picture, secondary_button, section_header, status_dot,
};
use super::library::LibraryAction;
use crate::app::MameApp;
use crate::models::config::AppConfig;
use crate::models::{Game, SortColumn, SortDirection};
use crate::ui::components::game_properties::PropertiesTab;
use crate::ui::panels::IconCache;
use crate::ui::panels::artwork_loader::ArtworkType;
use crate::{tr, trf};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const TABLE_COLUMN_GAP: f32 = 10.0;
const TABLE_ROW_HORIZONTAL_PADDING: f32 = 16.0;
/// Names of makers are short, so what a wide window has left is for titles.
const WIDEST_MAKER: f32 = 128.0;
const SINGLE_CLICK_OPEN_DELAY: f64 = 0.30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TableColumn {
    Expand,
    Star,
    Icon,
    Title,
    Manufacturer,
    Year,
    Set,
    Status,
}

impl TableColumn {
    fn heading(self) -> &'static str {
        match self {
            Self::Title => tr!("Title"),
            Self::Manufacturer => tr!("Maker"),
            Self::Year => tr!("Year"),
            Self::Set => tr!("Set"),
            Self::Status => tr!("Status"),
            Self::Star => "★",
            Self::Expand | Self::Icon => "",
        }
    }

    /// How much of the space that is left it gets, compared with the others.
    fn share(self) -> f32 {
        match self {
            Self::Title => 4.0,
            Self::Set => 1.0,
            Self::Status => 0.7,
            Self::Manufacturer => 0.5,
            Self::Expand | Self::Star | Self::Icon | Self::Year => 0.0,
        }
    }
}

/// How much of the table there is room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum TableMode {
    Full,
    Compact,
    NarrowWithIcon,
    Narrow,
}

impl TableMode {
    /// The fullest that fits. The narrowest is made smaller if it must be.
    fn that_fits(width: f32, scrollbar: f32) -> Self {
        let fits = |mode: &Self| {
            let columns = mode.columns();
            let least: f32 = columns.iter().map(|column| mode.least_width(*column)).sum();
            least <= table_content_width(width, columns.len(), scrollbar)
        };
        [Self::Full, Self::Compact, Self::NarrowWithIcon]
            .into_iter()
            .find(fits)
            .unwrap_or(Self::Narrow)
    }

    fn columns(self) -> &'static [TableColumn] {
        use TableColumn::*;
        match self {
            Self::Full => &[Expand, Star, Icon, Title, Manufacturer, Year, Set, Status],
            Self::Compact => &[Expand, Star, Icon, Title, Year, Status],
            Self::NarrowWithIcon => &[Expand, Star, Icon, Title, Status],
            Self::Narrow => &[Expand, Star, Title, Status],
        }
    }

    fn least_width(self, column: TableColumn) -> f32 {
        let (title, status) = match self {
            Self::Full | Self::Compact => (130.0, 96.0),
            Self::NarrowWithIcon => (110.0, 80.0),
            Self::Narrow => (88.0, 64.0),
        };
        match column {
            TableColumn::Expand => 18.0,
            TableColumn::Star => 30.0,
            TableColumn::Icon => 40.0,
            TableColumn::Title => title,
            TableColumn::Manufacturer => 80.0,
            TableColumn::Year => 44.0,
            TableColumn::Set => 64.0,
            TableColumn::Status => status,
        }
    }

    /// The widths of these columns, which together are `content` wide.
    fn widths(self, columns: &[TableColumn], content: f32) -> Vec<f32> {
        let mut widths: Vec<f32> = columns.iter().map(|one| self.least_width(*one)).collect();
        let least: f32 = widths.iter().sum();
        if content <= least {
            let smaller = (content / least).max(0.0);
            return widths.into_iter().map(|width| width * smaller).collect();
        }
        let shares: f32 = columns.iter().map(|column| column.share()).sum();
        for (width, column) in widths.iter_mut().zip(columns) {
            *width += (content - least) * column.share() / shares;
        }
        let place = |wanted| columns.iter().position(|column| *column == wanted);
        if let (Some(maker), Some(title)) =
            (place(TableColumn::Manufacturer), place(TableColumn::Title))
        {
            let too_wide = (widths[maker] - WIDEST_MAKER).max(0.0);
            widths[maker] -= too_wide;
            widths[title] += too_wide;
        }
        widths
    }

    fn column(self, column: TableColumn, width: f32) -> Column {
        let least = self.least_width(column).min(width);
        if column == TableColumn::Status {
            // The last one takes what rounding leaves, so that the table ends
            // where the window does.
            Column::remainder().at_least(least).clip(true)
        } else if column.share() > 0.0 {
            let column = Column::initial(width).at_least(least);
            column.clip(true).resizable(true)
        } else {
            Column::exact(width)
        }
    }
}

/// What is left for the columns without the gaps and the scroll bar.
fn table_content_width(width: f32, columns: usize, scrollbar: f32) -> f32 {
    let gaps = TABLE_COLUMN_GAP * columns.saturating_sub(1) as f32;
    (width - gaps - scrollbar).max(0.0)
}

/// The columns of `mode` that the user wants to see.
fn active_columns(app: &MameApp, mode: TableMode) -> Vec<TableColumn> {
    let shown = &app.config.preferences;
    let is_shown = |column: &TableColumn| match column {
        TableColumn::Manufacturer => shown.modern_show_maker,
        TableColumn::Year => shown.modern_show_year,
        TableColumn::Set => shown.modern_show_set,
        _ => true,
    };
    mode.columns().iter().copied().filter(is_shown).collect()
}

/// Whether there are games to draw. Otherwise says on screen why not.
pub fn ready_or_message(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) -> bool {
    use crate::models::LoadingStage;

    match app.loading_stage {
        LoadingStage::LoadingMame => {
            show_loading_notice(ui, tr!("Loading MAME database…"), true);
            return false;
        }
        LoadingStage::ScanningRoms => {
            ui.centered_and_justified(|ui| {
                ui.spinner();
                ui.add_space(8.0);
                let (current, total) = app.loading_progress;
                if total > 0 {
                    ui.add(
                        egui::ProgressBar::new(current as f32 / total as f32)
                            .text(trf!("Scanning ROMs {}/{}", current, total))
                            .desired_width(320.0),
                    );
                } else {
                    ui.label(muted_text(tr!("Scanning ROM files…")));
                }
            });
            return false;
        }
        LoadingStage::Error => {
            show_loading_notice(
                ui,
                tr!("Failed to load games. Check MAME path in Settings → MAME & ROMs."),
                false,
            );
            return false;
        }
        LoadingStage::Idle if app.games.is_empty() => {
            show_loading_notice(ui, tr!("Waiting for MAME configuration…"), true);
            return false;
        }
        LoadingStage::Complete | LoadingStage::Idle => {}
    }

    if state.table_rows_dirty {
        rebuild_table_rows(app, state);
    }

    if state.table_rows.is_empty() {
        let no_search = state.search_text_buf.is_empty();
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.28).max(24.0));
            ui.label(muted_text(match state.collection {
                RedesignCollection::Favorites if no_search => {
                    tr!("No favorites yet. Click ☆ on a game to keep it here.")
                }
                RedesignCollection::Played if no_search => {
                    tr!("Nothing played yet. Games appear here after you play them.")
                }
                _ => tr!("No games match this search or filter."),
            }));
            ui.add_space(10.0);
            if secondary_button(ui, tr!("Clear search & filters")).clicked() {
                action.clear_filters = true;
            }
        });
        return false;
    }
    true
}

pub fn show_game_table(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    if !ready_or_message(ui, app, state, action) {
        return;
    }

    let viewport_height = ui.available_height().max(120.0);
    let body_height = (viewport_height - RedesignTokens::HEADER_ROW_HEIGHT).max(80.0);

    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 0))
        .show(ui, |ui| {
            let saved_scroll = ui.spacing().scroll;
            let saved_item_spacing = ui.spacing().item_spacing;
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                floating: false,
                bar_width: 10.0,
                // Long lists make the proportional handle tiny; keep a
                // comfortable grab target even with many tens of thousands of rows.
                handle_min_length: 36.0,
                // Solid scroll bars default to a near-white foreground that
                // dominates this dark table. Use the subdued fill below.
                foreground_color: false,
                ..saved_scroll
            };
            ui.visuals_mut().widgets.inactive.bg_fill = RedesignTokens::BORDER_STRONG();
            ui.visuals_mut().widgets.hovered.bg_fill = RedesignTokens::TEXT_FAINT();
            // Columns stay resizable, but their edges only show under the pointer.
            ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
            ui.visuals_mut().widgets.active.bg_fill = RedesignTokens::ACCENT();
            // TableBody adds item_spacing.y to every virtual row. Keep it at
            // zero so ROW_HEIGHT remains the actual row height; the divider is
            // painted explicitly below.
            ui.spacing_mut().item_spacing = egui::vec2(TABLE_COLUMN_GAP, 0.0);

            // Body painters clip to the scroll area's content box. Keep the
            // outer painter so row hover can include the frame's horizontal
            // padding, while the body clip still constrains Y.
            let outer_painter = ui.painter().clone();
            let row_x_range = ui
                .max_rect()
                .expand2(egui::vec2(TABLE_ROW_HORIZONTAL_PADDING, 0.0))
                .x_range();

            let scrollbar = ui.spacing().scroll.allocated_width();
            let available_width = ui.available_width();
            let mode = TableMode::that_fits(available_width, scrollbar);
            let columns = active_columns(app, mode);
            let content = table_content_width(available_width, columns.len(), scrollbar);
            let widths = mode.widths(&columns, content);
            // TableBuilder owns its resize state. Key it by the current logical
            // width and visible column set so changes recalculate safe widths.
            let viewport_width_key = available_width.round() as i32;
            let column_signature = (
                app.config.preferences.modern_show_maker,
                app.config.preferences.modern_show_year,
                app.config.preferences.modern_show_set,
            );

            let mut table = TableBuilder::new(ui)
                .id_salt((
                    "redesign_game_table",
                    mode,
                    viewport_width_key,
                    column_signature,
                ))
                .striped(false)
                .resizable(true)
                .sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .min_scrolled_height(0.0)
                .max_scroll_height(body_height)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .vscroll(true)
                .drag_to_scroll(true);

            if std::mem::take(&mut state.scroll_to_cursor)
                && let Some(position) = cursor_position(&state.table_rows, state.cursor)
            {
                table = table.scroll_to_row(position, None);
            }

            for (column, width) in columns.iter().zip(widths) {
                table = table.column(mode.column(*column, width));
            }

            table
                .header(RedesignTokens::HEADER_ROW_HEIGHT, |mut header| {
                    for &column in &columns {
                        header.col(|ui| draw_sort_header(ui, app, state, column));
                    }
                })
                .body(|mut body| {
                    let row_count = state.table_rows.len();
                    let body_clip = body.ui_mut().clip_rect();
                    let row_painter = outer_painter.with_clip_rect(egui::Rect::from_x_y_ranges(
                        outer_painter.clip_rect().x_range(),
                        body_clip.y_range(),
                    ));
                    body.rows(RedesignTokens::ROW_HEIGHT, row_count, |mut row| {
                        let hover_shape = row_painter.add(egui::Shape::Noop);
                        // egui_extras remembers row hover from the previous
                        // frame. Disable that delayed paint and use the current
                        // response below.
                        row.set_hovered(false);
                        let Some(meta) = state.table_rows.get(row.index()).map(RowMeta::from_row)
                        else {
                            return;
                        };
                        draw_table_row(
                            &mut row,
                            app,
                            state,
                            action,
                            meta,
                            &columns,
                            &row_painter,
                            hover_shape,
                            row_x_range,
                        );
                    });
                });

            ui.spacing_mut().scroll = saved_scroll;
            ui.spacing_mut().item_spacing = saved_item_spacing;
        });
}

fn show_loading_notice(ui: &mut egui::Ui, text: &str, spinner: bool) {
    ui.centered_and_justified(|ui| {
        if spinner {
            ui.spinner();
            ui.add_space(8.0);
        }
        ui.label(muted_text(text));
    });
}

fn muted_text(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(13.0)
        .color(RedesignTokens::TEXT_FAINT())
}

fn heading_style(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .font(fonts::semibold(12.0))
        .color(RedesignTokens::TEXT_FAINT())
}

fn truncated_label(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
    ui.add(egui::Label::new(text).truncate().selectable(false));
}

fn centered_glyph(
    ui: &mut egui::Ui,
    glyph: &str,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Response {
    let (cell, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
    let lit = response.hovered().then(RedesignTokens::TEXT_BRIGHT);
    let (middle, center) = (cell.center(), egui::Align2::CENTER_CENTER);
    (ui.painter()).text(middle, center, glyph, font, lit.unwrap_or(color));
    response
}

fn table_row_background_rect(row_rect: egui::Rect, x_range: egui::Rangef) -> egui::Rect {
    egui::Rect::from_x_y_ranges(x_range, row_rect.y_range())
}

pub fn rebuild_table_rows(app: &MameApp, state: &mut RedesignState) {
    let personal = state.collection.is_personal();
    let filters = &app.config.filter_settings;
    let preferences = &app.config.preferences;
    let shown = |game: &Game| {
        filters.rom_requirement_matches(game.requires_roms)
            && (personal || preferences.shows_kind(game))
            && preferences.shows_driver(game)
            // A genre that was clicked shows even without its tick.
            && (state.selected_genre.is_some() || preferences.shows_genre(game))
            // Not among the versions of another game either.
            && !app.game_index_manager.is_left_out(game)
    };
    let played = state.collection == RedesignCollection::Played;
    let mut filtered = Vec::with_capacity(app.game_index_manager.get_filtered_games().len());
    for &index in app.game_index_manager.get_filtered_games() {
        let Some(game) = app.games.get(index) else {
            continue;
        };
        let included = state
            .selected_genre
            .as_ref()
            .is_none_or(|genre| game.genre() == genre)
            && (!played || app.config.game_stats.contains_key(&game.name));
        if !included {
            continue;
        }
        filtered.push(index);
    }
    let mut rows = build_table_rows(
        &app.games,
        &filtered,
        &state.expanded_parents,
        state.collection,
        &shown,
    );
    sort_table_rows(
        &mut rows,
        &app.games,
        &app.search_index,
        app.config.sort_column,
        app.config.sort_direction,
    );
    if shows_latest_first(state) {
        // Timestamps are RFC 3339 in UTC, so they sort as text.
        let last_played = |index: usize| {
            app.games
                .get(index)
                .and_then(|game| app.config.game_stats.get(&game.name))
                .and_then(|stats| stats.last_played.as_deref())
        };
        sort_table_rows_by_last_played(&mut rows, last_played);
    }
    state.listed = count_titles(&rows);
    state.table_rows = rows;
    sanitize_table_selection(state);
    state.table_rows_dirty = false;
}

/// How many games the rows list, and how many with their clones.
fn count_titles(rows: &[TableRow]) -> TitleCount {
    let mut count = TitleCount::default();
    for row in rows {
        if let TableRow::Parent { clone_count, .. } = row {
            count.titles += 1;
            count.versions += 1 + clone_count;
        }
    }
    count
}

/// Put clone families in last-played order without dropping expanded clones.
fn sort_table_rows_by_last_played<'a>(
    rows: &mut Vec<TableRow>,
    last_played: impl Fn(usize) -> Option<&'a str>,
) {
    let mut families: Vec<(Option<&'a str>, Vec<TableRow>)> = Vec::new();
    for row in rows.drain(..) {
        if matches!(&row, TableRow::Clone { .. })
            && let Some((_, family)) = families.last_mut()
        {
            family.push(row);
            continue;
        }
        let key = last_played(row_index(&row));
        families.push((key, vec![row]));
    }
    families.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
    for (_, family) in families {
        rows.extend(family);
    }
}

/// Drop highlights, bulk selections and queued navigation that point at games
/// the current filters no longer list.
fn sanitize_table_selection(state: &mut RedesignState) {
    if !state.selected_games.is_empty() || state.selection_anchor.is_some() {
        let visible: HashSet<usize> = state.table_rows.iter().map(row_index).collect();
        state.selected_games.retain(|index| visible.contains(index));
        if state
            .selection_anchor
            .is_some_and(|anchor| !visible.contains(&anchor))
        {
            state.selection_anchor = None;
        }
    }
    if state
        .cursor
        .is_some_and(|cursor| cursor_position(&state.table_rows, Some(cursor)).is_none())
    {
        state.cursor = None;
    }
    if state.pending_open.is_some_and(|pending| {
        cursor_position(&state.table_rows, Some(pending.game_index)).is_none()
    }) {
        state.pending_open = None;
    }
}

/// The Played collection is a history until the user picks another order.
pub fn shows_latest_first(state: &RedesignState) -> bool {
    state.collection == RedesignCollection::Played && state.latest_first
}

/// Sort parent families by the chosen column while keeping each parent's
/// expanded clones immediately below it.
fn sort_table_rows(
    rows: &mut Vec<TableRow>,
    games: &[Game],
    searches: &[crate::models::GameSearch],
    column: SortColumn,
    direction: SortDirection,
) {
    let mut families: Vec<Vec<TableRow>> = Vec::new();
    for row in rows.drain(..) {
        if matches!(&row, TableRow::Clone { .. })
            && let Some(last) = families.last_mut()
        {
            last.push(row);
            continue;
        }
        families.push(vec![row]);
    }

    // Each family's key borrows the prepared texts, so sorting a full library
    // neither lowercases nor allocates.
    let fallback;
    let searches = if searches.len() == games.len() {
        searches
    } else {
        fallback = games
            .iter()
            .map(crate::models::GameSearch::new)
            .collect::<Vec<_>>();
        &fallback
    };
    let mut decorated: Vec<(Option<RowSortKey<'_>>, Vec<TableRow>)> =
        Vec::with_capacity(families.len());
    for family in families {
        let key = family.first().and_then(|row| {
            let index = row_index(row);
            let search = searches.get(index)?;
            row_game(games, row).map(|game| RowSortKey::new(game, search, column))
        });
        decorated.push((key, family));
    }
    decorated.sort_by(|(left, _), (right, _)| match (left, right) {
        (Some(left), Some(right)) => left
            .compare(right, column, direction)
            .then_with(|| left.title.cmp(right.title)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });

    for (_, family) in decorated {
        rows.extend(family);
    }
}

fn row_game<'a>(games: &'a [Game], row: &TableRow) -> Option<&'a Game> {
    let index = match row {
        TableRow::Parent { index, .. } | TableRow::Clone { index } => *index,
    };
    games.get(index)
}

fn rom_status_rank(status: crate::models::RomStatus) -> u8 {
    use crate::models::RomStatus;
    match status {
        RomStatus::Available => 0,
        RomStatus::Unknown => 1,
        RomStatus::Missing => 2,
        RomStatus::ChdMissing => 3,
        RomStatus::ChdRequired => 4,
        RomStatus::Incorrect => 5,
        RomStatus::Preliminary => 6,
        RomStatus::NotWorking => 7,
    }
}

struct RowSortKey<'a> {
    year: Option<u16>,
    rank: u8,
    text: &'a str,
    title: &'a str,
}

impl<'a> RowSortKey<'a> {
    fn new(game: &Game, search: &'a crate::models::GameSearch, column: SortColumn) -> Self {
        Self {
            year: if column == SortColumn::Year {
                game.year.trim().parse().ok()
            } else {
                None
            },
            rank: if column == SortColumn::Status {
                rom_status_rank(game.status)
            } else {
                0
            },
            text: match column {
                SortColumn::Manufacturer => search.manufacturer.as_str(),
                SortColumn::Category => search.category.as_str(),
                _ => "",
            },
            title: search.title.as_str(),
        }
    }

    fn compare(&self, other: &Self, column: SortColumn, direction: SortDirection) -> Ordering {
        let oriented = |ordering: Ordering| match direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        };
        match column {
            // Unknown years stay at the end in both directions.
            SortColumn::Year => match (self.year, other.year) {
                (Some(a), Some(b)) => oriented(a.cmp(&b)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            },
            SortColumn::Name => oriented(self.title.cmp(other.title)),
            SortColumn::Status => oriented(self.rank.cmp(&other.rank)),
            SortColumn::Manufacturer | SortColumn::Category => oriented(self.text.cmp(other.text)),
        }
    }
}

/// Keyboard movement through the table.
#[derive(Clone, Copy, Debug)]
pub enum CursorMove {
    By(isize),
    First,
    Last,
}

pub fn row_index(row: &TableRow) -> usize {
    match row {
        TableRow::Parent { index, .. } | TableRow::Clone { index } => *index,
    }
}

pub fn cursor_position(rows: &[TableRow], cursor: Option<usize>) -> Option<usize> {
    let cursor = cursor?;
    rows.iter().position(|row| row_index(row) == cursor)
}

/// The game reached from `cursor`. With nothing highlighted any step lands on
/// the first row.
pub fn moved_cursor(rows: &[TableRow], cursor: Option<usize>, step: CursorMove) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    let position = match (step, cursor_position(rows, cursor)) {
        (CursorMove::First, _) => 0,
        (CursorMove::Last, _) => last,
        (CursorMove::By(delta), Some(current)) => current.saturating_add_signed(delta).min(last),
        (CursorMove::By(_), None) => 0,
    };
    rows.get(position).map(row_index)
}

/// Left and right arrows: open or close a clone family, or jump to the parent.
pub fn fold_cursor(app: &MameApp, state: &mut RedesignState, expand: bool) {
    let Some(position) = cursor_position(&state.table_rows, state.cursor) else {
        return;
    };
    enum FoldTarget {
        Parent { index: usize, clone_count: usize },
        Clone,
    }
    let target = match &state.table_rows[position] {
        TableRow::Parent { index, clone_count } => FoldTarget::Parent {
            index: *index,
            clone_count: *clone_count,
        },
        TableRow::Clone { .. } => FoldTarget::Clone,
    };
    match target {
        FoldTarget::Parent { index, clone_count } if clone_count > 0 => {
            if let Some(game) = app.games.get(index) {
                let changed = if expand {
                    state.expanded_parents.insert(game.name.clone())
                } else {
                    state.expanded_parents.remove(&game.name)
                };
                if changed {
                    state.mark_table_dirty();
                }
            }
        }
        FoldTarget::Clone if !expand => {
            state.cursor = state.table_rows[..position]
                .iter()
                .rev()
                .find(|row| matches!(row, TableRow::Parent { .. }))
                .map(row_index);
            state.scroll_to_cursor = true;
        }
        _ => {}
    }
}

/// Column title that sorts on click and reverses on a second click.
fn draw_sort_header(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    column: TableColumn,
) {
    let sort = match column {
        TableColumn::Title => SortColumn::Name,
        TableColumn::Manufacturer => SortColumn::Manufacturer,
        TableColumn::Year => SortColumn::Year,
        TableColumn::Status => SortColumn::Status,
        _ => {
            ui.label(heading_style(column.heading()));
            return;
        }
    };
    let active = app.config.sort_column == sort && !shows_latest_first(state);
    let ascending = app.config.sort_direction == SortDirection::Ascending;
    let arrow = match (active, ascending) {
        (false, _) => "",
        (true, true) => " ↑",
        (true, false) => " ↓",
    };
    let text = format!("{}{arrow}", column.heading());
    let color = if active {
        RedesignTokens::ACCENT()
    } else {
        RedesignTokens::TEXT_MUTED()
    };
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        text,
        fonts::semibold(12.0),
        if response.hovered() {
            RedesignTokens::TEXT_BRIGHT()
        } else {
            color
        },
    );
    if response.on_hover_text(tr!("Sort by this column")).clicked() {
        app.config.sort_column = sort;
        app.config.sort_direction = if active && ascending {
            SortDirection::Descending
        } else {
            SortDirection::Ascending
        };
        state.latest_first = false;
        state.mark_table_dirty();
        app.save_config();
    }
}

/// The parents that a collection lists. A clone whose parent is not among them,
/// because it is missing or left out by `shown`, gets a row of its own.
/// The names and genres of the games that have rows of their own. A few
/// versions are of another genre than their parent: held by it, they would be
/// missing from their own genre.
pub(super) fn parents_in_collection<'a>(
    games: &'a [Game],
    collection: RedesignCollection,
    shown: &dyn Fn(&Game) -> bool,
) -> HashSet<(&'a str, &'a str)> {
    games
        .iter()
        .filter(|game| !game.is_clone && collection.matches_status(game.status) && shown(game))
        .map(|game| (game.name.as_str(), game.genre()))
        .collect()
}

/// `shown` holds the switches that leave out whole kinds of machines, unlike
/// `filtered`, which is also narrowed by a search, a maker or a genre.
fn build_table_rows(
    games: &[Game],
    filtered: &[usize],
    expanded_parents: &HashSet<String>,
    collection: RedesignCollection,
    shown: &dyn Fn(&Game) -> bool,
) -> Vec<TableRow> {
    let parents = parents_in_collection(games, collection, shown);
    let mut clones_by_parent: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (idx, game) in games.iter().enumerate() {
        if game.is_clone
            && collection.matches_status(game.status)
            && shown(game)
            && let Some(parent) = game.parent.as_deref()
        {
            clones_by_parent
                .entry((parent, game.genre()))
                .or_default()
                .push(idx);
        }
    }

    let personal = collection.is_personal();
    // A clone that was starred or played is what the user looks for, so it is
    // listed by itself unless its parent is there to hold it.
    let listed: HashSet<&str> = if personal {
        filtered
            .iter()
            .filter_map(|&idx| games.get(idx))
            .map(|game| game.name.as_str())
            .collect()
    } else {
        HashSet::new()
    };

    let mut rows = Vec::with_capacity(filtered.len());
    for &idx in filtered {
        let Some(game) = games.get(idx) else {
            continue;
        };
        if !collection.matches_status(game.status) || !shown(game) {
            continue;
        }
        if game.is_clone {
            // Keep a matching clone in reach when its parent is not in the
            // collection, such as a set whose parent lacks its CHD, without
            // promoting ordinary facet and search matches.
            if game.parent.as_deref().is_none_or(|parent| {
                !parents.contains(&(parent, game.genre())) || (personal && !listed.contains(parent))
            }) {
                rows.push(TableRow::Parent {
                    index: idx,
                    clone_count: 0,
                });
            }
            continue;
        }
        let clone_count = clones_by_parent
            .get(&(game.name.as_str(), game.genre()))
            .map(Vec::len)
            .unwrap_or(0);
        rows.push(TableRow::Parent {
            index: idx,
            clone_count,
        });
        if expanded_parents.contains(game.name.as_str())
            && let Some(clones) = clones_by_parent.get(&(game.name.as_str(), game.genre()))
        {
            for &clone_idx in clones {
                rows.push(TableRow::Clone { index: clone_idx });
            }
        }
    }
    rows
}

#[derive(Clone, Copy)]
struct RowMeta {
    game_index: usize,
    is_clone: bool,
    clone_count: usize,
}

impl RowMeta {
    fn from_row(row: &TableRow) -> Self {
        match row {
            TableRow::Parent { index, clone_count } => Self {
                game_index: *index,
                is_clone: false,
                clone_count: *clone_count,
            },
            TableRow::Clone { index } => Self {
                game_index: *index,
                is_clone: true,
                clone_count: 0,
            },
        }
    }
}

#[expect(clippy::too_many_arguments)]
fn draw_table_row(
    row: &mut egui_extras::TableRow<'_, '_>,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    meta: RowMeta,
    columns: &[TableColumn],
    hover_painter: &egui::Painter,
    hover_shape: egui::layers::ShapeIdx,
    row_x_range: egui::Rangef,
) {
    let config = &app.config;
    let icons = &mut app.icons;
    let Some(game) = app.games.get(meta.game_index) else {
        return;
    };
    let is_favorite = config.favorite_games.contains(&game.name);
    let mut suppress_row_open = false;
    let mut interactive_child_hovered = false;

    for &column in columns {
        match column {
            TableColumn::Expand => row.col(|ui| {
                let (hovered, clicked) = expand_cell(
                    ui,
                    state,
                    &game.name,
                    !meta.is_clone && meta.clone_count > 0,
                );
                interactive_child_hovered |= hovered;
                suppress_row_open |= clicked;
            }),
            TableColumn::Star => row.col(|ui| {
                let (hovered, clicked) =
                    favorite_cell(ui, action, &game.name, meta.is_clone, is_favorite);
                interactive_child_hovered |= hovered;
                suppress_row_open |= clicked;
            }),
            TableColumn::Icon => row.col(|ui| {
                let texture = row_icon_texture(ui, icons, config, state, game);
                draw_icon_box(ui, texture, game, meta.is_clone);
            }),
            TableColumn::Title => row.col(|ui| {
                title_cell(ui, game, meta.is_clone, meta.clone_count);
            }),
            TableColumn::Manufacturer => row.col(|ui| {
                truncated_label(
                    ui,
                    egui::RichText::new(&game.manufacturer)
                        .font(fonts::regular(12.0))
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
            }),
            TableColumn::Year => row.col(|ui| {
                truncated_label(
                    ui,
                    egui::RichText::new(&game.year)
                        .font(fonts::regular(12.0))
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
            }),
            TableColumn::Set => row.col(|ui| {
                truncated_label(
                    ui,
                    egui::RichText::new(&game.name)
                        .monospace()
                        .size(12.0)
                        .color(RedesignTokens::TEXT_MUTED()),
                );
            }),
            TableColumn::Status => row.col(|ui| status_cell(ui, game)),
        };
    }

    let row_response = row.response();
    let row_selected =
        state.selected_games.contains(&meta.game_index) || state.cursor == Some(meta.game_index);
    if row_selected {
        hover_painter.set(
            hover_shape,
            egui::Shape::rect_filled(
                table_row_background_rect(row_response.rect, row_x_range),
                egui::CornerRadius::ZERO,
                RedesignTokens::BG_RAISED(),
            ),
        );
        let stripe = egui::Rect::from_min_max(
            egui::pos2(row_x_range.min, row_response.rect.top() + 3.0),
            egui::pos2(row_x_range.min + 3.0, row_response.rect.bottom() - 3.0),
        );
        hover_painter.rect_filled(
            stripe,
            egui::CornerRadius::same(1),
            RedesignTokens::ACCENT(),
        );
    } else if row_response.hovered() || interactive_child_hovered {
        hover_painter.set(
            hover_shape,
            egui::Shape::rect_filled(
                table_row_background_rect(row_response.rect, row_x_range),
                egui::CornerRadius::ZERO,
                RedesignTokens::BG_ROW_HOVER(),
            ),
        );
    }
    hover_painter.hline(
        row_x_range,
        row_response.rect.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, RedesignTokens::ROW_DIVIDER()),
    );
    handle_game_click(
        &row_response,
        state,
        action,
        meta.game_index,
        suppress_row_open,
    );
    row_response.context_menu(|ui| {
        show_game_context_menu(ui, meta.game_index, game, is_favorite, action);
    });
}

fn expand_cell(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    game_name: &str,
    expandable: bool,
) -> (bool, bool) {
    if !expandable {
        return (false, false);
    }
    let expanded = state.expanded_parents.contains(game_name);
    let chevron = if expanded { "▾" } else { "▸" };
    let response = centered_glyph(
        ui,
        chevron,
        fonts::regular(14.0),
        RedesignTokens::TEXT_MUTED(),
    );
    let hovered = response.hovered();
    if response.clicked() {
        if expanded {
            state.expanded_parents.remove(game_name);
        } else {
            state.expanded_parents.insert(game_name.to_owned());
        }
        state.mark_table_dirty();
        (hovered, true)
    } else {
        (hovered, false)
    }
}

fn favorite_cell(
    ui: &mut egui::Ui,
    action: &mut LibraryAction,
    game_name: &str,
    is_clone: bool,
    is_favorite: bool,
) -> (bool, bool) {
    if is_clone {
        return (false, false);
    }
    let star = if is_favorite { "★" } else { "☆" };
    let color = if is_favorite {
        RedesignTokens::ACCENT()
    } else {
        RedesignTokens::STAR_INACTIVE()
    };
    let response = centered_glyph(ui, star, fonts::regular(14.0), color);
    let hovered = response.hovered();
    if response.clicked() {
        action.toggle_favorite = Some(game_name.to_owned());
        (hovered, true)
    } else {
        (hovered, false)
    }
}

fn title_cell(ui: &mut egui::Ui, game: &Game, is_clone: bool, clone_count: usize) {
    let color = if is_clone {
        RedesignTokens::TEXT_SECONDARY()
    } else {
        RedesignTokens::TEXT_PRIMARY()
    };
    let mut job = egui::text::LayoutJob::default();
    let mut add = |text: &str, font, color| {
        job.append(text, 0.0, egui::TextFormat::simple(font, color));
    };
    if is_clone {
        add("↳ ", fonts::semibold(13.5), RedesignTokens::TEXT_MUTED());
    }
    add(&game.description, fonts::semibold(13.5), color);
    if clone_count > 0 {
        add(
            &format!("   +{clone_count}"),
            fonts::bold(11.5),
            RedesignTokens::TEXT_MUTED(),
        );
    }
    truncated_label(ui, job);
}

fn status_cell(ui: &mut egui::Ui, game: &Game) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.set_max_width(ui.available_width());
        status_dot(ui, RedesignTokens::status_color(game.status));
        // "Ready" on every line would only be noise.
        if game.status != crate::models::RomStatus::Available {
            truncated_label(
                ui,
                egui::RichText::new(RedesignTokens::status_label(game.status))
                    .font(fonts::regular(12.0))
                    .color(RedesignTokens::status_color(game.status)),
            );
        }
    });
}

/// Clicks on a game, the same in the table and in the picture grid.
/// `suppress` is set when a button inside it took the click.
pub fn handle_game_click(
    response: &egui::Response,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    index: usize,
    suppress: bool,
) {
    if response.secondary_clicked() || suppress {
        state.pending_open = None;
    }
    if suppress {
        return;
    }
    let modifiers = response.ctx.input(|i| i.modifiers);
    let extend_selection = modifiers.command || modifiers.shift;
    if response.double_clicked() && !extend_selection {
        // A double click launches the game. It must win over the delayed
        // single-click navigation queued by the first click.
        state.pending_open = None;
        state.cursor = Some(index);
        action.play = Some(index);
        return;
    }
    if !response.clicked() {
        return;
    }
    state.pending_open = None;
    if extend_selection {
        // The highlighted game belongs to the selection being started.
        if state.preview_visible
            && state.selected_games.is_empty()
            && let Some(cursor) = state.cursor
            && cursor != index
        {
            state.selected_games.insert(cursor);
            state.selection_anchor = Some(cursor);
        }
        state.cursor = Some(index);
        apply_selection_click(state, index, modifiers.shift);
        return;
    }
    // A plain click exits multi-selection.
    state.selected_games.clear();
    state.selection_anchor = None;
    state.cursor = Some(index);
    if state.preview_visible {
        return;
    }
    // Without the side panel it opens the game's page, after the double-click
    // window has passed.
    let deadline = response.ctx.input(|i| i.time) + SINGLE_CLICK_OPEN_DELAY;
    let click_pos = response
        .interact_pointer_pos()
        .unwrap_or_else(|| response.rect.center());
    state.pending_open = Some(PendingOpen {
        game_index: index,
        deadline,
        click_pos,
    });
    response
        .ctx
        .request_repaint_after(std::time::Duration::from_secs_f64(SINGLE_CLICK_OPEN_DELAY));
}

fn apply_selection_click(state: &mut RedesignState, index: usize, shift: bool) {
    if shift && let Some(anchor) = state.selection_anchor {
        let anchor_pos = state
            .table_rows
            .iter()
            .position(|row| row_index(row) == anchor);
        let clicked_pos = state
            .table_rows
            .iter()
            .position(|row| row_index(row) == index);
        if let (Some(anchor_pos), Some(clicked_pos)) = (anchor_pos, clicked_pos) {
            let (start, end) = if anchor_pos <= clicked_pos {
                (anchor_pos, clicked_pos)
            } else {
                (clicked_pos, anchor_pos)
            };
            let rows = &state.table_rows;
            let selected = &mut state.selected_games;
            for row in &rows[start..=end] {
                selected.insert(row_index(row));
            }
            return;
        }
    }
    if !state.selected_games.remove(&index) {
        state.selected_games.insert(index);
    }
    state.selection_anchor = Some(index);
}

pub fn show_game_context_menu(
    ui: &mut egui::Ui,
    game_index: usize,
    game: &Game,
    is_favorite: bool,
    action: &mut LibraryAction,
) {
    ui.set_min_width(220.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(&game.description)
                .font(fonts::semibold(12.5))
                .color(RedesignTokens::TEXT_BRIGHT()),
        )
        .wrap(),
    );
    ui.label(
        egui::RichText::new(format!("{} · {}", game.manufacturer, game.year))
            .size(11.0)
            .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.separator();

    if menu_entry(ui, tr!("▶ Play")).clicked() {
        action.play = Some(game_index);
        ui.close();
    }
    if menu_entry(ui, tr!("Open details")).clicked() {
        action.open_detail = Some(game_index);
        ui.close();
    }

    ui.separator();
    section_header(ui, tr!("Options for this game"));
    ui.add_space(2.0);
    for (label, tab) in [
        (tr!("Controls…"), PropertiesTab::OSDOptions),
        (tr!("Sound…"), PropertiesTab::Sound),
        (tr!("Display…"), PropertiesTab::Display),
        (tr!("Speed & sync…"), PropertiesTab::Screen),
        (tr!("All game options…"), PropertiesTab::Display),
    ] {
        if menu_entry(ui, label).clicked() {
            action.open_properties = Some((game_index, tab));
            ui.close();
        }
    }

    ui.separator();
    let favorite_label = if is_favorite {
        tr!("Remove from favorites")
    } else {
        tr!("Add to favorites")
    };
    if menu_entry(ui, favorite_label).clicked() {
        action.toggle_favorite = Some(game.name.clone());
        ui.close();
    }
    if menu_entry(ui, tr!("Verify ROM")).clicked() {
        action.verify = Some(game_index);
        ui.close();
    }
    if game.status == crate::models::RomStatus::Available
        && menu_entry(ui, tr!("Make a video")).clicked()
    {
        action.make_video = Some(game_index);
        ui.close();
    }
}

fn menu_entry(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let width = ui.available_width().max(204.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(RedesignTokens::RADIUS_MD),
            RedesignTokens::BG_HOVER(),
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        fonts::regular(12.5),
        if response.hovered() {
            RedesignTokens::TEXT_BRIGHT()
        } else {
            RedesignTokens::TEXT_PRIMARY()
        },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn row_icon_texture(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    config: &AppConfig,
    state: &mut RedesignState,
    game: &Game,
) -> Option<egui::TextureHandle> {
    if !config.show_rom_icons {
        return None;
    }
    // Something else stands in the row until the icon is there, or for good if
    // the game has none.
    if let Some(icon) = icons.get(ui.ctx(), config, &game.name) {
        return Some(icon);
    }
    fallback_thumbnail(ui.ctx(), state, game, config)
}

/// A picture in place of an icon: of the game in play, its title or its
/// marquee, and of each the one of the parent if the game has none.
fn fallback_thumbnail(
    ctx: &egui::Context,
    state: &mut RedesignState,
    game: &Game,
    config: &AppConfig,
) -> Option<egui::TextureHandle> {
    use ArtworkType::{Marquee, Screenshot, Title};
    let art = &mut state.artwork_loader;
    let parent = game.parent.as_ref().filter(|parent| **parent != game.name);
    for kind in [Screenshot, Title, Marquee] {
        for name in std::iter::once(&game.name).chain(parent) {
            let picture = art.load_artwork(ctx, name, kind, config);
            // Nothing else is looked for as long as it may still come.
            if picture.is_some() || art.is_loading(name, kind) {
                return picture;
            }
        }
    }
    None
}

fn draw_icon_box(
    ui: &mut egui::Ui,
    texture: Option<egui::TextureHandle>,
    game: &Game,
    is_clone: bool,
) {
    const SIDE: f32 = 32.0;
    let (_, place) = ui.allocate_space(egui::Vec2::splat(SIDE));
    let painter = ui.painter();
    let opacity = if is_clone { 0.45 } else { 1.0 };
    let fill = |color: egui::Color32| {
        let color = color.gamma_multiply(opacity);
        painter.rect_filled(place, RedesignTokens::RADIUS_MD, color);
    };
    if let Some(texture) = texture {
        fill(RedesignTokens::BG_RAISED());
        let inside = place.shrink(2.0);
        paint_picture(painter, inside, &texture, Fit::Contain, 0, opacity);
    } else {
        fill(RedesignTokens::BG_SURFACE());
        let (middle, center) = (place.center(), egui::Align2::CENTER_CENTER);
        let color = RedesignTokens::TEXT_FAINT().gamma_multiply(opacity);
        let symbol = genre_symbol(game.genre());
        painter.text(middle, center, symbol, fonts::regular(16.0), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FilterSettings, RomStatus};
    use crate::testing::game;
    use crate::ui::panels::GameIndexManager;

    const SCROLLBAR: f32 = 16.0;

    fn parent_row(index: usize, clone_count: usize) -> TableRow {
        TableRow::Parent { index, clone_count }
    }

    fn clone_row(index: usize) -> TableRow {
        TableRow::Clone { index }
    }

    fn expanded(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    fn clone_of(name: &str, title: &str, maker: &str, year: &str, parent: &str) -> Game {
        let mut clone = game(name, title, maker, year);
        clone.parent = Some(parent.to_string());
        clone.is_clone = true;
        clone
    }

    fn build_rows(
        games: &[Game],
        filtered: &[usize],
        expanded: &HashSet<String>,
        collection: RedesignCollection,
        hide_romless: bool,
    ) -> Vec<TableRow> {
        build_table_rows(games, filtered, expanded, collection, &|game| {
            !hide_romless || game.requires_roms
        })
    }

    fn sorted_rows(
        games: &[Game],
        filtered: &[usize],
        expanded: &HashSet<String>,
        column: SortColumn,
        direction: SortDirection,
    ) -> Vec<TableRow> {
        let mut rows = build_rows(
            games,
            filtered,
            expanded,
            RedesignCollection::AllGames,
            true,
        );
        let searches: Vec<_> = games.iter().map(crate::models::GameSearch::new).collect();
        sort_table_rows(&mut rows, games, &searches, column, direction);
        rows
    }

    fn filtered_games(games: &[Game], filters: &FilterSettings) -> Vec<usize> {
        let searches: Vec<_> = games.iter().map(crate::models::GameSearch::new).collect();
        let mut manager = GameIndexManager::new();
        manager.update_filtered_games_cache(games, &searches, filters);
        manager.get_filtered_games().to_vec()
    }

    #[test]
    fn a_smaller_window_has_fewer_columns() {
        for (width, mode) in [
            (2000.0, TableMode::Full),
            (588.0, TableMode::Full),
            (587.0, TableMode::Compact),
            (423.0, TableMode::NarrowWithIcon),
            (333.0, TableMode::Narrow),
            (0.0, TableMode::Narrow),
        ] {
            assert_eq!(TableMode::that_fits(width, SCROLLBAR), mode, "{width}");
        }
    }

    #[test]
    fn columns_fill_the_window_and_titles_get_the_most() {
        for width in [40.0, 250.0, 360.0, 500.0, 900.0, 3000.0] {
            let mode = TableMode::that_fits(width, SCROLLBAR);
            for hidden in [
                None,
                Some(TableColumn::Manufacturer),
                Some(TableColumn::Set),
            ] {
                let columns = mode.columns().iter().copied();
                let columns: Vec<_> = columns.filter(|one| Some(*one) != hidden).collect();
                let content = table_content_width(width, columns.len(), SCROLLBAR);
                let widths = mode.widths(&columns, content);
                let sum: f32 = widths.iter().sum();
                assert!((sum - content).abs() < 0.01, "{width}: {sum} of {content}");
                for (column, width) in columns.iter().zip(&widths) {
                    let title = widths[columns.iter().position(|one| one.share() == 4.0).unwrap()];
                    assert!(*width <= title, "{column:?}");
                    assert!(*column != TableColumn::Manufacturer || *width <= WIDEST_MAKER);
                }
            }
        }
    }

    #[test]
    fn the_color_of_a_row_reaches_the_edges_of_the_table() {
        let height = RedesignTokens::ROW_HEIGHT;
        let cells = egui::Rect::from_x_y_ranges(24.0..=224.0, 50.0..=50.0 + height);
        let colored = table_row_background_rect(cells, egui::Rangef::new(8.0, 248.0));
        assert_eq!(colored.x_range(), egui::Rangef::new(8.0, 248.0));
        assert_eq!(colored.y_range(), cells.y_range());
    }

    #[test]
    fn sorting_by_year_keeps_clones_below_their_parent_and_unknown_years_last() {
        let mut games = vec![
            game("older_parent", "older_parent", "Sega", "1985"),
            clone_of("older_clone", "older_clone", "Sega", "1986", "older_parent"),
            game("newer_parent", "newer_parent", "Capcom", "1991"),
            game("unknown_parent", "unknown_parent", "Taito", "????"),
        ];
        let filtered = [0, 1, 2, 3];
        let parent_expanded = expanded(&["older_parent"]);

        let ascending = sorted_rows(
            &games,
            &filtered,
            &parent_expanded,
            SortColumn::Year,
            SortDirection::Ascending,
        );
        assert_eq!(
            ascending,
            vec![
                parent_row(0, 1),
                clone_row(1),
                parent_row(2, 0),
                parent_row(3, 0),
            ]
        );

        let descending = sorted_rows(
            &games,
            &filtered,
            &parent_expanded,
            SortColumn::Year,
            SortDirection::Descending,
        );
        assert_eq!(
            descending,
            vec![
                parent_row(2, 0),
                parent_row(0, 1),
                clone_row(1),
                parent_row(3, 0),
            ]
        );

        // Unknown years never jump to the front, even in descending order.
        games[3].year = "19??".into();
        let with_unknown = sorted_rows(
            &games,
            &filtered,
            &HashSet::new(),
            SortColumn::Year,
            SortDirection::Descending,
        );
        assert_eq!(with_unknown.last(), Some(&parent_row(3, 0)));
    }

    #[test]
    fn sorting_by_title_descending_is_case_insensitive() {
        let games = vec![
            game("alpha", "alpha", "Test", "1990"),
            game("beta", "Beta", "Test", "1990"),
            game("gamma", "Gamma", "Test", "1990"),
        ];

        let rows = sorted_rows(
            &games,
            &[0, 1, 2],
            &HashSet::new(),
            SortColumn::Name,
            SortDirection::Descending,
        );
        assert_eq!(
            rows,
            vec![parent_row(2, 0), parent_row(1, 0), parent_row(0, 0)]
        );
    }

    #[test]
    fn matching_parent_keeps_all_clones_and_clone_match_is_not_promoted() {
        let games = vec![
            game("parent", "parent", "Capcom", "1989"),
            clone_of("clone", "clone", "Bootleg", "1991", "parent"),
        ];
        let expanded = expanded(&["parent"]);

        assert_eq!(
            build_rows(&games, &[0], &expanded, RedesignCollection::AllGames, true),
            vec![parent_row(0, 1), clone_row(1)]
        );
        assert!(build_rows(&games, &[1], &expanded, RedesignCollection::AllGames, true).is_empty());
    }

    #[test]
    fn expansion_never_reintroduces_romless_parents_or_clones() {
        let mut games = vec![
            game("media_parent", "media_parent", "Test", "1990"),
            clone_of(
                "romless_clone",
                "romless_clone",
                "Test",
                "1990",
                "media_parent",
            ),
            clone_of("media_clone", "media_clone", "Test", "1990", "media_parent"),
            game("romless_parent", "romless_parent", "Test", "1990"),
            clone_of(
                "dependent_clone",
                "dependent_clone",
                "Test",
                "1990",
                "romless_parent",
            ),
        ];
        games[1].requires_roms = false;
        games[3].requires_roms = false;
        let expanded = expanded(&["media_parent", "romless_parent"]);
        // Defend even against a stale pre-filtered list containing every row.
        let filtered = [0, 1, 2, 3, 4];

        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &expanded,
                RedesignCollection::AllGames,
                true,
            ),
            vec![parent_row(0, 1), clone_row(2), parent_row(4, 0),]
        );
        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &expanded,
                RedesignCollection::AllGames,
                false,
            ),
            vec![
                parent_row(0, 2),
                clone_row(1),
                clone_row(2),
                parent_row(3, 1),
                clone_row(4),
            ]
        );
    }

    #[test]
    fn required_clone_is_standalone_only_when_its_romless_parent_is_hidden() {
        let mut games = vec![
            game("famicom", "famicom", "Nintendo", "1983"),
            clone_of("fds", "fds", "Nintendo", "1986", "famicom"),
            game("regular_parent", "regular_parent", "Other", "1990"),
            clone_of(
                "regular_clone",
                "regular_clone",
                "Nintendo",
                "1991",
                "regular_parent",
            ),
        ];
        games[0].requires_roms = false;
        let expanded = expanded(&["famicom"]);

        // Both clones can match a query/manufacturer facet. Only the one whose
        // parent is excluded by the ROM requirement gets a standalone row.
        assert_eq!(
            build_rows(
                &games,
                &[1, 3],
                &expanded,
                RedesignCollection::AllGames,
                true,
            ),
            vec![parent_row(1, 0)]
        );
        assert!(
            build_rows(
                &games,
                &[1, 3],
                &expanded,
                RedesignCollection::AllGames,
                false,
            )
            .is_empty()
        );
        assert_eq!(
            build_rows(
                &games,
                &[0, 1],
                &expanded,
                RedesignCollection::AllGames,
                false,
            ),
            vec![parent_row(0, 1), clone_row(1)]
        );
        assert_eq!(
            build_rows(
                &games,
                &[0, 1],
                &expanded,
                RedesignCollection::AllGames,
                true,
            ),
            vec![parent_row(1, 0)]
        );
    }

    #[test]
    fn a_game_counts_only_the_clones_that_its_collection_holds() {
        let mut games = vec![
            game("88games", "'88 Games", "Konami", "1988"),
            clone_of("konami88", "Konami '88", "Konami", "1988", "88games"),
        ];
        games[0].status = RomStatus::Available;
        games[1].status = RomStatus::Missing;
        let rows =
            |collection| build_table_rows(&games, &[0, 1], &HashSet::new(), collection, &|_| true);

        assert_eq!(rows(RedesignCollection::Available), vec![parent_row(0, 0)]);
        assert_eq!(rows(RedesignCollection::AllGames), vec![parent_row(0, 1)]);
    }

    #[test]
    fn a_clone_gets_its_own_row_when_its_parent_is_not_in_the_collection() {
        let mut games = vec![
            game("dlair", "dlair", "Cinematronics", "1983"),
            clone_of("dleuro", "dleuro", "Atari", "1983", "dlair"),
            game("unkpacg", "unkpacg", "Unknown", "199?"),
            clone_of("unkpacgc", "unkpacgc", "Unknown", "199?", "unkpacg"),
        ];
        for game in &mut games {
            game.status = RomStatus::Available;
        }
        games[0].status = RomStatus::ChdMissing;
        games[2].category = "Gambling / Cards".into();
        games[3].category = "Maze / Collect".into();
        let rows = |collection| {
            build_table_rows(
                &games,
                &[0, 1, 2, 3],
                &HashSet::new(),
                collection,
                &|game| !game.is_gambling(),
            )
        };

        assert_eq!(
            rows(RedesignCollection::Available),
            vec![parent_row(1, 0), parent_row(3, 0)]
        );
        assert_eq!(
            rows(RedesignCollection::AllGames),
            vec![parent_row(0, 1), parent_row(3, 0)]
        );
    }

    #[test]
    fn manufacturer_and_year_filter_parent_families_end_to_end() {
        let games = vec![
            game("capcom_parent", "capcom_parent", "Capcom", "1989"),
            clone_of(
                "bootleg_clone",
                "bootleg_clone",
                "Bootleg",
                "1991",
                "capcom_parent",
            ),
            game("sega_parent", "sega_parent", "Sega", "1991"),
            clone_of(
                "capcom_clone",
                "capcom_clone",
                "Capcom",
                "1989",
                "sega_parent",
            ),
        ];
        let mut filters = FilterSettings {
            year_from: "1980".to_string(),
            year_to: "1989".to_string(),
            ..FilterSettings::default()
        };
        filters.selected_manufacturers.insert("Capcom".to_string());

        let filtered = filtered_games(&games, &filters);
        // The core predicate also matches capcom_clone, but a clone-only match
        // must not promote its non-matching Sega parent into the redesign table.
        assert_eq!(filtered, vec![0, 3]);
        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &expanded(&["capcom_parent"]),
                RedesignCollection::AllGames,
                true,
            ),
            vec![parent_row(0, 1), clone_row(1)]
        );
    }

    #[test]
    fn a_search_that_only_matches_a_clone_does_not_list_its_family() {
        let games = vec![
            game("bublbobl", "bublbobl", "Taito", "1986"),
            clone_of("bublcave", "bublcave", "bootleg", "2012", "bublbobl"),
            game("ddonpach", "ddonpach", "Cave", "1997"),
            clone_of("ddonpachj", "ddonpachj", "Cave", "1997", "ddonpach"),
        ];
        let filters = FilterSettings {
            search_text: "cave".to_string(),
            ..FilterSettings::default()
        };

        let filtered = filtered_games(&games, &filters);
        // The search itself finds the clone by its set name. The table lists
        // families by their parent, and that clone's parent does not match,
        // so today it is not shown: a known limit of searching here.
        assert_eq!(filtered, vec![1, 2, 3]);
        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &HashSet::new(),
                RedesignCollection::AllGames,
                true,
            ),
            vec![parent_row(2, 1)]
        );
    }

    #[test]
    fn missing_and_issue_rows_follow_the_sidebar_status_predicates() {
        let mut games = vec![
            game("missing", "missing", "Test", "1980"),
            game("chd_missing", "chd_missing", "Test", "1981"),
            game("chd_required", "chd_required", "Test", "1982"),
            game("available", "available", "Test", "1983"),
        ];
        games[0].status = RomStatus::Missing;
        games[1].status = RomStatus::ChdMissing;
        games[2].status = RomStatus::ChdRequired;
        let filtered = [0, 1, 2, 3];

        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &HashSet::new(),
                RedesignCollection::Missing,
                true,
            ),
            vec![parent_row(0, 0)]
        );
        assert_eq!(
            build_rows(
                &games,
                &filtered,
                &HashSet::new(),
                RedesignCollection::Issues,
                true,
            ),
            vec![parent_row(1, 0), parent_row(2, 0)]
        );
    }

    #[test]
    fn visible_count_includes_collapsed_clones_and_ignores_expanded_duplicates() {
        let collapsed = vec![parent_row(0, 2), parent_row(3, 0)];
        assert_eq!(count_titles(&collapsed).versions, 4);

        let expanded = vec![
            parent_row(0, 2),
            clone_row(1),
            clone_row(2),
            parent_row(3, 0),
        ];
        assert_eq!(count_titles(&expanded).versions, 4);

        // A clone-only match that the table does not represent adds no count.
        let clone_family = vec![parent_row(2, 1)];
        assert_eq!(count_titles(&clone_family).versions, 2);
        assert_eq!(count_titles(&collapsed).titles, 2);
        assert_eq!(count_titles(&[]), TitleCount::default());
    }

    #[test]
    fn latest_first_order_keeps_expanded_clones_under_their_parent() {
        let mut rows = vec![
            parent_row(0, 1),
            clone_row(1),
            parent_row(2, 0),
            parent_row(3, 0),
        ];
        let stamps = {
            let mut stamps = HashMap::new();
            stamps.insert(0, "2025-01-02T00:00:00Z");
            stamps.insert(2, "2025-03-04T00:00:00Z");
            stamps
        };
        sort_table_rows_by_last_played(&mut rows, |index| stamps.get(&index).copied());

        assert_eq!(
            rows,
            vec![
                parent_row(2, 0),
                parent_row(0, 1),
                clone_row(1),
                parent_row(3, 0),
            ]
        );
    }

    #[test]
    fn rebuilding_rows_drops_stale_selection_cursor_and_pending_open() {
        let mut state = RedesignState::default();
        state.table_rows = vec![parent_row(4, 0), parent_row(7, 0)];
        state.selected_games.insert(4);
        state.selected_games.insert(9);
        state.selection_anchor = Some(9);
        state.cursor = Some(9);
        state.pending_open = Some(PendingOpen {
            game_index: 9,
            deadline: 1.0,
            click_pos: egui::pos2(1.0, 1.0),
        });

        sanitize_table_selection(&mut state);

        assert_eq!(state.selected_games, HashSet::from([4]));
        assert_eq!(state.selection_anchor, None);
        assert_eq!(state.cursor, None);
        assert!(state.pending_open.is_none());

        state.cursor = Some(7);
        state.pending_open = Some(PendingOpen {
            game_index: 7,
            deadline: 1.0,
            click_pos: egui::pos2(1.0, 1.0),
        });
        sanitize_table_selection(&mut state);
        assert_eq!(state.cursor, Some(7));
        assert_eq!(
            state.pending_open.map(|pending| pending.game_index),
            Some(7)
        );
    }

    #[test]
    fn suppressed_child_click_cancels_queued_navigation() {
        let ctx = egui::Context::default();
        let mut state = RedesignState::default();
        state.pending_open = Some(PendingOpen {
            game_index: 1,
            deadline: 1.0,
            click_pos: egui::pos2(10.0, 10.0),
        });
        let mut action = LibraryAction::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = ui.allocate_response(egui::vec2(10.0, 10.0), egui::Sense::click());
                handle_game_click(&response, &mut state, &mut action, 1, true);
            });
        });
        assert!(state.pending_open.is_none());
    }

    #[test]
    fn cursor_moves_stay_inside_the_table() {
        let rows = vec![parent_row(7, 1), clone_row(3), parent_row(9, 0)];

        assert_eq!(moved_cursor(&rows, None, CursorMove::By(1)), Some(7));
        assert_eq!(moved_cursor(&rows, Some(7), CursorMove::By(1)), Some(3));
        assert_eq!(moved_cursor(&rows, Some(7), CursorMove::By(-1)), Some(7));
        assert_eq!(moved_cursor(&rows, Some(3), CursorMove::By(10)), Some(9));
        assert_eq!(moved_cursor(&rows, Some(9), CursorMove::First), Some(7));
        assert_eq!(moved_cursor(&rows, Some(7), CursorMove::Last), Some(9));
        assert_eq!(moved_cursor(&[], Some(7), CursorMove::By(1)), None);
    }
}
