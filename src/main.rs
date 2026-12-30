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
mod update_check;
mod utils;

use eframe::egui::ViewportBuilder;

const HELP: &str = "\
A frontend for MAME.

Usage: oxmameui [OPTIONS]

Options:
      --arcade          Open in arcade mode, full screen
      --game <set>      Start a game once the library is ready
  -h, --help            Show this help
  -V, --version         Show the version";

/// What the program was asked for when it was started.
#[derive(Debug, PartialEq)]
enum Request {
    Window { arcade: bool, game: Option<String> },
    Help,
    Version,
}

fn read_arguments(arguments: impl IntoIterator<Item = String>) -> Result<Request, String> {
    let mut arcade = false;
    let mut game = None;
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--arcade" => arcade = true,
            "--game" => {
                let Some(name) = arguments.next().filter(|name| !name.is_empty()) else {
                    return Err("--game needs a MAME set name".to_owned());
                };
                game = Some(name);
            }
            "-h" | "--help" => return Ok(Request::Help),
            "-V" | "--version" => return Ok(Request::Version),
            _ => return Err(argument),
        }
    }
    Ok(Request::Window { arcade, game })
}

fn main() -> eframe::Result {
    let arguments = std::env::args_os().skip(1);
    let arguments = arguments.map(|argument| argument.to_string_lossy().into_owned());
    let (arcade, game) = match read_arguments(arguments) {
        Ok(Request::Window { arcade, game }) => (arcade, game),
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
        app.request_startup_game(game);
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
        assert_eq!(
            read(&[]),
            Ok(Request::Window {
                arcade: false,
                game: None
            })
        );
        assert_eq!(
            read(&["--arcade"]),
            Ok(Request::Window {
                arcade: true,
                game: None
            })
        );
        assert_eq!(
            read(&["--game", "pacman"]),
            Ok(Request::Window {
                arcade: false,
                game: Some("pacman".to_owned())
            })
        );
        assert_eq!(
            read(&["--game", "pacman", "--arcade"]),
            Ok(Request::Window {
                arcade: true,
                game: Some("pacman".to_owned())
            })
        );
        assert_eq!(
            read(&["--game"]),
            Err("--game needs a MAME set name".to_owned())
        );
        assert_eq!(read(&["--arcade", "-h"]), Ok(Request::Help));
        assert_eq!(read(&["--version"]), Ok(Request::Version));
        assert_eq!(read(&["--arcad"]), Err("--arcad".to_owned()));
    }
}
