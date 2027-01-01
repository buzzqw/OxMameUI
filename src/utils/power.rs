//! Turning the computer off.

use super::process;
use anyhow::{Context, Result, bail};
use std::process::Command;

/// Whether it is known how to do it on this system.
pub fn can_shut_down() -> bool {
    command().is_some()
}

fn command() -> Option<Command> {
    let (program, arguments): (_, &[&str]) = if cfg!(windows) {
        ("shutdown", &["/s", "/t", "0"])
    } else if cfg!(target_os = "linux") {
        // Without a password, as nobody may have a keyboard to type it.
        ("systemctl", &["--no-ask-password", "poweroff"])
    } else {
        return None;
    };
    let mut command = process::command(program);
    command.args(arguments);
    Some(command)
}

/// Ask the system to turn the computer off. It ends the programs itself.
pub fn shut_down() -> Result<()> {
    if cfg!(test) {
        bail!("not in a test");
    }
    let mut command = command().context("It is not known how to do it on this system")?;
    let output = command.output()?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        bail!("{} ({})", reason.trim(), output.status);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only what would be run: nothing may run it.
    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn shutting_down_asks_the_system() {
        let command = command().unwrap();
        let words: Vec<_> = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy())
            .collect();
        let expected = if cfg!(windows) {
            "shutdown /s /t 0"
        } else {
            "systemctl --no-ask-password poweroff"
        };
        assert_eq!(words.join(" "), expected);
        assert!(can_shut_down() && shut_down().is_err());
    }
}
