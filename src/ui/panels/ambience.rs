//! The sound of an arcade, chosen by the user, behind arcade mode.

use crate::models::ArcadeSettings;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// One program plays the sound for as long as it is wanted.
#[derive(Default)]
pub struct Ambience {
    playing: Option<Playing>,
}

struct Playing {
    file: PathBuf,
    volume: u32,
    /// Stays here after it has ended by itself, so that a file that cannot be
    /// played is not tried again and again.
    program: Option<Child>,
}

/// What should be heard now. Not during a game or behind another window.
pub fn wanted(
    arcade: &ArcadeSettings,
    in_arcade_mode: bool,
    playing_a_game: bool,
    focused: bool,
) -> Option<(&Path, u32)> {
    let file = arcade.ambience.as_deref()?;
    let volume = arcade.ambience_volume.min(100);
    (in_arcade_mode && !playing_a_game && focused && volume > 0).then_some((file, volume))
}

impl Ambience {
    /// To be called after each pass.
    pub fn update(
        &mut self,
        wanted: Option<(&Path, u32)>,
        command: impl FnOnce(&Path, u32) -> Option<Command>,
    ) {
        let now = (self.playing.as_ref()).map(|playing| (playing.file.as_path(), playing.volume));
        if now == wanted {
            return;
        }
        self.playing = wanted.map(|(file, volume)| Playing {
            file: file.to_owned(),
            volume,
            program: command(file, volume).and_then(|mut command| {
                command
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok()
            }),
        });
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        if let Some(program) = &mut self.program {
            let _ = program.kill();
            let _ = program.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambience_is_heard_only_in_arcade_mode() {
        let mut arcade = ArcadeSettings::default();
        assert_eq!(wanted(&arcade, true, false, true), None);
        arcade.ambience = Some("arcade.ogg".into());
        let heard = Some((Path::new("arcade.ogg"), 30));
        assert_eq!(wanted(&arcade, true, false, true), heard);
        assert_eq!(wanted(&arcade, false, false, true), None);
        assert_eq!(wanted(&arcade, true, true, true), None);
        assert_eq!(wanted(&arcade, true, false, false), None);
        arcade.ambience_volume = 0;
        assert_eq!(wanted(&arcade, true, false, true), None);
    }

    #[cfg(unix)]
    #[test]
    fn one_program_plays_until_it_is_not_wanted() {
        let mut ambience = Ambience::default();
        let mut starts = 0;
        let file = Path::new("arcade.ogg");
        for _ in 0..3 {
            ambience.update(Some((file, 30)), |_, _| {
                starts += 1;
                let mut command = Command::new("sleep");
                command.arg("60");
                Some(command)
            });
        }
        assert_eq!(starts, 1);
        let playing = ambience.playing.as_mut().unwrap();
        let program = playing.program.as_mut().unwrap();
        assert!(program.try_wait().unwrap().is_none());
        let process = format!("/proc/{}", program.id());
        ambience.update(None, |_, _| unreachable!());
        assert!(ambience.playing.is_none() && !Path::new(&process).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_played_is_tried_once() {
        let mut ambience = Ambience::default();
        let mut starts = 0;
        for file in ["lost.ogg", "other.ogg"] {
            for _ in 0..10 {
                ambience.update(Some((Path::new(file), 30)), |_, _| {
                    starts += 1;
                    Some(Command::new("false"))
                });
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        assert_eq!(starts, 2);
    }
}
