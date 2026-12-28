#!/bin/bash
set -euo pipefail

if [[ ! -f Cargo.toml ]]; then
    echo "Cargo.toml not found. Run this script from the project root." >&2
    exit 1
fi
DEFAULT_TAG="v$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)"
if [[ -z "${DEFAULT_TAG#v}" ]]; then
    echo "Could not determine the release version from Cargo.toml." >&2
    exit 1
fi
TAG="${1:-${DEFAULT_TAG}}"
if [[ ! "${TAG}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
    echo "Invalid release tag: ${TAG}" >&2
    echo "Usage: $0 [vMAJOR.MINOR.PATCH]" >&2
    exit 2
fi

TITLE="OxMameUI ${TAG}"
NOTES=".github/release-notes/${TAG}.md"
ARCH="$(uname -m)"
VERSION="${TAG#v}"
ASSETS=()
add_asset() {
    local file="$1"
    ASSETS+=("${file}" "${file}.sha256")
}
for file in "OxMameUI-${VERSION}-${ARCH}.AppImage" \
    "OxMameUI-${VERSION}-${ARCH}-linux.tar.gz" \
    "OxMameUI-${VERSION}-x86_64-windows.zip" \
    "OxMameUI-${VERSION}-aarch64.AppImage" \
    "OxMameUI-${VERSION}-aarch64-linux.tar.gz"; do
    add_asset "${file}"
done
shopt -s nullglob
debs=(
    OxMameUI-"${VERSION}"-amd64-debian*.deb
    OxMameUI-"${VERSION}"-amd64-ubuntu*.deb
)
rpms=(OxMameUI-"${VERSION}"-x86_64-fedora*.rpm)
shopt -u nullglob
if (( ${#debs[@]} != 2 )); then
    echo "Expected the Debian 13 and Ubuntu LTS .deb packages for ${VERSION}, found ${#debs[@]}." >&2
    echo "Build everything with ./build.sh release" >&2
    exit 1
fi
if (( ${#rpms[@]} != 1 )); then
    echo "Expected the Fedora .rpm package for ${VERSION}, found ${#rpms[@]}." >&2
    echo "Build everything with ./build.sh release" >&2
    exit 1
fi
for file in "${debs[@]}" "${rpms[@]}"; do
    add_asset "${file}"
done

if ! command -v gh >/dev/null 2>&1; then
    echo "GitHub CLI (gh) is not installed."
    echo
    echo "Gentoo:  emerge -av github-cli"
    echo "Or create the release manually:"
    echo "  https://github.com/buzzqw/OxMameUI/releases/new?tag=${TAG}"
    echo
    echo "Paste the contents of: ${NOTES}"
    exit 1
fi

if [[ ! -f "${NOTES}" ]]; then
    echo "Release notes not found: ${NOTES}" >&2
    exit 1
fi

for asset in "${ASSETS[@]}"; do
    if [[ ! -f "${asset}" ]]; then
        echo "Refusing to publish an incomplete release: ${asset} is missing." >&2
        echo "Build everything with ./build.sh release" >&2
        exit 1
    fi
done

for asset in "${ASSETS[@]}"; do
    [[ "${asset}" != *.sha256 ]] || sha256sum -c -- "${asset}"
done

if gh release view "${TAG}" >/dev/null 2>&1; then
    echo "Release ${TAG} already exists."
    echo "Refreshing release title and notes."
    gh release edit "${TAG}" --title "${TITLE}" --notes-file "${NOTES}"
    echo "Uploading ${ASSETS[*]}"
    gh release upload "${TAG}" "${ASSETS[@]}" --clobber
    exit 0
fi

RELEASE_ARGS=(--verify-tag --title "${TITLE}" --notes-file "${NOTES}")
gh release create "${TAG}" "${ASSETS[@]}" "${RELEASE_ARGS[@]}"

echo "Release published: https://github.com/buzzqw/OxMameUI/releases/tag/${TAG}"
