use super::super::fonts;
use super::super::state::SettingsSection;
use super::super::tokens::{ACCENTS, RedesignTokens};
use super::super::widgets::{
    card_frame, download_status, format_count, secondary_button, section_header, sidebar_row,
    status_dot, tab_button,
};
use super::mame_install;
use crate::app::MameApp;
use crate::mame::download_queue::DownloadState;
use crate::mame::mame_home;
use crate::mame::media_packs::{self, MediaPackKind};
use crate::mame::support_files::SupportFileKind;
use crate::mame::version_manager::{
    CAN_INSTALL_MAME, MAME_SIZES, MAME_SOURCE, MameManagerStatus, format_bytes,
};
use crate::models::keyboard::default_keyboard_bindings;
use crate::models::{
    AppConfig, Preferences, ScreenProperties, UI_SCALE_PRESETS, VideoDelay, VideoMode,
};
use crate::ui::components::advanced_mame_settings::{ALL_OPTIONS, OptionEntry};
use crate::ui::components::game_properties::{PropertiesTab, controls_tab};
use crate::ui::components::mame_finder;
use crate::ui::panels::video_player;
use crate::{tr, trf};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Default)]
pub struct SettingsAction {
    pub style_changed: bool,
    pub save_config: bool,
    pub rescan_needed: bool,
    /// Open the full editor for the defaults applied to all games.
    pub open_default_properties: Option<PropertiesTab>,
    /// Open all MAME options, on what matches this text.
    pub open_all_options: Option<String>,
    /// Open the comparison of the ROM set with MAME versions.
    pub open_rom_match: bool,
    /// Show arcade mode, to see what was chosen.
    pub open_arcade: bool,
}

impl SettingsAction {
    fn saved(&mut self, rescan: bool) {
        self.save_config = true;
        self.rescan_needed |= rescan;
    }
}

const COMPACT_BREAKPOINT: f32 = 680.0;
const SAVED_AT_KEY: &str = "settings_saved_at";
const SAVED_BADGE_ID: &str = "settings_saved_badge";
const JUMP_HEADING_KEY: &str = "settings_jump_to_heading";

/// Where a search result leads.
#[derive(Clone, Copy, PartialEq)]
enum SearchTarget {
    Section(SettingsSection),
    /// The comparison of the ROM set with MAME versions, on its own page.
    RomMatch,
    /// A page of the default game options, in its own window.
    GameOptions(PropertiesTab),
}

use SearchTarget::{GameOptions, RomMatch, Section};

/// Settings topics shown by the search box: title, extra words, destination,
/// and the heading to reveal (empty means the top of the page).
const SETTINGS_SEARCH_INDEX: &[(&str, &str, SearchTarget, &str)] = &[
    (
        "MAME executable",
        "path binary program version directories",
        Section(SettingsSection::Mame),
        "",
    ),
    (
        "MAME folder",
        "path directory home saves mame.ini import new",
        Section(SettingsSection::Mame),
        "",
    ),
    (
        "ROM folders",
        "path roms directory directories collection",
        Section(SettingsSection::Mame),
        "",
    ),
    (
        "CHD folders",
        "path disk hard drive directories",
        Section(SettingsSection::Mame),
        "",
    ),
    (
        "Saves, controls and other MAME folders",
        "path cfg nvram input recordings state states diff comments software roms directories",
        Section(SettingsSection::Mame),
        "Other MAME folders",
    ),
    (
        "All MAME options",
        "advanced recording playback avi artwork vector bios ram plugins lua script midi network debugger import export",
        Section(SettingsSection::Defaults),
        "Edit defaults for all games",
    ),
    (
        "Notifications",
        "toast messages popups",
        Section(SettingsSection::Appearance),
        "Behavior",
    ),
    (
        "Install or download a MAME version",
        "automatic download archive version manager remove",
        Section(SettingsSection::Mame),
        "Other MAME versions",
    ),
    (
        "Startup cache",
        "fast start clear rebuild rescan",
        Section(SettingsSection::Mame),
        "Startup cache",
    ),
    (
        "Which MAME version fits your ROMs",
        "rom set check compatibility romset compare",
        RomMatch,
        "",
    ),
    (
        "Artwork, snapshots, marquees",
        "media images pictures previews posters titles flyers cabinets pcb icons download packs folders progettosnaps",
        Section(SettingsSection::Media),
        "Game pictures",
    ),
    (
        "catver.ini / category.ini",
        "categories genre genres download",
        Section(SettingsSection::Media),
        "Data files",
    ),
    (
        "history.xml",
        "history game information download",
        Section(SettingsSection::Media),
        "Data files",
    ),
    (
        "Cheat files folder",
        "cheats cheatpath xml cheat plugin download",
        Section(SettingsSection::Media),
        "Data files",
    ),
    (
        "hiscore.dat",
        "high scores hiscore download",
        Section(SettingsSection::Media),
        "Data files",
    ),
    (
        "mameinfo.dat, command.dat, gameinit.dat",
        "support dat info download",
        Section(SettingsSection::Media),
        "Data files",
    ),
    (
        "Game defaults for all games",
        "default properties global audio sound rotation arguments gamma brightness contrast scaling volume",
        Section(SettingsSection::Defaults),
        "",
    ),
    (
        "Video mode",
        "video opengl bgfx output window",
        Section(SettingsSection::Shaders),
        "Video output",
    ),
    (
        "BGFX shaders",
        "screen chain shader crt scanlines",
        Section(SettingsSection::Shaders),
        "",
    ),
    (
        "Performance and frameskip",
        "speed throttle sleep latency vsync",
        Section(SettingsSection::Performance),
        "",
    ),
    (
        "Keyboard and input settings",
        "controller keys buttons remap default controls joystick gamepad arcade stick mouse light gun lightgun touch keymap",
        Section(SettingsSection::Input),
        "",
    ),
    (
        "Check for updates",
        "update version newer github release oxmameui mame",
        Section(SettingsSection::Appearance),
        "Updates",
    ),
    (
        "Display options",
        "video window full screen fullscreen resolution proportions aspect scaling stretch rotation flip monitor",
        GameOptions(PropertiesTab::Display),
        "",
    ),
    (
        "Picture options",
        "video brightness contrast gamma sharpness bilinear filter overlay effect scanlines prescale",
        GameOptions(PropertiesTab::Picture),
        "",
    ),
    (
        "Speed and sync options",
        "video throttle frame skipping frameskip vertical sync vsync refresh latency delay",
        GameOptions(PropertiesTab::Screen),
        "",
    ),
    (
        "Sound options",
        "audio system volume sample rate latency delay samples mute",
        GameOptions(PropertiesTab::Sound),
        "",
    ),
    (
        "Launch options",
        "cheats rewind resume save state autosave skip arguments command line debugging",
        GameOptions(PropertiesTab::Miscellaneous),
        "",
    ),
    (
        "Renderer options",
        "video opengl glsl shaders bgfx vulkan effects",
        GameOptions(PropertiesTab::Advanced),
        "",
    ),
    (
        "System drivers",
        "video sdl audio driver x11 wayland",
        GameOptions(PropertiesTab::SDLDrivers),
        "",
    ),
    (
        "Software lists folder",
        "hash cartridge disk tape software",
        Section(SettingsSection::Media),
        "Software lists",
    ),
    (
        "Language",
        "language translation locale interface messages yaml",
        Section(SettingsSection::Appearance),
        "Language",
    ),
    (
        "Start page and animations",
        "home library first page motion transitions",
        Section(SettingsSection::Appearance),
        "Behavior",
    ),
    (
        "List of arcade mode",
        "arcade wheel logos left right center middle enlarge position cabinet",
        Section(SettingsSection::Arcade),
        "List of games",
    ),
    (
        "Picture of arcade mode",
        "arcade video background full screen fullscreen black bars crop",
        Section(SettingsSection::Arcade),
        "Picture",
    ),
    (
        "Texts of arcade mode",
        "arcade hide title name maker year genre counter facts keys help",
        Section(SettingsSection::Arcade),
        "Texts",
    ),
    (
        "Sounds of arcade mode",
        "arcade ambience background music audio volume",
        Section(SettingsSection::Arcade),
        "Sounds",
    ),
    (
        "Leaving arcade mode",
        "arcade exit quit close shut down power off computer menu attract",
        Section(SettingsSection::Arcade),
        "Behavior",
    ),
    (
        "Videos of the games",
        "video sound volume delay preview",
        Section(SettingsSection::Appearance),
        "Videos of the games",
    ),
    (
        "Interface size",
        "zoom scale text larger",
        Section(SettingsSection::Appearance),
        "Interface size",
    ),
    (
        "Theme dark light black colors",
        "palette theme accent main colour",
        Section(SettingsSection::Appearance),
        "Colors",
    ),
];

/// Lowercased title, keywords and group, built once instead of on every
/// repaint while the settings search box is active.
static SETTINGS_SEARCH_HAYSTACKS: LazyLock<Vec<String>> = LazyLock::new(|| {
    SETTINGS_SEARCH_INDEX
        .iter()
        .map(|(title, keywords, target, _)| {
            let group = target_label(*target);
            format!("{title} {keywords} {group}").to_lowercase()
        })
        .collect()
});

fn target_label(target: SearchTarget) -> &'static str {
    match target {
        Section(section) => section_label(section),
        RomMatch => tr!("Verification"),
        GameOptions(_) => tr!("Games"),
    }
}

fn section_label(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::Mame => tr!("MAME & ROMs"),
        SettingsSection::Media => tr!("Images & data"),
        SettingsSection::Defaults => tr!("Game defaults"),
        SettingsSection::Shaders => tr!("Video & shaders"),
        SettingsSection::Performance => tr!("Performance"),
        SettingsSection::Input => tr!("Controls"),
        SettingsSection::Appearance => tr!("Appearance"),
        SettingsSection::Arcade => tr!("Arcade mode"),
    }
}

fn jump_heading_id() -> egui::Id {
    egui::Id::new(JUMP_HEADING_KEY)
}

/// A section heading that a search result can scroll into view.
pub(super) fn settings_header(ui: &mut egui::Ui, label: &'static str) {
    let response = ui.scope(|ui| section_header(ui, label)).response;
    if ui.data(|data| data.get_temp::<&'static str>(jump_heading_id())) == Some(label) {
        response.scroll_to_me(Some(egui::Align::TOP));
        ui.data_mut(|data| data.remove::<&'static str>(jump_heading_id()));
    }
}

pub fn show(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    section: &mut SettingsSection,
    search: &mut String,
) -> SettingsAction {
    let mut action = SettingsAction::default();

    let compact = uses_compact_settings_layout(ui.available_width());
    if !compact {
        egui::SidePanel::left("settings_sections")
            .exact_width(RedesignTokens::SIDEBAR_WIDTH)
            .resizable(false)
            .frame(egui::Frame::new().fill(RedesignTokens::BG_PANEL()))
            .show_inside(ui, |ui| desktop_sidebar(ui, section, search));
    }
    let page = egui::Frame::new()
        .fill(RedesignTokens::BG_ROOT())
        .inner_margin(RedesignTokens::PAGE_PADDING);
    let page = egui::CentralPanel::default().frame(page);
    page.show_inside(ui, |ui| {
        if compact {
            search_input(ui, search);
            ui.add_space(8.0);
            compact_switcher(ui, section);
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(12.0);
        }
        if search.trim().is_empty() {
            section_viewport(ui, app, section, &mut action);
        } else {
            search_results(ui, search, section, &mut action);
        }
    });

    show_saved_toast(ui, &action);
    action
}

fn show_saved_toast(ui: &mut egui::Ui, action: &SettingsAction) {
    let now = ui.input(|input| input.time);
    let saved_id = egui::Id::new(SAVED_AT_KEY);
    if action.save_config {
        ui.ctx().data_mut(|data| data.insert_temp(saved_id, now));
    }
    let Some(saved_at) = ui.ctx().data(|data| data.get_temp::<f64>(saved_id)) else {
        return;
    };
    let elapsed = now - saved_at;
    if !(0.0..2.0).contains(&elapsed) {
        return;
    }
    egui::Area::new(egui::Id::new(SAVED_BADGE_ID))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, [-22.0, -18.0])
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(RedesignTokens::BG_RAISED())
                .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()))
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(tr!("Saved"))
                            .font(fonts::semibold(12.0))
                            .color(RedesignTokens::STATUS_OK()),
                    );
                });
        });
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(2.0 - elapsed));
}

fn search_input(ui: &mut egui::Ui, search: &mut String) {
    ui.scope(|ui| {
        ui.visuals_mut().extreme_bg_color = RedesignTokens::BG_SURFACE();
        ui.add(
            egui::TextEdit::singleline(search)
                .hint_text(
                    egui::RichText::new(tr!("Search settings…"))
                        .color(RedesignTokens::TEXT_MUTED()),
                )
                .margin(egui::Margin::symmetric(10, 7))
                .desired_width(ui.available_width()),
        );
    });
}

fn uses_compact_settings_layout(available_width: f32) -> bool {
    available_width < COMPACT_BREAKPOINT
}

fn search_results(
    ui: &mut egui::Ui,
    search: &mut String,
    section: &mut SettingsSection,
    action: &mut SettingsAction,
) {
    ui.label(
        egui::RichText::new(tr!("Settings search"))
            .font(fonts::bold(18.0))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(trf!("Results for “{}”", search.trim()))
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(12.0);

    let query = search.trim().to_lowercase();
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut hits = Vec::new();
    for (index, (title, _keywords, target, heading)) in SETTINGS_SEARCH_INDEX.iter().enumerate() {
        let group = target_label(*target);
        if tokens
            .iter()
            .all(|token| SETTINGS_SEARCH_HAYSTACKS[index].contains(token))
        {
            hits.push((*title, *target, group, *heading));
        }
    }

    let options: Vec<&OptionEntry> = ALL_OPTIONS
        .iter()
        .filter(|option| tokens.iter().all(|token| option.haystack.contains(token)))
        .collect();

    let any_hits = !hits.is_empty();
    if !any_hits && options.is_empty() {
        ui.label(
            egui::RichText::new(tr!(
                "No setting matches that search. Try “input”, “rom”, “video”, “cheat” or “cache”."
            ))
            .size(12.5)
            .color(RedesignTokens::TEXT_MUTED()),
        );
        return;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if any_hits {
                card(ui, |ui| {
                    for (title, target, group, heading) in hits {
                        let response = sidebar_row(ui, false, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(crate::i18n::t(title))
                                        .font(fonts::regular(13.0))
                                        .color(RedesignTokens::TEXT_PRIMARY()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(group)
                                                .size(11.0)
                                                .color(RedesignTokens::TEXT_MUTED()),
                                        );
                                    },
                                );
                            });
                        });
                        if response.clicked() {
                            match target {
                                Section(destination) => {
                                    *section = destination;
                                    if !heading.is_empty() {
                                        ui.data_mut(|data| {
                                            data.insert_temp(
                                                jump_heading_id(),
                                                crate::i18n::t(heading),
                                            );
                                        });
                                    }
                                }
                                RomMatch => action.open_rom_match = true,
                                GameOptions(tab) => action.open_default_properties = Some(tab),
                            }
                            search.clear();
                        }
                    }
                });
            }
            if options.is_empty() {
                return;
            }
            if any_hits {
                ui.add_space(16.0);
            }
            settings_header(ui, tr!("MAME options"));
            ui.add_space(8.0);
            card(ui, |ui| {
                for option in options {
                    let response = sidebar_row(ui, false, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&option.name)
                                    .monospace()
                                    .size(12.5)
                                    .color(RedesignTokens::TEXT_PRIMARY()),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&option.description)
                                        .size(11.5)
                                        .color(RedesignTokens::TEXT_MUTED()),
                                )
                                .truncate(),
                            );
                        });
                    });
                    if response.clicked() {
                        action.open_all_options = Some(option.name.clone());
                    }
                }
            });
        });
}

const SIDEBAR_ENTRIES: [(SettingsSection, &str); 6] = [
    (SettingsSection::Mame, "MAME & ROMs"),
    (SettingsSection::Media, "Images & data"),
    (SettingsSection::Defaults, "Games"),
    (SettingsSection::Input, "Controls"),
    (SettingsSection::Appearance, "Appearance"),
    (SettingsSection::Arcade, "Arcade mode"),
];

const GAME_TABS: [SettingsSection; 3] = [
    SettingsSection::Defaults,
    SettingsSection::Shaders,
    SettingsSection::Performance,
];

fn entry_matches(entry: SettingsSection, active: SettingsSection) -> bool {
    entry == active || (GAME_TABS.contains(&entry) && GAME_TABS.contains(&active))
}

fn desktop_sidebar(ui: &mut egui::Ui, section: &mut SettingsSection, search: &mut String) {
    let inner_width = (RedesignTokens::SIDEBAR_WIDTH - 16.0).max(0.0);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(
            egui::vec2(inner_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| search_input(ui, search),
        );
    });
    ui.add_space(8.0);
    ui.horizontal_top(|ui| {
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(
            egui::vec2(inner_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| sidebar_entries(ui, section),
        );
    });
}

fn sidebar_entries(ui: &mut egui::Ui, section: &mut SettingsSection) {
    for (entry, label) in SIDEBAR_ENTRIES {
        let selected = entry_matches(entry, *section);
        let label = crate::i18n::t(label);
        if sidebar_row(ui, selected, |ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(fonts::regular(12.5))
                    .color(if selected {
                        RedesignTokens::TEXT_BRIGHT()
                    } else {
                        RedesignTokens::TEXT_SECONDARY()
                    }),
            );
        })
        .clicked()
        {
            *section = entry;
        }
    }
}

fn compact_switcher(ui: &mut egui::Ui, section: &mut SettingsSection) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (entry, label) in SIDEBAR_ENTRIES {
            let selected = entry_matches(entry, *section);
            let label = crate::i18n::t(label);
            let mut button = egui::Button::new(
                egui::RichText::new(label)
                    .font(fonts::semibold(12.0))
                    .color(if selected {
                        RedesignTokens::TEXT_BRIGHT()
                    } else {
                        RedesignTokens::TEXT_SECONDARY()
                    }),
            )
            .selected(selected);
            if selected {
                button = button.stroke(egui::Stroke::new(1.0_f32, RedesignTokens::ACCENT()));
            }
            if ui.add(button).clicked() {
                *section = entry;
            }
        }
    });
}

fn page_width(section: SettingsSection) -> f32 {
    match section {
        SettingsSection::Performance => 640.0,
        _ => 760.0,
    }
}

fn section_viewport(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    section: &mut SettingsSection,
    action: &mut SettingsAction,
) {
    if GAME_TABS.contains(section) {
        ui.horizontal_wrapped(|ui| {
            for tab in GAME_TABS {
                tab_button(ui, section, tab, section_label(tab));
            }
        });
        ui.add_space(14.0);
    }
    let current = *section;
    let viewport_height = ui.available_height().max(0.0);
    egui::ScrollArea::vertical()
        .id_salt(section_label(current))
        .max_height(viewport_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Keep the content in a child so the page maximum width still applies.
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width().min(page_width(current)), 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| render_section(ui, app, current, action),
            );
            ui.add_space(RedesignTokens::PAGE_PADDING);
        });
}

fn render_section(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    section: SettingsSection,
    action: &mut SettingsAction,
) {
    match section {
        SettingsSection::Mame => page_mame(ui, app, action),
        SettingsSection::Media => page_media(ui, app, action),
        SettingsSection::Defaults => page_defaults(ui, app, action),
        SettingsSection::Shaders => page_shaders(ui, app, action),
        SettingsSection::Performance => page_performance(ui, app, action),
        SettingsSection::Input => page_input(ui, app, action),
        SettingsSection::Appearance => page_appearance(ui, app, action),
        SettingsSection::Arcade => super::settings_arcade::page(ui, app, action),
    }
}

pub(super) fn page_intro(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(fonts::bold(18.0))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(subtitle)
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
    );
}

pub(super) fn card(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
}

fn page_mame(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("MAME & ROMs"),
        tr!("Which MAME runs your games and where the ROMs are. Changes are saved immediately."),
    );
    ui.add_space(16.0);

    settings_header(ui, tr!("Program and folders"));
    ui.add_space(8.0);
    card(ui, |ui| {
        mame_executable_row(ui, app, action);
        ui.add_space(8.0);
        mame_home_row(ui, app, action);
        ui.add_space(8.0);
        path_list_row(
            ui,
            tr!("ROMs"),
            &mut app.config.rom_paths,
            Some(&mut app.config.rom_dirs),
            tr!("Select ROM Directory"),
            action,
            true,
        );
        ui.add_space(8.0);
        path_list_row(
            ui,
            tr!("CHDs"),
            &mut app.config.extra_rom_dirs,
            None,
            tr!("Select CHD Directory"),
            action,
            true,
        );
    });
    ui.add_space(16.0);

    settings_header(ui, tr!("Other MAME versions"));
    ui.add_space(8.0);
    card(ui, |ui| mame_version_installer(ui, app, action));
    ui.add_space(16.0);

    settings_header(ui, tr!("Startup cache"));
    ui.add_space(8.0);
    card(ui, |ui| startup_cache_card(ui, app, action));
    ui.add_space(16.0);

    settings_header(ui, tr!("Other MAME folders"));
    ui.add_space(8.0);
    card(ui, |ui| mame_folder_rows(ui, app, action));
}

/// The folder MAME runs in, where it finds `mame.ini` and keeps the saves.
fn mame_home_row(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    let current = app.config.home_path.clone();
    let mut changed = None;
    if path_row(
        ui,
        tr!("MAME folder"),
        &optional_path_text(&current, tr!("not set")),
        tr!("Browse..."),
    ) && let Some(folder) = pick_folder(tr!("Folder for MAME's files"), current.as_ref())
    {
        changed = Some(
            mame_home::change(&folder, &mut app.config)
                .map(|()| folder.display().to_string())
                .map_err(|error| format!("{}: {error}", folder.display())),
        );
    }
    let setup = current.as_deref().and_then(mame_home::setup_in);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(if setup.is_some() {
                tr!("Its mame.ini gave the places below. MAME still reads the other options from it. No file is ever moved.")
            } else {
                tr!("For saves, pictures and the rest. A new one gets all its folders. No file is ever moved.")
            })
            .size(11.5)
            .color(RedesignTokens::TEXT_FAINT()),
        );
    });
    if let Some(setup) = setup
        && secondary_button(ui, tr!("Read mame.ini again"))
            .on_hover_text(tr!("Replace the places here with those in mame.ini"))
            .clicked()
    {
        mame_home::adopt(&setup, &mut app.config);
        changed = Some(Ok(trf!("Read from {}", setup.settings.display())));
    }
    match changed {
        Some(Ok(detail)) => {
            app.log_activity(tr!("MAME folder"), detail, true);
            app.media_packs.invalidate_inventory();
            action.saved(true);
        }
        Some(Err(error)) => app.notifications.error_detailed(tr!("MAME folder"), error),
        None => {}
    }
}

/// Folders that MAME otherwise chooses by itself.
fn mame_folder_rows(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    ui.label(
        egui::RichText::new(tr!(
            "Where MAME keeps its own files. Leave them unset to let MAME decide."
        ))
        .size(12.0)
        .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(8.0);
    let config = &mut app.config;
    path_list_row(
        ui,
        tr!("Software ROMs"),
        &mut config.software_rom_paths,
        None,
        tr!("Select Software ROM Directory"),
        action,
        false,
    );
    for (label, path) in [
        (tr!("Software files"), &mut config.sw_path),
        (tr!("Controls (cfg)"), &mut config.cfg_path),
        (tr!("NVRAM"), &mut config.nvram_path),
        (tr!("Input recordings"), &mut config.input_path),
        (tr!("Save states"), &mut config.state_path),
        (tr!("Disk changes (diff)"), &mut config.diff_path),
        (tr!("Comments"), &mut config.comment_path),
    ] {
        ui.add_space(8.0);
        optional_folder_row(ui, label, path, label, action);
    }

    let folders = [
        &mut config.sw_path,
        &mut config.cfg_path,
        &mut config.nvram_path,
        &mut config.input_path,
        &mut config.state_path,
        &mut config.diff_path,
        &mut config.comment_path,
    ];
    let any_set =
        !config.software_rom_paths.is_empty() || folders.iter().any(|path| path.is_some());
    ui.add_space(10.0);
    let clear = ui
        .add_enabled_ui(any_set, |ui| secondary_button(ui, tr!("Let MAME decide")))
        .inner;
    if clear.clicked() {
        config.software_rom_paths.clear();
        folders.into_iter().for_each(|path| *path = None);
        action.saved(false);
    }
}

fn page_media(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Images & data"),
        tr!(
            "Pictures, genres, histories and cheats for your games. Start as many downloads as you like and keep using the app."
        ),
    );
    ui.add_space(16.0);

    settings_header(ui, tr!("Game pictures"));
    ui.add_space(8.0);
    card(ui, |ui| artwork_rows(ui, app, action));
    ui.add_space(16.0);

    settings_header(ui, tr!("Data files"));
    ui.add_space(8.0);
    card(ui, |ui| data_file_rows(ui, app, action));
    ui.add_space(16.0);

    settings_header(ui, tr!("Software lists"));
    ui.add_space(8.0);
    card(ui, |ui| {
        optional_folder_row(
            ui,
            tr!("List folder (hash)"),
            &mut app.config.hash_path,
            tr!("Folder with MAME's hash files"),
            action,
        );
        ui.label(
            egui::RichText::new(
                tr!("Cartridges, disks and tapes known to MAME. Without a folder here, the lists installed with MAME are used."),
            )
            .size(11.5)
            .color(RedesignTokens::TEXT_FAINT()),
        );
    });
}

fn artwork_rows(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    app.media_packs.request_inventory(&app.config);
    let missing: Vec<MediaPackKind> = MediaPackKind::AUTO
        .into_iter()
        .filter(|kind| {
            app.media_packs.availability(*kind) == Some(0)
                && !app
                    .media_packs
                    .state(*kind)
                    .is_some_and(DownloadState::is_active)
        })
        .collect();
    let mut requested = Vec::new();
    if download_missing_button(ui, missing.len()) {
        requested = missing;
    }

    for kind in MediaPackKind::ALL {
        ui.separator();
        let path = media_packs::current_location(kind, &app.config);
        let count = app.media_packs.availability(kind);
        let hint = if kind.is_auto() {
            format!("{} ({})", kind.note(), kind.approx_size())
        } else {
            kind.note().to_string()
        };
        let row = AssetRow {
            title: kind.label(),
            hint: &hint,
            path: Some(&path),
            status: match count {
                Some(0) => tr!("none yet").to_string(),
                Some(count) if kind == MediaPackKind::Videos => {
                    trf!("{} videos", format_count(count))
                }
                Some(count) => trf!("{} pictures", format_count(count)),
                None => tr!("counting…").to_string(),
            },
            present: count.map(|count| count > 0),
            state: app.media_packs.state(kind),
            can_download: kind.is_auto(),
            page: kind.public_page(),
        };
        match asset_row(ui, &row) {
            Some(AssetClick::Download) => requested.push(kind),
            Some(AssetClick::Browse) => {
                if let Some(folder) = pick_folder(&trf!("Folder for {}", kind.label()), Some(&path))
                {
                    *media_path(&mut app.config, kind) = Some(folder);
                    app.media_packs.invalidate_inventory();
                    action.saved(false);
                }
            }
            None => {}
        }
        if kind == MediaPackKind::Videos && count.unwrap_or(0) > 0 && !video_player::can_play() {
            ui.label(
                egui::RichText::new(tr!("Videos cannot be played: install ffmpeg or mpv."))
                    .size(12.0)
                    .color(RedesignTokens::STATUS_WARN()),
            );
        }
        if kind == MediaPackKind::Videos {
            recorded_videos(ui, app, action);
        }
    }
    app.media_packs.start(&app.config, requested);

    ui.separator();
    ui.add_space(4.0);
    optional_folder_row(
        ui,
        tr!("MAME artwork folder"),
        &mut app.config.artwork_path,
        tr!("Select Artwork Directory"),
        action,
    );
    ui.label(
        egui::RichText::new(
            tr!("Downloads are added to the pictures you already have. Snapshots and title screens need the 7z command to unpack."),
        )
        .size(11.0)
        .color(RedesignTokens::TEXT_FAINT()),
    );
}

/// What the user recorded in MAME, to be made small and used here.
fn recorded_videos(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    let faint = |text: &str| {
        egui::RichText::new(text)
            .size(11.5)
            .color(RedesignTokens::TEXT_FAINT())
    };
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(tr!("Videos recorded with MAME"))
            .font(fonts::semibold(12.5))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
    if app.game_videos.is_running() {
        super::activity::videos_body(ui, app);
        return;
    }
    if app.running_games == 0 {
        app.game_videos.look_for_recordings(&app.config, &app.games);
    }
    let has_ffmpeg = video_player::ffmpeg().is_some();
    let mut use_them = false;
    let mut look_again = false;
    match app.game_videos.recordings() {
        None => {
            ui.label(faint(tr!("Looking for recordings…")));
        }
        Some(found) if found.is_empty() => {
            ui.label(faint(tr!(
                "None found. In a game, press Left Ctrl + Left Shift + F12 to start a recording, and again to end it."
            )));
            look_again = ui.button(tr!("Look again")).clicked();
        }
        Some(found) => {
            egui::ScrollArea::vertical()
                .id_salt("recorded_videos")
                .max_height(180.0)
                .show(ui, |ui| {
                    for recording in found.iter_mut() {
                        let mut label = format!(
                            "{}, {}",
                            recording.title,
                            crate::mame::version_manager::format_bytes(recording.bytes)
                        );
                        if recording.has_video {
                            label = trf!("{} (replaces its video)", label);
                        }
                        ui.checkbox(&mut recording.is_chosen, label)
                            .on_hover_text(recording.file.display().to_string());
                    }
                });
            let chosen = found.iter().filter(|found| found.is_chosen).count();
            let preferences = &mut app.config.preferences;
            ui.horizontal(|ui| {
                ui.label(tr!("Seconds to keep"));
                action.save_config |= ui
                    .add(egui::DragValue::new(&mut preferences.video_seconds).range(5..=120))
                    .on_hover_text(tr!("From the start of the recording. Also the length of the videos made from demos"))
                    .changed();
            });
            action.save_config |= ui
                .checkbox(
                    &mut preferences.delete_recordings,
                    tr!("Delete the recordings after the conversion"),
                )
                .on_hover_text(tr!("Each one only after its new video was checked"))
                .changed();
            ui.horizontal(|ui| {
                use_them = ui
                    .add_enabled(
                        chosen > 0 && has_ffmpeg,
                        egui::Button::new(trf!("Compress and use ({})", chosen)),
                    )
                    .clicked();
                look_again = ui.button(tr!("Look again")).clicked();
            });
        }
    }
    if !has_ffmpeg {
        ui.label(
            egui::RichText::new(tr!(
                "ffmpeg is needed to make videos. Install it and try again."
            ))
            .size(12.0)
            .color(RedesignTokens::STATUS_WARN()),
        );
    }
    if use_them {
        app.game_videos.use_recordings(&app.config);
    } else if look_again {
        app.game_videos.forget_recordings();
    }
}

fn data_file_rows(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    let version = active_mame_version(app);
    if version.is_none() {
        ui.label(
            egui::RichText::new(tr!(
                "Choose a MAME program in MAME & ROMs first: these files must match its version."
            ))
            .size(12.0)
            .color(RedesignTokens::STATUS_WARN()),
        );
    }
    let missing: Vec<SupportFileKind> = SupportFileKind::ALL
        .into_iter()
        .filter(|kind| {
            !support_path(&mut app.config, *kind)
                .as_ref()
                .is_some_and(|path| path.exists())
                && !app
                    .support_files
                    .state(*kind)
                    .is_some_and(DownloadState::is_active)
        })
        .collect();
    let mut requested = Vec::new();
    ui.add_enabled_ui(version.is_some(), |ui| {
        if download_missing_button(ui, missing.len()) {
            requested = missing;
        }
    });

    for kind in SupportFileKind::ALL {
        ui.separator();
        let path = support_path(&mut app.config, kind).clone();
        let present = path.as_ref().map(|path| path.exists());
        let status = match present {
            Some(true) => "ready",
            Some(false) => tr!("file not found"),
            None => tr!("not set"),
        }
        .to_string();
        let row = AssetRow {
            title: kind.short_label(),
            hint: support_hint(kind),
            path: path.as_deref(),
            status,
            present,
            state: app.support_files.state(kind),
            can_download: version.is_some(),
            page: None,
        };
        match asset_row(ui, &row) {
            Some(AssetClick::Download) => requested.push(kind),
            Some(AssetClick::Browse) => {
                if let Some(picked) = pick_support_file(kind, path.as_ref()) {
                    *support_path(&mut app.config, kind) = Some(picked);
                    app.categories_outdated |= kind == SupportFileKind::CatVer;
                    action.saved(false);
                }
            }
            None => {}
        }
    }
    if let Some(version) = version
        && let Err(error) = app.support_files.start(&version, requested)
    {
        app.notifications
            .error_detailed(tr!("Support files"), error);
    }
}

fn download_missing_button(ui: &mut egui::Ui, missing: usize) -> bool {
    let label = match missing {
        0 => tr!("Download everything missing").to_string(),
        count => trf!("Download everything missing ({})", count),
    };
    let clicked = ui
        .add_enabled(missing > 0, egui::Button::new(label))
        .clicked();
    ui.add_space(4.0);
    clicked
}

pub(super) fn media_path(config: &mut AppConfig, kind: MediaPackKind) -> &mut Option<PathBuf> {
    match kind {
        MediaPackKind::Snap => &mut config.snap_path,
        MediaPackKind::Titles => &mut config.title_path,
        MediaPackKind::Icons => &mut config.icons_path,
        MediaPackKind::Flyers => &mut config.flyer_path,
        MediaPackKind::Cabinets => &mut config.cabinet_path,
        MediaPackKind::Marquees => &mut config.marquee_path,
        MediaPackKind::Wheels => &mut config.wheel_path,
        MediaPackKind::Videos => &mut config.video_path,
        MediaPackKind::Pcb => &mut config.pcb_path,
    }
}

pub(super) fn support_path(config: &mut AppConfig, kind: SupportFileKind) -> &mut Option<PathBuf> {
    match kind {
        SupportFileKind::CatVer => &mut config.catver_ini_path,
        SupportFileKind::History => &mut config.history_path,
        SupportFileKind::Cheats => &mut config.cheats_path,
        SupportFileKind::Hiscore => &mut config.hiscore_dat_path,
        SupportFileKind::GameInit => &mut config.gameinit_dat_path,
        SupportFileKind::Command => &mut config.command_dat_path,
        SupportFileKind::MameInfo => &mut config.mameinfo_dat_path,
    }
}

fn support_hint(kind: SupportFileKind) -> &'static str {
    match kind {
        SupportFileKind::CatVer => tr!("The genre of each game, for the library filter"),
        SupportFileKind::History => tr!("The story and trivia shown on a game's page"),
        SupportFileKind::Cheats => tr!("Cheats for MAME's own cheat menu"),
        SupportFileKind::Hiscore => tr!("High score notes shown on a game's page"),
        SupportFileKind::GameInit => tr!("How to start games that need a first-time setup"),
        SupportFileKind::Command => tr!("Special moves and button commands"),
        SupportFileKind::MameInfo => tr!("Technical notes about each game's emulation"),
    }
}

fn pick_support_file(kind: SupportFileKind, current: Option<&PathBuf>) -> Option<PathBuf> {
    match kind {
        SupportFileKind::Cheats => pick_folder(
            tr!("Select the folder with cheat.7z or cheat XML files"),
            current,
        ),
        SupportFileKind::CatVer => pick_file(
            tr!("Select catver.ini or category.ini"),
            current,
            &[(tr!("INI files"), &["ini"])],
        ),
        SupportFileKind::History => pick_file(
            tr!("Select history.xml"),
            current,
            &[(tr!("XML files"), &["xml"])],
        ),
        _ => pick_file(
            &trf!("Select {}", kind.label()),
            current,
            &[(tr!("DAT files"), &["dat"])],
        ),
    }
}

/// A downloadable or browsable app resource.
struct AssetRow<'a> {
    title: &'a str,
    hint: &'a str,
    path: Option<&'a Path>,
    status: String,
    /// `None` while unknown or not set.
    present: Option<bool>,
    state: Option<&'a DownloadState>,
    can_download: bool,
    page: Option<&'a str>,
}

enum AssetClick {
    Download,
    Browse,
}

fn asset_row(ui: &mut egui::Ui, row: &AssetRow<'_>) -> Option<AssetClick> {
    let mut click = None;
    let active = row.state.is_some_and(DownloadState::is_active);
    let color = match row.present {
        Some(true) => RedesignTokens::STATUS_OK(),
        Some(false) => RedesignTokens::STATUS_WARN(),
        None => RedesignTokens::TEXT_FAINT(),
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        status_dot(ui, color);
        ui.label(
            egui::RichText::new(row.title)
                .font(fonts::semibold(13.0))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        ui.label(
            egui::RichText::new(&row.status)
                .size(11.5)
                .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(tr!("Browse…"))
                .on_hover_text(tr!("Use a copy you already have"))
                .clicked()
            {
                click = Some(AssetClick::Browse);
            }
            if row.can_download {
                let label = match (row.state, row.present) {
                    (Some(DownloadState::Waiting), _) => tr!("Waiting"),
                    (Some(DownloadState::Running(_)), _) => tr!("Downloading"),
                    (Some(DownloadState::Failed(_)), _) => tr!("Try again"),
                    (_, Some(true)) => tr!("Update"),
                    _ => tr!("Download"),
                };
                if ui.add_enabled(!active, egui::Button::new(label)).clicked() {
                    click = Some(AssetClick::Download);
                }
            } else if let Some(page) = row.page
                && ui
                    .button(tr!("Open website"))
                    .on_hover_text(trf!("There is no automatic download. {}", page))
                    .clicked()
            {
                let _ = webbrowser::open(page);
            }
        });
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(row.hint)
                .size(11.5)
                .color(RedesignTokens::TEXT_MUTED()),
        )
        .wrap(),
    );
    if let Some(path) = row.path {
        ui.add(
            egui::Label::new(
                egui::RichText::new(path.display().to_string())
                    .monospace()
                    .size(10.5)
                    .color(RedesignTokens::TEXT_FAINT()),
            )
            .truncate(),
        );
    }
    if let Some(state) = row.state {
        download_status(ui, state, RedesignTokens::ACCENT());
    }
    ui.add_space(4.0);
    click
}

fn startup_cache_card(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    let info = crate::mame::session_cache::cache_info();
    match &info {
        Some((path, size)) => {
            ui.label(
                egui::RichText::new(trf!("Last scan cache: {}", format_bytes(*size)))
                    .font(fonts::semibold(12.5))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            ui.label(
                egui::RichText::new(path.display().to_string())
                    .monospace()
                    .size(10.5)
                    .color(RedesignTokens::TEXT_FAINT()),
            );
            ui.label(
                egui::RichText::new(if app.loaded_from_cache {
                    tr!("This session started from the cache. It is reused automatically while MAME, catver.ini and the ROM files are unchanged.")
                } else {
                    tr!("The next launch reuses this scan when MAME, catver.ini and the ROM files are unchanged.")
                })
                .size(11.5)
                .color(RedesignTokens::TEXT_MUTED()),
            );
        }
        None => {
            ui.label(
                egui::RichText::new(tr!("No startup cache has been saved yet."))
                    .font(fonts::semibold(12.5))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            ui.label(
                egui::RichText::new(
                    tr!("A completed scan is saved automatically and reused until MAME or the ROM files change."),
                )
                .size(11.5)
                .color(RedesignTokens::TEXT_MUTED()),
            );
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if secondary_button(ui, tr!("Rebuild now")).clicked() {
            action.save_config = true;
            action.rescan_needed = true;
            app.metadata_source = None;
            app.log_activity(tr!("Startup cache"), tr!("Full rescan requested"), true);
        }
        if ui
            .add_enabled(info.is_some(), egui::Button::new(tr!("Clear cache")))
            .on_hover_text(tr!(
                "Delete the saved scan; the next launch scans everything again"
            ))
            .clicked()
        {
            match crate::mame::session_cache::clear_cache() {
                Ok(_) => {
                    app.loaded_from_cache = false;
                    app.log_activity(tr!("Startup cache"), tr!("Saved scan cache removed"), true);
                }
                Err(error) => app
                    .notifications
                    .error_detailed(tr!("Startup cache"), format!("{error:#}")),
            }
        }
    });
}

fn mame_executable_row(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    let current = app.config.mame().map(|mame| PathBuf::from(&mame.path));
    let shown = optional_path_text(&current, tr!("not set"));
    if !path_row(ui, tr!("MAME executable"), &shown, tr!("Browse...")) {
        return;
    }
    let start = current.unwrap_or_else(|| Path::new(mame_finder::folder_to_browse()).join("mame"));
    let filters: &[(&str, &[&str])] = if cfg!(windows) {
        &[(tr!("Programs"), &["exe"])]
    } else {
        &[]
    };
    let Some(chosen) = pick_file(tr!("Select MAME Executable"), Some(&start), filters) else {
        return;
    };
    let program = mame_finder::program_at(&chosen.display().to_string());
    match mame_finder::mame_version(&program) {
        Ok(version) => {
            app.config.replace_mame(&program, &version);
            action.saved(true);
        }
        Err(error) => {
            let reason = trf!("{} is not a working MAME. {}", program, error);
            app.notifications
                .error_detailed(tr!("MAME executable"), reason);
        }
    }
}

/// The version of the chosen MAME, such as `0.289`.
pub(super) fn active_mame_version(app: &MameApp) -> Option<String> {
    let words = app.config.mame()?.version.split_whitespace();
    let is_version = |word: &&str| {
        let minor = word.split('.').nth(1);
        minor.is_some_and(|minor| minor.parse::<u32>().is_ok())
    };
    words
        .clone()
        .find(|word| word.starts_with("0."))
        .or(words.clone().next())
        .filter(is_version)
        .map(str::to_owned)
}

fn mame_version_installer(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    if !CAN_INSTALL_MAME {
        mame_install::show_all(ui);
        return;
    }
    app.mame_versions.request_versions_if_needed();
    ui.label(
        egui::RichText::new(tr!("Install another MAME version automatically"))
            .font(fonts::semibold(13.0))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
    ui.label(
        egui::RichText::new(
            trf!("Downloads the selected release from {} into OxMameUI's own data folder and uses it. Any other MAME on this computer is not changed.", MAME_SOURCE),
        )
        .size(11.5)
        .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(8.0);

    let busy = app.mame_versions.is_busy();
    if app.mame_versions.packages.is_empty() {
        match app.mame_versions.status.clone() {
            MameManagerStatus::LoadingVersions => {
                loading_versions_row(ui);
            }
            MameManagerStatus::Failed(error) => {
                ui.label(
                    egui::RichText::new(trf!("Could not load versions: {}", error))
                        .size(12.0)
                        .color(RedesignTokens::STATUS_MISSING()),
                );
                if secondary_button(ui, tr!("Retry")).clicked() {
                    app.mame_versions.request_versions();
                }
            }
            _ => {
                if secondary_button(ui, tr!("Load versions")).clicked() {
                    app.mame_versions.request_versions();
                }
            }
        }
        return;
    }

    let mut chosen = app
        .mame_versions
        .selected_version
        .clone()
        .or_else(|| {
            app.mame_versions
                .packages
                .first()
                .map(|package| package.version.clone())
        })
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(150.0, 30.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(tr!("MAME version"))
                        .size(13.0)
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
            },
        );
        egui::ComboBox::from_id_salt("mame_download_version")
            .selected_text(trf!("MAME {}", chosen))
            .width(180.0)
            .show_ui(ui, |ui| {
                for package in &app.mame_versions.packages {
                    let label = if app.mame_versions.is_version_installed(&package.version) {
                        trf!("MAME {}  (installed)", package.version)
                    } else {
                        trf!("MAME {}", package.version)
                    };
                    ui.selectable_value(&mut chosen, package.version.clone(), label);
                }
            });

        let installed = app.mame_versions.is_version_installed(&chosen);
        let button_label = if installed {
            tr!("Use this version")
        } else {
            tr!("Download & use")
        };
        let enabled = !busy && !chosen.is_empty();
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(button_label)
                    .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD)),
            )
            .clicked()
            && let Err(error) = app.mame_versions.start_download(&chosen)
        {
            app.mame_versions.status = MameManagerStatus::Failed(error);
        }
    });
    if !chosen.is_empty() {
        app.mame_versions.selected_version = Some(chosen.clone());
    }
    ui.add_space(6.0);

    match app.mame_versions.status.clone() {
        MameManagerStatus::LoadingVersions
        | MameManagerStatus::Downloading { .. }
        | MameManagerStatus::Extracting { .. } => {
            mame_download_progress(ui, &app.mame_versions.status);
        }
        MameManagerStatus::Installed { version, .. } => {
            ui.label(
                egui::RichText::new(trf!("MAME {} is installed in OxMameUI's data folder and selected. Change the ROM paths above if needed.", version))
                .size(12.0)
                .color(RedesignTokens::STATUS_OK()),
            );
        }
        MameManagerStatus::Failed(error) => {
            ui.label(
                egui::RichText::new(trf!("Download failed: {}", error))
                    .size(12.0)
                    .color(RedesignTokens::STATUS_MISSING()),
            );
        }
        MameManagerStatus::Idle => {
            if app.mame_versions.is_version_installed(&chosen) {
                ui.label(
                    egui::RichText::new(trf!(
                        "MAME {} is already downloaded. Choose “Use this version” to activate it.",
                        chosen
                    ))
                    .size(12.0)
                    .color(RedesignTokens::TEXT_MUTED()),
                );
            } else {
                ui.label(
                    egui::RichText::new(trf!(
                        "Versions from 0.258 onwards are available. {}",
                        MAME_SIZES
                    ))
                    .size(11.5)
                    .color(RedesignTokens::TEXT_FAINT()),
                );
            }
        }
    }

    app.mame_versions.ensure_installed_scanned();
    installed_mame_list(ui, app, action, busy);
}

/// What a running MAME download is doing; nothing when none runs.
pub(super) fn mame_download_progress(ui: &mut egui::Ui, status: &MameManagerStatus) {
    match status {
        MameManagerStatus::LoadingVersions => loading_versions_row(ui),
        MameManagerStatus::Downloading {
            version,
            downloaded,
            total,
        } => {
            let done = format_bytes(*downloaded);
            let (fraction, text) = match total {
                Some(total) if *total > 0 => (
                    *downloaded as f32 / *total as f32,
                    trf!(
                        "Downloading MAME {}: {} of {}",
                        version,
                        done,
                        format_bytes(*total)
                    ),
                ),
                _ => (0.0, trf!("Downloading MAME {}: {}", version, done)),
            };
            ui.add(
                egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                    .text(text)
                    .desired_width(ui.available_width().min(520.0)),
            );
        }
        MameManagerStatus::Extracting { version } => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new(trf!("Installing MAME {}…", version))
                        .size(12.0)
                        .color(RedesignTokens::TEXT_MUTED()),
                );
            });
        }
        _ => {}
    }
}

fn loading_versions_row(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(
            egui::RichText::new(tr!("Loading available MAME versions…"))
                .size(12.0)
                .color(RedesignTokens::TEXT_MUTED()),
        );
    });
}

fn installed_mame_list(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    action: &mut SettingsAction,
    busy: bool,
) {
    if app.mame_versions.installed.is_empty() {
        return;
    }
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(tr!("MAME versions downloaded by OxMameUI"))
            .font(fonts::semibold(12.0))
            .color(RedesignTokens::TEXT_SECONDARY()),
    );
    let active_path = app.config.mame().map(|mame| mame.path.clone());
    let mut use_item: Option<(String, PathBuf)> = None;
    let mut remove_item: Option<(String, PathBuf)> = None;
    for item in &app.mame_versions.installed {
        let active = active_path
            .as_deref()
            .is_some_and(|selected| Path::new(selected) == item.path);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(trf!(
                        "MAME {}  ·  {}",
                        item.version,
                        format_bytes(item.size_bytes)
                    ))
                    .font(fonts::regular(12.5))
                    .color(RedesignTokens::TEXT_PRIMARY()),
                );
                ui.label(
                    egui::RichText::new(item.path.display().to_string())
                        .monospace()
                        .size(10.5)
                        .color(RedesignTokens::TEXT_FAINT()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if active {
                    ui.label(
                        egui::RichText::new(tr!("Selected"))
                            .font(fonts::semibold(11.5))
                            .color(RedesignTokens::STATUS_OK()),
                    );
                } else {
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr!("Use")).small())
                        .on_hover_text(tr!("Select this MAME version and rescan the library"))
                        .clicked()
                    {
                        use_item = Some((item.version.clone(), item.path.clone()));
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr!("Remove")).small())
                        .on_hover_text(tr!("Delete this downloaded copy and free disk space"))
                        .clicked()
                    {
                        remove_item = Some((item.version.clone(), item.path.clone()));
                    }
                }
            });
        });
    }
    if let Some((version, path)) = use_item {
        app.config
            .use_downloaded_mame(&path.display().to_string(), &version);
        action.save_config = true;
        action.rescan_needed = true;
    }
    if let Some((version, path)) = remove_item {
        remove_downloaded_mame(app, &version, &path);
    }
}

fn remove_downloaded_mame(app: &mut MameApp, version: &str, path: &Path) {
    if let Err(error) = app.mame_versions.remove_installed(version) {
        app.notifications
            .error_detailed(tr!("Remove MAME version"), error);
        return;
    }
    app.config.forget_mame(&path.display().to_string());
    app.save_config();
}

/// A folder of which there can be several. Only the first is shown here;
/// `mirror` is a list that begins with the same folder.
fn path_list_row(
    ui: &mut egui::Ui,
    label: &str,
    paths: &mut Vec<PathBuf>,
    mirror: Option<&mut Vec<PathBuf>>,
    title: &str,
    action: &mut SettingsAction,
    rescan_needed: bool,
) {
    let mut first = paths.first().cloned();
    if !choose_folder(ui, label, &mut first, title) {
        return;
    }
    for list in std::iter::once(paths).chain(mirror) {
        list.splice(..list.len().min(1), first.clone());
    }
    action.saved(rescan_needed);
}

fn optional_folder_row(
    ui: &mut egui::Ui,
    label: &str,
    path: &mut Option<PathBuf>,
    title: &str,
    action: &mut SettingsAction,
) {
    if choose_folder(ui, label, path, title) {
        action.saved(false);
    }
}

/// A row with a folder and a button to choose another. Returns whether one was
/// chosen.
fn choose_folder(ui: &mut egui::Ui, label: &str, path: &mut Option<PathBuf>, title: &str) -> bool {
    let shown = optional_path_text(path, tr!("not set"));
    if !path_row(ui, label, &shown, tr!("Browse...")) {
        return false;
    }
    let chosen = pick_folder(title, path.as_ref());
    let is_chosen = chosen.is_some();
    *path = chosen.or(path.take());
    is_chosen
}

fn optional_path_text(path: &Option<PathBuf>, otherwise: &str) -> String {
    let path = path.as_ref().map(|path| path.display().to_string());
    path.unwrap_or_else(|| otherwise.to_owned())
}

/// A dialog that opens where `current` is.
fn dialog_at(title: &str, current: Option<&PathBuf>) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new().set_title(title);
    let folder = current.and_then(|path| path.ancestors().find(|folder| folder.is_dir()));
    match folder {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    }
}

fn pick_folder(title: &str, current: Option<&PathBuf>) -> Option<PathBuf> {
    dialog_at(title, current).pick_folder()
}

pub(super) fn pick_file(
    title: &str,
    current: Option<&PathBuf>,
    kinds: &[(&str, &[&str])],
) -> Option<PathBuf> {
    let all: &[(&str, &[&str])] = &[(tr!("All files"), &["*"])];
    let add = |dialog: rfd::FileDialog, (name, endings): &(&str, &[&str])| {
        dialog.add_filter(*name, endings)
    };
    let kinds = kinds.iter().chain(all);
    kinds.fold(dialog_at(title, current), add).pick_file()
}

/// A path with its name and a button. In a narrow window they stand below each
/// other. Returns whether the button was clicked.
pub(super) fn path_row(ui: &mut egui::Ui, label: &str, path: &str, button: &str) -> bool {
    const LABEL: f32 = 150.0;
    const BUTTON: f32 = 100.0;
    let width = ui.available_width();
    let (one_line, two_lines) = (width >= 560.0, width >= 340.0);
    let label = egui::RichText::new(label)
        .size(13.0)
        .color(RedesignTokens::TEXT_SECONDARY());
    if !one_line {
        ui.label(label.clone());
    }
    if !two_lines {
        path_field(ui, path, width);
        return secondary_button(ui, button).clicked();
    }
    let row = ui.horizontal(|ui| {
        if one_line {
            ui.set_min_height(32.0);
            ui.scope(|ui| {
                ui.set_width(LABEL);
                ui.label(label);
            });
        }
        path_field(ui, path, (ui.available_width() - BUTTON).max(120.0));
        secondary_button(ui, button).clicked()
    });
    row.inner
}

/// The path in a box, cut if it is too long, with a dot that shows whether it
/// is there.
fn path_field(ui: &mut egui::Ui, path: &str, width: f32) {
    const INSIDE: f32 = 12.0;
    let size = egui::vec2(width.max(0.0), 28.0);
    let (field, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let border = egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG());
    let (corners, fill) = (RedesignTokens::RADIUS_MD, RedesignTokens::BG_SURFACE());
    (ui.painter()).rect(field, corners, fill, border, egui::StrokeKind::Inside);

    // Not every text here is a path.
    let is_path = ![tr!("not set"), tr!("same as")]
        .iter()
        .any(|words| path.starts_with(words));
    let is_there = is_path && Path::new(path).exists();
    let (color, right) = if is_path {
        let dot = egui::pos2(field.right() - 15.0, field.center().y);
        let color = if is_there {
            RedesignTokens::STATUS_OK()
        } else {
            RedesignTokens::STATUS_MISSING()
        };
        ui.painter().circle_filled(dot, 4.0, color);
        (RedesignTokens::TEXT_SECONDARY(), 30.0)
    } else {
        (RedesignTokens::TEXT_MUTED(), INSIDE)
    };
    let text = one_line(ui, path, color, field.width() - INSIDE - right);
    let is_cut = text.elided;
    let at = field.left_center() + egui::vec2(INSIDE, -text.size().y / 2.0);
    ui.painter().galley(at, text, color);

    if is_path && !is_there {
        response.on_hover_text(trf!("Path not found: {}", path));
    } else if is_cut {
        response.on_hover_text(path);
    }
}

/// Text that ends in “…” where it would become wider than `width`.
fn one_line(
    ui: &egui::Ui,
    text: &str,
    color: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let text = egui::RichText::new(text)
        .monospace()
        .size(12.0)
        .color(color);
    let cut = Some(egui::TextWrapMode::Truncate);
    egui::WidgetText::from(text).into_galley(ui, cut, width.max(0.0), egui::TextStyle::Body)
}

fn color_swatch(ui: &mut egui::Ui, color: egui::Color32, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
    let lift = ui.ctx().animate_bool(response.id, response.hovered());
    ui.painter()
        .circle_filled(rect.center(), 13.0 + lift, color);
    if selected {
        ui.painter().circle_stroke(
            rect.center(),
            17.5,
            egui::Stroke::new(2.0_f32, RedesignTokens::TEXT_BRIGHT()),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn page_appearance(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Appearance"),
        tr!("Choose how large the interface is and its colors."),
    );
    ui.add_space(16.0);

    language_section(ui, app, action);
    ui.add_space(18.0);

    interface_size_section(ui, app, action);
    ui.add_space(18.0);

    ui.add_space(16.0);
    settings_header(ui, tr!("Colors"));
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal_wrapped(|ui| {
            for (light, black, title, hint) in [
                (false, false, tr!("Dark"), tr!("Easy on the eyes")),
                (
                    false,
                    true,
                    tr!("Black"),
                    tr!("Pure black, for OLED screens and dark rooms"),
                ),
                (true, false, tr!("Light"), tr!("For bright rooms")),
            ] {
                let preferences = &mut app.config.preferences;
                let selected = preferences.modern_light_theme == light
                    && (light || preferences.modern_black_theme == black);
                if ui
                    .radio(
                        selected,
                        egui::RichText::new(title)
                            .font(fonts::semibold(13.0))
                            .color(RedesignTokens::TEXT_BRIGHT()),
                    )
                    .on_hover_text(hint)
                    .clicked()
                    && !selected
                {
                    preferences.modern_light_theme = light;
                    preferences.modern_black_theme = black;
                    action.style_changed = true;
                    app.log_activity(tr!("Appearance"), trf!("Colors set to {}", title), true);
                }
                ui.add_space(14.0);
            }
        });
        ui.separator();
        ui.label(
            egui::RichText::new(tr!("Main color"))
                .font(fonts::semibold(13.0))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        ui.horizontal_wrapped(|ui| {
            for accent in &ACCENTS {
                let selected = app.config.preferences.modern_accent == accent.key;
                if color_swatch(ui, accent.color(), selected)
                    .on_hover_text(crate::i18n::t(accent.label))
                    .clicked()
                    && !selected
                {
                    app.config.preferences.modern_accent = accent.key.to_string();
                    action.style_changed = true;
                }
            }
        });
    });

    ui.add_space(18.0);
    settings_header(ui, tr!("Behavior"));
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr!("Start on"))
                    .font(fonts::regular(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            let preferences = &mut app.config.preferences;
            let start = (preferences.start_in_arcade, preferences.modern_start_home);
            for (arcade, home, label) in [
                (false, true, tr!("Home")),
                (false, false, tr!("Library")),
                (true, start.1, tr!("Arcade mode")),
            ] {
                let chosen = start.0 == arcade && (arcade || start.1 == home);
                if ui.radio(chosen, label).clicked() && !chosen {
                    preferences.start_in_arcade = arcade;
                    preferences.modern_start_home = home;
                    action.save_config = true;
                }
            }
        });
        ui.add_space(4.0);
        action.style_changed |= ui
            .checkbox(
                &mut app.config.preferences.modern_animations,
                tr!("Short animations"),
            )
            .on_hover_text(tr!("Fades and slides of about a sixth of a second"))
            .changed();
        action.save_config |= ui
            .checkbox(
                &mut app.config.preferences.enable_toast_notifications,
                tr!("Notifications"),
            )
            .on_hover_text(tr!("Short messages in a corner. Errors are always shown"))
            .changed();
    });

    ui.add_space(18.0);
    settings_header(ui, tr!("Videos of the games"));
    ui.add_space(8.0);
    card(ui, |ui| {
        let preferences = &mut app.config.preferences;
        for (setting, label) in [
            (
                &mut preferences.library_videos,
                tr!("Videos of the games in the library"),
            ),
            (
                &mut preferences.arcade_videos,
                tr!("Videos of the games in arcade mode"),
            ),
        ] {
            action.save_config |= ui
                .checkbox(setting, label)
                .on_hover_text(tr!("Choose their folder in Images & data"))
                .changed();
        }
        ui.add_space(4.0);
        action.save_config |= video_delay_row(ui, preferences);
        ui.add_space(4.0);
        action.save_config |= video_sound_row(ui, preferences);
    });

    ui.add_space(14.0);
    if secondary_button(ui, tr!("Reset appearance")).clicked() {
        app.config.preferences.ui_scale = 1.0;
        app.config.preferences.modern_light_theme = false;
        app.config.preferences.modern_black_theme = false;
        app.config.preferences.modern_accent = ACCENTS[0].key.to_string();
        app.config.preferences.modern_animations = true;
        app.config.preferences.modern_start_home = true;
        app.config.preferences.start_in_arcade = false;
        app.config.preferences.arcade_videos = true;
        app.config.preferences.library_videos = true;
        app.config.preferences.video_sound = false;
        app.config.preferences.video_volume = 60;
        app.config.preferences.video_delay = VideoDelay::Normal;
        app.config.preferences.enable_toast_notifications = true;
        action.style_changed = true;
        action.save_config = true;
        app.log_activity(tr!("Appearance"), tr!("Size and theme reset"), true);
    }

    if action.style_changed {
        action.save_config = true;
    }
    updates_section(ui, app);
}

/// A name and its choices beside it, or below it in a narrow window. Returns
/// whether another was chosen.
pub(super) fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    name: &str,
    chosen: &mut T,
    choices: &[T],
    label: impl Fn(T) -> &'static str,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        setting_name(ui, name);
        for &choice in choices {
            changed |= ui.radio_value(chosen, choice, label(choice)).changed();
        }
    });
    changed
}

fn setting_name(ui: &mut egui::Ui, name: &str) {
    ui.label(
        egui::RichText::new(name)
            .font(fonts::regular(13.0))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
}

/// A slider in percent. Returns whether it came to rest on another value.
pub(super) fn percent_row(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    enabled: bool,
) -> bool {
    let slider = ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            setting_name(ui, name);
            ui.add(egui::Slider::new(value, range).step_by(5.0).suffix(" %"))
        })
        .inner
    });
    let slider = slider.inner;
    slider.drag_stopped() || (slider.changed() && !slider.dragged())
}

pub(super) fn video_delay_row(ui: &mut egui::Ui, preferences: &mut Preferences) -> bool {
    choice_row(
        ui,
        tr!("Wait before a video"),
        &mut preferences.video_delay,
        VideoDelay::ALL,
        VideoDelay::label,
    )
}

/// The sound of videos, in the library and in arcade mode alike.
pub(super) fn video_sound_row(ui: &mut egui::Ui, preferences: &mut Preferences) -> bool {
    let mut changed = ui
        .checkbox(&mut preferences.video_sound, tr!("Sound of the videos"))
        .on_hover_text(tr!("In the library and in arcade mode"))
        .changed();
    let enabled = preferences.video_sound;
    let volume = &mut preferences.video_volume;
    changed |= percent_row(ui, tr!("Volume of the videos"), volume, 0..=100, enabled);
    changed
}

fn updates_section(ui: &mut egui::Ui, app: &mut MameApp) {
    settings_header(ui, tr!("Updates"));
    ui.add_space(4.0);
    card(ui, |ui| {
        let current_ui = env!("OXMAMEUI_VERSION");
        ui.label(
            egui::RichText::new(trf!("OxMameUI version {}", current_ui))
                .font(fonts::regular(13.0))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        let current_mame = app
            .config
            .mame()
            .map(|mame| mame.version.trim().to_owned())
            .filter(|version| !version.is_empty());
        if let Some(version) = &current_mame {
            ui.label(
                egui::RichText::new(trf!("MAME version {}", version))
                    .font(fonts::regular(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
        }
        ui.add_space(6.0);
        let status = app.updates.status.clone();
        let mut open_url = None;
        match status {
            crate::update_check::UpdateStatus::Idle => {}
            crate::update_check::UpdateStatus::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr!("Checking for updates…"));
                });
            }
            crate::update_check::UpdateStatus::Failed(reason) => {
                ui.label(
                    egui::RichText::new(trf!("Could not check for updates: {}", reason))
                        .size(12.0)
                        .color(RedesignTokens::STATUS_WARN()),
                );
            }
            crate::update_check::UpdateStatus::Done(found) => {
                if let Some(latest) = &found.ui_latest {
                    if crate::update_check::is_newer(latest, current_ui) {
                        ui.label(
                            egui::RichText::new(trf!(
                                "OxMameUI {} is available (you have {})",
                                latest,
                                current_ui
                            ))
                            .font(fonts::semibold(12.5))
                            .color(RedesignTokens::ACCENT()),
                        );
                        if found.ui_url.is_some() {
                            open_url = found.ui_url.clone();
                        }
                    } else {
                        ui.label(tr!("OxMameUI is up to date"));
                    }
                }
                if let Some(latest) = &found.mame_latest {
                    let newer = current_mame
                        .as_deref()
                        .is_some_and(|current| crate::update_check::is_newer(latest, current));
                    if newer {
                        ui.label(
                            egui::RichText::new(trf!("MAME {} is available", latest))
                                .font(fonts::semibold(12.5))
                                .color(RedesignTokens::ACCENT()),
                        );
                    } else if current_mame.is_some() {
                        ui.label(tr!("MAME is up to date"));
                    }
                }
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let clicked = ui
                .add_enabled_ui(!app.updates.is_busy(), |ui| {
                    secondary_button(ui, tr!("Check for updates"))
                })
                .inner
                .clicked();
            if clicked {
                app.updates.start();
            }
            if let Some(url) = open_url
                && secondary_button(ui, tr!("Open the download page")).clicked()
            {
                let _ = webbrowser::open(&url);
            }
        });
    });
}

fn language_section(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    settings_header(ui, tr!("Language"));
    ui.add_space(4.0);
    card(ui, |ui| {
        let current = app.config.preferences.language.clone();
        let languages = crate::i18n::languages();
        let current_name = languages
            .iter()
            .find(|(code, _)| *code == current)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| current.clone());
        let mut chosen = current.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr!("Interface and messages"))
                    .font(fonts::regular(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            egui::ComboBox::from_id_salt("settings_language")
                .selected_text(current_name)
                .show_ui(ui, |ui| {
                    for (code, name) in &languages {
                        ui.selectable_value(&mut chosen, code.clone(), name.as_str());
                    }
                });
        });
        if chosen != current && !chosen.is_empty() {
            let applied = crate::i18n::set_language(&chosen);
            app.config.preferences.language = applied.clone();
            action.save_config = true;
            action.style_changed = true;
            let language_name = languages
                .iter()
                .find(|(code, _)| *code == applied)
                .map(|(_, name)| name.clone())
                .unwrap_or(applied);
            app.log_activity(
                tr!("Language"),
                crate::trf!("Language set to {}", language_name),
                true,
            );
        }
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!(
                "Texts come from YAML files. Add another language by putting its YAML file in the locales folder."
            ))
            .size(11.5)
            .color(RedesignTokens::TEXT_FAINT()),
        );
    });
}

fn interface_size_section(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    settings_header(ui, tr!("Interface size"));
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(tr!(
            "Makes all text, lists and pictures larger. Ctrl + and Ctrl − change it \
             from anywhere, and Ctrl 0 returns to normal."
        ))
        .size(12.0)
        .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(8.0);

    let scale = &mut app.config.preferences.ui_scale;
    let is_now = |preset: f32| (*scale - preset).abs() < 0.005;
    let now = UI_SCALE_PRESETS
        .iter()
        .position(|(_, preset)| is_now(*preset));
    let mut wanted = now;
    ui.horizontal_wrapped(|ui| {
        for (index, (name, preset)) in UI_SCALE_PRESETS.iter().enumerate() {
            let label = format!("{}  {:.0}%", crate::i18n::t(name), preset * 100.0);
            ui.selectable_value(&mut wanted, Some(index), label);
        }
    });
    if now.is_none() {
        // The keys can set any size.
        ui.add_space(4.0);
        let size = format!("{}: {:.0}%", tr!("Current size"), *scale * 100.0);
        let size = egui::RichText::new(size).size(12.0);
        ui.label(size.color(RedesignTokens::TEXT_MUTED()));
    }
    if let Some(index) = wanted.filter(|_| wanted != now) {
        *scale = UI_SCALE_PRESETS[index].1;
        action.save_config = true;
    }
}

fn page_defaults(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Game defaults"),
        tr!(
            "Settings applied to every game unless that game has its own options. Choose a category to edit the defaults."
        ),
    );
    ui.add_space(8.0);
    if secondary_button(ui, tr!("Reset all game defaults")).clicked() {
        app.config.default_game_properties = crate::models::GameProperties::default();
        action.save_config = true;
        app.log_activity(
            tr!("Game defaults"),
            tr!("All default game options reset"),
            true,
        );
    }
    ui.add_space(12.0);

    settings_header(ui, tr!("Edit defaults for all games"));
    ui.add_space(8.0);
    card(ui, |ui| {
        let categories = [
            (
                tr!("Display"),
                tr!(
                    "Window or full screen, resolution, proportions, scaling, rotation and monitors."
                ),
                PropertiesTab::Display,
            ),
            (
                tr!("Picture"),
                tr!("Brightness, contrast, gamma, sharpness and overlay effects."),
                PropertiesTab::Picture,
            ),
            (
                tr!("Speed & sync"),
                tr!("Game speed, frame skipping, vertical sync and input delay."),
                PropertiesTab::Screen,
            ),
            (
                tr!("Sound"),
                tr!("Sound system, volume, sample rate and delay."),
                PropertiesTab::Sound,
            ),
            (
                tr!("Launch"),
                tr!("Cheats, rewind, resume, extra MAME arguments and debugging."),
                PropertiesTab::Miscellaneous,
            ),
            (
                tr!("Renderer"),
                tr!("OpenGL and GLSL shaders, BGFX screen effects."),
                PropertiesTab::Advanced,
            ),
            (
                tr!("System drivers"),
                tr!("SDL video, rendering and audio drivers."),
                PropertiesTab::SDLDrivers,
            ),
        ];
        for (index, (name, hint, tab)) in categories.into_iter().enumerate() {
            if index > 0 {
                ui.add_space(8.0);
            }
            if default_category_row(ui, name, hint).clicked() {
                action.open_default_properties = Some(tab);
            }
        }
        ui.add_space(8.0);
        let all = default_category_row(
            ui,
            tr!("All MAME options"),
            tr!(
                "Every other option: recording, artwork, vector screens, input devices, plugins, scripts, network and more."
            ),
        );
        if all.clicked() {
            action.open_all_options = Some(String::new());
        }
    });
    ui.add_space(16.0);

    settings_header(ui, tr!("Current defaults"));
    ui.add_space(8.0);
    card(ui, |ui| current_defaults_summary(ui, app));

    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(
            tr!("Per-game overrides: right-click any game in the Library, or open a game and choose Game options. Game-specific settings always win over these defaults."),
        )
        .size(11.5)
        .color(RedesignTokens::TEXT_FAINT()),
    );
}

fn current_defaults_summary(ui: &mut egui::Ui, app: &MameApp) {
    let defaults = &app.config.default_game_properties;
    let window_mode = if defaults.display.run_in_window {
        tr!("windowed")
    } else {
        tr!("fullscreen")
    };
    default_summary_row(
        ui,
        tr!("Video"),
        &trf!(
            "{} · {} · aspect {}:{} · gamma {}",
            defaults.display.video_mode.label(),
            window_mode,
            defaults.miscellaneous.aspect_ratio.0,
            defaults.miscellaneous.aspect_ratio.1,
            format!("{:.2}", defaults.display.gamma_correction)
        ),
    );
    default_summary_row(
        ui,
        tr!("Audio"),
        &trf!(
            "{} · {} Hz · volume {} dB",
            defaults.sound.sound_mode.label(),
            defaults.sound.sample_rate,
            defaults.sound.volume_attenuation
        ),
    );
    let frameskip = if defaults.screen.auto_frameskip {
        tr!("auto frameskip").to_string()
    } else {
        trf!("frameskip {}", defaults.screen.frameskip_value)
    };
    default_summary_row(
        ui,
        tr!("Performance"),
        &trf!(
            "{}x speed · {} · low latency {}",
            format!("{:.2}", defaults.screen.emulation_speed),
            frameskip,
            if defaults.screen.low_latency {
                tr!("on")
            } else {
                tr!("off")
            }
        ),
    );
    let args = defaults.miscellaneous.custom_args.trim();
    default_summary_row(
        ui,
        tr!("Extra arguments"),
        if args.is_empty() { tr!("none") } else { args },
    );
    default_summary_row(
        ui,
        tr!("Input map"),
        defaults
            .osd_options
            .controller_map_file
            .as_deref()
            .unwrap_or(tr!("MAME default")),
    );
}

fn default_category_row(ui: &mut egui::Ui, name: &str, hint: &str) -> egui::Response {
    control_row(ui, name, hint, 430.0, |ui| {
        secondary_button(ui, tr!("Edit…"))
    })
}

/// A setting with what it does and, at the right, something to change it. In
/// a window narrower than `least` that stands below.
fn control_row<R>(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    least: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let words = |ui: &mut egui::Ui| {
        let name = egui::RichText::new(name).font(fonts::semibold(13.0));
        ui.label(name.color(RedesignTokens::TEXT_PRIMARY()));
        let hint = egui::RichText::new(hint).size(12.0);
        ui.label(hint.color(RedesignTokens::TEXT_MUTED()));
    };
    if ui.available_width() < least {
        words(ui);
        return control(ui);
    }
    let row = ui.horizontal(|ui| {
        let width = (ui.available_width() - 96.0).max(140.0);
        ui.vertical(|ui| {
            ui.set_width(width);
            words(ui);
        });
        let from_right = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(from_right, control).inner
    });
    row.inner
}

fn default_summary_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(100.0, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(label)
                        .size(12.0)
                        .color(RedesignTokens::TEXT_MUTED()),
                );
            },
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(value)
                    .font(fonts::regular(12.5))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            )
            .wrap(),
        );
    });
    ui.add_space(6.0);
}

fn page_input(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Controls"),
        tr!(
            "Keys, keyboards, mice, joysticks and light guns for every game, unless that game has its own options."
        ),
    );
    ui.add_space(16.0);

    let defaults = &mut app.config.default_game_properties;
    let before = defaults.clone();
    controls_tab(
        ui,
        &mut defaults.osd_options,
        &mut defaults.sdl_options,
        &mut defaults.miscellaneous,
    );
    if secondary_button(ui, tr!("Go back to MAME's own keys")).clicked() {
        defaults.osd_options.keyboard_bindings = default_keyboard_bindings();
        defaults.osd_options.use_keyboard_bindings = false;
    }
    if *defaults != before {
        action.save_config = true;
    }
    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(
            tr!("Per-game overrides: right-click a game in the Library and choose Controls. OxMameUI stores the keys as a managed controller file and passes it only while “Use OxMameUI keyboard defaults” is enabled."),
        )
        .size(11.5)
        .color(RedesignTokens::TEXT_FAINT()),
    );
    ui.add_space(16.0);
    let gamepad_before = app.config.preferences.gamepad.clone();
    card(ui, |ui| {
        ui.label(
            egui::RichText::new(tr!("Gamepad"))
                .font(fonts::semibold(14.0))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        ui.label(
            egui::RichText::new(tr!(
                "What each button of a gamepad or arcade stick does in the interface."
            ))
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.add_space(10.0);
        for (name, action) in app.config.preferences.gamepad.rows() {
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t(name))
                        .font(fonts::regular(12.5))
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt(("gamepad_action", name))
                        .width(190.0)
                        .selected_text(action.label())
                        .show_ui(ui, |ui| {
                            for option in crate::models::GamepadAction::ALL {
                                ui.selectable_value(action, *option, option.label());
                            }
                        });
                });
            });
        }
        ui.add_space(8.0);
        if secondary_button(ui, tr!("Reset gamepad controls")).clicked() {
            app.config.preferences.gamepad = crate::models::GamepadSettings::default();
        }
    });
    if app.config.preferences.gamepad != gamepad_before {
        action.save_config = true;
    }
}

fn page_performance(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Performance"),
        tr!("Passed to MAME as command-line options at launch."),
    );
    ui.add_space(8.0);
    let reset = secondary_button(ui, tr!("Reset performance defaults")).clicked();
    let performance = &mut app.config.preferences.performance;
    let screen = &mut app.config.default_game_properties.screen;
    let before = (performance.clone(), screen.clone());
    if reset {
        *performance = Default::default();
        let first = ScreenProperties::default();
        *screen = ScreenProperties {
            auto_frameskip: first.auto_frameskip,
            frameskip_value: first.frameskip_value,
            emulation_speed: first.emulation_speed,
            sleep_when_idle: first.sleep_when_idle,
            low_latency: first.low_latency,
            ..screen.clone()
        };
    }
    ui.add_space(12.0);

    settings_header(ui, tr!("Emulation (passed to MAME)"));
    ui.add_space(2.0);
    on_off_row(
        ui,
        tr!("Automatic MAME performance"),
        tr!("Enable MAME autoframeskip (up to 3) and OpenGL when video is Automatic"),
        &mut performance.auto_mame_performance,
    );
    on_off_row(
        ui,
        tr!("Auto frameskip"),
        tr!("Skip frames automatically to keep full speed"),
        &mut screen.auto_frameskip,
    );
    let frames = egui::DragValue::new(&mut screen.frameskip_value).range(0..=10);
    number_row(
        ui,
        tr!("Frameskip value"),
        tr!("Manual frameskip when auto is off (0-10)"),
        frames,
    );
    let speed = egui::DragValue::new(&mut screen.emulation_speed)
        .range(0.10..=2.00)
        .speed(0.05)
        .suffix("x");
    number_row(
        ui,
        tr!("Emulation speed"),
        tr!("Global speed multiplier (0.10x - 2.00x)"),
        speed,
    );
    on_off_row(
        ui,
        tr!("Sleep when idle"),
        tr!("Yield CPU time when emulation is ahead"),
        &mut screen.sleep_when_idle,
    );
    on_off_row(
        ui,
        tr!("Low latency"),
        tr!("Reduce input lag, may cost performance"),
        &mut screen.low_latency,
    );

    ui.add_space(10.0);
    settings_header(ui, tr!("Library"));
    ui.add_space(2.0);
    on_off_row(
        ui,
        tr!("Icons in the list"),
        tr!("Read the small icons of the games that are on screen"),
        &mut performance.enable_lazy_icons,
    );

    if (&before.0, &before.1) != (&*performance, &*screen) {
        action.save_config = true;
    }
    if reset {
        app.log_activity(
            tr!("Performance"),
            tr!("Performance defaults restored"),
            true,
        );
    }
}

fn on_off_row(ui: &mut egui::Ui, name: &str, hint: &str, value: &mut bool) {
    let label = if *value { tr!("On") } else { tr!("Off") };
    control_row(ui, name, hint, 360.0, |ui| ui.checkbox(value, label));
    ui.separator();
}

fn number_row(ui: &mut egui::Ui, name: &str, hint: &str, value: egui::DragValue<'_>) {
    control_row(ui, name, hint, 360.0, |ui| ui.add(value));
    ui.separator();
}

fn page_shaders(ui: &mut egui::Ui, app: &mut MameApp, action: &mut SettingsAction) {
    page_intro(
        ui,
        tr!("Video & shaders"),
        tr!("Default video output and BGFX screen chain passed to MAME when a game starts."),
    );
    ui.add_space(16.0);

    let old_mode = app.config.default_game_properties.display.video_mode;
    let old_chain = app
        .config
        .default_game_properties
        .advanced
        .bgfx_settings
        .screen_chains
        .clone();
    let mut chosen_mode = old_mode;
    settings_header(ui, tr!("Video output"));
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(150.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        egui::RichText::new(tr!("Video mode"))
                            .size(13.0)
                            .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                },
            );
            egui::ComboBox::from_id_salt("redesign_video_mode")
                .selected_text(chosen_mode.label())
                .width(170.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen_mode, VideoMode::Auto, tr!("Auto"));
                    ui.selectable_value(&mut chosen_mode, VideoMode::OpenGL, tr!("OpenGL"));
                    #[cfg(target_os = "windows")]
                    {
                        ui.selectable_value(&mut chosen_mode, VideoMode::Direct3D, tr!("Direct3D"));
                    }
                    ui.selectable_value(&mut chosen_mode, VideoMode::BGFX, tr!("Bgfx"));
                    ui.selectable_value(&mut chosen_mode, VideoMode::Software, tr!("Software"));
                });
        });
        ui.label(
            egui::RichText::new(tr!("Auto lets MAME choose the best available output."))
                .size(11.5)
                .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.add_space(14.0);

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(150.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        egui::RichText::new(tr!("BGFX screen chain"))
                            .size(13.0)
                            .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                },
            );
            ui.add(
                egui::TextEdit::singleline(
                    &mut app
                        .config
                        .default_game_properties
                        .advanced
                        .bgfx_settings
                        .screen_chains,
                )
                .desired_width(240.0)
                .hint_text(tr!("default")),
            );
        });
        ui.label(
            egui::RichText::new(
                tr!("Name of a chain installed by your MAME build, or \"default\" for MAME's own choice."),
            )
            .size(11.5)
            .color(RedesignTokens::TEXT_MUTED()),
        );
        let chain = app
            .config
            .default_game_properties
            .advanced
            .bgfx_settings
            .screen_chains
            .clone();
        if chosen_mode != VideoMode::BGFX && custom_bgfx_chain(&chain).is_some() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(tr!(
                    "This chain is saved but stays inactive until the video mode is set to BGFX."
                ))
                .size(12.0)
                .color(RedesignTokens::STATUS_WARN()),
            );
        }
    });

    if chosen_mode != old_mode {
        app.config.default_game_properties.display.video_mode = chosen_mode;
        action.save_config = true;
    }
    let screen_chain = app
        .config
        .default_game_properties
        .advanced
        .bgfx_settings
        .screen_chains
        .clone();
    if screen_chain != old_chain {
        action.save_config = true;
    }

    ui.add_space(12.0);
    let can_reset = has_shader_override(
        app.config.default_game_properties.display.video_mode,
        &screen_chain,
    );
    let reset_clicked = ui
        .add_enabled_ui(can_reset, |ui| {
            secondary_button(ui, tr!("Reset video & BGFX overrides"))
        })
        .inner
        .clicked();
    if reset_clicked {
        app.config.default_game_properties.display.video_mode = VideoMode::Auto;
        app.config
            .default_game_properties
            .advanced
            .bgfx_settings
            .screen_chains = "default".to_string();
        action.save_config = true;
    }

    ui.add_space(16.0);
    settings_header(ui, tr!("Good to know"));
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.label(
            egui::RichText::new(
                tr!("OxMameUI passes these settings to MAME; MAME itself applies them when the game starts."),
            )
            .size(12.0)
            .color(RedesignTokens::TEXT_SECONDARY()),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(tr!(
                "Use only screen chains installed by your MAME package."
            ))
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                tr!("Per-game video overrides are available from the Game options button on a game's page."),
            )
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
        );
    });
}

fn custom_bgfx_chain(screen_chain: &str) -> Option<&str> {
    let chain = screen_chain.trim();
    (!chain.is_empty() && !chain.eq_ignore_ascii_case("default")).then_some(chain)
}

fn has_shader_override(video_mode: VideoMode, screen_chain: &str) -> bool {
    matches!(video_mode, VideoMode::BGFX) || custom_bgfx_chain(screen_chain).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS_SOURCE: &str = include_str!("settings.rs");
    const ARCADE_SOURCE: &str = include_str!("settings_arcade.rs");

    fn heading_exists(heading: &str) -> bool {
        heading.is_empty()
            || SETTINGS_SOURCE.contains(&format!("settings_header(ui, \"{heading}\")"))
            || SETTINGS_SOURCE.contains(&format!("settings_header(ui, tr!(\"{heading}\"))"))
            || ARCADE_SOURCE.contains(&format!("group(ui, tr!(\"{heading}\")"))
    }

    #[test]
    fn every_search_result_leads_to_a_real_heading() {
        for (title, _, _, heading) in SETTINGS_SEARCH_INDEX {
            assert!(
                heading_exists(heading),
                "{title} points to the missing heading {heading}"
            );
        }
    }

    #[test]
    fn a_plain_word_finds_several_settings() {
        for word in ["video", "sound", "rotation", "vsync"] {
            let hits = SETTINGS_SEARCH_HAYSTACKS
                .iter()
                .filter(|text| text.contains(word))
                .count();
            let options = ALL_OPTIONS
                .iter()
                .filter(|option| option.haystack.contains(word))
                .count();
            assert!(hits + options >= 2, "{word}: {hits} + {options}");
        }
    }

    #[test]
    fn search_haystacks_match_the_index_entries() {
        assert_eq!(SETTINGS_SEARCH_HAYSTACKS.len(), SETTINGS_SEARCH_INDEX.len());
        for (index, (title, _, _, _)) in SETTINGS_SEARCH_INDEX.iter().enumerate() {
            assert!(
                SETTINGS_SEARCH_HAYSTACKS[index].contains(&title.to_lowercase()),
                "missing haystack for {title}"
            );
        }
    }

    #[test]
    fn compact_settings_layout_uses_expected_breakpoint() {
        let cases = [(679.9, true), (680.0, false), (1200.0, false)];

        for (width, expected) in cases {
            assert_eq!(
                uses_compact_settings_layout(width),
                expected,
                "width {width}"
            );
        }
    }

    #[test]
    fn custom_bgfx_chain_ignores_empty_and_default_values() {
        let cases = [
            ("", None),
            ("   ", None),
            ("default", None),
            (" DEFAULT ", None),
            (" crt-geom ", Some("crt-geom")),
        ];

        for (input, expected) in cases {
            assert_eq!(custom_bgfx_chain(input), expected, "input {input:?}");
        }
    }

    #[test]
    fn shader_reset_is_available_for_each_kind_of_override() {
        let cases = [
            (VideoMode::Auto, "default", false),
            (VideoMode::BGFX, "default", true),
            (VideoMode::Auto, "crt-geom", true),
        ];

        for (index, (mode, chain, expected)) in cases.into_iter().enumerate() {
            assert_eq!(has_shader_override(mode, chain), expected, "case {index}");
        }
    }

    #[test]
    fn a_long_path_is_cut_to_its_field() {
        let ctx = egui::Context::default();
        let path = "/home/someone/games/arcade/a folder with a long name/artwork";
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (width, is_cut) in [(80.0, true), (900.0, false)] {
                    let line = one_line(ui, path, egui::Color32::WHITE, width);
                    assert_eq!(line.elided, is_cut);
                    assert!(line.size().x <= width + 1.0);
                    assert_eq!(line.rows.len(), 1);
                }
            });
        });
    }
}
