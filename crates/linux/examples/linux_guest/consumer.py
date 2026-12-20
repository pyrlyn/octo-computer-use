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
pipeline = Gst.parse_launch(
    f"pipewiresrc name=remote fd={fd} path={node} ! videoconvert ! video/x-raw,format=RGB "
    "! appsink name=sink max-buffers=1 drop=true sync=false"
)
sink = pipeline.get_by_name("sink")
bus = pipeline.get_bus()
end = time.monotonic() + 15
frames = 0
transitions = 0
last = None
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
        if (width, height) != (800, 600):
            raise RuntimeError(f"unexpected window size {width}x{height}")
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
            print("verified", frames, transitions, flush=True)
            # Keep the consumer alive until the test host closes the portal.
            msg = bus.timed_pop_filtered(5 * Gst.SECOND, Gst.MessageType.ERROR | Gst.MessageType.EOS)
            if not msg:
                raise RuntimeError("PipeWire did not end on portal close")
            if msg.type == Gst.MessageType.ERROR:
                error = msg.parse_error()[0]
                if (msg.src != pipeline.get_by_name("remote")
                        or error.domain != "gst-resource-error-quark"):
                    raise RuntimeError("unrelated pipeline failure")
            break
    else:
        raise RuntimeError("no matching frame sequence before deadline")
finally:
    if pipeline.set_state(Gst.State.NULL) == Gst.StateChangeReturn.FAILURE:
        raise RuntimeError("failed to stop consumer")
print("ended", flush=True)
