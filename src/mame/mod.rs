pub mod audit;
pub mod audit_report;
mod categories;
pub mod download_queue;
pub mod game_videos;
pub mod game_wheels;
pub mod input_ctrlr;
pub mod launch_options;
mod launcher;
pub mod mame_home;
pub mod media_packs;
mod monitor;
pub mod romset_check;
mod scanner;
pub mod session_cache;
pub mod software_catalog;
pub mod support_files;
mod verdicts;
pub mod version_manager;

pub use categories::Categories;
pub(crate) use launch_options::glsl_shader_base;
pub(crate) use launcher::VerificationSearchPaths;
pub use launcher::{launch_game_monitored, launch_software_monitored};
pub use monitor::GameExit;
pub use scanner::scan_games;

/// What a command line asked to make in one go: videos or wheel logos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BatchRequest {
    /// Set names, or empty for every game that is ready to play.
    pub games: Vec<String>,
    /// Make again what exists already.
    pub force: bool,
    /// Close the window once all has been made.
    pub quit_when_done: bool,
}
