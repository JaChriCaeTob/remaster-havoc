#!/usr/bin/env bash
# Installs or upgrades Remaster Havoc cleanly over an existing Rayman 3: Hoodlum Havoc installation on macOS.
# Works both from a prebuilt release archive AND directly from a cloned source repository.
# Original game files (Gamedatabin, videos, Rayman3.exe) are never modified or deleted.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GAME_DIR=""
ASSUME_YES=0
CREATE_APP=1
FORCE_BUILD=0
APP_VERSION="1.14.0"

usage() {
    cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Options:
  --game-dir <PATH>   Path to your pre-installed Rayman 3 folder (or Gamedatabin)
  --build             Build (or rebuild) from source with cargo before installing
  --yes, -y           Non-interactive mode (accept detected folder automatically)
  --no-app            Skip creating ~/Applications/Remaster Havoc.app & ~/.local/bin/remaster-havoc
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
        --no-app|--no-desktop)
            CREATE_APP=0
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
    found="$(find "$dir" -maxdepth 1 -type f -iname "$want" -print 2>/dev/null | head -n 1 || true)"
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
            sub="$(find "$parent" -maxdepth 1 -type d -iname "gamedatabin" -print 2>/dev/null | head -n 1 || true)"
            if [[ -n "$sub" ]] && validate_data_dir "$sub"; then
                printf '%s\n' "$parent"
                return 0
            fi
        fi
        printf '%s\n' "$candidate"
        return 0
    fi

    local sub
    sub="$(find "$candidate" -maxdepth 1 -type d -iname "gamedatabin" -print 2>/dev/null | head -n 1 || true)"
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
        "$HOME/GOG Games/Rayman 3"
        "$HOME/Games/Rayman 3"
        "$HOME/Games/Heroic/Rayman 3"
        "$HOME/Games/Heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3"
        "$HOME/Applications/Rayman 3"
        "/Applications/Rayman 3"
        "$HOME/.wine/drive_c/GOG Games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3"
        "$HOME/.wine/drive_c/Program Files (x86)/Ubi Soft/Rayman3"
    )
    local c
    for c in "${candidates[@]}"; do
        if resolve_game_root "$c"; then
            return 0
        fi
    done

    # Scan CrossOver and Whisky bottles dynamically.
    local root bottle sub
    for root in \
        "$HOME/Library/Application Support/CrossOver/Bottles" \
        "$HOME/Library/Containers/com.isaacmarovitz.Whisky/Bottles"; do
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
echo "  Rayman 3: Remaster Havoc — macOS Installer"
echo "=============================================="
echo ""

REPO_ROOT="$(find_repo_root || true)"
BIN_SRC=""
README_SRC=""
LICENSES_SRC=""
UNINSTALL_SRC="$SCRIPT_DIR/uninstall.sh"

if [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/Cargo.toml" ]]; then
    PARSED_VER="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1 || true)"
    [[ -n "$PARSED_VER" ]] && APP_VERSION="$PARSED_VER"
fi

if [[ "$FORCE_BUILD" -eq 0 && -f "$SCRIPT_DIR/remaster-havoc" ]]; then
    BIN_SRC="$SCRIPT_DIR/remaster-havoc"
elif [[ -n "$REPO_ROOT" ]]; then
    BIN_SRC="$REPO_ROOT/target/release/remaster-havoc"
    if [[ "$FORCE_BUILD" -eq 1 || ! -f "$BIN_SRC" ]]; then
        if ! command -v cargo >/dev/null 2>&1; then
            echo "Error: prebuilt binary not found and 'cargo' is not installed." >&2
            echo "Install Rust from https://rustup.rs/ or download a prebuilt macOS release archive." >&2
            exit 1
        fi
        echo "Building Remaster Havoc release binary from source (Metal backend)..."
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
    echo "(Tip: extract your GOG installer or point to a CrossOver / Whisky / Heroic prefix folder.)"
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

if [[ -d "$SCRIPT_DIR/rework" ]]; then
    mkdir -p "$TARGET_ROOT/rework"
    cp -R "$SCRIPT_DIR/rework/." "$TARGET_ROOT/rework/"
    printf 'dir:rework\n' >> "$MANIFEST"
fi

# Clear Gatekeeper quarantine flag if unpacked from a downloaded archive.
if command -v xattr >/dev/null 2>&1; then
    xattr -dr com.apple.quarantine "$TARGET_ROOT/remaster-havoc" 2>/dev/null || true
fi

if [[ "$CREATE_APP" -eq 1 ]]; then
    BIN_DIR="$HOME/.local/bin"
    APP_BUNDLE="$HOME/Applications/Remaster Havoc.app"
    mkdir -p "$BIN_DIR" "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

    ICON_ICNS=""
    if [[ -f "$SCRIPT_DIR/icon.icns" ]]; then
        ICON_ICNS="$SCRIPT_DIR/icon.icns"
    elif [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/crates/remaster-havoc/assets/icon.icns" ]]; then
        ICON_ICNS="$REPO_ROOT/crates/remaster-havoc/assets/icon.icns"
    fi
    ICON_PLIST=""
    if [[ -n "$ICON_ICNS" ]]; then
        install -m 0644 "$ICON_ICNS" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
        ICON_PLIST="    <key>CFBundleIconFile</key>
    <string>AppIcon</string>"
    fi

    LAUNCHER="$BIN_DIR/remaster-havoc"
    cat > "$LAUNCHER" <<EOF
#!/usr/bin/env sh
exec "$TARGET_ROOT/remaster-havoc" --game-dir "$TARGET_ROOT" "\$@"
EOF
    chmod 0755 "$LAUNCHER"
    printf 'abs:%s\n' "$LAUNCHER" >> "$MANIFEST"

    cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Rayman 3: Remaster Havoc</string>
    <key>CFBundleExecutable</key>
    <string>remaster-havoc-launcher</string>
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
    <string>${APP_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${APP_VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.action-games</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

    cat > "$APP_BUNDLE/Contents/MacOS/remaster-havoc-launcher" <<EOF
#!/usr/bin/env sh
cd "$TARGET_ROOT" || exit 1
exec "$TARGET_ROOT/remaster-havoc" --game-dir "$TARGET_ROOT" "\$@"
EOF
    chmod 0755 "$APP_BUNDLE/Contents/MacOS/remaster-havoc-launcher"
    printf 'absdir:%s\n' "$APP_BUNDLE" >> "$MANIFEST"

    if command -v xattr >/dev/null 2>&1; then
        xattr -dr com.apple.quarantine "$APP_BUNDLE" 2>/dev/null || true
    fi
fi

echo ""
echo "Installation complete!"
echo "Original Rayman 3 files remain untouched."
echo "Launch with: \"$TARGET_ROOT/remaster-havoc\""
if [[ "$CREATE_APP" -eq 1 ]]; then
    echo "Or open:     \"$HOME/Applications/Remaster Havoc.app\" (or Spotlight: Remaster Havoc)"
fi
echo "To uninstall cleanly later, run: \"$TARGET_ROOT/uninstall-remaster-havoc.sh\""
echo ""
