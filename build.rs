//! Numbers the build after the commits behind it.

use std::path::Path;
use std::process::Command;

/// Lets a build without the git history, such as a package, give the number.
const OVERRIDE: &str = "OXMAMEUI_COMMITS";

/// The number of the version before the first commit.
const BEFORE_FIRST_COMMIT: u32 = 13;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={OVERRIDE}");
    let commits = std::env::var(OVERRIDE)
        .ok()
        .or_else(commit_count)
        .and_then(|count| count.parse::<u32>().ok());
    let version = match commits {
        Some(count) => format!("1.0.{}", BEFORE_FIRST_COMMIT + count),
        None => "1.0".to_string(),
    };
    println!("cargo:rustc-env=OXMAMEUI_VERSION={version}");
}

fn commit_count() -> Option<String> {
    // Sources unpacked inside some other repository must not count its commits.
    if !Path::new(".git").exists() || git(&["rev-parse", "--is-shallow-repository"])? != "false" {
        return None;
    }
    // Both change with a commit or a change of branch.
    for file in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", file])
            && Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    git(&["rev-list", "--count", "HEAD"])
}

fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !text.is_empty()).then_some(text)
}
