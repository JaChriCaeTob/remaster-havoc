#!/bin/sh
# Runs Remaster Havoc in a headless Wayland compositor (cage), so no window
# appears on the desktop, and saves one frame of the app as BMP:
#
#   tools/capture.sh out.bmp [--wait 3] [--page textures --select menu ...]
#
# Needs cage (wlroots). The frame is read back from the app's own swapchain.
set -eu
out=$1
shift
bin=${RH_BIN:-"$(dirname "$0")/../target/debug/remaster-havoc"}
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=vulkan \
    exec timeout 90 cage -- "$bin" --screenshot "$out" "$@"
