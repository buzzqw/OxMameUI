//! The full-window interface.

pub(crate) mod fonts;
mod shell;
mod state;
pub mod tokens;
mod topbar;
mod views;

pub(crate) use state::RedesignScreen;
#[cfg(test)]
pub(crate) use state::{RedesignNavTab, RedesignState};
#[cfg(test)]
pub(crate) use views::library as test_library;
#[cfg(test)]
pub(crate) fn test_settings_section_defaults() -> state::SettingsSection {
    state::SettingsSection::Defaults
}
pub(crate) use views::library::ready_to_play;
pub(crate) mod widgets;

pub use shell::RedesignShell;
