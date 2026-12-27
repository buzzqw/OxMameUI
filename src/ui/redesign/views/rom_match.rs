//! Compares the ROM collection with several MAME releases and finds the one it
//! fits best.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use super::super::widgets::{card_frame, section_header};
use crate::app::MameApp;
use crate::mame::romset_check::{RomCheckProgress, RomCheckStatus};
use crate::mame::version_manager::{
    CAN_INSTALL_MAME, MameManagerStatus, fallback_packages, format_bytes,
};
use crate::{tr, trf};
use eframe::egui;

pub fn show(ui: &mut egui::Ui, app: &mut MameApp) {
    ui.label(
        egui::RichText::new(tr!("Which MAME version fits your ROMs"))
            .font(fonts::bold(20.0))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(
            tr!("Compare your ROM collection against several MAME releases and find which one fits it best."),
        )
        .size(12.0)
        .color(RedesignTokens::TEXT_MUTED()),
    );
    ui.add_space(16.0);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(
                tr!("OxMameUI reads the CRC32 checksums stored in the .zip files of your ROM folders. For each checked release it downloads the official MAME driver data (about 19 MB), then counts complete sets and matching ROMs. Data is cached, so later checks are much faster."),
            )
            .size(12.0)
            .color(RedesignTokens::TEXT_SECONDARY()),
        );
        ui.add_space(8.0);
        let rom_folders: Vec<String> = app
            .config
            .rom_paths
            .iter()
            .chain(app.config.rom_dirs.iter())
            .filter(|path| path.is_dir())
            .map(|path| path.display().to_string())
            .collect();
        let mut unique = rom_folders;
        unique.sort();
        unique.dedup();
        ui.label(
            egui::RichText::new(if unique.is_empty() {
                tr!("No valid ROM folder is configured. Set one in Settings → MAME & ROMs first.").to_string()
            } else {
                trf!("ROM folders: {} folder{}", unique.len(), if unique.len() == 1 { "" } else { "s" })
            })
            .size(12.0)
            .color(if unique.is_empty() {
                RedesignTokens::STATUS_WARN()
            } else {
                RedesignTokens::TEXT_MUTED()
            }),
        );
        if !unique.is_empty() {
            ui.label(
                egui::RichText::new(unique.join("  ·  "))
                    .monospace()
                    .size(11.0)
                    .color(RedesignTokens::TEXT_FAINT()),
            );
        }
    });
    ui.add_space(16.0);

    let available_versions = rom_check_versions(app);
    let max_choices = available_versions.len().max(1);
    section_header(ui, tr!("Compare your ROM set"));
    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let running = app.rom_check.is_running();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(150.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        egui::RichText::new(tr!("Compare against"))
                            .size(13.0)
                            .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                },
            );
            egui::ComboBox::from_id_salt("rom_check_count")
                .selected_text(rom_check_count_label(
                    app.rom_check.candidate_count,
                    max_choices,
                ))
                .width(230.0)
                .show_ui(ui, |ui| {
                    for count in [4usize, 8, 12, 20] {
                        if count < max_choices {
                            ui.selectable_value(
                                &mut app.rom_check.candidate_count,
                                count,
                                trf!("Newest {} MAME versions", count),
                            );
                        }
                    }
                    ui.selectable_value(
                        &mut app.rom_check.candidate_count,
                        max_choices,
                        trf!("All available ({} versions)", max_choices),
                    );
                });
        });
        ui.add_space(8.0);
        let has_rom_folder = rom_folders_exist(app);
        let can_start = !running && has_rom_folder && !available_versions.is_empty();
        if ui
            .add_enabled(
                can_start,
                egui::Button::new(if running {
                    tr!("Checking…")
                } else {
                    tr!("Check my ROM set")
                })
                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD)),
            )
            .clicked()
        {
            let count = app
                .rom_check
                .candidate_count
                .clamp(1, available_versions.len());
            let versions = available_versions[..count].to_vec();
            if let Err(error) = app.rom_check.start(&app.config, versions) {
                app.rom_check.status = RomCheckStatus::Failed(error);
            }
        }
        if running {
            ui.add_space(10.0);
            match app.rom_check.progress.clone() {
                Some(RomCheckProgress::Scanning) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(tr!("Reading ROM zip files…"))
                                .size(12.0)
                                .color(RedesignTokens::TEXT_MUTED()),
                        );
                    });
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
                        .map(|total| downloaded as f32 / total as f32)
                        .unwrap_or(0.0);
                    let text = match total_bytes {
                        Some(bytes) => trf!(
                            "MAME {} data ({}/{}): {} of {}",
                            version,
                            index,
                            total,
                            format_bytes(downloaded),
                            format_bytes(bytes)
                        ),
                        None => trf!(
                            "MAME {} data ({}/{}): {}",
                            version,
                            index,
                            total,
                            format_bytes(downloaded)
                        ),
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                            .text(text)
                            .desired_width(ui.available_width().min(560.0)),
                    );
                }
                Some(RomCheckProgress::Parsing {
                    version,
                    index,
                    total,
                }) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(trf!(
                                "Comparing against MAME {} ({}/{})…",
                                version,
                                index,
                                total
                            ))
                            .size(12.0)
                            .color(RedesignTokens::TEXT_MUTED()),
                        );
                    });
                }
                None => {}
            }
        }
        if let RomCheckStatus::Failed(error) = &app.rom_check.status {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(trf!("Check failed: {}", error))
                    .size(12.0)
                    .color(RedesignTokens::STATUS_MISSING()),
            );
        }
    });

    if app.rom_check.results.is_empty() {
        if !app.rom_check.is_running() && matches!(app.rom_check.status, RomCheckStatus::Idle) {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(tr!(
                    "Run the check to see a ranked list of MAME versions for your current ROM set."
                ))
                .size(11.5)
                .color(RedesignTokens::TEXT_FAINT()),
            );
        }
        return;
    }

    ui.add_space(16.0);
    let best = app.rom_check.results[0].clone();
    let best_installed = app.mame_versions.is_version_installed(&best.version);
    let best_active = selected_mame_matches_version(app, &best.version);
    section_header(ui, tr!("Best match"));
    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(trf!("MAME {}", best.version))
                        .font(fonts::bold(22.0))
                        .color(RedesignTokens::STATUS_OK()),
                );
                ui.label(
                    egui::RichText::new(trf!(
                        "{} of {} sets complete  ·  {} of {} ROMs matched ({}%)",
                        best.full_matches,
                        best.checked_sets,
                        best.matched_roms,
                        best.expected_roms,
                        format!("{:.1}", best.match_percent)
                    ))
                    .font(fonts::regular(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
                );
                ui.label(
                    egui::RichText::new(trf!("{} partial sets, {} missing ROMs, {} sets not in this release", best.partial_matches, best.missing_roms, best.unknown_sets))
                    .size(11.5)
                    .color(RedesignTokens::TEXT_MUTED()),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if CAN_INSTALL_MAME {
                    let label = if best_active {
                        tr!("Currently selected")
                    } else if best_installed {
                        tr!("Use this MAME version")
                    } else {
                        tr!("Download & use this version")
                    };
                    if ui
                        .add_enabled(
                            !best_active && !app.mame_versions.is_busy(),
                            egui::Button::new(label)
                                .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_MD)),
                        )
                        .clicked()
                        && let Err(error) = app.mame_versions.start_download(&best.version)
                    {
                        app.mame_versions.status = MameManagerStatus::Failed(error);
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(if best_active {
                trf!("This release is already selected ({}).", best_installed_mame_version(app))
            } else if CAN_INSTALL_MAME {
                trf!("Currently selected MAME: {}. OxMameUI can download the matching version for you.", best_installed_mame_version(app))
            } else {
                trf!("Currently selected MAME: {}. Install the matching MAME version with your distribution's package manager.", best_installed_mame_version(app))
            })
            .size(11.5)
            .color(RedesignTokens::TEXT_FAINT()),
        );
    });

    ui.add_space(16.0);
    section_header(ui, tr!("All checked versions"));
    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut use_version: Option<String> = None;
        egui::Grid::new("rom_check_results_grid")
            .num_columns(6)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                for heading in [
                    "#",
                    tr!("MAME"),
                    tr!("Sets complete"),
                    tr!("ROMs matched"),
                    tr!("Missing ROMs"),
                    "",
                ] {
                    ui.label(
                        egui::RichText::new(heading)
                            .font(fonts::bold(10.5))
                            .color(RedesignTokens::TEXT_FAINT()),
                    );
                }
                ui.end_row();

                for (index, result) in app.rom_check.results.iter().enumerate() {
                    let is_best = index == 0;
                    ui.label(
                        egui::RichText::new(format!("{}", index + 1))
                            .size(12.0)
                            .color(if is_best {
                                RedesignTokens::STATUS_OK()
                            } else {
                                RedesignTokens::TEXT_MUTED()
                            }),
                    );
                    ui.label(
                        egui::RichText::new(trf!("MAME {}", result.version))
                            .font(fonts::semibold(12.5))
                            .color(if is_best {
                                RedesignTokens::STATUS_OK()
                            } else {
                                RedesignTokens::TEXT_PRIMARY()
                            }),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            result.full_matches, result.checked_sets
                        ))
                        .size(12.0)
                        .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                    ui.label(
                        egui::RichText::new(format!("{:.1}%", result.match_percent))
                            .size(12.0)
                            .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                    ui.label(
                        egui::RichText::new(format!("{}", result.missing_roms))
                            .size(12.0)
                            .color(RedesignTokens::TEXT_SECONDARY()),
                    );
                    let active = selected_mame_matches_version(app, &result.version);
                    if active {
                        ui.label(tr!("In use"));
                    } else if CAN_INSTALL_MAME {
                        let installed = app.mame_versions.is_version_installed(&result.version);
                        let label = if installed {
                            tr!("Use")
                        } else {
                            tr!("Get & use")
                        };
                        if ui
                            .add_enabled(
                                !app.mame_versions.is_busy(),
                                egui::Button::new(label).small(),
                            )
                            .clicked()
                        {
                            use_version = Some(result.version.clone());
                        }
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
        if CAN_INSTALL_MAME
            && let Some(version) = use_version
            && let Err(error) = app.mame_versions.start_download(&version)
        {
            app.mame_versions.status = MameManagerStatus::Failed(error);
        }
    });
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(
            tr!("Ranking: complete sets first, then matching ROMs, then fewer missing ROMs. A set requiring CHDs or BIOS files is scored on its main ROM zip; CHD contents are not checked."),
        )
        .size(11.5)
        .color(RedesignTokens::TEXT_FAINT()),
    );

    if !app.rom_check.details.is_empty() {
        ui.add_space(16.0);
        section_header(ui, tr!("Set details (partial or missing ROMs)"));
        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut selected = app
                .rom_check
                .detail_version
                .clone()
                .or_else(|| {
                    app.rom_check
                        .results
                        .first()
                        .map(|best| best.version.clone())
                })
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Inspect version"))
                        .size(12.5)
                        .color(RedesignTokens::TEXT_SECONDARY()),
                );
                egui::ComboBox::from_id_salt("rom_check_detail_version")
                    .selected_text(trf!("MAME {}", selected))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for result in &app.rom_check.results {
                            ui.selectable_value(
                                &mut selected,
                                result.version.clone(),
                                trf!("MAME {}", result.version),
                            );
                        }
                    });
            });
            app.rom_check.detail_version = Some(selected.clone());
            if let Some(issues) = app.rom_check.details.get(&selected) {
                if issues.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(tr!("Every checked set is complete in this version."))
                            .size(12.0)
                            .color(RedesignTokens::STATUS_OK()),
                    );
                } else {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(trf!(
                            "{} set{} need attention. Missing ROMs are listed first.",
                            issues.len(),
                            if issues.len() == 1 { "" } else { "s" }
                        ))
                        .size(11.5)
                        .color(RedesignTokens::TEXT_MUTED()),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("rom_check_issue_scroll")
                        .max_height(260.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Grid::new("rom_check_issue_grid")
                                .num_columns(4)
                                .spacing([18.0, 5.0])
                                .show(ui, |ui| {
                                    for heading in [
                                        tr!("Set"),
                                        tr!("Matched"),
                                        tr!("Expected"),
                                        tr!("Missing"),
                                    ] {
                                        ui.label(
                                            egui::RichText::new(heading)
                                                .font(fonts::bold(10.5))
                                                .color(RedesignTokens::TEXT_FAINT()),
                                        );
                                    }
                                    ui.end_row();
                                    for issue in issues {
                                        ui.label(
                                            egui::RichText::new(&issue.set)
                                                .monospace()
                                                .size(11.5)
                                                .color(RedesignTokens::TEXT_PRIMARY()),
                                        );
                                        ui.label(
                                            egui::RichText::new(issue.matched.to_string())
                                                .size(11.5)
                                                .color(RedesignTokens::TEXT_SECONDARY()),
                                        );
                                        ui.label(
                                            egui::RichText::new(issue.expected.to_string())
                                                .size(11.5)
                                                .color(RedesignTokens::TEXT_SECONDARY()),
                                        );
                                        ui.label(
                                            egui::RichText::new(issue.missing.to_string())
                                                .size(11.5)
                                                .color(RedesignTokens::STATUS_MISSING()),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                }
            }
        });
    }

    if let MameManagerStatus::Downloading {
        version,
        downloaded,
        total,
    } = app.mame_versions.status.clone()
    {
        ui.add_space(10.0);
        let fraction = total
            .filter(|total| *total > 0)
            .map(|total| downloaded as f32 / total as f32)
            .unwrap_or(0.0);
        ui.add(
            egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                .text(trf!(
                    "Downloading MAME {}: {}",
                    version,
                    format_bytes(downloaded)
                ))
                .desired_width(ui.available_width().min(560.0)),
        );
    }
}

fn rom_folders_exist(app: &MameApp) -> bool {
    app.config
        .rom_paths
        .iter()
        .chain(app.config.rom_dirs.iter())
        .any(|path| path.is_dir())
}

fn selected_mame_matches_version(app: &MameApp, version: &str) -> bool {
    app.config
        .mame_executables
        .get(app.config.selected_mame_index)
        .is_some_and(|mame| {
            mame.version.split_whitespace().next() == Some(version)
                || mame.path.split(['/', '\\']).any(|part| part == version)
        })
}

fn best_installed_mame_version(app: &MameApp) -> String {
    app.config
        .mame_executables
        .get(app.config.selected_mame_index)
        .map(|mame| {
            let version = mame.version.split_whitespace().next().unwrap_or("unknown");
            trf!("MAME {}", version)
        })
        .unwrap_or_else(|| tr!("not selected").to_string())
}

fn rom_check_versions(app: &MameApp) -> Vec<String> {
    let mut versions: Vec<String> = if app.mame_versions.packages.is_empty() {
        fallback_packages()
            .into_iter()
            .map(|package| package.version)
            .collect()
    } else {
        app.mame_versions
            .packages
            .iter()
            .map(|package| package.version.clone())
            .collect()
    };
    versions.sort_by(|left, right| {
        let key = |version: &str| {
            let mut parts = version.split('.');
            let major = parts
                .next()
                .and_then(|p| p.parse::<u32>().ok())
                .unwrap_or(0);
            let minor = parts
                .next()
                .and_then(|p| p.parse::<u32>().ok())
                .unwrap_or(0);
            (major, minor)
        };
        key(right).cmp(&key(left))
    });
    versions
}

fn rom_check_count_label(count: usize, available: usize) -> String {
    if count >= available {
        trf!("All available ({} versions)", available)
    } else {
        trf!("Newest {} MAME versions", count)
    }
}
