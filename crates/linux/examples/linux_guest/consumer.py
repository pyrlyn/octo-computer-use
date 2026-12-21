"""The portal socket arrives as stdin. Emit only aggregate frame evidence."""
import os
import sys
import time
import gi

gi.require_version("Gst", "1.0")
gi.require_version("GstApp", "1.0")
from gi.repository import Gst, GstApp

Gst.init(None)
fd = os.dup(0)
node = int(sys.argv[1])
manual = sys.argv[2:] == ["--stream-revoke"]
# Mutter 46 sizes a window stream to its logical monitor. Only the
# GNOME stop profile has an enlarged monitor. Sample inside the fixture.
large = manual and os.environ.get("XDG_CURRENT_DESKTOP") == "GNOME"
expected = (1280, 800) if large else (800, 600)
pipeline = Gst.parse_launch(
    f"pipewiresrc name=remote fd={fd} path={node} ! videoconvert ! video/x-raw,format=RGB "
    "! appsink name=sink max-buffers=1 drop=true sync=false wait-on-eos=false"
)
sink = pipeline.get_by_name("sink")
bus = pipeline.get_bus()
end = time.monotonic() + 15
frames = 0
transitions = 0
last = None


def wait_for_stop():
    # After checking the pattern, only observe sink statistics and the bus.
    # Never pull or inspect another sample, including on delayed disconnect.
    baseline = previous = sink.get_stats()["rendered"]
    recent = time.monotonic()
    deadline = recent + (180 if manual else 5)
    if not manual:
        print("verified", frames, transitions, flush=True)
    while time.monotonic() < deadline:
        msg = bus.timed_pop_filtered(Gst.SECOND // 10, Gst.MessageType.ERROR | Gst.MessageType.EOS)
        if manual:
            now = time.monotonic()
            if now - recent > 2:
                raise RuntimeError("stream stalled before stop")
            count = sink.get_stats()["rendered"]
            if count > previous:
                if previous == baseline and not msg:
                    print("verified", frames, transitions, flush=True)
                recent, previous = now, count
        if not msg:
            continue
        if msg.type == Gst.MessageType.ERROR:
            error = msg.parse_error()[0]
            if (msg.src != pipeline.get_by_name("remote")
                    or error.domain != "gst-resource-error-quark"):
                raise RuntimeError("unrelated pipeline failure")
        if manual:
            print("PipeWire shutdown, additional buffers", previous - baseline, file=sys.stderr)
        return
    raise RuntimeError("PipeWire did not end before deadline")


try:
    pipeline.set_state(Gst.State.PLAYING)
    while time.monotonic() < end:
        sample = sink.try_pull_sample(Gst.SECOND // 4)
        error = bus.pop_filtered(Gst.MessageType.ERROR | Gst.MessageType.EOS)
        if error:
            if error.type == Gst.MessageType.ERROR:
                print(error.parse_error()[0].message, file=sys.stderr)
            raise RuntimeError("stream ended before verification")
        if not sample:
            continue
        caps = sample.get_caps().get_structure(0)
        width, height = caps["width"], caps["height"]
        if (width, height) != expected:
            raise RuntimeError(f"unexpected stream size {width}x{height}")
        # Two separated interior patches of the undecorated test window.
        buffer = sample.get_buffer()
        corners = []
        for x, y in ((120, 100), (680, 500)):
            r, g, b = buffer.extract_dup(3 * (width * y + x), 3)
            corners.append("R" if r > 180 and b < 90 else "B" if b > 180 and r < 90 else None)
        if not corners[0] or corners[0] != corners[1]:
            continue
        frames += 1
        if last and last != corners[0]:
            transitions += 1
        last = corners[0]
        if transitions == 3:
            wait_for_stop()
            break
    else:
        raise RuntimeError("no matching frame sequence before deadline")
finally:
    if pipeline.set_state(Gst.State.NULL) == Gst.StateChangeReturn.FAILURE:
        raise RuntimeError("failed to stop consumer")
print("ended", flush=True)
