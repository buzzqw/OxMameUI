//! Lets the user choose the keys that play the games.
//!
//! A click on a key makes the window wait for another one. Keys that cannot
//! be caught that way, such as Ctrl, are in a list beside it.

use crate::models::game_properties::OSDOptions;
use crate::models::keyboard::{
    ALL_CONTROLS, ALL_KEYS, Control, PLAYERS, default_keyboard_bindings, key_label, mame_key,
};
use crate::ui::redesign::fonts;
use crate::{tr, trf};
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;

/// Two players fit beside each other from this width on.
const TWO_COLUMNS: f32 = 400.0;

/// The control that waits for a key.
#[derive(Clone)]
struct Waiting {
    port: String,
    /// The last pass that showed the editor. It does not wait when closed.
    pass: u64,
}

fn waiting_id() -> egui::Id {
    egui::Id::new("control_waiting_for_key")
}

fn waiting(ctx: &egui::Context) -> Option<Waiting> {
    let waiting: Option<Waiting> = ctx.data(|data| data.get_temp(waiting_id()));
    waiting.filter(|waiting| waiting.pass + 1 >= ctx.cumulative_pass_nr())
}

/// Whether the next key is meant for a control and is no shortcut.
pub fn keyboard_capture_active(ctx: &egui::Context) -> bool {
    waiting(ctx).is_some()
}

/// Show the keys. Returns whether something was changed.
pub fn show_keyboard_bindings_editor(ui: &mut egui::Ui, options: &mut OSDOptions) -> bool {
    let was_on = options.use_keyboard_bindings;
    let before = options.keyboard_bindings.clone();
    let mut waits_for = waiting(ui.ctx()).map(|waiting| waiting.port);

    if let Some(port) = &waits_for
        && let Some(pressed) = first_key(ui.ctx())
    {
        // A key that MAME does not know is passed over.
        let key = mame_key(pressed);
        if pressed == egui::Key::Escape {
            waits_for = None;
        } else if let Some(key) = key {
            options.keyboard_bindings.insert(port.clone(), key);
            // Also when it is the same key: the user wants to use it.
            options.use_keyboard_bindings = true;
            waits_for = None;
        }
    }

    show_heading(ui, options);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr!("Use MAME's keys")).clicked() {
            options.keyboard_bindings = default_keyboard_bindings();
            waits_for = None;
        }
        if ui.button(tr!("Remove all keys")).clicked() {
            options.keyboard_bindings.clear();
            waits_for = None;
        }
    });
    ui.add_space(8.0);

    let waited_for = waits_for.clone();
    let columns = if ui.available_width() < TWO_COLUMNS {
        1
    } else {
        2
    };
    let mut show_players = |ui: &mut egui::Ui, players: &[usize]| {
        for row in players.chunks(columns) {
            ui.columns(columns, |columns| {
                for (ui, player) in columns.iter_mut().zip(row) {
                    show_player(ui, *player, &mut options.keyboard_bindings, &mut waits_for);
                }
            });
            ui.add_space(8.0);
        }
    };
    let players: Vec<usize> = (1..=PLAYERS).collect();
    show_players(ui, &players[..2]);
    ui.collapsing(tr!("Players 3 and 4"), |ui| show_players(ui, &players[2..]));

    // A click elsewhere means that the key may stay as it is.
    if waited_for.is_some() && waits_for == waited_for && ui.input(|i| i.pointer.any_click()) {
        waits_for = None;
    }
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| match waits_for {
        Some(port) => data.insert_temp(waiting_id(), Waiting { port, pass }),
        None => data.remove::<Waiting>(waiting_id()),
    });

    let keys_changed = options.keyboard_bindings != before;
    options.use_keyboard_bindings |= keys_changed;
    keys_changed || options.use_keyboard_bindings != was_on
}

fn show_heading(ui: &mut egui::Ui, options: &mut OSDOptions) {
    ui.checkbox(
        &mut options.use_keyboard_bindings,
        tr!("Play with these keys"),
    )
    .on_hover_text(tr!(
        "They are written to a controller file that MAME reads when a game starts, \
             and win over the keys in MAME's default.cfg."
    ));
    let help = if options.use_keyboard_bindings {
        tr!("Click a key and press another. Esc leaves it as it is.")
    } else {
        tr!("MAME uses its own keys. Click one and press another to use yours.")
    };
    ui.label(RichText::new(help).small().weak());

    let shared = shared_keys(&options.keyboard_bindings);
    if options.use_keyboard_bindings && !shared.is_empty() {
        let warning = trf!("Several controls have the same key: {}", shared.join(", "));
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    ui.add_space(8.0);
}

fn first_key(ctx: &egui::Context) -> Option<egui::Key> {
    ctx.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } => Some(*key),
            _ => None,
        })
    })
}

/// The labels of the keys that more than one control has.
fn shared_keys(keys: &BTreeMap<String, String>) -> Vec<String> {
    let mut all: Vec<_> = keys.values().filter(|key| !key.is_empty()).collect();
    all.sort_unstable();
    let mut shared: Vec<_> = (all.windows(2))
        .filter(|pair| pair[0] == pair[1])
        .map(|pair| key_label(pair[0]))
        .collect();
    shared.dedup();
    shared
}

fn show_player(
    ui: &mut egui::Ui,
    player: usize,
    keys: &mut BTreeMap<String, String>,
    waits_for: &mut Option<String>,
) {
    ui.label(RichText::new(trf!("Player {}", player)).font(fonts::semibold(13.0)));
    egui::Grid::new(("keys_of_player", player))
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for control in ALL_CONTROLS.iter().filter(|c| c.player == player) {
                // As high as the key beside it, so that both are on one line.
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    ui.label(control.label);
                });
                show_key(ui, control, keys, waits_for);
                ui.end_row();
            }
        });
}

fn show_key(
    ui: &mut egui::Ui,
    control: &Control,
    keys: &mut BTreeMap<String, String>,
    waits_for: &mut Option<String>,
) {
    let current = keys.get(&control.port).cloned().unwrap_or_default();
    let waits = waits_for.as_ref() == Some(&control.port);
    let text = match () {
        () if waits => RichText::new(tr!("Press a key…")).color(ui.visuals().warn_fg_color),
        () if current.is_empty() => RichText::new(tr!("none")).weak(),
        () => RichText::new(key_label(&current)),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let button = egui::Button::new(text).min_size(egui::vec2(96.0, 24.0));
        if ui.add(button.selected(waits)).clicked() {
            *waits_for = Some(control.port.clone());
        }
        ui.menu_button("▾", |ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    let none = std::iter::once((String::new(), "none".to_owned()));
                    for (key, label) in none.chain(ALL_KEYS.iter().cloned()) {
                        if ui.selectable_label(key == current, label).clicked() {
                            keys.insert(control.port.clone(), key);
                            *waits_for = None;
                            ui.close();
                        }
                    }
                });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton, Pos2};

    /// The editor in a window without a screen.
    struct Editor {
        ctx: egui::Context,
        options: OSDOptions,
        changed: bool,
    }

    impl Editor {
        fn new() -> Self {
            let ctx = egui::Context::default();
            fonts::install(&ctx);
            let mut editor = Self {
                ctx,
                options: OSDOptions::default(),
                changed: false,
            };
            editor.show([]);
            editor.show([]);
            editor
        }

        fn show(&mut self, events: impl Into<Vec<Event>>) -> egui::FullOutput {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                events: events.into(),
                ..Default::default()
            };
            self.ctx.clone().run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.changed = show_keyboard_bindings_editor(ui, &mut self.options);
                });
            })
        }

        fn click(&mut self, text: &str) {
            let output = self.show([]);
            let at = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect().center())
                }
                _ => None,
            });
            let pos = at.unwrap_or_else(|| panic!("{text} is not shown"));
            for pressed in [true, false] {
                let button = Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                self.show([Event::PointerMoved(pos), button]);
            }
        }

        fn press(&mut self, key: Key) {
            self.show([Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }

        fn key(&self, port: &str) -> &str {
            &self.options.keyboard_bindings[port]
        }
    }

    #[test]
    fn a_click_and_a_key_press_change_a_control() {
        let mut editor = Editor::new();
        assert!(!editor.changed && !editor.options.use_keyboard_bindings);
        editor.click("Left Ctrl");
        assert!(keyboard_capture_active(&editor.ctx));
        editor.press(Key::Comma);
        assert!(keyboard_capture_active(&editor.ctx), "MAME has no such key");
        editor.press(Key::K);
        assert!(editor.changed && editor.options.use_keyboard_bindings);
        assert_eq!(editor.key("P1_BUTTON1"), "KEYCODE_K");
        assert!(!keyboard_capture_active(&editor.ctx));
        editor.press(Key::L);
        assert!(!editor.changed);
    }

    #[test]
    fn waiting_ends_with_escape_a_click_elsewhere_or_the_editor() {
        let mut editor = Editor::new();
        editor.click("Left Ctrl");
        editor.press(Key::Escape);
        assert!(!keyboard_capture_active(&editor.ctx));

        editor.click("Left Ctrl");
        editor.click("Player 1");
        assert!(!keyboard_capture_active(&editor.ctx));

        editor.click("Left Ctrl");
        for _ in 0..2 {
            let _ = editor.ctx.run(Default::default(), |_| {});
        }
        assert!(!keyboard_capture_active(&editor.ctx));
        assert_eq!(editor.key("P1_BUTTON1"), "KEYCODE_LCONTROL");
        assert!(!editor.options.use_keyboard_bindings);
    }

    #[test]
    fn keys_of_several_controls_are_named_once() {
        let mut keys = default_keyboard_bindings();
        assert!(shared_keys(&keys).is_empty());
        for port in ["P1_BUTTON1", "P1_BUTTON2", "P1_BUTTON3"] {
            keys.insert(port.to_owned(), "KEYCODE_UP".to_owned());
        }
        assert_eq!(shared_keys(&keys), ["Arrow Up"]);
    }
}
