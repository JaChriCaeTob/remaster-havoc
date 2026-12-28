#!/usr/bin/env bash
# Builds a portable Type-2 SquashFS Linux AppImage for Remaster Havoc.
# Follows RecompLauncher's unpacked-AppImage standards:
#   - recomplauncher.json sits at the AppDir root
#   - AppRun runs directly from any unpacked directory with APPIMAGE unset
#   - Built on ubuntu-22.04 (glibc 2.35) in CI; zero proprietary game files included
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
SKIP_BUILD=0
TARGET_TRIPLE=""

usage() {
    cat <<'EOF'
Usage: ./packaging/package-appimage.sh [OPTIONS]

Options:
  --skip-build             Use existing compiled release binary
  --target <TRIPLE>        Build/stage a specific Rust target triple (e.g. x86_64-unknown-linux-gnu)
  --help, -h               Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --target)
            TARGET_TRIPLE="${2:-}"
            shift 2
            ;;
        --help|-h)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

if [[ "$(uname -s)" != "Linux" ]]; then
    echo "Error: package-appimage.sh only runs on Linux." >&2
    exit 1
fi

if [[ -n "$TARGET_TRIPLE" ]]; then
    case "$TARGET_TRIPLE" in
        aarch64-*) ARCH="aarch64" ;;
        x86_64-*)  ARCH="x86_64" ;;
    esac
    BIN_PATH="$REPO_ROOT/target/$TARGET_TRIPLE/release/remaster-havoc"
    if [[ "$SKIP_BUILD" -eq 0 ]]; then
        echo "==> Building release binary (v$VERSION, target $TARGET_TRIPLE)..."
        (cd "$REPO_ROOT" && cargo build --release --target "$TARGET_TRIPLE" --bin remaster-havoc)
    fi
else
    BIN_PATH="$REPO_ROOT/target/release/remaster-havoc"
    if [[ "$SKIP_BUILD" -eq 0 ]]; then
        echo "==> Building release binary (v$VERSION)..."
        (cd "$REPO_ROOT" && cargo build --release --bin remaster-havoc)
    fi
fi

if [[ ! -f "$BIN_PATH" ]]; then
    echo "Error: release binary missing at $BIN_PATH" >&2
    exit 1
fi
if [[ ! -f "$REPO_ROOT/recomplauncher.json" ]]; then
    echo "Error: recomplauncher.json missing at $REPO_ROOT/recomplauncher.json" >&2
    exit 1
fi

DIST_DIR="$REPO_ROOT/dist"
APPDIR="$DIST_DIR/RemasterHavoc.AppDir"
OUT_APPIMAGE="$DIST_DIR/remaster-havoc-${VERSION}-linux-${ARCH}.AppImage"

rm -rf "$APPDIR" "$OUT_APPIMAGE"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib"

echo "==> Staging AppDir at $APPDIR..."
install -m 0755 "$BIN_PATH" "$APPDIR/usr/bin/remaster-havoc"
install -m 0644 "$REPO_ROOT/recomplauncher.json" "$APPDIR/recomplauncher.json"
install -m 0644 "$REPO_ROOT/README.md" "$APPDIR/README.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" "$APPDIR/THIRD_PARTY_LICENSES.txt"
install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" "$APPDIR/remaster-havoc.png"
ln -sf "remaster-havoc.png" "$APPDIR/.DirIcon"

cat > "$APPDIR/remaster-havoc.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Remaster Havoc
Comment=Native modern remaster engine for Rayman 3: Hoodlum Havoc
Exec=remaster-havoc
Icon=remaster-havoc
Categories=Game;ActionGame;
StartupWMClass=remaster-havoc
Terminal=false
EOF

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env sh
set -eu
HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
export APPDIR="${APPDIR:-$HERE}"
if [ -d "$HERE/usr/lib" ] && [ -n "$(ls -A "$HERE/usr/lib" 2>/dev/null)" ]; then
    export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
exec "$HERE/usr/bin/remaster-havoc" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

echo "==> Running ship safety audit..."
BAD_FILES="$(find "$APPDIR" -type f \( \
    -iname '*.lvl' -o -iname '*.ptr' -o -iname '*.cnt' -o \
    -iname '*.hos' -o -iname '*.hst' -o -iname '*.hxc' -o \
    -iname '*.bik' -o -iname 'rayman3.exe' -o -iname '*.gf' \
\) -print)"
if [[ -n "$BAD_FILES" ]]; then
    echo "ABORT: Proprietary Rayman 3 files detected in AppDir:" >&2
    echo "$BAD_FILES" >&2
    rm -rf "$APPDIR"
    exit 1
fi

APPIMAGETOOL=""
if command -v appimagetool >/dev/null 2>&1; then
    APPIMAGETOOL="$(command -v appimagetool)"
else
    TOOL_CACHE="${TMPDIR:-/tmp}/remaster-havoc-tools"
    mkdir -p "$TOOL_CACHE"
    TOOL_BIN="$TOOL_CACHE/appimagetool-${ARCH}.AppImage"
    if [[ ! -x "$TOOL_BIN" ]]; then
        echo "==> Downloading appimagetool (${ARCH})..."
        curl -fSL -o "$TOOL_BIN" \
            "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
        chmod 0755 "$TOOL_BIN"
    fi
    APPIMAGETOOL="$TOOL_BIN"
fi

echo "==> Packing $OUT_APPIMAGE..."
ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT_APPIMAGE"
chmod 0755 "$OUT_APPIMAGE"
rm -rf "$APPDIR"

echo ""
echo "AppImage built successfully:"
echo "  AppImage: $OUT_APPIMAGE ($(du -h "$OUT_APPIMAGE" | cut -f1))"
