// A release build on Windows is a window, without a console beside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// MAME writes its names in capitals, and so do the types named after them.
#![allow(clippy::upper_case_acronyms)]

mod app;
mod config;
mod distro;
mod i18n;
mod mame;
mod models;
#[cfg(test)]
mod testing;
mod ui;
mod utils;

use eframe::egui::ViewportBuilder;

const HELP: &str = "\
A frontend for MAME.

Usage: oxmameui [OPTIONS]

Options:
      --arcade   Open in arcade mode, full screen
  -h, --help     Show this help
  -V, --version  Show the version";

/// What the program was asked for when it was started.
#[derive(Debug, PartialEq)]
enum Request {
    Window { arcade: bool },
    Help,
    Version,
}

fn read_arguments(arguments: impl IntoIterator<Item = String>) -> Result<Request, String> {
    let mut arcade = false;
    for argument in arguments {
        match argument.as_str() {
            "--arcade" => arcade = true,
            "-h" | "--help" => return Ok(Request::Help),
            "-V" | "--version" => return Ok(Request::Version),
            _ => return Err(argument),
        }
    }
    Ok(Request::Window { arcade })
}

fn main() -> eframe::Result {
    let arguments = std::env::args_os().skip(1);
    let arguments = arguments.map(|argument| argument.to_string_lossy().into_owned());
    let arcade = match read_arguments(arguments) {
        Ok(Request::Window { arcade }) => arcade,
        Ok(Request::Help) => {
            println!("{HELP}");
            return Ok(());
        }
        Ok(Request::Version) => {
            println!("OxMameUI {}", env!("OXMAMEUI_VERSION"));
            return Ok(());
        }
        Err(argument) => {
            eprintln!("Unknown option: {argument}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    let window = ViewportBuilder::default()
        // The name of oxmameui.desktop, which gives the window its icon on
        // Wayland.
        .with_app_id("oxmameui")
        .with_inner_size([1200.0, 800.0]);
    let options = eframe::NativeOptions {
        viewport: window,
        ..Default::default()
    };
    let start: eframe::AppCreator = Box::new(move |context| {
        let mut app = app::MameApp::new(context);
        app.redesign_shell.state.arcade_wanted |= arcade;
        Ok(Box::new(app))
    });
    eframe::run_native("OxMameUI", options, start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Request, String> {
        read_arguments(arguments.iter().map(ToString::to_string))
    }

    #[test]
    fn arguments_choose_how_to_start() {
        assert_eq!(read(&[]), Ok(Request::Window { arcade: false }));
        assert_eq!(read(&["--arcade"]), Ok(Request::Window { arcade: true }));
        assert_eq!(read(&["--arcade", "-h"]), Ok(Request::Help));
        assert_eq!(read(&["--version"]), Ok(Request::Version));
        assert_eq!(read(&["--arcad"]), Err("--arcad".to_owned()));
    }
}
