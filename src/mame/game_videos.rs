//! Makes the short videos of the games: from what the user recorded with MAME,
//! or from the demo of a game, which MAME records without a window.
//!
//! MAME writes videos without compression, about a gigabyte for each minute, so
//! ffmpeg makes small ones of them. One is made at a time.

use super::scanner::{self, Screen};
use super::{launcher, media_packs};
use crate::models::{AppConfig, Game};
use crate::ui::panels::video_player;
use crate::{tr, trf};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// What a machine shows before its demo: tests, warnings and logos.
const DEMO_STARTS: u32 = 30;

/// A game may run slower than on the real machine.
const LONGEST_RECORDING: Duration = Duration::from_secs(10 * 60);
const LONGEST_CONVERSION: Duration = Duration::from_secs(10 * 60);

/// Machines drawn as artwork, such as chess computers, have pictures of many
/// megapixels: MAME would need too long and tens of gigabytes to record them.
const LARGEST_PICTURE: u32 = 1280 * 1024;
/// As many pixels as the finished video has.
const SMALLER_PICTURE: u32 = 640 * 480;

/// The best first: not every ffmpeg has them all.
const ENCODERS: [&[&str]; 3] = [
    &["libx264", "-preset", "medium", "-crf", "20"],
    &["libopenh264", "-b:v", "2500k"],
    &["mpeg4", "-q:v", "4"],
];

/// A video that the user recorded with MAME.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub game: String,
    pub title: String,
    pub file: PathBuf,
    pub bytes: u64,
    /// The game has a video already.
    pub has_video: bool,
    pub is_chosen: bool,
}

enum Source {
    Recording {
        file: PathBuf,
        delete: bool,
    },
    Demo {
        game: Box<Game>,
        config: Arc<AppConfig>,
    },
}

struct Job {
    game: String,
    /// Knows the screens of the game.
    mame: Option<String>,
    title: String,
    source: Source,
    folder: PathBuf,
    seconds: u32,
}

struct Running {
    title: String,
    game: String,
    folder: PathBuf,
    result: Receiver<Result<()>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    /// Wait for the end, so that neither MAME nor its large file stays.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How the videos asked for turned out.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub made: usize,
    /// Title and reason.
    pub failed: Vec<(String, String)>,
    pub folder: PathBuf,
}

#[derive(Default)]
pub struct GameVideos {
    scan: Option<Receiver<Vec<Recording>>>,
    recordings: Option<Vec<Recording>>,
    waiting: VecDeque<Job>,
    running: Option<Running>,
    outcome: Outcome,
}

impl GameVideos {
    /// What was found, once the search has ended.
    pub fn recordings(&mut self) -> Option<&mut Vec<Recording>> {
        self.recordings.as_mut()
    }

    /// Search again the next time somebody looks.
    pub fn forget_recordings(&mut self) {
        self.recordings = None;
        self.scan = None;
    }

    /// Look for recordings, unless it was done.
    pub fn look_for_recordings(&mut self, config: &AppConfig, games: &[Game]) {
        if self.recordings.is_some() || self.scan.is_some() || games.is_empty() {
            return;
        }
        let titles: HashMap<String, String> = games
            .iter()
            .map(|game| (game.name.clone(), game.description.clone()))
            .collect();
        let config = config.clone();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let videos = media_packs::target_for(media_packs::MediaPackKind::Videos, &config);
            let folders = launcher::snapshot_folders(&config);
            let _ = sender.send(find_recordings(&folders, &videos, &titles));
        });
        self.scan = Some(receiver);
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.is_running() || self.scan.is_some()
    }

    /// The title of the game whose video is made now, its number and how many
    /// were asked for.
    pub fn progress(&self) -> Option<(&str, usize, usize)> {
        let running = self.running.as_ref()?;
        let number = self.outcome.made + self.outcome.failed.len() + 1;
        Some((&running.title, number, number + self.waiting.len()))
    }

    /// Make videos of the chosen recordings.
    pub fn use_recordings(&mut self, config: &AppConfig) {
        let folder = media_packs::target_for(media_packs::MediaPackKind::Videos, config);
        let preferences = &config.preferences;
        for recording in self.recordings.iter().flatten() {
            if recording.is_chosen {
                self.waiting.push_back(Job {
                    game: recording.game.clone(),
                    mame: mame_of(config),
                    title: recording.title.clone(),
                    source: Source::Recording {
                        file: recording.file.clone(),
                        delete: preferences.delete_recordings,
                    },
                    folder: folder.clone(),
                    seconds: preferences.video_seconds,
                });
            }
        }
        self.start_next();
    }

    /// Record the demos of games. Those that wait already are left alone.
    pub fn record_demos<'a>(
        &mut self,
        config: &AppConfig,
        games: impl IntoIterator<Item = &'a Game>,
    ) {
        let folder = media_packs::target_for(media_packs::MediaPackKind::Videos, config);
        let config = Arc::new(config.clone());
        for game in games {
            let is_running = self.running.as_ref().is_some_and(|it| it.game == game.name);
            if is_running || self.waiting.iter().any(|job| job.game == game.name) {
                continue;
            }
            self.waiting.push_back(Job {
                game: game.name.clone(),
                mame: mame_of(&config),
                title: game.description.clone(),
                source: Source::Demo {
                    game: Box::new(game.clone()),
                    config: Arc::clone(&config),
                },
                folder: folder.clone(),
                seconds: config.preferences.video_seconds,
            });
        }
        self.start_next();
    }

    /// Give up the video that is made now and those that wait.
    pub fn stop(&mut self) {
        self.waiting.clear();
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Relaxed);
        }
    }

    fn start_next(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(job) = self.waiting.pop_front() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = mpsc::channel();
        let (title, game, folder) = (job.title.clone(), job.game.clone(), job.folder.clone());
        let its_stop = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let _ = sender.send(job.make(&its_stop));
        });
        self.running = Some(Running {
            title,
            game,
            folder,
            result,
            stop,
            thread: Some(thread),
        });
    }

    /// Take what is finished. The outcome is given once, after the last video.
    pub fn poll(&mut self) -> Option<Outcome> {
        if let Some(scan) = &self.scan {
            match scan.try_recv() {
                Ok(found) => {
                    self.recordings = Some(found);
                    self.scan = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.recordings = Some(Vec::new());
                    self.scan = None;
                }
            }
        }
        let result = match self.running.as_ref()?.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("The work stopped unexpectedly"))
            }
        };
        let running = self.running.take()?;
        let was_stopped = running.stop.load(Ordering::Relaxed);
        match result {
            Ok(()) => self.outcome.made += 1,
            Err(_) if was_stopped => {}
            Err(error) => {
                eprintln!("No video of {}: {error:#}", running.game);
                let reason = format!("{error:#}");
                self.outcome.failed.push((running.title.clone(), reason));
            }
        }
        self.outcome.folder = running.folder.clone();
        self.start_next();
        if self.running.is_some() {
            return None;
        }
        self.forget_recordings();
        Some(std::mem::take(&mut self.outcome))
    }
}

/// Whether there is a video of this game itself.
pub fn has_video(folder: &Path, game: &str) -> bool {
    video_player::ENDINGS
        .iter()
        .any(|ending| folder.join(format!("{game}.{ending}")).is_file())
}

/// MAME keeps what it records in `<game>/0000.avi`, beside the snapshots. Of
/// several videos of a game, the newest is given.
fn find_recordings(
    folders: &[PathBuf],
    videos: &Path,
    titles: &HashMap<String, String>,
) -> Vec<Recording> {
    let mut newest: HashMap<String, (SystemTime, Recording)> = HashMap::new();
    let entries = folders.iter().flat_map(|folder| {
        walkdir::WalkDir::new(folder)
            .min_depth(1)
            .max_depth(2)
            .into_iter()
            .filter_map(Result::ok)
    });
    for entry in entries {
        let path = entry.path();
        let is_avi = |ending: &std::ffi::OsStr| ending.eq_ignore_ascii_case("avi");
        if !entry.file_type().is_file() || !path.extension().is_some_and(is_avi) {
            continue;
        }
        let name = if entry.depth() == 2 {
            path.parent().and_then(Path::file_name)
        } else {
            path.file_stem()
        };
        let Some((game, title)) = name
            .and_then(|name| name.to_str())
            .and_then(|name| titles.get_key_value(name))
        else {
            continue;
        };
        let Ok(about) = entry.metadata() else {
            continue;
        };
        let modified = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if newest
            .get(game)
            .is_some_and(|(other, _)| *other >= modified)
        {
            continue;
        }
        let has_video = has_video(videos, game);
        let recording = Recording {
            game: game.clone(),
            title: title.clone(),
            file: path.to_path_buf(),
            bytes: about.len(),
            has_video,
            is_chosen: !has_video,
        };
        newest.insert(game.clone(), (modified, recording));
    }
    let mut found: Vec<_> = newest.into_values().map(|(_, found)| found).collect();
    found.sort_by_cached_key(|found| found.title.to_lowercase());
    found
}

impl Job {
    fn make(&self, stop: &AtomicBool) -> Result<()> {
        let ffmpeg = video_player::ffmpeg()
            .with_context(|| tr!("ffmpeg is needed to make videos. Install it and try again."))?;
        fs::create_dir_all(&self.folder)
            .with_context(|| trf!("Could not create {}", self.folder.display()))?;
        // The recording of MAME is large: keep it on the disk of the videos,
        // as the folder for temporary files may be in memory.
        let work = tempfile::Builder::new()
            .prefix(".oxmameui-video-")
            .tempdir_in(&self.folder)?;
        let found;
        let (input, start) = match &self.source {
            Source::Recording { file, .. } => {
                found = recording_size(file);
                (file.clone(), 0)
            }
            Source::Demo { game, config } => {
                let file = "demo.avi";
                let seconds = DEMO_STARTS + self.seconds;
                let path = work.path().join(file);
                let command = launcher::demo_command(game, config, work.path(), file, seconds)?;
                // Only MAME knows how large the picture is, once it records. Then
                // begin again with a fixed size: else a game that changes to
                // other pixels fills only a part of the picture.
                let mut recorded =
                    run_unless(command, work.path(), LONGEST_RECORDING, stop, &|| {
                        recording_size(&path).is_some()
                    });
                found = recording_size(&path);
                if let Some(size) = found {
                    let (width, height) = smaller_size(size).unwrap_or(size);
                    fs::remove_file(&path)?;
                    let mut command =
                        launcher::demo_command(game, config, work.path(), file, seconds)?;
                    // The last of two equal options counts.
                    command.args(["-snapsize", &format!("{width}x{height}")]);
                    recorded = run(command, work.path(), LONGEST_RECORDING, stop);
                }
                recorded.with_context(|| tr!("MAME could not record the demo"))?;
                (path, DEMO_STARTS)
            }
        };
        let screens = (self.mame.as_ref())
            .and_then(|mame| scanner::screens_of(mame, &self.game).ok())
            .unwrap_or_default();
        let size = video_size(found.map_or(4.0 / 3.0, |found| shape_of(found, &screens)));
        let made = work.path().join("video.mp4");
        convert(
            &ffmpeg,
            &input,
            (start, self.seconds),
            size,
            &made,
            work.path(),
            stop,
        )?;
        let target = self.folder.join(format!("{}.mp4", self.game));
        media_packs::replace_file(&made, &target)?;
        if let Source::Recording { file, delete: true } = &self.source {
            fs::remove_file(file).with_context(|| trf!("Could not delete {}", file.display()))?;
        }
        Ok(())
    }
}

/// The width and height at the start of an AVI file, also while it is written.
fn recording_size(file: &Path) -> Option<(u32, u32)> {
    let mut start = [0; 72];
    File::open(file).ok()?.read_exact(&mut start).ok()?;
    if !start.starts_with(b"RIFF") || &start[24..28] != b"avih" {
        return None;
    }
    let number = |at: usize| Some(u32::from_le_bytes(start[at..at + 4].try_into().ok()?));
    Some((number(64)?, number(68)?)).filter(|(width, height)| *width > 0 && *height > 0)
}

fn mame_of(config: &AppConfig) -> Option<String> {
    config.mame().map(|mame| mame.path.clone())
}

/// Width by height of what the player saw, from the size of the recording.
fn shape_of((width, height): (u32, u32), screens: &[Screen]) -> f64 {
    let pixels = f64::from(width) / f64::from(height);
    let guess = match pixels {
        1.1..=1.75 => 4.0 / 3.0,
        0.57..=0.91 => 0.75,
        _ => pixels,
    };
    let Some(first) = screens.first() else {
        return guess;
    };
    // Artwork and displays of handhelds have square pixels.
    if !screens.iter().any(|screen| screen.is_tube) {
        return pixels;
    }
    let is_like_first = |it: &Screen| it.is_tube && it.is_turned == first.is_turned;
    if !screens.iter().all(is_like_first) {
        return guess;
    }
    let tube = if first.is_turned { 0.75 } else { 4.0 / 3.0 };
    let sizes: Option<Vec<_>> = (screens.iter())
        .map(|screen| {
            let (w, h) = screen.size?;
            Some(if screen.is_turned { (h, w) } else { (w, h) })
        })
        .collect();
    let Some(sizes) = sizes else {
        return if screens.len() == 1 { tube } else { guess };
    };
    if let [(w, h)] = sizes[..] {
        // A larger picture may have artwork around the screen.
        return if width <= w && height <= h {
            tube
        } else {
            guess
        };
    }
    let count = screens.len() as f64;
    if height == sizes[0].1 && width == sizes.iter().map(|size| size.0).sum::<u32>() {
        tube * count
    } else if width == sizes[0].0 && height == sizes.iter().map(|size| size.1).sum::<u32>() {
        tube / count
    } else {
        guess
    }
}

/// The size of the finished video for a picture of this shape.
fn video_size(shape: f64) -> (u32, u32) {
    let (width, height) = if shape >= 1.0 {
        let width = (480.0 * shape).min(1920.0);
        (width, width / shape)
    } else {
        let height = (480.0 / shape).min(720.0);
        (height * shape, height)
    };
    let even = |length: f64| ((length / 2.0).round() as u32 * 2).max(2);
    (even(width), even(height))
}

/// The size to record a huge picture with, in the same shape.
fn smaller_size((width, height): (u32, u32)) -> Option<(u32, u32)> {
    let pixels = f64::from(width) * f64::from(height);
    if pixels <= f64::from(LARGEST_PICTURE) {
        return None;
    }
    let scale = (f64::from(SMALLER_PICTURE) / pixels).sqrt();
    let even = |length: u32| ((f64::from(length) * scale / 2.0) as u32 * 2).max(2);
    Some((even(width), even(height)))
}

/// Make a small video and check that it can be read to its end.
fn convert(
    ffmpeg: &Path,
    input: &Path,
    (start, seconds): (u32, u32),
    (width, height): (u32, u32),
    output: &Path,
    work: &Path,
    stop: &AtomicBool,
) -> Result<()> {
    let mut last = Ok(());
    for encoder in ENCODERS {
        let mut command = crate::utils::process::command(ffmpeg);
        // Cut with filters: these files give wrong times when sought in.
        command
            .args(["-y", "-v", "error", "-nostdin"])
            .args(["-protocol_whitelist", "file", "-i"])
            .arg(input)
            .args(["-map", "0:v:0", "-map", "0:a:0?"])
            .arg("-vf")
            .arg(format!(
                // Pixels stay sharp.
                "trim=start={start}:duration={seconds},setpts=PTS-STARTPTS,fps=30,\
                scale=iw*2:ih*2:flags=neighbor,scale={width}:{height}:flags=area,setsar=1"
            ))
            // All games about as loud as each other.
            .arg("-af")
            .arg(format!(
                "atrim=start={start}:duration={seconds},asetpts=PTS-STARTPTS,\
                loudnorm=I=-18:TP=-1.5,aresample=48000"
            ))
            .arg("-c:v")
            .args(encoder)
            .args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k"])
            .args(["-movflags", "+faststart"])
            .arg(output);
        last = run(command, work, LONGEST_CONVERSION, stop);
        if last.is_ok() || stop.load(Ordering::Relaxed) {
            break;
        }
    }
    last.with_context(|| tr!("ffmpeg could not compress the video"))?;

    let pictures = work.join("pictures");
    let mut command = crate::utils::process::command(ffmpeg);
    command
        .args(["-y", "-v", "error", "-nostdin", "-xerror"])
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(output)
        .args(["-map", "0:v:0", "-f", "framecrc"])
        .arg(&pictures);
    run(command, work, LONGEST_CONVERSION, stop)?;
    let list = fs::read_to_string(&pictures)?;
    // Half a second.
    if list.lines().filter(|line| !line.starts_with('#')).count() < 15 {
        bail!("{}", tr!("The recording is too short"));
    }
    Ok(())
}

/// Run a program to its end, but no longer than allowed or wanted.
fn run(command: Command, work: &Path, longest: Duration, stop: &AtomicBool) -> Result<()> {
    run_unless(command, work, longest, stop, &|| false)
}

/// The same, but end the program early when its work turns out to be of no use.
fn run_unless(
    mut command: Command,
    work: &Path,
    longest: Duration,
    stop: &AtomicBool,
    is_useless: &dyn Fn() -> bool,
) -> Result<()> {
    let messages = work.join("messages");
    let mut program = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&messages)?)
        .spawn()
        .with_context(|| format!("{}", command.get_program().display()))?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = program.try_wait()? {
            break status;
        }
        let is_stopped = stop.load(Ordering::Relaxed);
        if is_stopped || started.elapsed() > longest || is_useless() {
            let _ = program.kill();
            let _ = program.wait();
            bail!(
                "{}",
                if is_stopped {
                    tr!("Stopped")
                } else {
                    tr!("It took too long")
                }
            );
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    if status.success() {
        return Ok(());
    }
    let messages = fs::read(&messages).unwrap_or_default();
    let messages = String::from_utf8_lossy(&messages);
    let lines: Vec<&str> = messages
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    bail!("{}", lines[lines.len().saturating_sub(4)..].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::game;

    fn write(path: PathBuf, bytes: usize) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![0; bytes]).unwrap();
        path
    }

    #[test]
    fn the_newest_recording_of_each_known_game_is_found() {
        let folder = tempfile::tempdir().unwrap();
        let (snap, videos) = (folder.path().join("snap"), folder.path().join("videos"));
        let old = write(snap.join("pacman/0000.avi"), 10);
        let long_ago = SystemTime::now() - Duration::from_secs(1000);
        File::options()
            .write(true)
            .open(old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        let new = write(snap.join("pacman/0001.AVI"), 20);
        let galaga = write(snap.join("galaga.avi"), 30);
        write(snap.join("pacman/0002.png"), 5);
        write(snap.join("holidays/0000.avi"), 5);
        write(videos.join("galaga.webm"), 1);
        let titles = [("pacman", "Pac-Man"), ("galaga", "Galaga"), ("qix", "Qix")]
            .map(|(name, title)| (name.to_string(), title.to_string()));

        let found = find_recordings(&[snap], &videos, &HashMap::from(titles));
        let found: Vec<_> = found
            .iter()
            .map(|it| (it.title.as_str(), &it.file, it.bytes, it.is_chosen))
            .collect();
        assert_eq!(
            found,
            [("Galaga", &galaga, 30, false), ("Pac-Man", &new, 20, true)]
        );
    }

    fn wait(videos: &mut GameVideos) -> Outcome {
        let started = Instant::now();
        loop {
            if let Some(outcome) = videos.poll() {
                return outcome;
            }
            assert!(started.elapsed() < Duration::from_secs(100), "too slow");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn config(folder: &Path) -> AppConfig {
        let mut config = AppConfig {
            video_path: Some(folder.join("videos")),
            snap_path: Some(folder.join("snap")),
            ..AppConfig::default()
        };
        config.preferences.video_seconds = 5;
        config.preferences.delete_recordings = true;
        config
    }

    fn recording(file: &Path) -> Recording {
        Recording {
            game: "pacman".into(),
            title: "Pac-Man".into(),
            file: file.to_path_buf(),
            bytes: 0,
            has_video: false,
            is_chosen: true,
        }
    }

    /// With ffmpeg or without: what cannot be used stays where it is.
    #[test]
    fn a_recording_that_cannot_be_used_is_not_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let file = write(folder.path().join("snap/pacman/0000.avi"), 100);
        let mut videos = GameVideos {
            recordings: Some(vec![recording(&file)]),
            ..GameVideos::default()
        };
        videos.use_recordings(&config(folder.path()));
        assert_eq!(videos.progress(), Some(("Pac-Man", 1, 1)));
        let outcome = wait(&mut videos);
        assert_eq!((outcome.made, outcome.failed.len()), (0, 1));
        assert!(file.is_file());
        // Nothing else stays either.
        let left = fs::read_dir(folder.path().join("videos"));
        assert_eq!(left.map_or(0, |left| left.count()), 0);
    }

    #[test]
    #[ignore = "needs ffmpeg"]
    fn a_recording_becomes_a_small_video() {
        let folder = tempfile::tempdir().unwrap();
        let file = write(folder.path().join("snap/pacman/0000.avi"), 0);
        let made = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .args([
                "testsrc2=s=224x256:r=60:d=9",
                "-f",
                "lavfi",
                "-i",
                "sine=d=9",
            ])
            .args(["-c:v", "rawvideo", "-pix_fmt", "yuyv422"])
            .arg(&file)
            .status();
        assert!(made.unwrap().success());
        let mut videos = GameVideos {
            recordings: Some(vec![recording(&file)]),
            ..GameVideos::default()
        };
        videos.use_recordings(&config(folder.path()));
        let outcome = wait(&mut videos);
        assert_eq!((outcome.made, outcome.failed), (1, Vec::new()));
        assert!(!file.exists());
        let video = folder.path().join("videos/pacman.mp4");
        let about = Command::new("ffprobe")
            .args(["-v", "error", "-of", "csv=p=0"])
            .args(["-show_entries", "stream=width,height:format=duration"])
            .arg(&video)
            .output()
            .unwrap();
        let about = String::from_utf8(about.stdout).unwrap();
        assert!(about.starts_with("480,640"), "{about}");
        assert!(about.contains("5.0"), "{about}");
        assert_eq!(
            fs::read_dir(folder.path().join("videos")).unwrap().count(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_program_ends_when_it_is_not_wanted_any_more() {
        let folder = tempfile::tempdir().unwrap();
        let sleep = || {
            let mut command = Command::new("sleep");
            command.arg("60");
            command
        };
        let started = Instant::now();
        let stopped = AtomicBool::new(true);
        assert!(run(sleep(), folder.path(), LONGEST_RECORDING, &stopped).is_err());
        let wanted = AtomicBool::new(false);
        assert!(run(sleep(), folder.path(), Duration::ZERO, &wanted).is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    fn crt(size: Option<(u32, u32)>, is_turned: bool) -> Screen {
        Screen {
            is_tube: true,
            is_turned,
            size,
        }
    }

    /// The pixels of a tube are seldom square: MAME knows its shape.
    #[test]
    fn a_picture_gets_the_shape_of_its_screens() {
        let lying = |w, h| crt(Some((w, h)), false);
        let upright = |w, h| crt(Some((w, h)), true);
        let drawn = Screen {
            is_tube: false,
            is_turned: false,
            size: Some((384, 160)),
        };
        for (game, size, screens, shape) in [
            ("mp_gaxe2", (1280, 224), vec![lying(1280, 224)], 4.0 / 3.0),
            ("ga2", (416, 224), vec![lying(416, 224)], 4.0 / 3.0),
            ("argus", (256, 240), vec![lying(256, 240)], 4.0 / 3.0),
            ("dkong", (224, 256), vec![upright(256, 224)], 0.75),
            ("amidar", (224, 768), vec![upright(768, 224)], 0.75),
            ("darius", (864, 224), vec![lying(288, 224); 3], 4.0),
            ("pc_1942", (256, 480), vec![lying(256, 240); 2], 2.0 / 3.0),
            // It started in a smaller mode than MAME lists.
            ("ps", (256, 240), vec![lying(640, 480)], 4.0 / 3.0),
            ("tempest", (480, 640), vec![crt(None, true)], 0.75),
            ("centurion", (3008, 1792), vec![drawn], 3008.0 / 1792.0),
            ("unknown", (320, 240), vec![], 4.0 / 3.0),
            ("unknown", (600, 200), vec![], 3.0),
        ] {
            let found = shape_of(size, &screens);
            assert!((found - shape).abs() < 0.001, "{game}: {found}");
        }
    }

    #[test]
    fn a_video_has_a_moderate_size() {
        assert_eq!(video_size(4.0 / 3.0), (640, 480));
        assert_eq!(video_size(0.75), (480, 640));
        assert_eq!(video_size(2.0 / 3.0), (480, 720));
        assert_eq!(video_size(4.0), (1920, 480));
        assert_eq!(video_size(8.0), (1920, 240));
        assert_eq!(video_size(0.25), (180, 720));
    }

    #[test]
    fn only_huge_pictures_are_made_smaller() {
        for usual in [(224, 256), (640, 480), (864, 224), (1280, 1024)] {
            assert_eq!(smaller_size(usual), None);
        }
        for (width, height) in [(3008, 1792), (4496, 1820), (1000, 4000)] {
            let (w, h) = smaller_size((width, height)).unwrap();
            assert!(w * h <= SMALLER_PICTURE, "{w}x{h}");
            assert_eq!((w % 2, h % 2), (0, 0));
            let shape = |w: u32, h: u32| f64::from(w) / f64::from(h);
            let change = shape(w, h) / shape(width, height);
            assert!((0.99..1.01).contains(&change), "{w}x{h}");
        }
    }

    #[test]
    fn the_picture_size_is_read_from_a_recording() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("demo.avi");
        assert_eq!(recording_size(&file), None);
        // As MAME starts its files.
        let mut start = b"RIFF\0\0\0\0AVI LIST\0\0\0\0hdrlavih\x38\0\0\0".to_vec();
        start.resize(64, 0);
        fs::write(&file, &start).unwrap();
        assert_eq!(recording_size(&file), None);
        start.extend(3008u32.to_le_bytes());
        start.extend(1792u32.to_le_bytes());
        fs::write(&file, &start).unwrap();
        assert_eq!(recording_size(&file), Some((3008, 1792)));
        start[0] = b'X';
        fs::write(&file, &start).unwrap();
        assert_eq!(recording_size(&file), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_ends_when_its_work_is_of_no_use() {
        let folder = tempfile::tempdir().unwrap();
        let mut command = Command::new("sleep");
        command.arg("60");
        let started = Instant::now();
        let stop = AtomicBool::new(false);
        let ended = run_unless(command, folder.path(), LONGEST_RECORDING, &stop, &|| true);
        assert!(ended.is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_game_waits_only_once() {
        let folder = tempfile::tempdir().unwrap();
        let games = ["a", "b", "c"].map(|name| game(name, name, "", ""));
        let mut videos = GameVideos::default();
        // No MAME is configured, so each of them fails.
        videos.record_demos(&config(folder.path()), &games);
        videos.record_demos(&config(folder.path()), &games);
        assert_eq!(videos.progress(), Some(("a", 1, 3)));
        assert_eq!(wait(&mut videos).failed.len(), 3);
    }
}
