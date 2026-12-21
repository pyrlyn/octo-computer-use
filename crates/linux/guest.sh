#!/bin/bash
# Start a new disposable graphical session on an authorized Linux guest.
# Execute from a text shell after building the fixed guest example.
set -euo pipefail
if [[ $# -lt 2 || $# -gt 3 || $1 != --approved-guest || $EUID == 0 ||
      -n ${DISPLAY:-} || -n ${WAYLAND_DISPLAY:-} ]]; then
    echo "Use --approved-guest {gnome|kde|x11} [--stream|--stream-timeout|--stream-revoke] from a non-root guest text shell" >&2
    exit 2
fi
/usr/bin/systemd-detect-virt --vm --quiet
if [[ $(loginctl show-session self -p Active --value) != yes ||
      $(loginctl show-session self -p LockedHint --value) != no ]]; then
    echo "An active, unlocked guest session is required" >&2
    exit 2
fi
export OCTO_STREAM=no
limit=60
if [[ $# == 3 ]]; then
    [[ ( $3 == --stream || $3 == --stream-timeout || $3 == --stream-revoke ) && $2 != x11 ]] || exit 2
    export OCTO_STREAM=$3
    limit=620
fi
cd "$(dirname "$0")/../.."
test -x target/debug/examples/linux_guest
umask 077
runtime=$(mktemp -d /tmp/octo-session-XXXXXXXX)
cleanup() {
    # The document portal can briefly outlive its private session bus.
    for _ in {1..50}; do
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

timeout -k 4 "$limit" dbus-run-session -- bash -eu <<'SESSION'
trap 'jobs -p | xargs -r kill 2>/dev/null || true' EXIT
start() { "$@" > /dev/null 2>&1 & }
start_x() {
    Xvfb -displayfd 3 -screen 0 1440x960x24 -nolisten tcp 3>"$XDG_RUNTIME_DIR/display" >/dev/null 2>&1 &
    for _ in {1..50}; do [[ -s $XDG_RUNTIME_DIR/display ]] && break; sleep .1; done
    read -r number < "$XDG_RUNTIME_DIR/display"
    export DISPLAY=:$number
    if [[ $OCTO_STREAM != no ]]; then
        echo "Manual chooser on guest X display $DISPLAY ($XDG_CURRENT_DESKTOP)"
    fi
    start openbox
    sleep .5
}
case "$XDG_CURRENT_DESKTOP" in
    GNOME)
        # Xvfb hosts Mutter's virtual seat. GTK can only use Wayland.
        start_x
        if [[ $OCTO_STREAM == --stream-revoke ]]; then
            # Leave space for the Shell stop button above the 800x600 fixture.
            export MUTTER_DEBUG_DUMMY_MODE_SPECS=1280x800
        fi
        start gnome-shell --mode=octo --nested --wayland --no-x11 --wayland-display "$WAYLAND_DISPLAY"
        unset DISPLAY
        ;;
    KDE)
        if [[ $OCTO_STREAM != no ]]; then
            # KWin 5 needs EGL pixmap binding for the nested portal preview.
            # Use Mesa's software Vulkan driver only on the outer Xvfb seat.
            cc -std=c11 -Wall -Wextra -Werror crates/linux/kde-present.c \
                -o "$XDG_RUNTIME_DIR/kde-present" -lxcb-damage -lxcb-present -lxcb
            start_x
            icd=/usr/share/vulkan/icd.d/lvp_icd.json
            test -r "$icd"
            # Avoid the Vulkan selector connecting to KWin before its event loop.
            start env KWIN_COMPOSE=O2 NODEVICE_SELECT=1 VK_DRIVER_FILES="$icd" MESA_LOADER_DRIVER_OVERRIDE=zink \
                GALLIUM_DRIVER=zink LIBGL_KOPPER_DRI2=true kwin_wayland --x11-display "$DISPLAY" \
                --width 1280 --height 800 --socket "$WAYLAND_DISPLAY"
            kwin_pid=$!
            outer=$DISPLAY
            unset DISPLAY
        else
            start kwin_wayland --virtual --width 1280 --height 800 --socket "$WAYLAND_DISPLAY"
        fi
        ;;
    Openbox) start_x; dbus-update-activation-environment DISPLAY ;;
esac
if [[ $XDG_SESSION_TYPE == wayland ]]; then
    for _ in {1..100}; do [[ -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ]] && break; sleep .1; done
    test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
    start pipewire
    start wireplumber
fi
sleep 2
if [[ $XDG_CURRENT_DESKTOP == KDE && $OCTO_STREAM != no ]]; then
    # Subscribe after KWin has initialized its output. Initial window
    # creation and the first swap must not produce duplicate completions.
    gdbus wait --session --timeout 5 org.kde.KWin
    kill -0 "$kwin_pid"
    clients=$(LC_ALL=C xprop -display "$outer" -root _NET_CLIENT_LIST)
    [[ $clients != *,* && $clients =~ [[:space:]](0x[0-9a-f]+)$ ]]
    output=${BASH_REMATCH[1]}
    owner=$(LC_ALL=C xprop -display "$outer" -id "$output" _NET_WM_PID)
    [[ $owner == "_NET_WM_PID(CARDINAL) = $kwin_pid" ]]
    DISPLAY="$outer" "$XDG_RUNTIME_DIR/kde-present" "$output" &
    if [[ $OCTO_STREAM == --stream-revoke ]]; then
        # The KDE portal publishes its End action to the Plasma system tray.
        start kded5
        gdbus wait --session --timeout 5 org.kde.kded5
        gdbus call --session --dest org.kde.kded5 --object-path /kded --method org.kde.kded5.loadModule statusnotifierwatcher >/dev/null
        gdbus wait --session --timeout 10 org.kde.StatusNotifierWatcher
        start env QT_QUICK_BACKEND=software plasmashell
        for _ in {1..100}; do
            state=$(gdbus call --session --dest org.kde.StatusNotifierWatcher \
                --object-path /StatusNotifierWatcher --method org.freedesktop.DBus.Properties.Get \
                org.kde.StatusNotifierWatcher IsStatusNotifierHostRegistered)
            [[ $state == '(<true>,)' ]] && break
            sleep .1
        done
        [[ $state == '(<true>,)' ]] || { echo "No Plasma tray for manual stop" >&2; exit 1; }
    fi
fi
start /usr/libexec/xdg-desktop-portal
gdbus wait --session --timeout 10 org.freedesktop.portal.Desktop
if [[ $OCTO_STREAM != no ]]; then
    timeout -k 2 595 target/debug/examples/linux_guest --approved-guest "$OCTO_STREAM"
else
    timeout -k 2 35 target/debug/examples/linux_guest --approved-guest
fi
SESSION
