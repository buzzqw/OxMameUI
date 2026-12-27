use crate::{tr, trf};
use std::ops::RangeInclusive;

use crate::models::AppConfig;
use crate::models::game_properties::{
    AutoInputDevice, BGFXBackend, DebuggerType, GLSLFilter, GameProperties, JoystickProvider,
    LightgunProvider, MameUiType, MidiProvider, NetworkProvider, NvramSaveMode, OSDProvider,
    OutputProvider, Resolution, RotationMode, SDLScaleMode, SoundMode, VideoMode, ViewSelection,
};
use crate::ui::redesign::fonts;
use crate::ui::redesign::tokens::RedesignTokens;
use crate::ui::redesign::widgets::{accent_button, secondary_button, sidebar_row};
use eframe::egui;
use std::sync::LazyLock;

pub struct AdvancedMameSettingsDialog {
    working: GameProperties,
    baseline: GameProperties,
    active_page: &'static str,
    dirty: bool,
    search_text: String,
    preview_text: String,
}

struct GroupDescriptor {
    title: &'static str,
    pages: &'static [PageDescriptor],
}

struct PageDescriptor {
    id: &'static str,
    label: &'static str,
}

const CORE_PAGES: &[PageDescriptor] = &[
    PageDescriptor {
        id: "core-config",
        label: "Configuration",
    },
    PageDescriptor {
        id: "core-state",
        label: "State/Playback",
    },
    PageDescriptor {
        id: "core-performance",
        label: "Performance",
    },
];

const DISPLAY_PAGES: &[PageDescriptor] = &[
    PageDescriptor {
        id: "core-render",
        label: "Render Options",
    },
    PageDescriptor {
        id: "core-rotation",
        label: "Rotation",
    },
    PageDescriptor {
        id: "core-artwork",
        label: "Artwork",
    },
    PageDescriptor {
        id: "core-screen",
        label: "Screen",
    },
    PageDescriptor {
        id: "core-vector",
        label: "Vector",
    },
];

const AUDIO_PAGES: &[PageDescriptor] = &[
    PageDescriptor {
        id: "core-sound",
        label: "Sound",
    },
    PageDescriptor {
        id: "core-input",
        label: "Input",
    },
    PageDescriptor {
        id: "core-input-auto",
        label: "Auto Enable",
    },
];

const ADVANCED_PAGES: &[PageDescriptor] = &[
    PageDescriptor {
        id: "core-debug",
        label: "Debugging",
    },
    PageDescriptor {
        id: "core-misc",
        label: "Miscellaneous",
    },
    PageDescriptor {
        id: "scripting",
        label: "Scripting",
    },
];

const OSD_PAGES: &[PageDescriptor] = &[
    PageDescriptor {
        id: "osd-input-mapping",
        label: "Input Mapping",
    },
    PageDescriptor {
        id: "osd-fonts",
        label: "Fonts",
    },
    PageDescriptor {
        id: "osd-output",
        label: "Output",
    },
    PageDescriptor {
        id: "osd-input-providers",
        label: "Input Providers",
    },
    PageDescriptor {
        id: "osd-debugging",
        label: "OSD Debugging",
    },
    PageDescriptor {
        id: "osd-performance",
        label: "OSD Performance",
    },
    PageDescriptor {
        id: "osd-video",
        label: "Video Options",
    },
    PageDescriptor {
        id: "osd-sound",
        label: "Sound Options",
    },
    PageDescriptor {
        id: "osd-midi",
        label: "MIDI Options",
    },
    PageDescriptor {
        id: "osd-network",
        label: "Network Options",
    },
    PageDescriptor {
        id: "opengl",
        label: "OpenGL",
    },
    PageDescriptor {
        id: "bgfx",
        label: "BGFX",
    },
    PageDescriptor {
        id: "sdl",
        label: "SDL Options",
    },
];

const NAVIGATION: &[GroupDescriptor] = &[
    GroupDescriptor {
        title: "Core Configuration",
        pages: CORE_PAGES,
    },
    GroupDescriptor {
        title: "Display & Graphics",
        pages: DISPLAY_PAGES,
    },
    GroupDescriptor {
        title: "Audio & Input",
        pages: AUDIO_PAGES,
    },
    GroupDescriptor {
        title: "Advanced",
        pages: ADVANCED_PAGES,
    },
    GroupDescriptor {
        title: "OSD Settings",
        pages: OSD_PAGES,
    },
];

/// One option of the window, as the settings search lists it.
pub struct OptionEntry {
    pub name: String,
    pub description: String,
    /// Name, description and page in lower case, to search in.
    pub haystack: String,
}

/// Every option of the window. The pages are drawn once, out of sight, so the
/// list cannot differ from what they offer.
pub static ALL_OPTIONS: LazyLock<Vec<OptionEntry>> = LazyLock::new(|| {
    let ctx = egui::Context::default();
    fonts::install(&ctx);
    let mut properties = GameProperties::default();
    let mut entries: Vec<OptionEntry> = Vec::new();
    // One page is drawn even for a pass that only measures.
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        entries.clear();
        egui::CentralPanel::default().show(ctx, |ui| {
            for page in NAVIGATION.iter().flat_map(|group| group.pages) {
                ui.data_mut(|data| data.insert_temp(collector_id(), Collected::default()));
                ui.push_id(page.id, |ui| {
                    draw_page(ui, page.id, &mut properties, &mut false);
                });
                let found = ui.data_mut(|data| data.remove_temp::<Collected>(collector_id()));
                for (name, description) in found.unwrap_or_default() {
                    if entries.iter().all(|entry| entry.name != name) {
                        let haystack = format!("{name} {description} {}", page.label);
                        entries.push(OptionEntry {
                            haystack: haystack.to_lowercase(),
                            name,
                            description,
                        });
                    }
                }
            }
        });
    });
    entries
});

/// Names and descriptions gathered for [`ALL_OPTIONS`].
type Collected = Vec<(String, String)>;

fn collector_id() -> egui::Id {
    egui::Id::new("all_mame_options_collector")
}

/// Whether this option was added to the list being gathered, not to be drawn.
fn collect_option(ui: &egui::Ui, name: &str, description: &str) -> bool {
    ui.data_mut(|data| {
        let Some(mut found) = data.get_temp::<Collected>(collector_id()) else {
            return false;
        };
        found.push((name.to_owned(), description.to_owned()));
        data.insert_temp(collector_id(), found);
        true
    })
}

impl AdvancedMameSettingsDialog {
    /// Open the window on the options that match `search`, if there is one.
    pub fn searching(config: &AppConfig, search: String) -> Self {
        Self {
            search_text: search,
            ..Self::new(config)
        }
    }

    pub fn new(config: &AppConfig) -> Self {
        let working = config.default_game_properties.clone();
        let baseline = working.clone();
        let mut dialog = Self {
            working,
            baseline,
            active_page: "core-config",
            dirty: false,
            search_text: String::new(),
            preview_text: String::with_capacity(512),
        };
        write_command_preview(&dialog.working, &mut dialog.preview_text);
        dialog
    }

    /// Returns true when the options were saved into `config`.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, config: &mut AppConfig) -> bool {
        let screen = ctx.screen_rect().size();
        let size = egui::vec2(
            (screen.x - 48.0).clamp(640.0, 1100.0),
            (screen.y - 48.0).clamp(420.0, 860.0),
        );
        let mut save = false;
        let mut close = false;
        let frame = egui::Frame::new()
            .fill(RedesignTokens::BG_ROOT())
            .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()))
            .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG));
        let modal = egui::Modal::new(egui::Id::new("all_mame_options"))
            .frame(frame)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let top = rect.with_max_y(rect.top() + 56.0);
                let bottom = rect.with_min_y(rect.bottom() - 56.0);
                let body = egui::Rect::from_min_max(top.left_bottom(), bottom.right_top());
                let split = body.left() + 220.0;
                let line = egui::Stroke::new(1.0_f32, RedesignTokens::BORDER());
                ui.painter().hline(rect.x_range(), top.bottom(), line);
                ui.painter().hline(rect.x_range(), bottom.top(), line);
                ui.painter().vline(split, body.y_range(), line);

                let row = egui::Layout::left_to_right(egui::Align::Center);
                let column = egui::Layout::top_down(egui::Align::Min);
                let region = |ui: &mut egui::Ui,
                              area: egui::Rect,
                              layout,
                              content: &mut dyn FnMut(&mut egui::Ui)| {
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
                    child.set_clip_rect(area.intersect(ui.clip_rect()));
                    content(&mut child);
                };
                region(ui, top.shrink2(egui::vec2(20.0, 8.0)), row, &mut |ui| {
                    ui.label(
                        egui::RichText::new(tr!("All MAME options"))
                            .font(fonts::semibold(16.0))
                            .color(RedesignTokens::TEXT_BRIGHT()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_text)
                                .desired_width(240.0)
                                .margin(egui::Margin::symmetric(10, 7))
                                .hint_text(tr!("Search options…")),
                        );
                    });
                });
                region(
                    ui,
                    body.with_max_x(split).shrink2(egui::vec2(8.0, 6.0)),
                    column,
                    &mut |ui| {
                        self.draw_navigation(ui);
                    },
                );
                region(
                    ui,
                    body.with_min_x(split + 1.0).shrink2(egui::vec2(16.0, 6.0)),
                    column,
                    &mut |ui| {
                        self.draw_options(ui);
                    },
                );
                region(ui, bottom.shrink2(egui::vec2(20.0, 8.0)), row, &mut |ui| {
                    if secondary_button(ui, tr!("Reset")).clicked() {
                        self.restore_defaults();
                    }
                    if secondary_button(ui, tr!("Export…")).clicked() {
                        self.export_settings();
                    }
                    if secondary_button(ui, tr!("Import…")).clicked() {
                        self.import_settings();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let changed = self.dirty;
                        save = ui
                            .add_enabled_ui(changed, |ui| accent_button(ui, tr!("Save")))
                            .inner
                            .clicked();
                        close = secondary_button(
                            ui,
                            if changed { tr!("Cancel") } else { tr!("Close") },
                        )
                        .clicked();
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.preview_text)
                                    .monospace()
                                    .size(11.5)
                                    .color(RedesignTokens::TEXT_MUTED()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&self.preview_text);
                    });
                });
            });

        self.dirty = self.working != self.baseline;
        write_command_preview(&self.working, &mut self.preview_text);
        if save {
            config.default_game_properties = self.working.clone();
        }
        // Esc and a click outside close the window, but never lose changes.
        *open = !(save || close || (modal.should_close() && !self.dirty));
        save
    }

    fn draw_navigation(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("all_options_pages")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for group in NAVIGATION {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(crate::i18n::t(group.title))
                            .size(11.5)
                            .color(RedesignTokens::TEXT_MUTED()),
                    );
                    for page in group.pages {
                        let selected = self.search_text.is_empty() && self.active_page == page.id;
                        let color = if selected {
                            RedesignTokens::TEXT_BRIGHT()
                        } else {
                            RedesignTokens::TEXT_SECONDARY()
                        };
                        let row = sidebar_row(ui, selected, |ui| {
                            let text = egui::RichText::new(crate::i18n::t(page.label))
                                .font(fonts::semibold(13.0))
                                .color(color);
                            ui.add(egui::Label::new(text).selectable(false));
                        });
                        if row.clicked() {
                            self.active_page = page.id;
                            self.search_text.clear();
                        }
                    }
                }
            });
    }

    /// The options of the page, or those that the search finds on any page.
    fn draw_options(&mut self, ui: &mut egui::Ui) {
        let search = self.search_text.trim().to_lowercase();
        let page = if search.is_empty() {
            self.active_page
        } else {
            "search"
        };
        egui::ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.data_mut(|data| data.insert_temp(search_id(), search.clone()));
                if search.is_empty() {
                    draw_page(ui, self.active_page, &mut self.working, &mut self.dirty);
                } else {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for page in NAVIGATION.iter().flat_map(|group| group.pages) {
                        ui.push_id(page.id, |ui| {
                            draw_page(ui, page.id, &mut self.working, &mut self.dirty);
                        });
                    }
                }
                ui.add_space(16.0);
            });
    }

    fn restore_defaults(&mut self) {
        self.working = GameProperties {
            game_name: self.working.game_name.clone(),
            ..GameProperties::default()
        };
        self.dirty = true;
    }

    fn export_settings(&self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr!("Export Advanced MAME Settings"))
            .add_filter(tr!("JSON files"), &["json"])
            .set_file_name("oxmameui-mame-settings.json")
            .save_file()
        else {
            return;
        };
        if let Ok(json) = serde_json::to_string_pretty(&self.working) {
            let _ = std::fs::write(path, json);
        }
    }

    fn import_settings(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr!("Import Advanced MAME Settings"))
            .add_filter(tr!("JSON files"), &["json"])
            .pick_file()
        else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        if let Ok(loaded) = serde_json::from_str::<GameProperties>(&text) {
            self.working = loaded;
            self.dirty = true;
        }
    }
}

/// What MAME will be started with.
fn write_command_preview(properties: &GameProperties, out: &mut String) {
    out.clear();
    out.push_str("mame");
    for option in crate::mame::launch_options::launch_options(properties) {
        out.push(' ');
        if option.contains(char::is_whitespace) {
            out.push_str(&format!("\"{option}\""));
        } else {
            out.push_str(&option);
        }
    }
}

fn search_id() -> egui::Id {
    egui::Id::new("all_mame_options_search")
}

/// What is being looked for, in lower case, while the search is in use.
fn active_search(ui: &egui::Ui) -> Option<String> {
    ui.data(|data| data.get_temp::<String>(search_id()))
        .filter(|search| !search.is_empty())
}

fn option_group(ui: &mut egui::Ui, title: Option<&str>, body: impl FnOnce(&mut egui::Ui)) {
    if active_search(ui).is_some() {
        body(ui);
        return;
    }
    egui::Frame::new()
        .fill(RedesignTokens::BG_PANEL())
        .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()))
        .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(title) = title {
                ui.label(
                    egui::RichText::new(title)
                        .font(fonts::semibold(13.5))
                        .color(RedesignTokens::TEXT_PRIMARY()),
                );
                ui.add_space(4.0);
            }
            body(ui);
        });
}

fn option_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    if collect_option(ui, name, description) {
        return;
    }
    if active_search(ui).is_some_and(|search| {
        !name.to_lowercase().contains(&search) && !description.to_lowercase().contains(&search)
    }) {
        return;
    }
    const ROW_HEIGHT: f32 = 50.0;

    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let left_width = ui.available_width() * 0.6;
            ui.allocate_ui_with_layout(
                egui::vec2(left_width, ui.available_height()),
                egui::Layout::top_down_justified(egui::Align::LEFT),
                |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(name)
                            .monospace()
                            .size(14.0)
                            .color(RedesignTokens::TEXT_PRIMARY()),
                    );
                    ui.label(
                        egui::RichText::new(description)
                            .size(12.0)
                            .color(RedesignTokens::TEXT_MUTED()),
                    );
                },
            );

            ui.add_space(20.0);

            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.available_height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    control(ui);
                },
            );
        },
    );

    ui.add_space(16.0);
}

fn check_tracked(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut bool,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        if ui.checkbox(value, tr!("Enabled")).changed() {
            *dirty = true;
        }
    });
}

fn text_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut String,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        if ui.text_edit_singleline(value).changed() {
            *dirty = true;
        }
    });
}

/// A path field that leaves room for the button beside it.
fn path_edit(text: &mut String, available: f32) -> egui::TextEdit<'_> {
    const BUTTON: f32 = 90.0;
    egui::TextEdit::singleline(text).desired_width((available - BUTTON).clamp(80.0, 280.0))
}

fn browse_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut String,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        ui.horizontal(|ui| {
            let mut changed = ui.add(path_edit(value, ui.available_width())).changed();
            if ui.button(tr!("Browse")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title(trf!("Select {}", name.trim_start_matches('-')))
                    .pick_file()
            {
                let picked = path.display().to_string();
                if *value != picked {
                    *value = picked;
                    changed = true;
                }
            }
            if changed {
                *dirty = true;
            }
        });
    });
}

fn optional_text_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut Option<String>,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        let mut text = value.clone().unwrap_or_default();
        if ui.text_edit_singleline(&mut text).changed() {
            *value = if text.is_empty() { None } else { Some(text) };
            *dirty = true;
        }
    });
}

fn optional_browse_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut Option<String>,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        ui.horizontal(|ui| {
            let mut text = value.clone().unwrap_or_default();
            let mut changed = ui.add(path_edit(&mut text, ui.available_width())).changed();
            if ui.button(tr!("Browse")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title(trf!("Select {}", name.trim_start_matches('-')))
                    .pick_file()
            {
                let picked = path.display().to_string();
                if picked != text {
                    text = picked;
                    changed = true;
                }
            }
            if changed {
                *value = if text.is_empty() { None } else { Some(text) };
                *dirty = true;
            }
        });
    });
}

fn auto_device_combo(ui: &mut egui::Ui, id: &str, device: &mut AutoInputDevice, dirty: &mut bool) {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(device.label())
        .show_ui(ui, |ui| {
            for option in AutoInputDevice::ALL.iter().copied() {
                changed |= ui
                    .selectable_value(device, option, option.label())
                    .changed();
            }
        });
    if changed {
        *dirty = true;
    }
}

fn string_slot(slots: &mut Vec<String>, index: usize) -> &mut String {
    if slots.len() <= index {
        slots.resize(index + 1, String::new());
    }
    &mut slots[index]
}

fn rotate_enabled(rotation: RotationMode) -> bool {
    rotation != RotationMode::Rotate0
}

fn slider_tracked(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    step: f64,
    dirty: &mut bool,
) {
    option_row(ui, name, description, |ui| {
        if ui
            .add(egui::Slider::new(value, range).step_by(step))
            .changed()
        {
            *dirty = true;
        }
    });
}

fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    if active_search(ui).is_some() {
        return;
    }
    ui.label(
        egui::RichText::new(title)
            .font(fonts::semibold(16.0))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(subtitle)
            .size(12.5)
            .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(4.0);
}

/// Space between groups, which the search results do without.
fn page_gap(ui: &mut egui::Ui, height: f32) {
    if active_search(ui).is_none() {
        ui.add_space(height);
    }
}

fn draw_page(ui: &mut egui::Ui, page: &str, properties: &mut GameProperties, dirty: &mut bool) {
    match page {
        "core-config" => page_core_config(ui, properties, dirty),
        "core-state" => page_core_state(ui, properties, dirty),
        "core-performance" => page_core_performance(ui, properties, dirty),
        "core-render" => page_core_render(ui, properties, dirty),
        "core-rotation" => page_core_rotation(ui, properties, dirty),
        "core-artwork" => page_core_artwork(ui, properties, dirty),
        "core-screen" => page_core_screen(ui, properties, dirty),
        "core-vector" => page_core_vector(ui, properties, dirty),
        "core-sound" => page_core_sound(ui, properties, dirty),
        "core-input" => page_core_input(ui, properties, dirty),
        "core-input-auto" => page_core_input_auto(ui, properties, dirty),
        "core-debug" => page_core_debug(ui, properties, dirty),
        "core-misc" => page_core_misc(ui, properties, dirty),
        "scripting" => page_scripting(ui, properties, dirty),
        "osd-input-mapping" => page_osd_input_mapping(ui, properties, dirty),
        "osd-fonts" => page_osd_fonts(ui, properties, dirty),
        "osd-output" => page_osd_output(ui, properties, dirty),
        "osd-input-providers" => page_osd_input_providers(ui, properties, dirty),
        "osd-debugging" => page_osd_debugging(ui, properties, dirty),
        "osd-performance" => page_osd_performance(ui, properties, dirty),
        "osd-video" => page_osd_video(ui, properties, dirty),
        "osd-sound" => page_osd_sound(ui, properties, dirty),
        "osd-midi" => page_osd_midi(ui, properties, dirty),
        "osd-network" => page_osd_network(ui, properties, dirty),
        "opengl" => page_opengl(ui, properties, dirty),
        "bgfx" => page_bgfx(ui, properties, dirty),
        "sdl" => page_sdl(ui, properties, dirty),
        _ => {}
    }
}

fn page_core_config(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Configuration Options"),
        tr!("Control how MAME loads and saves configuration files"),
    );

    option_group(ui, None, |ui| {
        check_tracked(
            ui,
            "-readconfig",
            tr!("enable loading of configuration files"),
            &mut p.miscellaneous.read_config,
            dirty,
        );
        check_tracked(
            ui,
            "-writeconfig",
            tr!("write configuration to (driver).ini on exit"),
            &mut p.miscellaneous.write_config,
            dirty,
        );
    });
}

fn page_core_state(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core State/Playback Options"),
        tr!("Configure save states, recording, and playback features"),
    );

    option_group(ui, Some(tr!("Save States")), |ui| {
        optional_text_row(
            ui,
            "-state",
            tr!("saved state to load"),
            &mut p.miscellaneous.state_name,
            dirty,
        );
        check_tracked(
            ui,
            "-autosave",
            tr!("automatically restore state on start and save on exit for supported systems"),
            &mut p.miscellaneous.auto_save,
            dirty,
        );
        check_tracked(
            ui,
            "-rewind",
            tr!("enable rewind savestates"),
            &mut p.miscellaneous.rewind,
            dirty,
        );
        option_row(
            ui,
            "-rewind_capacity",
            tr!("rewind buffer size in megabytes"),
            |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut p.miscellaneous.rewind_capacity).range(10..=1000),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Recording & Playback")), |ui| {
        optional_browse_row(
            ui,
            "-playback",
            tr!("playback an input file"),
            &mut p.miscellaneous.playback_file,
            dirty,
        );
        optional_browse_row(
            ui,
            "-record",
            tr!("record an input file"),
            &mut p.miscellaneous.record_file,
            dirty,
        );
        check_tracked(
            ui,
            "-exit_after_playback",
            tr!("close the program at the end of playback"),
            &mut p.miscellaneous.exit_after,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Artwork Options")), |ui| {
        check_tracked(
            ui,
            "-burnin",
            tr!("show burn-in effects"),
            &mut p.miscellaneous.burnin,
            dirty,
        );
    });
}

fn page_core_performance(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Performance Options"),
        tr!("Optimize MAME's performance and emulation speed"),
    );

    option_group(ui, Some(tr!("Frame Control")), |ui| {
        check_tracked(
            ui,
            "-autoframeskip",
            tr!("enable automatic frameskip adjustment to maintain emulation speed"),
            &mut p.screen.auto_frameskip,
            dirty,
        );
        option_row(
            ui,
            "-frameskip",
            tr!("set frameskip to fixed value, 0-10 (upper limit with autoframeskip)"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.screen.frameskip_value).range(0..=10))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-seconds_to_run",
            tr!("number of emulated seconds to run before automatically exiting"),
            |ui| {
                let mut seconds = p.screen.seconds_to_run;
                if ui
                    .add(egui::DragValue::new(&mut seconds).range(0..=3600))
                    .changed()
                {
                    p.screen.seconds_to_run = seconds;
                    *dirty = true;
                }
            },
        );
        check_tracked(
            ui,
            "-throttle",
            tr!("throttle emulation to keep system running in sync with real time"),
            &mut p.display.throttle,
            dirty,
        );
        check_tracked(
            ui,
            "-sleep",
            tr!("enable sleeping, which gives time back to other applications when idle"),
            &mut p.screen.sleep_when_idle,
            dirty,
        );
        slider_tracked(
            ui,
            "-speed",
            tr!("controls the speed of gameplay, relative to realtime; smaller numbers are slower"),
            &mut p.screen.emulation_speed,
            0.1..=10.0,
            0.1,
            dirty,
        );
        check_tracked(
            ui,
            "-refreshspeed",
            tr!(
                "automatically adjust emulation speed to keep the emulated refresh rate slower than the host screen"
            ),
            &mut p.screen.refresh_speed,
            dirty,
        );
        check_tracked(
            ui,
            "-lowlatency",
            tr!("draws new frame before throttling to reduce input latency"),
            &mut p.screen.low_latency,
            dirty,
        );
    });
}

fn page_core_render(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Render Options"),
        tr!("Configure rendering and scaling options"),
    );

    option_group(ui, Some(tr!("Scaling Options")), |ui| {
        check_tracked(
            ui,
            "-keepaspect",
            tr!("maintain aspect ratio when scaling to fill output screen/window"),
            &mut p.display.enforce_aspect_ratio,
            dirty,
        );
        check_tracked(
            ui,
            "-unevenstretch",
            tr!(
                "allow non-integer ratios when scaling to fill output screen/window horizontally or vertically"
            ),
            &mut p.display.use_non_integer_scaling,
            dirty,
        );
        check_tracked(
            ui,
            "-unevenstretchx",
            tr!("allow non-integer ratios when scaling to fill output screen/window horizontally"),
            &mut p.display.stretch_only_x_axis,
            dirty,
        );
        check_tracked(
            ui,
            "-unevenstretchy",
            tr!("allow non-integer ratios when scaling to fill output screen/window vertically"),
            &mut p.display.stretch_only_y_axis,
            dirty,
        );
        check_tracked(
            ui,
            "-autostretchxy",
            tr!("automatically apply -unevenstretchx/y based on source native orientation"),
            &mut p.display.auto_select_stretch_axis,
            dirty,
        );
        check_tracked(
            ui,
            "-intoverscan",
            tr!("allow overscan on integer scaled targets"),
            &mut p.display.overscan_on_targets,
            dirty,
        );
        option_row(
            ui,
            "-intscalex",
            tr!("set horizontal integer scale factor"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.display.horizontal_scale_factor).range(0..=10))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-intscaley",
            tr!("set vertical integer scale factor"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.display.vertical_scale_factor).range(0..=10))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_core_rotation(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Rotation Options"),
        tr!("Configure screen rotation and flipping"),
    );

    option_group(ui, Some(tr!("Rotation Settings")), |ui| {
        option_row(
            ui,
            "-rotate",
            tr!("rotate the game screen according to the game's orientation when needed"),
            |ui| {
                let mut rotate = rotate_enabled(p.display.rotation);
                if ui.checkbox(&mut rotate, tr!("Enabled")).changed() {
                    p.display.rotation = if rotate {
                        RotationMode::Default
                    } else {
                        RotationMode::Rotate0
                    };
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-ror",
            tr!("rotate screen clockwise 90 degrees"),
            |ui| {
                let mut ror = p.display.rotation == RotationMode::Rotate90;
                if ui.checkbox(&mut ror, tr!("Enabled")).changed() {
                    p.display.rotation = if ror {
                        RotationMode::Rotate90
                    } else {
                        RotationMode::Default
                    };
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-rol",
            tr!("rotate screen counterclockwise 90 degrees"),
            |ui| {
                let mut rol = p.display.rotation == RotationMode::Rotate270;
                if ui.checkbox(&mut rol, tr!("Enabled")).changed() {
                    p.display.rotation = if rol {
                        RotationMode::Rotate270
                    } else {
                        RotationMode::Default
                    };
                    *dirty = true;
                }
            },
        );
        check_tracked(
            ui,
            "-autoror",
            tr!("automatically rotate screen clockwise 90 degrees if vertical"),
            &mut p.display.auto_rotate_right,
            dirty,
        );
        check_tracked(
            ui,
            "-autorol",
            tr!("automatically rotate screen counterclockwise 90 degrees if vertical"),
            &mut p.display.auto_rotate_left,
            dirty,
        );
        check_tracked(
            ui,
            "-flipx",
            tr!("flip screen left-right"),
            &mut p.display.flip_screen_left_right,
            dirty,
        );
        check_tracked(
            ui,
            "-flipy",
            tr!("flip screen upside-down"),
            &mut p.display.flip_screen_upside_down,
            dirty,
        );
    });
}

fn page_core_artwork(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Artwork Options"),
        tr!("Configure artwork display settings"),
    );

    option_group(ui, Some(tr!("Artwork Settings")), |ui| {
        check_tracked(
            ui,
            "-artwork_crop",
            tr!("crop artwork so emulated screen image fills output screen/window in one axis"),
            &mut p.miscellaneous.crop,
            dirty,
        );
        optional_text_row(
            ui,
            "-fallback_artwork",
            tr!("fallback artwork if no external artwork or internal driver layout defined"),
            &mut p.miscellaneous.fallback_artwork,
            dirty,
        );
        optional_text_row(
            ui,
            "-override_artwork",
            tr!("override artwork for external artwork and internal driver layout"),
            &mut p.miscellaneous.override_artwork,
            dirty,
        );
    });
}

fn page_core_screen(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Screen Options"),
        tr!("Configure screen display settings"),
    );

    option_group(ui, Some(tr!("Display Settings")), |ui| {
        slider_tracked(
            ui,
            "-brightness",
            tr!("default game screen brightness correction"),
            &mut p.display.brightness_correction,
            0.1..=2.0,
            0.1,
            dirty,
        );
        slider_tracked(
            ui,
            "-contrast",
            tr!("default game screen contrast correction"),
            &mut p.display.contrast_correction,
            0.1..=2.0,
            0.1,
            dirty,
        );
        slider_tracked(
            ui,
            "-gamma",
            tr!("default game screen gamma correction"),
            &mut p.display.gamma_correction,
            0.1..=3.0,
            0.1,
            dirty,
        );
        slider_tracked(
            ui,
            "-pause_brightness",
            tr!("amount to scale the screen brightness when paused"),
            &mut p.display.pause_brightness,
            0.0..=1.0,
            0.05,
            dirty,
        );
        optional_browse_row(
            ui,
            "-effect",
            tr!("name of a PNG file to use for visual effects, or 'none'"),
            &mut p.screen.effect,
            dirty,
        );
    });
}

fn page_core_vector(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Vector Options"),
        tr!("Configure vector display settings"),
    );

    option_group(ui, Some(tr!("Vector Display")), |ui| {
        option_row(
            ui,
            "-beam_width_min",
            tr!("set vector beam width minimum"),
            |ui| {
                if ui
                    .add(egui::Slider::new(&mut p.screen.beam_width_min, 0.1..=5.0).step_by(0.1))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-beam_width_max",
            tr!("set vector beam width maximum"),
            |ui| {
                if ui
                    .add(egui::Slider::new(&mut p.screen.beam_width_max, 0.1..=5.0).step_by(0.1))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-beam_dot_size",
            tr!("set vector beam size for dots"),
            |ui| {
                if ui
                    .add(egui::Slider::new(&mut p.screen.beam_dot_size, 0.1..=5.0).step_by(0.1))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-beam_intensity_weight",
            tr!("set vector beam intensity weight"),
            |ui| {
                if ui
                    .add(
                        egui::Slider::new(&mut p.screen.beam_intensity_weight, 0.0..=1.0)
                            .step_by(0.1),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(ui, "-flicker", tr!("set vector flicker effect"), |ui| {
            if ui
                .add(egui::Slider::new(&mut p.screen.flicker, 0..=100))
                .changed()
            {
                *dirty = true;
            }
        });
    });
}

fn page_core_sound(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Sound Options"),
        tr!("Configure audio output settings"),
    );

    option_group(ui, Some(tr!("Audio Settings")), |ui| {
        option_row(
            ui,
            "-samplerate",
            tr!("set sound output sample rate"),
            |ui| {
                let mut sample_rate = p.sound.sample_rate;
                egui::ComboBox::from_id_salt("samplerate")
                    .selected_text(format!("{} Hz", sample_rate))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut sample_rate, 11025, tr!("11025 Hz"))
                            .clicked()
                        {
                            p.sound.sample_rate = sample_rate;
                            *dirty = true;
                        }
                        if ui
                            .selectable_value(&mut sample_rate, 22050, tr!("22050 Hz"))
                            .clicked()
                        {
                            p.sound.sample_rate = sample_rate;
                            *dirty = true;
                        }
                        if ui
                            .selectable_value(&mut sample_rate, 44100, tr!("44100 Hz"))
                            .clicked()
                        {
                            p.sound.sample_rate = sample_rate;
                            *dirty = true;
                        }
                        if ui
                            .selectable_value(&mut sample_rate, 48000, tr!("48000 Hz"))
                            .clicked()
                        {
                            p.sound.sample_rate = sample_rate;
                            *dirty = true;
                        }
                    });
            },
        );
        check_tracked(
            ui,
            "-samples",
            tr!("enable the use of external samples if available"),
            &mut p.sound.use_samples,
            dirty,
        );
        option_row(
            ui,
            "-volume",
            tr!("sound volume in decibels (-32 to 0)"),
            |ui| {
                if ui
                    .add(egui::Slider::new(&mut p.sound.volume_attenuation, -32..=0))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_core_input(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Input Options"),
        tr!("Configure input device settings and mappings"),
    );

    option_group(ui, Some(tr!("Keyboard Settings")), |ui| {
        check_tracked(
            ui,
            "-multikeyboard",
            tr!("enable separate input from each keyboard device (if present)"),
            &mut p.miscellaneous.multi_keyboard,
            dirty,
        );
        check_tracked(
            ui,
            "-multimouse",
            tr!("enable separate input from each mouse device (if present)"),
            &mut p.miscellaneous.multi_mouse,
            dirty,
        );
        check_tracked(
            ui,
            "-steadykey",
            tr!("enable steadykey support"),
            &mut p.miscellaneous.steady_key,
            dirty,
        );
        check_tracked(
            ui,
            "-ui_active",
            tr!("enable user interface on top of emulated keyboard (if present)"),
            &mut p.miscellaneous.ui_active,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Joystick Settings")), |ui| {
        text_row(
            ui,
            "-joystick_map",
            tr!("explicit joystick map, or auto to auto-select"),
            &mut p.miscellaneous.joystick_map,
            dirty,
        );
        option_row(
            ui,
            "-joystick_deadzone",
            tr!("center deadzone range for joystick where change is ignored (0.0 center, 1.0 end)"),
            |ui| {
                if ui
                    .add(
                        egui::Slider::new(&mut p.miscellaneous.joystick_deadzone, 0.0..=1.0)
                            .step_by(0.1),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-joystick_saturation",
            tr!(
                "end of axis saturation range for joystick where change is ignored (0.0 center, 1.0 end)"
            ),
            |ui| {
                if ui
                    .add(
                        egui::Slider::new(&mut p.miscellaneous.joystick_saturation, 0.0..=1.0)
                            .step_by(0.05),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-joystick_threshold",
            tr!("threshold for joystick to be considered active as a switch (0.0 center, 1.0 end)"),
            |ui| {
                if ui
                    .add(
                        egui::Slider::new(&mut p.miscellaneous.joystick_threshold, 0.0..=1.0)
                            .step_by(0.1),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        check_tracked(
            ui,
            "-joystick_contradictory",
            tr!("enable contradictory direction digital joystick input at the same time"),
            &mut p.miscellaneous.contradictory,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Other Input Settings")), |ui| {
        check_tracked(
            ui,
            "-natural",
            tr!("specifies whether to use a natural keyboard or not"),
            &mut p.miscellaneous.natural,
            dirty,
        );
        option_row(
            ui,
            "-coin_impulse",
            tr!("set coin impulse time (n<0 disable impulse, n==0 obey driver, 0<n set time n)"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.miscellaneous.coin_impulse).range(-1..=100))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_core_input_auto(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Input Automatic Enable Options"),
        tr!("Configure automatic input device selection based on game controls"),
    );

    option_group(ui, Some(tr!("Auto Device Selection")), |ui| {
        option_row(
            ui,
            "-paddle_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a paddle control is present"),
            |ui| {
                auto_device_combo(
                    ui,
                    "paddle_device",
                    &mut p.miscellaneous.paddle_device,
                    dirty,
                );
            },
        );
        option_row(
            ui,
            "-adstick_device",
            tr!(
                "enable (none|keyboard|mouse|lightgun|joystick) if an analog joystick control is present"
            ),
            |ui| {
                auto_device_combo(
                    ui,
                    "adstick_device",
                    &mut p.miscellaneous.adstick_device,
                    dirty,
                );
            },
        );
        option_row(
            ui,
            "-pedal_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a pedal control is present"),
            |ui| {
                auto_device_combo(ui, "pedal_device", &mut p.miscellaneous.pedal_device, dirty);
            },
        );
        option_row(
            ui,
            "-dial_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a dial control is present"),
            |ui| {
                auto_device_combo(ui, "dial_device", &mut p.miscellaneous.dial_device, dirty);
            },
        );
        option_row(
            ui,
            "-trackball_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a trackball control is present"),
            |ui| {
                auto_device_combo(
                    ui,
                    "trackball_device",
                    &mut p.miscellaneous.trackball_device,
                    dirty,
                );
            },
        );
        option_row(
            ui,
            "-lightgun_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a lightgun control is present"),
            |ui| {
                auto_device_combo(
                    ui,
                    "lightgun_device",
                    &mut p.miscellaneous.lightgun_device,
                    dirty,
                );
            },
        );
        option_row(
            ui,
            "-positional_device",
            tr!(
                "enable (none|keyboard|mouse|lightgun|joystick) if a positional control is present"
            ),
            |ui| {
                auto_device_combo(
                    ui,
                    "positional_device",
                    &mut p.miscellaneous.positional_device,
                    dirty,
                );
            },
        );
        option_row(
            ui,
            "-mouse_device",
            tr!("enable (none|keyboard|mouse|lightgun|joystick) if a mouse control is present"),
            |ui| {
                auto_device_combo(ui, "mouse_device", &mut p.miscellaneous.mouse_device, dirty);
            },
        );
    });
}

fn page_core_debug(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Debugging Options"),
        tr!("Configure debugging and logging features"),
    );

    option_group(ui, Some(tr!("Debugging")), |ui| {
        check_tracked(
            ui,
            "-verbose",
            tr!("display additional diagnostic information"),
            &mut p.miscellaneous.verbose,
            dirty,
        );
        check_tracked(
            ui,
            "-log",
            tr!("generate an error.log file"),
            &mut p.miscellaneous.log,
            dirty,
        );
        check_tracked(
            ui,
            "-oslog",
            tr!("output error.log data to the system debugger"),
            &mut p.miscellaneous.oslog,
            dirty,
        );
        check_tracked(
            ui,
            "-debug",
            tr!("enable/disable debugger"),
            &mut p.miscellaneous.debug,
            dirty,
        );
        check_tracked(
            ui,
            "-update_in_pause",
            tr!("keep calling video updates while in pause"),
            &mut p.miscellaneous.update_pause,
            dirty,
        );
        optional_browse_row(
            ui,
            "-debugscript",
            tr!("script for debugger"),
            &mut p.miscellaneous.debug_script,
            dirty,
        );
        check_tracked(
            ui,
            "-debuglog",
            tr!("write debug console output to debug.log"),
            &mut p.miscellaneous.debuglog,
            dirty,
        );
    });
}

fn page_core_misc(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Core Miscellaneous Options"),
        tr!("Configure various system and UI settings"),
    );

    option_group(ui, Some(tr!("System Settings")), |ui| {
        check_tracked(
            ui,
            "-drc",
            tr!("enable DRC CPU core if available"),
            &mut p.miscellaneous.drc,
            dirty,
        );
        check_tracked(
            ui,
            "-drc_use_c",
            tr!("force DRC to use C backend"),
            &mut p.miscellaneous.drc_c,
            dirty,
        );
        check_tracked(
            ui,
            "-drc_log_uml",
            tr!("write DRC UML disassembly log"),
            &mut p.miscellaneous.log_uml,
            dirty,
        );
        check_tracked(
            ui,
            "-drc_log_native",
            tr!("write DRC native disassembly log"),
            &mut p.miscellaneous.log_native,
            dirty,
        );
        optional_text_row(
            ui,
            "-bios",
            tr!("select the system BIOS to use"),
            &mut p.miscellaneous.bios,
            dirty,
        );
        check_tracked(
            ui,
            "-cheat",
            tr!("enable cheat subsystem"),
            &mut p.miscellaneous.cheat,
            dirty,
        );
        check_tracked(
            ui,
            "-skip_gameinfo",
            tr!("skip displaying the system information screen at startup"),
            &mut p.miscellaneous.skip,
            dirty,
        );
        optional_text_row(
            ui,
            "-ramsize",
            tr!("size of RAM (if supported by driver)"),
            &mut p.miscellaneous.ram_size,
            dirty,
        );
        option_row(ui, "-nvram_save", tr!("save NVRAM data on exit"), |ui| {
            let mut changed = false;
            egui::ComboBox::from_id_salt("nvram_save")
                .selected_text(p.miscellaneous.nvram_save.label())
                .show_ui(ui, |ui| {
                    for mode in NvramSaveMode::ALL.iter().copied() {
                        changed |= ui
                            .selectable_value(&mut p.miscellaneous.nvram_save, mode, mode.label())
                            .changed();
                    }
                });
            if changed {
                *dirty = true;
            }
        });
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("UI Settings")), |ui| {
        optional_text_row(
            ui,
            "-uifont",
            tr!("specify a font to use"),
            &mut p.miscellaneous.ui_font,
            dirty,
        );
        option_row(ui, "-ui", tr!("type of UI (simple|cabinet)"), |ui| {
            let mut changed = false;
            egui::ComboBox::from_id_salt("ui_type")
                .selected_text(p.miscellaneous.ui_type.label())
                .show_ui(ui, |ui| {
                    for ui_type in MameUiType::ALL.iter().copied() {
                        changed |= ui
                            .selectable_value(
                                &mut p.miscellaneous.ui_type,
                                ui_type,
                                ui_type.label(),
                            )
                            .changed();
                    }
                });
            if changed {
                *dirty = true;
            }
        });
        check_tracked(
            ui,
            "-confirm_quit",
            tr!("ask for confirmation before exiting"),
            &mut p.miscellaneous.confirm,
            dirty,
        );
        check_tracked(
            ui,
            "-ui_mouse",
            tr!("display UI mouse cursor"),
            &mut p.miscellaneous.ui_mouse,
            dirty,
        );
        optional_text_row(
            ui,
            "-language",
            tr!("specify the language to use"),
            &mut p.miscellaneous.language,
            dirty,
        );
        check_tracked(
            ui,
            "-console",
            tr!("enable console output"),
            &mut p.miscellaneous.console,
            dirty,
        );
        check_tracked(
            ui,
            "-switchres",
            tr!("enable switchres support"),
            &mut p.miscellaneous.switchres,
            dirty,
        );
    });
}

fn page_scripting(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("Scripting Options"),
        tr!("Configure Lua scripting and plugin settings"),
    );

    option_group(ui, Some(tr!("Scripting Settings")), |ui| {
        optional_text_row(
            ui,
            "-autoboot_command",
            tr!("command to execute after machine boot"),
            &mut p.miscellaneous.autoboot_command,
            dirty,
        );
        option_row(
            ui,
            "-autoboot_delay",
            tr!("delay before executing autoboot command (seconds)"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.miscellaneous.autoboot_delay).range(0..=60))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        optional_browse_row(
            ui,
            "-autoboot_script",
            tr!("Lua script to execute after machine boot"),
            &mut p.miscellaneous.autoboot_script,
            dirty,
        );
        check_tracked(
            ui,
            "-console",
            tr!("enable emulator Lua console"),
            &mut p.miscellaneous.console,
            dirty,
        );
        check_tracked(
            ui,
            "-plugins",
            tr!("enable Lua plugin support"),
            &mut p.miscellaneous.plugins,
            dirty,
        );
        optional_text_row(
            ui,
            "-plugin",
            tr!("list of plugins to enable"),
            &mut p.miscellaneous.plugin,
            dirty,
        );
        optional_text_row(
            ui,
            "-noplugin",
            tr!("list of plugins to disable"),
            &mut p.miscellaneous.noplugin,
            dirty,
        );
    });
}

fn page_osd_input_mapping(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Input Mapping Options"),
        tr!("Configure input mapping and controller settings"),
    );

    option_group(ui, Some(tr!("Input Mapping")), |ui| {
        option_row(
            ui,
            "-uimodekey",
            tr!("key to enable/disable MAME controls when emulated system has keyboard inputs"),
            |ui| {
                let mut ui_mode_key = p.osd_options.ui_mode_key.clone().unwrap_or_default();
                if ui.text_edit_singleline(&mut ui_mode_key).changed() {
                    p.osd_options.ui_mode_key = if ui_mode_key.is_empty() {
                        None
                    } else {
                        Some(ui_mode_key)
                    };
                    *dirty = true;
                }
            },
        );
        optional_browse_row(
            ui,
            "-controller_map",
            tr!("game controller mapping file"),
            &mut p.osd_options.controller_map_file,
            dirty,
        );
        option_row(
            ui,
            "-background_input",
            tr!("don't ignore input when losing UI focus"),
            |ui| {
                if ui
                    .checkbox(&mut p.osd_options.background_input, tr!("Enabled"))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_osd_fonts(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Font Options"),
        tr!("Configure font provider settings"),
    );

    option_group(ui, Some(tr!("Font Settings")), |ui| {
        option_row(
            ui,
            "-uifontprovider",
            tr!("provider for UI font: auto, sdl or none"),
            |ui| {
                let selected = match p.osd_options.ui_font_provider {
                    OSDProvider::Auto => tr!("Auto"),
                    OSDProvider::SDL => tr!("SDL"),
                    OSDProvider::None => tr!("None"),
                };
                egui::ComboBox::from_id_salt("uifontprovider")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.ui_font_provider,
                                OSDProvider::Auto,
                                tr!("Auto"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.ui_font_provider,
                                OSDProvider::SDL,
                                tr!("SDL"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.ui_font_provider,
                                OSDProvider::None,
                                tr!("None"),
                            )
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });
}

fn page_osd_output(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Output Options"),
        tr!("Configure output notification settings"),
    );

    option_group(ui, Some(tr!("Output Settings")), |ui| {
        option_row(
            ui,
            "-output",
            tr!("provider for output notifications: none, console or network"),
            |ui| {
                let selected = match p.osd_options.output_provider {
                    OutputProvider::None => tr!("None"),
                    OutputProvider::Console => tr!("Console"),
                    OutputProvider::Network => tr!("Network"),
                };
                egui::ComboBox::from_id_salt("output")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.output_provider,
                                OutputProvider::None,
                                tr!("None"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.output_provider,
                                OutputProvider::Console,
                                tr!("Console"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.osd_options.output_provider,
                                OutputProvider::Network,
                                tr!("Network"),
                            )
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });
}

fn page_osd_input_providers(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Input Provider Options"),
        tr!("Configure input device providers"),
    );

    option_group(ui, Some(tr!("Input Providers")), |ui| {
        option_row(
            ui,
            "-keyboardprovider",
            tr!("provider for keyboard input: auto, sdl or none"),
            |ui| {
                ui.horizontal(|ui| {
                    let mut changed = false;
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.keyboard_provider,
                            OSDProvider::Auto,
                            tr!("Auto"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.keyboard_provider,
                            OSDProvider::SDL,
                            tr!("SDL"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.keyboard_provider,
                            OSDProvider::None,
                            tr!("None"),
                        )
                        .changed();
                    if changed {
                        *dirty = true;
                    }
                });
            },
        );
        option_row(
            ui,
            "-mouseprovider",
            tr!("provider for mouse input: auto, sdl or none"),
            |ui| {
                ui.horizontal(|ui| {
                    let mut changed = false;
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.mouse_provider,
                            OSDProvider::Auto,
                            tr!("Auto"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.mouse_provider,
                            OSDProvider::SDL,
                            tr!("SDL"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.mouse_provider,
                            OSDProvider::None,
                            tr!("None"),
                        )
                        .changed();
                    if changed {
                        *dirty = true;
                    }
                });
            },
        );
        option_row(
            ui,
            "-lightgunprovider",
            tr!("provider for lightgun input: auto, sdl, x11 or none"),
            |ui| {
                ui.horizontal(|ui| {
                    let mut changed = false;
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.lightgun_provider,
                            LightgunProvider::Auto,
                            tr!("Auto"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.lightgun_provider,
                            LightgunProvider::SDL,
                            tr!("SDL"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.lightgun_provider,
                            LightgunProvider::X11,
                            "X11",
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.lightgun_provider,
                            LightgunProvider::None,
                            tr!("None"),
                        )
                        .changed();
                    if changed {
                        *dirty = true;
                    }
                });
            },
        );
        option_row(
            ui,
            "-joystickprovider",
            tr!("provider for joystick input: auto, sdlgame, sdljoy or none"),
            |ui| {
                ui.horizontal(|ui| {
                    let mut changed = false;
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.joystick_provider,
                            JoystickProvider::Auto,
                            tr!("Auto"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.joystick_provider,
                            JoystickProvider::SDLGame,
                            tr!("SDL Game"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.joystick_provider,
                            JoystickProvider::SDLJoy,
                            tr!("SDL Joy"),
                        )
                        .changed();
                    changed |= ui
                        .radio_value(
                            &mut p.osd_options.joystick_provider,
                            JoystickProvider::None,
                            tr!("None"),
                        )
                        .changed();
                    if changed {
                        *dirty = true;
                    }
                });
            },
        );
    });
}

fn page_osd_debugging(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Debugging Options"),
        tr!("Configure OSD-specific debugging features"),
    );

    option_group(ui, Some(tr!("OSD Debug Settings")), |ui| {
        option_row(
            ui,
            "-debugger",
            tr!("debugger used: qt, imgui, gdbstub or none"),
            |ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("debugger")
                    .selected_text(p.osd_options.debugger.label())
                    .show_ui(ui, |ui| {
                        for debugger in DebuggerType::ALL.iter().copied() {
                            changed |= ui
                                .selectable_value(
                                    &mut p.osd_options.debugger,
                                    debugger,
                                    debugger.label(),
                                )
                                .changed();
                        }
                    });
                if changed {
                    *dirty = true;
                }
            },
        );
        text_row(
            ui,
            "-debugger_host",
            tr!("address to bind to for gdbstub debugger"),
            &mut p.osd_options.debugger_host,
            dirty,
        );
        option_row(
            ui,
            "-debugger_port",
            tr!("port to use for gdbstub debugger"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.osd_options.debugger_port).range(1024..=65535))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        optional_text_row(
            ui,
            "-debugger_font",
            tr!("font to use for debugger views"),
            &mut p.osd_options.debugger_font,
            dirty,
        );
        option_row(
            ui,
            "-debugger_font_size",
            tr!("font size to use for debugger views"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.osd_options.debugger_font_size).range(8..=24))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-watchdog",
            tr!("force the program to terminate if no updates within specified number of seconds"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.osd_options.watchdog).range(0..=300))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_osd_performance(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Performance Options"),
        tr!("Configure OSD performance settings"),
    );

    option_group(ui, Some(tr!("Performance Settings")), |ui| {
        option_row(
            ui,
            "-numprocessors",
            tr!("number of processors; this overrides the number the system reports"),
            |ui| {
                let mut custom = p.miscellaneous.num_processors.is_some();
                if ui.checkbox(&mut custom, tr!("Custom")).changed() {
                    p.miscellaneous.num_processors = custom.then(|| {
                        std::thread::available_parallelism().map_or(4, |n| n.get() as u32)
                    });
                    *dirty = true;
                }
                if let Some(num_procs) = &mut p.miscellaneous.num_processors
                    && ui
                        .add(egui::DragValue::new(num_procs).range(1..=64))
                        .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-bench",
            tr!(
                "benchmark for the given number of emulated seconds; implies -video none -sound none -nothrottle"
            ),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.miscellaneous.bench).range(0..=300))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_osd_video(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Video Options"),
        tr!("Configure video output and display settings"),
    );

    option_group(ui, Some(tr!("Video Output")), |ui| {
        option_row(
            ui,
            "-video",
            tr!("video output method: opengl, bgfx, accel, soft or none"),
            |ui| {
                egui::ComboBox::from_id_salt("video")
                    .selected_text(p.display.video_mode.label())
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut p.display.video_mode,
                                VideoMode::OpenGL,
                                tr!("OpenGL"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.display.video_mode,
                                VideoMode::BGFX,
                                tr!("BGFX"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.display.video_mode,
                                VideoMode::Software,
                                tr!("Software"),
                            )
                            .changed();
                        if cfg!(target_os = "windows")
                            || p.display.video_mode == VideoMode::Direct3D
                        {
                            changed |= ui
                                .selectable_value(
                                    &mut p.display.video_mode,
                                    VideoMode::Direct3D,
                                    tr!("Direct3D"),
                                )
                                .changed();
                        }
                        changed |= ui
                            .selectable_value(
                                &mut p.display.video_mode,
                                VideoMode::Auto,
                                tr!("Auto"),
                            )
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
        option_row(
            ui,
            "-numscreens",
            tr!("number of output screens/windows to create; usually, you want just one"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.miscellaneous.num_screens).range(1..=4))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-window",
            tr!("enable window mode; otherwise, full screen mode is assumed"),
            |ui| {
                if ui
                    .checkbox(&mut p.display.run_in_window, tr!("Enabled"))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(ui, "-maximize", tr!("default to maximized windows"), |ui| {
            if ui
                .checkbox(&mut p.display.start_out_maximized, tr!("Enabled"))
                .changed()
            {
                *dirty = true;
            }
        });
        option_row(
            ui,
            "-waitvsync",
            tr!(
                "enable waiting for the start of VBLANK before flipping screens (reduces tearing effects)"
            ),
            |ui| {
                if ui
                    .checkbox(&mut p.screen.wait_for_vertical_sync, tr!("Enabled"))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-syncrefresh",
            tr!("enable using the start of VBLANK for throttling instead of the game time"),
            |ui| {
                if ui
                    .checkbox(&mut p.screen.sync_to_monitor_refresh, tr!("Enabled"))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        text_row(
            ui,
            "-monitorprovider",
            tr!("monitor discovery method: sdl"),
            &mut p.osd_options.monitor_provider,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Per-Window Settings")), |ui| {
        text_row(
            ui,
            "-screen",
            tr!("explicit name of all screens; 'auto' here will try to make a best guess"),
            &mut p.miscellaneous.screen_name,
            dirty,
        );
        option_row(
            ui,
            "-aspect",
            tr!("aspect ratio for all screens; 'auto' here will try to make a best guess"),
            |ui| {
                if ui
                    .checkbox(&mut p.miscellaneous.autoselect_aspect, tr!("Auto"))
                    .changed()
                {
                    *dirty = true;
                }
                if !p.miscellaneous.autoselect_aspect {
                    if ui
                        .add(
                            egui::DragValue::new(&mut p.miscellaneous.aspect_ratio.0).range(1..=50),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.label(":");
                    if ui
                        .add(
                            egui::DragValue::new(&mut p.miscellaneous.aspect_ratio.1).range(1..=50),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                }
            },
        );
        option_row(
            ui,
            "-resolution",
            tr!(
                "preferred resolution for all screens; format is <width>x<height>[@<refreshrate>] or 'auto'"
            ),
            |ui| {
                let mut automatic = matches!(p.miscellaneous.resolution, Resolution::Auto);
                if ui.checkbox(&mut automatic, tr!("Auto")).changed() {
                    p.miscellaneous.resolution = if automatic {
                        Resolution::Auto
                    } else {
                        Resolution::Custom(640, 480)
                    };
                    *dirty = true;
                }
                if let Resolution::Custom(width, height) = &mut p.miscellaneous.resolution {
                    if ui
                        .add(egui::DragValue::new(width).range(1..=16384))
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.label("×");
                    if ui
                        .add(egui::DragValue::new(height).range(1..=16384))
                        .changed()
                    {
                        *dirty = true;
                    }
                }
            },
        );
        option_row(ui, "-view", tr!("preferred view for all screens"), |ui| {
            let mut view = match &p.miscellaneous.view {
                ViewSelection::Auto => String::new(),
                ViewSelection::Custom(name) => name.clone(),
            };
            if ui.text_edit_singleline(&mut view).changed() {
                p.miscellaneous.view = if view.is_empty() {
                    ViewSelection::Auto
                } else {
                    ViewSelection::Custom(view)
                };
                *dirty = true;
            }
        });
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Full Screen Options")), |ui| {
        check_tracked(
            ui,
            "-switchres",
            tr!("enable resolution switching"),
            &mut p.miscellaneous.switchres,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("Accelerated Video Options")), |ui| {
        check_tracked(
            ui,
            "-filter",
            tr!("force bilinear filtering when scaling emulated video (MAME's default)"),
            &mut p.miscellaneous.bilinear,
            dirty,
        );
        option_row(
            ui,
            "-prescale",
            tr!("scale emulated video by this factor before applying filters/shaders"),
            |ui| {
                if ui
                    .add(egui::DragValue::new(&mut p.display.bitmap_prescaling).range(1..=3))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_osd_sound(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Sound Options"),
        tr!("Configure audio output backend settings"),
    );

    option_group(ui, Some(tr!("Sound Settings")), |ui| {
        option_row(
            ui,
            "-sound",
            tr!("sound output method: sdl, portaudio, pulse, pipewire or none"),
            |ui| {
                egui::ComboBox::from_id_salt("sound")
                    .selected_text(p.sound.sound_mode.label())
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(&mut p.sound.sound_mode, SoundMode::Auto, tr!("Auto"))
                            .changed();
                        changed |= ui
                            .selectable_value(&mut p.sound.sound_mode, SoundMode::SDL, tr!("SDL"))
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sound.sound_mode,
                                SoundMode::PortAudio,
                                tr!("PortAudio"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sound.sound_mode,
                                SoundMode::PulseAudio,
                                tr!("PulseAudio"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(&mut p.sound.sound_mode, SoundMode::None, tr!("None"))
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
        option_row(
            ui,
            "-audio_latency",
            tr!(
                "audio latency, 0 for default (increase to reduce glitches, decrease for responsiveness)"
            ),
            |ui| {
                if ui
                    .add(egui::Slider::new(&mut p.sound.audio_latency, 0.0..=5.0))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
    });
}

fn page_osd_midi(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD MIDI Options"),
        tr!("Configure MIDI I/O settings"),
    );

    option_group(ui, Some(tr!("MIDI Settings")), |ui| {
        option_row(
            ui,
            "-midiprovider",
            tr!("MIDI I/O method: pm or none"),
            |ui| {
                egui::ComboBox::from_id_salt("midiprovider")
                    .selected_text(p.osd_options.midi_provider.label())
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        for provider in MidiProvider::ALL.iter().copied() {
                            changed |= ui
                                .selectable_value(
                                    &mut p.osd_options.midi_provider,
                                    provider,
                                    provider.label(),
                                )
                                .changed();
                        }
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });
}

fn page_osd_network(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OSD Emulated Networking Options"),
        tr!("Configure emulated networking settings"),
    );

    option_group(ui, Some(tr!("Network Settings")), |ui| {
        option_row(
            ui,
            "-networkprovider",
            tr!("Emulated networking provider: taptun or none"),
            |ui| {
                egui::ComboBox::from_id_salt("networkprovider")
                    .selected_text(p.osd_options.network_provider.label())
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        for provider in NetworkProvider::ALL.iter().copied() {
                            changed |= ui
                                .selectable_value(
                                    &mut p.osd_options.network_provider,
                                    provider,
                                    provider.label(),
                                )
                                .changed();
                        }
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });
}

fn page_opengl(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("OpenGL-Specific Options"),
        tr!("Configure OpenGL rendering settings"),
    );

    option_group(ui, Some(tr!("OpenGL Features")), |ui| {
        check_tracked(
            ui,
            "-gl_forcepow2texture",
            tr!("force power-of-two texture sizes (default no)"),
            &mut p.advanced.force_power_of_two_textures,
            dirty,
        );
        check_tracked(
            ui,
            "-gl_notexturerect",
            tr!("don't use OpenGL GL_ARB_texture_rectangle (default on)"),
            &mut p.advanced.dont_use_gl_arb_texture_rectangle,
            dirty,
        );
        check_tracked(
            ui,
            "-gl_vbo",
            tr!("enable OpenGL VBO if available (default on)"),
            &mut p.advanced.enable_vbo,
            dirty,
        );
        check_tracked(
            ui,
            "-gl_pbo",
            tr!("enable OpenGL PBO if available (default on)"),
            &mut p.advanced.enable_pbo,
            dirty,
        );
        check_tracked(
            ui,
            "-gl_glsl",
            tr!("enable OpenGL GLSL if available (default off)"),
            &mut p.advanced.enable_glsl,
            dirty,
        );
        option_row(
            ui,
            "-gl_glsl_filter",
            tr!("enable OpenGL GLSL filtering instead of FF filtering"),
            |ui| {
                egui::ComboBox::from_id_salt("gl_glsl_filter")
                    .selected_text(match p.advanced.glsl_filter {
                        GLSLFilter::Plain => tr!("Plain"),
                        GLSLFilter::Bilinear => tr!("Bilinear"),
                        GLSLFilter::Bicubic => tr!("Bicubic"),
                    })
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut p.advanced.glsl_filter,
                                GLSLFilter::Plain,
                                tr!("Plain"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.advanced.glsl_filter,
                                GLSLFilter::Bilinear,
                                tr!("Bilinear"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.advanced.glsl_filter,
                                GLSLFilter::Bicubic,
                                tr!("Bicubic"),
                            )
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("GLSL Shaders")), |ui| {
        browse_row(
            ui,
            "-glsl_shader_mame0",
            tr!("custom OpenGL GLSL shader set mame bitmap 0"),
            string_slot(&mut p.advanced.glsl_shader_mame, 0),
            dirty,
        );
        browse_row(
            ui,
            "-glsl_shader_mame1",
            tr!("custom OpenGL GLSL shader set mame bitmap 1"),
            string_slot(&mut p.advanced.glsl_shader_mame, 1),
            dirty,
        );
        browse_row(
            ui,
            "-glsl_shader_screen0",
            tr!("custom OpenGL GLSL shader screen bitmap 0"),
            string_slot(&mut p.advanced.glsl_shader_screen, 0),
            dirty,
        );
        browse_row(
            ui,
            "-glsl_shader_screen1",
            tr!("custom OpenGL GLSL shader screen bitmap 1"),
            string_slot(&mut p.advanced.glsl_shader_screen, 1),
            dirty,
        );
    });
}

fn page_bgfx(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("BGFX Post-Processing Options"),
        tr!("Configure BGFX rendering backend and effects"),
    );

    option_group(ui, Some(tr!("BGFX Settings")), |ui| {
        optional_browse_row(
            ui,
            "-bgfx_path",
            tr!("path to BGFX-related files"),
            &mut p.advanced.bgfx_settings.bgfx_path,
            dirty,
        );
        option_row(ui, "-bgfx_backend", tr!("BGFX backend to use"), |ui| {
            let current = p.advanced.bgfx_settings.backend;
            let mut backends = BGFXBackend::available_backends();
            if !current.is_available() {
                backends.push(current);
            }
            egui::ComboBox::from_id_salt("bgfx_backend")
                .selected_text(current.label())
                .show_ui(ui, |ui| {
                    let mut changed = false;
                    for backend in backends {
                        changed |= ui
                            .selectable_value(
                                &mut p.advanced.bgfx_settings.backend,
                                backend,
                                backend.label(),
                            )
                            .changed();
                    }
                    if changed {
                        *dirty = true;
                    }
                });
        });
        option_row(
            ui,
            "-bgfx_debug",
            tr!("enable BGFX debugging statistics"),
            |ui| {
                if ui
                    .checkbox(&mut p.advanced.bgfx_settings.enable_debug, tr!("Enabled"))
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        option_row(
            ui,
            "-bgfx_screen_chains",
            tr!("comma-delimited list of screen chain JSON names, colon-delimited per-window"),
            |ui| {
                if ui
                    .text_edit_singleline(&mut p.advanced.bgfx_settings.screen_chains)
                    .changed()
                {
                    *dirty = true;
                }
            },
        );
        optional_text_row(
            ui,
            "-bgfx_shadow_mask",
            tr!("shadow mask texture name"),
            &mut p.advanced.bgfx_settings.shadow_mask,
            dirty,
        );
        optional_text_row(
            ui,
            "-bgfx_lut",
            tr!("LUT texture name"),
            &mut p.advanced.bgfx_settings.lut_texture,
            dirty,
        );
        optional_browse_row(
            ui,
            "-bgfx_avi_name",
            tr!("filename for BGFX output logging"),
            &mut p.advanced.bgfx_settings.avi_name,
            dirty,
        );
    });
}

fn page_sdl(ui: &mut egui::Ui, p: &mut GameProperties, dirty: &mut bool) {
    page_header(
        ui,
        tr!("SDL-Specific Options"),
        tr!("Configure SDL-specific settings"),
    );

    option_group(ui, Some(tr!("SDL Performance")), |ui| {
        check_tracked(
            ui,
            "-sdlvideofps",
            tr!("show SDL video performance"),
            &mut p.sdl_options.show_video_fps,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Video")), |ui| {
        check_tracked(
            ui,
            "-centerh",
            tr!("center horizontally within the view area"),
            &mut p.sdl_options.center_horizontal,
            dirty,
        );
        check_tracked(
            ui,
            "-centerv",
            tr!("center vertically within the view area"),
            &mut p.sdl_options.center_vertical,
            dirty,
        );
        option_row(
            ui,
            "-scalemode",
            tr!("Scale mode: none, hwblit, hwbest, yv12, yuy2, yv12x2, yuy2x2 (-video soft only)"),
            |ui| {
                egui::ComboBox::from_id_salt("scalemode")
                    .selected_text(p.sdl_options.scale_mode.label())
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::None,
                                tr!("None"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::HWBlit,
                                tr!("Hardware Blit"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::HWBest,
                                tr!("Hardware Best"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::YV12,
                                tr!("YV12"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::YUY2,
                                tr!("YUY2"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::YV12x2,
                                tr!("YV12 x2"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut p.sdl_options.scale_mode,
                                SDLScaleMode::YUY2x2,
                                tr!("YUY2 x2"),
                            )
                            .changed();
                        if changed {
                            *dirty = true;
                        }
                    });
            },
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Full Screen")), |ui| {
        check_tracked(
            ui,
            "-useallheads",
            tr!("split full screen image across monitors"),
            &mut p.sdl_options.use_all_heads,
            dirty,
        );
        optional_text_row(
            ui,
            "-attach_window",
            tr!("attach to arbitrary window"),
            &mut p.sdl_options.attach_window,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Keyboard Mapping")), |ui| {
        check_tracked(
            ui,
            "-keymap",
            tr!("enable keymap"),
            &mut p.sdl_options.enable_keymap,
            dirty,
        );
        optional_browse_row(
            ui,
            "-keymap_file",
            tr!("keymap filename"),
            &mut p.sdl_options.keymap_file,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Input")), |ui| {
        check_tracked(
            ui,
            "-enable_touch",
            tr!("enable touch input support"),
            &mut p.sdl_options.enable_touch,
            dirty,
        );
        check_tracked(
            ui,
            "-sixaxis",
            tr!("use special handling for PS3 Sixaxis controllers"),
            &mut p.sdl_options.sixaxis_support,
            dirty,
        );
        check_tracked(
            ui,
            "-dual_lightgun",
            tr!("enable dual lightgun input"),
            &mut p.sdl_options.dual_lightgun,
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Lightgun Mapping")), |ui| {
        text_row(
            ui,
            "-lightgun_index1",
            tr!("name of lightgun mapped to lightgun #1"),
            string_slot(&mut p.sdl_options.lightgun_mappings, 0),
            dirty,
        );
        text_row(
            ui,
            "-lightgun_index2",
            tr!("name of lightgun mapped to lightgun #2"),
            string_slot(&mut p.sdl_options.lightgun_mappings, 1),
            dirty,
        );
    });

    page_gap(ui, 16.0);

    option_group(ui, Some(tr!("SDL Low-Level Drivers")), |ui| {
        optional_text_row(
            ui,
            "-videodriver",
            tr!("SDL video driver to use ('x11', 'directfb', ... or 'auto' for SDL default"),
            &mut p.sdl_options.video_driver,
            dirty,
        );
        optional_text_row(
            ui,
            "-renderdriver",
            tr!(
                "SDL render driver to use ('software', 'opengl', 'directfb' ... or 'auto' for SDL default"
            ),
            &mut p.sdl_options.render_driver,
            dirty,
        );
        optional_text_row(
            ui,
            "-audiodriver",
            tr!("SDL audio driver to use ('alsa', 'arts', ... or 'auto' for SDL default"),
            &mut p.sdl_options.audio_driver,
            dirty,
        );
        optional_browse_row(
            ui,
            "-gl_lib",
            tr!("alternative libGL.so to use; 'auto' for system default"),
            &mut p.sdl_options.gl_lib,
            dirty,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_checkbox_matches_mame_rotate_semantics() {
        assert!(!rotate_enabled(RotationMode::Rotate0));
        assert!(rotate_enabled(RotationMode::Default));
        assert!(rotate_enabled(RotationMode::Rotate90));
        assert!(rotate_enabled(RotationMode::Rotate180));
        assert!(rotate_enabled(RotationMode::Rotate270));
    }

    #[test]
    fn command_preview_shows_norotate_for_rotate0() {
        let mut properties = GameProperties::default();
        properties.display.rotation = RotationMode::Rotate0;
        let mut preview = String::new();
        write_command_preview(&properties, &mut preview);
        assert!(preview.contains(" -norotate"));

        properties.display.rotation = RotationMode::Default;
        write_command_preview(&properties, &mut preview);
        assert!(!preview.contains("-norotate"));
    }

    #[test]
    fn string_slot_grows_short_shader_and_lightgun_lists() {
        let mut slots = Vec::new();
        string_slot(&mut slots, 1).push_str("shader");
        assert_eq!(slots, vec![String::new(), "shader".to_owned()]);
    }

    fn text_center_in_shape(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .rev()
                .find_map(|child| text_center_in_shape(child, label)),
            _ => None,
        }
    }

    #[test]
    fn tracked_control_click_marks_the_dialog_dirty() {
        let ctx = egui::Context::default();
        crate::ui::redesign::fonts::install(&ctx);
        let mut value = false;
        let mut dirty = false;
        let mut time = 0.0;
        let mut render = |events: Vec<egui::Event>| {
            time += 0.05;
            let time = time;
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        check_tracked(ui, "-option", "description", &mut value, &mut dirty);
                    });
                },
            )
        };

        let _ = render(Vec::new());
        let output = render(Vec::new());
        let center = output
            .shapes
            .iter()
            .rev()
            .find_map(|clipped| text_center_in_shape(&clipped.shape, "Enabled"))
            .expect("tracked checkbox label");
        let pointer = |pressed| {
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let _ = render(pointer(true));
        let _ = render(pointer(false));

        assert!(value, "clicking the checkbox updates the model");
        assert!(dirty, "clicking the checkbox enables Save");
    }

    #[test]
    fn command_preview_includes_newly_wired_options() {
        let mut properties = GameProperties::default();
        properties.miscellaneous.read_config = false;
        properties.miscellaneous.state_name = Some("slot1".into());
        properties.miscellaneous.rewind_capacity = 250;
        properties.miscellaneous.playback_file = Some("input.inp".into());
        properties.miscellaneous.record_file = Some("output.inp".into());
        properties.miscellaneous.fallback_artwork = Some("classic".into());
        properties.miscellaneous.override_artwork = Some("arcade".into());
        properties.miscellaneous.joystick_map = "4,4,4,4".into();
        properties.miscellaneous.joystick_deadzone = 0.4;
        properties.miscellaneous.coin_impulse = 5;
        properties.miscellaneous.paddle_device = AutoInputDevice::Mouse;
        properties.miscellaneous.mouse_device = AutoInputDevice::None;
        properties.miscellaneous.debug_script = Some("debug.lua".into());
        properties.miscellaneous.drc = false;
        properties.miscellaneous.bios = Some("bios1".into());
        properties.miscellaneous.ram_size = Some("8M".into());
        properties.miscellaneous.nvram_save = NvramSaveMode::None;
        properties.miscellaneous.ui_font = Some("ui.fnt".into());
        properties.miscellaneous.ui_type = MameUiType::Cabinet;
        properties.miscellaneous.ui_mouse = false;
        properties.miscellaneous.language = Some("en".into());
        properties.miscellaneous.autoboot_command = Some("boot".into());
        properties.miscellaneous.autoboot_delay = 2;
        properties.miscellaneous.autoboot_script = Some("boot.lua".into());
        properties.miscellaneous.plugins = false;
        properties.miscellaneous.plugin = Some("hiscore".into());
        properties.miscellaneous.noplugin = Some("cheat".into());
        properties.miscellaneous.bench = 5;
        properties.miscellaneous.screen_name = "lcd".into();
        properties.screen.beam_width_min = 0.5;
        properties.screen.flicker = 20;
        properties.osd_options.debugger = DebuggerType::GdbStub;
        properties.osd_options.debugger_host = "0.0.0.0".into();
        properties.osd_options.debugger_port = 12345;
        properties.osd_options.debugger_font = Some("debug.fnt".into());
        properties.osd_options.debugger_font_size = 16;
        properties.osd_options.watchdog = 30;
        properties.osd_options.midi_provider = MidiProvider::PortMidi;
        properties.osd_options.network_provider = NetworkProvider::TapTun;
        properties.osd_options.monitor_provider = "x11".into();
        properties.display.video_mode = VideoMode::BGFX;
        properties.advanced.bgfx_settings.bgfx_path = Some("/bgfx".into());
        properties.advanced.bgfx_settings.avi_name = Some("output.avi".into());

        let mut preview = String::new();
        write_command_preview(&properties, &mut preview);
        for fragment in [
            "-noreadconfig",
            "-state slot1",
            "-rewind_capacity 250",
            "-playback input.inp",
            "-record output.inp",
            "-fallback_artwork classic",
            "-override_artwork arcade",
            "-joystick_map 4,4,4,4",
            "-joystick_deadzone 0.4",
            "-coin_impulse 5",
            "-paddle_device mouse",
            "-mouse_device none",
            "-debugscript debug.lua",
            "-nodrc",
            "-bios bios1",
            "-ramsize 8M",
            "-nonvram_save",
            "-uifont ui.fnt",
            "-ui cabinet",
            "-noui_mouse",
            "-language en",
            "-autoboot_command boot",
            "-autoboot_delay 2",
            "-autoboot_script boot.lua",
            "-noplugins",
            "-plugin hiscore",
            "-noplugin cheat",
            "-bench 5",
            "-screen lcd",
            "-beam_width_min 0.5",
            "-flicker 20",
            "-debugger gdbstub",
            "-debugger_host 0.0.0.0",
            "-debugger_port 12345",
            "-debugger_font debug.fnt",
            "-debugger_font_size 16",
            "-watchdog 30",
            "-midiprovider pm",
            "-networkprovider taptun",
            "-monitorprovider x11",
            "-bgfx_path /bgfx",
            "-bgfx_avi_name output.avi",
        ] {
            assert!(
                preview.contains(fragment),
                "preview missing {fragment:?}: {preview}"
            );
        }
    }

    #[test]
    fn restore_defaults_keeps_the_profile_game_name() {
        let mut config = AppConfig::default();
        config.default_game_properties.game_name = "Arcade Defaults".to_owned();
        let mut dialog = AdvancedMameSettingsDialog::new(&config);
        dialog.working.miscellaneous.cheat = true;
        dialog.restore_defaults();
        assert_eq!(dialog.working.game_name, "Arcade Defaults");
        assert!(!dialog.working.miscellaneous.cheat);
    }

    #[test]
    fn the_search_finds_options_on_every_page_and_hides_the_others() {
        fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, out)),
                _ => {}
            }
        }
        let mut config = AppConfig::default();
        let mut dialog = AdvancedMameSettingsDialog::new(&config);
        dialog.search_text = "NVRAM".into();
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        let mut drawn = Vec::new();
        for _ in 0..2 {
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
            drawn.clear();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut drawn);
            }
        }
        assert!(drawn.iter().any(|text| text.contains("nvram")), "{drawn:?}");
        assert!(!drawn.iter().any(|text| text == "-readconfig"));
    }

    #[test]
    fn the_option_list_holds_what_the_pages_offer() {
        let has = |name: &str| ALL_OPTIONS.iter().any(|option| option.name == name);
        for name in ["-video", "-readconfig", "-nvram_save", "-beam_width_min"] {
            assert!(has(name), "{name} is missing");
        }
        assert!(ALL_OPTIONS.len() > 150, "only {}", ALL_OPTIONS.len());
        assert!(
            ALL_OPTIONS
                .iter()
                .all(|option| !option.description.is_empty())
        );
    }

    #[test]
    fn the_browse_buttons_stay_inside_the_window() {
        fn buttons(shape: &egui::Shape, out: &mut Vec<f32>) {
            match shape {
                egui::Shape::Text(text) if text.galley.text() == "Browse" => {
                    out.push(text.visual_bounding_rect().right());
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| buttons(shape, out)),
                _ => {}
            }
        }
        let mut config = AppConfig::default();
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        for width in [900.0, 1440.0] {
            let mut dialog = AdvancedMameSettingsDialog::new(&config);
            dialog.active_page = "core-state";
            let mut found = Vec::new();
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.0),
                    )),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| {
                    dialog.show(ctx, &mut true, &mut config);
                });
                found.clear();
                for clipped in &output.shapes {
                    buttons(&clipped.shape, &mut found);
                }
            }
            let window = f32::min(width - 48.0, 1100.0);
            let edge = (width + window) / 2.0 - 16.0;
            assert!(!found.is_empty());
            assert!(
                found.iter().all(|right| *right < edge),
                "{found:?} past {edge}"
            );
        }
    }
}
