//! Finds the MAME programs on this computer.

use crate::{tr, trf};
use std::collections::HashSet;
use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};

/// A MAME that answered when it was asked for its version.
pub struct FoundMame {
    pub path: String,
    pub version: String,
}

/// What the program is called, the usual names first.
const NAMES: [&str; 4] = ["mame", "mame64", "sdlmame", "advmame"];

/// Where Linux and BSD systems put it: packages, then what was built by hand.
const UNIX_FOLDERS: [&str; 8] = [
    "/usr/bin",
    "/usr/games",
    "/snap/bin",
    "/flatpak/bin",
    "/usr/local/bin",
    "/usr/local/games",
    "/opt/mame/bin",
    "/opt/mame",
];

/// Every working MAME in the usual places and on the search path. This starts
/// each of them, so it takes a moment.
pub fn find_mame_executables() -> Vec<FoundMame> {
    let works = |program: PathBuf| {
        let path = program.to_str()?.to_owned();
        let version = mame_version(&path).ok()?;
        Some(FoundMame { path, version })
    };
    programs_in(&usual_folders())
        .into_iter()
        .filter_map(works)
        .collect()
}

fn usual_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if cfg!(windows) {
        // There is no standard place.
        folders.push(r"C:\mame".into());
        for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            folders.extend(std::env::var_os(variable).map(|root| Path::new(&root).join("mame")));
        }
        let this = std::env::current_exe().unwrap_or_default();
        folders.extend(
            this.parent()
                .into_iter()
                .flat_map(|own| [own.into(), own.join("mame")]),
        );
    } else {
        folders.extend(UNIX_FOLDERS.map(PathBuf::from));
    }
    if let Some(home) = dirs::home_dir() {
        folders.extend([".local/bin", "bin", "mame"].map(|name| home.join(name)));
    }
    if let Some(path) = std::env::var_os("PATH") {
        // An empty part means the current folder, which can be anything.
        folders.extend(std::env::split_paths(&path).filter(|folder| folder.is_absolute()));
    }
    folders
}

/// The files in these folders that are called like MAME. One that can be
/// reached in several ways is there once.
fn programs_in(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut known = HashSet::new();
    let mut programs = Vec::new();
    for folder in folders {
        let files = folder.read_dir().into_iter().flatten().flatten();
        let mut here: Vec<(usize, PathBuf)> = files
            .filter_map(|file| Some((rank(file.file_name().to_str()?)?, file.path())))
            .filter(|(_, path)| path.is_file())
            .collect();
        here.sort();
        let real = |path: &PathBuf| path.canonicalize().unwrap_or_else(|_| path.clone());
        programs.extend(
            here.into_iter()
                .map(|(_, path)| path)
                .filter(|path| known.insert(real(path))),
        );
    }
    programs
}

/// How usual a file name is for MAME, 0 being the most; nothing if it is not
/// one. Some have the version behind, such as `mame0289`.
fn rank(file_name: &str) -> Option<usize> {
    let name = if cfg!(windows) {
        file_name.to_lowercase()
    } else {
        file_name.to_owned()
    };
    let name = name.strip_suffix(EXE_SUFFIX)?;
    let versioned = || {
        let version = name.strip_prefix("mame")?;
        let is_number = version.bytes().all(|digit| digit.is_ascii_digit());
        is_number.then_some(NAMES.len())
    };
    NAMES
        .iter()
        .position(|usual| *usual == name)
        .or_else(versioned)
}

/// Where a dialog to choose MAME opens.
pub fn folder_to_browse() -> &'static str {
    let has_mame = |folder: &&&str| Path::new(folder).join("mame").is_file();
    UNIX_FOLDERS.iter().find(has_mame).unwrap_or(&"/usr")
}

/// The program that is meant by `chosen`: itself, or the MAME in that folder.
pub fn program_at(chosen: &str) -> String {
    let inside = NAMES.map(|name| Path::new(chosen).join(format!("{name}{EXE_SUFFIX}")));
    let found = inside.iter().find(|program| program.is_file());
    found.map_or_else(
        || chosen.to_owned(),
        |program| program.display().to_string(),
    )
}

/// Ask a program for its version, which also shows whether it is a MAME that
/// works.
pub fn mame_version(chosen: &str) -> Result<String, String> {
    let program = program_at(chosen);
    if !Path::new(&program).exists() {
        return Err(tr!("There is no such file.").to_owned());
    }
    let answer = crate::utils::process::command(&program)
        .arg("-version")
        .output()
        .map_err(|error| trf!("It cannot be started: {}", error))?;
    if answer.status.success() {
        Ok(version_in(&String::from_utf8_lossy(&answer.stdout)))
    } else {
        let messages = String::from_utf8_lossy(&answer.stderr);
        let reason = messages.lines().find(|line| !line.trim().is_empty());
        Err(trf!(
            "It failed: {}",
            reason.unwrap_or("no reason given").trim()
        ))
    }
}

/// The line with the version, such as `0.289 (mame0289)`. At its first start a
/// MAME of a Linux package writes about its settings before.
fn version_in(answer: &str) -> String {
    let lines = || {
        answer
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
    };
    let version = lines().find(|line| line.starts_with(|first: char| first.is_ascii_digit()));
    version
        .or_else(|| lines().next())
        .unwrap_or(tr!("Unknown version"))
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(name: &str) -> String {
        format!("{name}{EXE_SUFFIX}")
    }

    #[test]
    fn programs_called_like_mame_are_found_in_order_and_once() {
        let folder = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|name| folder.path().join(name));
        std::fs::create_dir_all(first.join(exe("mame64"))).unwrap();
        std::fs::create_dir(&second).unwrap();
        for name in [
            "mame0289",
            "mame",
            "advmame",
            "mame-tools",
            "mamed",
            "chdman",
        ] {
            std::fs::write(first.join(exe(name)), "").unwrap();
        }
        std::fs::write(second.join(exe("mame")), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(first.join("mame"), second.join("mame64")).unwrap();

        let folders = [
            first.clone(),
            folder.path().join("absent"),
            second.clone(),
            first.clone(),
        ];
        let expected = [
            first.join(exe("mame")),
            first.join(exe("advmame")),
            first.join(exe("mame0289")),
            second.join(exe("mame")),
        ];
        assert_eq!(programs_in(&folders), expected);
    }

    #[test]
    fn a_folder_stands_for_the_mame_in_it() {
        let folder = tempfile::tempdir().unwrap();
        let chosen = folder.path().to_str().unwrap();
        assert_eq!(program_at(chosen), chosen);
        let program = folder.path().join(exe("mame64"));
        std::fs::write(&program, "").unwrap();
        let program = program.to_str().unwrap();
        assert_eq!(program_at(chosen), program);
        assert_eq!(program_at(program), program);
    }

    #[test]
    fn the_version_is_found_among_other_words() {
        for (answer, version) in [
            ("0.289 (mame0289)\n", "0.289 (mame0289)"),
            (
                "Creating /home/me/.mame\n\n 0.289 (unknown)\n",
                "0.289 (unknown)",
            ),
            ("AdvanceMAME 3.9\n", "AdvanceMAME 3.9"),
            ("", "Unknown version"),
        ] {
            assert_eq!(version_in(answer), version);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_work_tells_why() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("mame");
        let path = program.to_str().unwrap();
        assert!(mame_version(path).unwrap_err().contains("no such file"));
        crate::testing::write_executable_script(
            &program,
            "#!/bin/sh\necho >&2\necho no >&2\nexit 1\n",
        );
        assert_eq!(mame_version(path).unwrap_err(), "It failed: no");
        crate::testing::write_executable_script(&program, "#!/bin/sh\necho \"0.289 $1\"\n");
        assert_eq!(mame_version(path).unwrap(), "0.289 -version");
    }
}
