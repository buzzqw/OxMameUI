//! Optional check for a newer OxMameUI and MAME release.

use crate::tr;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

const RELEASES_API: &str = "https://api.github.com/repos/buzzqw/OxMameUI/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundUpdates {
    pub ui_latest: Option<String>,
    pub ui_url: Option<String>,
    pub mame_latest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Done(FoundUpdates),
    Failed(String),
}

pub struct UpdateChecker {
    pub status: UpdateStatus,
    receiver: Option<Receiver<Result<FoundUpdates, String>>>,
}

impl Default for UpdateChecker {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            receiver: None,
        }
    }
}

impl UpdateChecker {
    pub fn start(&mut self) {
        if self.is_busy() {
            return;
        }
        self.status = UpdateStatus::Checking;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        let _ = std::thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                let _ = sender.send(check());
            });
    }

    pub fn poll(&mut self) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                self.receiver = None;
                self.status = match result {
                    Ok(found) => UpdateStatus::Done(found),
                    Err(reason) => UpdateStatus::Failed(reason),
                };
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                self.status =
                    UpdateStatus::Failed(tr!("The update check stopped unexpectedly").to_owned());
            }
        }
    }

    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }
}

fn check() -> Result<FoundUpdates, String> {
    let (ui_latest, ui_url) = match latest_ui_release() {
        Ok((version, url)) => (version, url),
        Err(error) => return Err(format!("{error:#}")),
    };
    let mame_latest = match crate::mame::version_manager::fetch_packages() {
        Ok(packages) => packages.into_iter().next().map(|package| package.version),
        Err(_) => None,
    };
    Ok(FoundUpdates {
        ui_latest: Some(ui_latest),
        ui_url,
        mame_latest,
    })
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: Option<String>,
}

fn latest_ui_release() -> Result<(String, Option<String>)> {
    let output = crate::utils::process::command("curl")
        .args([
            "-fsSL",
            "--max-time",
            "30",
            "--connect-timeout",
            "10",
            RELEASES_API,
        ])
        .output()
        .context("curl is required to check for updates")?;
    if !output.status.success() {
        bail!("GitHub could not be asked for the latest release");
    }
    let release: Release = serde_json::from_slice(&output.stdout)
        .context("The release information could not be read")?;
    let version = release.tag_name.trim().trim_start_matches('v').to_owned();
    Ok((version, release.html_url))
}

/// Compare version numbers such as `1.0.25` or `v1.0.26`; a newer one is
/// greater. Non-numeric suffixes are ignored for the comparison.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let parts = |version: &str| -> Vec<u32> {
        version
            .trim()
            .trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect()
    };
    let (candidate, current) = (parts(candidate), parts(current));
    let length = candidate.len().max(current.len());
    for index in 0..length {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

/// How long the UI waits before asking again while a check is running.
pub const POLL_INTERVAL: Duration = Duration::from_millis(100);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions_compare_by_their_numbers() {
        assert!(is_newer("1.0.26", "1.0.25"));
        assert!(is_newer("v1.0.26", "1.0.25"));
        assert!(is_newer("1.1", "1.0.25"));
        assert!(!is_newer("1.0.25", "1.0.25"));
        assert!(!is_newer("1.0.24", "1.0.25"));
        assert!(!is_newer("not a version", "1.0.25"));
    }
}
