//! What does not belong to one part of the application.

pub mod hash;
pub mod power;
pub mod process;
pub mod rom_files;
pub mod zip_pack;

/// The folder that holds the data folders of the user's programs.
#[cfg(not(test))]
pub fn data_root() -> Option<std::path::PathBuf> {
    dirs::data_dir()
}

/// Tests that save data must not replace the user's own.
#[cfg(test)]
pub fn data_root() -> Option<std::path::PathBuf> {
    static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let root = ROOT.get_or_init(|| tempfile::tempdir().unwrap());
    Some(root.path().to_path_buf())
}
