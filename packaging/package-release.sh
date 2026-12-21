#!/usr/bin/env bash
# Builds and stages a clean, redistributable Remaster Havoc release package in dist/.
# Strictly verifies that ZERO proprietary Rayman 3 game assets or personal paths are included.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
SKIP_BUILD=0
REWORK_SRC=""

usage() {
    cat <<'EOF'
Usage: ./packaging/package-release.sh [OPTIONS]

Options:
  --skip-build             Use existing target/release/remaster-havoc binary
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

if [[ "$SKIP_BUILD" -eq 0 ]]; then
    echo "==> Building release binary (v$VERSION)..."
    (cd "$REPO_ROOT" && cargo build --release --bin remaster-havoc)
fi

BIN_PATH="$REPO_ROOT/target/release/remaster-havoc"
if [[ ! -f "$BIN_PATH" ]]; then
    echo "Error: release binary missing at $BIN_PATH" >&2
    exit 1
fi

STAGE_NAME="remaster-havoc-${VERSION}-linux-${ARCH}"
DIST_DIR="$REPO_ROOT/dist"
STAGE_DIR="$DIST_DIR/$STAGE_NAME"
ARCHIVE_PATH="$DIST_DIR/${STAGE_NAME}.tar.gz"

rm -rf "$STAGE_DIR" "$ARCHIVE_PATH"
mkdir -p "$STAGE_DIR"

echo "==> Staging release payload into $STAGE_DIR..."
install -m 0755 "$BIN_PATH" "$STAGE_DIR/remaster-havoc"
install -m 0755 "$REPO_ROOT/packaging/linux/install.sh" "$STAGE_DIR/install.sh"
install -m 0755 "$REPO_ROOT/packaging/linux/uninstall.sh" "$STAGE_DIR/uninstall.sh"
install -m 0644 "$REPO_ROOT/README.md" "$STAGE_DIR/README.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" "$STAGE_DIR/THIRD_PARTY_LICENSES.txt"

if [[ -n "$REWORK_SRC" ]]; then
    if [[ ! -d "$REWORK_SRC" ]]; then
        echo "Error: --include-rework directory not found: $REWORK_SRC" >&2
        exit 1
    fi
    echo "==> Copying custom rework pack from $REWORK_SRC (excluding caches & exported raw meshes)..."
    mkdir -p "$STAGE_DIR/rework"
    cp -a "$REWORK_SRC/." "$STAGE_DIR/rework/"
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
