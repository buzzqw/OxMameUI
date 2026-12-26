//! Runs a game and tells how it ended.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

/// How often to look whether the game has ended.
const PACE: Duration = Duration::from_millis(100);

/// The last words of MAME that are kept to find the reason of a failure.
const KEPT: usize = 8 << 10;

/// What was read of MAME's messages is thrown away from this size on.
const LARGEST_LOG: u64 = 1 << 20;

/// A reason must fit in a notification.
const LONGEST_REASON: usize = 300;

/// How a game ended.
#[derive(Debug)]
pub struct GameExit {
    pub rom_name: String,
    pub play_time: Duration,
    /// Why MAME could not run the game; nothing if it could.
    pub failure: Option<String>,
}

/// Start `command`. When the game ends, `on_exit` is called on another thread,
/// so the time played is right even if the window is asleep.
pub fn start_monitored(
    mut command: Command,
    rom_name: &str,
    on_exit: impl FnOnce(GameExit) + Send + 'static,
) -> std::io::Result<()> {
    let mut log = match ErrorLog::attach(&mut command, &std::env::temp_dir()) {
        Ok(log) => Some(log),
        // The game matters more than its messages.
        Err(error) => {
            eprintln!("The messages of MAME are not kept: {error}");
            None
        }
    };
    let mut game = command.spawn()?;
    let started = Instant::now();
    let rom_name = rom_name.to_owned();
    std::thread::spawn(move || {
        let mut read_log = || {
            if let Some(log) = &mut log {
                log.read_on(&mut std::io::stderr());
            }
        };
        let end = loop {
            match game.try_wait() {
                Ok(None) => {
                    read_log();
                    std::thread::sleep(PACE);
                }
                Ok(Some(status)) => break Ok(status),
                Err(error) => {
                    let _ = game.kill();
                    break Err(error);
                }
            }
        };
        let play_time = started.elapsed();
        read_log();
        let last_words = log.map(|log| String::from_utf8_lossy(&log.end).into_owned());
        on_exit(GameExit {
            rom_name,
            play_time,
            failure: failure(&end, &last_words.unwrap_or_default()),
        });
    });
    Ok(())
}

/// Why a game ended badly, in MAME's own words if there are any.
fn failure(end: &std::io::Result<ExitStatus>, last_words: &str) -> Option<String> {
    let what = match end {
        Ok(status) if status.success() => return None,
        Ok(status) => status.code().map_or_else(
            || format!("MAME was terminated ({status})"),
            |code| format!("MAME exited with code {code}"),
        ),
        Err(error) => format!("Could not wait for MAME: {error}"),
    };
    Some(match reason(last_words) {
        Some(reason) => format!("{what}: {reason}"),
        None => what,
    })
}

/// The line that says what went wrong. Warnings come before it, so it is the
/// last one that calls itself an error. For an unknown game there is no such
/// line: the first says so, and similar names follow.
fn reason(last_words: &str) -> Option<String> {
    let is_error = |line: &&str| {
        let line = line.to_ascii_lowercase();
        line.starts_with("error") || line.starts_with("fatal error")
    };
    let mut lines = last_words
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.clone().next()?;
    let line = lines.rfind(is_error).unwrap_or(first);
    Some(line.chars().take(LONGEST_REASON).collect())
}

/// The file that MAME writes its messages to.
///
/// With a pipe, MAME would be killed at its next message once OxMameUI is
/// closed. A file does not need anyone who reads it.
struct ErrorLog {
    file: File,
    /// How much of the file was read.
    read: u64,
    /// The last that was read.
    end: Vec<u8>,
    /// Where the file is, as long as it has a name. It goes with this, and
    /// after `file`, since Windows keeps the names of open files.
    _path: Option<tempfile::TempPath>,
}

impl ErrorLog {
    fn attach(command: &mut Command, folder: &Path) -> std::io::Result<Self> {
        let made = tempfile::Builder::new()
            .prefix("oxmameui-")
            .suffix(".log")
            // MAME goes on at the end when the file is made shorter.
            .append(true)
            .tempfile_in(folder)?;
        // Opened again, so that reading does not move the place MAME writes at.
        let file = made.reopen()?;
        let (for_mame, path) = made.into_parts();
        command.stderr(for_mame);
        Ok(Self {
            file,
            read: 0,
            end: Vec::new(),
            // Without a name nothing stays behind, even after a crash.
            _path: (!cfg!(unix)).then_some(path),
        })
    }

    /// Read what is new, and repeat it on `echo`.
    fn read_on(&mut self, echo: &mut impl Write) {
        let mut part = [0; 16 << 10];
        loop {
            match self.file.read(&mut part) {
                Ok(0) => break,
                Ok(length) => {
                    // No matter if nobody can see it.
                    let _ = echo.write_all(&part[..length]);
                    self.read += length as u64;
                    self.end.extend_from_slice(&part[..length]);
                    self.end.drain(..self.end.len().saturating_sub(KEPT));
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
        if self.read >= LARGEST_LOG && self.file.set_len(0).is_ok() && self.file.rewind().is_ok() {
            self.read = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_line_that_explains_the_failure() {
        // As MAME 0.289 writes them.
        let missing = "Warning: -video none doesn't make much sense without -seconds_to_run\n\
            pm1_prg1.6e NOT FOUND (tried in puckman)\n\
            Fatal error: Required files are missing, the machine cannot be run.\n";
        let unknown = "\nUnknown system 'pacmn'\n\n\
            \"pacmn\" approximately matches the following\n\
            supported machines (best match first):\n\n\
            terrorf           Terror Force           (Sample, 1987)\n";
        for (words, line) in [
            (
                missing,
                "Fatal error: Required files are missing, the machine cannot be run.",
            ),
            (unknown, "Unknown system 'pacmn'"),
            ("Error: unknown option: -x\n", "Error: unknown option: -x"),
        ] {
            assert_eq!(reason(words).as_deref(), Some(line));
        }
        assert_eq!(reason(" \n\n"), None);
        assert_eq!(
            reason(&"è".repeat(900)).unwrap().chars().count(),
            LONGEST_REASON
        );
    }

    #[test]
    fn the_log_is_read_to_the_end_and_stays_small() {
        let folder = tempfile::tempdir().unwrap();
        let mut command = Command::new("mame");
        let mut log = ErrorLog::attach(&mut command, folder.path()).unwrap();
        if cfg!(unix) {
            assert_eq!(folder.path().read_dir().unwrap().count(), 0);
        }
        // Write where MAME would, without starting anything.
        let made = tempfile::Builder::new().append(true).tempfile().unwrap();
        log.file = made.reopen().unwrap();
        let mut mame = made.as_file();

        let mut seen = Vec::new();
        let mut written = Vec::new();
        for round in 0..9_u8 {
            let part = vec![b'a' + round; 300 << 10];
            mame.write_all(&part).unwrap();
            written.extend(part);
            log.read_on(&mut seen);
            assert!(log.file.metadata().unwrap().len() < 2 * LARGEST_LOG);
        }
        mame.write_all(b"\nError: the last\n").unwrap();
        written.extend(b"\nError: the last\n");
        log.read_on(&mut seen);
        assert!(seen == written, "all is repeated in order");
        assert_eq!(log.end.len(), KEPT);
        assert!(log.end.ends_with(b"\nError: the last\n"));
    }

    #[cfg(unix)]
    mod with_a_program {
        use super::*;
        use crate::testing::write_executable_script;
        use std::sync::mpsc::channel;

        fn run(script: &str) -> GameExit {
            let folder = tempfile::tempdir().unwrap();
            let program = folder.path().join("mame");
            write_executable_script(&program, &format!("#!/bin/sh\n{script}\n"));
            let (sender, end) = channel();
            let on_exit = move |exit| sender.send(exit).unwrap();
            start_monitored(Command::new(&program), "pacman", on_exit).unwrap();
            end.recv_timeout(Duration::from_secs(30)).unwrap()
        }

        #[test]
        fn a_game_tells_how_long_it_ran_and_why_it_failed() {
            let exit = run("sleep 0.2; echo 'Warning: no matter' >&2");
            assert_eq!((exit.rom_name.as_str(), exit.failure), ("pacman", None));
            assert!(exit.play_time >= Duration::from_millis(200));

            let failure = run("echo 'Error: unknown option: -x' >&2; exit 6").failure;
            let expected = "MAME exited with code 6: Error: unknown option: -x";
            assert_eq!(failure.as_deref(), Some(expected));
            let silent = run("exit 3").failure;
            assert_eq!(silent.as_deref(), Some("MAME exited with code 3"));
            assert!(run("kill -9 $$").failure.unwrap().contains("terminated"));
        }

        #[test]
        fn a_game_goes_on_when_nobody_reads_its_messages() {
            let folder = tempfile::tempdir().unwrap();
            let program = folder.path().join("mame");
            write_executable_script(
                &program,
                "#!/bin/sh\nsleep 0.3\necho late >&2\ntouch \"${0%/*}/went-on\"\n",
            );
            let mut command = Command::new(&program);
            let log = ErrorLog::attach(&mut command, folder.path()).unwrap();
            let mut game = command.spawn().unwrap();
            drop(log);
            assert!(game.wait().unwrap().success());
            assert!(folder.path().join("went-on").exists());
        }
    }
}
