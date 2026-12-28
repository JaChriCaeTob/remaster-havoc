#!/usr/bin/env bash
# Builds and stages a clean, redistributable Remaster Havoc release package in dist/.
# Supports both Linux and macOS hosts.
# Strictly verifies that ZERO proprietary Rayman 3 game assets are included.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
UNAME_S="$(uname -s)"
SKIP_BUILD=0
REWORK_SRC=""
TARGET_TRIPLE=""

case "$UNAME_S" in
    Linux)  OS_TAG="linux" ;;
    Darwin) OS_TAG="macos" ;;
    *)
        echo "Unsupported host OS for package-release.sh: $UNAME_S" >&2
        exit 1
        ;;
esac

usage() {
    cat <<'EOF'
Usage: ./packaging/package-release.sh [OPTIONS]

Options:
  --skip-build             Use existing compiled release binary
  --target <TRIPLE>        Build/stage a specific Rust target triple (e.g. aarch64-apple-darwin)
  --include-rework <DIR>   Optionally bundle a custom rework/ pack (excludes .cache & proprietary files)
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

if [[ -n "$TARGET_TRIPLE" ]]; then
    case "$TARGET_TRIPLE" in
        aarch64-*) ARCH="arm64" ;;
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

STAGE_NAME="remaster-havoc-${VERSION}-${OS_TAG}-${ARCH}"
DIST_DIR="$REPO_ROOT/dist"
STAGE_DIR="$DIST_DIR/$STAGE_NAME"
ARCHIVE_PATH="$DIST_DIR/${STAGE_NAME}.tar.gz"

rm -rf "$STAGE_DIR" "$ARCHIVE_PATH"
mkdir -p "$STAGE_DIR"

if [[ ! -f "$REPO_ROOT/recomplauncher.json" ]]; then
    echo "Error: recomplauncher.json missing at $REPO_ROOT/recomplauncher.json" >&2
    exit 1
fi

echo "==> Staging release payload into $STAGE_DIR..."
install -m 0755 "$BIN_PATH" "$STAGE_DIR/remaster-havoc"
install -m 0644 "$REPO_ROOT/recomplauncher.json" "$STAGE_DIR/recomplauncher.json"
install -m 0755 "$REPO_ROOT/packaging/${OS_TAG}/install.sh" "$STAGE_DIR/install.sh"
install -m 0755 "$REPO_ROOT/packaging/${OS_TAG}/uninstall.sh" "$STAGE_DIR/uninstall.sh"
install -m 0644 "$REPO_ROOT/README.md" "$STAGE_DIR/README.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" "$STAGE_DIR/THIRD_PARTY_LICENSES.txt"
if [[ -f "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" ]]; then
    install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" "$STAGE_DIR/icon.png"
fi
if [[ "$OS_TAG" == "macos" && -f "$REPO_ROOT/crates/remaster-havoc/assets/icon.icns" ]]; then
    install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.icns" "$STAGE_DIR/icon.icns"
fi

if [[ -n "$REWORK_SRC" ]]; then
    if [[ ! -d "$REWORK_SRC" ]]; then
        echo "Error: --include-rework directory not found: $REWORK_SRC" >&2
        exit 1
    fi
    echo "==> Copying custom rework pack from $REWORK_SRC (excluding caches & exported raw meshes)..."
    mkdir -p "$STAGE_DIR/rework"
    cp -R "$REWORK_SRC/." "$STAGE_DIR/rework/"
    rm -rf "$STAGE_DIR/rework/.cache" "$STAGE_DIR/rework/meshes/exported"
    find "$STAGE_DIR/rework" -type f -name '*.part' -delete
fi

echo "==> Running ship safety audit..."
BAD_FILES="$(find "$STAGE_DIR" -type f \( \
    -iname '*.lvl' -o -iname '*.ptr' -o -iname '*.cnt' -o \
    -iname '*.hos' -o -iname '*.hst' -o -iname '*.hxc' -o \
    -iname '*.bik' -o -iname 'rayman3.exe' -o -iname '*.gf' \
\) -print)"
if [[ -n "$BAD_FILES" ]]; then
    echo "ABORT: Proprietary Rayman 3 files detected in staging directory:" >&2
    echo "$BAD_FILES" >&2
    rm -rf "$STAGE_DIR"
    exit 1
fi

echo "==> Creating archive $ARCHIVE_PATH..."
tar -C "$DIST_DIR" -czf "$ARCHIVE_PATH" "$STAGE_NAME"

echo ""
echo "Release staged successfully:"
echo "  Folder:  $STAGE_DIR"
echo "  Archive: $ARCHIVE_PATH ($(du -h "$ARCHIVE_PATH" | cut -f1))"
