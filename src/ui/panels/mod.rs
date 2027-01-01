//! Parts of the interface that keep something in memory.

pub mod ambience;
pub mod artwork_loader;
pub mod game_index_manager;
pub mod history_panel;
pub mod icon_cache;
pub mod software_browser;
pub mod video_player;

pub use game_index_manager::GameIndexManager;
pub use history_panel::HistoryPanel;
pub use icon_cache::IconCache;
pub use software_browser::SoftwareBrowser;
