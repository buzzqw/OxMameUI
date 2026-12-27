//! Help for installing MAME from the package manager of the Linux distribution.

use super::super::fonts;
use super::super::tokens::RedesignTokens;
use crate::distro::Distro;
use crate::{tr, trf};
use eframe::egui;

fn distro_name(distro: Distro) -> &'static str {
    match distro {
        Distro::Debian => tr!("Debian / Ubuntu / Mint"),
        Distro::Fedora => tr!("Fedora"),
        Distro::OpenSuse => tr!("openSUSE"),
        Distro::Arch => tr!("Arch Linux / Manjaro"),
        Distro::Gentoo => tr!("Gentoo"),
    }
}

fn command_box(ui: &mut egui::Ui, distro: Distro, detected: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(distro_name(distro))
                .font(fonts::semibold(13.0))
                .color(RedesignTokens::TEXT_PRIMARY()),
        );
        if detected {
            ui.label(
                egui::RichText::new(tr!("(detected)"))
                    .size(11.5)
                    .color(RedesignTokens::ACCENT()),
            );
        }
    });
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(RedesignTokens::BG_SURFACE())
            .stroke(egui::Stroke::new(1.0_f32, RedesignTokens::BORDER()))
            .corner_radius(egui::CornerRadius::same(RedesignTokens::RADIUS_SM))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(distro.command())
                        .monospace()
                        .size(12.0)
                        .color(RedesignTokens::TEXT_PRIMARY()),
                );
            });
        if secondary_button(ui, tr!("Copy")).clicked() {
            ui.ctx().copy_text(distro.command().to_owned());
        }
    });
}

fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(
        egui::RichText::new(label)
            .font(fonts::semibold(12.0))
            .color(RedesignTokens::TEXT_PRIMARY()),
    ))
}

fn intro(ui: &mut egui::Ui) {
    ui.label(
        egui::RichText::new(tr!("Install MAME on Linux"))
            .font(fonts::bold(16.0))
            .color(RedesignTokens::TEXT_BRIGHT()),
    );
    ui.label(
        egui::RichText::new(tr!(
            "On Linux, MAME is installed with the package manager of your distribution. OxMameUI uses the MAME already installed on the computer."
        ))
        .size(12.0)
        .color(RedesignTokens::TEXT_MUTED()),
    );
}

/// Short instructions for the first-run wizard: the detected distribution when
/// it is known, otherwise the whole table.
pub fn show_detected(ui: &mut egui::Ui) {
    intro(ui);
    ui.add_space(8.0);
    match Distro::detected() {
        Some(distro) => {
            ui.label(
                egui::RichText::new(trf!("Your distribution: {}", distro_name(distro)))
                    .font(fonts::semibold(13.0))
                    .color(RedesignTokens::TEXT_PRIMARY()),
            );
            ui.add_space(4.0);
            command_box(ui, distro, false);
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tr!(
                    "Install MAME with that command, then press Look again."
                ))
                .size(12.0)
                .color(RedesignTokens::TEXT_MUTED()),
            );
        }
        None => {
            ui.label(
                egui::RichText::new(tr!(
                    "Your distribution was not recognised. Choose the command for yours:"
                ))
                .size(12.0)
                .color(RedesignTokens::TEXT_MUTED()),
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(230.0)
                .show(ui, |ui| {
                    for (index, distro) in Distro::ALL.into_iter().enumerate() {
                        if index > 0 {
                            ui.add_space(8.0);
                        }
                        command_box(ui, distro, false);
                    }
                });
        }
    }
}

/// The whole list, shown in the settings page.
pub fn show_all(ui: &mut egui::Ui) {
    intro(ui);
    ui.add_space(8.0);
    let detected = Distro::detected();
    for (index, distro) in Distro::ALL.into_iter().enumerate() {
        if index > 0 {
            ui.add_space(10.0);
        }
        command_box(ui, distro, detected == Some(distro));
    }
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(tr!(
            "After installing or updating MAME, press Refresh or reopen Settings to use the new executable."
        ))
        .size(11.5)
        .color(RedesignTokens::TEXT_FAINT()),
    );
}
