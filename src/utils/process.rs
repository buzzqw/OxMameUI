//! Starting other programs.

use std::ffi::OsStr;
use std::process::Command;

/// Show a folder in the file manager of the system.
pub fn open_folder(folder: &std::path::Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = command(program).arg(folder).spawn()?;
    // Collect it when it ends; nothing waits for the file manager.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// A command that opens no console window of its own on Windows, where MAME,
/// curl and 7-Zip are console programs.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
