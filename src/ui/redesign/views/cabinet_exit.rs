//! Ways out of arcade mode, and the menu that offers them.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::cabinet::held;
use crate::models::ArcadeExit;
use crate::tr;
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitChoice {
    Library,
    Quit,
    ShutDown,
    Cancel,
}

impl ExitChoice {
    fn label(self) -> &'static str {
        match self {
            Self::Library => tr!("Go to the library"),
            Self::Quit => tr!("Close OxMameUI"),
            Self::ShutDown => tr!("Shut down the computer"),
            Self::Cancel => tr!("Cancel"),
        }
    }
}

/// What a key does that leaves arcade mode. Only Esc follows the setting: with
/// F11 there is always a way to the settings.
pub fn leaving(exit: ArcadeExit, escape: bool) -> ArcadeExit {
    if escape { exit } else { ArcadeExit::Library }
}

pub struct ExitMenu {
    choices: Vec<ExitChoice>,
    at: usize,
}

impl ExitMenu {
    /// It starts on the choice that does nothing.
    pub fn new(can_shut_down: bool) -> Self {
        let mut choices = vec![ExitChoice::Library, ExitChoice::Quit];
        if can_shut_down {
            choices.push(ExitChoice::ShutDown);
        }
        choices.push(ExitChoice::Cancel);
        let at = choices.len() - 1;
        Self { choices, at }
    }

    fn chosen(&self) -> ExitChoice {
        self.choices[self.at]
    }

    fn step(&mut self, forward: bool) {
        let count = self.choices.len();
        self.at = (self.at + if forward { 1 } else { count - 1 }) % count;
    }

    /// Esc is not here: it closes the menu like it closes a search.
    pub fn keys(&mut self, ctx: &egui::Context) -> Option<ExitChoice> {
        use egui::Key;
        ctx.input(|i| {
            if i.key_pressed(Key::ArrowUp) {
                self.step(false);
            }
            if i.key_pressed(Key::ArrowDown) {
                self.step(true);
            }
            (i.key_pressed(Key::Enter) && !held(i, Key::Enter)).then(|| self.chosen())
        })
    }

    /// Returns the choice that was clicked.
    pub fn draw(&mut self, ui: &mut egui::Ui, unit: f32, is_busy: bool) -> Option<ExitChoice> {
        let screen = ui.max_rect();
        let id = egui::Id::new("cabinet_exit");
        // Clicks beside the menu must not reach the list below it.
        ui.interact(screen, id, egui::Sense::click());
        let painter = ui.painter().clone();
        painter.rect_filled(
            screen,
            egui::CornerRadius::ZERO,
            egui::Color32::from_black_alpha(190),
        );
        let line = 64.0 * unit;
        let width = (560.0 * unit).min(screen.width() - 32.0);
        let warning = if is_busy { 56.0 * unit } else { 0.0 };
        let height = line * self.choices.len() as f32 + 32.0 * unit + warning;
        let area = egui::Rect::from_center_size(screen.center(), egui::vec2(width, height));
        let radius = egui::CornerRadius::same(RedesignTokens::RADIUS_LG);
        painter.rect(
            area,
            radius,
            RedesignTokens::BG_PANEL(),
            egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()),
            egui::StrokeKind::Inside,
        );
        let inside = area.shrink(16.0 * unit);
        let mut clicked = None;
        for (position, choice) in self.choices.iter().enumerate() {
            let top = inside.top() + line * position as f32;
            let row = egui::Rect::from_min_size(
                egui::pos2(inside.left(), top),
                egui::vec2(inside.width(), line),
            );
            let response = ui.interact(row, id.with(position), egui::Sense::click());
            if response.clicked() {
                clicked = Some(*choice);
            }
            let is_chosen = position == self.at;
            if is_chosen {
                painter.rect_filled(row, radius, RedesignTokens::ACCENT());
            } else if response.hovered() {
                painter.rect_filled(row, radius, RedesignTokens::BG_RAISED());
            }
            painter.text(
                row.center(),
                egui::Align2::CENTER_CENTER,
                choice.label(),
                fonts::semibold(24.0 * unit),
                if is_chosen {
                    RedesignTokens::ACCENT_TEXT()
                } else {
                    RedesignTokens::TEXT_PRIMARY()
                },
            );
        }
        if is_busy {
            let text = painter.layout(
                tr!("Videos or logos are still being made").to_owned(),
                fonts::regular(17.0 * unit),
                RedesignTokens::TEXT_SECONDARY(),
                inside.width(),
            );
            let left = inside.center().x - text.size().x / 2.0;
            let top = inside.bottom() - warning / 2.0 - text.size().y / 2.0;
            painter.galley(
                egui::pos2(left, top),
                text,
                RedesignTokens::TEXT_SECONDARY(),
            );
        }
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_starts_on_cancel() {
        let mut menu = ExitMenu::new(true);
        assert_eq!(menu.chosen(), ExitChoice::Cancel);
        menu.step(true);
        assert_eq!(menu.chosen(), ExitChoice::Library);
        menu.step(false);
        menu.step(false);
        assert_eq!(menu.chosen(), ExitChoice::ShutDown);
        let menu = ExitMenu::new(false);
        assert_eq!(menu.chosen(), ExitChoice::Cancel);
        assert!(!menu.choices.contains(&ExitChoice::ShutDown));
    }

    #[test]
    fn escape_follows_the_setting_and_f11_the_library() {
        for &exit in ArcadeExit::ALL {
            assert_eq!(leaving(exit, true), exit);
            assert_eq!(leaving(exit, false), ArcadeExit::Library);
        }
    }
}
