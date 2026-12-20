# Third-party notices

- **Vercel Labs `agent-desktop` (Apache-2.0):** `normalize_axis` in [Octo's Windows helper](crates/windows/src/lib.rs) is adapted from [the pinned upstream source](https://github.com/vercel-labs/agent-desktop/blob/5cea3a7d4a06193191602e34b11f61e2d70ddbd6/crates/windows/src/input/mouse/mouse_coord.rs). Changes: integer physical-pixel input, bounded output, and Octo-owned validation and test cases. The exact upstream [license text](licenses/agent-desktop-APACHE-2.0.txt) is included. Tests cover primary edges, negative origins, monitor gaps, missing outputs and single-pixel axes. No upstream input injection or Win32 code was imported.

- **Amyuni Technologies Inc., USB Mobile Monitor Virtual Display v2 (2014–2021).**
  Only the optional hosted Windows test downloads the [original archive](https://www.amyuni.com/downloads/usbmmidd_v2.zip)
  (SHA-256 `629b51e9944762bae73948171c65d09a79595cf4c771a82ebc003fbba5b24f51`).
  Reviewed `usbmmidd_v2/License.txt` and the vendor instructions. The guest uses
  `deviceinstaller64.exe`, the Microsoft-signed `usbmmidd.cat`, `usbmmIdd.inf`
  and the x64 display driver to provide a second output for the DPI test.
  The archive remains unchanged with its original license. No files from
  the package are redistributed in this repository or linked into Octo.
