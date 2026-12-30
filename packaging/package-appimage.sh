#!/usr/bin/env bash
# Builds a portable Type-2 SquashFS Linux AppImage for Remaster Havoc.
# Follows both AppImageHub catalog guidelines and RecompLauncher's unpacked-AppImage standards:
#   - recomplauncher.json sits at the AppDir root
#   - AppRun runs directly from any unpacked directory with APPIMAGE unset
#   - Bundles non-base XKB/X11 runtime fallback libraries (loaded only when missing on host)
#   - Ships freedesktop .desktop, 256x256 icon, and validated AppStream metainfo
#   - Built on ubuntu-22.04 (glibc 2.35) in CI; zero proprietary game files included
#   - Embeds AppImageUpdate zsync metadata (-u) and emits a matching .zsync sidecar
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
SKIP_BUILD=0
TARGET_TRIPLE=""
CUSTOM_BIN=""
EMBED_UPDATE_INFO=1
REQUIRE_UPDATE_INFO=0

usage() {
    cat <<'EOF'
Usage: ./packaging/package-appimage.sh [OPTIONS]

Options:
  --skip-build             Use existing compiled release binary
  --target <TRIPLE>        Build/stage a specific Rust target triple (e.g. x86_64-unknown-linux-gnu)
  --binary <PATH>          Stage a prebuilt remaster-havoc binary from PATH (implies --skip-build)
  --no-update-info         Skip embedding AppImageUpdate metadata and generating a .zsync file
  --require-update-info    Fail if zsyncmake is missing or update info / .zsync cannot be created (used in CI)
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
        --binary)
            CUSTOM_BIN="${2:-}"
            SKIP_BUILD=1
            shift 2
            ;;
        --no-update-info)
            EMBED_UPDATE_INFO=0
            shift
            ;;
        --require-update-info)
            EMBED_UPDATE_INFO=1
            REQUIRE_UPDATE_INFO=1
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

if [[ "$(uname -s)" != "Linux" ]]; then
    echo "Error: package-appimage.sh only runs on Linux." >&2
    exit 1
fi

if [[ -n "$CUSTOM_BIN" ]]; then
    BIN_PATH="$CUSTOM_BIN"
elif [[ -n "$TARGET_TRIPLE" ]]; then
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

resolve_host_lib() {
    local soname="$1"
    local arch_tag="x86-64"
    local search_dirs="/usr/lib/x86_64-linux-gnu /lib/x86_64-linux-gnu /usr/lib64 /lib64 /usr/lib"
    if [[ "$ARCH" == "aarch64" ]]; then
        arch_tag="AArch64"
        search_dirs="/usr/lib/aarch64-linux-gnu /lib/aarch64-linux-gnu /usr/lib64 /lib64 /usr/lib"
    fi

    local ldcfg=""
    if command -v ldconfig >/dev/null 2>&1; then
        ldcfg="ldconfig"
    elif [[ -x /sbin/ldconfig ]]; then
        ldcfg="/sbin/ldconfig"
    elif [[ -x /usr/sbin/ldconfig ]]; then
        ldcfg="/usr/sbin/ldconfig"
    fi

    if [[ -n "$ldcfg" ]]; then
        local hit
        hit="$("$ldcfg" -p 2>/dev/null | awk -v l="$soname" -v a="$arch_tag" '$1 == l && index($0, a) > 0 { print $NF; exit }')"
        if [[ -n "$hit" && -r "$hit" ]]; then
            readlink -f "$hit"
            return 0
        fi
    fi

    local d
    for d in $search_dirs; do
        if [[ -r "$d/$soname" ]]; then
            readlink -f "$d/$soname"
            return 0
        fi
    done
    return 1
}

DIST_DIR="$REPO_ROOT/dist"
APPDIR="$DIST_DIR/RemasterHavoc.AppDir"
# AppImageHub naming convention: omit "linux" since all AppImages target Linux.
OUT_BASENAME="Remaster_Havoc-${VERSION}-${ARCH}.AppImage"
OUT_APPIMAGE="$DIST_DIR/$OUT_BASENAME"
OUT_ZSYNC="${OUT_APPIMAGE}.zsync"
# AppImageUpdate GitHub Releases zsync descriptor:
# https://docs.appimage.org/packaging-guide/optional/updates.html#using-gh-releases-zsync
UPDATE_INFO="gh-releases-zsync|JaChriCaeTob|remaster-havoc|latest|Remaster_Havoc-*-${ARCH}.AppImage.zsync"

if [[ "$EMBED_UPDATE_INFO" -eq 1 ]]; then
    if ! command -v zsyncmake >/dev/null 2>&1; then
        if [[ "$REQUIRE_UPDATE_INFO" -eq 1 ]]; then
            echo "Error: zsyncmake is required for --require-update-info but was not found in PATH." >&2
            echo "Install on Debian/Ubuntu: sudo apt-get install -y zsync" >&2
            exit 1
        fi
        echo "Warning: zsyncmake not found; skipping AppImageUpdate metadata & .zsync generation." >&2
        echo "Install zsync (e.g. 'sudo apt-get install -y zsync') or pass --no-update-info to silence." >&2
        EMBED_UPDATE_INFO=0
    fi
fi

rm -rf "$APPDIR" "$OUT_APPIMAGE" "$OUT_ZSYNC" "$REPO_ROOT/${OUT_BASENAME}.zsync"
mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/lib/fallback" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
    "$APPDIR/usr/share/metainfo"

echo "==> Staging AppDir at $APPDIR..."
install -m 0755 "$BIN_PATH" "$APPDIR/usr/bin/remaster-havoc"
install -m 0644 "$REPO_ROOT/recomplauncher.json" "$APPDIR/recomplauncher.json"
install -m 0644 "$REPO_ROOT/README.md" "$APPDIR/README.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY_LICENSES.txt" "$APPDIR/THIRD_PARTY_LICENSES.txt"
install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" "$APPDIR/remaster-havoc.png"
install -m 0644 "$REPO_ROOT/crates/remaster-havoc/assets/icon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/remaster-havoc.png"
ln -sf "remaster-havoc.png" "$APPDIR/.DirIcon"

# Bundle non-excluded XKB / X11 client libraries dynamically loaded by winit/xkbcommon-dl
# so the AppImage launches cleanly on minimal Linux environments lacking libxkbcommon-x11.
# Each library lives in its own fallback subdir and AppRun only exposes subdirs missing on the host.
echo "==> Bundling XKB/X11 fallback runtime libraries..."
FALLBACK_LIBS=(
    "xkbcommon:libxkbcommon.so.0"
    "xkbcommon-x11:libxkbcommon-x11.so.0"
    "xcb-xkb:libxcb-xkb.so.1"
    "xcursor:libXcursor.so.1"
    "xfixes:libXfixes.so.3"
    "xrender:libXrender.so.1"
    "xi:libXi.so.6"
    "xext:libXext.so.6"
)
for spec in "${FALLBACK_LIBS[@]}"; do
    slug="${spec%%:*}"
    soname="${spec#*:}"
    if ! lib_src="$(resolve_host_lib "$soname")"; then
        echo "Error: required runtime library '$soname' not found on build host." >&2
        echo "Install on Debian/Ubuntu: sudo apt-get install -y libxkbcommon0 libxkbcommon-x11-0 libxcursor1 libxi6" >&2
        rm -rf "$APPDIR"
        exit 1
    fi
    mkdir -p "$APPDIR/usr/lib/fallback/$slug"
    install -m 0644 "$lib_src" "$APPDIR/usr/lib/fallback/$slug/$soname"
    echo "  + $soname <= $lib_src"
done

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
install -m 0644 "$APPDIR/remaster-havoc.desktop" "$APPDIR/usr/share/applications/remaster-havoc.desktop"

APPDATA_SRC="$REPO_ROOT/packaging/linux/io.github.jachricaetob.remaster_havoc.appdata.xml"
if [[ -f "$APPDATA_SRC" ]]; then
    RELEASE_DATE="$(git -C "$REPO_ROOT" log -1 --format=%cs 2>/dev/null || date -u +%Y-%m-%d)"
    sed \
        -e "s/@VERSION@/${VERSION}/g" \
        -e "s/@DATE@/${RELEASE_DATE}/g" \
        "$APPDATA_SRC" > "$APPDIR/usr/share/metainfo/io.github.jachricaetob.remaster_havoc.appdata.xml"
fi

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env sh
set -eu
HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
export APPDIR="${APPDIR:-$HERE}"

if [ -d "$HERE/usr/lib" ]; then
    for so in "$HERE/usr/lib"/*.so*; do
        if [ -e "$so" ]; then
            LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            export LD_LIBRARY_PATH
            break
        fi
    done
fi

# Expose bundled XKB/X11 fallback libraries only when missing on the host system,
# ensuring minimal distros work out of the box without shadowing newer host libraries.
if [ -d "$HERE/usr/lib/fallback" ]; then
    ARCH_NAME="$(uname -m 2>/dev/null || echo x86_64)"
    case "$ARCH_NAME" in
        aarch64|arm64)
            LDCONFIG_ARCH="AArch64"
            HOST_LIB_DIRS="/lib/aarch64-linux-gnu /usr/lib/aarch64-linux-gnu /lib64 /usr/lib64 /usr/lib"
            ;;
        *)
            LDCONFIG_ARCH="x86-64"
            HOST_LIB_DIRS="/lib/x86_64-linux-gnu /usr/lib/x86_64-linux-gnu /lib64 /usr/lib64 /usr/lib"
            ;;
    esac

    LDCONFIG_BIN=""
    if command -v ldconfig >/dev/null 2>&1; then
        LDCONFIG_BIN="ldconfig"
    elif [ -x /sbin/ldconfig ]; then
        LDCONFIG_BIN="/sbin/ldconfig"
    elif [ -x /usr/sbin/ldconfig ]; then
        LDCONFIG_BIN="/usr/sbin/ldconfig"
    fi
    LDCONFIG_CACHE=""
    if [ -n "$LDCONFIG_BIN" ]; then
        LDCONFIG_CACHE="$("$LDCONFIG_BIN" -p 2>/dev/null || true)"
    fi

    host_has_lib() {
        lib="$1"
        if [ -n "$LDCONFIG_CACHE" ]; then
            hit="$(printf '%s\n' "$LDCONFIG_CACHE" | awk -v l="$lib" -v a="$LDCONFIG_ARCH" '$1 == l && index($0, a) > 0 { print $NF; exit }')"
            if [ -n "$hit" ] && [ -e "$hit" ]; then
                return 0
            fi
        fi
        for d in $HOST_LIB_DIRS; do
            if [ -e "$d/$lib" ]; then
                return 0
            fi
        done
        return 1
    }

    for sub in "$HERE/usr/lib/fallback"/*; do
        [ -d "$sub" ] || continue
        for so in "$sub"/*.so*; do
            [ -e "$so" ] || continue
            soname="$(basename "$so")"
            if ! host_has_lib "$soname"; then
                LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$sub"
                export LD_LIBRARY_PATH
            fi
            break
        done
    done
fi

exec "$HERE/usr/bin/remaster-havoc" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

echo "==> Running ship safety & metadata audits..."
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

BLACKLISTED_LIBS="$(find "$APPDIR/usr/lib" -type f -printf '%f\n' | grep -E '^(libc|libm|libdl|libpthread|librt|libgcc_s|libstdc\+\+|libasound|libX11|libX11-xcb|libxcb|libwayland-client|libGL|libEGL|libGLX|libGLdispatch|libOpenGL|libdrm|libvulkan)\.so' || true)"
if [[ -n "$BLACKLISTED_LIBS" ]]; then
    echo "ABORT: Blacklisted host system libraries detected in AppDir:" >&2
    echo "$BLACKLISTED_LIBS" >&2
    rm -rf "$APPDIR"
    exit 1
fi

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$APPDIR/remaster-havoc.desktop"
fi
if command -v appstreamcli >/dev/null 2>&1 && [[ -f "$APPDIR/usr/share/metainfo/io.github.jachricaetob.remaster_havoc.appdata.xml" ]]; then
    appstreamcli validate-tree --no-net "$APPDIR"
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
        curl -fSL --retry 5 --retry-delay 5 --retry-all-errors -o "$TOOL_BIN" \
            "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
        chmod 0755 "$TOOL_BIN"
    fi
    APPIMAGETOOL="$TOOL_BIN"
fi

echo "==> Packing $OUT_APPIMAGE..."
APPIMAGETOOL_ARGS=(--no-appstream)
if [[ "$EMBED_UPDATE_INFO" -eq 1 ]]; then
    echo "    Embedding AppImageUpdate info: $UPDATE_INFO"
    APPIMAGETOOL_ARGS+=(-u "$UPDATE_INFO")
fi
# Run inside $DIST_DIR with a relative output filename so appimagetool always writes
# the .zsync sidecar beside the AppImage with a clean relative URL (and never leaves
# a stray .zsync in the repository root).
(
    cd "$DIST_DIR"
    ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" "${APPIMAGETOOL_ARGS[@]}" "$APPDIR" "$OUT_BASENAME"
)
chmod 0755 "$OUT_APPIMAGE"
rm -rf "$APPDIR"

# Move or clean up any stray .zsync if an older appimagetool wrote it to repo root.
if [[ -f "$REPO_ROOT/${OUT_BASENAME}.zsync" ]]; then
    if [[ ! -f "$OUT_ZSYNC" ]]; then
        mv "$REPO_ROOT/${OUT_BASENAME}.zsync" "$OUT_ZSYNC"
    else
        rm -f "$REPO_ROOT/${OUT_BASENAME}.zsync"
    fi
fi

EMBEDDED_UPD_INFO=""
if [[ "$EMBED_UPDATE_INFO" -eq 1 ]]; then
    if [[ ! -s "$OUT_ZSYNC" ]]; then
        echo "Error: expected non-empty zsync file at $OUT_ZSYNC after appimagetool -u." >&2
        exit 1
    fi
    if command -v readelf >/dev/null 2>&1; then
        EMBEDDED_UPD_INFO="$(readelf -p .upd_info "$OUT_APPIMAGE" 2>/dev/null | grep -F "$UPDATE_INFO" | sed 's/^[[:space:]]*\[[[:space:]]*[0-9a-fA-F]*\][[:space:]]*//' | head -n 1 || true)"
    elif command -v objdump >/dev/null 2>&1; then
        if objdump -s -j .upd_info "$OUT_APPIMAGE" 2>/dev/null | tr -d '\n' | grep -q "gh-releases-zsync"; then
            EMBEDDED_UPD_INFO="$UPDATE_INFO"
        fi
    elif grep -a -q -F "$UPDATE_INFO" "$OUT_APPIMAGE" 2>/dev/null; then
        EMBEDDED_UPD_INFO="$UPDATE_INFO"
    fi

    if [[ -z "$EMBEDDED_UPD_INFO" ]]; then
        echo "Error: failed to verify embedded .upd_info section in $OUT_APPIMAGE." >&2
        exit 1
    fi
fi

echo ""
echo "AppImage built successfully:"
echo "  AppImage: $OUT_APPIMAGE ($(du -h "$OUT_APPIMAGE" | cut -f1))"
if [[ "$EMBED_UPDATE_INFO" -eq 1 ]]; then
    echo "  Zsync:    $OUT_ZSYNC ($(du -h "$OUT_ZSYNC" | cut -f1))"
    echo "  UpdInfo:  $EMBEDDED_UPD_INFO"
fi
