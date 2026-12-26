//! The file with the settings: written so that it is never half there, and
//! copied before something in it is lost.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What the names of the copies begin with; the time follows.
pub const COPY_PREFIX: &str = "config.toml.backup-";

/// So many copies of the same second have a name.
const MOST_IN_A_SECOND: usize = 100;

/// More links than this one after the other lead in a circle.
const MOST_LINKS: usize = 40;

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Put `contents` in the file at `path`. After a crash it has either the old
/// contents or the new.
pub fn replace(path: &Path, contents: &str) -> io::Result<()> {
    let place = end_of_links(path)?;
    let folder = folder_of(&place);
    fs::create_dir_all(folder)?;
    let mut new = tempfile::Builder::new()
        .prefix(".oxmameui-")
        .tempfile_in(folder)?;
    new.write_all(contents.as_bytes())?;
    if let Ok(old) = place.metadata() {
        // Some file systems know no permissions.
        let _ = new.as_file().set_permissions(old.permissions());
    }
    // It must be on the disk before it takes the name of the old one.
    new.as_file().sync_all()?;
    new.persist(&place)?;
    // The new name too, where a folder can be written out like a file.
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    Ok(())
}

/// Where the links at `path` lead, even if there is no file yet. Programs that
/// look after settings leave such links, and they are to stay.
fn end_of_links(path: &Path) -> io::Result<PathBuf> {
    let mut place = path.to_owned();
    for _ in 0..MOST_LINKS {
        match place.read_link() {
            // An absolute link takes the place of the folder.
            Ok(link) => place = folder_of(&place).join(link),
            Err(_) => return Ok(place),
        }
    }
    Err(io::Error::other("the links of this file lead in a circle"))
}

/// The names for copies made now, in the order to try them.
fn copy_names() -> impl Iterator<Item = String> {
    let now = time::OffsetDateTime::now_utc();
    let (hour, minute, second) = now.to_hms();
    let date = now.date().to_string().replace('-', "");
    let name = format!("{COPY_PREFIX}{date}-{hour:02}{minute:02}{second:02}");
    (0..MOST_IN_A_SECOND).map(move |copy| match copy {
        0 => name.clone(),
        _ => format!("{name}-{copy}"),
    })
}

/// Keep `contents` beside the file they were read from. If a copy of an
/// earlier start is the same, that is enough.
pub fn keep_copy(path: &Path, contents: &[u8]) -> io::Result<PathBuf> {
    let folder = folder_of(path);
    let is_the_same = |copy: &fs::DirEntry| {
        let named = copy.file_name().to_string_lossy().starts_with(COPY_PREFIX);
        // A link could lead to the very file that is about to change.
        let is_file = copy.file_type().is_ok_and(|kind| kind.is_file());
        named && is_file && fs::read(copy.path()).is_ok_and(|kept| kept == contents)
    };
    if let Some(copy) = folder.read_dir()?.flatten().find(is_the_same) {
        return Ok(copy.path());
    }
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(contents)?;
    new.as_file().sync_all()?;
    for name in copy_names() {
        let copy = folder.join(name);
        match new.persist_noclobber(&copy) {
            Ok(_) => return Ok(copy),
            Err(taken) if taken.error.kind() == io::ErrorKind::AlreadyExists => new = taken.file,
            Err(failed) => return Err(failed.error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Give a file that cannot be read the name of a copy, so that it is not lost
/// when the settings are saved.
pub fn move_aside(path: &Path) -> io::Result<PathBuf> {
    let free = copy_names()
        .map(|name| path.with_file_name(name))
        .find(|copy| copy.symlink_metadata().is_err())
        .ok_or(io::ErrorKind::AlreadyExists)?;
    fs::rename(path, &free)?;
    Ok(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_one_moment_do_not_replace_each_other() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        let contents = ["a", "b", "c", "a"].map(str::as_bytes);
        let copies = contents.map(|contents| keep_copy(&path, contents).unwrap());
        assert_eq!(copies[0], copies[3]);
        for (copy, contents) in copies.iter().zip(contents) {
            assert_eq!(fs::read(copy).unwrap(), contents);
        }
        assert_eq!(folder.path().read_dir().unwrap().count(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn links_in_a_circle_are_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let [one, two] = ["one", "two"].map(|name| folder.path().join(name));
        std::os::unix::fs::symlink(&one, &two).unwrap();
        std::os::unix::fs::symlink("two", &one).unwrap();
        assert!(replace(&one, "x").is_err());
    }
}
