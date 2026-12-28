use super::super::fonts;
use super::super::state::{DetailTab, RedesignState};
use super::super::tokens::RedesignTokens;
use super::super::widgets::{
    Fit, accent_button, card_frame, paint_picture, secondary_button, status_dot, text_link,
};
use crate::app::MameApp;
use crate::models::{AppConfig, Game, RomStatus};
use crate::ui::panels::HistoryPanel;
use crate::ui::panels::artwork_loader::{ArtworkLoader, ArtworkType};
use crate::{tr, trf};
use eframe::egui;
use std::borrow::Cow;

const NARROW_BREAKPOINT: f32 = 720.0;
const TWO_COLUMN_BREAKPOINT: f32 = 860.0;
const GRID_GAP: f32 = 14.0;
const GRID_MIN_TILE: f32 = 280.0;
const GRID_MAX_TILE: f32 = 560.0;
const CAPTION_HEIGHT: f32 = 24.0;

const MARQUEE_ONLY: [ArtworkType; 1] = [ArtworkType::Marquee];
const SCREEN_OR_TITLE: [ArtworkType; 2] = [ArtworkType::Screenshot, ArtworkType::Title];
const HUE_SOURCES: [ArtworkType; 4] = [
    ArtworkType::Screenshot,
    ArtworkType::Title,
    ArtworkType::Marquee,
    ArtworkType::Flyer,
];
const MEDIA_SECTIONS: [(&str, ArtworkType); 6] = [
    ("Marquee", ArtworkType::Marquee),
    ("Snapshot", ArtworkType::Screenshot),
    ("Title screen", ArtworkType::Title),
    ("Flyer", ArtworkType::Flyer),
    ("Cabinet", ArtworkType::Cabinet),
    ("PCB", ArtworkType::Pcb),
];

#[derive(Default)]
pub struct DetailAction {
    pub back: bool,
    pub play: bool,
    pub toggle_favorite: bool,
    pub verify: bool,
    pub configure: bool,
    pub make_video: bool,
}

pub fn show(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) -> DetailAction {
    let mut action = DetailAction::default();
    let Some(game_index) = state.detail_game_index else {
        state.back_to_library();
        return action;
    };
    if game_index >= app.games.len() {
        state.detail_game_index = None;
        state.back_to_library();
        return action;
    }

    // The shell processes its own shortcuts after this page has rendered, so
    // Escape must be consumed here when it only dismisses the artwork viewer.
    if state.detail_zoom.is_some()
        && ui
            .ctx()
            .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        state.detail_zoom = None;
    }

    let narrow = ui.available_width() < NARROW_BREAKPOINT;
    let is_favorite = app
        .config
        .favorite_games
        .contains(&app.games[game_index].name);
    let hue = animated_hue(
        ui.ctx(),
        &state.artwork_loader,
        &app.games[game_index],
        egui::Id::new("detail_hue"),
    );
    let page = ui.max_rect();
    RedesignTokens::glow(
        ui.painter(),
        egui::Rect::from_min_size(page.min, egui::vec2(page.width(), 320.0)),
        RedesignTokens::BG_ROOT(),
        hue,
    );

    // Action bar stays at the top of the page instead of scrolling away.
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(22, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(38.0);
                if text_link(
                    ui,
                    tr!("← Back"),
                    fonts::semibold(12.0),
                    RedesignTokens::TEXT_SECONDARY(),
                )
                .on_hover_text("Esc")
                .clicked()
                {
                    action.back = true;
                }
                for (symbol, step, hint) in [
                    ("‹", -1, tr!("Previous game in the list (←)")),
                    ("›", 1, tr!("Next game in the list (→)")),
                ] {
                    let response = ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(symbol).font(fonts::semibold(17.0)),
                            )
                            .min_size(egui::vec2(32.0, 32.0)),
                        )
                        .on_hover_text(hint);
                    if response.clicked() {
                        state.step_detail(step);
                    }
                }
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&app.games[game_index].description)
                            .font(fonts::bold(20.0))
                            .color(RedesignTokens::TEXT_BRIGHT()),
                    )
                    .truncate()
                    .selectable(false),
                );
                if !narrow {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        show_action_controls(ui, &mut action, is_favorite);
                    });
                }
            });
            if narrow {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    show_action_controls(ui, &mut action, is_favorite);
                });
            }
        });

    let tabs_bar = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(18, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (DetailTab::Overview, tr!("Overview")),
                    (DetailTab::Media, tr!("Media")),
                    (DetailTab::History, tr!("History")),
                    (DetailTab::Rom, tr!("ROM & status")),
                ] {
                    let selected = state.detail_tab == tab;
                    let button = egui::Button::new(
                        egui::RichText::new(label)
                            .font(if selected {
                                fonts::semibold(12.5)
                            } else {
                                fonts::regular(12.5)
                            })
                            .color(if selected {
                                RedesignTokens::TEXT_BRIGHT()
                            } else {
                                RedesignTokens::TEXT_SECONDARY()
                            }),
                    )
                    .selected(selected)
                    .frame(false)
                    .corner_radius(egui::CornerRadius::ZERO);
                    let response =
                        ui.add_sized([if label.len() > 8 { 112.0 } else { 78.0 }, 38.0], button);
                    if selected {
                        let rect = response.rect;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(rect.left() + 10.0, rect.bottom() - 3.0),
                                egui::pos2(rect.right() - 10.0, rect.bottom()),
                            ),
                            egui::CornerRadius::same(2),
                            RedesignTokens::ACCENT(),
                        );
                    }
                    if response.clicked() {
                        state.detail_tab = tab;
                    }
                }
            });
        });
    ui.painter().hline(
        tabs_bar.response.rect.x_range(),
        tabs_bar.response.rect.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()),
    );

    egui::ScrollArea::vertical()
        .id_salt("detail_page_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(14.0);
            match state.detail_tab {
                DetailTab::Overview => {
                    padded_page(ui, |ui| {
                        show_overview(ui, app, state, &app.games[game_index]);
                    });
                }
                DetailTab::Media => {
                    padded_page(ui, |ui| {
                        let game = &app.games[game_index];
                        show_media(ui, app, state, game);
                        if game.status == RomStatus::Available {
                            ui.add_space(12.0);
                            action.make_video = secondary_button(ui, tr!("Make a video"))
                                .on_hover_text(tr!("MAME records the demo of the game in the background. It replaces the video you have"))
                                .clicked();
                        }
                    });
                }
                DetailTab::History => {
                    let game_name = app.games[game_index].name.as_str();
                    padded_page(ui, |ui| {
                        show_history_card(ui, &mut app.history_panel, &app.config, game_name, true);
                    });
                }
                DetailTab::Rom => {
                    padded_page(ui, |ui| {
                        show_rom_status_card(ui, app, &app.games[game_index]);
                    });
                }
            }
            ui.add_space(30.0);
        });

    // Enlarged artwork viewer opened from the small artwork boxes.
    if let Some((label, texture)) = state.detail_zoom.take() {
        let mut open = true;
        egui::Window::new(trf!("Artwork preview — {}", label))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([860.0, 640.0])
            .show(ui.ctx(), |ui| {
                let size = egui::vec2(
                    ui.available_width().max(480.0),
                    ui.available_height().max(320.0),
                );
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint_picture(
                    ui.painter(),
                    rect,
                    &texture,
                    Fit::Contain,
                    RedesignTokens::RADIUS_LG,
                    1.0,
                );
            });
        if open {
            state.detail_zoom = Some((label, texture));
        }
    }

    action
}

fn padded_page(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(22.0);
        let width = (ui.available_width() - 22.0).max(0.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            content,
        );
    });
}

/// Manufacturer, year and category; the title already lives in the action bar.
fn show_fact_chips(ui: &mut egui::Ui, game: &Game) {
    ui.horizontal_wrapped(|ui| {
        for value in [&game.manufacturer, &game.year, &game.category] {
            if value.is_empty() || value == "<unknown>" {
                continue;
            }
            egui::Frame::new()
                .fill(RedesignTokens::BG_SURFACE())
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(value)
                            .font(fonts::semibold(12.5))
                            .color(RedesignTokens::TEXT_PRIMARY()),
                    );
                });
        }
    });
}

fn show_overview(ui: &mut egui::Ui, app: &MameApp, state: &mut RedesignState, game: &Game) {
    show_fact_chips(ui, game);
    ui.add_space(12.0);

    let marquee = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        &MARQUEE_ONLY,
        &app.config,
    );
    let screen = load_game_artwork(
        ui.ctx(),
        &mut state.artwork_loader,
        game,
        &SCREEN_OR_TITLE,
        &app.config,
    );
    let loading = (marquee.is_none()
        && any_artwork_loading(&state.artwork_loader, game, &MARQUEE_ONLY))
        || (screen.is_none() && any_artwork_loading(&state.artwork_loader, game, &SCREEN_OR_TITLE));

    let width = ui.available_width();
    let has_artwork = marquee.is_some() || screen.is_some() || loading;
    if has_artwork && width >= TWO_COLUMN_BREAKPOINT {
        let art_width = ((width - GRID_GAP) * 0.55).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            ui.allocate_ui_with_layout(
                egui::vec2(art_width, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(art_width);
                    show_overview_artwork(ui, &marquee, &screen, loading, &mut state.detail_zoom);
                },
            );
            let facts_width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(facts_width, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| show_info_card(ui, app, game, true),
            );
        });
    } else {
        if has_artwork {
            ui.vertical_centered(|ui| {
                show_overview_artwork(ui, &marquee, &screen, loading, &mut state.detail_zoom);
            });
            ui.add_space(10.0);
        }
        show_info_card(ui, app, game, width < NARROW_BREAKPOINT);
    }
}

fn show_overview_artwork(
    ui: &mut egui::Ui,
    marquee: &Option<egui::TextureHandle>,
    screen: &Option<egui::TextureHandle>,
    loading: bool,
    zoom: &mut Option<(String, egui::TextureHandle)>,
) {
    let width = ui.available_width();
    for (label, texture, max_height) in [
        (tr!("Marquee"), marquee, 230.0),
        (tr!("Screen"), screen, 560.0),
    ] {
        if let Some(texture) = texture {
            let size = fitted_size(texture.size_vec2(), egui::vec2(width, max_height));
            if artwork_box(ui, label, size, Some(texture)).clicked() {
                *zoom = Some((label.to_string(), texture.clone()));
            }
            ui.add_space(GRID_GAP);
        }
    }
    if loading {
        artwork_box(ui, tr!("Loading artwork…"), egui::vec2(width, 60.0), None);
    }
}

/// Largest image with the texture's proportions fitting inside `bounds`.
fn fitted_size(image: egui::Vec2, bounds: egui::Vec2) -> egui::Vec2 {
    if image.x <= 0.0 || image.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.x / image.x).min(bounds.y / image.y).max(0.0);
    image * scale
}

fn show_media(ui: &mut egui::Ui, app: &MameApp, state: &mut RedesignState, game: &Game) {
    let mut marquee = None;
    let mut tiles: Vec<(&'static str, egui::TextureHandle)> = Vec::with_capacity(5);
    let mut loading = false;
    for (label, artwork_type) in MEDIA_SECTIONS {
        let loaded = load_game_artwork(
            ui.ctx(),
            &mut state.artwork_loader,
            game,
            &[artwork_type],
            &app.config,
        );
        match loaded {
            Some(texture) if artwork_type == ArtworkType::Marquee => marquee = Some(texture),
            Some(texture) => tiles.push((crate::i18n::t(label), texture)),
            None if any_artwork_loading(&state.artwork_loader, game, &[artwork_type]) => {
                loading = true;
            }
            None => {}
        }
    }

    if let Some(texture) = marquee.as_ref() {
        let size = fitted_size(texture.size_vec2(), egui::vec2(ui.available_width(), 230.0));
        ui.vertical_centered(|ui| {
            if artwork_box(ui, tr!("Marquee"), size, Some(texture)).clicked() {
                state.detail_zoom = Some((tr!("Marquee").to_string(), texture.clone()));
            }
        });
        ui.add_space(GRID_GAP);
    }

    if !tiles.is_empty() {
        show_artwork_grid(ui, &tiles, &mut state.detail_zoom);
    }

    if loading {
        artwork_box(
            ui,
            tr!("Loading artwork…"),
            egui::vec2(ui.available_width(), 60.0),
            None,
        );
    } else if marquee.is_none() && tiles.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(tr!("No artwork found for this game"))
                    .font(fonts::semibold(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            ui.label(
                egui::RichText::new(
                    tr!("Add artwork roots or MAME EXTRAs packs in Settings → Images & data. Snapshots, titles, marquees, flyers, cabinets and PCBs are shown here automatically."),
                )
                .size(12.0)
                .color(RedesignTokens::TEXT_MUTED()),
            );
        });
    }
}

/// Equal-width tiles that share the row width and wrap onto further rows.
fn show_artwork_grid(
    ui: &mut egui::Ui,
    tiles: &[(&'static str, egui::TextureHandle)],
    zoom: &mut Option<(String, egui::TextureHandle)>,
) {
    let width = ui.available_width();
    let fitting = (((width + GRID_GAP) / (GRID_MIN_TILE + GRID_GAP)) as usize).max(1);
    let columns = fitting.min(tiles.len()).max(1);
    let tile_width =
        ((width - GRID_GAP * (columns - 1) as f32) / columns as f32).clamp(0.0, GRID_MAX_TILE);
    for row in tiles.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            for (label, texture) in row {
                ui.allocate_ui_with_layout(
                    egui::vec2(tile_width, tile_width * 0.75 + CAPTION_HEIGHT),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(tile_width);
                        ui.label(
                            egui::RichText::new(*label)
                                .font(fonts::semibold(12.5))
                                .color(RedesignTokens::TEXT_SECONDARY()),
                        );
                        let size = egui::vec2(tile_width, tile_width * 0.75);
                        if artwork_box(ui, label, size, Some(texture)).clicked() {
                            *zoom = Some(((*label).to_string(), texture.clone()));
                        }
                    },
                );
            }
        });
        ui.add_space(GRID_GAP);
    }
}

fn show_action_controls(ui: &mut egui::Ui, action: &mut DetailAction, is_favorite: bool) {
    if accent_button(ui, tr!("▶ Play"))
        .on_hover_text(tr!("Launch this game in MAME"))
        .clicked()
    {
        action.play = true;
    }
    ui.add_space(8.0);
    let star = if is_favorite { "★" } else { "☆" };
    let star_color = if is_favorite {
        RedesignTokens::ACCENT()
    } else {
        RedesignTokens::STAR_INACTIVE()
    };
    let star_response = ui
        .add_sized(
            [40.0, 40.0],
            egui::Button::new(
                egui::RichText::new(star)
                    .font(fonts::regular(16.0))
                    .color(star_color),
            ),
        )
        .on_hover_text(if is_favorite {
            tr!("Remove from favorites (Space)")
        } else {
            tr!("Add to favorites (Space)")
        });
    if star_response.clicked() {
        action.toggle_favorite = true;
    }
    ui.add_space(8.0);
    if secondary_button(ui, tr!("Game options"))
        .on_hover_text(tr!("Per-game video, audio, controller and MAME options"))
        .clicked()
    {
        action.configure = true;
    }
    ui.add_space(8.0);
    if secondary_button(ui, tr!("Verify ROM"))
        .on_hover_text(tr!("Verify just this game's ROM set"))
        .clicked()
    {
        action.verify = true;
    }
}

fn show_info_card(ui: &mut egui::Ui, app: &MameApp, game: &Game, narrow: bool) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let label_width = if narrow {
            adaptive_info_label_width(ui.available_width())
        } else {
            140.0
        };

        info_row(
            ui,
            tr!("ROM set"),
            &format!("{}.zip", game.name),
            label_width,
        );
        info_status_row(ui, tr!("Status"), game.status, label_width);
        if game.is_clone {
            if let Some(parent) = &game.parent {
                let parent_title = app
                    .games
                    .iter()
                    .find(|candidate| &candidate.name == parent)
                    .map(|candidate| candidate.description.as_str())
                    .unwrap_or(parent);
                info_row(
                    ui,
                    tr!("Clone of"),
                    &format!("{parent} — {parent_title}"),
                    label_width,
                );
            }
        } else {
            let clones = app
                .games
                .iter()
                .filter(|candidate| candidate.parent.as_deref() == Some(game.name.as_str()))
                .count();
            if clones > 0 {
                let text = if clones == 1 {
                    tr!("1 other version").to_string()
                } else {
                    trf!("{} other versions", clones)
                };
                info_row(ui, tr!("Clones"), &text, label_width);
            }
        }
        info_row(ui, tr!("Driver"), &game.driver, label_width);
        info_driver_row(ui, &game.driver_status, label_width);
        info_row(ui, tr!("Category"), &game.category, label_width);
        if game.players > 0 {
            info_row(ui, tr!("Players"), &game.players.to_string(), label_width);
        }
        let stats = app.config.game_stats.get(&game.name);
        let plays = stats.map_or(0, |stats| stats.play_count);
        info_row(ui, tr!("Play count"), &plays.to_string(), label_width);
        if let Some(time) = stats.and_then(|stats| stats.time_played()) {
            info_row(ui, tr!("Time played"), &time, label_width);
        }
    });
}

fn show_rom_status_card(ui: &mut egui::Ui, app: &MameApp, game: &Game) {
    let status_color = RedesignTokens::status_color(game.status);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!("ROM set status"))
                    .font(fonts::bold(11.0))
                    .color(RedesignTokens::TEXT_FAINT()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(RedesignTokens::status_label(game.status))
                        .font(fonts::semibold(12.5))
                        .color(status_color),
                );
                status_dot(ui, status_color);
            });
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(status_explanation(game))
                .size(12.5)
                .color(RedesignTokens::TEXT_SECONDARY()),
        );
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        let label_width = adaptive_info_label_width(ui.available_width());
        info_row(
            ui,
            tr!("ROM set"),
            &format!("{}.zip", game.name),
            label_width,
        );
        let rom_folders = if app.config.rom_paths.is_empty() {
            tr!("none configured").to_string()
        } else {
            app.config
                .rom_paths
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("  ·  ")
        };
        info_row(ui, tr!("ROM folders"), &rom_folders, label_width);
        if game.is_clone {
            info_row(
                ui,
                tr!("Parent set"),
                game.parent.as_deref().unwrap_or("unknown"),
                label_width,
            );
        }
        let chd = if game.requires_chd {
            game.chd_name
                .as_deref()
                .map(|name| trf!("Required — {}.chd", name))
                .unwrap_or_else(|| tr!("Required (disk image)").to_string())
        } else {
            tr!("Not required").to_string()
        };
        info_row(ui, tr!("CHD"), &chd, label_width);
        info_row(ui, tr!("Driver"), &game.driver, label_width);
        info_driver_row(ui, &game.driver_status, label_width);
        let verification = game
            .verification_status
            .map(|status| status.description())
            .unwrap_or(tr!("Not verified yet"));
        info_row(ui, tr!("Verification"), verification, label_width);
        let stats = app.config.game_stats.get(&game.name);
        info_row(
            ui,
            tr!("Last played"),
            stats
                .and_then(|stats| stats.last_played.as_deref())
                .unwrap_or(tr!("Never")),
            label_width,
        );
    });
}

fn status_explanation(game: &Game) -> Cow<'static, str> {
    if game.status == RomStatus::Missing && !game.missing_providers.is_empty() {
        let files: Vec<String> = game
            .missing_providers
            .iter()
            .map(|set| format!("{set}.zip"))
            .collect();
        return trf!("The game also needs files that are not in the configured ROM folders: {}. Copy them beside the game, then refresh the library.", files.join(", "))
        .into();
    }
    let text = match game.status {
        RomStatus::Available => {
            tr!("The ROM set is present and can be launched. Use Play to start it in MAME.")
        }
        RomStatus::Missing => {
            tr!(
                "The ROM set file is missing from the configured ROM folders. Add the set, check the ROM path, or use Verification → Find the right MAME version to find the MAME version that matches your collection."
            )
        }
        RomStatus::Incorrect => {
            tr!(
                "The set exists but contains files that do not match the selected MAME version. Verify the ROM or check which MAME release fits your collection."
            )
        }
        RomStatus::ChdRequired => {
            tr!("The ROM files are present, but this machine also needs a CHD disk image.")
        }
        RomStatus::ChdMissing => {
            tr!(
                "The ROM files are present, but the required CHD disk image is missing from the configured CHD folders."
            )
        }
        RomStatus::NotWorking | RomStatus::Preliminary => {
            tr!("The set is present, but MAME marks this driver as not fully working.")
        }
        RomStatus::Unknown => tr!("Run a scan or verification to learn the status of this set."),
    };
    text.into()
}

fn show_history_card(
    ui: &mut egui::Ui,
    panel: &mut HistoryPanel,
    config: &AppConfig,
    game_name: &str,
    full_width: bool,
) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(tr!("History"))
                .font(fonts::bold(11.0))
                .color(RedesignTokens::TEXT_FAINT()),
        );
        ui.add_space(8.0);
        panel.set_selected_game_ref(Some(game_name), Some(game_name), config);
        let min_body_height = if full_width { 420.0 } else { 340.0 };
        panel.show_redesign_reader(ui, min_body_height);
    });
}

fn adaptive_info_label_width(available_width: f32) -> f32 {
    let available_width = available_width.max(0.0);
    (available_width * 0.30)
        .clamp(82.0, 150.0)
        .min(available_width * 0.5)
}

fn label_cell(ui: &mut egui::Ui, width: f32, text: egui::RichText) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(text);
        },
    );
}

fn info_row(ui: &mut egui::Ui, label: &str, value: &str, label_width: f32) {
    ui.horizontal(|ui| {
        label_cell(
            ui,
            label_width,
            egui::RichText::new(label)
                .font(fonts::regular(13.0))
                .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(value)
                    .font(fonts::regular(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            )
            .wrap(),
        );
    });
    ui.separator();
}

fn driver_status_sentence(raw: &str) -> (&str, egui::Color32) {
    match raw {
        "good" => (tr!("Works well in MAME"), RedesignTokens::STATUS_OK()),
        "imperfect" => (
            tr!("Playable, with some graphics or sound flaws"),
            RedesignTokens::STATUS_WARN(),
        ),
        "preliminary" => (
            tr!("Does not work properly yet"),
            RedesignTokens::STATUS_MISSING(),
        ),
        "" => (
            tr!("MAME does not say how well it works"),
            RedesignTokens::STATUS_NEUTRAL(),
        ),
        other => (other, RedesignTokens::STATUS_NEUTRAL()),
    }
}

fn info_driver_row(ui: &mut egui::Ui, raw: &str, label_width: f32) {
    let (sentence, color) = driver_status_sentence(raw);
    ui.horizontal(|ui| {
        label_cell(
            ui,
            label_width,
            egui::RichText::new(tr!("Emulation"))
                .font(fonts::regular(13.0))
                .color(RedesignTokens::TEXT_MUTED()),
        );
        status_dot(ui, color);
        ui.add(
            egui::Label::new(
                egui::RichText::new(sentence)
                    .font(fonts::regular(13.0))
                    .color(color),
            )
            .wrap(),
        )
        .on_hover_text(trf!("MAME driver status: {}", raw));
    });
    ui.separator();
}

fn info_status_row(ui: &mut egui::Ui, label: &str, status: RomStatus, label_width: f32) {
    let color = RedesignTokens::status_color(status);
    ui.horizontal(|ui| {
        label_cell(
            ui,
            label_width,
            egui::RichText::new(label)
                .size(13.0)
                .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.horizontal(|ui| {
            status_dot(ui, color);
            ui.label(
                egui::RichText::new(RedesignTokens::status_label(status))
                    .font(fonts::regular(13.0))
                    .color(color),
            );
        });
    });
    ui.separator();
}

pub(super) fn load_game_artwork(
    ctx: &egui::Context,
    loader: &mut ArtworkLoader,
    game: &Game,
    artwork_types: &[ArtworkType],
    config: &AppConfig,
) -> Option<egui::TextureHandle> {
    for name in artwork_names(game) {
        for &artwork_type in artwork_types {
            if let Some(texture) = loader.load_artwork(ctx, name, artwork_type, config) {
                return Some(texture);
            }
            // Wait for this choice's answer before falling back, so a lower
            // ranked image never flashes up first.
            if loader.is_loading(name, artwork_type) {
                return None;
            }
        }
    }
    None
}

/// The colour a game is recognised by, from the first loaded source picture.
pub(super) fn game_color(
    loader: &ArtworkLoader,
    game: &Game,
    artwork_types: &[ArtworkType],
) -> Option<egui::Color32> {
    artwork_names(game).find_map(|name| {
        artwork_types
            .iter()
            .find_map(|&artwork_type| loader.color(name, artwork_type))
    })
}

/// The game's colour used to light a surface, eased when switching games.
pub(super) fn animated_hue(
    ctx: &egui::Context,
    loader: &ArtworkLoader,
    game: &Game,
    id: egui::Id,
) -> egui::Color32 {
    let target = game_color(loader, game, &HUE_SOURCES)
        .unwrap_or_else(|| RedesignTokens::tile_color(&game.description));
    let time = ctx.style().animation_time * 2.0;
    let channel = |index: usize, value: u8| {
        ctx.animate_value_with_time(id.with(index), f32::from(value), time) as u8
    };
    egui::Color32::from_rgb(
        channel(0, target.r()),
        channel(1, target.g()),
        channel(2, target.b()),
    )
}

pub(super) fn any_artwork_loading(
    loader: &ArtworkLoader,
    game: &Game,
    artwork_types: &[ArtworkType],
) -> bool {
    artwork_types
        .iter()
        .any(|&artwork_type| artwork_names(game).any(|name| loader.is_loading(name, artwork_type)))
}

fn artwork_names(game: &Game) -> impl Iterator<Item = &str> + '_ {
    let parent = game
        .parent
        .as_deref()
        .filter(|name| *name != game.name.as_str());
    std::iter::once(game.name.as_str()).chain(parent)
}

fn artwork_box(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    texture: Option<&egui::TextureHandle>,
) -> egui::Response {
    let size = egui::vec2(size.x.max(0.0), size.y.max(0.0));
    let sense = if texture.is_some() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        RedesignTokens::BG_SURFACE(),
    );
    if let Some(texture) = texture {
        paint_picture(
            ui.painter(),
            rect,
            texture,
            Fit::Contain,
            RedesignTokens::RADIUS_LG,
            1.0,
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            fonts::regular(12.0),
            RedesignTokens::TEXT_FAINT(),
        );
    }
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(RedesignTokens::RADIUS_LG),
        egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()),
        egui::StrokeKind::Inside,
    );
    if texture.is_some() {
        response.on_hover_text(tr!("Click to enlarge"))
    } else {
        response
    }
}
