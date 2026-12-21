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
plasma-desktop kded5 xdg-desktop-portal xdg-desktop-portal-gnome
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

## Live window check

[Issue #27](https://github.com/pyrlyn/octo-computer-use/issues/27) tracks
this separate, interactive check. The default profiles above only discover
capabilities and check the session lifetime. Live mode requires a dedicated
test VM with an active, unlocked logind session. Install the additional
guest packages used on Ubuntu 24.04.5.

```text
gir1.2-gstreamer-1.0 gir1.2-gst-plugins-base-1.0 python3-gst-1.0
gstreamer1.0-plugins-base gstreamer1.0-pipewire mesa-vulkan-drivers
libxcb-damage0-dev libxcb-present-dev
```

Run each command separately. Leave the chooser untouched for the first two
checks. Each requires a three-second Start timeout and a successful Close
without granting access or opening the PipeWire remote.

```sh
bash crates/linux/guest.sh --approved-guest gnome --stream-timeout
bash crates/linux/guest.sh --approved-guest kde --stream-timeout
bash crates/linux/guest.sh --approved-guest gnome --stream
bash crates/linux/guest.sh --approved-guest kde --stream
```

For each `--stream` run, use the guest console to view the private Xvfb
display printed by the launcher. In this headless VM we used x11vnc and a
temporary, authenticated viewer over a loopback-only SSH tunnel without
clipboard sharing. Keep the viewer separate from the client. Only the human
operator may select **Octo Live Test**, clear any restore option and choose
**Share**. Cancel if another source is present. The request expires after
nine minutes or earlier if the guest locks. The launcher never sends
desktop input or changes permissions.

An earlier KDE dialog outlived the guest's idle lock. The probe now polls
the calling session's logind Active and LockedHint properties every 250 ms
and checks them again before opening the remote, starting the consumer
and accepting evidence. A missing, inactive or locked session aborts the
test. Each read has a one-second deadline. Start a fresh authorized session
for another attempt.

Mutter and KWin run nested on the outer display. The test window and portal
use Wayland. The KWin 5.27 X11 backend fell back to QPainter without EGL
pixmap binding and its preview crashed. For this profile only, KWin uses
Mesa Zink with software Vulkan (lavapipe). The Vulkan device selector must
stay off for KWin to avoid connecting to its own Wayland socket during startup.
No render group or physical GPU is required.

The software KWin seat also needs a frame clock. In the failing run the
outer window stopped updating after its initial damage event. The GTK
window was mapped but stopped committing frames even with no chooser.
[KWin 5.27.11](https://github.com/KDE/kwin/blob/v5.27.11/src/backends/x11/windowed/x11_windowed_output.cpp#L262-L266)
waits for X Present completion to finish a frame. The guest launcher
checks that the only window on its private Xvfb display belongs to the
KWin process it started. After output initialization, `kde-present.c`
requests an X server timing notification for each batch of damage to
that window. The helper neither reads pixels nor sends input. It runs
only in KDE stream modes.

Before contacting the ScreenCast portal, both Wayland profiles now
require three GTK paints spanning two color changes. Without the timing
helper this failed within the fixture deadline on the affected VM, before
the chooser opened. In the fixed profile `--stream-timeout` has to reach
Start and expire there. A stalled fixture fails this negative test too.

The client logs the Start response and the opening of the restricted
PipeWire remote separately. Treat the animated fixture, the chooser's
internal preview and these milestones only as diagnostics. Acceptance
requires the consumer's verified transitions and the final shutdown check.

The probe requests one nonpersistent window. It rejects ambiguous or
untyped results, restore tokens and invalid node IDs. It passes the portal
socket and selected node to GStreamer with the default remote disabled.
GTK now requires an 800×600 allocation and checks it before the request.
The first GNOME run showed that a default size hint could disagree with
the delivered video. Two separate interior samples must agree across
three red/blue transitions. The consumer discards frames in memory.
It waits for end of stream or a source resource error after local
revocation and portal Close. Missing evidence fails the run.

This fixture relies on a human selecting the sole synthetic window.
The portal source type alone cannot identify an arbitrary application's
window. The `--stream` test covers client-initiated shutdown. No guest mode
provides physical input or a CLI/MCP capture API.

### Native stream results for [#27](https://github.com/pyrlyn/octo-computer-use/issues/27)

| Guest (PipeWire 1.0.5) | Without a selection | Manually selected stream |
| --- | --- | --- |
| GNOME Shell 46, portal-gnome 46.2 ([2f4c526](https://github.com/pyrlyn/octo-computer-use/commit/2f4c52695acca5ede7bf2b54cd99c6b6c5b8731e)) | Start timed out and closed | 4 matching frames, 3 transitions, capture revoked and stream ended |
| KWin 5.27.11, portal-kde 5.27.11 ([fd2da3d](https://github.com/pyrlyn/octo-computer-use/commit/fd2da3d4977fb563d8c7612a9a943d267f6a1a11)) | Start timed out and closed | 4 matching frames, 3 transitions, capture revoked and stream ended |

On Ubuntu 24.04.5 arm64 with xdg-desktop-portal 1.18.4, the KDE run
used the display fix from [PR #30](https://github.com/pyrlyn/octo-computer-use/pull/30).
After the operator selected **Octo Live Test** and clicked **Share**, the
client received the Start response and opened the portal remote for one
ephemeral window. The consumer verified the changing 800×600 frames.
Local Close blocked further capture immediately and the consumer exited
successfully after stream termination. The chooser also logged a warning
at `ScreenChooserDialog.qml:141` in this successful run. That warning
alone cannot diagnose a failed Start.

The GNOME live result in [PR #29](https://github.com/pyrlyn/octo-computer-use/pull/29)
was recorded before the additional logind checks.
Both portals were retested for timeout with those checks enabled. Separate
private PipeWire tests rejected a mismatched size and a frozen image.
They provide consumer regression coverage only.

### Manual revocation

For [#32](https://github.com/pyrlyn/octo-computer-use/issues/32), run each
profile separately with the same build, isolated guest console and manual
selection rules as the [live window check](#live-window-check).

```sh
bash crates/linux/guest.sh --approved-guest gnome --stream-revoke
bash crates/linux/guest.sh --approved-guest kde --stream-revoke
```

Select only **Octo Live Test**, disable restore and click **Share**.
Wait for **LIVE** inside the changing window. Use the guest's own control
while the stream is running. Leave the viewer connected until the test exits.

* In GNOME Shell 46 click the screen sharing indicator on the right of
  the guest's top bar. In this VM it appeared as an orange circle with no
  visible stop square. One click stops sharing. The nested display is
  1280×800 to leave the panel visible.
  Mutter 46 supplies a 1280×800 buffer for this window in this profile.
  GTK still checks the 800×600 window. Both sampled points are inside it.
  Other live checks expect exactly 800×600 buffers.
* In Plasma 5.27 right-click the red **Screen casting** icon in the guest
  system tray and select **End** from its menu. The disposable profile
  starts kded5, its status notifier watcher and plasmashell. It checks that
  a tray host is registered before Start.

The Start deadline is six minutes. The operator has up to three minutes
after frame verification to stop sharing, subject to the guest lock check.
The consumer checks three color changes and then monitors only buffer counts
and terminal messages. It requires continued delivery before LIVE and
rejects stalls over two seconds. The client keeps the original watcher
running and sends no Close during the stop check. The two required events
are a Session.Closed signal and EOS or a resource error from the selected
PipeWire source. Either can arrive first. The other must follow within five
seconds. Bus loss and watcher cancellation revoke access but fail this test.
Both observation and capture must be refused on the original grant at
closure and after successful consumer exit with the fixture still running.

#### Native results for #32

On [117b6df](https://github.com/pyrlyn/octo-computer-use/commit/117b6dfb98a3983c72433b31cf56c8bed891334c)
both runs used the dedicated Ubuntu 24.04.5 arm64 VM with PipeWire 1.0.5
and xdg-desktop-portal 1.18.4. At the owner's request, the guest desktop
controls were operated interactively through the VM viewer using a GUI
driver. Each session shared only **Octo Live Test** without persistence.
The probe sent no input and issued no local Close during the stop check.

| Guest | Matching frames | Color changes | Further buffers | Stop after LIVE |
| --- | ---: | ---: | ---: | --- |
| GNOME Shell 46, portal-gnome 46.2 | 4 | 3 | 32 | Top bar sharing indicator |
| KWin 5.27.11, Plasma 5.27.12, portal-kde 5.27.11 | 4 | 3 | 123 | Tray menu **End** |

Both runs received `Session.Closed` and confirmed `PermissionRequired`
for observation and capture on the original grant. PipeWire terminated,
the consumer exited successfully and the same denial held while the
fixture was still running. Both probes exited with status 0. Further
buffers are sink counters after the third change. Their counts depend on
how long the operator takes to stop sharing.
