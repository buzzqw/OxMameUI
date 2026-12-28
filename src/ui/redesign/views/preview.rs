//! Panel beside the library table: artwork, facts and Play for the highlighted game.

use super::super::fonts;
use super::super::state::{RedesignState, TableRow};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{Fit, paint_picture, secondary_button, status_dot};
use super::detail::{animated_hue, any_artwork_loading, load_game_artwork};
use super::library::LibraryAction;
use super::library_grid::{maker_and_year, title_card};
use super::library_table::{CursorMove, cursor_position, moved_cursor};
use crate::app::MameApp;
use crate::models::{Game, RomStatus};
use crate::tr;
use crate::ui::components::game_properties::PropertiesTab;
use crate::ui::panels::artwork_loader::ArtworkType;
use eframe::egui;

/// Below this window width the table needs all the room.
pub const MIN_WINDOW_WIDTH: f32 = 1100.0;
const PANEL_WIDTH: f32 = 372.0;
const MARQUEE_HEIGHT: f32 = 104.0;

pub fn show(
    ctx: &egui::Context,
    app: &mut MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
) {
    if !state.preview_visible
        && ctx.animate_bool(egui::Id::new("redesign_preview").with("animation"), false) == 0.0
    {
        return;
    }
    // Keep the visible panel's highlight on a row that the current filters list.
    if state.preview_visible && cursor_position(&state.table_rows, state.cursor).is_none() {
        state.cursor = moved_cursor(&state.table_rows, None, CursorMove::First);
    }

    egui::SidePanel::right("redesign_preview")
        .exact_width(PANEL_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_PANEL())
                .inner_margin(egui::Margin::same(16)),
        )
        .show_animated(ctx, state.preview_visible, |ui| {
            let Some((index, game)) = state
                .cursor
                .and_then(|index| app.games.get(index).map(|game| (index, game)))
            else {
                ui.label(
                    egui::RichText::new(tr!("Pick a game to see it here."))
                        .color(RedesignTokens::TEXT_MUTED()),
                );
                return;
            };
            let hue = animated_hue(
                ui.ctx(),
                &state.artwork_loader,
                game,
                egui::Id::new("preview_hue"),
            );
            let panel = ui.clip_rect();
            RedesignTokens::glow(
                ui.painter(),
                egui::Rect::from_min_size(panel.min, egui::vec2(panel.width(), 460.0)),
                RedesignTokens::BG_PANEL(),
                hue,
            );
            egui::ScrollArea::vertical()
                .id_salt("preview_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| contents(ui, app, state, action, index, game));
        });
}

fn contents(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    action: &mut LibraryAction,
    index: usize,
    game: &Game,
) {
    let width = ui.available_width();
    marquee(ui, app, state, game, width);
    if screen(ui, app, state, game, width) {
        action.open_pictures_settings = true;
    }
    ui.add_space(12.0);

    ui.add(
        egui::Label::new(
            egui::RichText::new(&game.description)
                .font(fonts::bold(20.0))
                .color(RedesignTokens::TEXT_BRIGHT()),
        )
        .wrap(),
    );
    ui.label(
        egui::RichText::new(maker_and_year(game))
            .font(fonts::regular(13.5))
            .color(RedesignTokens::TEXT_SECONDARY()),
    );
    if game.status != RomStatus::Available {
        ui.horizontal(|ui| {
            let color = RedesignTokens::status_color(game.status);
            status_dot(ui, color);
            ui.label(
                egui::RichText::new(RedesignTokens::status_label(game.status))
                    .font(fonts::semibold(12.5))
                    .color(color),
            );
        });
    }
    ui.add_space(10.0);

    let play = egui::Button::new(
        egui::RichText::new(tr!("▶  Play"))
            .font(fonts::bold(18.0))
            .color(RedesignTokens::ACCENT_TEXT()),
    )
    .fill(RedesignTokens::ACCENT())
    .stroke(egui::Stroke::NONE)
    .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG));
    if ui
        .add_sized([width, 48.0], play)
        .on_hover_text(tr!("Launch in MAME (Enter, or double click)"))
        .clicked()
    {
        action.play = Some(index);
    }
    ui.add_space(8.0);

    ui.horizontal_wrapped(|ui| {
        let favorite = app.config.favorite_games.contains(&game.name);
        let label = if favorite {
            tr!("★ Favorite")
        } else {
            tr!("☆ Favorite")
        };
        if secondary_button(ui, label)
            .on_hover_text(tr!("Add or remove (Space)"))
            .clicked()
        {
            action.toggle_favorite = Some(game.name.clone());
        }
        if secondary_button(ui, tr!("Options")).clicked() {
            action.open_properties = Some((index, PropertiesTab::Display));
        }
        if secondary_button(ui, tr!("Details"))
            .on_hover_text(tr!("Full page: gallery, history, ROM status (I)"))
            .clicked()
        {
            action.open_detail = Some(index);
        }
    });
    ui.add_space(14.0);

    let stats = app.config.game_stats.get(&game.name);
    let clones = cursor_position(&state.table_rows, Some(index)).and_then(|position| {
        match state.table_rows[position] {
            TableRow::Parent { clone_count, .. } if clone_count > 0 => Some(clone_count),
            _ => None,
        }
    });
    egui::Grid::new("preview_facts")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            if !game.category.is_empty() {
                fact(ui, tr!("Genre"), &game.category);
            }
            if game.players > 0 {
                fact(ui, tr!("Players"), &game.players.to_string());
            }
            fact(ui, tr!("Set"), &game.name);
            if let Some(parent) = game.parent.as_deref() {
                fact(ui, tr!("Clone of"), parent);
            }
            if let Some(clones) = clones {
                fact(ui, tr!("Clones"), &clones.to_string());
            }
            fact(
                ui,
                tr!("Plays"),
                &stats.map_or(0, |s| s.play_count).to_string(),
            );
            if let Some(time) = stats.and_then(|stats| stats.time_played()) {
                fact(ui, tr!("Time played"), &time);
            }
            if let Some(last) = stats.and_then(|s| s.last_played.as_deref()) {
                // The stored value is a full timestamp; the date is enough here.
                fact(ui, tr!("Last played"), last.get(..10).unwrap_or(last));
            }
        });
}

fn fact(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(fonts::regular(12.5))
            .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.label(
        egui::RichText::new(value)
            .font(fonts::regular(12.5))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
    ui.end_row();
}

/// The lit sign above the screen, for games that have a picture of theirs.
fn marquee(ui: &mut egui::Ui, app: &MameApp, state: &mut RedesignState, game: &Game, width: f32) {
    let Some(texture) = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        &[ArtworkType::Marquee],
        &app.config,
    ) else {
        return;
    };
    let size = texture.size_vec2();
    let height = (width * size.y / size.x.max(1.0)).min(MARQUEE_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    paint_picture(
        ui.painter(),
        rect,
        &texture,
        Fit::Contain,
        RedesignTokens::RADIUS_LG,
        1.0,
    );
    ui.add_space(10.0);
}

/// The game's screen. Returns whether pictures were asked for.
fn screen(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &mut RedesignState,
    game: &Game,
    width: f32,
) -> bool {
    const TYPES: [ArtworkType; 3] = [
        ArtworkType::Screenshot,
        ArtworkType::Title,
        ArtworkType::Flyer,
    ];
    let texture = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        &TYPES,
        &app.config,
    );
    let video = (app.config.preferences.library_videos && app.running_games == 0)
        .then(|| state.videos.show(ui.ctx(), game, &app.config))
        .flatten();
    let Some(texture) = texture.or_else(|| video.clone()) else {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(width, width * 0.75), egui::Sense::hover());
        title_card(ui.painter(), rect, game);
        // Someone who has pictures only lacks this one; there is nothing to do.
        let has_folder = app.config.snap_path.is_some() || app.config.title_path.is_some();
        if any_artwork_loading(&state.artwork_loader, game, &TYPES) || has_folder {
            return false;
        }
        ui.add_space(8.0);
        return secondary_button(ui, tr!("Get pictures of the games"))
            .on_hover_text(tr!("Screens, titles, flyers and icons, in Settings"))
            .clicked();
    };
    let size = texture.size_vec2();
    // Upright games get a taller frame instead of black bars.
    let height = (width * size.y / size.x.max(1.0)).clamp(width * 0.5, width * 1.15);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let now = ui.input(|i| i.time);
    let shown = ui.ctx().data_mut(|data| {
        let shown = data.get_temp_mut_or_insert_with(egui::Id::new("preview_picture"), || {
            (texture.id(), 0.0_f64)
        });
        if shown.0 != texture.id() {
            *shown = (texture.id(), now);
        }
        now - shown.1
    });
    let time = f64::from(ui.style().animation_time);
    let opacity = if shown < time {
        ui.ctx().request_repaint();
        (shown / time) as f32
    } else {
        1.0
    };
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        egui::Color32::BLACK.gamma_multiply(0.6),
    );
    paint_picture(
        ui.painter(),
        rect,
        // In the place of the snapshot, so that nothing below it moves.
        video.as_ref().unwrap_or(&texture),
        Fit::Fill,
        RedesignTokens::RADIUS_LG,
        opacity,
    );
    false
}
