#!/usr/bin/env bash
# Installs or upgrades Remaster Havoc cleanly over an existing Rayman 3: Hoodlum Havoc installation on Linux.
# Works both from a prebuilt release archive AND directly from a cloned source repository.
# Original game files (Gamedatabin, videos, Rayman3.exe) are never modified or deleted.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GAME_DIR=""
ASSUME_YES=0
CREATE_DESKTOP=1
FORCE_BUILD=0

usage() {
    cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Options:
  --game-dir <PATH>   Path to your pre-installed Rayman 3 folder (or Gamedatabin)
  --build             Build (or rebuild) from source with cargo before installing
  --yes, -y           Non-interactive mode (accept detected folder automatically)
  --no-desktop        Skip creating ~/.local/share/applications desktop entry & ~/.local/bin launcher
  --help, -h          Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --game-dir)
            GAME_DIR="${2:-}"
            shift 2
            ;;
        --build)
            FORCE_BUILD=1
            shift
            ;;
        --yes|-y)
            ASSUME_YES=1
            shift
            ;;
        --no-desktop)
            CREATE_DESKTOP=0
            shift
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

find_repo_root() {
    local d
    for d in "$SCRIPT_DIR" "$(cd "$SCRIPT_DIR/../.." 2>/dev/null && pwd || true)"; do
        if [[ -n "$d" && -f "$d/Cargo.toml" && -d "$d/crates/remaster-havoc" ]]; then
            printf '%s\n' "$d"
            return 0
        fi
    done
    return 1
}

has_file_ci() {
    local dir="$1" want="$2"
    [[ -d "$dir" ]] || return 1
    [[ -f "$dir/$want" ]] && return 0
    local found
    found="$(find "$dir" -maxdepth 1 -type f -iname "$want" -print -quit 2>/dev/null || true)"
    [[ -n "$found" ]]
}

validate_data_dir() {
    local data="$1"
    has_file_ci "$data" "fix.lvl" &&
    has_file_ci "$data" "tex32_1.cnt" &&
    has_file_ci "$data" "tex32_2.cnt" &&
    has_file_ci "$data" "vignette.cnt"
}

resolve_game_root() {
    local candidate="$1"
    [[ -n "$candidate" && -d "$candidate" ]] || return 1
    candidate="$(cd "$candidate" && pwd)"

    # If the user passed Gamedatabin directly, normalize to its parent Rayman 3 folder.
    if validate_data_dir "$candidate"; then
        local parent
        parent="$(dirname "$candidate")"
        if [[ -n "$parent" && "$parent" != "$candidate" ]]; then
            local sub
            sub="$(find "$parent" -maxdepth 1 -type d -iname "gamedatabin" -print -quit 2>/dev/null || true)"
            if [[ -n "$sub" ]] && validate_data_dir "$sub"; then
                printf '%s\n' "$parent"
                return 0
            fi
        fi
        printf '%s\n' "$candidate"
        return 0
    fi

    local sub
    sub="$(find "$candidate" -maxdepth 1 -type d -iname "gamedatabin" -print -quit 2>/dev/null || true)"
    if [[ -n "$sub" ]] && validate_data_dir "$sub"; then
        printf '%s\n' "$candidate"
        return 0
    fi
    return 1
}

detect_game_root() {
    if [[ -n "${R3_DATA:-}" ]]; then
        if resolve_game_root "$R3_DATA"; then
            return 0
        fi
    fi

    local candidates=(
        "$HOME/Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3"
        "$HOME/Games/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3"
        "$HOME/Games/Heroic/Rayman 3"
        "$HOME/Games/Heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3"
        "$HOME/.var/app/com.heroicgameslauncher.hgl/config/heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3"
        "$HOME/.wine/drive_c/GOG Games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/Ubi Soft/Rayman3"
        "$HOME/.local/share/Steam/steamapps/common/Rayman 3"
        "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Rayman 3"
        "$HOME/GOG Games/Rayman 3"
    )
    local c
    for c in "${candidates[@]}"; do
        if resolve_game_root "$c"; then
            return 0
        fi
    done

    # Scan native and Flatpak Bottles prefixes.
    local root bottle sub
    for root in \
        "$HOME/.local/share/bottles/bottles" \
        "$HOME/.var/app/com.usebottles.bottles/data/bottles/bottles"; do
        [[ -d "$root" ]] || continue
        for bottle in "$root"/*; do
            [[ -d "$bottle" ]] || continue
            for sub in \
                "drive_c/GOG Games/Rayman 3" \
                "drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3" \
                "drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3" \
                "drive_c/Program Files (x86)/Ubi Soft/Rayman3"; do
                if resolve_game_root "$bottle/$sub"; then
                    return 0
                fi
            done
        done
    done
    return 1
}

echo ""
echo "=============================================="
echo "  Rayman 3: Remaster Havoc — Linux Installer"
echo "=============================================="
echo ""

REPO_ROOT="$(find_repo_root || true)"
BIN_SRC=""
README_SRC=""
LICENSES_SRC=""
UNINSTALL_SRC="$SCRIPT_DIR/uninstall.sh"

if [[ "$FORCE_BUILD" -eq 0 && -f "$SCRIPT_DIR/remaster-havoc" ]]; then
    BIN_SRC="$SCRIPT_DIR/remaster-havoc"
elif [[ -n "$REPO_ROOT" ]]; then
    BIN_SRC="$REPO_ROOT/target/release/remaster-havoc"
    if [[ "$FORCE_BUILD" -eq 1 || ! -f "$BIN_SRC" ]]; then
        if ! command -v cargo >/dev/null 2>&1; then
            echo "Error: prebuilt binary not found and 'cargo' is not installed." >&2
            echo "Install Rust from https://rustup.rs/ or download a prebuilt release archive." >&2
            exit 1
        fi
        echo "Building Remaster Havoc release binary from source..."
        (cd "$REPO_ROOT" && cargo build --release --bin remaster-havoc)
    fi
fi

if [[ -z "$BIN_SRC" || ! -f "$BIN_SRC" ]]; then
    echo "Error: remaster-havoc binary not found next to install.sh ($SCRIPT_DIR)." >&2
    exit 1
fi

if [[ -f "$SCRIPT_DIR/README.txt" ]]; then
    README_SRC="$SCRIPT_DIR/README.txt"
elif [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/README.md" ]]; then
    README_SRC="$REPO_ROOT/README.md"
fi

if [[ -f "$SCRIPT_DIR/THIRD_PARTY_LICENSES.txt" ]]; then
    LICENSES_SRC="$SCRIPT_DIR/THIRD_PARTY_LICENSES.txt"
elif [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" ]]; then
    LICENSES_SRC="$REPO_ROOT/THIRD_PARTY_LICENSES.txt"
fi

TARGET_ROOT=""
if [[ -n "$GAME_DIR" ]]; then
    if ! TARGET_ROOT="$(resolve_game_root "$GAME_DIR")"; then
        echo "Error: No valid pre-installed Rayman 3 copy found in: $GAME_DIR" >&2
        echo "Expected Gamedatabin containing fix.lvl, tex32_1.cnt, tex32_2.cnt, and vignette.cnt." >&2
        exit 1
    fi
else
    if DETECTED="$(detect_game_root)"; then
        echo "Detected Rayman 3 installation: $DETECTED"
        if [[ "$ASSUME_YES" -eq 1 ]]; then
            TARGET_ROOT="$DETECTED"
        else
            read -r -p "Install Remaster Havoc into this folder? [Y/n] (or enter another path): " answer
            if [[ -z "$answer" || "$answer" =~ ^[Yy]$ ]]; then
                TARGET_ROOT="$DETECTED"
            elif [[ ! "$answer" =~ ^[Nn]$ ]]; then
                TARGET_ROOT="$(resolve_game_root "$answer" || true)"
            fi
        fi
    fi
fi

while [[ -z "$TARGET_ROOT" ]]; do
    if [[ "$ASSUME_YES" -eq 1 ]]; then
        echo "Error: No pre-installed Rayman 3 installation detected. Pass --game-dir <PATH>." >&2
        exit 1
    fi
    echo "A pre-installed copy of Rayman 3: Hoodlum Havoc (containing Gamedatabin) is required."
    read -r -p "Enter your Rayman 3 installation folder: " entered
    if TARGET_ROOT="$(resolve_game_root "$entered")"; then
        break
    fi
    echo "Could not find Gamedatabin/fix.lvl and core .cnt archives in '$entered'. Please try again." >&2
done

echo ""
echo "Installing Remaster Havoc into: $TARGET_ROOT"

MANIFEST="$TARGET_ROOT/.remaster-havoc-manifest"
: > "$MANIFEST"

install -m 0755 "$BIN_SRC" "$TARGET_ROOT/remaster-havoc"
printf 'file:remaster-havoc\n' >> "$MANIFEST"

if [[ -n "$README_SRC" && -f "$README_SRC" ]]; then
    install -m 0644 "$README_SRC" "$TARGET_ROOT/REMASTER_HAVOC_README.txt"
    printf 'file:REMASTER_HAVOC_README.txt\n' >> "$MANIFEST"
fi
if [[ -n "$LICENSES_SRC" && -f "$LICENSES_SRC" ]]; then
    install -m 0644 "$LICENSES_SRC" "$TARGET_ROOT/REMASTER_HAVOC_LICENSES.txt"
    printf 'file:REMASTER_HAVOC_LICENSES.txt\n' >> "$MANIFEST"
fi
if [[ -f "$UNINSTALL_SRC" ]]; then
    install -m 0755 "$UNINSTALL_SRC" "$TARGET_ROOT/uninstall-remaster-havoc.sh"
    printf 'file:uninstall-remaster-havoc.sh\n' >> "$MANIFEST"
fi

for subdir in rework ngx; do
    if [[ -d "$SCRIPT_DIR/$subdir" ]]; then
        mkdir -p "$TARGET_ROOT/$subdir"
        cp -a "$SCRIPT_DIR/$subdir/." "$TARGET_ROOT/$subdir/"
        printf 'dir:%s\n' "$subdir" >> "$MANIFEST"
    fi
done

if [[ "$CREATE_DESKTOP" -eq 1 ]]; then
    BIN_DIR="$HOME/.local/bin"
    APP_DIR="$HOME/.local/share/applications"
    mkdir -p "$BIN_DIR" "$APP_DIR"

    LAUNCHER="$BIN_DIR/remaster-havoc"
    cat > "$LAUNCHER" <<EOF
#!/usr/bin/env sh
exec "$TARGET_ROOT/remaster-havoc" --game-dir "$TARGET_ROOT" "\$@"
EOF
    chmod 0755 "$LAUNCHER"
    printf 'abs:%s\n' "$LAUNCHER" >> "$MANIFEST"

    ICON_LINE=""
    ICON_SRC=""
    if [[ -f "$SCRIPT_DIR/icon.png" ]]; then
        ICON_SRC="$SCRIPT_DIR/icon.png"
    elif [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" ]]; then
        ICON_SRC="$REPO_ROOT/crates/remaster-havoc/assets/icon.png"
    fi
    if [[ -n "$ICON_SRC" ]]; then
        ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
        mkdir -p "$ICON_DIR"
        install -m 0644 "$ICON_SRC" "$ICON_DIR/remaster-havoc.png"
        printf 'abs:%s\n' "$ICON_DIR/remaster-havoc.png" >> "$MANIFEST"
        ICON_LINE="Icon=remaster-havoc"
    fi

    DESKTOP_FILE="$APP_DIR/remaster-havoc.desktop"
    cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Rayman 3: Remaster Havoc
Comment=Native modern remaster engine for Rayman 3: Hoodlum Havoc
Exec="$TARGET_ROOT/remaster-havoc" --game-dir "$TARGET_ROOT"
Path=$TARGET_ROOT
Terminal=false
Categories=Game;ActionGame;
StartupWMClass=remaster-havoc
${ICON_LINE}
EOF
    printf 'abs:%s\n' "$DESKTOP_FILE" >> "$MANIFEST"

    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
fi

echo ""
echo "Installation complete!"
echo "Original Rayman 3 files remain untouched."
echo "Launch with: \"$TARGET_ROOT/remaster-havoc\""
if [[ "$CREATE_DESKTOP" -eq 1 ]]; then
    echo "Or launch 'Rayman 3: Remaster Havoc' from your application menu / 'remaster-havoc'."
fi
echo "To uninstall cleanly later, run: \"$TARGET_ROOT/uninstall-remaster-havoc.sh\""
echo ""
