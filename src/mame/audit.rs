//! Asks MAME whether the files of games are complete and correct.
//!
//! Every game is one `mame -verifyroms` call. Some of them run side by side,
//! and the window collects what they found once per frame.

use super::verdicts::{Stamper, VerdictKeeper, sets_of};
use crate::models::{AppConfig, Game, RomStatus, VerificationStatus};
use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// More than this makes the disk the limit and the computer slow.
const MAX_WORKERS: usize = 4;

/// What MAME says about one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Audit {
    pub set: String,
    pub title: String,
    /// Never `NotVerified`.
    pub verdict: VerificationStatus,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
    pub extra: Vec<String>,
    pub missing_disks: Vec<String>,
    /// Why there is no answer from MAME.
    pub failure: Option<String>,
}

/// A game to check.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Subject {
    set: String,
    title: String,
    disk: Option<String>,
    /// All sets whose files decide on it.
    sets: Vec<String>,
}

impl From<&Game> for Subject {
    fn from(game: &Game) -> Self {
        Self {
            set: game.name.clone(),
            title: game.description.clone(),
            disk: game.chd_name.clone(),
            sets: sets_of(game),
        }
    }
}

/// How many games had each verdict, and how many files were at fault.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub checked: usize,
    pub good: usize,
    pub warnings: usize,
    pub bad: usize,
    pub missing_files: usize,
    pub wrong_files: usize,
    pub missing_disks: usize,
}

impl Tally {
    fn add(&mut self, audit: &Audit) {
        self.checked += 1;
        *match audit.verdict {
            VerificationStatus::Verified => &mut self.good,
            VerificationStatus::Warning => &mut self.warnings,
            _ => &mut self.bad,
        } += 1;
        self.missing_files += audit.missing.len();
        self.wrong_files += audit.wrong.len();
        self.missing_disks += audit.missing_disks.len();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    Go,
    Wait,
    End,
}

/// Lets the window hold and end the threads of a run.
struct Gate {
    pace: Mutex<Pace>,
    changed: Condvar,
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, Pace> {
        self.pace.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, pace: Pace) {
        *self.lock() = pace;
        self.changed.notify_all();
    }

    /// Wait out a pause. False when the run has ended.
    fn pass(&self) -> bool {
        let pace = self
            .changed
            .wait_while(self.lock(), |pace| *pace == Pace::Wait)
            .unwrap_or_else(PoisonError::into_inner);
        *pace == Pace::Go
    }
}

/// The threads at work. They end when this is dropped.
struct Run {
    gate: Arc<Gate>,
    /// With the stamp of the files that were checked.
    found: Receiver<(Audit, Option<u64>)>,
}

impl Run {
    fn start(mame: String, stamper: Stamper, subjects: Vec<Subject>) -> Self {
        let gate = Arc::new(Gate {
            pace: Mutex::new(Pace::Go),
            changed: Condvar::new(),
        });
        let (sender, found) = mpsc::channel();
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let workers = (cores / 2).clamp(1, MAX_WORKERS).min(subjects.len());
        let work = Arc::new((mame, stamper, subjects, AtomicUsize::new(0)));
        for _ in 0..workers {
            let (work, gate, sender) = (Arc::clone(&work), Arc::clone(&gate), sender.clone());
            std::thread::spawn(move || {
                let (mame, stamper, subjects, next) = &*work;
                while gate.pass() {
                    let Some(subject) = subjects.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    // Before the check: a file that changes during it counts as new.
                    let stamp = stamper.stamp(&subject.sets);
                    let audit = ask(mame, &stamper.args_for(&subject.set), subject);
                    if sender.send((audit, stamp)).is_err() {
                        break;
                    }
                }
            });
        }
        Self { gate, found }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.gate.set(Pace::End);
    }
}

/// The check of game files that the window starts, shows and stops.
#[derive(Default)]
pub struct RomAudit {
    run: Option<Run>,
    paused: bool,
    stopped: bool,
    total: usize,
    audits: Vec<Audit>,
    tally: Tally,
    verdicts: VerdictKeeper,
    revision: u64,
    /// Time spent checking before `since`, without the pauses.
    worked: Duration,
    since: Option<Instant>,
}

impl RomAudit {
    /// Check all games that have files.
    pub fn check_all(&mut self, config: &AppConfig, games: &[Game]) {
        let has_files = |game: &&Game| game.requires_roms && game.status != RomStatus::Missing;
        self.start(config, games.iter().filter(has_files).map(Subject::from));
    }

    pub fn check_one(&mut self, config: &AppConfig, game: &Game) {
        self.start(config, std::iter::once(Subject::from(game)));
    }

    fn start(&mut self, config: &AppConfig, subjects: impl Iterator<Item = Subject>) {
        let (Some(mame), Some(stamper)) = (config.mame(), Stamper::new(config)) else {
            return;
        };
        let subjects: Vec<_> = subjects.collect();
        *self = Self {
            total: subjects.len(),
            since: Some(Instant::now()),
            verdicts: std::mem::take(&mut self.verdicts),
            revision: self.revision,
            ..Self::default()
        };
        if !subjects.is_empty() {
            self.run = Some(Run::start(mame.path.clone(), stamper, subjects));
        }
    }

    pub fn stop(&mut self) {
        self.collect();
        self.stopped = self.run.take().is_some();
        self.paused = false;
    }

    pub fn toggle_pause(&mut self) {
        let Some(run) = &self.run else { return };
        self.paused = !self.paused;
        if self.paused {
            run.gate.set(Pace::Wait);
            self.worked += self.since.take().map_or(Duration::ZERO, |at| at.elapsed());
        } else {
            run.gate.set(Pace::Go);
            self.since = Some(Instant::now());
        }
    }

    /// Take over what was found since the last call.
    pub fn collect(&mut self) {
        self.revision += u64::from(self.verdicts.follow());
        while let Some(run) = &self.run {
            match run.found.try_recv() {
                Ok((audit, stamp)) => self.add(audit, stamp),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.run = None;
                    self.paused = false;
                }
            }
        }
    }

    pub(crate) fn add(&mut self, audit: Audit, stamp: Option<u64>) {
        self.tally.add(&audit);
        // Without an answer from MAME nothing is known of the files.
        let stamp = stamp.filter(|_| audit.failure.is_none());
        (self.verdicts).insert(audit.set.clone(), audit.verdict, stamp);
        self.revision += 1;
        self.audits.push(audit);
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Ended by the user before all games were checked.
    pub fn was_stopped(&self) -> bool {
        self.stopped
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn tally(&self) -> &Tally {
        &self.tally
    }

    /// What was found, in the order in which it was.
    pub fn audits(&self) -> &[Audit] {
        &self.audits
    }

    /// Changes with every new verdict.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn verdict(&self, set: &str) -> VerificationStatus {
        self.verdicts.get(set)
    }

    /// These games were loaded: take over what earlier checks found of them, as
    /// far as neither MAME nor the files changed since.
    pub fn games_loaded(&mut self, config: &AppConfig, games: &[Game]) {
        self.verdicts.recheck(config, games);
    }

    /// Save what was found for the next start. Returns whether this has to be
    /// called again soon.
    pub fn keep_verdicts(&mut self) -> bool {
        self.verdicts.save_when_due(self.is_running());
        self.verdicts.is_busy()
    }

    /// The program ends: save what was found until now.
    pub fn finish(&mut self) {
        self.stop();
        self.verdicts.finish();
    }

    /// A guess of the time still needed, from the time needed so far.
    pub fn time_left(&self) -> Option<Duration> {
        let checked = u32::try_from(self.tally.checked).ok().filter(|n| *n > 0)?;
        let left = u32::try_from(self.total.saturating_sub(self.tally.checked)).ok()?;
        let worked = self.worked + self.since.map_or(Duration::ZERO, |at| at.elapsed());
        (self.is_running() && left > 0).then(|| worked / checked * left)
    }
}

/// Have MAME check one game.
fn ask(mame: &str, paths: &[OsString], subject: &Subject) -> Audit {
    // The paths come last: one without its value must not take the name of
    // the command as the value, since MAME would then start a game.
    let answer = crate::utils::process::command(mame)
        .args(["-verifyroms", &subject.set])
        .args(paths)
        .output();
    match answer {
        Ok(answer) => {
            let texts = [&answer.stdout, &answer.stderr].map(|text| String::from_utf8_lossy(text));
            read_answer(subject, &texts.join("\n"), answer.status.success())
        }
        Err(error) => Audit {
            verdict: VerificationStatus::Failed,
            failure: Some(crate::trf!("MAME could not be started: {}", error)),
            ..unanswered(subject)
        },
    }
}

fn unanswered(subject: &Subject) -> Audit {
    Audit {
        set: subject.set.clone(),
        title: subject.title.clone(),
        verdict: VerificationStatus::NotVerified,
        missing: Vec::new(),
        wrong: Vec::new(),
        extra: Vec::new(),
        missing_disks: Vec::new(),
        failure: None,
    }
}

/// What a line about one file means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Finding {
    /// No good copy is known, or the game runs without it.
    Tolerated,
    Missing,
    Wrong,
    Extra,
}

impl Finding {
    fn of(reason: &str) -> Option<Self> {
        let reason = reason.to_ascii_uppercase();
        let says = |words: &str| reason.contains(words);
        // The order matters: "NOT FOUND - NO GOOD DUMP KNOWN" is no fault.
        if says("NO GOOD DUMP") || says("NEEDS REDUMP") || says("BUT OPTIONAL") {
            Some(Self::Tolerated)
        } else if says("NOT FOUND") {
            Some(Self::Missing)
        } else if says("INCORRECT") || says("BAD") {
            Some(Self::Wrong)
        } else {
            says("EXTRA").then_some(Self::Extra)
        }
    }
}

/// Understand what `mame -verifyroms` wrote about a game.
///
/// There is a line `game : file (42 bytes) - REASON` for each file at fault,
/// or `game : disk - REASON`, and at the end `romset game [parent] is good`.
/// Lines about other sets, and the totals, say nothing about this game.
fn read_answer(subject: &Subject, answer: &str, success: bool) -> Audit {
    let mut audit = unanswered(subject);
    let mut conclusion = None;
    let mut tolerated = false;
    for line in answer.lines().map(str::trim) {
        if let Some(words) = line.strip_prefix("romset ") {
            conclusion = conclusion_on(&subject.set, words).or(conclusion);
            continue;
        }
        let about_file = line
            .split_once(':')
            .filter(|(set, _)| set.trim() == subject.set);
        let Some((file, reason)) = about_file.and_then(|(_, rest)| rest.split_once(" - ")) else {
            continue;
        };
        let file = file.split(" (").next().unwrap_or(file).trim();
        let is_disk = file.to_ascii_lowercase().ends_with(".chd")
            || (subject.disk.as_deref()).is_some_and(|disk| disk.eq_ignore_ascii_case(file));
        let files = match Finding::of(reason) {
            Some(Finding::Missing) if is_disk => &mut audit.missing_disks,
            Some(Finding::Missing) => &mut audit.missing,
            Some(Finding::Wrong) => &mut audit.wrong,
            Some(Finding::Extra) => &mut audit.extra,
            Some(Finding::Tolerated) => {
                tolerated = true;
                continue;
            }
            None => continue,
        };
        files.push(file.to_owned());
    }

    // A file at fault decides, whatever the conclusion is.
    let at_fault = [&audit.missing, &audit.wrong, &audit.missing_disks];
    audit.verdict = if at_fault.iter().any(|files| !files.is_empty()) {
        VerificationStatus::Failed
    } else {
        match conclusion {
            Some(VerificationStatus::NotFound) => VerificationStatus::NotFound,
            Some(VerificationStatus::Failed) => VerificationStatus::Failed,
            Some(_) if success && (tolerated || !audit.extra.is_empty()) => {
                VerificationStatus::Warning
            }
            Some(verdict) if success => verdict,
            _ => {
                let said = answer.trim();
                audit.failure = Some(if said.is_empty() {
                    crate::tr!("MAME gave no answer").to_owned()
                } else {
                    crate::trf!("MAME gave no clear answer: {}", said)
                });
                VerificationStatus::Failed
            }
        }
    };
    audit
}

/// Read `game [parent] is good` if it is about `set`.
fn conclusion_on(set: &str, words: &str) -> Option<VerificationStatus> {
    let (name, mut rest) = words.split_once(' ')?;
    if name.trim_matches('"') != set {
        return None;
    }
    if rest.starts_with('[') {
        rest = rest.split_once(']')?.1;
    }
    match rest.trim().trim_end_matches('!') {
        "is good" => Some(VerificationStatus::Verified),
        "is best available" => Some(VerificationStatus::Warning),
        "is bad" => Some(VerificationStatus::Failed),
        "not found" => Some(VerificationStatus::NotFound),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::VerificationSearchPaths;
    use super::*;
    use VerificationStatus::{Failed, NotFound, Verified, Warning};

    fn subject(set: &str) -> Subject {
        Subject {
            set: set.to_owned(),
            title: format!("The game {set}"),
            disk: None,
            sets: vec![set.to_owned()],
        }
    }

    fn pacman(answer: &str, success: bool) -> Audit {
        read_answer(&subject("pacman"), answer, success)
    }

    #[test]
    fn the_conclusion_counts_only_for_the_game_and_with_success() {
        for (answer, success, verdict) in [
            (
                "romset pacman [puckman] is good\n1 romsets found, 1 were OK.",
                true,
                Verified,
            ),
            ("romset pacman is good", true, Verified),
            ("romset pacman is best available", true, Warning),
            ("romset pacman is bad", true, Failed),
            ("romset \"pacman\" not found!", false, NotFound),
            ("romset pacman [puckman] not found", false, NotFound),
        ] {
            let audit = pacman(answer, success);
            assert_eq!((audit.verdict, audit.failure), (verdict, None), "{answer}");
        }
        for (answer, success) in [
            ("", false),
            ("", true),
            ("Fatal error: no display", false),
            ("1 romsets found, 1 were OK.", true),
            ("romset puckman is good", true),
            ("romset pacman is good", false),
        ] {
            let audit = pacman(answer, success);
            assert_eq!(audit.verdict, Failed, "{answer}");
            assert!(audit.failure.is_some(), "{answer}");
        }
    }

    #[test]
    fn a_missing_file_outweighs_all_else() {
        let missing = "pacman      : a program.bin (4096 bytes) - NOT FOUND";
        let undumped = "pacman      : other.bin (1024 bytes) - NO GOOD DUMP KNOWN";
        for lines in [
            [missing, undumped, "romset pacman [puckman] is bad"],
            [undumped, missing, "romset pacman [puckman] is bad"],
            [missing, undumped, "romset pacman is best available"],
        ] {
            let audit = pacman(&lines.join("\n"), true);
            assert_eq!(audit.verdict, Failed);
            assert_eq!(audit.missing, ["a program.bin"]);
        }
    }

    #[test]
    fn files_are_sorted_by_what_is_wrong_with_them() {
        let answer = "\
pacman : bad one.bin (42 bytes) - INCORRECT CHECKSUM:
EXPECTED: CRC(12345678)
   FOUND: CRC(87654321)
puckman : not ours.bin (42 bytes) - NOT FOUND
romset pacman is bad";
        let audit = pacman(answer, false);
        assert_eq!(
            (audit.verdict, audit.wrong),
            (Failed, vec!["bad one.bin".to_owned()])
        );
        assert!(audit.missing.is_empty());

        for reason in [
            "NOT FOUND BUT OPTIONAL",
            "NOT FOUND - NO GOOD DUMP KNOWN",
            "NO GOOD DUMP KNOWN",
            "NEEDS REDUMP",
        ] {
            let answer = format!("pacman : a (1 bytes) - {reason}\nromset pacman is good");
            let audit = pacman(&answer, true);
            assert_eq!(audit.verdict, Warning, "{reason}");
            assert!(
                audit.missing.is_empty() && audit.wrong.is_empty(),
                "{reason}"
            );
        }
    }

    #[test]
    fn a_disk_is_known_by_its_name() {
        let area51 = Subject {
            disk: Some("area51".to_owned()),
            ..subject("area51")
        };
        let answer = "area51      : area51 - NOT FOUND\nromset area51 is bad";
        let audit = read_answer(&area51, answer, false);
        assert_eq!(audit.missing_disks, ["area51"]);
        assert!(audit.missing.is_empty());

        let mut tally = Tally::default();
        tally.add(&audit);
        let expected = Tally {
            checked: 1,
            bad: 1,
            missing_disks: 1,
            ..Tally::default()
        };
        assert_eq!(tally, expected);
    }

    #[cfg(unix)]
    mod with_a_program {
        use super::*;
        use crate::testing::{game, write_executable_script};

        fn config(folder: &std::path::Path, script: &str) -> AppConfig {
            let program = folder.join("mame");
            write_executable_script(&program, &format!("#!/bin/sh\n{script}\n"));
            AppConfig {
                mame_executables: vec![crate::models::MameExecutable {
                    name: "MAME".to_owned(),
                    path: program.display().to_string(),
                    version: "test".to_owned(),
                    total_games: 0,
                    working_games: 0,
                }],
                ..AppConfig::default()
            }
        }

        fn wait(audit: &mut RomAudit, until: impl Fn(&RomAudit) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !until(audit) {
                assert!(Instant::now() < deadline, "the check takes too long");
                std::thread::sleep(Duration::from_millis(5));
                audit.collect();
            }
        }

        #[test]
        fn all_games_with_files_are_checked_once() {
            let folder = tempfile::tempdir().unwrap();
            let config = config(folder.path(), "echo \"romset $2 is good\"");
            let mut games: Vec<_> = (0..12)
                .map(|n| game(&format!("game{n}"), "A game", "Maker", "1980"))
                .collect();
            games[3].status = RomStatus::Missing;
            games[4].requires_roms = false;

            let mut audit = RomAudit::default();
            audit.check_all(&config, &games);
            assert_eq!(audit.total(), 10);
            wait(&mut audit, |audit| !audit.is_running());
            let mut sets: Vec<_> = audit.audits().iter().map(|audit| &audit.set).collect();
            sets.sort();
            sets.dedup();
            assert_eq!((sets.len(), audit.tally().good), (10, 10));
            assert!(!audit.was_stopped() && audit.time_left().is_none());
            assert_eq!(audit.verdict("game3"), VerificationStatus::NotVerified);

            // Another check keeps what is known about the other games.
            let revision = audit.revision();
            audit.check_one(&config, &games[3]);
            wait(&mut audit, |audit| !audit.is_running());
            assert_eq!(audit.audits().len(), 1);
            assert_eq!(
                [audit.verdict("game3"), audit.verdict("game5")],
                [Verified; 2]
            );
            assert!(audit.revision() > revision);
        }

        #[test]
        fn a_check_can_be_held_and_stopped() {
            let folder = tempfile::tempdir().unwrap();
            let config = config(folder.path(), "sleep 0.05; echo \"romset $2 is good\"");
            let games: Vec<_> = (0..400)
                .map(|n| game(&format!("game{n}"), "A game", "Maker", "1980"))
                .collect();
            let mut audit = RomAudit::default();
            audit.check_all(&config, &games);
            wait(&mut audit, |audit| audit.tally().checked > 0);
            assert!(audit.time_left().is_some());

            audit.toggle_pause();
            // The games being checked at that moment still come in.
            std::thread::sleep(Duration::from_millis(500));
            audit.collect();
            let held_at = audit.tally().checked;
            std::thread::sleep(Duration::from_millis(300));
            audit.collect();
            assert!(audit.is_paused() && audit.is_running());
            assert_eq!(audit.tally().checked, held_at);

            audit.toggle_pause();
            wait(&mut audit, |audit| audit.tally().checked > held_at);
            audit.stop();
            assert!(audit.was_stopped() && !audit.is_running() && !audit.is_paused());
            assert!(audit.tally().checked < audit.total());
        }

        #[test]
        fn mame_gets_the_game_first_and_the_folders_last() {
            let folder = tempfile::tempdir().unwrap();
            let mut config = config(
                folder.path(),
                "printf '%s\\n' \"$@\" > \"${0%/*}/args\"\necho 'romset \"pacman\" not found!' >&2\nexit 2",
            );
            config.rom_paths = vec![folder.path().join("arcade roms")];
            let mut own = config.default_game_properties.clone();
            own.miscellaneous.custom_args = "-rp custom -bench 60 -plugin ignored".to_owned();
            config.game_properties.insert("pacman".to_owned(), own);

            let paths = VerificationSearchPaths::new(&config).for_game("pacman");
            let audit = ask(&config.mame_executables[0].path, &paths, &subject("pacman"));
            assert_eq!(audit.verdict, NotFound);
            let args = std::fs::read_to_string(folder.path().join("args")).unwrap();
            assert!(args.starts_with("-verifyroms\npacman\n"), "{args}");
            assert!(
                args.contains("arcade roms") && args.ends_with("-rp\ncustom\n"),
                "{args}"
            );
            assert!(
                !args.contains("bench") && !args.contains("ignored"),
                "{args}"
            );
        }
    }

    #[test]
    fn a_program_that_cannot_be_started_is_a_failure() {
        let audit = ask("/no/such/program", &[], &subject("pacman"));
        assert_eq!(audit.verdict, Failed);
        assert!(audit.failure.unwrap().contains("could not be started"));
    }

    #[test]
    #[ignore = "set OXMAMEUI_TEST_MAME to an installed MAME executable"]
    fn native_mame_audits_empty_and_custom_folders() {
        let mame = std::env::var("OXMAMEUI_TEST_MAME").expect("set OXMAMEUI_TEST_MAME");
        let folder = tempfile::tempdir().unwrap();
        let [empty, custom] = ["empty", "custom"].map(|name| folder.path().join(name));
        std::fs::create_dir(&empty).unwrap();
        std::fs::create_dir_all(custom.join("pacman")).unwrap();
        std::fs::write(custom.join("pacman/pacman.6e"), b"no such program").unwrap();

        let mut config = AppConfig {
            rom_paths: vec![empty],
            ..AppConfig::default()
        };
        let mut check = |set: &str, arguments: &str| {
            let common = &mut config.default_game_properties.miscellaneous;
            common.custom_args = format!("-noreadconfig {arguments}");
            let paths = VerificationSearchPaths::new(&config).for_game(set);
            ask(&mame, &paths, &subject(set))
        };
        assert_eq!(check("pong", "").verdict, Warning);
        assert_eq!(check("pacman", "").verdict, NotFound);
        for option in ["-rompath", "-rp", "-biospath", "-bp"] {
            let audit = check(
                "pacman",
                &format!("{option} {} -bench 60", custom.display()),
            );
            assert_eq!(audit.verdict, Failed, "{option}: {audit:?}");
            assert!(!audit.wrong.is_empty(), "{option}: {audit:?}");
        }
        // An option without its value must not start a game.
        assert_eq!(check("pacman", "-rp").verdict, Failed);
    }
}
