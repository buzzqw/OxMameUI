//! The list of keys, opened with F1.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::super::widgets::section_header;
use crate::tr;
use eframe::egui;

const KEYS: [(&str, &[(&str, &str)]); 5] = [
    (
        "Anywhere",
        &[
            ("Ctrl F", "Search"),
            ("Ctrl + and Ctrl −", "Larger or smaller interface"),
            ("F11", "Arcade mode, full screen"),
            ("F1", "This list"),
        ],
    ),
    (
        "In the library",
        &[
            ("Arrows", "Move between games"),
            ("Page Up and Page Down", "Move faster"),
            ("Enter", "Play"),
            ("I", "Open the game's page"),
            ("Space", "Add to or remove from favorites"),
            ("← and → in the list", "Close or open the other versions"),
            ("Ctrl or Shift click", "Select several games"),
            ("Esc", "Clear the search"),
        ],
    ),
    (
        "On a game's page",
        &[("← and →", "Previous or next game"), ("Esc", "Back")],
    ),
    (
        "Arcade mode",
        &[
            ("A–Z", "Search"),
            ("Esc", "Clear the search"),
            ("F2 or Y", "Show favorites"),
        ],
    ),
    (
        "Gamepad",
        &[
            ("Stick or D-pad", "Move"),
            ("A", "Play"),
            ("B", "Back"),
            ("X", "Favorite"),
            ("Y", "Open the game's page"),
            ("LB and RB", "Previous or next list in arcade mode"),
            ("LT and RT", "Move faster"),
            ("Start", "Enter or leave arcade mode"),
        ],
    ),
];

pub fn show(ctx: &egui::Context, open: &mut bool) {
    let modal = egui::Modal::new(egui::Id::new("shortcuts"))
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_PANEL())
                .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()))
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
                .inner_margin(22),
        )
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            ui.set_width((screen.width() - 80.0).clamp(260.0, 460.0));
            ui.label(
                egui::RichText::new(tr!("Keys and buttons"))
                    .font(fonts::bold(20.0))
                    .color(RedesignTokens::TEXT_BRIGHT()),
            );
            egui::ScrollArea::vertical()
                .max_height(screen.height() - 140.0)
                .min_scrolled_height(screen.height() - 140.0)
                .show(ui, |ui| {
                    for (title, keys) in KEYS {
                        ui.add_space(12.0);
                        section_header(ui, crate::i18n::t(title));
                        ui.add_space(4.0);
                        egui::Grid::new(title)
                            .num_columns(2)
                            .min_col_width(170.0)
                            .spacing([16.0, 6.0])
                            .show(ui, |ui| {
                                for (key, what) in keys {
                                    ui.label(
                                        egui::RichText::new(*key)
                                            .font(fonts::semibold(13.0))
                                            .color(RedesignTokens::TEXT_PRIMARY()),
                                    );
                                    ui.label(
                                        egui::RichText::new(crate::i18n::t(what))
                                            .font(fonts::regular(13.0))
                                            .color(RedesignTokens::TEXT_SECONDARY()),
                                    );
                                    ui.end_row();
                                }
                            });
                    }
                });
        });
    if modal.should_close() {
        *open = false;
    }
}
