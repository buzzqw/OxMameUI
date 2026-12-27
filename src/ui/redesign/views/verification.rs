use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{
    accent_button, card_frame, format_count, secondary_button, status_dot, tab_button,
};
use crate::app::MameApp;
use crate::mame::audit::{Audit, RomAudit};
use crate::mame::audit_report::{ReportFormat, verdict_name};
use crate::models::VerificationStatus;
use crate::{tr, trf};
use eframe::egui::{self, Color32, RichText};
use std::time::Duration;

const COMPACT_WIDTH: f32 = 680.0;
const SHORT_PAGE_HEIGHT: f32 = 520.0;
const MATCH_MAX_WIDTH: f32 = 860.0;

/// Checks ROM files directly, or compares the collection with MAME releases.
pub fn show(ui: &mut egui::Ui, app: &mut MameApp, rom_match_open: &mut bool) {
    egui::Frame::new()
        .inner_margin(egui::Margin::same(RedesignTokens::PAGE_PADDING as i8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tab_button(ui, rom_match_open, false, tr!("Check game files"));
                tab_button(ui, rom_match_open, true, tr!("Find the right MAME version"));
            });
            ui.add_space(16.0);
            if *rom_match_open {
                egui::ScrollArea::vertical()
                    .id_salt("rom_match")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(MATCH_MAX_WIDTH));
                        super::rom_match::show(ui, app);
                    });
                return;
            }

            let compact = ui.available_width() < COMPACT_WIDTH;
            let needs_scroll = compact || ui.available_height() < SHORT_PAGE_HEIGHT;
            if needs_scroll {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| show_verification_page(ui, app, compact));
            } else {
                show_verification_page(ui, app, false);
            }
        });
}

fn active_mame_version(app: &MameApp) -> &str {
    app.config
        .mame_executables
        .get(app.config.selected_mame_index)
        .map(|executable| executable.version.as_str())
        .unwrap_or("—")
}

fn show_verification_page(ui: &mut egui::Ui, app: &mut MameApp, compact: bool) {
    if compact {
        {
            let version = active_mame_version(app);
            show_page_heading(ui, version);
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| show_page_actions(ui, app));
    } else {
        ui.horizontal(|ui| {
            {
                let version = active_mame_version(app);
                show_page_heading(ui, version);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                show_page_actions(ui, app);
            });
        });
    }

    show_restart_confirmation(ui, app);

    ui.add_space(16.0);
    card_frame().show(ui, |ui| show_progress(ui, app));
    ui.add_space(16.0);
    card_frame().show(ui, |ui| show_audits(ui, &app.rom_audit));
}

fn show_page_heading(ui: &mut egui::Ui, version: &str) {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(tr!("Check your games"))
                .font(fonts::bold(20.0))
                .color(RedesignTokens::TEXT_BRIGHT()),
        );
        ui.label(
            egui::RichText::new(trf!(
                "Makes sure your ROM files are what MAME {} expects.",
                version
            ))
            .font(fonts::regular(12.5))
            .color(RedesignTokens::TEXT_MUTED()),
        );
    });
}

fn restart_marker() -> egui::Id {
    egui::Id::new("verification_confirm_restart")
}

fn show_page_actions(ui: &mut egui::Ui, app: &mut MameApp) {
    let audit = &mut app.rom_audit;
    if !audit.is_running() {
        if accent_button(ui, tr!("▶ Start check")).clicked() {
            audit.check_all(&app.config, &app.games);
        }
        return;
    }

    let pause_label = if audit.is_paused() {
        tr!("▶ Resume")
    } else {
        tr!("Pause")
    };
    if accent_button(ui, pause_label).clicked() {
        audit.toggle_pause();
    }
    if secondary_button(ui, tr!("Stop")).clicked() {
        audit.stop();
    }
    if secondary_button(ui, tr!("⟲ Restart…")).clicked() {
        ui.data_mut(|data| data.insert_temp(restart_marker(), true));
    }
}

/// A restart loses every result collected so far, so it asks for confirmation.
fn show_restart_confirmation(ui: &mut egui::Ui, app: &mut MameApp) {
    let marker = restart_marker();
    if !ui.data(|data| data.get_temp::<bool>(marker).unwrap_or(false)) {
        return;
    }

    let audit = &mut app.rom_audit;
    let mut dismiss = !audit.is_running();
    if !dismiss {
        ui.add_space(12.0);
        card_frame()
            .stroke(egui::Stroke::new(2.0_f32, RedesignTokens::STATUS_WARN()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(tr!(
                        "Restart from the beginning? The results gathered so far will be lost."
                    ))
                    .font(fonts::semibold(13.0))
                    .color(RedesignTokens::STATUS_WARN()),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if accent_button(ui, tr!("Keep going")).clicked() {
                        dismiss = true;
                    }
                    if secondary_button(ui, tr!("Yes, restart")).clicked() {
                        audit.check_all(&app.config, &app.games);
                        dismiss = true;
                    }
                });
            });
    }
    if dismiss {
        ui.data_mut(|data| data.remove::<bool>(marker));
    }
}

/// How far the check is, what it found so far, and the reports.
pub(super) fn show_progress(ui: &mut egui::Ui, app: &mut MameApp) {
    ui.set_width(ui.available_width());
    let audit = &app.rom_audit;
    let tally = audit.tally();
    let left = audit.total().saturating_sub(tally.checked);

    let (state, color) = if audit.is_paused() {
        (tr!("Paused"), RedesignTokens::STATUS_WARN())
    } else if audit.is_running() {
        (tr!("Checking your games…"), RedesignTokens::ACCENT())
    } else if audit.was_stopped() {
        (tr!("Stopped before the end"), RedesignTokens::STATUS_WARN())
    } else if tally.checked > 0 {
        (tr!("Check finished"), RedesignTokens::STATUS_OK())
    } else {
        (
            tr!("Press Start check to test all games that have files."),
            RedesignTokens::TEXT_PRIMARY(),
        )
    };
    ui.label(
        RichText::new(state)
            .font(fonts::semibold(14.0))
            .color(color),
    );
    if audit.total() > 0 {
        let mut progress = trf!(
            "{} of {} games",
            format_count(tally.checked),
            format_count(audit.total())
        );
        if let Some(time) = audit.time_left() {
            progress += &trf!(" · about {} left", short_time(time));
        }
        ui.label(RichText::new(progress).color(RedesignTokens::TEXT_MUTED()));
        ui.add_space(6.0);
        ui.add(
            egui::ProgressBar::new(tally.checked as f32 / audit.total() as f32)
                .desired_height(8.0)
                .fill(color),
        );
    }

    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        for (count, name, color) in [
            (tally.good, "good", RedesignTokens::STATUS_OK()),
            (
                tally.warnings,
                tr!("with warnings"),
                RedesignTokens::STATUS_WARN(),
            ),
            (
                tally.bad,
                tr!("with problems"),
                RedesignTokens::STATUS_MISSING(),
            ),
            (left, tr!("still to check"), RedesignTokens::TEXT_MUTED()),
        ] {
            ui.vertical(|ui| {
                let color = if count == 0 {
                    RedesignTokens::TEXT_FAINT()
                } else {
                    color
                };
                let count = RichText::new(format_count(count)).font(fonts::bold(24.0));
                ui.label(count.color(color));
                ui.label(RichText::new(name).color(RedesignTokens::TEXT_SECONDARY()));
            });
        }
    });

    if tally.checked > 0 {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("Save the results as"));
            for format in ReportFormat::ALL {
                let extension = format.extension();
                if secondary_button(ui, &extension.to_uppercase()).clicked()
                    && let Err(error) = save_report(&app.rom_audit, format)
                {
                    app.notifications
                        .error_detailed(tr!("Report not saved"), error.to_string());
                }
            }
        });
    }
}

/// Ask where to save the report. Asking can be cancelled.
fn save_report(audit: &RomAudit, format: ReportFormat) -> std::io::Result<()> {
    let extension = format.extension();
    let chosen = rfd::FileDialog::new()
        .set_file_name(format!("game-check.{extension}"))
        .add_filter(extension.to_uppercase(), &[extension])
        .save_file();
    match chosen {
        Some(path) => std::fs::write(path, format.write(audit.audits(), audit.tally())),
        None => Ok(()),
    }
}

fn short_time(time: Duration) -> String {
    match time.as_secs() {
        seconds @ 0..60 => trf!("{} s", seconds.max(1)),
        seconds @ 60..3600 => trf!("{} min", seconds.div_ceil(60)),
        seconds => trf!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

fn verdict_color(verdict: VerificationStatus) -> Color32 {
    match verdict {
        VerificationStatus::Verified => RedesignTokens::STATUS_OK(),
        VerificationStatus::Warning => RedesignTokens::STATUS_WARN(),
        VerificationStatus::Failed => RedesignTokens::STATUS_MISSING(),
        _ => RedesignTokens::STATUS_NEUTRAL(),
    }
}

/// The reason for a verdict in a few words.
fn reason(audit: &Audit) -> String {
    if let Some(failure) = &audit.failure {
        return failure.clone();
    }
    let counts = [
        (audit.missing.len(), "missing"),
        (audit.wrong.len(), "wrong"),
        (audit.missing_disks.len(), tr!("disk missing")),
        (audit.extra.len(), tr!("not needed")),
    ];
    let faults: Vec<_> = counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
    if !faults.is_empty() {
        return faults.join(" · ");
    }
    match audit.verdict {
        VerificationStatus::Verified => tr!("All files are correct"),
        VerificationStatus::Warning => tr!("Works, but no perfect copy of some files exists"),
        VerificationStatus::NotFound => tr!("MAME found no files for it"),
        _ => tr!("MAME says that the set is bad"),
    }
    .to_owned()
}

/// The files behind a verdict, for the hover text.
fn files_at_fault(audit: &Audit) -> String {
    const SHOWN: usize = 15;
    let groups = [
        (tr!("Missing"), &audit.missing),
        (tr!("Wrong"), &audit.wrong),
        (tr!("Disk missing"), &audit.missing_disks),
        (tr!("Not needed"), &audit.extra),
    ];
    let mut lines: Vec<_> = groups
        .iter()
        .flat_map(|(what, files)| files.iter().map(move |file| format!("{what}: {file}")))
        .collect();
    if lines.len() > SHOWN {
        let more = lines.len() - SHOWN;
        lines.truncate(SHOWN);
        lines.push(trf!("and {} more", more));
    }
    lines.join("\n")
}

/// The games checked, newest first.
fn show_audits(ui: &mut egui::Ui, audit: &RomAudit) {
    ui.set_width(ui.available_width());
    let marker = egui::Id::new("verification_show_good");
    let mut show_good = ui.data(|data| data.get_temp(marker).unwrap_or(false));
    if ui
        .checkbox(&mut show_good, tr!("Show good games too"))
        .changed()
    {
        ui.data_mut(|data| data.insert_temp(marker, show_good));
    }
    ui.add_space(6.0);

    let is_shown = |audit: &&Audit| show_good || audit.verdict != VerificationStatus::Verified;
    let shown: Vec<_> = audit.audits().iter().rev().filter(is_shown).collect();
    if shown.is_empty() {
        let text = if audit.audits().is_empty() {
            tr!("No game was checked yet.")
        } else {
            tr!("No problems found.")
        };
        ui.label(RichText::new(text).color(RedesignTokens::TEXT_FAINT()));
        return;
    }

    // Inside a scrolling page there is no height to fill.
    let height = Some(ui.available_height()).filter(|height| height.is_finite());
    egui::ScrollArea::vertical()
        .id_salt("verification_audits")
        .max_height(height.unwrap_or(320.0).max(180.0))
        .auto_shrink([false, true])
        .show_rows(ui, 38.0, shown.len(), |ui, rows| {
            for audit in &shown[rows] {
                let row = ui.allocate_ui(egui::vec2(ui.available_width(), 38.0), |ui| {
                    ui.set_min_height(38.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let color = verdict_color(audit.verdict);
                    ui.horizontal(|ui| {
                        status_dot(ui, color);
                        let title = RichText::new(&audit.title).font(fonts::semibold(13.0));
                        ui.add(egui::Label::new(title).truncate());
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        ui.colored_label(color, verdict_name(audit.verdict));
                        let about = format!("{} · {}", audit.set, reason(audit));
                        let about = RichText::new(about).color(RedesignTokens::TEXT_MUTED());
                        ui.add(egui::Label::new(about).truncate());
                    });
                });
                let files = files_at_fault(audit);
                if !files.is_empty() {
                    row.response.on_hover_text(files);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_is_short() {
        for (seconds, text) in [(0, "1 s"), (59, "59 s"), (61, "2 min"), (7300, "2 h 1 min")] {
            assert_eq!(short_time(Duration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn the_reason_names_what_is_at_fault() {
        let mut audit = Audit {
            set: "pacman".to_owned(),
            title: "Pac-Man".to_owned(),
            verdict: VerificationStatus::Failed,
            missing: (0..20).map(|n| format!("{n}.bin")).collect(),
            wrong: vec!["odd.bin".to_owned()],
            extra: Vec::new(),
            missing_disks: Vec::new(),
            failure: None,
        };
        assert_eq!(reason(&audit), "20 missing · 1 wrong");
        assert_eq!(files_at_fault(&audit).lines().count(), 16);
        assert!(files_at_fault(&audit).ends_with("and 6 more"));
        audit.failure = Some("MAME gave no answer".to_owned());
        assert_eq!(reason(&audit), "MAME gave no answer");
    }
}
