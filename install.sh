#!/usr/bin/env bash
# Universal installer entrypoint for Remaster Havoc.
# Dispatches to the platform-specific installer (Linux, macOS, or Windows).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

case "$(uname -s)" in
    Linux)
        exec "$ROOT_DIR/packaging/linux/install.sh" "$@"
        ;;
    Darwin)
        exec "$ROOT_DIR/packaging/macos/install.sh" "$@"
        ;;
    MINGW*|MSYS*|CYGWIN*)
        echo "Detected Windows shell environment. Running PowerShell installer..."
        if command -v pwsh >/dev/null 2>&1; then
            exec pwsh -ExecutionPolicy Bypass -File "$ROOT_DIR/packaging/windows/install.ps1" "$@"
        elif command -v powershell.exe >/dev/null 2>&1; then
            exec powershell.exe -ExecutionPolicy Bypass -File "$ROOT_DIR/packaging/windows/install.ps1" "$@"
        else
            echo "Please run packaging\\windows\\install.ps1 from Windows PowerShell:" >&2
            echo "  powershell -ExecutionPolicy Bypass -File .\\packaging\\windows\\install.ps1" >&2
            exit 1
        fi
        ;;
    *)
        echo "Unsupported OS '$(uname -s)'. Build directly with: cargo build --release --bin remaster-havoc" >&2
        exit 1
        ;;
esac
