"""One Wayland fixture, changing its own colored surface. No desktop input."""
import sys
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

window = Gtk.Window(title="Octo Live Test")
window.set_size_request(800, 600)
window.set_resizable(False)
window.set_decorated(False)
style = Gtk.CssProvider()
style.load_from_data(b"""
window {background: #e51c33;}
window.blue {background: #1c33e5;}
label {color: white; font: bold 32px Sans;}
""")
context = window.get_style_context()
context.add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
title = Gtk.Label(label="Octo Live Test")
title.get_style_context().add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
window.add(title)
window.show_all()


def change():
    if context.has_class("blue"):
        context.remove_class("blue")
    else:
        context.add_class("blue")
    return True


# Mapping alone succeeds even when the compositor has stopped sending
# frame callbacks. Require repeated paints across two fixture changes.
paints = []


def painted(clock):
    if not window.get_mapped() or len(paints) >= 3:
        return
    blue = context.has_class("blue")
    if not paints or paints[-1] != blue:
        paints.append(blue)
    if len(paints) == 3:
        if Gdk.Display.get_default().__class__.__name__ != "GdkWaylandDisplay":
            print("wrong display", flush=True)
        elif window.get_size() != (800, 600):
            print("wrong size", flush=True)
        else:
            print("wayland", flush=True)


def deadline():
    if len(paints) < 3:
        print("stalled", flush=True)
        Gtk.main_quit()
    return False


def show_live(source, condition):
    if source.readline() == "live\n":
        title.set_text("LIVE · Stop Sharing now")
    return False


GLib.io_add_watch(sys.stdin, GLib.IO_IN, show_live)
window.get_frame_clock().connect("after-paint", painted)
GLib.timeout_add_seconds(5, deadline)
GLib.timeout_add(400, change)
Gtk.main()
