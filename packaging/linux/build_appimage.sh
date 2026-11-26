#!/usr/bin/env bash
set -euo pipefail

# Build a relocatable Linux AppImage from a Flutter Linux release bundle.
#
# Usage:
#   packaging/linux/build_appimage.sh \
#     [--bundle build/linux/x64/release/bundle] \
#     [--output dist/TagDeck-1.0.0-linux-x86_64.AppImage] \
#     [--version 1.0.0] \
#     [--arch x86_64]

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

BUNDLE_DIR="${REPO_ROOT}/build/linux/x64/release/bundle"
VERSION="1.0.0"
ARCH="$(uname -m)"
OUTPUT=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bundle)
      BUNDLE_DIR="$2"
      shift 2
      ;;
    --output)
      OUTPUT="$2"
      shift 2
      ;;
    --version)
      VERSION="$2"
      shift 2
      ;;
    --arch)
      ARCH="$2"
      shift 2
      ;;
    -h|--help)
      sed -n '3,12p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

if [[ -z "${OUTPUT}" ]]; then
  OUTPUT="${REPO_ROOT}/dist/TagDeck-${VERSION}-linux-${ARCH}.AppImage"
fi

if [[ ! -x "${BUNDLE_DIR}/tagdeck" ]]; then
  echo "Error: Flutter release bundle not found at ${BUNDLE_DIR}/tagdeck" >&2
  echo "Run: flutter build linux --release" >&2
  exit 1
fi

APPIMAGETOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

if [[ -z "${APPIMAGETOOL}" ]]; then
  if [[ "${DOWNLOAD_APPIMAGETOOL:-0}" == "1" ]]; then
    APPIMAGETOOL="${TMP_DIR}/appimagetool-${ARCH}.AppImage"
    URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
    echo "Downloading appimagetool from ${URL}..."
    curl -fsSL -o "${APPIMAGETOOL}" "${URL}"
    chmod +x "${APPIMAGETOOL}"
  else
    echo "Error: appimagetool not found in PATH (set DOWNLOAD_APPIMAGETOOL=1 to fetch it)." >&2
    exit 1
  fi
fi

APPDIR="${TMP_DIR}/TagDeck.AppDir"
mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/icons/hicolor/scalable/apps" \
  "${APPDIR}/usr/share/metainfo"

# Copy Flutter bundle intact under usr/bin so $ORIGIN/lib and ./data resolve natively.
cp -a "${BUNDLE_DIR}/." "${APPDIR}/usr/bin/"

cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.desktop" "${APPDIR}/dev.tagdeck.tagdeck.desktop"
cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.desktop" "${APPDIR}/usr/share/applications/dev.tagdeck.tagdeck.desktop"
cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.svg" "${APPDIR}/dev.tagdeck.tagdeck.svg"
cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.svg" "${APPDIR}/.DirIcon"
cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/dev.tagdeck.tagdeck.svg"
cp "${SCRIPT_DIR}/dev.tagdeck.tagdeck.metainfo.xml" "${APPDIR}/usr/share/metainfo/dev.tagdeck.tagdeck.metainfo.xml"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "${0}")")"
export LD_LIBRARY_PATH="${HERE}/usr/bin/lib${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
exec "${HERE}/usr/bin/tagdeck" "$@"
EOF
chmod +x "${APPDIR}/AppRun"

mkdir -p "$(dirname "${OUTPUT}")"
ARCH="${ARCH}" APPIMAGE_EXTRACT_AND_RUN=1 "${APPIMAGETOOL}" --no-appstream "${APPDIR}" "${OUTPUT}"
chmod +x "${OUTPUT}"
echo "Built AppImage: ${OUTPUT}"
