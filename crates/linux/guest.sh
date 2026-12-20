#!/bin/bash
# Start a new disposable graphical session on an authorized Linux guest.
# Execute from a text shell after building the fixed guest example.
set -euo pipefail
if [[ $# != 2 || $1 != --approved-guest || $EUID == 0 ||
      -n ${DISPLAY:-} || -n ${WAYLAND_DISPLAY:-} ]]; then
    echo "Use --approved-guest {gnome|kde|x11} from a non-root guest text shell" >&2
    exit 2
fi
/usr/bin/systemd-detect-virt --vm --quiet
cd "$(dirname "$0")/../.."
test -x target/debug/examples/linux_guest
umask 077
runtime=$(mktemp -d /tmp/octo-session-XXXXXXXX)
cleanup() {
    # The document portal can briefly outlive its private session bus.
    for i in {1..50}; do
        sleep .1
        if ! grep -Fq " $runtime/doc " /proc/self/mountinfo &&
           { [[ ! -e $runtime/doc ]] || rmdir "$runtime/doc" 2>/dev/null; }; then
            rm -rf --one-file-system -- "$runtime"
            return
        fi
    done
    echo "Guest session still mounted, keeping its private directory" >&2
    return 1
}
trap cleanup EXIT
export XDG_RUNTIME_DIR=$runtime HOME=$runtime/home
export XDG_CONFIG_HOME=$HOME/.config
mkdir -p "$XDG_CONFIG_HOME"
unset DBUS_SESSION_BUS_ADDRESS AT_SPI_BUS_ADDRESS
export LIBGL_ALWAYS_SOFTWARE=1 GSETTINGS_BACKEND=memory
export XDG_SESSION_TYPE=wayland WAYLAND_DISPLAY=wayland-octo GDK_BACKEND=wayland
case "$2" in
    gnome)
        # No overview on the virtual display. Do not send focus keys.
        export XDG_CURRENT_DESKTOP=GNOME XDG_DATA_DIRS="$runtime/data:/usr/local/share:/usr/share"
        mkdir -p "$runtime/data/gnome-shell/modes"
        echo '{"parentMode":"user","hasOverview":false}' > "$runtime/data/gnome-shell/modes/octo.json"
        ;;
    kde) export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=5 QT_QPA_PLATFORM=wayland ;;
    x11)
        export XDG_CURRENT_DESKTOP=Openbox XDG_SESSION_TYPE=x11 GDK_BACKEND=x11
        unset WAYLAND_DISPLAY
        ;;
    *) exit 2 ;;
esac

timeout -k 4 60 dbus-run-session -- bash -eu <<'SESSION'
trap 'jobs -p | xargs -r kill 2>/dev/null || true' EXIT
start() { "$@" > /dev/null 2>&1 & }
start_x() {
    Xvfb -displayfd 3 -screen 0 1440x960x24 -nolisten tcp 3>"$XDG_RUNTIME_DIR/display" >/dev/null 2>&1 &
    for i in {1..50}; do [[ -s $XDG_RUNTIME_DIR/display ]] && break; sleep .1; done
    read -r number < "$XDG_RUNTIME_DIR/display"
    export DISPLAY=:$number
    start openbox
    sleep .5
}
case "$XDG_CURRENT_DESKTOP" in
    GNOME)
        # Xvfb hosts Mutter's virtual seat. GTK can only use Wayland.
        start_x
        start gnome-shell --mode=octo --nested --wayland --no-x11 --wayland-display "$WAYLAND_DISPLAY"
        unset DISPLAY
        ;;
    KDE)
        start kwin_wayland --virtual --width 1280 --height 800 --socket "$WAYLAND_DISPLAY"
        ;;
    Openbox) start_x; dbus-update-activation-environment DISPLAY ;;
esac
if [[ $XDG_SESSION_TYPE == wayland ]]; then
    for i in {1..100}; do [[ -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ]] && break; sleep .1; done
    test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
    start pipewire
    start wireplumber
fi
sleep 2
start /usr/libexec/xdg-desktop-portal
gdbus wait --session --timeout 10 org.freedesktop.portal.Desktop
timeout -k 2 35 target/debug/examples/linux_guest --approved-guest
SESSION
