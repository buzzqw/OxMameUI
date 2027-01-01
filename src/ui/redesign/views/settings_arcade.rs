//! The settings page of arcade mode.

use super::super::tokens::RedesignTokens;
use super::super::widgets::{accent_button, secondary_button};
use super::settings::{
    SettingsAction, card, choice_row, page_intro, path_row, percent_row, pick_file,
    settings_header, video_delay_row, video_sound_row,
};
use crate::app::MameApp;
use crate::models::{
    ArcadeBars, ArcadeExit, ArcadeHighlight, ArcadeListPlace, ArcadePicture, ArcadeSettings,
};
use crate::tr;
use crate::ui::panels::video_player;
use eframe::egui;

const SOUNDS: [&str; 7] = ["mp3", "ogg", "opus", "flac", "wav", "m4a", "aac"];

pub(super) fn page(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Arcade mode"),
        tr!(
            "The full-screen list for a gamepad, a sofa or a cabinet. F11, or Start on a gamepad, opens it."
        ),
    );
    ui.add_space(10.0);
    if accent_button(ui, tr!("See it now"))
        .on_hover_text(tr!("F11 brings you back here"))
        .clicked()
    {
        action.open_arcade = true;
    }

    let mut group = |ui: &mut egui::Ui, title, contents: &mut dyn FnMut(&mut egui::Ui) -> bool| {
        ui.add_space(18.0);
        settings_header(ui, title);
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            action.save_config |= contents(ui);
        });
    };
    let preferences = &mut app.config.preferences;

    group(ui, tr!("List of games"), &mut |ui| {
        let arcade = &mut preferences.arcade;
        let mut changed = choice_row(
            ui,
            tr!("Place"),
            &mut arcade.list_place,
            ArcadeListPlace::ALL,
            ArcadeListPlace::label,
        );
        changed |= choice_row(
            ui,
            tr!("Chosen game"),
            &mut arcade.highlight,
            ArcadeHighlight::ALL,
            ArcadeHighlight::label,
        );
        let enlarged = arcade.highlight == ArcadeHighlight::Enlarged;
        let percent = &mut arcade.enlarged_percent;
        changed |= percent_row(ui, tr!("Its size"), percent, 100..=200, enlarged);
        changed
    });

    group(ui, tr!("Picture"), &mut |ui| {
        let arcade = &mut preferences.arcade;
        let mut changed = choice_row(
            ui,
            tr!("Place"),
            &mut arcade.picture,
            ArcadePicture::ALL,
            ArcadePicture::label,
        );
        if arcade.shown_picture() != arcade.picture {
            note(
                ui,
                tr!("With the list in the middle the picture fills the screen."),
            );
        } else if arcade.picture == ArcadePicture::Filled {
            note(
                ui,
                tr!("The edges are cut off. Upright games on a wide screen stay whole."),
            );
        }
        ui.add_enabled_ui(arcade.is_full_screen(), |ui| {
            changed |= choice_row(
                ui,
                tr!("Around it"),
                &mut arcade.bars,
                ArcadeBars::ALL,
                ArcadeBars::label,
            );
        });
        let videos = &mut preferences.arcade_videos;
        changed |= ui
            .checkbox(videos, tr!("Videos of the games in arcade mode"))
            .on_hover_text(tr!("Choose their folder in Images & data"))
            .changed();
        changed |= video_delay_row(ui, preferences);
        changed
    });

    group(ui, tr!("Texts"), &mut |ui| {
        let arcade = &mut preferences.arcade;
        let mut changed = false;
        for (setting, label) in [
            (
                &mut arcade.show_list,
                tr!("Name of the list and number of games"),
            ),
            (
                &mut arcade.show_facts,
                tr!("Name, maker, year and genre of the game"),
            ),
            (&mut arcade.show_keys, tr!("Keys at the bottom")),
        ] {
            changed |= ui.checkbox(setting, label).changed();
        }
        changed
    });

    group(ui, tr!("Sounds"), &mut |ui| {
        let mut changed = video_sound_row(ui, preferences);
        ui.separator();
        changed |= ambience(ui, &mut preferences.arcade);
        changed
    });

    group(ui, tr!("Behavior"), &mut |ui| {
        let attract = &mut preferences.arcade_attract;
        let mut changed = ui
            .checkbox(
                attract,
                tr!("Arcade mode shows other games when it is left alone"),
            )
            .on_hover_text(tr!(
                "After a minute without a touch, a game by chance every few seconds"
            ))
            .changed();
        changed |= choice_row(
            ui,
            tr!("Esc, or B on a gamepad"),
            &mut preferences.arcade.exit,
            ArcadeExit::ALL,
            ArcadeExit::label,
        );
        note(
            ui,
            tr!(
                "The menu can also shut down the computer. F11, or Start on a gamepad, always goes to the library."
            ),
        );
        changed
    });

    ui.add_space(14.0);
    if secondary_button(ui, tr!("Reset arcade mode")).clicked() {
        // The file was looked for by the user: only its volume is reset.
        let ambience = preferences.arcade.ambience.take();
        preferences.arcade = ArcadeSettings {
            ambience,
            ..Default::default()
        };
        preferences.arcade_attract = true;
        preferences.arcade_videos = true;
        action.save_config = true;
    }
}

/// The sound behind arcade mode.
fn ambience(ui: &mut egui::Ui, arcade: &mut ArcadeSettings) -> bool {
    let mut changed = false;
    let path = (arcade.ambience.as_ref()).map(|path| path.display().to_string());
    let shown = path.as_deref().unwrap_or(tr!("not set"));
    if path_row(ui, tr!("Background sound"), shown, tr!("Choose…")) {
        let kinds: [(&str, &[&str]); 1] = [(tr!("Sounds"), &SOUNDS)];
        let title = tr!("Choose a sound for arcade mode");
        if let Some(file) = pick_file(title, arcade.ambience.as_ref(), &kinds) {
            arcade.ambience = Some(file);
            changed = true;
        }
    }
    if arcade.ambience.is_some() {
        if secondary_button(ui, tr!("No background sound")).clicked() {
            arcade.ambience = None;
            changed = true;
        } else if !video_player::can_play_sound() {
            note(
                ui,
                tr!("Sounds cannot be played: install ffplay, a part of ffmpeg, or mpv."),
            );
        }
    }
    let enabled = arcade.ambience.is_some();
    let volume = &mut arcade.ambience_volume;
    let name = tr!("Volume of the background sound");
    changed |= percent_row(ui, name, volume, 0..=100, enabled);
    note(
        ui,
        tr!(
            "Such as the noise of an arcade. It is played again and again, and is silent during a game."
        ),
    );
    changed
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
    );
}
