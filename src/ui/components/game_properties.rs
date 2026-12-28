//! Editor for the options passed to MAME, for one game or for every game.

use super::keyboard_editor::{keyboard_capture_active, show_keyboard_bindings_editor};
use crate::models::game_properties::*;
use crate::models::{AppConfig, Game};
use crate::ui::redesign::fonts;
use crate::ui::redesign::tokens::RedesignTokens;
use crate::ui::redesign::widgets::{accent_button, card_frame, secondary_button, sidebar_row};
use crate::{tr, trf};
use eframe::egui;
use std::path::{Path, PathBuf};

const LABEL_COLUMN_WIDTH: f32 = 190.0;
const CONTROL_COLUMN_WIDTH: f32 = 220.0;
const DIALOG_TOP_BAR: f32 = 66.0;
const DIALOG_BOTTOM_BAR: f32 = 56.0;
const DIALOG_MIN_WIDTH: f32 = 420.0;
const DIALOG_MAX_WIDTH: f32 = 840.0;
const DIALOG_MIN_HEIGHT: f32 = 320.0;
const DIALOG_MAX_HEIGHT: f32 = 660.0;
const DIALOG_MARGIN_X: f32 = 48.0;
const DIALOG_MARGIN_Y: f32 = 64.0;
const NARROW_BREAKPOINT: f32 = 640.0;
const NAV_WIDTH_NARROW: f32 = 136.0;
const NAV_WIDTH_WIDE: f32 = 172.0;
const BROWSE_BUTTON_RESERVE: f32 = 92.0;

const RESOLUTION_PRESETS: &[(u32, u32, &str)] = &[
    (640, 480, "640 × 480"),
    (800, 600, "800 × 600"),
    (1024, 768, "1024 × 768"),
    (1280, 720, "1280 × 720"),
    (1920, 1080, "1920 × 1080"),
    (2560, 1440, "2560 × 1440"),
    (3840, 2160, "3840 × 2160"),
];

pub struct GamePropertiesDialog {
    properties: GameProperties,
    baseline: GameProperties,
    active_page: PropertiesTab,
    /// Edits the options for all games. Settings already lists the pages, so
    /// the editor then shows only the chosen one.
    default_scope: bool,
    /// Title of the game; empty for the options for all games.
    heading: String,
    installed_effects: Vec<String>,
}

/// The pages of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertiesTab {
    Display,
    Picture,
    Screen,
    Sound,
    OSDOptions,
    Miscellaneous,
    Advanced,
    SDLDrivers,
}

impl PropertiesTab {
    const ALL: [Self; 8] = [
        Self::Display,
        Self::Picture,
        Self::Screen,
        Self::Sound,
        Self::OSDOptions,
        Self::Miscellaneous,
        Self::Advanced,
        Self::SDLDrivers,
    ];

    fn caption(self) -> &'static str {
        match self {
            Self::Display => tr!("Display"),
            Self::Picture => tr!("Picture"),
            Self::Screen => tr!("Speed & sync"),
            Self::Sound => tr!("Sound"),
            Self::OSDOptions => tr!("Controls"),
            Self::Miscellaneous => tr!("Launch"),
            Self::Advanced => tr!("Renderer"),
            Self::SDLDrivers => tr!("System drivers"),
        }
    }
}

/// How the image fills the screen: one choice for MAME's four stretch switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stretch {
    Fill,
    Horizontal,
    Vertical,
    ByOrientation,
    WholeNumbers,
}

impl Stretch {
    fn of(display: &DisplayProperties) -> Self {
        if display.auto_select_stretch_axis {
            return Self::ByOrientation;
        }
        if !display.use_non_integer_scaling {
            return Self::WholeNumbers;
        }
        match (display.stretch_only_x_axis, display.stretch_only_y_axis) {
            (true, false) => Self::Horizontal,
            (false, true) => Self::Vertical,
            _ => Self::Fill,
        }
    }

    fn store(self, display: &mut DisplayProperties) {
        display.auto_select_stretch_axis = self == Self::ByOrientation;
        display.use_non_integer_scaling = self != Self::WholeNumbers;
        display.stretch_only_x_axis = self == Self::Horizontal;
        display.stretch_only_y_axis = self == Self::Vertical;
    }
}

impl GamePropertiesDialog {
    /// Open the properties editor directly on the page the user asked for
    /// (used by the game context menu and the default-settings shortcuts).
    pub fn new_for_tab_with_config(
        game: Option<&Game>,
        config: &AppConfig,
        selected_tab: PropertiesTab,
    ) -> Self {
        let mut dialog = Self::new_with_config(game, config);
        dialog.active_page = selected_tab;
        dialog
    }

    pub fn new_with_config(game: Option<&Game>, config: &AppConfig) -> Self {
        let properties = game.map_or_else(
            || config.default_game_properties.clone(),
            |game| {
                config
                    .game_properties
                    .get(&game.name)
                    .cloned()
                    .unwrap_or_else(|| shared_for_game(config, &game.name))
            },
        );
        let default_scope = game.is_none();
        let heading = game.map_or_else(String::new, |game| game.description.clone());

        Self {
            baseline: properties.clone(),
            properties,
            active_page: PropertiesTab::Display,
            default_scope,
            heading,
            installed_effects: installed_chains(&chain_directories(config)),
        }
    }

    /// Returns true when the options were saved into `config`.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, config: &mut AppConfig) -> bool {
        let screen = ctx.screen_rect().size();
        let max_width = if self.default_scope {
            DIALOG_MAX_WIDTH - NAV_WIDTH_WIDE
        } else {
            DIALOG_MAX_WIDTH
        };
        let size = egui::vec2(
            (screen.x - DIALOG_MARGIN_X).clamp(DIALOG_MIN_WIDTH, max_width),
            (screen.y - DIALOG_MARGIN_Y).clamp(DIALOG_MIN_HEIGHT, DIALOG_MAX_HEIGHT),
        );
        let changed = self.properties != self.baseline;
        // Read first: Esc then cancels the choice of a key, not the editor.
        let choosing_key = keyboard_capture_active(ctx);
        let mut save = false;
        let mut close = false;

        let frame = egui::Frame::new()
            .fill(RedesignTokens::BG_ROOT())
            .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()))
            .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG));
        let modal = egui::Modal::new(egui::Id::new("game_properties"))
            .frame(frame)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let top_bar = rect.with_max_y(rect.top() + DIALOG_TOP_BAR);
                let bottom_bar = rect.with_min_y(rect.bottom() - DIALOG_BOTTOM_BAR);
                let body = egui::Rect::from_min_max(top_bar.left_bottom(), bottom_bar.right_top());
                let nav_split = body.left()
                    + if self.default_scope {
                        0.0
                    } else if size.x < NARROW_BREAKPOINT {
                        NAV_WIDTH_NARROW
                    } else {
                        NAV_WIDTH_WIDE
                    };

                let separator = egui::Stroke::new(1.0_f32, RedesignTokens::BORDER());
                ui.painter()
                    .hline(rect.x_range(), top_bar.bottom(), separator);
                ui.painter()
                    .hline(rect.x_range(), bottom_bar.top(), separator);

                let horizontal = egui::Layout::left_to_right(egui::Align::Center);
                let vertical = egui::Layout::top_down(egui::Align::Min);

                fixed_region(
                    ui,
                    egui::UiBuilder::new()
                        .max_rect(top_bar.shrink2(egui::vec2(20.0, 11.0)))
                        .layout(vertical),
                    |ui| self.draw_heading(ui, config),
                );
                if !self.default_scope {
                    ui.painter().vline(nav_split, body.y_range(), separator);
                    fixed_region(
                        ui,
                        egui::UiBuilder::new()
                            .max_rect(body.with_max_x(nav_split).shrink2(egui::vec2(8.0, 10.0)))
                            .layout(vertical),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for tab in PropertiesTab::ALL {
                                self.draw_nav_button(ui, tab);
                            }
                        },
                    );
                }
                fixed_region(
                    ui,
                    egui::UiBuilder::new()
                        .max_rect(body.with_min_x(nav_split + 1.0))
                        .layout(vertical),
                    |ui| {
                        ui.set_clip_rect(
                            body.with_min_x(nav_split + 1.0)
                                .shrink2(egui::vec2(0.0, 1.0)),
                        );
                        egui::ScrollArea::vertical()
                            // Every page keeps its own scroll position.
                            .id_salt(self.active_page.caption())
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Frame::new()
                                    .inner_margin(egui::Margin::symmetric(20, 16))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.spacing_mut().item_spacing.y = 8.0;
                                        self.draw_active_page(ui);
                                    });
                            });
                    },
                );
                fixed_region(
                    ui,
                    egui::UiBuilder::new()
                        .max_rect(bottom_bar.shrink2(egui::vec2(20.0, 10.0)))
                        .layout(horizontal),
                    |ui| {
                        // Settings has its own reset for the options for all games.
                        if !self.default_scope
                            && ui
                                .add_enabled_ui(self.can_reset(config), |ui| {
                                    secondary_button(ui, tr!("Reset to shared options"))
                                        .on_hover_text(tr!(
                                            "Make this game follow the options for all games again"
                                        ))
                                })
                                .inner
                                .clicked()
                        {
                            self.properties = shared_for_game(config, &self.properties.game_name);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            save = ui
                                .add_enabled_ui(changed, |ui| accent_button(ui, tr!("Save")))
                                .inner
                                .clicked();
                            close = secondary_button(
                                ui,
                                if changed { tr!("Cancel") } else { tr!("Close") },
                            )
                            .clicked();
                            if changed && size.x >= NARROW_BREAKPOINT {
                                ui.label(muted_text(tr!("Unsaved changes")));
                            }
                        });
                    },
                );
            });

        // Esc and a click outside close the editor, but never lose changes.
        close |= modal.should_close() && !changed && !choosing_key;

        if save {
            self.apply_changes(config);
            *open = false;
        } else if close {
            self.discard_changes();
            *open = false;
        }
        save
    }

    fn discard_changes(&mut self) {
        self.properties = self.baseline.clone();
    }

    fn can_reset(&self, config: &AppConfig) -> bool {
        !same_options(&self.properties, &config.default_game_properties)
    }

    fn apply_changes(&mut self, config: &mut AppConfig) {
        let name = self.properties.game_name.clone();
        if self.default_scope {
            config.default_game_properties = self.properties.clone();
        } else if same_options(&self.properties, &config.default_game_properties) {
            // Nothing of its own: let the game follow the shared options.
            config.game_properties.remove(&name);
        } else {
            config.game_properties.insert(name, self.properties.clone());
        }
        self.baseline = self.properties.clone();
    }

    fn draw_heading(&self, ui: &mut egui::Ui, config: &AppConfig) {
        ui.spacing_mut().item_spacing.y = 3.0;
        let heading = if self.default_scope {
            trf!("{} for all games", self.active_page.caption())
        } else {
            self.heading.clone()
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(heading)
                    .font(fonts::bold(17.0))
                    .color(RedesignTokens::TEXT_BRIGHT()),
            )
            .truncate(),
        );
        let subtitle = if self.default_scope {
            tr!("Used by every game that has no options of its own")
        } else if config
            .game_properties
            .contains_key(&self.properties.game_name)
        {
            tr!("This game has its own options")
        } else {
            tr!("This game follows the options for all games. Changes here affect only this game")
        };
        ui.add(egui::Label::new(muted_text(subtitle)).truncate());
    }

    fn draw_nav_button(&mut self, ui: &mut egui::Ui, tab: PropertiesTab) {
        let selected = self.active_page == tab;
        let response = sidebar_row(ui, selected, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tab.caption())
                        .font(fonts::semibold(13.0))
                        .color(if selected {
                            RedesignTokens::TEXT_BRIGHT()
                        } else {
                            RedesignTokens::TEXT_SECONDARY()
                        }),
                )
                .selectable(false),
            );
        });
        if response.clicked() {
            self.active_page = tab;
        }
    }

    fn draw_active_page(&mut self, ui: &mut egui::Ui) {
        let page = self.active_page;
        let Self {
            properties,
            installed_effects,
            ..
        } = self;
        match page {
            PropertiesTab::Display => {
                display_tab(ui, &mut properties.display, &mut properties.miscellaneous);
            }
            PropertiesTab::Picture => {
                picture_tab(
                    ui,
                    &mut properties.display,
                    &mut properties.screen,
                    &mut properties.miscellaneous,
                );
            }
            PropertiesTab::Screen => {
                speed_tab(ui, &mut properties.display, &mut properties.screen);
            }
            PropertiesTab::Sound => sound_tab(ui, &mut properties.sound),
            PropertiesTab::OSDOptions => {
                controls_tab(
                    ui,
                    &mut properties.osd_options,
                    &mut properties.sdl_options,
                    &mut properties.miscellaneous,
                );
            }
            PropertiesTab::Miscellaneous => {
                launch_tab(
                    ui,
                    &mut properties.miscellaneous,
                    &mut properties.screen,
                    &mut properties.osd_options,
                );
            }
            PropertiesTab::Advanced => {
                renderer_tab(
                    ui,
                    &mut properties.display,
                    &mut properties.advanced,
                    installed_effects,
                );
            }
            PropertiesTab::SDLDrivers => {
                drivers_tab(ui, &mut properties.sdl_options, &mut properties.osd_options);
            }
        }
    }
}

// Pages ------------------------------------------------------------------------

fn display_tab(ui: &mut egui::Ui, display: &mut DisplayProperties, misc: &mut MiscProperties) {
    card_section(ui, tr!("Window"), |ui| {
        labeled_row(ui, tr!("Show the game"), |ui| {
            dropdown_choice(
                ui,
                "window_mode",
                &mut display.run_in_window,
                &[(true, tr!("In a window")), (false, tr!("Full screen"))],
            );
        });
        if display.run_in_window {
            checkbox_toggle(
                ui,
                &mut display.start_out_maximized,
                tr!("Start maximized"),
                "",
            );
        }
        labeled_row(ui, tr!("Video output"), |ui| {
            video_mode_picker(ui, &mut display.video_mode);
        });
        row_hint(ui, video_mode_description(display.video_mode));
    });

    card_section(ui, tr!("Size and shape"), |ui| {
        labeled_row(ui, tr!("Resolution"), |ui| {
            resolution_dropdown(ui, &mut misc.resolution);
        });
        checkbox_toggle(
            ui,
            &mut misc.switch_resolutions_to_fit,
            tr!("Switch the monitor to the closest resolution"),
            tr!("Full screen only"),
        );
        checkbox_toggle(
            ui,
            &mut display.enforce_aspect_ratio,
            tr!("Keep the original proportions"),
            "",
        );
        labeled_row(ui, tr!("Screen proportions"), |ui| {
            dropdown_choice(
                ui,
                "aspect",
                &mut misc.autoselect_aspect,
                &[(true, tr!("Automatic")), (false, tr!("Custom"))],
            );
            if !misc.autoselect_aspect {
                ui.add(egui::DragValue::new(&mut misc.aspect_ratio.0).range(1..=50));
                ui.label(":");
                ui.add(egui::DragValue::new(&mut misc.aspect_ratio.1).range(1..=50));
            }
        });
        let mut stretch = Stretch::of(display);
        labeled_row(ui, tr!("Scaling"), |ui| {
            dropdown_choice(
                ui,
                "stretch",
                &mut stretch,
                &[
                    (Stretch::Fill, tr!("Fill the available space")),
                    (Stretch::Horizontal, tr!("Exact height, stretched width")),
                    (Stretch::Vertical, tr!("Exact width, stretched height")),
                    (Stretch::ByOrientation, tr!("Choose by game orientation")),
                    (Stretch::WholeNumbers, tr!("Whole multiples only")),
                ],
            );
        });
        if stretch != Stretch::of(display) {
            stretch.store(display);
        }
        if stretch != Stretch::Fill {
            checkbox_toggle(
                ui,
                &mut display.overscan_on_targets,
                tr!("Let the image go slightly past the edges"),
                tr!("Overscan, for whole-multiple scaling"),
            );
            labeled_row(ui, tr!("Fixed scale"), |ui| {
                let mut factors = [
                    (tr!("Width"), &mut display.horizontal_scale_factor),
                    (tr!("Height"), &mut display.vertical_scale_factor),
                ];
                for (axis, factor) in &mut factors {
                    ui.label(*axis);
                    ui.add(
                        egui::DragValue::new(*factor)
                            .range(0..=10)
                            .speed(0.05)
                            .custom_formatter(|value, _| {
                                if value < 1.0 {
                                    tr!("Auto").to_string()
                                } else {
                                    trf!("{}×", format!("{value:.0}"))
                                }
                            }),
                    );
                }
            });
        }
    });

    card_section(ui, tr!("Rotation"), |ui| {
        labeled_row(ui, tr!("Rotate the image"), |ui| {
            dropdown_choice(
                ui,
                "rotation",
                &mut display.rotation,
                &[
                    (RotationMode::Default, tr!("As the game needs")),
                    (RotationMode::Rotate0, tr!("Never")),
                    (RotationMode::Rotate90, tr!("90° clockwise")),
                    (RotationMode::Rotate180, "180°"),
                    (RotationMode::Rotate270, tr!("90° counter-clockwise")),
                ],
            );
        });
        checkbox_grid(
            ui,
            [
                (
                    &mut display.auto_rotate_right,
                    tr!("Turn vertical games right"),
                    tr!("For a monitor that you turn on its side"),
                ),
                (
                    &mut display.auto_rotate_left,
                    tr!("Turn vertical games left"),
                    tr!("For a monitor that you turn on its side"),
                ),
                (
                    &mut display.flip_screen_left_right,
                    tr!("Mirror left to right"),
                    "",
                ),
                (
                    &mut display.flip_screen_upside_down,
                    tr!("Flip upside down"),
                    "",
                ),
            ],
        );
    });

    card_section(ui, tr!("Monitors"), |ui| {
        labeled_row(ui, tr!("Game windows"), |ui| {
            ui.add(
                egui::DragValue::new(&mut misc.num_screens)
                    .range(1..=4)
                    .speed(0.05),
            );
        });
        labeled_row(ui, tr!("Monitor"), |ui| {
            let monitors = [
                (ScreenSelection::Default, tr!("Default")),
                (ScreenSelection::Screen(1), tr!("Screen 1")),
                (ScreenSelection::Screen(2), tr!("Screen 2")),
                (ScreenSelection::Screen(3), tr!("Screen 3")),
                (ScreenSelection::Screen(4), tr!("Screen 4")),
            ];
            dropdown_choice(ui, "screen_number", &mut misc.screen_number, &monitors);
        });
        labeled_row(ui, tr!("View"), |ui| {
            view_selection_field(ui, &mut misc.view);
        });
    });
}

fn picture_tab(
    ui: &mut egui::Ui,
    display: &mut DisplayProperties,
    screen: &mut ScreenProperties,
    misc: &mut MiscProperties,
) {
    card_section(ui, tr!("Color"), |ui| {
        resettable_slider(
            ui,
            tr!("Brightness"),
            &mut display.brightness_correction,
            0.1..=2.0,
            1.0,
        );
        resettable_slider(
            ui,
            tr!("Contrast"),
            &mut display.contrast_correction,
            0.1..=2.0,
            1.0,
        );
        resettable_slider(
            ui,
            tr!("Gamma"),
            &mut display.gamma_correction,
            0.1..=3.0,
            1.0,
        );
        resettable_slider(
            ui,
            tr!("Brightness when paused"),
            &mut display.pause_brightness,
            0.0..=1.0,
            0.65,
        );
    });

    card_section(ui, tr!("Sharpness and effects"), |ui| {
        labeled_row(ui, tr!("Enlarge pixels before scaling"), |ui| {
            ui.add(
                egui::DragValue::new(&mut display.bitmap_prescaling)
                    .range(1..=8)
                    .speed(0.05)
                    .suffix("×"),
            )
            .on_hover_text(tr!("Higher values keep the pixels sharper"));
        });
        labeled_row(ui, tr!("Overlay effect"), |ui| {
            let mut effect = screen.effect.clone().filter(|e| e != "none");
            if optional_path_field(ui, &mut effect, tr!("None"), None) {
                screen.effect = effect;
            }
        });
        row_hint(
            ui,
            tr!("Name of a PNG in the artwork folder, for example scanlines"),
        );
        // Either switch asks MAME for the same thing.
        let mut smooth = display.use_bilinear_filtering || misc.bilinear;
        if checkbox_toggle(
            ui,
            &mut smooth,
            tr!("Always smooth the image"),
            tr!("MAME already smooths unless its own configuration turns it off"),
        ) {
            display.use_bilinear_filtering = smooth;
            misc.bilinear = smooth;
        }
        checkbox_grid(
            ui,
            [
                (
                    &mut misc.crop,
                    tr!("Crop artwork to the screen"),
                    tr!("More room for the game, less for the cabinet art"),
                ),
                (
                    &mut misc.burnin,
                    tr!("Save a burn-in snapshot"),
                    tr!("Writes an image of the wear a real screen would show"),
                ),
            ],
        );
    });
}

fn speed_tab(ui: &mut egui::Ui, display: &mut DisplayProperties, screen: &mut ScreenProperties) {
    card_section(ui, tr!("Speed"), |ui| {
        checkbox_toggle(
            ui,
            &mut display.throttle,
            tr!("Run at the original speed"),
            tr!("When off, the game runs as fast as the computer allows"),
        );
        labeled_row(ui, tr!("Game speed"), |ui| {
            ui.spacing_mut().slider_width = control_column_width(ui);
            ui.add_enabled(
                display.throttle,
                egui::Slider::new(&mut screen.emulation_speed, 0.1..=2.0)
                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.0))
                    .custom_parser(|text| {
                        let percent: f64 = text.trim().trim_end_matches('%').parse().ok()?;
                        Some(percent / 100.0)
                    }),
            );
        });
        checkbox_toggle(
            ui,
            &mut screen.auto_frameskip,
            tr!("Skip frames automatically when the computer is slow"),
            "",
        );
        labeled_row(ui, tr!("Frames to skip"), |ui| {
            ui.add(
                egui::DragValue::new(&mut screen.frameskip_value)
                    .range(0..=10)
                    .speed(0.05),
            );
            ui.label(muted_text(if screen.auto_frameskip {
                tr!("at most")
            } else {
                tr!("0 draws every frame")
            }));
        });
    });

    card_section(ui, tr!("Synchronization"), |ui| {
        checkbox_grid(
            ui,
            [
                (
                    &mut screen.wait_for_vertical_sync,
                    tr!("Wait for vertical sync"),
                    tr!("Avoids tearing"),
                ),
                (
                    &mut screen.sync_to_monitor_refresh,
                    tr!("Follow the monitor's refresh"),
                    tr!("Sets the speed by the monitor instead of the clock"),
                ),
                (
                    &mut screen.refresh_speed,
                    tr!("Slow down to match the monitor"),
                    tr!("Keeps the game below the monitor's refresh rate"),
                ),
                (
                    &mut screen.low_latency,
                    tr!("Reduce input delay"),
                    tr!("Draws the frame before waiting, for faster controls"),
                ),
                (
                    &mut screen.sleep_when_idle,
                    tr!("Free the processor when idle"),
                    tr!("Gives time to other programs"),
                ),
                (
                    &mut display.update_main_window_during_pause,
                    tr!("Keep drawing while paused"),
                    "",
                ),
            ],
        );
    });
}

fn sound_tab(ui: &mut egui::Ui, sound: &mut SoundProperties) {
    card_section(ui, tr!("Output"), |ui| {
        labeled_row(ui, tr!("Sound system"), |ui| {
            dropdown_choice(
                ui,
                "sound_mode",
                &mut sound.sound_mode,
                &[
                    (SoundMode::Auto, tr!("Automatic")),
                    (SoundMode::SDL, tr!("SDL")),
                    (SoundMode::PortAudio, tr!("PortAudio")),
                    (SoundMode::PulseAudio, tr!("PulseAudio")),
                    (SoundMode::None, tr!("No sound")),
                ],
            );
        });
        ui.add_enabled_ui(sound.sound_mode != SoundMode::None, |ui| {
            labeled_row(ui, tr!("Volume"), |ui| {
                ui.spacing_mut().slider_width = control_column_width(ui);
                ui.add(
                    egui::Slider::new(&mut sound.volume_attenuation, -32..=0).suffix(tr!(" dB")),
                );
            });
            labeled_row(ui, tr!("Sample rate"), |ui| {
                dropdown_choice(
                    ui,
                    "sample_rate",
                    &mut sound.sample_rate,
                    &[
                        (11025, tr!("11025 Hz")),
                        (22050, tr!("22050 Hz")),
                        (44100, tr!("44100 Hz")),
                        (48000, tr!("48000 Hz")),
                    ],
                );
            });
            labeled_row(ui, tr!("Delay"), |ui| {
                ui.spacing_mut().slider_width = control_column_width(ui);
                ui.add(
                    egui::Slider::new(&mut sound.audio_latency, 0.0..=5.0)
                        .fixed_decimals(1)
                        .custom_formatter(|value, _| {
                            if value < 0.05 {
                                tr!("Default").to_string()
                            } else {
                                format!("{value:.1}")
                            }
                        }),
                );
            });
            row_hint(
                ui,
                tr!("Raise the delay if the sound crackles, lower it if it lags"),
            );
            checkbox_toggle(
                ui,
                &mut sound.use_samples,
                tr!("Use recorded samples"),
                tr!("For games whose sounds MAME cannot emulate"),
            );
        });
    });
}

/// Also drawn by Settings, where it edits the options for all games directly.
pub(crate) fn controls_tab(
    ui: &mut egui::Ui,
    osd: &mut OSDOptions,
    sdl: &mut SDLDriverOptions,
    misc: &mut MiscProperties,
) {
    card_section(ui, tr!("Gun games"), |ui| {
        checkbox_toggle(ui, &mut misc.aim_with_mouse, tr!("Aim with the mouse"), "");
        let help =
            tr!("The mouse moves the sight and its buttons shoot. The arrow keys still work.");
        ui.label(egui::RichText::new(help).small().weak());
    });

    card_section(ui, tr!("Keyboard"), |ui| {
        show_keyboard_bindings_editor(ui, osd);
    });

    card_section(ui, tr!("Players and devices"), |ui| {
        checkbox_grid(
            ui,
            [
                (
                    &mut misc.multi_keyboard,
                    tr!("Tell keyboards apart"),
                    tr!("For several keyboards connected together"),
                ),
                (
                    &mut misc.multi_mouse,
                    tr!("Tell mice apart"),
                    tr!("For several mice connected together"),
                ),
                (&mut sdl.dual_lightgun, tr!("Two light guns"), ""),
                (&mut sdl.sixaxis_support, tr!("PS3 Sixaxis controller"), ""),
                (&mut sdl.enable_touch, tr!("Touch screen"), ""),
                (
                    &mut misc.contradictory,
                    tr!("Allow opposite directions"),
                    tr!("Left and right, or up and down, at the same time"),
                ),
                (
                    &mut misc.steady_key,
                    tr!("Steady keys"),
                    tr!("Helps when presses of several keys are missed"),
                ),
                (
                    &mut osd.background_input,
                    tr!("Accept input in the background"),
                    tr!("Also when another window is in front"),
                ),
                (
                    &mut misc.natural,
                    tr!("Natural keyboard"),
                    tr!("Types what you type, for emulated computers"),
                ),
                (
                    &mut misc.ui_active,
                    tr!("MAME keys active on computers"),
                    tr!("Keeps MAME's own keys on when a computer is emulated"),
                ),
            ],
        );
        labeled_row(ui, tr!("Controller map"), |ui| {
            optional_path_field(
                ui,
                &mut osd.controller_map_file,
                tr!("None"),
                Some((tr!("Controller maps"), &["cfg", "txt"])),
            );
        });
        labeled_row(ui, tr!("Key to lock MAME's keys"), |ui| {
            optional_path_field(ui, &mut osd.ui_mode_key, tr!("Scroll Lock"), None);
        });
        checkbox_toggle(ui, &mut sdl.enable_keymap, tr!("Use a keymap file"), "");
        if sdl.enable_keymap {
            labeled_row(ui, tr!("Keymap file"), |ui| {
                optional_path_field(
                    ui,
                    &mut sdl.keymap_file,
                    tr!("Choose a file"),
                    Some((tr!("Keymap files"), &["map", "txt"])),
                );
            });
        }
    });

    collapsible_section(ui, tr!("How MAME reads each device"), |ui| {
        let common = [
            (OSDProvider::Auto, tr!("Automatic")),
            (OSDProvider::SDL, tr!("SDL")),
            (OSDProvider::None, tr!("Off")),
        ];
        labeled_row(ui, tr!("Keyboard"), |ui| {
            dropdown_choice(ui, "keyboard_provider", &mut osd.keyboard_provider, &common);
        });
        labeled_row(ui, tr!("Mouse"), |ui| {
            dropdown_choice(ui, "mouse_provider", &mut osd.mouse_provider, &common);
        });
        labeled_row(ui, tr!("Joystick"), |ui| {
            dropdown_choice(
                ui,
                "joystick_provider",
                &mut osd.joystick_provider,
                &[
                    (JoystickProvider::Auto, tr!("Automatic")),
                    (JoystickProvider::SDLGame, tr!("SDL game controller")),
                    (JoystickProvider::SDLJoy, tr!("SDL joystick (older)")),
                    (JoystickProvider::None, tr!("Off")),
                ],
            );
        });
        labeled_row(ui, tr!("Light gun"), |ui| {
            dropdown_choice(
                ui,
                "lightgun_provider",
                &mut osd.lightgun_provider,
                &[
                    (LightgunProvider::Auto, tr!("Automatic")),
                    (LightgunProvider::SDL, tr!("SDL")),
                    (LightgunProvider::X11, "X11"),
                    (LightgunProvider::None, tr!("Off")),
                ],
            );
        });
    });

    collapsible_section(ui, tr!("Light gun device names"), |ui| {
        for (index, name) in sdl.lightgun_mappings.iter_mut().enumerate().take(8) {
            labeled_row(ui, &trf!("Light gun {}", index + 1), |ui| {
                single_line_field(ui, name, tr!("Automatic"), 0.0);
            });
        }
    });
}

fn launch_tab(
    ui: &mut egui::Ui,
    misc: &mut MiscProperties,
    screen: &mut ScreenProperties,
    osd: &mut OSDOptions,
) {
    card_section(ui, tr!("Playing"), |ui| {
        checkbox_grid(
            ui,
            [
                (
                    &mut misc.cheat,
                    tr!("Cheats"),
                    tr!("Adds the Cheat entry to MAME's menu"),
                ),
                (&mut misc.skip, tr!("Skip the information screen"), ""),
                (
                    &mut misc.auto_save,
                    tr!("Resume where you left off"),
                    tr!("Saves on exit and loads at the next start, for games that support it"),
                ),
                (
                    &mut misc.rewind,
                    tr!("Rewind"),
                    tr!("Keeps recent moments in memory so you can step back"),
                ),
                (&mut misc.confirm, tr!("Ask before quitting"), ""),
                (
                    &mut misc.write_config,
                    tr!("Save MAME's settings on exit"),
                    tr!("Writes an .ini file for the game"),
                ),
                (
                    &mut misc.exit_after,
                    tr!("Quit when a recording ends"),
                    tr!("For input recordings played back with -playback"),
                ),
            ],
        );
    });

    card_section(ui, tr!("Extra MAME arguments"), |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut misc.custom_args)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(10, 7))
                .hint_text(placeholder_text(tr!("For example: -bench 60 -nofilter"))),
        );
        hint_label(
            ui,
            tr!("Separated by spaces. They win over the options on the other pages"),
        );
    });

    card_section(ui, tr!("Limits"), |ui| {
        labeled_row(ui, tr!("Processors"), |ui| {
            let mut custom = misc.num_processors.is_some();
            if dropdown_choice(
                ui,
                "processors",
                &mut custom,
                &[(false, tr!("Automatic")), (true, tr!("Custom"))],
            ) {
                misc.num_processors = custom
                    .then(|| std::thread::available_parallelism().map_or(4, |n| n.get() as u32));
            }
            if let Some(count) = &mut misc.num_processors {
                ui.add(egui::DragValue::new(count).range(1..=64).speed(0.1));
            }
        });
        labeled_row(ui, tr!("Quit after"), |ui| {
            ui.add(
                egui::DragValue::new(&mut screen.seconds_to_run)
                    .range(0..=3600)
                    .custom_formatter(|value, _| {
                        if value < 1.0 {
                            tr!("Never").to_string()
                        } else {
                            trf!("{} s", format!("{value:.0}"))
                        }
                    })
                    .custom_parser(|text| text.trim_end_matches(['s', ' ']).parse().ok()),
            );
        });
    });

    collapsible_section(ui, tr!("Debugging and logs"), |ui| {
        checkbox_grid(
            ui,
            [
                (&mut misc.debug, tr!("Open the debugger"), "-debug"),
                (&mut misc.verbose, tr!("Detailed messages"), "-verbose"),
                (&mut misc.log, tr!("Write error.log"), "-log"),
                (&mut misc.oslog, tr!("Log to the system output"), "-oslog"),
                (&mut misc.debuglog, tr!("Write debug.log"), "-debuglog"),
                (&mut misc.console, tr!("Lua console"), "-console"),
                (&mut misc.drc_c, tr!("DRC in C"), "-drc_use_c"),
                (&mut misc.log_uml, tr!("Log DRC UML code"), "-drc_log_uml"),
                (
                    &mut misc.log_native,
                    tr!("Log DRC native code"),
                    "-drc_log_native",
                ),
            ],
        );
        labeled_row(ui, tr!("Output notifications"), |ui| {
            dropdown_choice(
                ui,
                "output_provider",
                &mut osd.output_provider,
                &[
                    (OutputProvider::None, tr!("Off")),
                    (OutputProvider::Console, tr!("Console")),
                    (OutputProvider::Network, tr!("Network")),
                ],
            );
        });
    });
}

fn renderer_tab(
    ui: &mut egui::Ui,
    display: &mut DisplayProperties,
    advanced: &mut AdvancedProperties,
    chains: &[String],
) {
    let mode = &mut display.video_mode;
    card_section(ui, tr!("Video output"), |ui| {
        labeled_row(ui, tr!("Draw with"), |ui| video_mode_picker(ui, mode));
        row_hint(ui, video_mode_description(*mode));
        if !matches!(*mode, VideoMode::OpenGL | VideoMode::BGFX) {
            hint_label(
                ui,
                tr!("Choose OpenGL or BGFX to use shaders and see their options"),
            );
        }
    });

    match *mode {
        VideoMode::OpenGL => opengl_options(ui, advanced),
        VideoMode::BGFX => bgfx_options(ui, &mut advanced.bgfx_settings, chains),
        _ => {}
    }
}

fn drivers_tab(ui: &mut egui::Ui, sdl: &mut SDLDriverOptions, osd: &mut OSDOptions) {
    hint_label(
        ui,
        tr!("Leave these on Automatic unless something does not work"),
    );

    card_section(ui, tr!("Drivers"), |ui| {
        driver_selector(
            ui,
            tr!("Video"),
            &mut sdl.video_driver,
            &[
                ("x11", "X11"),
                ("wayland", tr!("Wayland")),
                ("directfb", tr!("DirectFB")),
            ],
        );
        driver_selector(
            ui,
            tr!("Rendering"),
            &mut sdl.render_driver,
            &[
                ("software", tr!("Software")),
                ("opengl", tr!("OpenGL")),
                ("opengles2", tr!("OpenGL ES 2")),
            ],
        );
        driver_selector(
            ui,
            tr!("Audio"),
            &mut sdl.audio_driver,
            &[
                ("alsa", tr!("ALSA")),
                ("pulse", tr!("PulseAudio")),
                ("jack", tr!("JACK")),
                ("pipewire", tr!("PipeWire")),
            ],
        );
        labeled_row(ui, tr!("OpenGL library"), |ui| {
            optional_path_field(
                ui,
                &mut sdl.gl_lib,
                tr!("Automatic"),
                Some((tr!("Shared libraries"), &["so"])),
            );
        });
        labeled_row(ui, tr!("MAME's menu font"), |ui| {
            dropdown_choice(
                ui,
                "ui_font_provider",
                &mut osd.ui_font_provider,
                &[
                    (OSDProvider::Auto, tr!("Automatic")),
                    (OSDProvider::SDL, tr!("SDL")),
                    (OSDProvider::None, tr!("Built-in")),
                ],
            );
        });
    });

    card_section(ui, tr!("Window"), |ui| {
        checkbox_grid(
            ui,
            [
                (&mut sdl.center_horizontal, tr!("Center horizontally"), ""),
                (&mut sdl.center_vertical, tr!("Center vertically"), ""),
                (
                    &mut sdl.use_all_heads,
                    tr!("Spread over all monitors"),
                    tr!("Full screen only"),
                ),
                (&mut sdl.show_video_fps, tr!("Show SDL frame rate"), ""),
            ],
        );
        labeled_row(ui, tr!("Scaling (software video)"), |ui| {
            dropdown_choice(
                ui,
                "sdl_scale_mode",
                &mut sdl.scale_mode,
                &[
                    (SDLScaleMode::None, tr!("None")),
                    (SDLScaleMode::HWBlit, tr!("Hardware blit")),
                    (SDLScaleMode::HWBest, tr!("Hardware best")),
                    (SDLScaleMode::YV12, tr!("YV12")),
                    (SDLScaleMode::YUY2, tr!("YUY2")),
                    (SDLScaleMode::YV12x2, tr!("YV12 ×2")),
                    (SDLScaleMode::YUY2x2, tr!("YUY2 ×2")),
                ],
            );
        });
        labeled_row(ui, tr!("Draw inside window"), |ui| {
            optional_path_field(ui, &mut sdl.attach_window, tr!("Window ID"), None);
        });
    });
}

fn opengl_options(ui: &mut egui::Ui, advanced: &mut AdvancedProperties) {
    card_section(ui, tr!("OpenGL"), |ui| {
        checkbox_grid(
            ui,
            [
                (
                    &mut advanced.enable_vbo,
                    tr!("Vertex buffers (VBO)"),
                    tr!("Faster on nearly every card"),
                ),
                (
                    &mut advanced.enable_pbo,
                    tr!("Pixel buffers (PBO)"),
                    tr!("Faster on nearly every card"),
                ),
                (
                    &mut advanced.force_power_of_two_textures,
                    tr!("Power-of-two textures only"),
                    tr!("For very old cards"),
                ),
                (
                    &mut advanced.dont_use_gl_arb_texture_rectangle,
                    tr!("No rectangle textures"),
                    tr!("Avoids GL_ARB_texture_rectangle"),
                ),
            ],
        );
    });

    card_section(ui, tr!("GLSL shaders"), |ui| {
        checkbox_toggle(ui, &mut advanced.enable_glsl, tr!("Use GLSL shaders"), "");
        if !advanced.enable_glsl {
            return;
        }
        labeled_row(ui, tr!("Filter"), |ui| {
            dropdown_choice(
                ui,
                "glsl_filter",
                &mut advanced.glsl_filter,
                &[
                    (GLSLFilter::Plain, tr!("Plain")),
                    (GLSLFilter::Bilinear, tr!("Bilinear")),
                    (GLSLFilter::Bicubic, tr!("Bicubic")),
                ],
            );
        });
        hint_label(
            ui,
            tr!("A shader is a pair of files with the same name, .vsh and .fsh. Choose either one"),
        );
        shader_pass_rows(ui, tr!("Game image"), &mut advanced.glsl_shader_mame);
        shader_pass_rows(ui, tr!("Whole screen"), &mut advanced.glsl_shader_screen);
    });
}

/// Rows for the shader passes in use, plus the next free one.
fn shader_pass_rows(ui: &mut egui::Ui, label: &str, slots: &mut [String]) {
    let shown = slots
        .iter()
        .rposition(|slot| !slot.is_empty())
        .map_or(1, |last| last + 2)
        .min(slots.len());
    for (index, slot) in slots.iter_mut().enumerate().take(shown) {
        let mut value = (!slot.is_empty()).then(|| slot.clone());
        labeled_row(ui, &trf!("{}, pass {}", label, index + 1), |ui| {
            if optional_path_field(
                ui,
                &mut value,
                tr!("None"),
                Some((tr!("GLSL shaders"), &["vsh", "fsh"])),
            ) {
                *slot = value.take().unwrap_or_default();
            }
        });
        if !slot.is_empty() && crate::mame::glsl_shader_base(slot).is_none() {
            ui.label(
                egui::RichText::new(tr!(
                    "The .vsh and .fsh files were not found, so this pass is skipped"
                ))
                .size(12.0)
                .color(RedesignTokens::STATUS_WARN()),
            );
        }
    }
}

fn bgfx_options(ui: &mut egui::Ui, bgfx: &mut BGFXSettings, chains: &[String]) {
    card_section(ui, tr!("BGFX"), |ui| {
        labeled_row(ui, tr!("Graphics system"), |ui| {
            bgfx_backend_dropdown(ui, &mut bgfx.backend);
        });
        if !bgfx.backend.is_available() {
            ui.label(
                egui::RichText::new(tr!("Not available on this computer"))
                    .size(12.0)
                    .color(RedesignTokens::STATUS_WARN()),
            );
        }
        labeled_row(ui, tr!("Screen effect"), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut bgfx.screen_chains)
                    .desired_width(CONTROL_COLUMN_WIDTH - 20.0)
                    .margin(egui::Margin::symmetric(10, 6))
                    .hint_text(placeholder_text("default")),
            );
            if !chains.is_empty() {
                egui::ComboBox::from_id_salt("installed_chains")
                    .selected_text(tr!("Installed"))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for chain in chains {
                            ui.selectable_value(
                                &mut bgfx.screen_chains,
                                chain.clone(),
                                chain.as_str(),
                            );
                        }
                    });
            }
        });
        // One chain per screen is separated by commas, several windows by colons.
        let missing = bgfx
            .screen_chains
            .split([',', ':'])
            .map(str::trim)
            .find(|name| {
                !name.is_empty() && *name != "default" && !chains.iter().any(|chain| chain == name)
            });
        if let Some(name) = missing.filter(|_| !chains.is_empty()) {
            ui.label(
                egui::RichText::new(trf!(
                    "“{}” is not among the effects installed with MAME",
                    name
                ))
                .size(12.0)
                .color(RedesignTokens::STATUS_WARN()),
            );
        }
        labeled_row(ui, tr!("Shadow mask"), |ui| {
            optional_path_field(ui, &mut bgfx.shadow_mask, "slot-mask.png", None);
        });
        labeled_row(ui, tr!("Color table (LUT)"), |ui| {
            optional_path_field(ui, &mut bgfx.lut_texture, "lut-default.png", None);
        });
        checkbox_toggle(ui, &mut bgfx.enable_debug, tr!("Show BGFX statistics"), "");
    });
}

fn bgfx_backend_name(backend: BGFXBackend) -> &'static str {
    match backend {
        BGFXBackend::Auto => tr!("Automatic"),
        BGFXBackend::D3D9 => tr!("Direct3D 9"),
        BGFXBackend::D3D11 => tr!("Direct3D 11"),
        BGFXBackend::D3D12 => tr!("Direct3D 12"),
        BGFXBackend::OpenGL => tr!("OpenGL"),
        BGFXBackend::Metal => tr!("Metal"),
        BGFXBackend::Vulkan => tr!("Vulkan"),
    }
}

fn bgfx_backend_dropdown(ui: &mut egui::Ui, backend: &mut BGFXBackend) {
    egui::ComboBox::from_id_salt("bgfx_backend")
        .selected_text(bgfx_backend_name(*backend))
        .width(control_column_width(ui))
        .show_ui(ui, |ui| {
            let current = *backend;
            let mut choices = BGFXBackend::available_backends();
            if !current.is_available() {
                choices.push(current);
            }
            for candidate in choices {
                let selected = candidate == *backend;
                if ui
                    .selectable_label(selected, bgfx_backend_name(candidate))
                    .clicked()
                    && !selected
                {
                    *backend = candidate;
                }
            }
        });
}

fn video_mode_picker(ui: &mut egui::Ui, mode: &mut VideoMode) {
    let include_direct3d = cfg!(target_os = "windows") || *mode == VideoMode::Direct3D;
    let mut modes = [(VideoMode::Auto, tr!("Automatic")); 5];
    modes[0] = (VideoMode::Auto, tr!("Automatic"));
    modes[1] = (VideoMode::OpenGL, tr!("OpenGL"));
    let mut count = 2;
    if include_direct3d {
        modes[count] = (VideoMode::Direct3D, tr!("Direct3D"));
        count += 1;
    }
    modes[count] = (VideoMode::BGFX, tr!("BGFX"));
    count += 1;
    modes[count] = (VideoMode::Software, tr!("Software"));
    count += 1;
    dropdown_choice(ui, "video_mode", mode, &modes[..count]);
}

fn video_mode_description(mode: VideoMode) -> &'static str {
    match mode {
        VideoMode::Auto => tr!("MAME picks the best output for this computer"),
        VideoMode::OpenGL => tr!("Works on nearly every graphics card, with GLSL shaders"),
        VideoMode::BGFX => tr!("For recent graphics cards, with CRT and LCD screen effects"),
        VideoMode::Software => tr!("No graphics card needed, but slower"),
        VideoMode::Direct3D if cfg!(target_os = "windows") => tr!("Fast on Windows"),
        VideoMode::Direct3D => tr!("Direct3D exists only on Windows. Choose another output"),
    }
}

fn resolution_dropdown(ui: &mut egui::Ui, resolution: &mut Resolution) -> bool {
    let selected = match resolution {
        Resolution::Auto => tr!("Automatic").to_owned(),
        Resolution::Custom(width, height) => format!("{width} × {height}"),
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt("resolution")
        .selected_text(selected)
        .width(control_column_width(ui))
        .show_ui(ui, |ui| {
            let automatic = matches!(resolution, Resolution::Auto);
            if ui.selectable_label(automatic, tr!("Automatic")).clicked() && !automatic {
                *resolution = Resolution::Auto;
                changed = true;
            }
            for &(width, height, label) in RESOLUTION_PRESETS {
                let selected = matches!(
                    resolution,
                    Resolution::Custom(current_width, current_height)
                        if *current_width == width && *current_height == height
                );
                if ui.selectable_label(selected, label).clicked() && !selected {
                    *resolution = Resolution::Custom(width, height);
                    changed = true;
                }
            }
            let current = match &*resolution {
                Resolution::Custom(width, height) => Some((*width, *height)),
                Resolution::Auto => None,
            };
            if let Some((width, height)) = current
                && !RESOLUTION_PRESETS
                    .iter()
                    .any(|&(preset_width, preset_height, _)| {
                        preset_width == width && preset_height == height
                    })
            {
                let _ = ui.selectable_label(true, format!("{width} × {height}"));
            }
        });
    changed
}

fn driver_selector(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<String>,
    known: &[(&str, &str)],
) {
    labeled_row(ui, label, |ui| {
        let selected_text = match value.as_deref() {
            None => tr!("Automatic").to_owned(),
            Some(current) => known
                .iter()
                .find(|(name, _)| *name == current)
                .map_or_else(|| current.to_owned(), |(_, caption)| (*caption).to_owned()),
        };
        let mut replacement: Option<Option<String>> = None;
        egui::ComboBox::from_id_salt(label)
            .selected_text(selected_text)
            .width(control_column_width(ui))
            .show_ui(ui, |ui| {
                let automatic = value.is_none();
                if ui.selectable_label(automatic, tr!("Automatic")).clicked() && !automatic {
                    replacement = Some(None);
                }
                for &(name, caption) in known {
                    let selected = value.as_deref() == Some(name);
                    if ui.selectable_label(selected, caption).clicked() && !selected {
                        replacement = Some(Some(name.to_owned()));
                    }
                }
                if let Some(current) = value.as_deref()
                    && !known.iter().any(|(name, _)| *name == current)
                {
                    let _ = ui.selectable_label(true, current);
                }
            });
        if let Some(next) = replacement {
            *value = next;
        }
    });
}

// Data helpers -----------------------------------------------------------------

/// True when both sets of options are equal, ignoring the game name.
fn same_options(left: &GameProperties, right: &GameProperties) -> bool {
    left.display == right.display
        && left.advanced == right.advanced
        && left.screen == right.screen
        && left.sound == right.sound
        && left.miscellaneous == right.miscellaneous
        && left.sdl_options == right.sdl_options
        && left.osd_options == right.osd_options
}

/// The shared options, as they apply to the game called `name`.
fn shared_for_game(config: &AppConfig, name: &str) -> GameProperties {
    GameProperties {
        game_name: name.to_string(),
        ..config.default_game_properties.clone()
    }
}

fn chain_directories(config: &AppConfig) -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = [
        "/usr/lib/mame/bgfx/chains",
        "/usr/share/mame/bgfx/chains",
        "/usr/local/share/mame/bgfx/chains",
        "/usr/share/games/mame/bgfx/chains",
        "bgfx/chains",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(Path::new(&home).join(".mame/bgfx/chains"));
    }
    // Downloaded and Windows builds keep them beside the program.
    for executable in &config.mame_executables {
        if let Some(parent) = Path::new(&executable.path).parent() {
            directories.push(parent.join("bgfx/chains"));
        }
    }
    directories
}

/// Names of the screen chains in these folders; those in a sub-folder are
/// called `folder/name`, as MAME expects.
fn installed_chains(directories: &[PathBuf]) -> Vec<String> {
    let mut names = Vec::new();
    for directory in directories {
        scan_chain_directory(directory, &mut names);
    }
    names.sort_by_key(|name| (name.contains('/'), name.to_lowercase()));
    names.dedup();
    names
}

fn scan_chain_directory(directory: &Path, names: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let folder = entry.file_name().to_string_lossy().into_owned();
            let prefix = format!("{folder}/");
            let Ok(children) = std::fs::read_dir(&path) else {
                continue;
            };
            for child in children.flatten() {
                let child_path = child.path();
                if !child_path.is_dir()
                    && child_path
                        .extension()
                        .is_some_and(|extension| extension == "json")
                    && let Some(stem) = child_path.file_stem()
                {
                    names.push(format!("{prefix}{}", stem.to_string_lossy()));
                }
            }
        } else if path
            .extension()
            .is_some_and(|extension| extension == "json")
            && let Some(stem) = path.file_stem()
        {
            names.push(stem.to_string_lossy().into_owned());
        }
    }
}

// Building blocks of the pages. ------------------------------------------------

/// Draw in a fixed part of the editor, which never grows to fit the content.
fn fixed_region(ui: &mut egui::Ui, builder: egui::UiBuilder, content: impl FnOnce(&mut egui::Ui)) {
    content(&mut ui.new_child(builder));
}

fn muted_text(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(12.0)
        .color(RedesignTokens::TEXT_MUTED())
}

fn hint_label(ui: &mut egui::Ui, text: &str) {
    ui.label(muted_text(text));
}

/// A note about the row above it, under that row's control.
fn row_hint(ui: &mut egui::Ui, text: &str) {
    fixed_row(ui, 16.0, "", |ui| {
        ui.add(egui::Label::new(muted_text(text)).wrap())
    });
}

fn card_section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.label(
        egui::RichText::new(title)
            .font(fonts::bold(13.5))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    ui.add_space(8.0);
}

/// A section that starts closed, for options few people need.
fn collapsible_section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(
        egui::RichText::new(title)
            .font(fonts::bold(13.5))
            .color(RedesignTokens::TEXT_PRIMARY()),
    )
    .id_salt(title)
    .show_unindented(ui, |ui| {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
    });
    ui.add_space(4.0);
}

/// A label in a fixed column, with its control beside it.
fn labeled_row<R>(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui) -> R) -> R {
    fixed_row(ui, 32.0, label, control)
}

fn fixed_row<R>(
    ui: &mut egui::Ui,
    height: f32,
    label: &str,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let centered = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), centered, |ui| {
        let width = LABEL_COLUMN_WIDTH.min(ui.available_width() * 0.42);
        ui.allocate_ui_with_layout(egui::vec2(width, height), centered, |ui| {
            ui.set_min_size(egui::vec2(width, height));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(label).color(RedesignTokens::TEXT_SECONDARY()),
                )
                .truncate(),
            );
        });
        // Combo boxes and sliders grow downwards from this height, so with a
        // smaller one they would sit below the label.
        ui.spacing_mut().interact_size.y = height.min(31.0);
        control(ui)
    })
    .inner
}

/// Width of a list or slider, leaving room for the value beside it.
fn control_column_width(ui: &egui::Ui) -> f32 {
    CONTROL_COLUMN_WIDTH
        .min(ui.available_width() - 70.0)
        .max(80.0)
}

/// The example shown in an empty field, clearly not a value.
fn placeholder_text(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .italics()
        .color(RedesignTokens::TEXT_FAINT())
}

fn checkbox_toggle(ui: &mut egui::Ui, value: &mut bool, label: &str, hint: &str) -> bool {
    let mut response = ui.checkbox(value, label);
    if !hint.is_empty() {
        response = response.on_hover_text(hint);
    }
    response.changed()
}

/// Check boxes in two aligned columns, or one when there is little room.
fn checkbox_grid<const N: usize>(ui: &mut egui::Ui, items: [(&mut bool, &str, &str); N]) {
    let columns = if ui.available_width() >= 460.0 { 2 } else { 1 };
    ui.columns(columns, |columns| {
        for (index, (value, label, hint)) in items.into_iter().enumerate() {
            checkbox_toggle(&mut columns[index % columns.len()], value, label, hint);
        }
    });
}

/// A drop-down list. Returns true when another value was chosen.
fn dropdown_choice<T: Clone + PartialEq, L: AsRef<str>>(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut T,
    options: &[(T, L)],
) -> bool {
    let selected = options
        .iter()
        .find(|(option, _)| option == value)
        .map_or(tr!("Custom"), |(_, label)| label.as_ref());
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(selected)
        .width(control_column_width(ui))
        .show_ui(ui, |ui| {
            for (option, label) in options {
                if ui
                    .selectable_value(value, option.clone(), label.as_ref())
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

/// A slider with a button that puts back the normal value.
fn resettable_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    normal: f32,
) {
    labeled_row(ui, label, |ui| {
        ui.spacing_mut().slider_width = control_column_width(ui);
        ui.add(egui::Slider::new(value, range).fixed_decimals(2));
        if (*value - normal).abs() > 0.004 && ui.small_button(tr!("Reset")).clicked() {
            *value = normal;
        }
    });
}

/// A text field that fills the row, less `reserved` for what follows it.
fn single_line_field(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: &str,
    reserved: f32,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(text)
            // The margins are not part of the desired width.
            .desired_width((ui.available_width() - reserved - 20.0).max(60.0))
            .margin(egui::Margin::symmetric(10, 6))
            .hint_text(placeholder_text(hint)),
    )
}

/// A text field where empty means "not set", with an optional file picker.
fn optional_path_field(
    ui: &mut egui::Ui,
    value: &mut Option<String>,
    hint: &str,
    files: Option<(&str, &[&str])>,
) -> bool {
    let had_value = value.is_some();
    let mut text = value.take().unwrap_or_default();
    let reserved = if files.is_some() {
        BROWSE_BUTTON_RESERVE
    } else {
        0.0
    };
    let mut changed = single_line_field(ui, &mut text, hint, reserved).changed();
    if let Some((name, extensions)) = files
        && secondary_button(ui, tr!("Browse…")).clicked()
        && let Some(path) = rfd::FileDialog::new()
            .add_filter(name, extensions)
            .add_filter(tr!("All files"), &["*"])
            .pick_file()
    {
        text = path.display().to_string();
        changed = true;
    }
    if changed {
        *value = (!text.is_empty()).then_some(text);
    } else if had_value {
        *value = Some(text);
    }
    changed
}

fn view_selection_field(ui: &mut egui::Ui, view: &mut ViewSelection) {
    let was_custom = matches!(view, ViewSelection::Custom(_));
    let mut text = match view {
        ViewSelection::Auto => String::new(),
        ViewSelection::Custom(name) => std::mem::take(name),
    };
    let changed = single_line_field(ui, &mut text, tr!("Automatic"), 0.0)
        .on_hover_text(tr!(
            "Name of a view offered by the game's artwork, as listed in MAME's Video Options menu"
        ))
        .changed();
    if changed {
        *view = if text.is_empty() {
            ViewSelection::Auto
        } else {
            ViewSelection::Custom(text)
        };
    } else if was_custom {
        *view = ViewSelection::Custom(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RomStatus;

    fn test_game() -> Game {
        Game {
            name: "pacman".to_owned(),
            description: "Pac-Man".to_owned(),
            manufacturer: String::new(),
            year: String::new(),
            driver: String::new(),
            driver_status: String::new(),
            status: RomStatus::Available,
            parent: None,
            category: String::new(),
            is_clone: false,
            is_device: false,
            is_bios: false,
            controls: String::new(),
            players: 0,
            requires_roms: true,
            has_own_roms: true,
            rom_providers: Vec::new(),
            missing_providers: Vec::new(),
            requires_chd: false,
            chd_name: None,
            verification_status: None,
        }
    }

    #[test]
    fn saving_a_game_only_keeps_options_that_differ_from_shared_defaults() {
        let mut config = AppConfig::default();
        let mut dialog = GamePropertiesDialog::new_with_config(Some(&test_game()), &config);
        dialog.properties.miscellaneous.cheat = true;
        dialog.apply_changes(&mut config);
        assert!(config.game_properties["pacman"].miscellaneous.cheat);

        dialog.properties = shared_for_game(&config, "pacman");
        dialog.apply_changes(&mut config);
        assert!(!config.game_properties.contains_key("pacman"));
    }

    #[test]
    fn discarding_changes_restores_the_baseline_for_reopened_dialogs() {
        let config = AppConfig::default();
        let mut dialog = GamePropertiesDialog::new_with_config(Some(&test_game()), &config);
        dialog.properties.miscellaneous.cheat = true;
        assert_ne!(dialog.properties, dialog.baseline);
        dialog.discard_changes();
        assert_eq!(dialog.properties, dialog.baseline);
        assert!(!dialog.properties.miscellaneous.cheat);
    }

    #[test]
    fn stretch_modes_round_trip_through_display_flags() {
        let mut display = DisplayProperties::default();
        assert_eq!(Stretch::of(&display), Stretch::Fill);
        for stretch in [
            Stretch::Horizontal,
            Stretch::Vertical,
            Stretch::ByOrientation,
            Stretch::WholeNumbers,
            Stretch::Fill,
        ] {
            stretch.store(&mut display);
            assert_eq!(Stretch::of(&display), stretch, "{stretch:?}");
        }
    }

    #[test]
    fn installed_chains_lists_top_level_and_nested_json_chains() {
        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("xbr");
        std::fs::create_dir(&nested).unwrap();
        std::fs::write(root.path().join("hlsl.json"), "{}").unwrap();
        std::fs::write(root.path().join("README.md"), "not a chain").unwrap();
        std::fs::write(nested.join("xbr-lv2.json"), "{}").unwrap();
        std::fs::write(nested.join("notes.txt"), "ignored").unwrap();

        let directories = vec![root.path().to_path_buf()];
        assert_eq!(installed_chains(&directories), ["hlsl", "xbr/xbr-lv2"]);
    }

    /// Every piece of text the editor draws.
    fn drawn_texts(dialog: &mut GamePropertiesDialog) -> Vec<String> {
        fn collect(shape: &egui::Shape, texts: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, texts)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        let mut config = AppConfig::default();
        let mut texts = Vec::new();
        // The first pass only measures the window.
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                dialog.show(ctx, &mut true, &mut config);
            });
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    #[test]
    fn shared_options_open_one_page_without_the_list_of_pages() {
        let config = AppConfig::default();
        for tab in PropertiesTab::ALL {
            let mut dialog = GamePropertiesDialog::new_for_tab_with_config(None, &config, tab);
            let texts = drawn_texts(&mut dialog);
            let heading = format!("{} for all games", tab.caption());
            assert!(texts.contains(&heading), "{heading}: {texts:?}");
            for text in ["System drivers", "Speed & sync", "Reset to MAME defaults"] {
                assert!(
                    !texts.iter().any(|drawn| drawn == text),
                    "{heading} still shows {text}"
                );
            }
        }
    }

    #[test]
    fn options_of_one_game_keep_the_list_of_pages() {
        let config = AppConfig::default();
        let mut dialog = GamePropertiesDialog::new_with_config(Some(&test_game()), &config);
        let texts = drawn_texts(&mut dialog);
        for tab in PropertiesTab::ALL {
            assert!(
                texts.iter().any(|drawn| drawn == tab.caption()),
                "{} is missing",
                tab.caption()
            );
        }
    }
}
