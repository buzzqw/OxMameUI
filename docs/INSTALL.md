# OxMameUI Installation

OxMameUI is supported on Linux, on X11 and Wayland, and has a new Windows build. MAME is a separate runtime dependency and is not bundled with the application. FreeBSD amd64 is currently an experimental source-build target; see [Experimental FreeBSD](#experimental-freebsd).

## AppImage (recommended for Linux)

Download the current AppImage from [GitHub Releases](https://github.com/buzzqw/OxMameUI/releases), then run:

```bash
chmod +x OxMameUI-*.AppImage
./OxMameUI-*.AppImage
```

Verify the downloaded artifact when the checksum file is available:

```bash
sha256sum -c OxMameUI-*.AppImage.sha256
```

Install MAME with your distribution package manager first. OxMameUI does not download a Linux MAME binary; the first window and **Settings → MAME & ROMs** show the command for the detected distribution:

| Distribution | Install MAME |
| --- | --- |
| Debian / Ubuntu / Linux Mint | `sudo apt update && sudo apt install mame` |
| Fedora | `sudo dnf install mame` |
| openSUSE | `sudo zypper install mame` |
| Arch Linux / Manjaro | `sudo pacman -S mame` |
| Gentoo | `sudo emerge --ask games-emulation/mame` |

If MAME is not found automatically, press **Look again** or select it under **Settings → MAME & ROMs** with **Choose it…**. On Debian and Ubuntu it is commonly installed as `/usr/games/mame`.

If FUSE is unavailable:

```bash
APPIMAGE_EXTRACT_AND_RUN=1 ./OxMameUI-*.AppImage
```

Official AppImages are built on Ubuntu 22.04 to remain compatible with glibc 2.35 and newer.

## Linux without AppImage

Unpack `OxMameUI-*-linux.tar.gz` and run `oxmameui`. It needs glibc 2.35 or newer.

## Linux on 64-bit ARM (experimental)

`OxMameUI-*-aarch64.AppImage` and `OxMameUI-*-aarch64-linux.tar.gz` are for 64-bit ARM
systems with glibc 2.35 or newer, such as a Raspberry Pi 4 or 5 with a 64-bit system. They
are used like the ones above. They have not been tried on real hardware yet.

`./build.sh arm` makes them on an x86_64 computer, with Docker or Podman.

## Native packages for Debian, Ubuntu and Fedora

The GitHub release also provides packages built inside the target distribution:

- **Debian 13 (trixie):** `OxMameUI-*-amd64-debian13.deb`
  ```bash
  sudo apt install ./OxMameUI-*-amd64-debian13.deb
  ```
- **Ubuntu 26.04 LTS:** `OxMameUI-*-amd64-ubuntu26.04.deb`
  ```bash
  sudo apt install ./OxMameUI-*-amd64-ubuntu26.04.deb
  ```
- **Fedora 45:** `OxMameUI-*-x86_64-fedora45.rpm`
  ```bash
  sudo dnf install ./OxMameUI-*-x86_64-fedora45.rpm
  ```

Each package installs the program, desktop entry, icons and man page under
`/usr`, and recommends the distribution's `mame` package.

## Windows

Unpack `OxMameUI-*-windows.zip` and run `oxmameui.exe`. If you have no MAME yet, choose **Download MAME** in the first window: OxMameUI gets the newest official release from the MAME project and sets it up. If you already have one, for example from [mamedev.org](https://www.mamedev.org/release.html), choose it with **Choose it…**. The downloads need Windows 10 (1803) or newer, which includes `curl`.

## Build from source on Linux

Requirements:

- Rust 1.88 or newer and Cargo
- MAME 0.200 or newer
- Git, CMake, `pkg-config`, and a C/C++ toolchain
- X11/XCB development libraries; Wayland libraries are recommended

### Debian and Ubuntu

```bash
sudo apt update
sudo apt install build-essential curl pkg-config cmake git mame \
    libx11-dev libx11-xcb-dev libxcb1-dev libxcb-render0-dev \
    libxcb-shape0-dev libxcb-xfixes0-dev libxrandr-dev \
    libxinerama-dev libxcursor-dev libxi-dev libxkbcommon-dev \
    libwayland-dev libudev-dev
```

### Fedora and related distributions

```bash
sudo dnf install gcc gcc-c++ curl pkgconf-pkg-config cmake git mame \
    libxcb-devel libxkbcommon-devel libX11-devel libXcursor-devel \
    libXi-devel libXinerama-devel libXrandr-devel wayland-devel \
    systemd-devel
```

### Arch Linux and related distributions

```bash
sudo pacman -S --needed base-devel git rust pkgconf mame \
    hicolor-icon-theme libglvnd libx11 libxcursor libxi \
    libxkbcommon libxkbcommon-x11 libxcb libxrender systemd-libs wayland xz
```

Install `xdg-desktop-portal` and the backend appropriate for your desktop if
native file dialogs are unavailable under Wayland.

### Compile and run

```bash
git clone https://github.com/buzzqw/OxMameUI.git
cd OxMameUI
cargo build --release --locked
./target/release/oxmameui
```

`./install-dev.sh` does this setup for you on Debian, Fedora, Arch and related distributions. It is meant for developers: it installs Rust and the libraries, builds the checkout and links it in `~/.local`. To only use OxMameUI, take the AppImage or the tar.gz.

`./build.sh` builds the current checkout and the AppImage; `./build.sh binary` and `./build.sh appimage` build just one of them. Building the program also adds it to your applications menu. On systems with a glibc newer than 2.35 the AppImage is built in an Ubuntu 22.04 container, which needs Docker or Podman.

`./build.sh windows` makes the Windows zip in a container with MinGW. `./build.sh packages` builds the native `.deb` for Debian 13 and Ubuntu 26.04 LTS and the `.rpm` for the latest Fedora in their containers; `./build.sh release` makes everything a GitHub release needs.

## Experimental FreeBSD

The whole program passes the compiler's checks for `x86_64-unknown-freebsd`, tried from Linux with the headers of FreeBSD 14, and MAME is available from FreeBSD Ports. It is not a supported platform yet: nobody has linked and run it on FreeBSD, there are no ready-made packages, and **Download MAME** is not available there.

Install the likely build and runtime dependencies:

```sh
pkg install git rust cmake pkgconf mame mesa-libs \
    libX11 libXcursor libXi libXinerama libXrandr libxcb \
    libxkbcommon wayland libudev-devd
```

`libudev-devd` is for gamepads; the build stops without it.

Then build from source:

```sh
git clone https://github.com/buzzqw/OxMameUI.git
cd OxMameUI
cargo build --release --locked
cargo test --locked
./target/release/oxmameui
```

OxMameUI searches `/usr/local/bin/mame`, the standard FreeBSD package location. Use the `Auto` or `OpenGL` graphics backend initially. File dialogs may also require a working D-Bus/XDG Desktop Portal setup.

Before FreeBSD can be promoted from experimental to supported, it still needs native verification of the UI, file picker, `mame -listxml`, ROM scanning, verification, game launch, report opening, and BGFX/OpenGL paths. OpenBSD, NetBSD, and DragonFly BSD remain untested and must not be assumed compatible from the FreeBSD result.

References: [Rust FreeBSD target](https://doc.rust-lang.org/rustc/platform-support/freebsd.html), [FreeBSD MAME port](https://github.com/freebsd/freebsd-ports/tree/main/emulators/mame).

## Initial configuration

The setup that opens at the first start does it with you. The [manual](MANUAL.md) explains each step and the settings. Technical details follow.

**Automatic MAME downloads** (first window, or Settings → MAME & ROMs) are available on Windows only and need `curl`; they fetch the official MAME releases. Downloaded versions live in `%APPDATA%\oxmameui\mame\<version>\` and never change any other MAME. On Linux, MAME is installed and updated with the package manager of the distribution; OxMameUI only shows the commands and uses the installed executable.

**The MAME folder.** ROMs, saves, controls and pictures have one folder, shown in Settings → MAME & ROMs as **MAME folder**. The first setup makes `~/mame` (`C:\Users\<name>\mame` on Windows) with everything in it, or uses the one you have: it looks for `mame.ini` beside MAME, beside the ROM folder, in `~/mame`, in `~/.mame` and in `/etc/mame`, and reads the places from it and from `ui.ini`. Neither file is ever changed. After that OxMameUI passes its own places to MAME; MAME still reads every other option from `mame.ini`. To take the places from the file once more, press **Read mame.ini again**.

If the setup is skipped and there is no `mame.ini`, settings, high scores and saves go to `~/.local/share/oxmameui/mame-files/` (`%APPDATA%\oxmameui\mame-files\` for a MAME downloaded on Windows), which stays when a version is removed. If your home folder already has an `nvram` folder of MAME, it is used as before.

**ROM set check** (Verification → Find the right MAME version) downloads official MAME `-listxml` data packages and caches them under `~/.local/share/oxmameui/mame-versions/`.

The last completed scan is cached in `~/.local/share/oxmameui/cache/last-rom-set.json` for faster startup; it is invalidated automatically when MAME or the ROM files change.

**Videos of the games** need `ffmpeg` or `mpv`, and `ffmpeg` to make new ones, from the package manager on Linux. On Windows put the folder of `ffmpeg.exe` in the `PATH`. Everything else works without them.

**Support files** can be downloaded for the active MAME version from **Settings → Images & data → Data files**: CatVer (Progetto-Snaps), history.xml (arcade-history.com), hiscore.dat (official MAME tag), gameinit.dat and command.dat (MAME Support Files), and a modern cheat XML pack for MAME's cheat plugin. mameinfo.dat comes from its author's GitHub repository (needs `7z`).

**Keyboard defaults** in **Settings → Controls** are stored in OxMameUI's config and written as a managed MAME controller file when enabled. They override MAME's `default.cfg` only while “Use OxMameUI keyboard defaults” is on.

See [MAME folder structure](MAME_FOLDER_STRUCTURE.md) for the supported directory types.

## Troubleshooting

### MAME is not detected

Confirm that it runs independently:

```bash
mame -version
```

Then select the executable manually. Common locations include `/usr/games/mame`, `/usr/bin/mame`, and `/usr/local/bin/mame`.

### Build fails

```bash
rustc --version
cargo clean
cargo build --release --locked
```

Check the first native-library or `pkg-config` error and install the matching development package for your operating system.

### AppImage reports a missing GLIBC version

Use the AppImage attached to the GitHub release. Locally built AppImages inherit the builder's glibc requirements and may not run on older distributions.

For usage information, see the [manual](MANUAL.md).
