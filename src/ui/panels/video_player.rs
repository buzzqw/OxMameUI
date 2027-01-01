//! The short video of a game, played where its snapshot is shown.
//!
//! ffmpeg or mpv, whichever is installed, decodes it and hands the pictures
//! over one by one; ffplay or mpv plays the sound. There is one video at a
//! time, and it ends as soon as nobody asks for it.

use crate::models::{AppConfig, Game};
use crate::utils::process;
use eframe::egui::{self, Color32, ColorImage, TextureHandle};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const ENDINGS: [&str; 8] = ["mp4", "mkv", "webm", "avi", "m4v", "mov", "flv", "mpg"];

const PICTURES_PER_SECOND: u32 = 30;

/// Smaller than most screens, but these videos are smaller still. Pixels that
/// are not square are made so first.
const FILTER: &str = "fps=30,scale='trunc(iw*sar/2)*2':ih,\
    scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease,setsar=1";

/// A picture not taken for so long means that the window is not drawn.
const PATIENCE: Duration = Duration::from_secs(1);

/// The programs that are installed.
#[derive(Debug, Clone, Default)]
struct Tools {
    ffmpeg: Option<PathBuf>,
    ffplay: Option<PathBuf>,
    mpv: Option<PathBuf>,
}

impl Tools {
    fn find() -> Self {
        let folders = std::env::var_os("PATH").unwrap_or_default();
        let find = |name: &str| {
            let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            std::env::split_paths(&folders)
                .map(|folder| folder.join(&name))
                .find(|path| path.is_file())
        };
        Self {
            ffmpeg: find("ffmpeg"),
            ffplay: find("ffplay"),
            mpv: find("mpv"),
        }
    }

    /// Writes the pictures of a video to its output.
    fn pictures(&self, video: &Path) -> Option<Command> {
        if let Some(ffmpeg) = &self.ffmpeg {
            let mut command = process::command(ffmpeg);
            command
                .args(["-v", "error", "-nostdin", "-protocol_whitelist", "file"])
                .arg("-i")
                .arg(video)
                .args(["-an", "-sn", "-vf", FILTER])
                .args(["-f", "image2pipe", "-c:v", "ppm", "-"]);
            return Some(command);
        }
        let mut command = process::command(self.mpv.as_ref()?);
        command
            .args(["--no-config", "--really-quiet", "--ytdl=no"])
            .args(["--no-audio", "--no-sub"])
            .arg(format!("--vf=lavfi=[{FILTER}]"))
            .args(["--of=image2pipe", "--ovc=ppm", "--o=-", "--"])
            .arg(video);
        Some(command)
    }

    /// Plays the sound of a file, once or again and again.
    fn sound(&self, file: &Path, volume: u32, endless: bool) -> Option<Command> {
        if let Some(ffplay) = &self.ffplay {
            let mut command = process::command(ffplay);
            command
                .args(["-v", "error", "-nodisp", "-vn", "-sn", "-autoexit"])
                .args(["-loop", if endless { "0" } else { "1" }])
                .args(["-volume", &volume.to_string()])
                .args(["-protocol_whitelist", "file", "-i"])
                .arg(file);
            return Some(command);
        }
        let mut command = process::command(self.mpv.as_ref()?);
        command
            .args(["--no-config", "--really-quiet", "--ytdl=no"])
            .args([
                "--no-video",
                if endless {
                    "--loop-file=inf"
                } else {
                    "--loop-file=no"
                },
            ])
            .arg(format!("--volume={volume}"))
            .arg("--")
            .arg(file);
        Some(command)
    }
}

/// Whether a program that can play videos is installed.
pub fn can_play() -> bool {
    let tools = Tools::find();
    tools.ffmpeg.is_some() || tools.mpv.is_some()
}

/// Whether a program that can play sounds is installed.
pub fn can_play_sound() -> bool {
    let tools = Tools::find();
    tools.ffplay.is_some() || tools.mpv.is_some()
}

/// Plays a sound until it is ended.
pub fn endless_sound(file: &Path, volume: u32) -> Option<Command> {
    Tools::find().sound(file, volume, true)
}

/// The ffmpeg that is installed.
pub fn ffmpeg() -> Option<PathBuf> {
    Tools::find().ffmpeg
}

#[derive(Default)]
pub struct VideoPlayer {
    chosen: Option<Chosen>,
    /// Somebody wanted a video in this pass.
    asked: bool,
}

/// The game whose video is wanted.
struct Chosen {
    folder: PathBuf,
    game: String,
    volume: Option<u32>,
    since: f64,
    playback: Option<Playback>,
    texture: Option<TextureHandle>,
    /// There is no video, or none that can be played.
    is_absent: bool,
}

impl VideoPlayer {
    /// The picture of the video to show now, if there is one. The version of a
    /// game without a video has that of the game it comes from.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        game: &Game,
        config: &AppConfig,
    ) -> Option<TextureHandle> {
        let folder = config.video_path.as_ref()?;
        let volume = config.preferences.heard_volume();
        let (now, focused) = ctx.input(|input| (input.time, input.focused));
        if !focused {
            return None;
        }
        self.asked = true;
        let same = |chosen: &Chosen| {
            chosen.game == game.name && chosen.folder == *folder && chosen.volume == volume
        };
        if !self.chosen.as_ref().is_some_and(same) {
            self.chosen = None;
        }
        let chosen = self.chosen.get_or_insert_with(|| Chosen {
            folder: folder.clone(),
            game: game.name.clone(),
            volume,
            since: now,
            playback: None,
            texture: None,
            is_absent: false,
        });
        if chosen.is_absent {
            return None;
        }
        let Some(playback) = &chosen.playback else {
            let wait = config.preferences.video_delay.seconds() - (now - chosen.since);
            if wait > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(wait));
            } else {
                let names = std::iter::once(game.name.as_str()).chain(game.parent.as_deref());
                let files = names
                    .flat_map(|name| ENDINGS.map(|ending| folder.join(format!("{name}.{ending}"))))
                    .collect();
                chosen.playback = Some(Playback::start(ctx, files, volume, Tools::find));
            }
            return None;
        };
        let (image, end) = {
            let mut stage = playback.0.stage();
            (stage.picture.take(), stage.end)
        };
        if let Some((image, _)) = image {
            match &mut chosen.texture {
                Some(texture) => texture.set(image, Default::default()),
                None => chosen.texture = Some(ctx.load_texture("video", image, Default::default())),
            }
        }
        if let Some(end) = end {
            chosen.playback = None;
            chosen.texture = None;
            chosen.is_absent = end == End::Absent;
            chosen.since = now;
            ctx.request_repaint();
        }
        chosen.texture.clone()
    }

    /// There are new videos: one may be of a game that had none.
    pub fn look_again(&mut self) {
        self.chosen = None;
    }

    /// To be called after each pass: a video nobody asked for ends.
    pub fn end_pass(&mut self) {
        if !std::mem::take(&mut self.asked) {
            self.chosen = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Absent,
    /// The window was not drawn, so the video starts again when it is.
    Unwatched,
}

/// A video being played by a thread of its own. It ends when this is dropped.
struct Playback(Arc<Theatre>);

#[derive(Default)]
struct Theatre {
    stage: Mutex<Stage>,
    programs: Mutex<Vec<Child>>,
    closed: AtomicBool,
}

#[derive(Default)]
struct Stage {
    /// The newest picture, and since when none was taken.
    picture: Option<(ColorImage, Instant)>,
    end: Option<End>,
}

impl Playback {
    fn start(
        ctx: &egui::Context,
        files: Vec<PathBuf>,
        volume: Option<u32>,
        tools: impl FnOnce() -> Tools + Send + 'static,
    ) -> Self {
        let theatre = Arc::new(Theatre::default());
        let (its, ctx) = (Arc::clone(&theatre), ctx.clone());
        std::thread::spawn(move || {
            let file = files.into_iter().find(|file| file.is_file());
            let end = file.map_or(End::Absent, |file| its.play(&ctx, &file, volume, &tools()));
            its.stage().end = Some(end);
            ctx.request_repaint();
        });
        Self(theatre)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        // Under the lock, so that no program is started after this.
        let mut programs = self.0.programs();
        self.0.closed.store(true, Ordering::Relaxed);
        for program in programs.iter_mut() {
            let _ = program.kill();
        }
    }
}

impl Theatre {
    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn programs(&self) -> MutexGuard<'_, Vec<Child>> {
        self.programs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    fn run(&self, mut command: Command) -> Option<ChildStdout> {
        let mut programs = self.programs();
        if self.is_closed() {
            return None;
        }
        let mut program = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let output = program.stdout.take();
        programs.push(program);
        output
    }

    fn end_programs(&self) {
        for mut program in self.programs().drain(..) {
            let _ = program.kill();
            let _ = program.wait();
        }
    }

    /// Play a video again and again.
    fn play(&self, ctx: &egui::Context, video: &Path, volume: Option<u32>, tools: &Tools) -> End {
        loop {
            let started = Instant::now();
            let end = self.play_once(ctx, video, volume, tools);
            self.end_programs();
            if let Some(end) = end {
                return end;
            }
            if self.is_closed() {
                return End::Unwatched;
            }
            // Do not start programs without pause for a video of one picture.
            std::thread::sleep(PATIENCE.saturating_sub(started.elapsed()));
        }
    }

    /// `None` when the video came to its end.
    fn play_once(
        &self,
        ctx: &egui::Context,
        video: &Path,
        volume: Option<u32>,
        tools: &Tools,
    ) -> Option<End> {
        let pictures = tools
            .pictures(video)
            .and_then(|command| self.run(command))
            .map(BufReader::new);
        let Some(mut pictures) = pictures else {
            return Some(End::Absent);
        };
        let mut started = None;
        let mut count = 0;
        while let Some(picture) = read_picture(&mut pictures) {
            let started = *started.get_or_insert_with(|| {
                if let Some(command) = volume.and_then(|it| tools.sound(video, it, false)) {
                    // What it writes is of no interest.
                    drop(self.run(command));
                }
                Instant::now()
            });
            let due = started + Duration::from_secs(1) * count / PICTURES_PER_SECOND;
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            count += 1;
            if self.is_closed() {
                return Some(End::Unwatched);
            }
            {
                let mut stage = self.stage();
                let since = match &stage.picture {
                    Some((_, since)) => *since,
                    None => Instant::now(),
                };
                if since.elapsed() > PATIENCE {
                    return Some(End::Unwatched);
                }
                stage.picture = Some((picture, since));
            }
            ctx.request_repaint();
        }
        (count == 0).then_some(End::Absent)
    }
}

/// The next picture in the PPM format: `P6`, width, height and the highest
/// value as text, one blank, then three bytes for each pixel.
fn read_picture(from: &mut impl BufRead) -> Option<ColorImage> {
    let mut word = || {
        let mut word = String::new();
        loop {
            let mut byte = [0];
            from.read_exact(&mut byte).ok()?;
            match byte[0] {
                blank if blank.is_ascii_whitespace() => break,
                _ if word.len() > 8 => return None,
                letter => word.push(char::from(letter)),
            }
        }
        Some(word)
    };
    if word()? != "P6" {
        return None;
    }
    let mut size = || {
        word()?
            .parse()
            .ok()
            .filter(|size| (1..=4096).contains(size))
    };
    let size: [usize; 2] = [size()?, size()?];
    if word()? != "255" {
        return None;
    }
    let mut bytes = vec![0; size[0] * size[1] * 3];
    from.read_exact(&mut bytes).ok()?;
    let pixels = bytes.as_chunks::<3>().0.iter();
    let pixels = pixels.map(|&[r, g, b]| Color32::from_rgb(r, g, b));
    Some(ColorImage::new(size, pixels.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize) -> Vec<u8> {
        let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
        file.extend(std::iter::repeat_n([10, 20, 30], width * height).flatten());
        file
    }

    #[test]
    fn pictures_are_read_one_after_the_other() {
        let mut file = picture(4, 3);
        file.extend(picture(2, 1));
        file.extend(&picture(9, 9)[..50]);
        let mut file = file.as_slice();
        let first = read_picture(&mut file).unwrap();
        assert_eq!(first.size, [4, 3]);
        assert_eq!(first.pixels[11], Color32::from_rgb(10, 20, 30));
        assert_eq!(read_picture(&mut file).unwrap().size, [2, 1]);
        assert!(read_picture(&mut file).is_none());
        for wrong in [
            "",
            "P5\n1 1\n255\n...",
            "P6\n0 1\n255\n",
            "P6\n99999 9\n255\n",
        ] {
            assert!(read_picture(&mut wrong.as_bytes()).is_none(), "{wrong}");
        }
    }

    #[test]
    fn sound_is_played_as_loud_as_wanted() {
        let arguments = |tools: Tools, endless| {
            let command = tools.sound(Path::new("a.mp4"), 35, endless).unwrap();
            let words = command.get_args().map(|it| it.to_string_lossy());
            words.collect::<Vec<_>>().join(" ")
        };
        let ffplay = Tools {
            ffplay: Some("ffplay".into()),
            ..Tools::default()
        };
        let mpv = Tools {
            mpv: Some("mpv".into()),
            ..Tools::default()
        };
        assert!(arguments(ffplay.clone(), false).contains("-loop 1 -volume 35 "));
        assert!(arguments(ffplay, true).contains("-loop 0 -volume 35 "));
        assert!(arguments(mpv.clone(), false).contains("--loop-file=no --volume=35 "));
        assert!(arguments(mpv, true).contains("--loop-file=inf --volume=35 "));
    }

    #[cfg(unix)]
    mod with_a_program {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        /// Stands in for ffmpeg: ten pictures, then it waits to be ended.
        fn program(folder: &Path, then: &str) -> Tools {
            std::fs::write(folder.join("picture"), picture(4, 3)).unwrap();
            let path = folder.join("program");
            let script = format!(
                "#!/bin/sh\ncd '{}'\necho $$ >> started\nfor i in 1 2 3 4 5 6 7 8 9 10; do cat picture; done\n{then}\n",
                folder.display()
            );
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            Tools {
                ffmpeg: Some(path),
                ..Tools::default()
            }
        }

        fn wait_for<T>(mut what: impl FnMut() -> Option<T>) -> T {
            let started = Instant::now();
            loop {
                if let Some(found) = what() {
                    return found;
                }
                assert!(started.elapsed() < Duration::from_secs(20), "too slow");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn start(folder: &Path, then: &str) -> Playback {
            let tools = program(folder, then);
            let video = folder.join("pacman.mkv");
            std::fs::write(&video, "").unwrap();
            let files = vec![folder.join("pacman.mp4"), video];
            Playback::start(&egui::Context::default(), files, None, move || tools)
        }

        #[test]
        fn a_video_is_shown_and_its_program_ends_with_it() {
            let folder = tempfile::tempdir().unwrap();
            let playback = start(folder.path(), "exec sleep 60");
            let image = wait_for(|| playback.0.stage().picture.take());
            assert_eq!(image.0.size, [4, 3]);
            let theatre = Arc::clone(&playback.0);
            drop(playback);
            wait_for(|| theatre.stage().end);
            assert!(theatre.programs().is_empty());
        }

        #[test]
        fn a_video_starts_again_while_it_is_watched() {
            let folder = tempfile::tempdir().unwrap();
            let playback = start(folder.path(), "exit 0");
            wait_for(|| {
                playback.0.stage().picture = None;
                let started = std::fs::read_to_string(folder.path().join("started")).ok()?;
                (started.lines().count() == 2).then_some(())
            });
            assert_eq!(playback.0.stage().end, None);
        }

        #[test]
        fn a_video_nobody_watches_ends() {
            let folder = tempfile::tempdir().unwrap();
            let endless = "while cat picture; do sleep 0.05; done";
            let playback = start(folder.path(), endless);
            let end = wait_for(|| playback.0.stage().end);
            assert_eq!(end, End::Unwatched);
            assert!(playback.0.programs().is_empty());
        }

        #[test]
        fn what_cannot_be_played_is_absent() {
            let folder = tempfile::tempdir().unwrap();
            let ctx = egui::Context::default();
            let file = folder.path().join("pacman.mp4");
            let absent = vec![file.clone()];
            let playback = Playback::start(&ctx, absent, None, Tools::default);
            assert_eq!(wait_for(|| playback.0.stage().end), End::Absent);
            std::fs::write(&file, "").unwrap();
            // No program is installed.
            let playback = Playback::start(&ctx, vec![file], None, Tools::default);
            assert_eq!(wait_for(|| playback.0.stage().end), End::Absent);
        }
    }

    /// Makes a video with the installed ffmpeg and plays it with both programs.
    #[test]
    #[ignore = "needs ffmpeg and mpv"]
    fn installed_programs_play_a_video() {
        let folder = tempfile::tempdir().unwrap();
        let video = folder.path().join("wide.mp4");
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .args(["testsrc2=s=1920x1080:r=60:d=1", "-vf", "setsar=1"])
            .arg(&video)
            .status();
        assert!(made.unwrap().success());
        let all = Tools::find();
        let only_mpv = Tools {
            mpv: all.mpv.clone(),
            ..Tools::default()
        };
        assert!(all.ffmpeg.is_some() && all.mpv.is_some());
        for tools in [all, only_mpv] {
            let mut command = tools.pictures(&video).unwrap();
            let output = command.stderr(Stdio::null()).output().unwrap().stdout;
            let mut output = output.as_slice();
            let mut count = 0;
            while let Some(picture) = read_picture(&mut output) {
                assert_eq!(picture.size, [1280, 720]);
                count += 1;
            }
            assert!((29..=31).contains(&count), "{count} pictures, {tools:?}");
        }
    }
}
