//! Checking downloaded files against a published SHA-256 digest.

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Lower-case hexadecimal SHA-256 of a file, read in small pieces so a large
/// archive is never all in memory.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        File::open(path).with_context(|| format!("Could not open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(to_hex(&hasher.finalize()))
}

/// Bytes in lower-case hexadecimal.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Check that `path` has the expected digest. Digests are hexadecimal, with
/// or without a leading `sha256:` or `sha256=` marker, and in any case.
pub fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let Some(expected) = normalize(expected) else {
        bail!("The published checksum is not a SHA-256 digest");
    };
    let actual = sha256_file(path)?;
    if actual != expected {
        bail!(
            "The downloaded file is not the published one: expected SHA-256 {}, got {}",
            expected,
            actual
        );
    }
    Ok(())
}

pub fn normalize(digest: &str) -> Option<String> {
    let digest = digest.trim();
    let digest = digest
        .strip_prefix("sha256:")
        .or_else(|| digest.strip_prefix("sha256="))
        .unwrap_or(digest);
    (digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| digest.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_are_checked_in_any_case_and_with_a_marker() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file.bin");
        std::fs::write(&path, b"hello").unwrap();
        let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        verify_sha256(&path, digest).unwrap();
        verify_sha256(&path, &format!("sha256:{}", digest.to_uppercase())).unwrap();
        assert!(verify_sha256(&path, &"0".repeat(64)).is_err());
        assert!(verify_sha256(&path, "not a digest").is_err());
    }
}
