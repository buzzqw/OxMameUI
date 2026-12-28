//! Activity center: running jobs up front, idle ones in one compact list,
//! history below.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{
    accent_button, card_frame, download_status, secondary_button, section_header, status_dot,
};
use crate::app::MameApp;
use crate::mame::download_queue::DownloadState;
use crate::mame::media_packs::MediaPackKind;
use crate::mame::romset_check::{RomCheckProgress, RomCheckStatus};
use crate::mame::support_files::SupportFileKind;
use crate::mame::version_manager::{CAN_INSTALL_MAME, MameManagerStatus, format_bytes};
use crate::models::LoadingStage;
use crate::{tr, trf};
use eframe::egui;

#[derive(Clone, Copy, PartialEq)]
enum Task {
    Library,
    MameDownload,
    SupportFiles,
    Artwork,
    Videos,
    RomCheck,
    Verification,
}

impl Task {
    const ALL: [Task; 7] = [
        Task::Library,
        Task::MameDownload,
        Task::SupportFiles,
        Task::Artwork,
        Task::Videos,
        Task::RomCheck,
        Task::Verification,
    ];

    fn available(self) -> bool {
        self != Task::MameDownload || CAN_INSTALL_MAME
    }

    fn title(self) -> &'static str {
        match self {
            Task::Library => tr!("Library scan"),
            Task::MameDownload => tr!("MAME version download"),
            Task::SupportFiles => tr!("Data files"),
            Task::Artwork => tr!("Game pictures"),
            Task::Videos => tr!("Videos"),
            Task::RomCheck => tr!("Which MAME version fits my ROMs"),
            Task::Verification => tr!("ROM check"),
        }
    }

    fn is_running(self, app: &mut MameApp) -> bool {
        match self {
            Task::Library => matches!(
                app.loading_stage,
                LoadingStage::LoadingMame | LoadingStage::ScanningRoms
            ),
            Task::MameDownload => app.mame_versions.is_busy(),
            Task::SupportFiles => app.support_files.is_running(),
            Task::Artwork => app.media_packs.is_running(),
            Task::Videos => app.game_videos.is_running(),
            Task::RomCheck => matches!(app.rom_check.status, RomCheckStatus::Running),
            Task::Verification => app.rom_audit.is_running(),
        }
    }

    fn status(self, app: &mut MameApp) -> (&'static str, egui::Color32) {
        match self {
            Task::Library => match app.loading_stage {
                LoadingStage::Idle => (tr!("Not started"), RedesignTokens::TEXT_MUTED()),
                LoadingStage::LoadingMame => {
                    (tr!("Loading MAME data"), RedesignTokens::STATUS_WARN())
                }
                LoadingStage::ScanningRoms => (tr!("Scanning ROMs"), RedesignTokens::STATUS_WARN()),
                LoadingStage::Complete if app.loaded_from_cache => {
                    (tr!("Loaded from cache"), RedesignTokens::STATUS_OK())
                }
                LoadingStage::Complete => (tr!("Ready"), RedesignTokens::STATUS_OK()),
                LoadingStage::Error => (tr!("Failed"), RedesignTokens::STATUS_MISSING()),
            },
            Task::MameDownload => status_style_mame(&app.mame_versions.status),
            Task::SupportFiles => downloads_summary(&data_file_downloads(app)),
            Task::Artwork => downloads_summary(&artwork_downloads(app)),
            Task::Videos if app.game_videos.is_running() => {
                (tr!("Running"), RedesignTokens::STATUS_WARN())
            }
            Task::Videos => (tr!("Idle"), RedesignTokens::TEXT_MUTED()),
            Task::RomCheck => match &app.rom_check.status {
                RomCheckStatus::Idle => (tr!("Idle"), RedesignTokens::TEXT_MUTED()),
                RomCheckStatus::Running => (tr!("Running"), RedesignTokens::STATUS_WARN()),
                RomCheckStatus::Done => (tr!("Completed"), RedesignTokens::STATUS_OK()),
                RomCheckStatus::Failed(_) => (tr!("Failed"), RedesignTokens::STATUS_MISSING()),
            },
            Task::Verification => match (app.rom_audit.is_running(), app.rom_audit.is_paused()) {
                (true, true) => (tr!("Paused"), RedesignTokens::STATUS_WARN()),
                (true, false) => (tr!("Running"), RedesignTokens::STATUS_WARN()),
                _ => (tr!("Idle"), RedesignTokens::TEXT_MUTED()),
            },
        }
    }

    fn body(self, ui: &mut egui::Ui, app: &mut MameApp, ready: usize) {
        match self {
            Task::Library => library_scan_body(ui, app, ready),
            Task::MameDownload => mame_download_body(ui, app),
            Task::SupportFiles => downloads_body(
                ui,
                RedesignTokens::ACCENT(),
                &data_file_downloads(app),
                tr!(
                    "Genres, histories, cheats and high scores: get them in Settings → Images & data."
                ),
            ),
            Task::Artwork => downloads_body(
                ui,
                RedesignTokens::ACCENT(),
                &artwork_downloads(app),
                tr!(
                    "Snapshots, title screens, flyers and icons: get them in Settings → Images & data."
                ),
            ),
            Task::Videos => videos_body(ui, app),
            Task::RomCheck => rom_check_body(ui, app),
            Task::Verification => verification_body(ui, app),
        }
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut MameApp, ready: usize) {
    egui::Frame::new()
        .inner_margin(egui::Margin::same(24))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(860.0));
                    ui.label(
                        egui::RichText::new(tr!("Activity"))
                            .font(fonts::bold(20.0))
                            .color(RedesignTokens::TEXT_BRIGHT()),
                    );
                    ui.label(
                        egui::RichText::new(tr!(
                            "What the app is doing now, and what it has done."
                        ))
                        .size(12.5)
                        .color(RedesignTokens::TEXT_MUTED()),
                    );
                    ui.add_space(16.0);

                    let (running, idle): (Vec<Task>, Vec<Task>) = Task::ALL
                        .into_iter()
                        .filter(|task| task.available())
                        .partition(|task| task.is_running(app));

                    section_header(ui, tr!("Running now"));
                    ui.add_space(8.0);
                    if running.is_empty() {
                        ui.label(
                            egui::RichText::new(tr!("Nothing is running right now."))
                                .size(12.5)
                                .color(RedesignTokens::TEXT_MUTED()),
                        );
                    }
                    for task in running {
                        running_card(ui, app, task, ready);
                        ui.add_space(10.0);
                    }

                    ui.add_space(14.0);
                    section_header(ui, tr!("Tasks"));
                    ui.add_space(8.0);
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (index, task) in idle.into_iter().enumerate() {
                            if index > 0 {
                                ui.separator();
                            }
                            idle_row(ui, app, task, ready);
                        }
                    });

                    ui.add_space(18.0);
                    section_header(ui, tr!("Recent activity"));
                    ui.add_space(8.0);
                    history_card(ui, app);
                    ui.add_space(24.0);
                });
        });
}

fn task_heading(ui: &mut egui::Ui, task: Task, status: (&str, egui::Color32), size: f32) {
    status_dot(ui, status.1);
    ui.label(
        egui::RichText::new(task.title())
            .font(fonts::semibold(size))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(status.0)
            .font(fonts::semibold(11.5))
            .color(status.1),
    );
}

/// A large card, outlined, with its live progress.
fn running_card(ui: &mut egui::Ui, app: &mut MameApp, task: Task, ready: usize) {
    let status = task.status(app);
    card_frame()
        .fill(RedesignTokens::BG_SURFACE())
        .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::ACCENT()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| task_heading(ui, task, status, 15.0));
            ui.add_space(8.0);
            task.body(ui, app, ready);
        });
}

/// A compact entry for a job that is not running: status and last outcome.
fn idle_row(ui: &mut egui::Ui, app: &mut MameApp, task: Task, ready: usize) {
    let status = task.status(app);
    ui.horizontal(|ui| {
        task_heading(ui, task, status, 13.0);
        if task == Task::Library {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, tr!("Refresh / rescan")).clicked() {
                    app.on_refresh_clicked();
                }
            });
        }
    });
    ui.push_id(task.title(), |ui| {
        ui.indent("idle_task", |ui| task.body(ui, app, ready));
    });
}

fn muted(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .color(RedesignTokens::TEXT_MUTED()),
    );
}

fn progress(ui: &mut egui::Ui, fraction: f32, hue: egui::Color32, text: String) {
    ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .fill(hue.gamma_multiply(0.55))
            .text(text)
            .desired_width(ui.available_width()),
    );
}

fn spinner_line(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text.into());
    });
}

fn history_card(ui: &mut egui::Ui, app: &MameApp) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        if app.activity_log.is_empty() {
            muted(ui, tr!("No completed jobs yet."));
            return;
        }
        for (index, item) in app.activity_log.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            ui.horizontal(|ui| {
                status_dot(
                    ui,
                    if item.success {
                        RedesignTokens::STATUS_OK()
                    } else {
                        RedesignTokens::STATUS_MISSING()
                    },
                );
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(&item.title)
                            .font(fonts::semibold(12.5))
                            .color(RedesignTokens::TEXT_PRIMARY()),
                    );
                    muted(ui, item.detail.to_string());
                });
            });
        }
    });
}

fn library_scan_body(ui: &mut egui::Ui, app: &mut MameApp, ready: usize) {
    match app.loading_stage {
        LoadingStage::LoadingMame => {
            spinner_line(ui, tr!("Reading the list of games from MAME…"));
        }
        LoadingStage::ScanningRoms => {
            let (current, total) = app.loading_progress;
            if total > 0 {
                progress(
                    ui,
                    current as f32 / total as f32,
                    RedesignTokens::ACCENT(),
                    trf!("Scanning ROM files {}/{}", current, total),
                );
            } else {
                spinner_line(ui, tr!("Looking through your ROM folders…"));
            }
        }
        LoadingStage::Complete => {
            muted(
                ui,
                trf!(
                    "{} games ready to play · {} machines known to MAME · {} cache",
                    format_bytes_count(ready),
                    format_bytes_count(app.games.len()),
                    match crate::mame::session_cache::cache_info() {
                        Some((_, size)) => format_bytes(size),
                        None => "no".to_string(),
                    }
                ),
            );
        }
        LoadingStage::Idle => {
            muted(ui, tr!("No scan has started yet."));
        }
        LoadingStage::Error => {
            ui.label(
                egui::RichText::new(
                    tr!("The last load failed. Check the MAME path and ROM folders in Settings → MAME & ROMs, then refresh."),
                )
                .color(RedesignTokens::STATUS_MISSING()),
            );
        }
    }
}

fn mame_download_body(ui: &mut egui::Ui, app: &mut MameApp) {
    match &app.mame_versions.status {
        MameManagerStatus::Idle => {
            muted(ui, tr!("Choose a version in Settings → MAME & ROMs."));
        }
        MameManagerStatus::LoadingVersions => {
            spinner_line(ui, tr!("Loading available MAME versions…"));
        }
        MameManagerStatus::Downloading {
            version,
            downloaded,
            total,
        } => {
            let fraction = total
                .filter(|total| *total > 0)
                .map(|total| *downloaded as f32 / total as f32)
                .unwrap_or(0.0);
            progress(
                ui,
                fraction,
                RedesignTokens::ACCENT(),
                trf!(
                    "MAME {}: {} of {}",
                    version,
                    format_bytes(*downloaded),
                    total.map(format_bytes).unwrap_or_else(|| "?".to_string())
                ),
            );
        }
        MameManagerStatus::Extracting { version } => {
            spinner_line(ui, trf!("Installing MAME {}…", version));
        }
        MameManagerStatus::Installed { version, path } => {
            muted(ui, trf!("MAME {} is ready and selected.", version));
            ui.label(
                egui::RichText::new(path)
                    .monospace()
                    .size(11.0)
                    .color(RedesignTokens::TEXT_FAINT()),
            );
        }
        MameManagerStatus::Failed(error) => {
            ui.label(
                egui::RichText::new(trf!("Download failed: {}", error))
                    .color(RedesignTokens::STATUS_MISSING()),
            );
        }
    }
    if app.mame_versions.is_busy() {
        muted(
            ui,
            tr!("Downloads run in the background; you can keep using the app."),
        );
    }
}

/// Downloads asked for in this session, in a fixed order.
type Downloads<'a> = Vec<(&'static str, &'a DownloadState)>;

fn data_file_downloads(app: &MameApp) -> Downloads<'_> {
    SupportFileKind::ALL
        .into_iter()
        .filter_map(|kind| Some((kind.label(), app.support_files.state(kind)?)))
        .collect()
}

fn artwork_downloads(app: &MameApp) -> Downloads<'_> {
    MediaPackKind::ALL
        .into_iter()
        .filter_map(|kind| Some((kind.label(), app.media_packs.state(kind)?)))
        .collect()
}

fn downloads_summary(downloads: &Downloads<'_>) -> (&'static str, egui::Color32) {
    let any = |test: fn(&DownloadState) -> bool| downloads.iter().any(|(_, state)| test(state));
    if downloads.is_empty() {
        (tr!("Idle"), RedesignTokens::TEXT_MUTED())
    } else if any(DownloadState::is_active) {
        (tr!("Downloading"), RedesignTokens::STATUS_WARN())
    } else if any(|state| matches!(state, DownloadState::Failed(_))) {
        (
            tr!("Some downloads failed"),
            RedesignTokens::STATUS_MISSING(),
        )
    } else {
        (tr!("Completed"), RedesignTokens::STATUS_OK())
    }
}

fn downloads_body(ui: &mut egui::Ui, hue: egui::Color32, downloads: &Downloads<'_>, idle: &str) {
    if downloads.is_empty() {
        muted(ui, idle);
    }
    for (name, state) in downloads {
        ui.label(
            egui::RichText::new(*name)
                .font(fonts::semibold(12.5))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        download_status(ui, state, hue);
        ui.add_space(4.0);
    }
}

/// The video that is made now, and a way to stop.
pub(super) fn videos_body(ui: &mut egui::Ui, app: &mut MameApp) {
    let Some((title, number, count)) = app.game_videos.progress() else {
        muted(
            ui,
            tr!(
                "Use what you recorded in MAME in Settings → Images & data, or right-click a game."
            ),
        );
        return;
    };
    let text = trf!("Making video {} of {}: {}", number, count, title);
    spinner_line(ui, text);
    if secondary_button(ui, tr!("Stop")).clicked() {
        app.game_videos.stop();
    }
}

fn rom_check_body(ui: &mut egui::Ui, app: &mut MameApp) {
    let hue = RedesignTokens::ACCENT();
    match &app.rom_check.progress {
        Some(RomCheckProgress::Scanning) => {
            spinner_line(ui, tr!("Reading your ROM files…"));
        }
        Some(RomCheckProgress::Downloading {
            version,
            index,
            total,
            downloaded,
            total_bytes,
        }) => {
            let fraction = total_bytes
                .filter(|total| *total > 0)
                .map(|total| *downloaded as f32 / total as f32)
                .unwrap_or(0.0);
            progress(
                ui,
                fraction,
                hue,
                trf!(
                    "MAME {} data ({}/{}): {} of {}",
                    version,
                    index,
                    total,
                    format_bytes(*downloaded),
                    total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".to_string())
                ),
            );
        }
        Some(RomCheckProgress::Parsing {
            version,
            index,
            total,
        }) => {
            spinner_line(
                ui,
                trf!("Comparing against MAME {} ({}/{})…", version, index, total),
            );
        }
        None => {}
    }
    match &app.rom_check.status {
        RomCheckStatus::Idle => {
            muted(
                ui,
                tr!(
                    "Compare your collection with several MAME versions in Verification → Find the right MAME version."
                ),
            );
        }
        RomCheckStatus::Running => {
            if app.rom_check.results.is_empty() {
                muted(ui, tr!("No versions compared yet…"));
            }
        }
        RomCheckStatus::Done => {
            if let Some(best) = app.rom_check.results.first() {
                ui.label(
                    egui::RichText::new(trf!(
                        "Best match: MAME {} — {} of {} sets complete ({}% of ROMs matched).",
                        best.version,
                        best.full_matches,
                        best.checked_sets,
                        format!("{:.1}", best.match_percent)
                    ))
                    .color(RedesignTokens::STATUS_OK()),
                );
            }
        }
        RomCheckStatus::Failed(error) => {
            ui.label(
                egui::RichText::new(trf!("Check failed: {}", error))
                    .color(RedesignTokens::STATUS_MISSING()),
            );
        }
    }
}

fn verification_body(ui: &mut egui::Ui, app: &mut MameApp) {
    if !app.rom_audit.is_running() {
        muted(
            ui,
            tr!("Start it from Verification, or from a game's detail page / right-click menu."),
        );
        return;
    }
    super::verification::show_progress(ui, app);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let paused = app.rom_audit.is_paused();
        if accent_button(ui, if paused { tr!("Resume") } else { tr!("Pause") }).clicked() {
            app.rom_audit.toggle_pause();
        }
        if secondary_button(ui, tr!("Stop")).clicked() {
            app.rom_audit.stop();
        }
    });
}

fn status_style_mame(status: &MameManagerStatus) -> (&'static str, egui::Color32) {
    match status {
        MameManagerStatus::Idle => (tr!("Idle"), RedesignTokens::TEXT_MUTED()),
        MameManagerStatus::LoadingVersions => {
            (tr!("Loading versions"), RedesignTokens::STATUS_WARN())
        }
        MameManagerStatus::Downloading { .. } => {
            (tr!("Downloading"), RedesignTokens::STATUS_WARN())
        }
        MameManagerStatus::Extracting { .. } => (tr!("Installing"), RedesignTokens::STATUS_WARN()),
        MameManagerStatus::Installed { .. } => (tr!("Ready"), RedesignTokens::STATUS_OK()),
        MameManagerStatus::Failed(_) => (tr!("Failed"), RedesignTokens::STATUS_MISSING()),
    }
}

fn format_bytes_count(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
