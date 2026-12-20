# Linux guest acceptance

Use a clean, authorized Linux VM with an unlocked test session. No host
mounts, display, credentials or forwarded agent are needed. The launcher
refuses root and existing graphical sessions. It starts a private session
bus, software renderer and compositor under a temporary home. Run the
transport checks first on the build machine with
`moon run mcp-probe:smoke fixture-qa:verify`. Only the Rust workspace
manifests, lockfile and crates are needed in the guest.

The tested Ubuntu 24.04.5 arm64 image had Rust 1.95, gcc, libc6-dev and
the following packages installed in the guest with apt and no recommends.

```text
gnome-shell gnome-session-bin mutter kwin-wayland plasma-workspace
plasma-desktop xdg-desktop-portal xdg-desktop-portal-gnome
xdg-desktop-portal-kde xdg-desktop-portal-gtk xwayland xvfb xauth
openbox dbus-x11 at-spi2-core python3-gi gir1.2-atspi-2.0
gir1.2-gtk-3.0 fonts-dejavu-core qtwayland5 mesa-utils libgl1-mesa-dri
pipewire wireplumber gsettings-desktop-schemas libspa-0.2-modules
x11-utils x11-xserver-utils
```

From a guest text shell at the workspace root run

```sh
cargo test --locked -p octo-linux
cargo clippy --locked -p octo-linux --all-targets -- -D warnings
cargo build --locked -p octo-linux --example linux_guest
bash crates/linux/guest.sh --approved-guest gnome
bash crates/linux/guest.sh --approved-guest kde
bash crates/linux/guest.sh --approved-guest x11
```

The named GTK child exposes Settings and Other on the AT-SPI bus. Resolve
the unique connection by child PID before reading its tree. Require the
exact active window and one direct text child. The fixture changes its own
label through a fixed pipe command. Require fresh reads of off then on,
Other still off, and no dispatch for a stale reference or unsupported
action. Every session is time limited.

## Recorded results

| Guest profile | GTK connection | ScreenCast sources | RemoteDesktop devices |
| --- | --- | --- | --- |
| GNOME Shell 46, nested Mutter | Wayland | monitor, window, virtual (7) | keyboard, pointer (3) |
| KDE KWin 5.27, virtual framebuffer | Wayland | monitor, window (3) | keyboard, pointer, touchscreen (7) |
| Openbox on Xvfb | X11 | interface absent | interface absent |

These are the interfaces and bitmasks observed in the tested sessions.
The GNOME virtual seat uses an outer Xvfb display with the overview off.
The client and portals receive only Wayland in that profile. There is no
switch to X11 on error. The KDE case uses KWin and the KDE portal without
a full Plasma login. Other configurations can expose different capabilities.

Each profile reported observation ok, input unsupported and capture denied.
On both Wayland profiles the test creates and closes real ScreenCast sessions
through ashpd and runs a concurrent closure watcher. When the client closes
a portal, use `native::close_portal` with its matching grant. In both guests
the client-initiated Close returned without a Closed echo during the two-second
observation period. Local revocation therefore precedes the D-Bus call.
The test checks refusal of observation, input and capture, then creates a
new approved fixture grant and requires a new snapshot. On X11 the local
grant has no portal dependency.

Denial and reauthorization exercise Octo policy. No consent dialog is
automated. The test never requests Start, acquires a PipeWire stream,
sends desktop input or claims a user approved screen sharing.
