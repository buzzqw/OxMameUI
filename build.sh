#!/bin/bash
#
# Build OxMameUI from the current checkout:
#   ./build.sh            the program and the AppImage
#   ./build.sh binary     only the program (target/release/oxmameui)
#   ./build.sh menu       only the menu entry, for a program already built
#   ./build.sh appimage   only the AppImage, with a plain tar.gz beside it
#   ./build.sh windows    the Windows program, in a container
#   ./build.sh arm        AppImage and tar.gz for 64-bit ARM Linux, in containers
#   ./build.sh packages   Debian 13, Ubuntu LTS and Fedora native packages
#   ./build.sh release    what a GitHub release needs: Windows zip, Linux tar.gz,
#                         AppImage, .deb/.rpm packages with checksums, and the program
#
# Building the program also puts it in the applications menu of this user, and
# in ~/.local/bin as "oxmameui".
#
# The source is built as it is: run "git pull" first for the newest commits.
# Use ./install-dev.sh to set up the development environment.

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"

# Official AppImages target glibc 2.35 (Ubuntu 22.04); see build-appimage.sh.
MAX_PORTABLE_GLIBC="2.35"

usage() {
    sed -n '3,18s/^# \{0,1\}//p' build.sh
}

fail() {
    echo "[ERROR] $1" >&2
    exit 1
}

build_binary() {
    command -v cargo >/dev/null 2>&1 || fail "cargo not found. Run ./install-dev.sh first."
    echo "[INFO] Building the program..."
    cargo build --release --locked --bin oxmameui
    echo "[SUCCESS] Program built: ${CARGO_TARGET_DIR:-target}/release/oxmameui"
    create_menu_entry
}

# Link the built program from the applications menu and ~/.local/bin.
create_menu_entry() {
    local program data size line link="${HOME}/.local/bin/oxmameui"
    program=$(realpath -- "${CARGO_TARGET_DIR:-target}/release/oxmameui" 2>/dev/null) &&
        [[ -x "${program}" ]] || fail "Program not built yet. Run ./build.sh binary first."
    data="${XDG_DATA_HOME:-${HOME}/.local/share}"

    for size in 16x16 32x32 48x48 64x64 128x128 256x256; do
        install -Dm644 "assets/icons/${size}/oxmameui.png" \
            "${data}/icons/hicolor/${size}/apps/oxmameui.png"
    done
    install -Dm644 assets/oxmameui.svg "${data}/icons/hicolor/scalable/apps/oxmameui.svg"

    mkdir -p "${data}/applications"
    while IFS= read -r line; do
        [[ "${line}" != Exec=* ]] || line="Exec=\"${program}\""
        printf '%s\n' "${line}"
    done < oxmameui.desktop > "${data}/applications/oxmameui.desktop"

    mkdir -p "${HOME}/.local/bin"
    if [[ -e "${link}" && ! -L "${link}" ]]; then
        echo "[WARNING] ${link} is not a link: left as it is." >&2
    else
        ln -sfn -- "${program}" "${link}"
    fi

    # Menus notice the change by themselves, sooner with these.
    update-desktop-database "${data}/applications" >/dev/null 2>&1 || true
    gtk-update-icon-cache -q -t -f "${data}/icons/hicolor" >/dev/null 2>&1 || true
    echo "[SUCCESS] OxMameUI is in the applications menu."
}

host_glibc_is_portable() {
    local host
    host=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}')
    [[ -n "${host}" ]] && printf '%s\n%s\n' "${host}" "${MAX_PORTABLE_GLIBC}" | sort -C -V
}

build_appimage() {
    if [[ "${SKIP_GLIBC_CHECK:-0}" == "1" ]] || host_glibc_is_portable; then
        ./build-appimage.sh
    else
        echo "[INFO] This system's glibc is too new for a portable AppImage; using a container."
        ./build-appimage-docker.sh
    fi
}

build_release() {
    local version file
    version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
    [[ -n "${version}" ]] || fail "Could not determine the version from Cargo.toml."
    build_binary
    build_appimage
    ./build-windows-docker.sh
    ./build-arm-docker.sh
    ./build-linux-packages-docker.sh
    local -a files=(
        "OxMameUI-${version}-$(uname -m).AppImage"
        "OxMameUI-${version}-$(uname -m)-linux.tar.gz"
        "OxMameUI-${version}-x86_64-windows.zip"
        "OxMameUI-${version}-aarch64.AppImage"
        "OxMameUI-${version}-aarch64-linux.tar.gz"
    )
    shopt -s nullglob
    local -a debs=(
        OxMameUI-"${version}"-amd64-debian*.deb
        OxMameUI-"${version}"-amd64-ubuntu*.deb
    )
    local -a rpms=(OxMameUI-"${version}"-x86_64-fedora*.rpm)
    shopt -u nullglob
    (( ${#debs[@]} == 2 )) || fail "Expected the Debian 13 and Ubuntu LTS .deb packages."
    (( ${#rpms[@]} == 1 )) || fail "Expected the Fedora .rpm package."
    files+=("${debs[@]}" "${rpms[@]}")
    for file in "${files[@]}"; do
        [[ -f "${file}" ]] || fail "Missing build output: ${file}"
        sha256sum -- "${file}" > "${file}.sha256"
        echo "[SUCCESS] ${file}"
    done
}

case "${1:-all}" in
    all)
        build_binary
        build_appimage
        ;;
    binary) build_binary ;;
    menu) create_menu_entry ;;
    appimage) build_appimage ;;
    windows) ./build-windows-docker.sh ;;
    arm) ./build-arm-docker.sh ;;
    packages) ./build-linux-packages-docker.sh ;;
    release) build_release ;;
    -h|--help) usage ;;
    *)
        usage >&2
        fail "Unknown option: $1"
        ;;
esac
