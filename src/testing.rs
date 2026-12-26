//! What several tests need.

use std::path::Path;

/// Make a script that can be started.
///
/// Another program writes the file. Had this one written it, a process that
/// another test starts at the same moment could still hold it open, and Linux
/// does not start a file that is open for writing ("Text file busy").
#[cfg(unix)]
pub(crate) fn write_executable_script(path: &Path, contents: &str) {
    let made = std::process::Command::new("sh")
        .args(["-c", r#"printf %s "$2" >"$1" && chmod +x "$1""#, "sh"])
        .args([path.as_os_str(), contents.as_ref()])
        .status();
    assert!(made.unwrap().success(), "{}", path.display());
}

/// A working parent set whose ROMs are present.
pub(crate) fn game(name: &str, title: &str, maker: &str, year: &str) -> crate::models::Game {
    crate::models::Game {
        name: name.to_owned(),
        description: title.to_owned(),
        manufacturer: maker.to_owned(),
        year: year.to_owned(),
        driver_status: "good".to_owned(),
        status: crate::models::RomStatus::Available,
        ..Default::default()
    }
}
