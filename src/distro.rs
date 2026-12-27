//! Recognising the Linux distribution to suggest the right MAME package.

use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distro {
    Debian,
    Fedora,
    OpenSuse,
    Arch,
    Gentoo,
}

impl Distro {
    pub const ALL: [Distro; 5] = [
        Distro::Debian,
        Distro::Fedora,
        Distro::OpenSuse,
        Distro::Arch,
        Distro::Gentoo,
    ];

    /// The package manager command that installs MAME on this distribution.
    pub fn command(self) -> &'static str {
        match self {
            Self::Debian => "sudo apt update && sudo apt install mame",
            Self::Fedora => "sudo dnf install mame",
            Self::OpenSuse => "sudo zypper install mame",
            Self::Arch => "sudo pacman -S mame",
            Self::Gentoo => "sudo emerge --ask games-emulation/mame",
        }
    }

    /// The distribution detected on this computer, if it is one of the
    /// supported families.
    pub fn detected() -> Option<Self> {
        *DETECTED
    }
}

static DETECTED: LazyLock<Option<Distro>> = LazyLock::new(|| {
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    detect_from_os_release(&text)
});

fn detect_from_os_release(text: &str) -> Option<Distro> {
    let mut id = String::new();
    let mut id_like = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("ID=") {
            id = clean_value(value);
        } else if let Some(value) = line.strip_prefix("ID_LIKE=") {
            id_like = clean_value(value);
        }
    }
    detect_from_names(&id, &id_like)
}

fn clean_value(value: &str) -> String {
    value
        .trim()
        .trim_matches(|character| character == '"' || character == '\'')
        .to_ascii_lowercase()
}

fn detect_from_names(id: &str, id_like: &str) -> Option<Distro> {
    let mut names = id.split_whitespace();
    if let Some(found) = names.find_map(distro_for_name) {
        return Some(found);
    }
    id_like.split_whitespace().find_map(distro_for_name)
}

fn distro_for_name(name: &str) -> Option<Distro> {
    match name {
        "arch" | "manjaro" | "endeavouros" | "garuda" | "cachyos" | "artix" | "arcolinux"
        | "archcraft" | "blackarch" => Some(Distro::Arch),
        "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "kali"
        | "raspbian" | "neon" | "mx" | "pureos" | "deepin" | "devuan" | "tuxedo" => {
            Some(Distro::Debian)
        }
        "fedora" | "nobara" | "bazzite" | "ultramarine" | "rhel" | "centos" | "rocky"
        | "almalinux" | "oracle" => Some(Distro::Fedora),
        "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" | "sles" | "sled" => {
            Some(Distro::OpenSuse)
        }
        "gentoo" | "funtoo" | "calculate" | "pentoo" => Some(Distro::Gentoo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_supported_distribution_families() {
        assert_eq!(
            detect_from_os_release("ID=ubuntu\nID_LIKE=debian\n"),
            Some(Distro::Debian)
        );
        assert_eq!(
            detect_from_os_release("ID=\"linuxmint\"\nID_LIKE=\"ubuntu debian\"\n"),
            Some(Distro::Debian)
        );
        assert_eq!(detect_from_os_release("ID=fedora\n"), Some(Distro::Fedora));
        assert_eq!(
            detect_from_os_release("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"),
            Some(Distro::OpenSuse)
        );
        assert_eq!(
            detect_from_os_release("ID=manjaro\nID_LIKE=arch\n"),
            Some(Distro::Arch)
        );
        assert_eq!(detect_from_os_release("ID=gentoo\n"), Some(Distro::Gentoo));
        assert_eq!(detect_from_os_release("ID=unknown\n"), None);
    }

    #[test]
    fn every_distribution_has_an_install_command() {
        for distro in Distro::ALL {
            let command = distro.command();
            assert!(command.starts_with("sudo "), "{command}");
            assert!(
                command.contains("install")
                    || command.contains("-S ")
                    || command.contains("emerge"),
                "{command}"
            );
            assert!(command.contains("mame"), "{command}");
        }
    }
}
