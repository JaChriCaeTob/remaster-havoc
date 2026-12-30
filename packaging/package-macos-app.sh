#!/usr/bin/env bash
# Builds a self-contained macOS `.app` bundle inside a `.zip` archive for Remaster Havoc.
# Follows RecompLauncher's macOS packaging standard:
#   - `Remaster Havoc.app` sits directly at the top of the `.zip`
#   - `recomplauncher.json` sits directly beside `Remaster Havoc.app`
#   - `Info.plist` points `CFBundleExecutable` directly at `Contents/MacOS/remaster-havoc`
#   - Ad-hoc code signed (`codesign --force --deep --sign -`) for Apple Silicon macOS
#   - Strictly verifies ZERO proprietary Rayman 3 files are included
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
SKIP_BUILD=0
TARGET_TRIPLE=""
REWORK_SRC=""

usage() {
    cat <<'EOF'
Usage: ./packaging/package-macos-app.sh [OPTIONS]

Options:
  --skip-build             Use existing compiled release binary
  --target <TRIPLE>        Target triple (aarch64-apple-darwin or x86_64-apple-darwin)
  --include-rework <DIR>   Optionally bundle a custom rework/ pack inside Contents/Resources/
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
        --include-rework)
            REWORK_SRC="${2:-}"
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

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "Error: package-macos-app.sh must run on macOS." >&2
    exit 1
fi

if [[ -n "$TARGET_TRIPLE" ]]; then
    case "$TARGET_TRIPLE" in
        aarch64-apple-darwin) ARCH_TAG="arm64" ;;
        x86_64-apple-darwin)  ARCH_TAG="x86_64" ;;
        *)
            echo "Unsupported macOS target triple: $TARGET_TRIPLE" >&2
            exit 1
            ;;
    esac
    BIN_PATH="$REPO_ROOT/target/$TARGET_TRIPLE/release/remaster-havoc"
    if [[ "$SKIP_BUILD" -eq 0 ]]; then
        echo "==> Building macOS release binary (v$VERSION, target $TARGET_TRIPLE)..."
        (cd "$REPO_ROOT" && cargo build --release --target "$TARGET_TRIPLE" --bin remaster-havoc)
    fi
else
    case "$(uname -m)" in
        arm64|aarch64) ARCH_TAG="arm64" ;;
        *)             ARCH_TAG="x86_64" ;;
    esac
    BIN_PATH="$REPO_ROOT/target/release/remaster-havoc"
    if [[ "$SKIP_BUILD" -eq 0 ]]; then
        echo "==> Building macOS release binary (v$VERSION)..."
        (cd "$REPO_ROOT" && cargo build --release --bin remaster-havoc)
    fi
fi

if [[ ! -f "$BIN_PATH" ]]; then
    echo "Error: release binary not found at $BIN_PATH" >&2
    exit 1
fi

DIST_DIR="$REPO_ROOT/dist"
STAGE_DIR="$DIST_DIR/macos-app-stage-${ARCH_TAG}"
APP_NAME="Remaster Havoc.app"
APP_DIR="$STAGE_DIR/$APP_NAME"
OUT_ZIP="$DIST_DIR/remaster-havoc-${VERSION}-macos-${ARCH_TAG}.zip"

rm -rf "$STAGE_DIR" "$OUT_ZIP"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

echo "==> Staging $APP_NAME ($ARCH_TAG) into $STAGE_DIR..."
install -m 0755 "$BIN_PATH" "$APP_DIR/Contents/MacOS/remaster-havoc"

ICON_PLIST=""
if [[ -f "$REPO_ROOT/crates/remaster-havoc/assets/icon.icns" ]]; then
    install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
    ICON_PLIST="    <key>CFBundleIconFile</key>
    <string>AppIcon</string>"
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Rayman 3: Remaster Havoc</string>
    <key>CFBundleExecutable</key>
    <string>remaster-havoc</string>
${ICON_PLIST}
    <key>CFBundleIdentifier</key>
    <string>org.remasterhavoc.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Remaster Havoc</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.action-games</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

if [[ -n "$REWORK_SRC" ]]; then
    if [[ ! -d "$REWORK_SRC" ]]; then
        echo "Error: --include-rework folder not found: $REWORK_SRC" >&2
        exit 1
    fi
    mkdir -p "$APP_DIR/Contents/Resources/rework"
    rsync -a --exclude '.cache/' --exclude '*.bak' --exclude '.DS_Store' "$REWORK_SRC/" "$APP_DIR/Contents/Resources/rework/"
fi

# Place recomplauncher.json & docs directly beside Remaster Havoc.app at zip root.
install -m 0644 "$REPO_ROOT/recomplauncher.json" "$STAGE_DIR/recomplauncher.json"
install -m 0644 "$REPO_ROOT/README.md" "$STAGE_DIR/README.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" "$STAGE_DIR/THIRD_PARTY_LICENSES.txt"

echo "==> Running ship safety & bundle audits..."
BAD_FILES="$(find "$STAGE_DIR" -type f \( \
    -iname '*.lvl' -o -iname '*.ptr' -o -iname '*.cnt' -o \
    -iname '*.hos' -o -iname '*.hst' -o -iname '*.hxc' -o \
    -iname '*.bik' -o -iname 'rayman3.exe' -o -iname '*.gf' \
\) -print)"
if [[ -n "$BAD_FILES" ]]; then
    echo "ABORT: Proprietary Rayman 3 files detected in macOS app bundle:" >&2
    echo "$BAD_FILES" >&2
    rm -rf "$STAGE_DIR"
    exit 1
fi

if command -v plutil >/dev/null 2>&1; then
    plutil -lint "$APP_DIR/Contents/Info.plist"
fi

# Ad-hoc code sign the bundle (required by Apple Silicon macOS to avoid SIGKILL).
if command -v codesign >/dev/null 2>&1; then
    echo "==> Ad-hoc code signing $APP_NAME..."
    codesign --force --deep --sign - "$APP_DIR"
    codesign --verify --deep --strict "$APP_DIR"
fi

echo "==> Creating archive $OUT_ZIP..."
(
    cd "$STAGE_DIR"
    zip -ry -q "$OUT_ZIP" "$APP_NAME" recomplauncher.json README.txt THIRD_PARTY_LICENSES.txt
)
rm -rf "$STAGE_DIR"

echo ""
echo "macOS .app zip built successfully:"
echo "  Archive: $OUT_ZIP ($(du -h "$OUT_ZIP" | awk '{print $1}'))"
