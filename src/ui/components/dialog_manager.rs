use crate::models::AppConfig;
use crate::ui::components::advanced_mame_settings::AdvancedMameSettingsDialog;
use crate::ui::components::game_properties::GamePropertiesDialog;
use eframe::egui;

/// The windows that open above the screens, each open while it is there.
#[derive(Default)]
pub struct DialogManager {
    game_properties: Option<GamePropertiesDialog>,
    advanced_settings: Option<AdvancedMameSettingsDialog>,
}

impl DialogManager {
    pub fn is_any_dialog_open(&self) -> bool {
        self.game_properties.is_some() || self.advanced_settings.is_some()
    }

    pub fn open_game_properties(&mut self, dialog: GamePropertiesDialog) {
        self.game_properties = Some(dialog);
    }

    /// Open all MAME options, on those that match `search` unless it is empty.
    pub fn open_advanced_settings(&mut self, config: &AppConfig, search: String) {
        self.advanced_settings = Some(AdvancedMameSettingsDialog::searching(config, search));
    }

    /// Draw the open windows. Returns whether the configuration must be saved.
    pub fn render_dialogs(&mut self, ctx: &egui::Context, config: &mut AppConfig) -> bool {
        let mut save = false;
        if let Some(dialog) = &mut self.game_properties {
            let mut open = true;
            save |= dialog.show(ctx, &mut open, config);
            if !open {
                self.game_properties = None;
            }
        }
        if let Some(dialog) = &mut self.advanced_settings {
            let mut open = true;
            save |= dialog.show(ctx, &mut open, config);
            if !open {
                self.advanced_settings = None;
            }
        }
        save
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_stays_open_until_it_is_closed() {
        let config = AppConfig::default();
        let mut manager = DialogManager::default();
        assert!(!manager.is_any_dialog_open());
        manager.open_advanced_settings(&config, String::new());
        let ctx = egui::Context::default();
        crate::ui::redesign::fonts::install(&ctx);
        let mut drawn = config.clone();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert!(!manager.render_dialogs(ctx, &mut drawn));
        });
        assert!(manager.is_any_dialog_open());
    }
}
