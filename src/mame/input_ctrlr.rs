//! Writes OxMameUI keyboard defaults as a MAME controller configuration file.

use crate::models::AppConfig;
use crate::models::game_properties::OSDOptions;
use crate::models::keyboard::ALL_CONTROLS;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const CTRLR_NAME: &str = "oxmameui";

static NEXT_CTRLR_WRITE_ID: AtomicU64 = AtomicU64::new(0);

/// Where OxMameUI keeps its generated controller file. When MAME has a custom
/// `cfg_directory`, put the controller folder beside it so tests and portable
/// installations stay self-contained.
pub fn ctrlr_directory(config: &AppConfig) -> Result<PathBuf> {
    if let Some(cfg_path) = &config.cfg_path
        && let Some(parent) = cfg_path.parent()
        && !parent.as_os_str().is_empty()
    {
        return Ok(parent.join("oxmameui-ctrlr"));
    }
    Ok(crate::utils::data_root()
        .context("The data directory could not be determined")?
        .join("oxmameui")
        .join("ctrlr"))
}

/// Returns the directory holding `oxmameui.cfg` when the effective options ask
/// for OxMameUI keyboard bindings and at least one valid binding exists.
pub fn write_ctrlr(config: &AppConfig, options: &OSDOptions) -> Result<Option<PathBuf>> {
    if !options.use_keyboard_bindings
        || !options
            .keyboard_bindings
            .iter()
            .any(|(port, key)| is_valid_binding(port, key))
    {
        return Ok(None);
    }
    let directory = ctrlr_directory(config)?;
    write_ctrlr_atomically(&directory, &options.keyboard_bindings)?;
    Ok(Some(directory))
}

/// Render the controller XML consumed by MAME's `-ctrlr` option.
pub fn render_ctrlr_xml(bindings: &BTreeMap<String, String>) -> String {
    let mut output = String::from(
        "<?xml version=\"1.0\"?>\n<mameconfig version=\"10\">\n  <system name=\"default\">\n    <input>\n",
    );
    for (port, key) in bindings {
        if !is_valid_binding(port, key) {
            continue;
        }
        // The keys take the place of all that MAME has for a control, but the
        // buttons of the mouse have to shoot in gun games.
        let mouse = match port.as_str() {
            "P1_BUTTON1" => " OR MOUSECODE_1_BUTTON1",
            "P1_BUTTON2" => " OR MOUSECODE_1_BUTTON2",
            "P1_BUTTON3" => " OR MOUSECODE_1_BUTTON3",
            _ => "",
        };
        output.push_str(&format!(
            "      <port type=\"{port}\">\n        <newseq type=\"standard\">{key}{mouse}</newseq>\n      </port>\n"
        ));
    }
    output.push_str("    </input>\n  </system>\n</mameconfig>\n");
    output
}

fn is_valid_binding(port: &str, key: &str) -> bool {
    ALL_CONTROLS.iter().any(|control| control.port == port)
        && is_safe_token(port)
        && is_safe_token(key)
}

fn is_safe_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn write_ctrlr_atomically(
    directory: &Path,
    bindings: &BTreeMap<String, String>,
) -> Result<PathBuf> {
    fs::create_dir_all(directory)
        .with_context(|| format!("Could not create {}", directory.display()))?;
    let target = directory.join(format!("{CTRLR_NAME}.cfg"));
    let xml = render_ctrlr_xml(bindings);
    let mut partial = None;
    let mut last_error = None;
    for _ in 0..16 {
        let id = NEXT_CTRLR_WRITE_ID.fetch_add(1, Ordering::Relaxed);
        let candidate = directory.join(format!("{CTRLR_NAME}.cfg.tmp-{}-{id}", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&candidate) {
            Ok(mut file) => {
                let write_result = file.write_all(xml.as_bytes());
                drop(file);
                if let Err(error) = write_result {
                    let _ = fs::remove_file(&candidate);
                    return Err(error)
                        .with_context(|| format!("Could not write {}", candidate.display()));
                }
                partial = Some(candidate);
                break;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                last_error = Some(error);
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Could not write {}", candidate.display()));
            }
        }
    }
    let Some(partial) = partial else {
        let error = last_error.unwrap_or_else(|| {
            std::io::Error::new(
                ErrorKind::AlreadyExists,
                "temporary controller file path is unavailable",
            )
        });
        return Err(anyhow::Error::new(error))
            .with_context(|| format!("Could not write {}", target.display()));
    };
    if let Err(error) = fs::rename(&partial, &target) {
        let _ = fs::remove_file(&partial);
        return Err(error).with_context(|| format!("Could not write {}", target.display()));
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::keyboard::default_keyboard_bindings;
    use std::ffi::OsString;

    /// Write a controller file to an explicit directory (used by tests).
    pub fn write_ctrlr_in(
        directory: &Path,
        bindings: &BTreeMap<String, String>,
    ) -> Result<PathBuf> {
        write_ctrlr_atomically(directory, bindings)
    }

    fn config_in(directory: &Path) -> AppConfig {
        AppConfig {
            cfg_path: Some(directory.join("cfg")),
            ..AppConfig::default()
        }
    }

    fn bindings_with_invalid_entries() -> BTreeMap<String, String> {
        let mut bindings = default_keyboard_bindings();
        bindings.insert("P1_BUTTON1".into(), "KEYCODE_P".into());
        bindings.insert("NOT_A_PORT".into(), "KEYCODE_A".into());
        bindings.insert("P1_BUTTON2".into(), "KEYCODE_A\"><bad/>".into());
        bindings
    }

    #[test]
    fn ctrlr_xml_renders_valid_bindings_and_skips_invalid_entries() {
        let xml = render_ctrlr_xml(&bindings_with_invalid_entries());

        assert!(xml.contains("<port type=\"P1_BUTTON1\">"));
        assert!(
            xml.contains("<newseq type=\"standard\">KEYCODE_P OR MOUSECODE_1_BUTTON1</newseq>")
        );
        assert!(xml.contains("<port type=\"P1_JOYSTICK_UP\">"));
        assert!(xml.contains("<port type=\"P1_BUTTON3\">"));
        assert!(!xml.contains("NOT_A_PORT"));
        assert!(!xml.contains("<port type=\"P1_BUTTON2\">"));
        assert!(!xml.contains("<bad/>"));
    }

    #[test]
    fn disabled_or_empty_bindings_write_no_controller_file() {
        let dir = tempfile::tempdir().unwrap();
        let config = config_in(dir.path());
        let mut options = OSDOptions::default();
        assert!(!options.use_keyboard_bindings);

        assert!(write_ctrlr(&config, &options).unwrap().is_none());
        assert!(!dir.path().join("oxmameui-ctrlr").exists());

        options.use_keyboard_bindings = true;
        let written = write_ctrlr(&config, &options)
            .unwrap()
            .expect("enabled bindings should produce a controller directory");
        assert_eq!(written, dir.path().join("oxmameui-ctrlr"));
        let file = written.join("oxmameui.cfg");
        assert!(file.is_file());
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            render_ctrlr_xml(&options.keyboard_bindings)
        );

        options.keyboard_bindings.clear();
        assert!(write_ctrlr(&config, &options).unwrap().is_none());
    }

    #[test]
    fn bindings_with_no_valid_entries_write_no_controller_file() {
        let dir = tempfile::tempdir().unwrap();
        let config = config_in(dir.path());
        let mut options = OSDOptions {
            use_keyboard_bindings: true,
            ..OSDOptions::default()
        };
        options.keyboard_bindings.clear();
        options
            .keyboard_bindings
            .insert("NOT_A_PORT".into(), "KEYCODE_A".into());
        options
            .keyboard_bindings
            .insert("P1_BUTTON1".into(), "bad\"><key/>".into());

        assert!(write_ctrlr(&config, &options).unwrap().is_none());
        assert!(!dir.path().join("oxmameui-ctrlr").exists());
    }

    #[test]
    fn atomic_controller_write_replaces_the_file_and_leaves_no_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let target_dir = dir.path().join("ctrlr");
        let mut bindings = BTreeMap::new();
        bindings.insert("P1_BUTTON1".into(), "KEYCODE_A".into());

        let target = write_ctrlr_in(&target_dir, &bindings).unwrap();
        bindings.insert("P1_BUTTON1".into(), "KEYCODE_B".into());
        let target_again = write_ctrlr_in(&target_dir, &bindings).unwrap();

        assert_eq!(target, target_again);
        assert!(fs::read_to_string(&target).unwrap().contains("KEYCODE_B"));
        let names: Vec<_> = fs::read_dir(&target_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![OsString::from(format!("{CTRLR_NAME}.cfg"))]);
    }
}
