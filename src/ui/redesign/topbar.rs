use super::fonts;
use super::state::{RedesignNavTab, RedesignScreen, RedesignState};
use super::tokens::RedesignTokens;
use super::views::quick_search::{self, QuickAction};
use super::widgets::{Fit, format_count, paint_picture};
use crate::app::MameApp;
use crate::models::LoadingStage;
use crate::{tr, trf};
use eframe::egui;
use std::sync::Arc;

struct NavEntry {
    tab: RedesignNavTab,
    full: &'static str,
    short: &'static str,
}

const NAV_TABS: [NavEntry; 5] = [
    NavEntry {
        tab: RedesignNavTab::Home,
        full: "Home",
        short: "Home",
    },
    NavEntry {
        tab: RedesignNavTab::Library,
        full: "Library",
        short: "Library",
    },
    NavEntry {
        tab: RedesignNavTab::Verification,
        full: "Verification",
        short: "Verify",
    },
    NavEntry {
        tab: RedesignNavTab::Activity,
        full: "Activity",
        short: "Tasks",
    },
    NavEntry {
        tab: RedesignNavTab::Settings,
        full: "Settings",
        short: "Set",
    },
];

const LOGO_SIZE: f32 = 28.0;
const TAB_PADDING: f32 = 12.0;
const TAB_HEIGHT: f32 = 34.0;
const SEARCH_MIN: f32 = 190.0;
const SEARCH_MAX: f32 = 460.0;

#[derive(Default)]
pub struct TopBarAction {
    pub search: Option<QuickAction>,
    pub arcade_mode: bool,
    pub choose_mame: bool,
}

/// The icon of the application, which is only read once.
fn app_icon(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("app_icon");
    if let Some(icon) = ctx.data(|data| data.get_temp(id)) {
        return icon;
    }
    let file = include_bytes!("../../../assets/icons/128x128/oxmameui.png");
    let picture = image::load_from_memory(file).expect(tr!("the icon is a PNG"));
    let picture = picture.into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    let picture = egui::ColorImage::from_rgba_unmultiplied(size, &picture);
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let icon = ctx.load_texture("app_icon", picture, options);
    ctx.data_mut(|data| data.insert_temp(id, icon.clone()));
    icon
}

pub fn show_top_bar(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut RedesignState,
) -> TopBarAction {
    let mut action = TopBarAction::default();
    let bar = ui.max_rect();
    ui.set_min_height(bar.height());

    let logo = egui::Rect::from_min_size(
        egui::pos2(bar.left(), bar.center().y - LOGO_SIZE / 2.0),
        egui::vec2(LOGO_SIZE, LOGO_SIZE),
    );
    let icon = app_icon(ui.ctx());
    paint_picture(ui.painter(), logo, &icon, Fit::Contain, 0, 1.0);

    // Keep whole tab names when they fit; otherwise use the short forms.
    let full_galleys = nav_galleys(ui, false);
    let full_width: f32 = full_galleys.iter().map(slot_width).sum();
    let compact = full_width > bar.width() - LOGO_SIZE - 60.0;
    let galleys = if compact {
        nav_galleys(ui, true)
    } else {
        full_galleys
    };

    let mut left = logo.right() + 14.0;
    for (entry, galley) in NAV_TABS.iter().zip(galleys.iter()) {
        let busy = entry.tab == RedesignNavTab::Activity && activity_running(app);
        left = paint_nav_tab(ui, state, entry.tab, galley, left, bar.center().y, busy) + 2.0;
    }

    let mut right = bar.right();
    if right - left > 44.0 {
        let button = egui::Rect::from_center_size(
            egui::pos2(right - 18.0, bar.center().y),
            egui::vec2(36.0, TAB_HEIGHT),
        );
        let response = ui.interact(button, ui.id().with("arcade_mode"), egui::Sense::click());
        let color = if response.hovered() {
            RedesignTokens::TEXT_BRIGHT()
        } else {
            RedesignTokens::TEXT_SECONDARY()
        };
        ui.painter().text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            "🎮",
            fonts::regular(20.0),
            color,
        );
        action.arcade_mode = response
            .on_hover_text(tr!("Arcade mode, full screen (F11)"))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        right = button.left() - 8.0;
    }
    if right - left > SEARCH_MIN + 280.0 {
        right = paint_own_version(ui, right) - 14.0;
    }
    if right - left > SEARCH_MIN + 150.0 {
        right = paint_mame_version(ui, app, state, right, &mut action) - 14.0;
    }

    // Sit in the middle of the window if possible, otherwise in what remains.
    let free = right - left - 24.0;
    state.search_in_topbar = free >= SEARCH_MIN;
    if state.search_in_topbar {
        let width = free.min(SEARCH_MAX);
        let field_left = (bar.center().x - width / 2.0).clamp(left + 12.0, right - 12.0 - width);
        let area = egui::Rect::from_min_size(
            egui::pos2(field_left, bar.center().y - 17.0),
            egui::vec2(width, 34.0),
        );
        let with_popup = state.screen != RedesignScreen::Library;
        if with_popup {
            action.search = quick_search::keys(ui.ctx(), state);
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let field = super::views::library::show_search_field(&mut child, state, width);
        if with_popup {
            let clicked = quick_search::show(ui.ctx(), app, state, &field);
            action.search = action.search.or(clicked);
            if action.search.is_some() {
                field.surrender_focus();
            }
        } else {
            state.quick.open = false;
        }
    }
    ui.advance_cursor_after_rect(bar);
    action
}

/// The version of OxMameUI itself. Returns its left edge.
fn paint_own_version(ui: &mut egui::Ui, right: f32) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        concat!("OxMameUI ", env!("OXMAMEUI_VERSION")).to_string(),
        fonts::regular(12.5),
        RedesignTokens::TEXT_MUTED(),
    );
    let left = right - galley.size().x;
    let top = ui.max_rect().center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(egui::pos2(left, top), galley, RedesignTokens::TEXT_MUTED());
    left
}

/// The MAME in use, which opens the page where it is chosen. Returns its left edge.
fn paint_mame_version(
    ui: &mut egui::Ui,
    app: &MameApp,
    state: &RedesignState,
    right: f32,
    action: &mut TopBarAction,
) -> f32 {
    let version = app
        .config
        .mame_executables
        .get(app.config.selected_mame_index)
        .and_then(|mame| mame.version.split_whitespace().next())
        .unwrap_or(tr!("not found"));
    let galley = ui.painter().layout_no_wrap(
        trf!("MAME {}", version),
        fonts::regular(12.5),
        egui::Color32::PLACEHOLDER,
    );
    let center_y = ui.max_rect().center().y;
    let rect = egui::Rect::from_min_size(
        egui::pos2(right - galley.size().x, center_y - TAB_HEIGHT / 2.0),
        egui::vec2(galley.size().x, TAB_HEIGHT),
    );
    let response = ui.interact(rect, ui.id().with("mame_version"), egui::Sense::click());
    let color = if response.hovered() {
        RedesignTokens::TEXT_BRIGHT()
    } else {
        RedesignTokens::TEXT_MUTED()
    };
    ui.painter().galley(
        egui::pos2(rect.left(), center_y - galley.size().y / 2.0),
        galley,
        color,
    );
    let stats = &state.sidebar_stats;
    let hint = if stats.games_len > 0 {
        trf!(
            "{} of {} games ready to play. Click to use another MAME.",
            format_count(stats.available.titles),
            format_count(stats.all.titles)
        )
    } else {
        tr!("Click to use another MAME").to_string()
    };
    action.choose_mame = response
        .on_hover_text(hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    rect.left()
}

/// A scan, a download or a check is going on.
fn activity_running(app: &mut MameApp) -> bool {
    matches!(
        app.loading_stage,
        LoadingStage::LoadingMame | LoadingStage::ScanningRoms
    ) || app.mame_versions.is_busy()
        || app.support_files.is_running()
        || app.media_packs.is_running()
        || app.game_videos.is_running()
        || app.game_wheels.is_running()
        || app.rom_check.is_running()
        || app.rom_audit.is_running()
}

fn layout_tab_label(ui: &egui::Ui, label: &str) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(
        label.to_string(),
        fonts::semibold(14.0),
        egui::Color32::PLACEHOLDER,
    )
}

fn nav_galleys(ui: &egui::Ui, compact: bool) -> [Arc<egui::Galley>; 5] {
    std::array::from_fn(|index| {
        let entry = &NAV_TABS[index];
        let label = if compact { entry.short } else { entry.full };
        layout_tab_label(ui, crate::i18n::t(label))
    })
}

fn slot_width(galley: &Arc<egui::Galley>) -> f32 {
    galley.size().x + 2.0 * TAB_PADDING + 2.0
}

/// Draws one tab and returns its right edge.
fn paint_nav_tab(
    ui: &mut egui::Ui,
    state: &mut RedesignState,
    tab: RedesignNavTab,
    galley: &Arc<egui::Galley>,
    left: f32,
    center_y: f32,
    busy: bool,
) -> f32 {
    let label_size = galley.size();
    let rect = egui::Rect::from_min_size(
        egui::pos2(left, center_y - TAB_HEIGHT / 2.0),
        egui::vec2(label_size.x + 2.0 * TAB_PADDING, TAB_HEIGHT),
    );
    let hit = rect.intersect(ui.clip_rect());
    if !hit.is_positive() {
        return rect.right();
    }
    let id = ui.id().with(("redesign_topbar_tab", tab as u8));
    let response = ui.interact(hit, id, egui::Sense::click());
    let active = state.active_nav_tab() == tab;
    let lit = ui.ctx().animate_bool(id, active);
    let fill = if response.hovered() && !active {
        RedesignTokens::BG_HOVER()
    } else {
        RedesignTokens::BG_RAISED().gamma_multiply(lit)
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(17), fill);
    let color = if active || response.hovered() {
        RedesignTokens::TEXT_BRIGHT()
    } else {
        RedesignTokens::TEXT_SECONDARY()
    };
    ui.painter()
        .galley(rect.center() - label_size / 2.0, Arc::clone(galley), color);
    if busy {
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 6.0, rect.top() + 8.0),
            4.0,
            RedesignTokens::ACCENT(),
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let response = if busy {
        response.on_hover_text(tr!("Something is running"))
    } else {
        response
    };
    if response.clicked() {
        state.navigate_to(tab);
    }
    rect.right()
}
