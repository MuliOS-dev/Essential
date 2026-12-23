# Essential Desktop Handover

## User's current direction

Continue the Essential desktop work from the current workspace. The user explicitly said the Essential demo is the correct one and authorized deletion of the separate wrong demo. Their immediate product requirements are:

- Remove decorative placeholder icons and effects that do not represent real functionality.
- Provide a dock that can be dragged freely and snaps to screen edges.
- Show real application launchers on the desktop; open a desktop launcher with a double-click.
- Give the dock its own Start menu.
- Keep Settings and Vitrine; neither should be replaced or deleted.

The requested visual reference is `bea4dev/liquid-glass-config-shojiwm`. Its effect behavior has been studied and independently implemented in the Essential compositor. Do not launch the separate Shoji demo again as if it were the Essential implementation.

## Workspace and source boundary

- Workspace: `/root/essential` (WSL Arch Linux; Windows path `\\wsl.localhost\archlinux\root\essential`).
- Do not inspect `old/`. The user previously authorized the Settings base under `old/`, and that base has already been copied into the active workspace. No other access to `old/` is authorized by the current task.
- Do not install system packages, build an ISO or kernel, push commits, publish releases, or alter Vitrine.
- The workspace has no Git metadata at its root, so `git status` is unavailable.

## Architecture and implementation already present

- Smithay nested Winit compositor with a compositor-owned GLES scene and material engine.
- `essential-glass-v1` client/server protocol for a named material and rounded corner radius.
- The `window-chrome`, `floating-menu`, `glass-popup` and `dock` material profiles use live backdrop sampling, multi-pass blur, SDF edge geometry, radial distortion, chromatic shift and tint.
- Appearance settings are shared through `essential-appearance`. Settings saves atomically to the shared TOML file; the compositor watches and applies changes.
- Settings now has global material controls and per-profile preset overrides for window, menu, popup and dock. The first protocol version does not report negotiated effect/performance capabilities; Settings was changed to say so.
- The Settings base was copied to `apps/settings/`; Vitrine was not modified.

## Wrong demo removal

The separate `tryn2/` Shoji/Niri showcase and its probe files were deleted after the user said to remove the wrong demo. The Essential shell harness now has a minimal Niri host config at `config/niri/nested.kdl`.

## Current files changed for shell work

- `shell/essential-shell/` is the moved and rewritten former glass proof client. Its new client code creates a transparent desktop layer, a glass dock, and a glass Start menu. It reads installed `.desktop` launchers, uses PNG icons when available, opens dock/menu launchers on click, and tracks desktop double-clicks.
- `compositor/src/main.rs` now renders desktop layer content below app surfaces, accepts the dock and Start-menu layer roles, removes the sample trim/primitive overlays, and has an in-memory dock drag position with edge snapping.
- `Cargo.toml` now includes `shell/essential-shell` instead of `clients/glass-proof`.
- `config/niri/nested.kdl` is a minimal host config.

## Build state

The last complete workspace check passed before the shell refactor. The first check after the refactor failed on layer enum paths, Wayland button `WEnum` values, Smithay layer state fields, and iterator usage. Fixes for those errors have been applied. Formatting was running at handover time; **rerun `cargo fmt --all` and `cargo check --workspace` before claiming the current shell build passes**. No tests have been added or run.

Known code areas to resolve if the build reports further errors:

- `shell/essential-shell/src/main.rs`: surface dispatch, popup toggle lifecycle, launcher parsing and pointer click handling.
- `compositor/src/main.rs`: `DragState::MoveDock`, `layer_rect`, `surface_focus`, layer rendering order and snap placement.

## Runtime launch sequence

The intended nesting is: WSLg `wayland-0` -> Niri host -> Essential Smithay compositor -> Essential shell.

1. Start Niri with `config/niri/nested.kdl` and `WAYLAND_DISPLAY=wayland-0`.
2. Start `target/debug/essential-compositor` with `WAYLAND_DISPLAY=wayland-1` and a unique `ESSENTIAL_WAYLAND_DISPLAY` name (for example `wayland-essential-ours`).
3. Start `target/debug/essential-shell` with `WAYLAND_DISPLAY` set to that custom compositor socket.

The wrong `tryn2` client was closed. Previously, Niri IPC confirmed a focused `Smithay` window and the Essential proof client logged applied `window-chrome`, `dock`, `floating-menu` and `glass-popup` materials. The computer-use screenshot bridge repeatedly showed an unrelated Roblox surface, so it did not provide trustworthy pixel verification. Re-check the actual Niri window after relaunch.

## Remaining work and acceptance checks

1. Format and compile the current workspace; fix all compile errors.
2. Run the Essential shell under the nested Niri host and confirm the compositor creates the desktop layer, dock and Start menu without deadlocking configure events.
3. Verify dock drag at multiple locations; it must remain free-floating away from edges and snap to all four edges.
4. Verify desktop app items open only after a double-click; dock and Start-menu entries open on a single click.
5. Verify the Start menu opens from the dock and launches real `.desktop` entries. Add outside-click dismissal and position the menu relative to the dock if needed.
6. Add persistent dock position/configuration and output-size handling; current positions assume 1280x800 and dock movement is in-memory only.
7. Confirm actual icons come from installed app entries. Current renderer supports PNG icon files; SVG theme icons are not rendered yet. Do not replace missing icons with decorative colored shapes.
8. Re-check Settings-to-compositor material changes and keep Phase 1 performance/protocol gates documented as open.
9. Update `docs/PROJECT_STRUCTURE.md`, `docs/IMPLEMENTATION_ROADMAP.md` and related current-state docs from `glass-proof` to `essential-shell`.

Do not call the shell feature complete until the visual and interaction checks above have been observed in the Essential nested compositor.
