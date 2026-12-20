"""Two private GTK windows with direct AT-SPI text children. No input API."""
import sys
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

windows = []
for name in ("Other", "Settings"):
    window = Gtk.Window(title="Octo Guest " + name)
    window.set_decorated(False)
    window.set_default_size(320, 150)
    value = Gtk.Label(label="off")
    value.get_accessible().set_name("Notifications")
    window.add(value)
    window.show_all()
    windows.append(window)


def command(source, condition):
    line = source.readline().strip()
    if line == "update":
        windows[1].get_child().set_text("on")
    elif line != "state":
        Gtk.main_quit()
        return False
    print(*(w.get_child().get_text() for w in windows), flush=True)
    return True


def ready():
    if not windows[1].is_active():
        return True
    print(Gdk.Display.get_default().__class__.__name__, flush=True)
    return False


GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, command)
GLib.timeout_add(50, ready)
Gtk.main()
