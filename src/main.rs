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
      --make-videos [SET...]
                        Make the demo video of every ready game, or of these sets
      --make-wheels [SET...]
                        Make the wheel logo of every ready game, or of these sets
      --force           Make videos again even if they already exist, or the
                        wheel logos that OxMameUI made before
      --quit-when-done  Close the window when all has been made
  -h, --help            Show this help
  -V, --version         Show the version";

/// What the program was asked for when it was started.
#[derive(Debug, PartialEq)]
enum Request {
    Window {
        arcade: bool,
        game: Option<String>,
        videos: Option<crate::mame::BatchRequest>,
        wheels: Option<crate::mame::BatchRequest>,
    },
    Help,
    Version,
}

fn read_arguments(arguments: impl IntoIterator<Item = String>) -> Result<Request, String> {
    let mut arcade = false;
    let mut game = None;
    let mut make_videos = false;
    let mut make_wheels = false;
    let mut force = false;
    let mut quit_when_done = false;
    let mut sets = Vec::new();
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
            "--make-videos" => make_videos = true,
            "--make-wheels" => make_wheels = true,
            "--force" => force = true,
            "--quit-when-done" => quit_when_done = true,
            "-h" | "--help" => return Ok(Request::Help),
            "-V" | "--version" => return Ok(Request::Version),
            _ if !argument.starts_with('-') => sets.push(argument),
            _ => return Err(argument),
        }
    }
    if make_videos && make_wheels {
        return Err("--make-videos and --make-wheels cannot be used together".to_owned());
    }
    if !make_videos && !make_wheels {
        let needy = if force {
            Some("--force")
        } else if quit_when_done {
            Some("--quit-when-done")
        } else {
            sets.first().map(String::as_str)
        };
        if let Some(needy) = needy {
            return Err(format!("{needy} needs --make-videos or --make-wheels"));
        }
    }
    let batch = crate::mame::BatchRequest {
        games: sets,
        force,
        quit_when_done,
    };
    let (videos, wheels) = if make_wheels {
        (None, Some(batch))
    } else {
        (make_videos.then_some(batch), None)
    };
    Ok(Request::Window {
        arcade,
        game,
        videos,
        wheels,
    })
}

fn main() -> eframe::Result {
    let arguments = std::env::args_os().skip(1);
    let arguments = arguments.map(|argument| argument.to_string_lossy().into_owned());
    let (arcade, game, videos, wheels) = match read_arguments(arguments) {
        Ok(Request::Window {
            arcade,
            game,
            videos,
            wheels,
        }) => (arcade, game, videos, wheels),
        Ok(Request::Help) => {
            println!("{HELP}");
            return Ok(());
        }
        Ok(Request::Version) => {
            println!("OxMameUI {}", env!("OXMAMEUI_VERSION"));
            return Ok(());
        }
        Err(argument) => {
            if argument.contains(' ') {
                eprintln!("{argument}\n\n{HELP}");
            } else {
                eprintln!("Unknown option: {argument}\n\n{HELP}");
            }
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
        app.request_startup_videos(videos);
        app.request_startup_wheels(wheels);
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
                game: None,
                videos: None,
                wheels: None
            })
        );
        assert_eq!(
            read(&["--arcade"]),
            Ok(Request::Window {
                arcade: true,
                game: None,
                videos: None,
                wheels: None
            })
        );
        assert_eq!(
            read(&["--game", "pacman"]),
            Ok(Request::Window {
                arcade: false,
                game: Some("pacman".to_owned()),
                videos: None,
                wheels: None
            })
        );
        assert_eq!(
            read(&["--game", "pacman", "--arcade"]),
            Ok(Request::Window {
                arcade: true,
                game: Some("pacman".to_owned()),
                videos: None,
                wheels: None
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

    #[test]
    fn video_options_are_parsed_and_checked() {
        use crate::mame::BatchRequest;
        let videos = |games: &[&str], force, quit_when_done| {
            Ok(Request::Window {
                arcade: false,
                game: None,
                videos: Some(BatchRequest {
                    games: games.iter().map(|name| (*name).to_owned()).collect(),
                    force,
                    quit_when_done,
                }),
                wheels: None,
            })
        };
        assert_eq!(read(&["--make-videos"]), videos(&[], false, false));
        assert_eq!(
            read(&[
                "--make-videos",
                "pacman",
                "galaga",
                "--force",
                "--quit-when-done"
            ]),
            videos(&["pacman", "galaga"], true, true)
        );
        assert_eq!(
            read(&["--make-videos", "--quit-when-done"]),
            videos(&[], false, true)
        );
        assert_eq!(
            read(&["--force"]),
            Err("--force needs --make-videos or --make-wheels".to_owned())
        );
        assert_eq!(
            read(&["--quit-when-done"]),
            Err("--quit-when-done needs --make-videos or --make-wheels".to_owned())
        );
        assert_eq!(
            read(&["pacman"]),
            Err("pacman needs --make-videos or --make-wheels".to_owned())
        );
    }

    #[test]
    fn wheel_options_are_parsed_and_checked() {
        assert_eq!(
            read(&["--make-wheels", "pacman", "--force", "--quit-when-done"]),
            Ok(Request::Window {
                arcade: false,
                game: None,
                videos: None,
                wheels: Some(crate::mame::BatchRequest {
                    games: vec!["pacman".to_owned()],
                    force: true,
                    quit_when_done: true,
                }),
            })
        );
        assert!(read(&["--make-wheels", "--make-videos"]).is_err());
    }
}
