#!/bin/bash
#
# Build OxMameUI for 64-bit ARM Linux (aarch64, such as a Raspberry Pi 4 or 5
# with a 64-bit system) from an x86_64 computer. Makes the AppImage and the
# plain tar.gz, for glibc 2.35 or newer.
#
# The program is cross-compiled, which is fast. Only the packing runs in an ARM
# container, through QEMU. If this computer cannot run ARM programs yet, QEMU is
# registered with the image below; that lasts until the next restart.
#
# Requires: docker or podman

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
IMAGE="${ARM_BUILD_IMAGE:-ubuntu:22.04}"
QEMU_IMAGE="${ARM_QEMU_IMAGE:-tonistiigi/binfmt}"
TARGET="aarch64-unknown-linux-gnu"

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
    echo "[ERROR] Need docker or podman." >&2
    exit 1
fi

OWNER="$(id -u):$(id -g)"
COMMITS="${OXMAMEUI_COMMITS:-$(git rev-list --count HEAD 2>/dev/null || true)}"

echo "[INFO] Cross-compiling OxMameUI ${VERSION} for ${TARGET} via ${RUNTIME}..."
"${RUNTIME}" run --rm --platform linux/amd64 \
    -v "${PWD}:/work:Z" \
    -w /work \
    -e "OWNER=${OWNER}" \
    -e "TARGET=${TARGET}" \
    -e "OXMAMEUI_COMMITS=${COMMITS}" \
    -e CARGO_TARGET_DIR=/work/target/arm \
    "${IMAGE}" \
    bash -c '
set -euo pipefail
trap "chown -R \"${OWNER}\" /work/target" EXIT
export DEBIAN_FRONTEND=noninteractive
. /etc/os-release

# ARM packages of Ubuntu are on a server of their own.
dpkg --add-architecture arm64
sed -i "s/^deb http/deb [arch=amd64] http/" /etc/apt/sources.list
for suite in "" -updates -security; do
    echo "deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports ${VERSION_CODENAME}${suite} main universe"
done > /etc/apt/sources.list.d/arm64.list
apt-get update -qq
apt-get install -y -qq \
    curl ca-certificates git build-essential cmake pkg-config \
    gcc-aarch64-linux-gnu g++-aarch64-linux-gnu \
    libx11-dev:arm64 libx11-xcb-dev:arm64 libxcb1-dev:arm64 libxcb-render0-dev:arm64 \
    libxcb-shape0-dev:arm64 libxcb-xfixes0-dev:arm64 libxrandr-dev:arm64 \
    libxinerama-dev:arm64 libxcursor-dev:arm64 libxi-dev:arm64 libxkbcommon-dev:arm64 \
    libwayland-dev:arm64 libssl-dev:arm64 libasound2-dev:arm64 libudev-dev:arm64 >/dev/null

curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable --target "${TARGET}"
source "${HOME}/.cargo/env"
rustc --version

export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
export CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
cargo build --release --locked --target "${TARGET}" --bin oxmameui
'

if ! "${RUNTIME}" run --rm --platform linux/arm64 "${IMAGE}" true 2>/dev/null; then
    echo "[INFO] Registering QEMU for ARM programs, until the next restart..."
    "${RUNTIME}" run --rm --privileged "${QEMU_IMAGE}" --install arm64
fi

echo "[INFO] Packing in an ARM container..."
"${RUNTIME}" run --rm --platform linux/arm64 \
    -v "${PWD}:/work:Z" \
    -w /work \
    -e "OWNER=${OWNER}" \
    -e PREBUILT=1 \
    -e EMULATED=1 \
    -e SKIP_GLIBC_CHECK=1 \
    -e APPDIR=/tmp/AppDir \
    -e "CARGO_TARGET_DIR=/work/target/arm/${TARGET}" \
    "${IMAGE}" \
    bash -c '
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq curl ca-certificates file binutils \
    libx11-6 libx11-xcb1 libxcb1 libxcursor1 libxi6 libxrandr2 libxkbcommon0 \
    libxkbcommon-x11-0 libwayland-client0 libasound2 libudev1 >/dev/null
./build-appimage.sh
chown "${OWNER}" OxMameUI-*-aarch64.AppImage OxMameUI-*-aarch64-linux.tar.gz
'

# The tag "latest" of an image stays with the ARM one otherwise.
[[ "$(uname -m)" != x86_64 ]] || "${RUNTIME}" pull -q --platform linux/amd64 "${IMAGE}" >/dev/null

for file in "OxMameUI-${VERSION}-aarch64.AppImage" "OxMameUI-${VERSION}-aarch64-linux.tar.gz"; do
    [[ -f "${file}" ]] || { echo "[ERROR] Missing build output: ${file}" >&2; exit 1; }
    sha256sum -- "${file}" > "${file}.sha256"
    echo "[SUCCESS] ${file}"
done
