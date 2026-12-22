#!/usr/bin/env bash
# Cleanly uninstalls Remaster Havoc from an existing Rayman 3 installation folder on macOS.
# Never modifies or removes original Rayman 3 files.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GAME_DIR=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --game-dir)
            GAME_DIR="${2:-}"
            shift 2
            ;;
        --help|-h)
            echo "Usage: ./uninstall.sh [--game-dir <PATH>]"
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

TARGET_ROOT="${GAME_DIR:-$SCRIPT_DIR}"
TARGET_ROOT="$(cd "$TARGET_ROOT" && pwd)"
MANIFEST="$TARGET_ROOT/.remaster-havoc-manifest"

echo ""
echo "Uninstalling Remaster Havoc from: $TARGET_ROOT"

if [[ -f "$MANIFEST" ]]; then
    while IFS= read -r entry; do
        [[ -z "$entry" ]] && continue
        kind="${entry%%:*}"
        rel="${entry#*:}"
        case "$kind" in
            file)
                [[ "$rel" == "uninstall-remaster-havoc.sh" ]] && continue
                if [[ -f "$TARGET_ROOT/$rel" ]]; then
                    rm -f "$TARGET_ROOT/$rel"
                    echo "  Removed $rel"
                fi
                ;;
            dir)
                if [[ -d "$TARGET_ROOT/$rel" ]]; then
                    rm -rf "$TARGET_ROOT/$rel"
                    echo "  Removed $rel/"
                fi
                ;;
            abs)
                if [[ -f "$rel" ]]; then
                    rm -f "$rel"
                    echo "  Removed $rel"
                fi
                ;;
            absdir)
                if [[ -d "$rel" ]]; then
                    rm -rf "$rel"
                    echo "  Removed $rel"
                fi
                ;;
        esac
    done < "$MANIFEST"
    rm -f "$MANIFEST"
else
    for f in remaster-havoc REMASTER_HAVOC_README.txt REMASTER_HAVOC_LICENSES.txt; do
        if [[ -f "$TARGET_ROOT/$f" ]]; then
            rm -f "$TARGET_ROOT/$f"
            echo "  Removed $f"
        fi
    done
    if [[ -d "$HOME/Applications/Remaster Havoc.app" ]]; then
        rm -rf "$HOME/Applications/Remaster Havoc.app"
        echo "  Removed $HOME/Applications/Remaster Havoc.app"
    fi
fi

if [[ -f "$TARGET_ROOT/uninstall-remaster-havoc.sh" ]]; then
    rm -f "$TARGET_ROOT/uninstall-remaster-havoc.sh"
    echo "  Removed uninstall-remaster-havoc.sh"
fi

echo ""
echo "Remaster Havoc uninstalled cleanly. Original Rayman 3 files were preserved."
echo ""
