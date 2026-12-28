#!/bin/bash
#
# Build native Linux packages for the current OxMameUI version inside the
# distribution's own container:
#   - .deb for Debian 13 (trixie)
#   - .deb for the latest Ubuntu LTS (default image ubuntu:26.04)
#   - .rpm for the latest Fedora (default image fedora:latest)
#
# The image tags can be changed with DEBIAN_PACKAGE_IMAGE, UBUNTU_PACKAGE_IMAGE
# and FEDORA_PACKAGE_IMAGE. Output files are named after the distribution and
# version found in /etc/os-release inside each container.
#
# Requires: docker or podman

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"

DEBIAN_IMAGE="${DEBIAN_PACKAGE_IMAGE:-debian:13}"
UBUNTU_IMAGE="${UBUNTU_PACKAGE_IMAGE:-ubuntu:26.04}"
FEDORA_IMAGE="${FEDORA_PACKAGE_IMAGE:-fedora:latest}"

VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
if [[ -z "${VERSION}" ]]; then
    echo "[ERROR] Could not determine package version from Cargo.toml." >&2
    exit 1
fi

if command -v podman >/dev/null 2>&1; then
    RUNTIME=podman
elif command -v docker >/dev/null 2>&1; then
    RUNTIME=docker
else
    echo "[ERROR] Need docker or podman to build native Linux packages." >&2
    exit 1
fi

HOST_UID="$(id -u)"
HOST_GID="$(id -g)"
COMMITS="$(git rev-list --count HEAD 2>/dev/null || true)"

build_deb() {
    local image="$1"
    echo "[INFO] Building .deb package in ${image} via ${RUNTIME}..."
    "${RUNTIME}" run --rm \
        -v "${PWD}:/work:Z" \
        -w /work \
        -e "HOST_UID=${HOST_UID}" \
        -e "HOST_GID=${HOST_GID}" \
        -e "APP_VERSION=${VERSION}" \
        -e "OXMAMEUI_COMMITS=${COMMITS}" \
        -e CARGO_TARGET_DIR=/tmp/oxmameui-pkg-target \
        "${image}" \
        bash -lc '
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

apt-get update -qq
apt-get install -y -qq \
    ca-certificates curl file git build-essential pkg-config cmake \
    dpkg-dev gzip \
    libx11-dev libx11-xcb-dev libxcb1-dev libxcb-render0-dev \
    libxcb-shape0-dev libxcb-xfixes0-dev libxrandr-dev \
    libxinerama-dev libxcursor-dev libxi-dev libxkbcommon-dev \
    libwayland-dev libssl-dev libasound2-dev libudev-dev

if ! command -v cargo >/dev/null 2>&1; then
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
fi
if [[ -f "${HOME}/.cargo/env" ]]; then
    source "${HOME}/.cargo/env"
fi
rustc --version

cargo build --release --locked --bin oxmameui

. /etc/os-release
DISTRO="${ID}${VERSION_ID}"
STAGE="/tmp/oxmameui-${APP_VERSION}-1_amd64"
rm -rf "${STAGE}"
mkdir -p "${STAGE}/DEBIAN"

install -Dm755 "${CARGO_TARGET_DIR}/release/oxmameui" "${STAGE}/usr/bin/oxmameui"
install -Dm644 oxmameui.desktop "${STAGE}/usr/share/applications/oxmameui.desktop"
for size in 16x16 32x32 48x48 64x64 128x128 256x256; do
    install -Dm644 "assets/icons/${size}/oxmameui.png" \
        "${STAGE}/usr/share/icons/hicolor/${size}/apps/oxmameui.png"
done
install -Dm644 assets/oxmameui.svg "${STAGE}/usr/share/icons/hicolor/scalable/apps/oxmameui.svg"
install -Dm644 io.github.buzzqw.OxMameUI.metainfo.xml \
    "${STAGE}/usr/share/metainfo/io.github.buzzqw.OxMameUI.metainfo.xml"
mkdir -p "${STAGE}/usr/share/man/man1"
gzip -9 -c oxmameui.1 > "${STAGE}/usr/share/man/man1/oxmameui.1.gz"
chmod 644 "${STAGE}/usr/share/man/man1/oxmameui.1.gz"

mkdir -p "${STAGE}/usr/share/doc/oxmameui"
install -m644 README.md CHANGELOG.md docs/INSTALL.md docs/LANGUAGES.md docs/MANUAL.md \
    "${STAGE}/usr/share/doc/oxmameui/"
install -m644 LICENSE "${STAGE}/usr/share/doc/oxmameui/copyright"

mkdir -p /tmp/oxshlibs/debian
cat > /tmp/oxshlibs/debian/control <<'\''EOF'\''
Source: oxmameui
Section: games
Priority: optional
Maintainer: buzzqw <azanzani@gmail.com>
Standards-Version: 4.6.2

Package: oxmameui
Architecture: any
Depends: ${shlibs:Depends}, ${misc:Depends}
Description: Modern frontend for the MAME arcade emulator
EOF
SHLIBS=$(cd /tmp/oxshlibs && dpkg-shlibdeps -O "${STAGE}/usr/bin/oxmameui" 2>/dev/null \
    | sed -n '\''s/^shlibs:Depends=//p'\'' | head -1 || true)
if [[ -z "${SHLIBS}" ]]; then
    SHLIBS="libc6, libgcc-s1, libudev1"
fi
INSTALLED_SIZE=$(du -sk "${STAGE}/usr" | cut -f1)
cat > "${STAGE}/DEBIAN/control" <<EOF
Package: oxmameui
Version: ${APP_VERSION}-1
Architecture: amd64
Maintainer: buzzqw <azanzani@gmail.com>
Installed-Size: ${INSTALLED_SIZE}
Depends: ${SHLIBS}
Recommends: mame
Suggests: ffmpeg | mpv
Section: games
Priority: optional
Homepage: https://github.com/buzzqw/OxMameUI
Description: Modern frontend for the MAME arcade emulator
 OxMameUI is a fast, modern frontend for MAME on Linux and Windows. It
 scans ROM sets, shows artwork, launches games and manages MAME options.
EOF

OUTPUT="/work/OxMameUI-${APP_VERSION}-amd64-${DISTRO}.deb"
dpkg-deb --root-owner-group --build "${STAGE}" "${OUTPUT}"
chown "${HOST_UID}:${HOST_GID}" "${OUTPUT}"
echo "[SUCCESS] Built ${OUTPUT}"
'
}

build_rpm() {
    local image="$1"
    echo "[INFO] Building .rpm package in ${image} via ${RUNTIME}..."
    "${RUNTIME}" run --rm \
        -v "${PWD}:/work:Z" \
        -w /work \
        -e "HOST_UID=${HOST_UID}" \
        -e "HOST_GID=${HOST_GID}" \
        -e "APP_VERSION=${VERSION}" \
        -e "OXMAMEUI_COMMITS=${COMMITS}" \
        -e CARGO_TARGET_DIR=/tmp/oxmameui-pkg-target \
        "${image}" \
        bash -lc '
set -euo pipefail

dnf install -y --setopt=install_weak_deps=False \
    ca-certificates curl file git gcc gcc-c++ make cmake pkgconf-pkg-config \
    rpm-build gzip tar xz \
    libX11-devel libXcursor-devel libXi-devel libXinerama-devel libXrandr-devel \
    libxkbcommon-devel libxcb-devel wayland-devel openssl-devel alsa-lib-devel \
    systemd-devel mesa-libGL-devel mesa-libEGL-devel

if ! command -v cargo >/dev/null 2>&1; then
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
fi
if [[ -f "${HOME}/.cargo/env" ]]; then
    source "${HOME}/.cargo/env"
fi
rustc --version

cargo build --release --locked --bin oxmameui

. /etc/os-release
DISTRO="${ID}${VERSION_ID}"
TOPDIR=/tmp/oxmameui-rpmbuild
rm -rf "${TOPDIR}"
mkdir -p "${TOPDIR}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS,BUILDROOT}
gzip -9 -c oxmameui.1 > /tmp/oxmameui.1.gz
chmod 644 /tmp/oxmameui.1.gz

cat > "${TOPDIR}/SPECS/oxmameui.spec" <<EOF
Name: oxmameui
Version: ${APP_VERSION}
Release: 1%{?dist}
Summary: Modern frontend for the MAME arcade emulator
License: GPL-3.0-only
URL: https://github.com/buzzqw/OxMameUI
BuildArch: x86_64
Recommends: mame
Suggests: mpv
AutoReqProv: yes

%description
OxMameUI is a fast, modern frontend for MAME on Linux and Windows. It
scans ROM sets, shows artwork, launches games and manages MAME options.

%install
mkdir -p %{buildroot}/usr/bin
install -m 0755 /tmp/oxmameui-pkg-target/release/oxmameui %{buildroot}/usr/bin/oxmameui
install -Dm644 /work/oxmameui.desktop %{buildroot}/usr/share/applications/oxmameui.desktop
for size in 16x16 32x32 48x48 64x64 128x128 256x256; do
    install -Dm644 "/work/assets/icons/\${size}/oxmameui.png" \\
        "%{buildroot}/usr/share/icons/hicolor/\${size}/apps/oxmameui.png"
done
install -Dm644 /work/assets/oxmameui.svg %{buildroot}/usr/share/icons/hicolor/scalable/apps/oxmameui.svg
install -Dm644 /work/io.github.buzzqw.OxMameUI.metainfo.xml %{buildroot}/usr/share/metainfo/io.github.buzzqw.OxMameUI.metainfo.xml
install -Dm644 /work/LICENSE %{buildroot}/usr/share/licenses/oxmameui/LICENSE
install -Dm644 /tmp/oxmameui.1.gz %{buildroot}/usr/share/man/man1/oxmameui.1.gz
install -Dm644 /work/README.md %{buildroot}/usr/share/doc/oxmameui/README.md
install -Dm644 /work/CHANGELOG.md %{buildroot}/usr/share/doc/oxmameui/CHANGELOG.md
install -Dm644 /work/docs/INSTALL.md %{buildroot}/usr/share/doc/oxmameui/INSTALL.md
install -Dm644 /work/docs/LANGUAGES.md %{buildroot}/usr/share/doc/oxmameui/LANGUAGES.md
install -Dm644 /work/docs/MANUAL.md %{buildroot}/usr/share/doc/oxmameui/MANUAL.md

%files
/usr/bin/oxmameui
/usr/share/applications/oxmameui.desktop
/usr/share/icons/hicolor
/usr/share/metainfo/io.github.buzzqw.OxMameUI.metainfo.xml
%license /usr/share/licenses/oxmameui/LICENSE
/usr/share/man/man1/oxmameui.1.gz
/usr/share/doc/oxmameui

%changelog
* Mon Dec 28 2026 buzzqw <azanzani@gmail.com> - ${APP_VERSION}-1
- Release ${APP_VERSION}
EOF

rpmbuild -bb --define "_topdir ${TOPDIR}" "${TOPDIR}/SPECS/oxmameui.spec"
RPMFILE=$(find "${TOPDIR}/RPMS" -type f -name "*.rpm" | head -1)
OUTPUT="/work/OxMameUI-${APP_VERSION}-x86_64-${DISTRO}.rpm"
cp "${RPMFILE}" "${OUTPUT}"
chown "${HOST_UID}:${HOST_GID}" "${OUTPUT}"
echo "[SUCCESS] Built ${OUTPUT}"
'
}

TARGETS=("$@")
if (( ${#TARGETS[@]} == 0 )); then
    TARGETS=(debian ubuntu fedora)
fi

echo "[INFO] Building Linux packages for OxMameUI ${VERSION}..."
for target in "${TARGETS[@]}"; do
    case "${target}" in
        debian) build_deb "${DEBIAN_IMAGE}" ;;
        ubuntu) build_deb "${UBUNTU_IMAGE}" ;;
        fedora) build_rpm "${FEDORA_IMAGE}" ;;
        *)
            echo "[ERROR] Unknown package target: ${target} (use debian, ubuntu or fedora)" >&2
            exit 2
            ;;
    esac
done
echo "[SUCCESS] Linux packages ready."
