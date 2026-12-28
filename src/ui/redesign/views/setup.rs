//! First-run guided setup shown in the modern shell: MAME, its folder, extra
//! files and ROMs, one step at a time.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{accent_button, checkbox_row, format_count, secondary_button};
use super::mame_install;
use super::settings::{active_mame_version, mame_download_progress, media_path, support_path};
use crate::app::MameApp;
use crate::mame::download_queue::DownloadState;
use crate::mame::free_roms::{FREE_ROMS_PAGE, FreeRom};
use crate::mame::mame_home::{self, ExistingSetup, Place};
use crate::mame::media_packs::{self, MediaPackKind};
use crate::mame::support_files::SupportFileKind;
use crate::mame::version_manager::{CAN_INSTALL_MAME, MAME_SIZES, MAME_SOURCE, MameManagerStatus};
use crate::models::MameExecutable;
use crate::ui::components::mame_finder::{self, FoundMame};
use crate::{tr, trf};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub struct SetupAction {
    pub close: bool,
    pub open_directories: bool,
    pub start_scan: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Step {
    #[default]
    Mame,
    Folder,
    Extras,
    Roms,
}

/// What the guided setup remembers while it is open.
#[derive(Default)]
pub struct SetupState {
    step: Step,
    finder: Option<Receiver<Vec<FoundMame>>>,
    searched: bool,
    /// MAME folders found on this computer, with the places each one names.
    setups: Option<Vec<(ExistingSetup, Vec<Place>)>>,
    /// Which of them to use; none to make a new folder.
    chosen: Option<usize>,
    new_folder: PathBuf,
    error: Option<String>,
    extras: Option<Extras>,
    /// ROM files counted in a folder, and when.
    rom_count: Option<(PathBuf, usize, Instant)>,
    /// The free games, once asked for.
    free_games: Option<FreeGames>,
}

struct FreeGames {
    wanted: Vec<(FreeRom, bool)>,
    /// The user accepts the conditions of the MAME site.
    accepted: bool,
}

struct Extras {
    files: Vec<(SupportFileKind, bool)>,
    pictures: Vec<(MediaPackKind, bool)>,
    can_unpack: bool,
}

const WIDTH: f32 = 640.0;

pub fn show(ctx: &egui::Context, app: &mut MameApp, state: &mut SetupState) -> SetupAction {
    let mut action = SetupAction {
        close: false,
        open_directories: false,
        start_scan: false,
    };

    egui::Window::new(tr!("Set up OxMameUI"))
        .collapsible(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(RedesignTokens::BG_PANEL())
                .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER_STRONG()))
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_LG))
                .inner_margin(egui::Margin::same(22)),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            let (number, title, text) = match state.step {
                Step::Mame => (
                    1,
                    tr!("MAME"),
                    tr!("MAME is the program that runs the games. OxMameUI needs one to work with."),
                ),
                Step::Folder => (
                    2,
                    tr!("MAME folder"),
                    tr!("One folder for your ROMs, saves and pictures. Every place can be changed later in Settings."),
                ),
                Step::Extras => (
                    3,
                    tr!("Pictures and data"),
                    tr!("Optional files that make the library nicer. They download while you go on; Settings has more."),
                ),
                Step::Roms => (
                    4,
                    tr!("Your games"),
                    tr!("Games are ROM files, usually .zip. OxMameUI does not include any: copy yours in this folder, or get a few free ones to try."),
                ),
            };
            ui.label(
                egui::RichText::new(trf!("Step {} of 4", number))
                    .size(12.0)
                    .color(RedesignTokens::TEXT_MUTED()),
            );
            ui.label(
                egui::RichText::new(title)
                    .font(fonts::bold(22.0))
                    .color(RedesignTokens::TEXT_BRIGHT()),
            );
            note(ui, text);
            ui.add_space(14.0);

            match state.step {
                Step::Mame => mame_step(ui, app, state, &mut action),
                Step::Folder => folder_step(ui, app, state),
                Step::Extras => extras_step(ui, app, state),
                Step::Roms => roms_step(ui, app, state),
            }
            if let Some(error) = &state.error {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(error)
                        .size(12.0)
                        .color(RedesignTokens::STATUS_MISSING()),
                );
            }
            ui.add_space(18.0);
            buttons(ui, app, state, &mut action);
        });

    action
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .color(RedesignTokens::TEXT_MUTED()),
    );
}

fn path_label(ui: &mut egui::Ui, text: &str, ready: bool) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .monospace()
                .size(12.0)
                .color(if ready {
                    RedesignTokens::STATUS_OK()
                } else {
                    RedesignTokens::STATUS_WARN()
                }),
        )
        .truncate(),
    );
}

fn selected_mame(app: &MameApp) -> Option<&MameExecutable> {
    app.config
        .mame_executables
        .get(app.config.selected_mame_index)
        .filter(|mame| !mame.path.is_empty() && Path::new(&mame.path).exists())
}

fn buttons(ui: &mut egui::Ui, app: &mut MameApp, state: &mut SetupState, action: &mut SetupAction) {
    ui.horizontal(|ui| {
        if state.step != Step::Mame && secondary_button(ui, tr!("Back")).clicked() {
            state.error = None;
            state.step = match state.step {
                Step::Mame | Step::Folder => Step::Mame,
                Step::Extras => Step::Folder,
                Step::Roms => Step::Extras,
            };
        }
        if secondary_button(ui, tr!("Skip setup")).clicked() {
            action.close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if state.step == Step::Roms {
                tr!("Finish")
            } else {
                tr!("Next")
            };
            let ready = match state.step {
                Step::Mame => selected_mame(app).is_some(),
                // The first scan has to find them.
                Step::Roms => !app.free_roms.is_running(),
                Step::Folder | Step::Extras => true,
            };
            let next = ui
                .add_enabled_ui(ready, |ui| accent_button(ui, label))
                .inner;
            if !next.clicked() {
                return;
            }
            state.error = None;
            match state.step {
                Step::Mame => {
                    state.setups = None;
                    state.step = Step::Folder;
                }
                Step::Folder => match use_folder(app, state) {
                    Ok(()) => {
                        state.extras = None;
                        state.step = Step::Extras;
                    }
                    Err(error) => state.error = Some(error),
                },
                Step::Extras => {
                    start_downloads(app, state);
                    state.step = Step::Roms;
                }
                Step::Roms => action.start_scan = true,
            }
        });
    });
}

fn mame_step(
    ui: &mut egui::Ui,
    app: &mut MameApp,
    state: &mut SetupState,
    action: &mut SetupAction,
) {
    look_for_mame(ui, app, state);
    let searching = state.finder.is_some();
    let found = selected_mame(app).map(|mame| (mame.path.clone(), mame.version.clone()));
    match &found {
        Some((path, version)) => {
            path_label(ui, path, true);
            let version = version.split_whitespace().next().unwrap_or_default();
            note(ui, &trf!("MAME {} is ready.", version));
        }
        None if searching => {
            ui.horizontal(|ui| {
                ui.spinner();
                note(ui, tr!("Looking for MAME on this computer…"));
            });
        }
        None => note(
            ui,
            tr!("There is no MAME on this computer, or it is in an unusual place."),
        ),
    }
    ui.add_space(8.0);
    let busy = app.mame_versions.is_busy();
    if !CAN_INSTALL_MAME && found.is_none() && !searching {
        mame_install::show_detected(ui);
        ui.add_space(8.0);
    }
    ui.horizontal(|ui| {
        if CAN_INSTALL_MAME && found.is_none() && !searching {
            let download = ui
                .add_enabled_ui(!busy, |ui| accent_button(ui, tr!("Download MAME")))
                .inner
                .on_hover_text(trf!(
                    "Get the newest version from {}. {}",
                    MAME_SOURCE,
                    MAME_SIZES
                ));
            if download.clicked() {
                app.mame_versions.download_latest();
            }
        }
        if secondary_button(ui, tr!("Choose it…")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr!("Select MAME executable"))
                .set_directory(mame_finder::folder_to_browse())
                .pick_file()
        {
            let path = mame_finder::program_at(&path.display().to_string());
            match mame_finder::mame_version(&path) {
                Ok(version) => {
                    state.error = None;
                    set_mame_executable(app, &path, &version);
                }
                Err(error) => state.error = Some(trf!("This is not a working MAME. {}", error)),
            }
        }
        if found.is_none()
            && !searching
            && !busy
            && secondary_button(ui, tr!("Look again")).clicked()
        {
            state.searched = false;
        }
        let settings_label = if CAN_INSTALL_MAME {
            tr!("Other versions…")
        } else {
            tr!("MAME settings…")
        };
        if secondary_button(ui, settings_label).clicked() {
            action.open_directories = true;
        }
    });
    ui.add_space(6.0);
    mame_download_progress(ui, &app.mame_versions.status);
    if let MameManagerStatus::Failed(error) = &app.mame_versions.status {
        ui.label(
            egui::RichText::new(error)
                .size(12.0)
                .color(RedesignTokens::STATUS_MISSING()),
        );
    }
}

/// Search once by itself, away from the interface: every MAME found is asked
/// for its version.
fn look_for_mame(ui: &egui::Ui, app: &mut MameApp, state: &mut SetupState) {
    if !state.searched {
        state.searched = true;
        if selected_mame(app).is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let search = move || {
                let _ = tx.send(mame_finder::find_mame_executables());
                ctx.request_repaint();
            };
            if std::thread::Builder::new().spawn(search).is_ok() {
                state.finder = Some(rx);
            }
        }
    }
    let Some(finder) = &state.finder else {
        return;
    };
    match finder.try_recv() {
        Ok(found) => {
            if let Some(first) = found.first()
                && selected_mame(app).is_none()
            {
                set_mame_executable(app, &first.path, &first.version);
                app.log_activity(tr!("Setup"), trf!("Found MAME at {}", first.path), true);
            }
            state.finder = None;
        }
        Err(TryRecvError::Disconnected) => state.finder = None,
        Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(100)),
    }
}

fn folder_step(ui: &mut egui::Ui, app: &MameApp, state: &mut SetupState) {
    if state.setups.is_none() {
        let setups: Vec<_> = mame_home::find_setups(&app.config)
            .into_iter()
            .map(|setup| {
                let places = mame_home::read_places(&setup);
                (setup, places)
            })
            .collect();
        // A MAME that was only installed writes its settings too: offer a new
        // folder first unless something is in the old one.
        state.chosen = setups.iter().position(|(setup, _)| setup.in_use);
        if state.new_folder.as_os_str().is_empty() {
            state.new_folder = app
                .config
                .home_path
                .clone()
                .or_else(mame_home::default_folder)
                .unwrap_or_default();
        }
        state.setups = Some(setups);
    }
    let setups = state.setups.as_deref().unwrap_or_default();
    for (index, (setup, _)) in setups.iter().enumerate() {
        let label = trf!("Use the one I have: {}", setup.folder.display());
        ui.radio_value(&mut state.chosen, Some(index), label)
            .on_hover_text(trf!("Read from {}", setup.settings.display()));
    }
    if !setups.is_empty() {
        ui.radio_value(&mut state.chosen, None, tr!("Make a new folder"));
        ui.add_space(8.0);
    }

    if let Some((setup, places)) = state.chosen.and_then(|index| setups.get(index)) {
        note(ui, &trf!("Places read from {}:", setup.settings.display()));
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(230.0)
            .show(ui, |ui| {
                ui.set_width(WIDTH);
                for place in places {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(140.0, 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(140.0);
                                ui.label(egui::RichText::new(place.label).size(12.5));
                            },
                        );
                        let paths: Vec<_> = (place.paths.iter())
                            .map(|path| path.display().to_string())
                            .collect();
                        path_label(ui, &paths.join(", "), true);
                    });
                }
            });
        ui.add_space(4.0);
        note(
            ui,
            tr!("Your files stay where they are, and mame.ini is not changed."),
        );
    } else {
        path_label(ui, &state.new_folder.display().to_string(), true);
        ui.add_space(6.0);
        if secondary_button(ui, tr!("Change…")).clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_title(tr!("Folder for MAME's files"))
                .pick_folder()
        {
            state.new_folder = folder;
        }
        ui.add_space(6.0);
        note(
            ui,
            tr!(
                "OxMameUI makes it, with the folders for ROMs, saves, controls, pictures and the rest inside. Files that are already there are kept."
            ),
        );
    }
}

fn use_folder(app: &mut MameApp, state: &SetupState) -> Result<(), String> {
    let setups = state.setups.as_deref().unwrap_or_default();
    match state.chosen.and_then(|index| setups.get(index)) {
        Some((setup, _)) => mame_home::adopt(setup, &mut app.config),
        None => mame_home::create(&state.new_folder, &mut app.config)
            .map_err(|error| trf!("Could not make {}: {}", state.new_folder.display(), error))?,
    }
    let folder = app.config.home_path.as_deref().unwrap_or(Path::new(""));
    let folder = folder.display().to_string();
    app.log_activity(tr!("MAME folder"), folder, true);
    app.media_packs.invalidate_inventory();
    app.save_config();
    Ok(())
}

fn extras_step(ui: &mut egui::Ui, app: &mut MameApp, state: &mut SetupState) {
    let extras = state.extras.get_or_insert_with(|| {
        let config = &mut app.config;
        let files = [
            SupportFileKind::CatVer,
            SupportFileKind::History,
            SupportFileKind::Cheats,
        ]
        .into_iter()
        .filter(|kind| {
            !support_path(config, *kind)
                .as_ref()
                .is_some_and(|path| path.exists())
        })
        .map(|kind| {
            (
                kind,
                kind == SupportFileKind::CatVer || kind == SupportFileKind::History,
            )
        })
        .collect();
        let pictures = MediaPackKind::AUTO
            .into_iter()
            .filter(|kind| {
                !media_path(config, *kind).as_ref().is_some_and(|path| {
                    path.is_file()
                        || std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some())
                })
            })
            .map(|kind| (kind, false))
            .collect();
        Extras {
            files,
            pictures,
            can_unpack: media_packs::can_unpack_7z(),
        }
    });
    if extras.files.is_empty() && extras.pictures.is_empty() {
        note(ui, tr!("You already have all of them."));
        return;
    }
    for (kind, wanted) in &mut extras.files {
        let label = match kind {
            SupportFileKind::CatVer => tr!("Genres of the games (~3 MB)"),
            SupportFileKind::History => tr!("History of the games (~60 MB)"),
            _ => tr!("Cheats (~4 MB; turns cheats on)"),
        };
        checkbox_row(ui, wanted, label, None);
    }
    for (kind, wanted) in &mut extras.pictures {
        let packed = matches!(kind, MediaPackKind::Snap | MediaPackKind::Titles);
        let available = extras.can_unpack || !packed;
        *wanted &= available;
        let mut label = trf!("{} ({})", kind.label(), kind.approx_size());
        if !available {
            label.push_str(tr!(" — needs the 7-Zip program (7z)"));
        }
        ui.add_enabled_ui(available, |ui| checkbox_row(ui, wanted, &label, None));
    }
}

fn start_downloads(app: &mut MameApp, state: &mut SetupState) {
    let Some(extras) = &mut state.extras else {
        return;
    };
    // Taken off, so that going back and forth does not ask for them twice.
    let files: Vec<_> = (extras.files.iter_mut())
        .filter_map(|(kind, wanted)| std::mem::take(wanted).then_some(*kind))
        .collect();
    let pictures: Vec<_> = (extras.pictures.iter_mut())
        .filter_map(|(kind, wanted)| std::mem::take(wanted).then_some(*kind))
        .collect();
    if !files.is_empty()
        && let Some(version) = active_mame_version(app)
        && let Err(error) = app.support_files.start(&version, files)
    {
        app.notifications
            .error_detailed(tr!("Support files"), error);
    }
    app.media_packs.start(&app.config, pictures);
}

fn roms_step(ui: &mut egui::Ui, app: &mut MameApp, state: &mut SetupState) {
    let folder = app.config.rom_paths.first().cloned();
    if let Some(folder) = &folder {
        let old = match &state.rom_count {
            Some((counted, _, when)) => {
                counted != folder || when.elapsed() > Duration::from_secs(2)
            }
            None => true,
        };
        if old {
            state.rom_count = Some((folder.clone(), count_roms(folder), Instant::now()));
        }
        // Copied files show up by themselves.
        ui.ctx().request_repaint_after(Duration::from_secs(2));
    }
    let count = state.rom_count.as_ref().map_or(0, |(_, count, _)| *count);
    let text = folder.as_ref().map_or_else(
        || tr!("Not chosen yet").to_string(),
        |folder| folder.display().to_string(),
    );
    path_label(ui, &text, folder.is_some());
    ui.add_space(4.0);
    note(
        ui,
        &match count {
            0 => tr!("No games in it yet.").to_string(),
            1 => tr!("1 file found.").to_string(),
            count => trf!("{} files found.", format_count(count)),
        },
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if let Some(folder) = &folder
            && secondary_button(ui, tr!("Open the folder")).clicked()
        {
            state.error = crate::utils::process::open_folder(folder)
                .err()
                .map(|error| trf!("Could not open the folder: {}", error));
        }
        if secondary_button(ui, tr!("Use another folder…")).clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_title(tr!("Select ROM folder"))
                .pick_folder()
        {
            assign_rom_folder(&mut app.config.rom_paths, &mut app.config.rom_dirs, folder);
            app.save_config();
        }
        if folder.is_some() && state.free_games.is_none() {
            let label = tr!("Get free test games…");
            let button = if count == 0 {
                accent_button(ui, label)
            } else {
                secondary_button(ui, label)
            };
            if button.clicked() {
                let first = FreeRom::ALL[0];
                state.free_games = Some(FreeGames {
                    wanted: FreeRom::ALL.map(|rom| (rom, rom == first)).to_vec(),
                    accepted: false,
                });
            }
        }
    });
    if let (Some(folder), Some(games)) = (&folder, &mut state.free_games) {
        ui.add_space(12.0);
        if free_games(ui, app, folder, games) {
            // Count again now, not at the next turn.
            state.rom_count = None;
        }
    }
    ui.add_space(8.0);
    note(
        ui,
        if count == 0 {
            tr!("You can finish now and copy the games later: then press Refresh in the Library.")
        } else {
            tr!("Finish starts the first scan. It takes longer than the next ones.")
        },
    );
}

/// The games that the MAME site gives away. Returns whether files may be new.
fn free_games(ui: &mut egui::Ui, app: &mut MameApp, folder: &Path, games: &mut FreeGames) -> bool {
    ui.label(
        egui::RichText::new(tr!("Free games to try"))
            .font(fonts::semibold(14.0))
            .color(RedesignTokens::TEXT_PRIMARY()),
    );
    note(
        ui,
        tr!(
            "Their owners let the MAME project give them away for non-commercial use. They come from the official MAME site; do not pass them on."
        ),
    );
    ui.add_space(4.0);
    let running = app.free_roms.is_running();
    let mut errors = Vec::new();
    for pair in games.wanted.chunks_mut(2) {
        ui.columns(2, |columns| {
            for ((rom, wanted), ui) in pair.iter_mut().zip(columns) {
                let present = rom.is_in(folder);
                *wanted &= !present;
                let mut label = trf!("{} ({})", rom.title, rom.year);
                match app.free_roms.state(*rom) {
                    _ if present => label.push_str(tr!(" — in the folder")),
                    Some(state) if state.is_active() => label.push_str(tr!(" — downloading…")),
                    Some(DownloadState::Failed(error)) => {
                        errors.push(format!("{}: {error}", rom.title));
                    }
                    _ => {}
                }
                ui.add_enabled_ui(!present && !running, |ui| {
                    checkbox_row(ui, wanted, &label, None);
                });
            }
        });
    }
    for error in errors {
        ui.label(
            egui::RichText::new(error)
                .size(12.0)
                .color(RedesignTokens::STATUS_MISSING()),
        );
    }
    ui.separator();
    let consent = tr!("I understand that these ROM images are for non-commercial use only");
    ui.add_enabled_ui(!running, |ui| {
        checkbox_row(ui, &mut games.accepted, consent, None);
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let chosen = games.wanted.iter().any(|(_, wanted)| *wanted);
        let download = ui
            .add_enabled_ui(games.accepted && chosen && !running, |ui| {
                accent_button(ui, tr!("Download"))
            })
            .inner;
        if download.clicked() {
            let wanted = games.wanted.iter().filter(|(_, wanted)| *wanted);
            app.free_roms.start(folder, wanted.map(|(rom, _)| *rom));
        }
        if secondary_button(ui, tr!("More on the MAME site"))
            .on_hover_text(FREE_ROMS_PAGE)
            .clicked()
        {
            let _ = webbrowser::open(FREE_ROMS_PAGE);
        }
    });
    running
}

fn count_roms(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            Path::new(&entry.file_name())
                .extension()
                .is_some_and(|kind| {
                    kind.eq_ignore_ascii_case("zip") || kind.eq_ignore_ascii_case("7z")
                })
        })
        .count()
}

fn set_mame_executable(app: &mut MameApp, path: &str, version: &str) {
    app.config.replace_mame(path, version);
    app.save_config();
}

/// Keep the older `rom_dirs` list pointing at the same first folder as
/// `rom_paths`, whichever of the two happened to be empty.
fn assign_rom_folder(rom_paths: &mut Vec<PathBuf>, rom_dirs: &mut Vec<PathBuf>, folder: PathBuf) {
    if let Some(first) = rom_paths.first_mut() {
        *first = folder.clone();
    } else {
        rom_paths.push(folder.clone());
    }
    if let Some(first) = rom_dirs.first_mut() {
        *first = folder;
    } else {
        rom_dirs.push(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigning_a_rom_folder_keeps_the_mirror_in_sync() {
        let mut paths = Vec::new();
        let mut dirs = vec![PathBuf::from("/old/roms")];
        let chosen = PathBuf::from("/new/roms");
        assign_rom_folder(&mut paths, &mut dirs, chosen.clone());

        assert_eq!(paths, vec![chosen.clone()]);
        assert_eq!(dirs, vec![chosen]);

        let mut paths = vec![PathBuf::from("/first/roms")];
        let mut dirs = Vec::new();
        assign_rom_folder(&mut paths, &mut dirs, PathBuf::from("/replacement/roms"));
        assert_eq!(paths, dirs);
    }

    #[test]
    fn only_rom_archives_are_counted() {
        let temp = tempfile::tempdir().unwrap();
        for name in ["pong.zip", "sf2.7Z", "readme.txt"] {
            std::fs::write(temp.path().join(name), "").unwrap();
        }
        assert_eq!(count_roms(temp.path()), 2);
        assert_eq!(count_roms(&temp.path().join("missing")), 0);
    }
}
