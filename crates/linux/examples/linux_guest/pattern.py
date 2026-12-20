"""One Wayland fixture, changing its own colored surface. No desktop input."""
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


def ready():
    if not window.get_mapped():
        return True
    assert Gdk.Display.get_default().__class__.__name__ == "GdkWaylandDisplay"
    if window.get_size() != (800, 600):
        raise RuntimeError(f"unexpected fixture size {window.get_size()}")
    print("wayland", flush=True)
    return False


GLib.timeout_add(50, ready)
GLib.timeout_add(400, change)
Gtk.main()
