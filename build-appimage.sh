#!/bin/bash
#
# Build a portable OxMameUI AppImage (bundles oxmameui + GUI libraries) and a
# plain tar.gz of the same program.
# MAME itself is NOT bundled — install separately or set the path in app settings.
#
# For best portability across distros, prefer building inside Ubuntu 22.04 (CI/container).
# Building on Gentoo works for local use but may target a newer glibc.

set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m'

print_status() { echo -e "${BLUE}[INFO]${NC} $1"; }
print_success() { echo -e "${GREEN}[SUCCESS]${NC} $1"; }
print_warning() { echo -e "${YELLOW}[WARNING]${NC} $1"; }
print_error() { echo -e "${RED}[ERROR]${NC} $1"; }

# Portable AppImages should be built on glibc <= 2.35 (Ubuntu 22.04).
# Building on newer hosts (e.g. Gentoo 2.43) breaks older distros at runtime.
MAX_PORTABLE_GLIBC="2.35"

glibc_version() {
    getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}'
}

glibc_ge() {
    # Returns 0 when $1 >= $2 (version compare).
    printf '%s\n%s\n' "$2" "$1" | sort -C -V
}

check_build_host_glibc() {
    if [[ "${SKIP_GLIBC_CHECK:-0}" == "1" ]]; then
        return 0
    fi

    local host_glibc
    host_glibc=$(glibc_version || true)
    if [[ -z "${host_glibc}" ]]; then
        return 0
    fi

    if glibc_ge "${host_glibc}" "${MAX_PORTABLE_GLIBC}" && [[ "${host_glibc}" != "${MAX_PORTABLE_GLIBC}" ]]; then
        print_warning "Host glibc ${host_glibc} is newer than portable target ${MAX_PORTABLE_GLIBC}."
        print_warning "AppImages built here may fail on older Linux (e.g. GLIBC_2.43 not found)."
        print_warning "Use one of:"
        print_warning "  ./build-appimage-docker.sh     # Ubuntu 22.04 container"
        print_warning "  gh workflow run appimage.yml -f build_tag=v${VERSION} -f upload_to_release=false"
        print_error "Refusing to build. Set SKIP_GLIBC_CHECK=1 to override (not recommended for release)."
        exit 1
    fi
}

if [[ ! -f Cargo.toml ]]; then
    print_error "Cargo.toml not found. Run this script from the project root."
    exit 1
fi

VERSION=$(grep '^version = ' Cargo.toml | cut -d'"' -f2)
if [[ -z "${VERSION}" ]]; then
    print_error "Could not determine package version from Cargo.toml."
    exit 1
fi
ARCH=$(uname -m)
BUILD_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
APPIMAGE_NAME="OxMameUI-${VERSION}-${ARCH}.AppImage"
TARBALL_NAME="OxMameUI-${VERSION}-${ARCH}-linux"
APPDIR="${APPDIR:-AppDir}"
TOOLS_DIR="${TOOLS_DIR:-${HOME}/.cache/oxmameui-appimage-tools}"
LINUXDEPLOY_RELEASE="${LINUXDEPLOY_RELEASE:-1-alpha-20251107-1}"
LINUXDEPLOY="${TOOLS_DIR}/linuxdeploy-${ARCH}.AppImage"

linuxdeploy_sha256() {
    if [[ -n "${LINUXDEPLOY_SHA256:-}" ]]; then
        printf '%s\n' "${LINUXDEPLOY_SHA256}"
        return 0
    fi
    case "${ARCH}:${LINUXDEPLOY_RELEASE}" in
        x86_64:1-alpha-20251107-1)
            printf '%s\n' "c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d"
            ;;
        aarch64:1-alpha-20251107-1)
            printf '%s\n' "620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff"
            ;;
        *)
            print_error "No pinned SHA256 for linuxdeploy ${LINUXDEPLOY_RELEASE} (${ARCH}); set LINUXDEPLOY_SHA256." >&2
            return 1
            ;;
    esac
}

verify_sha256() {
    local file="$1"
    local expected="$2"
    local actual

    actual=$(sha256sum -- "${file}" | awk '{print $1}')
    [[ "${actual}" == "${expected}" ]]
}

download_if_missing() {
    local url="$1"
    local dest="$2"
    local expected_sha="$3"
    local tmp_dest="${dest}.tmp.$$"

    if [[ -s "${dest}" ]]; then
        if ! verify_sha256 "${dest}" "${expected_sha}"; then
            print_error "Checksum mismatch for cached ${dest}; remove it and retry."
            exit 1
        fi
        chmod +x -- "${dest}" || {
            print_error "Could not make ${dest} executable."
            exit 1
        }
        return 0
    fi

    print_status "Downloading $(basename "${dest}")..."
    mkdir -p -- "$(dirname "${dest}")"

    rm -f -- "${tmp_dest}"
    if command -v curl >/dev/null 2>&1; then
        if ! curl -fsSL --retry 3 -o "${tmp_dest}" "${url}"; then
            rm -f -- "${tmp_dest}"
            print_error "Failed to download ${url}"
            exit 1
        fi
    elif command -v wget >/dev/null 2>&1; then
        if ! wget -q -O "${tmp_dest}" "${url}"; then
            rm -f -- "${tmp_dest}"
            print_error "Failed to download ${url}"
            exit 1
        fi
    else
        print_error "Need curl or wget to download AppImage tooling."
        exit 1
    fi

    if ! verify_sha256 "${tmp_dest}" "${expected_sha}"; then
        rm -f -- "${tmp_dest}"
        print_error "Checksum mismatch for downloaded $(basename "${dest}")."
        exit 1
    fi
    if ! chmod +x -- "${tmp_dest}"; then
        rm -f -- "${tmp_dest}"
        print_error "Could not make downloaded tool executable."
        exit 1
    fi
    mv -f -- "${tmp_dest}" "${dest}"
}

ensure_tools() {
    case "${ARCH}" in
        x86_64|aarch64) ;;
        *)
            print_error "Unsupported architecture for AppImage build: ${ARCH}"
            exit 1
            ;;
    esac

    local expected_sha
    expected_sha=$(linuxdeploy_sha256)

    download_if_missing \
        "https://github.com/linuxdeploy/linuxdeploy/releases/download/${LINUXDEPLOY_RELEASE}/linuxdeploy-${ARCH}.AppImage" \
        "${LINUXDEPLOY}" \
        "${expected_sha}"

    # QEMU does not recognise an AppImage as a program, because of the three
    # bytes that mark it as one. Under QEMU, use a copy without them.
    if [[ "${EMULATED:-0}" == "1" ]]; then
        local plain
        plain="$(mktemp -d)/linuxdeploy"
        cp -- "${LINUXDEPLOY}" "${plain}"
        dd if=/dev/zero of="${plain}" bs=1 seek=8 count=3 conv=notrunc status=none
        LINUXDEPLOY="${plain}"
    fi
}

prepare_icon() {
    local icon_dir="${APPDIR}/usr/share/icons/hicolor/256x256/apps"
    mkdir -p "${icon_dir}"

    if [[ -f assets/oxmameui.png ]]; then
        cp assets/oxmameui.png "${icon_dir}/oxmameui.png"
    elif command -v rsvg-convert >/dev/null 2>&1 && [[ -f assets/oxmameui.svg ]]; then
        rsvg-convert -w 256 -h 256 assets/oxmameui.svg -o "${icon_dir}/oxmameui.png"
    elif command -v convert >/dev/null 2>&1 && [[ -f assets/oxmameui.svg ]]; then
        convert -background none assets/oxmameui.svg -resize 256x256 "${icon_dir}/oxmameui.png"
    else
        print_error "No icon found. Expected assets/oxmameui.png or assets/oxmameui.svg with rsvg-convert/convert."
        exit 1
    fi

    ln -sf usr/share/icons/hicolor/256x256/apps/oxmameui.png "${APPDIR}/oxmameui.png"
    ln -sf usr/share/icons/hicolor/256x256/apps/oxmameui.png "${APPDIR}/.DirIcon"
}

build_binary() {
    # Another script has compiled it already, for this architecture.
    if [[ "${PREBUILT:-0}" == "1" ]]; then
        [[ -x "${BUILD_TARGET_DIR}/release/oxmameui" ]] || {
            print_error "PREBUILT is set, but there is no program to pack."
            exit 1
        }
        return 0
    fi
    if ! command -v cargo >/dev/null 2>&1; then
        print_error "cargo not found. Install Rust >= 1.88."
        exit 1
    fi

    print_status "Building oxmameui ${VERSION} (release)..."
    cargo build --release --locked --bin oxmameui
}

assemble_appdir() {
    print_status "Assembling AppDir..."
    rm -rf -- "${APPDIR}"

    mkdir -p "${APPDIR}/usr/bin"
    mkdir -p "${APPDIR}/usr/share/applications"
    mkdir -p "${APPDIR}/usr/share/doc/oxmameui"

    cp -- "${BUILD_TARGET_DIR}/release/oxmameui" "${APPDIR}/usr/bin/"
    chmod +x -- "${APPDIR}/usr/bin/oxmameui"
    cp -- oxmameui.desktop "${APPDIR}/usr/share/applications/"
    install -Dm644 -- io.github.buzzqw.OxMameUI.metainfo.xml \
        "${APPDIR}/usr/share/metainfo/io.github.buzzqw.OxMameUI.metainfo.xml"
    cp -- README.md CHANGELOG.md LICENSE "${APPDIR}/usr/share/doc/oxmameui/"
    cp -- docs/INSTALL.md docs/MAME_FOLDER_STRUCTURE.md docs/BGFX_GLSL_INTEGRATION.md \
        docs/DEPENDENCY_REVIEW.md "${APPDIR}/usr/share/doc/oxmameui/"

    prepare_icon
}

# The same program without the AppImage around it, using the system's libraries.
create_tarball() {
    print_status "Packing ${TARBALL_NAME}.tar.gz..."
    local stage
    stage="$(mktemp -d)"
    mkdir -p "${stage}/${TARBALL_NAME}"
    cp -- "${BUILD_TARGET_DIR}/release/oxmameui" oxmameui.desktop oxmameui.1 assets/oxmameui.png \
        README.md CHANGELOG.md LICENSE docs/INSTALL.md "${stage}/${TARBALL_NAME}/"
    tar -C "${stage}" --owner=0 --group=0 -czf "${TARBALL_NAME}.tar.gz" "${TARBALL_NAME}"
    rm -rf -- "${stage}"
}

create_appimage() {
    print_status "Bundling libraries with linuxdeploy..."
    export ARCH
    export LINUXDEPLOY_OUTPUT_VERSION="${VERSION}"
    export APPIMAGE_EXTRACT_AND_RUN=1

    local appdir_abs output_dir built
    appdir_abs="$(cd -- "${APPDIR}" && pwd)"
    output_dir="$(mktemp -d)"
    rm -f -- "${APPIMAGE_NAME}"

    if ! (
        cd -- "${output_dir}" || exit 1
        "${LINUXDEPLOY}" --appdir "${appdir_abs}" \
            --executable "${appdir_abs}/usr/bin/oxmameui" \
            --desktop-file "${appdir_abs}/usr/share/applications/oxmameui.desktop" \
            --icon-file "${appdir_abs}/oxmameui.png" \
            --output appimage
    ); then
        rm -rf -- "${output_dir}"
        print_error "linuxdeploy failed."
        exit 1
    fi

    built=$(find "${output_dir}" -maxdepth 1 -type f -name 'OxMameUI-*.AppImage' -print -quit)
    if [[ -z "${built}" ]]; then
        rm -rf -- "${output_dir}"
        print_error "linuxdeploy did not produce an AppImage."
        exit 1
    fi

    mv -f -- "${built}" "${APPIMAGE_NAME}"
    rm -rf -- "${output_dir}"
    chmod +x -- "${APPIMAGE_NAME}"
}

main() {
    print_status "OxMameUI AppImage Builder"
    print_status "========================"

    check_build_host_glibc
    ensure_tools
    build_binary
    create_tarball
    assemble_appdir
    create_appimage

    print_success "Built ${APPIMAGE_NAME} and ${TARBALL_NAME}.tar.gz"
    ls -lh -- "${APPIMAGE_NAME}"
    print_warning "MAME is not included. Install MAME separately and set its path in OxMameUI settings."
    print_status "Run: ./${APPIMAGE_NAME}"
    print_status "Arcade mode: ./${APPIMAGE_NAME} --arcade"
    print_status "If FUSE is unavailable: APPIMAGE_EXTRACT_AND_RUN=1 ./${APPIMAGE_NAME}"
}

main "$@"
