# Third-party notices

- **Vercel Labs `agent-desktop` (Apache-2.0):** `normalize_axis` in [Octo's Windows helper](crates/windows/src/lib.rs) is adapted from [the pinned upstream source](https://github.com/vercel-labs/agent-desktop/blob/5cea3a7d4a06193191602e34b11f61e2d70ddbd6/crates/windows/src/input/mouse/mouse_coord.rs). Changes: integer physical-pixel input, bounded output, and Octo-owned validation and test cases. The exact upstream [license text](licenses/agent-desktop-APACHE-2.0.txt) is included. No upstream input injection or Win32 code was imported.
