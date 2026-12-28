#!/bin/bash
#
# Build OxMameUI for Windows (x86_64) from Linux, in a container with MinGW.
# Makes OxMameUI-<version>-x86_64-windows.zip.
#
# Requires: docker or podman

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
IMAGE="${WINDOWS_BUILD_IMAGE:-rust:1-bookworm}"
TARGET="x86_64-pc-windows-gnu"

VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
if [[ -z "${VERSION}" ]]; then
    echo "[ERROR] Could not determine package version from Cargo.toml." >&2
    exit 1
fi
NAME="OxMameUI-${VERSION}-x86_64-windows"

if command -v podman >/dev/null 2>&1; then
    RUNTIME=podman
elif command -v docker >/dev/null 2>&1; then
    RUNTIME=docker
else
    echo "[ERROR] Need docker or podman." >&2
    exit 1
fi

echo "[INFO] Building ${NAME} in ${IMAGE} via ${RUNTIME}..."
"${RUNTIME}" run --rm \
    -v "${PWD}:/work:Z" \
    -w /work \
    -e "OWNER=$(id -u):$(id -g)" \
    -e "TARGET=${TARGET}" \
    -e "NAME=${NAME}" \
    -e "OXMAMEUI_COMMITS=$(git rev-list --count HEAD 2>/dev/null || true)" \
    -e CARGO_TARGET_DIR=/work/target/windows \
    "${IMAGE}" \
    bash -c '
set -euo pipefail
trap "chown -R \"${OWNER}\" /work/target" EXIT
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq cmake zip gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 >/dev/null
rustup target add "${TARGET}"
cargo build --release --locked --target "${TARGET}" --bin oxmameui

stage="/tmp/${NAME}"
mkdir -p "${stage}"
cp "target/windows/${TARGET}/release/oxmameui.exe" README.md CHANGELOG.md LICENSE "${stage}/"
rm -f "${NAME}.zip"
(cd /tmp && zip -qr "/work/${NAME}.zip" "${NAME}")
chown "${OWNER}" "${NAME}.zip"
'
echo "[SUCCESS] Windows build ready: ${NAME}.zip"
