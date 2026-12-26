//! Background downloads that run side by side.
//!
//! Every item has its own state, so starting one never locks the others. A few
//! run at once and the rest wait their turn, which keeps public mirrors happy.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

/// Downloads of one queue that may run at the same time.
const MAX_PARALLEL: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    pub step: String,
    pub downloaded: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadState {
    Waiting,
    Running(DownloadProgress),
    Done(String),
    Failed(String),
}

impl DownloadState {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Waiting | Self::Running(_))
    }
}

/// What a job reports while it works.
pub type ProgressFn<'a> = &'a mut dyn FnMut(DownloadProgress);
type Job = Box<dyn FnOnce(ProgressFn<'_>) -> anyhow::Result<(PathBuf, String)> + Send>;

enum Message<K> {
    Progress(K, DownloadProgress),
    Finished(K, Result<(PathBuf, String), String>),
}

pub struct DownloadQueue<K> {
    waiting: VecDeque<(K, Job)>,
    running: HashSet<K>,
    states: HashMap<K, DownloadState>,
    tx: Sender<Message<K>>,
    rx: Receiver<Message<K>>,
}

impl<K: Copy + Eq + Hash + Send + 'static> Default for DownloadQueue<K> {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            waiting: VecDeque::new(),
            running: HashSet::new(),
            states: HashMap::new(),
            tx,
            rx,
        }
    }
}

impl<K: Copy + Eq + Hash + Send + 'static> DownloadQueue<K> {
    pub fn is_running(&self) -> bool {
        !self.running.is_empty() || !self.waiting.is_empty()
    }

    /// State of an item asked for in this session.
    pub fn state(&self, kind: K) -> Option<&DownloadState> {
        self.states.get(&kind)
    }

    /// Add a job. An item already waiting or running is left alone.
    pub fn add(
        &mut self,
        kind: K,
        job: impl FnOnce(ProgressFn<'_>) -> anyhow::Result<(PathBuf, String)> + Send + 'static,
    ) -> bool {
        if self.state(kind).is_some_and(DownloadState::is_active) {
            return false;
        }
        self.states.insert(kind, DownloadState::Waiting);
        self.waiting.push_back((kind, Box::new(job)));
        self.start_waiting();
        true
    }

    fn start_waiting(&mut self) {
        while self.running.len() < MAX_PARALLEL {
            let Some((kind, job)) = self.waiting.pop_front() else {
                return;
            };
            let tx = self.tx.clone();
            let spawned = std::thread::Builder::new()
                .name("oxmameui-download".to_string())
                .spawn(move || {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        job(&mut |progress| {
                            let _ = tx.send(Message::Progress(kind, progress));
                        })
                    }));
                    let result = match result {
                        Ok(Ok(installed)) => Ok(installed),
                        Ok(Err(error)) => Err(format!("{error:#}")),
                        Err(_) => Err("The download stopped unexpectedly".to_string()),
                    };
                    let _ = tx.send(Message::Finished(kind, result));
                });
            match spawned {
                Ok(_) => {
                    self.running.insert(kind);
                    self.states.insert(
                        kind,
                        DownloadState::Running(DownloadProgress {
                            step: "Connecting…".to_string(),
                            downloaded: 0,
                            total_bytes: None,
                        }),
                    );
                }
                Err(error) => {
                    self.states
                        .insert(kind, DownloadState::Failed(error.to_string()));
                }
            }
        }
    }

    /// Take in what the workers reported. Each finished item is returned once,
    /// so the application can put its path in the configuration.
    pub fn poll(&mut self) -> Vec<(K, PathBuf, String)> {
        let mut installed = Vec::new();
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Message::Progress(kind, progress) => {
                    if self.running.contains(&kind) {
                        self.states.insert(kind, DownloadState::Running(progress));
                    }
                }
                Message::Finished(kind, result) => {
                    if !self.running.remove(&kind) {
                        continue;
                    }
                    let state = match result {
                        Ok((path, note)) => {
                            installed.push((kind, path, note.clone()));
                            DownloadState::Done(note)
                        }
                        Err(error) => DownloadState::Failed(error),
                    };
                    self.states.insert(kind, state);
                }
            }
        }
        self.start_waiting();
        installed
    }
}

/// A name no other download of this process uses, for temporary files.
pub fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!(
        "{}-{}-{}",
        std::process::id(),
        timestamp,
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::time::{Duration, Instant};

    const COMPLETION_TIMEOUT: Duration = Duration::from_secs(10);

    fn wait_for_completion(queue: &mut DownloadQueue<u8>) -> Vec<u8> {
        let started = Instant::now();
        let mut completed = Vec::new();
        loop {
            completed.extend(queue.poll().into_iter().map(|(kind, _, _)| kind));
            if !queue.is_running() {
                break;
            }
            assert!(
                started.elapsed() < COMPLETION_TIMEOUT,
                "download queue did not become idle"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        completed.sort_unstable();
        completed
    }

    #[test]
    fn parallel_jobs_share_the_queue_and_later_jobs_wait_for_a_slot() {
        let mut queue = DownloadQueue::default();
        let barrier = Arc::new(Barrier::new(MAX_PARALLEL + 1));

        for kind in 0..6u8 {
            let barrier = (usize::from(kind) < MAX_PARALLEL).then(|| Arc::clone(&barrier));
            assert!(queue.add(kind, move |_| {
                if let Some(barrier) = barrier {
                    barrier.wait();
                }
                Ok((PathBuf::new(), String::new()))
            }));
        }

        assert_eq!(queue.state(5), Some(&DownloadState::Waiting));
        assert!(!queue.add(0, |_| unreachable!("an active item cannot be queued twice")));

        barrier.wait();
        assert_eq!(wait_for_completion(&mut queue), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn failed_and_panicking_jobs_are_isolated_and_can_be_retried() {
        let mut queue = DownloadQueue::default();
        assert!(queue.add(1, |_| anyhow::bail!("no such file")));
        assert!(queue.add(2, |_| panic!("broken")));
        assert!(queue.add(3, |_| Ok((PathBuf::from("x"), "fine".to_string()))));

        assert_eq!(wait_for_completion(&mut queue), vec![3]);
        assert_eq!(
            queue.state(1),
            Some(&DownloadState::Failed("no such file".to_string()))
        );
        assert!(matches!(queue.state(2), Some(DownloadState::Failed(_))));

        assert!(queue.add(1, |_| Ok((PathBuf::new(), String::new()))));
        assert_eq!(wait_for_completion(&mut queue), vec![1]);
    }

    #[test]
    fn finished_items_are_returned_once_and_stale_messages_are_ignored() {
        let mut queue = DownloadQueue::default();
        assert!(queue.add(7u8, |_| { Ok((PathBuf::from("path"), "done".to_string())) }));

        assert_eq!(wait_for_completion(&mut queue), vec![7]);
        assert_eq!(
            queue.state(7),
            Some(&DownloadState::Done("done".to_string()))
        );
        assert!(queue.poll().is_empty());

        queue
            .tx
            .send(Message::Progress(
                7,
                DownloadProgress {
                    step: "late".into(),
                    downloaded: 1,
                    total_bytes: Some(2),
                },
            ))
            .unwrap();
        queue
            .tx
            .send(Message::Finished(7, Err("late failure".into())))
            .unwrap();
        assert!(queue.poll().is_empty());
        assert_eq!(
            queue.state(7),
            Some(&DownloadState::Done("done".to_string()))
        );
    }

    #[test]
    fn progress_updates_running_state() {
        let mut queue = DownloadQueue::default();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        assert!(queue.add(9u8, move |report| {
            report(DownloadProgress {
                step: "Working".into(),
                downloaded: 10,
                total_bytes: Some(100),
            });
            let _ = started_tx.send(());
            let _ = release_rx.recv();
            Ok((PathBuf::new(), "ok".into()))
        }));
        started_rx.recv().unwrap();

        let started = Instant::now();
        loop {
            queue.poll();
            if matches!(queue.state(9), Some(DownloadState::Running(progress)) if progress.downloaded == 10)
            {
                break;
            }
            assert!(started.elapsed() < COMPLETION_TIMEOUT);
            std::thread::sleep(Duration::from_millis(5));
        }
        release_tx.send(()).unwrap();
        assert_eq!(wait_for_completion(&mut queue), vec![9]);
    }

    #[test]
    fn unique_suffixes_are_distinct() {
        let mut suffixes = std::collections::HashSet::new();
        for _ in 0..100 {
            assert!(suffixes.insert(unique_suffix()));
        }
    }
}
