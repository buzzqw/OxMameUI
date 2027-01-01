//! The library as pictures: one tile per game, drawn only while in view.

use super::super::fonts;
use super::super::state::{RedesignState, TableRow};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{Fit, paint_picture};
use super::detail::{any_artwork_loading, game_color, load_game_artwork};
use super::library::LibraryAction;
use super::library_table::{
    cursor_position, handle_game_click, ready_or_message, row_index, show_game_context_menu,
};
use crate::app::MameApp;
use crate::models::{Game, RomStatus, TileArt};
use crate::tr;
use crate::ui::panels::artwork_loader::ArtworkType;
use eframe::egui;

/// Smallest and largest picture the size slider gives.
pub const TILE_WIDTHS: std::ops::RangeInclusive<f32> = 130.0..=360.0;
pub const GAP: f32 = 16.0;
const MARGIN: f32 = 16.0;
pub const CAPTION: f32 = 46.0;
const SCROLL_BAR: f32 = 12.0;

/// Pictures that can stand for a game, best first.
pub fn tile_types(art: TileArt) -> &'static [ArtworkType] {
    match art {
        TileArt::Screen => &[ArtworkType::Screenshot, ArtworkType::Title],
        TileArt::Title => &[ArtworkType::Title, ArtworkType::Screenshot],
        TileArt::Flyer => &[
            ArtworkType::Flyer,
            ArtworkType::Title,
            ArtworkType::Screenshot,
        ],
    }
}

pub fn picture_height(width: f32, art: TileArt) -> f32 {
    match art {
        TileArt::Flyer => width * 1.36,
        TileArt::Screen | TileArt::Title => width * 0.75,
    }
}

/// How many tiles fit side by side, and their width once they share the row.
pub fn columns_for(available: f32, wanted: f32) -> (usize, f32) {
    let available = if available.is_finite() {
        available.max(0.0)
    } else {
        0.0
    };
    let wanted = if wanted.is_finite() {
        wanted.max(1.0)
    } else {
        190.0
    };
    let columns = (((available + GAP) / (wanted + GAP)) as usize).max(1);
    let width = (available - GAP * (columns - 1) as f32) / columns as f32;
    (columns, width.max(40.0))
}

/// The offset that brings a row into view, moving as little as possible.
fn offset_showing(row: usize, row_height: f32, offset: f32, viewport: f32) -> f32 {
    let top = row as f32 * row_height;
    let bottom = top + row_height;
    if top < offset || row_height > viewport {
        top
    } else if bottom > offset + viewport {
        (bottom - viewport).max(0.0)
    } else {
        offset
    }
}

pub fn show(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    if !ready_or_message(ui, app, state, action) {
        return;
    }
    let art = app.config.preferences.modern_tile_art;
    let wanted = app
        .config
        .preferences
        .modern_tile_width
        .clamp(*TILE_WIDTHS.start(), *TILE_WIDTHS.end());
    let available = ui.available_width() - 2.0 * MARGIN - SCROLL_BAR;
    let (columns, width) = columns_for(available, wanted);
    let picture = picture_height(width, art);
    let row_height = picture + CAPTION + GAP;
    let rows = state.table_rows.len().div_ceil(columns);
    state.grid_columns = columns;

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 10.0,
            handle_min_length: 36.0,
            foreground_color: false,
            ..ui.spacing().scroll
        };
        ui.visuals_mut().widgets.inactive.bg_fill = RedesignTokens::BORDER_STRONG();
        ui.visuals_mut().widgets.hovered.bg_fill = RedesignTokens::TEXT_FAINT();
        ui.visuals_mut().widgets.active.bg_fill = RedesignTokens::ACCENT();

        let mut area = egui::ScrollArea::vertical()
            .id_salt("library_grid")
            .auto_shrink([false, false]);
        if std::mem::take(&mut state.scroll_to_cursor) {
            let viewport = if state.grid_viewport > 0.0 {
                state.grid_viewport
            } else {
                ui.available_height()
            };
            let row = cursor_position(&state.table_rows, state.cursor).unwrap_or(0) / columns;
            area = area.vertical_scroll_offset(offset_showing(
                row,
                row_height,
                state.grid_offset,
                viewport,
            ));
        }
        let output = area.show_rows(ui, row_height, rows, |ui, shown| {
            for row in shown {
                let (row_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_height),
                    egui::Sense::hover(),
                );
                for column in 0..columns {
                    let Some(entry) = state.table_rows.get(row * columns + column).cloned() else {
                        break;
                    };
                    let min = row_rect.min
                        + egui::vec2(MARGIN + column as f32 * (width + GAP), GAP / 2.0);
                    let rect = egui::Rect::from_min_size(min, egui::vec2(width, picture + CAPTION));
                    let index = row_index(&entry);
                    let selected =
                        state.selected_games.contains(&index) || state.cursor == Some(index);
                    tile(ui, app, state, action, &entry, rect, art, selected);
                }
            }
        });
        state.grid_offset = output.state.offset.y;
        state.grid_viewport = output.inner_rect.height();
    });
}

/// One game: picture, title, and the buttons that appear under the pointer.
#[expect(clippy::too_many_arguments)]
pub fn tile(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    entry: &TableRow,
    rect: egui::Rect,
    art: TileArt,
    selected: bool,
) {
    let picture_height = rect.height() - CAPTION;
    let index = row_index(entry);
    let Some(game) = app.games.get(index) else {
        return;
    };
    let clones = match entry {
        TableRow::Parent { clone_count, .. } => *clone_count,
        TableRow::Clone { .. } => 0,
    };
    let is_clone = matches!(entry, TableRow::Clone { .. });
    let id = ui.id().with(("tile", index));
    let response = ui.interact(rect, id, egui::Sense::click());
    let picture = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), picture_height));
    // The buttons lie on the tile, and hovering one must not hide them all.
    let hovered = response.hovered() || ui.rect_contains_pointer(picture);
    let lift = ui.ctx().animate_bool(id.with("lift"), hovered);
    let picture = picture.expand(3.0 * lift);

    let types = tile_types(art);
    let texture = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        types,
        &app.config,
    );
    let hue = game_color(&state.artwork_loader, game, types);
    let painter = ui.painter().clone();
    let radius = RedesignTokens::RADIUS_LG;
    if let Some(texture) = &texture {
        let backdrop = hue.map_or(egui::Color32::BLACK, |hue| {
            RedesignTokens::mix(egui::Color32::BLACK, hue, 0.22)
        });
        painter.rect_filled(picture, egui::CornerRadius::same(radius), backdrop);
        paint_picture(&painter, picture, texture, Fit::Fill, radius, 1.0);
    } else if any_artwork_loading(&state.artwork_loader, game, types) {
        painter.rect_filled(
            picture,
            egui::CornerRadius::same(radius),
            RedesignTokens::BG_SURFACE(),
        );
    } else {
        title_card(&painter, picture, game);
    }
    if selected {
        painter.rect_stroke(
            picture.expand(2.0),
            egui::CornerRadius::same(radius + 2),
            egui::Stroke::new(3.0_f32, RedesignTokens::ACCENT()),
            egui::StrokeKind::Middle,
        );
    }

    // Say how the files are only when something is wrong.
    if game.status != RomStatus::Available && game.status != RomStatus::Unknown {
        badge(
            &painter,
            picture.left_top() + egui::vec2(8.0, 8.0),
            egui::Align2::LEFT_TOP,
            RedesignTokens::status_label(game.status),
            RedesignTokens::status_color(game.status),
        );
    }

    let mut suppress = false;
    let favorite = app.config.favorite_games.contains(&game.name);
    if favorite || lift > 0.0 {
        let star = egui::Rect::from_center_size(
            picture.right_top() + egui::vec2(-20.0, 20.0),
            egui::vec2(30.0, 30.0),
        );
        let clicked = round_button(
            ui,
            star,
            id.with("star"),
            if favorite { "★" } else { "☆" },
            if favorite {
                RedesignTokens::ACCENT()
            } else {
                egui::Color32::WHITE
            },
            egui::Color32::from_black_alpha(170),
            if favorite { 1.0 } else { lift },
        )
        .on_hover_text(if favorite {
            tr!("Remove from favorites")
        } else {
            tr!("Add to favorites")
        })
        .clicked();
        if clicked {
            suppress = true;
            action.toggle_favorite = Some(game.name.clone());
        }
    }
    if lift > 0.0 {
        let play = egui::Rect::from_center_size(
            picture.right_bottom() - egui::vec2(28.0, 28.0),
            egui::vec2(42.0, 42.0),
        );
        if round_button(
            ui,
            play,
            id.with("play"),
            "▶",
            RedesignTokens::ACCENT_TEXT(),
            RedesignTokens::ACCENT(),
            lift,
        )
        .on_hover_text(tr!("Play"))
        .clicked()
        {
            suppress = true;
            state.cursor = Some(index);
            action.play = Some(index);
        }
    }

    caption(
        ui,
        game,
        rect,
        picture_height,
        is_clone,
        clones,
        |ui, area| {
            let open = state.expanded_parents.contains(&game.name);
            let response = ui.interact(area, id.with("versions"), egui::Sense::click());
            if response.clicked() {
                suppress = true;
                if !state.expanded_parents.remove(&game.name) {
                    state.expanded_parents.insert(game.name.clone());
                }
                state.mark_table_dirty();
            }
            let hint = if open {
                tr!("Hide the other versions")
            } else {
                tr!("Show the other versions")
            };
            response.on_hover_text(hint).hovered()
        },
    );

    handle_game_click(&response, state, action, index, suppress);
    response.context_menu(|ui| {
        show_game_context_menu(ui, index, game, favorite, action);
    });
}

/// Title, maker and year under a picture. `versions` handles the counter that
/// opens the clones, and says whether the pointer is on it.
fn caption(
    ui: &mut egui::Ui,
    game: &Game,
    rect: egui::Rect,
    picture_height: f32,
    is_clone: bool,
    clones: usize,
    versions: impl FnOnce(&mut egui::Ui, egui::Rect) -> bool,
) {
    let painter = ui.painter().clone();
    let top = rect.top() + picture_height + 8.0;
    let mut right = rect.right();
    if clones > 0 {
        let text = format!("+{clones}");
        let size = painter
            .layout_no_wrap(text.clone(), fonts::semibold(11.5), egui::Color32::WHITE)
            .size();
        let area = egui::Rect::from_min_size(
            egui::pos2(right - size.x - 12.0, top - 1.0),
            egui::vec2(size.x + 12.0, 19.0),
        );
        let hovered = versions(ui, area);
        painter.rect_filled(
            area,
            egui::CornerRadius::same(9),
            if hovered {
                RedesignTokens::BG_RAISED()
            } else {
                RedesignTokens::BG_SURFACE()
            },
        );
        painter.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            text,
            fonts::semibold(11.5),
            RedesignTokens::TEXT_SECONDARY(),
        );
        right = area.left() - 6.0;
    }
    let title = if is_clone {
        format!("↳ {}", game.description)
    } else {
        game.description.clone()
    };
    one_line(
        &painter,
        egui::pos2(rect.left() + 2.0, top),
        right - rect.left() - 2.0,
        title,
        fonts::semibold(13.5),
        RedesignTokens::TEXT_PRIMARY(),
        egui::Align::Min,
    );
    one_line(
        &painter,
        egui::pos2(rect.left() + 2.0, top + 18.0),
        rect.width() - 4.0,
        maker_and_year(game),
        fonts::regular(12.0),
        RedesignTokens::TEXT_MUTED(),
        egui::Align::Min,
    );
}

/// "Konami, 1988", without the parts MAME does not know.
pub fn maker_and_year(game: &Game) -> String {
    let mut out = String::new();
    for part in [game.manufacturer.as_str(), game.year.as_str()] {
        if part.is_empty() || part == "<unknown>" || part == "????" {
            continue;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(part);
    }
    out
}

/// The name without "(region, revision)".
pub fn short_title(game: &Game) -> &str {
    game.description
        .split(" (")
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(&game.description)
}

pub fn one_line(
    painter: &egui::Painter,
    pos: egui::Pos2,
    width: f32,
    text: String,
    font: egui::FontId,
    color: egui::Color32,
    align: egui::Align,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    let galley = painter.layout_job(job);
    let indent = (width - galley.size().x).max(0.0) * align.to_factor();
    painter.galley(pos + egui::vec2(indent, 0.0), galley, color);
}

/// Stands in for a missing picture: the name of the game, set like a title
/// screen on the game's own colour.
pub fn title_card(painter: &egui::Painter, rect: egui::Rect, game: &Game) {
    let hue = RedesignTokens::tile_color(&game.description);
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        RedesignTokens::mix(egui::Color32::BLACK, hue, 0.55),
    );
    let size = (rect.width() / 9.0).clamp(13.0, 34.0);
    let mut job = egui::text::LayoutJob::simple(
        short_title(game).to_string(),
        fonts::bold(size),
        egui::Color32::WHITE,
        rect.width() - 20.0,
    );
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 3;
    let galley = painter.layout_job(job);
    painter
        .with_clip_rect(rect.intersect(painter.clip_rect()))
        .galley(
            egui::pos2(rect.center().x, rect.center().y - galley.size().y / 2.0),
            galley,
            egui::Color32::WHITE,
        );
}

fn badge(
    painter: &egui::Painter,
    pos: egui::Pos2,
    anchor: egui::Align2,
    text: &str,
    dot: egui::Color32,
) {
    let galley = painter.layout_no_wrap(
        text.to_string(),
        fonts::semibold(11.0),
        egui::Color32::WHITE,
    );
    let rect = anchor.anchor_size(pos, galley.size() + egui::vec2(26.0, 8.0));
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(10),
        egui::Color32::from_black_alpha(190),
    );
    painter.circle_filled(rect.left_center() + egui::vec2(11.0, 0.0), 3.5, dot);
    painter.galley(
        rect.min + egui::vec2(19.0, 4.0),
        galley,
        egui::Color32::WHITE,
    );
}

fn round_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    symbol: &str,
    color: egui::Color32,
    fill: egui::Color32,
    opacity: f32,
) -> egui::Response {
    let response = ui.interact(rect, id, egui::Sense::click());
    let grow = if response.hovered() { 2.0 } else { 0.0 };
    ui.painter().circle_filled(
        rect.center(),
        rect.width() / 2.0 + grow,
        fill.gamma_multiply(opacity),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        symbol,
        fonts::regular(rect.width() * 0.42),
        color.gamma_multiply(opacity),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_the_available_row_width() {
        let (columns, width) = columns_for(1000.0, 200.0);
        assert_eq!(columns, 4);
        assert!(width >= 200.0);

        let used = columns as f32 * width + (columns - 1) as f32 * GAP;
        assert!((used - 1000.0).abs() < 0.01, "used {used} of 1000");

        // Even a window narrower than one tile still displays one column.
        assert_eq!(columns_for(90.0, 200.0).0, 1);
    }

    #[test]
    fn degenerate_tile_measurements_stay_finite_and_positive() {
        for (available, wanted) in [
            (-200.0, 200.0),
            (f32::NAN, 200.0),
            (1000.0, f32::NAN),
            (1000.0, 0.0),
            (f32::INFINITY, 200.0),
        ] {
            let (columns, width) = columns_for(available, wanted);
            assert!(columns >= 1, "available {available}, wanted {wanted}");
            assert!(width.is_finite() && width >= 40.0);
        }
    }

    #[test]
    fn showing_a_row_scrolls_only_when_it_is_outside_the_viewport() {
        let cases = [
            (2, 100.0, 150.0, 400.0, 150.0),
            (1, 100.0, 150.0, 400.0, 100.0),
            (6, 100.0, 150.0, 400.0, 300.0),
            (0, 100.0, 0.0, 50.0, 0.0),
        ];

        for (row, row_height, offset, viewport, expected) in cases {
            let actual = offset_showing(row, row_height, offset, viewport);
            assert!(
                (actual - expected).abs() < 0.001,
                "row {row} from offset {offset} in viewport {viewport}: {actual} != {expected}"
            );
        }
    }
}
