//! The searches that the user has given a name, in the sidebar of the library.

use super::super::fonts;
use super::super::state::RedesignState;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{accent_button, secondary_button, section_header, text_link};
use super::library::draw_filter_entry;
use crate::app::MameApp;
use crate::models::{AppConfig, SavedFilter};
use crate::{tr, trf};
use eframe::egui;

/// What is asked in the window that is open.
pub enum FilterDialog {
    Save { name: String },
    Rename { old: String, name: String },
    Delete { name: String },
}

impl AppConfig {
    fn saved_filter(&self, name: &str) -> Option<&SavedFilter> {
        self.saved_filters.iter().find(|filter| filter.name == name)
    }

    /// Keep a filter under a name, in place of the one that has it.
    fn save_filter(&mut self, name: &str, query: &str) {
        match (self.saved_filters.iter_mut()).find(|filter| filter.name == name) {
            Some(filter) => filter.query = query.to_owned(),
            None => self.saved_filters.push(SavedFilter {
                name: name.to_owned(),
                query: query.to_owned(),
            }),
        }
        self.sort_filters();
        self.active_filter = Some(name.to_owned());
    }

    fn rename_filter(&mut self, old: &str, name: &str) {
        for filter in &mut self.saved_filters {
            if filter.name == old {
                filter.name = name.to_owned();
            }
        }
        if self.active_filter.as_deref() == Some(old) {
            self.active_filter = Some(name.to_owned());
        }
        self.sort_filters();
    }

    fn delete_filter(&mut self, name: &str) {
        self.saved_filters.retain(|filter| filter.name != name);
        if self.active_filter.as_deref() == Some(name) {
            self.active_filter = None;
        }
    }

    fn sort_filters(&mut self) {
        (self.saved_filters).sort_by_cached_key(|filter| filter.name.to_lowercase());
    }
}

pub fn show_section(ui: &mut egui::Ui, app: &mut MameApp, state: &mut RedesignState) {
    // The box was emptied, not just while another text is being typed.
    if app.config.active_filter.is_some()
        && state.search_text_buf.trim().is_empty()
        && !state.search_had_focus
    {
        app.config.active_filter = None;
        app.save_config();
    }
    let text = state.search_text_buf.trim().to_owned();
    let active = app.config.active_filter.clone();
    let saved = active
        .as_deref()
        .and_then(|name| app.config.saved_filter(name));
    let changed = saved.is_some_and(|filter| filter.query != text);
    let can_save = !text.is_empty() && (saved.is_none() || changed);

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        section_header(ui, tr!("My filters"));
    });
    // On a line of its own: next to the title it would not fit in every language.
    if can_save {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let (label, hint) = if changed {
                (
                    tr!("Save the changes"),
                    tr!("Keep the changes to the filter in use"),
                )
            } else {
                (
                    tr!("Save the current search…"),
                    tr!("Keep what is in the search box as a filter"),
                )
            };
            let accent = RedesignTokens::ACCENT();
            let save = text_link(ui, label, fonts::semibold(12.0), accent);
            if save.on_hover_text(hint).clicked() {
                match &active {
                    Some(name) if changed => {
                        app.config.save_filter(name, &text);
                        app.save_config();
                    }
                    _ => open(
                        state,
                        FilterDialog::Save {
                            name: String::new(),
                        },
                    ),
                }
            }
        });
    }
    ui.add_space(4.0);
    if app.config.saved_filters.is_empty() && !can_save {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 2))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(tr!(
                        "Type in the search box above, such as -c:chess, then save the search here."
                    ))
                    .size(12.0)
                    .color(RedesignTokens::TEXT_MUTED()),
                );
            });
    }
    for filter in app.config.saved_filters.clone() {
        let selected = active.as_deref() == Some(filter.name.as_str());
        let marked = if selected && changed {
            format!("{} *", filter.name)
        } else {
            filter.name.clone()
        };
        let row = draw_filter_entry(ui, selected, None, &marked, None, 30.0);
        let menu = egui::Rect::from_center_size(
            egui::pos2(row.rect.right() - 24.0, row.rect.center().y),
            egui::vec2(24.0, 22.0),
        );
        // A part of its own, so that the rows keep their places.
        let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(menu).id_salt(&filter.name));
        corner.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        corner.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
        corner.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
        corner.menu_button("…", |ui| {
            if selected && changed && ui.button(tr!("Save as new…")).clicked() {
                open(
                    state,
                    FilterDialog::Save {
                        name: String::new(),
                    },
                );
                ui.close();
            }
            if ui.button(tr!("Rename…")).clicked() {
                let name = filter.name.clone();
                open(
                    state,
                    FilterDialog::Rename {
                        old: name.clone(),
                        name,
                    },
                );
                ui.close();
            }
            if ui.button(tr!("Delete…")).clicked() {
                let name = filter.name.clone();
                open(state, FilterDialog::Delete { name });
                ui.close();
            }
        });
        if row.on_hover_text(&filter.query).clicked() {
            if selected {
                app.config.active_filter = None;
                state.set_search("");
            } else {
                app.config.active_filter = Some(filter.name.clone());
                state.set_search(&filter.query);
            }
            app.save_config();
            ui.ctx().request_repaint();
        }
    }
}

fn open(state: &mut RedesignState, dialog: FilterDialog) {
    state.filter_dialog = Some(dialog);
    state.filter_dialog_opened = true;
}

/// The window that asks for a name, or before a filter is deleted.
pub fn show_dialog(ctx: &egui::Context, app: &mut MameApp, state: &mut RedesignState) {
    let Some(mut dialog) = state.filter_dialog.take() else {
        return;
    };
    let just_opened = std::mem::take(&mut state.filter_dialog_opened);
    let mut done = false;
    let modal = egui::Modal::new(egui::Id::new("saved_filter"))
        .frame(
            egui::Frame::new()
                .fill(RedesignTokens::BG_PANEL())
                .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()))
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
                .inner_margin(22),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.0).clamp(220.0, 360.0));
            let title = match &dialog {
                FilterDialog::Save { .. } => tr!("Save the filter"),
                FilterDialog::Rename { .. } => tr!("Rename the filter"),
                FilterDialog::Delete { .. } => tr!("Delete the filter?"),
            };
            ui.label(
                egui::RichText::new(title)
                    .font(fonts::bold(18.0))
                    .color(RedesignTokens::TEXT_BRIGHT()),
            );
            ui.add_space(10.0);
            let taken = |name: &str| app.config.saved_filter(name.trim()).is_some();
            let mut entered = false;
            let (label, ready) = match &mut dialog {
                FilterDialog::Save { name } => {
                    note(ui, state.search_text_buf.trim());
                    entered = name_field(ui, name, just_opened);
                    if taken(name) {
                        note(ui, tr!("A filter has this name: it will be replaced."));
                        (tr!("Replace"), true)
                    } else {
                        (tr!("Save"), !name.trim().is_empty())
                    }
                }
                FilterDialog::Rename { old, name } => {
                    entered = name_field(ui, name, just_opened);
                    let other = name.trim() != old.as_str() && taken(name);
                    if other {
                        note(ui, tr!("Another filter has this name."));
                    }
                    (tr!("Rename"), !other && !name.trim().is_empty())
                }
                FilterDialog::Delete { name } => {
                    note(
                        ui,
                        &trf!("“{}” is removed from the list. No game is deleted.", name),
                    );
                    (tr!("Delete"), true)
                }
            };
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let pressed = ui
                    .add_enabled_ui(ready, |ui| accent_button(ui, label))
                    .inner
                    .clicked();
                if ready && (pressed || entered) {
                    match &dialog {
                        FilterDialog::Save { name } => {
                            let query = state.search_text_buf.trim();
                            app.config.save_filter(name.trim(), query);
                        }
                        FilterDialog::Rename { old, name } => {
                            app.config.rename_filter(old, name.trim());
                        }
                        FilterDialog::Delete { name } => app.config.delete_filter(name),
                    }
                    app.save_config();
                    done = true;
                }
                done |= secondary_button(ui, tr!("Cancel")).clicked();
            });
        });
    if !done && !modal.should_close() {
        state.filter_dialog = Some(dialog);
        return;
    }
    // The key that closed it must not start a game in the library as well.
    ctx.input_mut(|input| {
        for key in [egui::Key::Enter, egui::Key::Escape] {
            input.consume_key(egui::Modifiers::NONE, key);
        }
    });
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(6.0);
}

/// Returns whether Enter was pressed in it.
fn name_field(ui: &mut egui::Ui, name: &mut String, focus: bool) -> bool {
    let field = ui.add(
        egui::TextEdit::singleline(name)
            .hint_text(tr!("Name of the filter"))
            .desired_width(f32::INFINITY),
    );
    if focus {
        field.request_focus();
    }
    ui.add_space(6.0);
    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(config: &AppConfig) -> Vec<&str> {
        (config.saved_filters.iter())
            .map(|filter| filter.name.as_str())
            .collect()
    }

    #[test]
    fn filters_are_saved_changed_renamed_and_deleted() {
        let mut config = AppConfig::default();
        config.save_filter("No chess", "-c:chess");
        config.save_filter("capcom", "capcom");
        assert_eq!(names(&config), ["capcom", "No chess"]);
        assert_eq!(config.active_filter.as_deref(), Some("capcom"));

        config.save_filter("capcom", "capcom 1992");
        assert_eq!(config.saved_filter("capcom").unwrap().query, "capcom 1992");
        assert_eq!(config.saved_filters.len(), 2);

        config.rename_filter("capcom", "Of 1992");
        assert_eq!(names(&config), ["No chess", "Of 1992"]);
        assert_eq!(config.active_filter.as_deref(), Some("Of 1992"));

        config.delete_filter("No chess");
        assert_eq!(config.active_filter.as_deref(), Some("Of 1992"));
        config.delete_filter("Of 1992");
        assert!(config.saved_filters.is_empty() && config.active_filter.is_none());
    }

    #[test]
    fn filters_are_still_there_after_a_restart() {
        let mut config = AppConfig::default();
        config.save_filter("No chess", "-c:\"board game\" -chesspro");
        let read: AppConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(read.saved_filters, config.saved_filters);
        assert_eq!(read.active_filter, config.active_filter);
    }
}
