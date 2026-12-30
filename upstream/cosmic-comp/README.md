# cosmic-comp upstream patches (not packaged)

These two small patches are prepared for upstream. `essential-de` does **not**
apply or package them. They were tested only with a temporary local build in
the Phase 2 test VM, then the stock Arch `cosmic-comp` binary was restored.

## 0001 theme live-apply fix

- File/line: `src/theme.rs:24` captures the startup theme; `src/theme.rs:38`
  compares that captured `theme.theme_type` with `new_theme.theme_type`.
- Effect: changing away from the startup blur settings applies live, but
  returning to the startup values is skipped by `set_theme()`.
- Smallest fix: compare `state.common.theme.theme_type` instead.
- Upstream commit: `49e6637e99055b5ef81f00f321bd2b518e863fe9`
  (2026-12-01, "shell: redraw server-side decorations on theme and focus changes").
- Before (stock 1.12.0, checker background): `clean0-start.png` blurred;
  `clean1-false.png` live opaque; `clean2-true.png` back to startup values shows
  transparent clients but sharp checker through the window (no compositor blur;
  408,682 pixels changed from clean1 to clean2). A temporary theme `name`
  override (`clean3-name.png`) forced blur again (367,473 pixels changed).
- After (temporary patched VM): `p-0-start.png` blurred; `p-1-false.png` live
  opaque; `p-2-true.png` back to startup values is blurred and **pixel-identical
  to p-0** (0 differing pixels).

## 0002 software renderer shader initialization

- File/line: `src/backend/kms/mod.rs:352` creates `GlowRenderer` in
  `software_renderer()` without calling `init_shaders()`.
- Effect in the VM (virtio-gpu/software rendering): minimizing a frosted window
  panics at `src/backend/render/wayland/blur_effect.rs:113` with
  `Custom Shaders not initialized`; upstream issue pop-os/cosmic-comp#3196.
- Smallest fix: initialize shaders in `software_renderer()`.
- Upstream commit: `aef7e8ba4867202633d7aff5654893a368cf7c0c`
  (2026-12-08, "fix(kms): Initialize shaders for software renderer").
- Before (stock 1.12.0, VM software renderer): all-on minimize crashed
  cosmic-comp 2/2 at `blur_effect.rs:113` (`Custom Shaders not initialized`),
  so the stock all-on 100-cycle test could not run.
- After (temporary patched VM, all-on): 100/100 minimize/restore cycles
  completed; PID 814 stayed alive; EGL warnings increased by exactly 100 (one
  per minimize, no panic). RSS 333.8 MB before -> 396.6 MB after cycles
  (+62.8 MB) -> 385.6 MB after closing the window (+51.8 MB vs start); HWM
  403.8 MB; 10-cycle samples ranged 380.9-398.8 MB with no monotonic climb.
  Evidence: `evidence/vm-phase2/memory-cycles-patched-all-on.json` and `.log`.
  For comparison, stock blur-off 100 cycles: 372.2 -> 380.8 MB plateau
  (369.8 MB after window close).

## Build note for the temporary VM test

The test build widened the host `libdisplay-info-sys` system dependency bound
from `< 0.4.0` to `< 0.5.0` because the host has libdisplay-info 0.4.0. That
build-only adjustment is not part of either upstream patch.
