# mzm-shell Liquid Glass integration

Date: 2026-12-23

## Foundation

- Upstream: https://github.com/almezali/mzm-shell
- Upstream commit: `4f4730614b8331d5ce0664aa377afbb89470eee3`
- License: MIT, `Copyright (c) 2026 almezali` (kept unchanged in `old2/mzm-shell/LICENSE`).
- The project copy is in `old2/mzm-shell/`. The Rust backend logic was not
  rewritten. Only `[workspace]` was added to `backend/Cargo.toml` so it builds
  independently inside the `old2/Cargo.toml` workspace.
- Compositor: Niri 26.04 (`/usr/local/bin/niri -c old2/config/niri/nested.kdl`).

## Integration

- `old2/config/niri/nested.kdl` starts the shell with
  `spawn-sh-at-startup "$HOME/.local/bin/mzm-shell"`, adds the mzm-shell IPC
  binds from upstream `config/niri-binds.kdl`, and adds:
  - global `blur { passes 3; offset 4; noise 0.012; saturation 1.15 }`
  - a `layer-rule` for `^mzm-shell:(bar|flyout|osd|toasts)$` with
    `background-effect { blur true; xray false }`
  - a `window-rule` with 16 px rounded, clipped windows.
- Quickshell asks Niri for backdrop blur per surface with
  `BackgroundEffect.blurRegion: Region { item: ...; radius: ... }`
  (`ext-background-effect-v1`).
- Desktop entries are provided in `old2/config/applications/` and installed
  to `/usr/local/share/applications/`:
  - `essential-settings.desktop` ("System Settings" -> existing
    `/usr/local/bin/essential-settings`, with `ESSENTIAL_ALLOW_ROOT=1` for the
    root test session)
  - `vitrine.desktop` (existing `/usr/bin/vitrine`)
  - `systemsettings.desktop` and `kdesystemsettings.desktop` overrides with
    `Hidden=true` / `NoDisplay=true` so KDE's settings entry does not appear
    next to the project Settings app.
- `old2/config/mzm-shell/settings.json` is a seed file for the shell:
  Apple accent name `sky`, dark mode, 55 % bar opacity, dashboard on, and dock
  pins for System Settings, Vitrine and Foot.
- The adapted shell and backend were installed for the root session in
  `/root/.config/quickshell/mzm-shell/` and `/root/.local/bin/`; the seed was
  installed to `/root/.config/mzm-shell/settings.json`.

To reinstall from the repo:

```sh
cd old2/mzm-shell
./install.sh
mkdir -p ~/.config/mzm-shell
cp -n ../config/mzm-shell/settings.json ~/.config/mzm-shell/settings.json
sudo install -m644 ../config/applications/*.desktop /usr/local/share/applications/
```

## Existing mzm-shell components reused

No shell, dock, panel or daemon was replaced:

- Floating dock and bar (`Taskbar.qml`, `VerticalBar.qml`, `DockItem.qml`,
  `Dock.qml`, `AppIcon.qml`)
- Launcher / start menu (`StartMenu.qml`, desktop entries, calculator, shell
  commands, web search, pinned/recents, power actions)
- Quick settings (`QuickSettings.qml`, `QuickTile.qml`), Wi-Fi panel,
  clipboard panel
- Notification server, toast popups and notification center
  (`Notifs.qml`, `Toasts.qml`, `NotificationCenter.qml`, `NotifCard.qml`)
- Dashboard and widgets on the wallpaper layer (`Wallpaper.qml`, rings,
  sparkline, clock)
- Wallpaper manager and settings pages (`Wallpapers.qml`, settings pages)
- OSD (`OSD.qml`)
- Built-in settings panel (`SettingsPanel.qml`)
- Rust backend (`mzm-shell-backend` telemetry, Niri control, audio, brightness,
  network, wallpapers, IPC, notifications)
- Theme/settings services and remaining common QML components.

## Liquid Glass appearance

Visual changes are concentrated in the existing token file and one reusable
overlay component:

- `Theme.qml`: Apple system accent palette (sky `#0A84FF`, violet `#BF5AF2`,
  rose `#FF375F`, emerald `#30D158`, amber `#FFD60A`, coral `#FF9F0A`), white
  on-accent text, larger continuous corner radii (26 / 16 / 10), translucent
  cool-tinted glass fills, softer borders/dividers and glass rim/specular
  tokens.
- `LiquidGlass.qml` + `liquid-glass.frag` / `liquid-glass.frag.qsb`:
  a reusable overlay drawn inside existing surfaces without replacing their
  layout or behaviour. It renders:
  - rounded-rectangle signed-distance-field shape (no content layout change)
  - a thin Fresnel-like edge rim with an inner bevel glow
  - a soft top-left specular arc
  - additive warm/cool chromatic dispersion fringes along the lens edge
  - a gentle upper sheen
- Applied to:
  - bar (`Taskbar`, `VerticalBar`)
  - every flyout card through `Flyout.qml` (launcher, quick settings, notification
    center, Wi-Fi, clipboard, shell settings)
  - notification cards and toast stack
  - quick tiles
  - OSD pill
  - dashboard glass card and wallpaper context menu
- Niri backdrop blur is wired to the bar, flyout cards, OSD pill and toast
  stack; the bar/flyout OSD/toast regions use rounded `Region` radii matching
  their glass shapes.
- The start button on both bar orientations now uses an Apple
  Launchpad-inspired 3x3 dot glyph instead of the old four-square grid.
- `Settings.qml`: accents updated to the Apple palette (keys unchanged for
  existing `settings.json` files), default bar opacity `0.55`, default dock
  pins `essential-settings`, `vitrine`, `foot`.
- `mzm-shell` animations, reduce-motion handling, magnification, hover effects,
  dashboard animations and wallpaper cross-fades are preserved unchanged.

The shader pack is precompiled for Qt 6 with:

```sh
cd old2/mzm-shell/shell/common
/usr/lib/qt6/bin/qsb --qt6 -o liquid-glass.frag.qsb liquid-glass.frag
```

## ShojiWM reference reuse

Reference inspected: https://github.com/bea4dev/liquid-glass-config-shojiwm

- Its `liquid-glass.frag` cannot run directly in Niri: it relies on ShojiWM
  hooks (`backdropSource()`, `compileEffect`, `shaderStage`,
  `shader_main(uv, rect_size)`) and a `shader` texture namespace. The repo also
  has no LICENSE file, so no files or assets were copied.
- Only portable rendering ideas were adapted into our own GLSL shader:
  rounded-box SDF, edge lens profile, Fresnel-like bevel rim, specular arc and
  chromatic-dispersion offset sampling. Attribution is repeated in the shader
  header.
- True live backdrop refraction/distortion is not exposed by Niri 26.04;
  Niri's ext-background-effect blur supplies the background-aware blur, and
  the shader supplies the refractive rim/bevel/specular layer.

## Files changed or added

Changed:

- `old2/mzm-shell/backend/Cargo.toml`
- `old2/mzm-shell/shell/common/Theme.qml`
- `old2/mzm-shell/shell/common/Flyout.qml`
- `old2/mzm-shell/shell/common/NotifCard.qml`
- `old2/mzm-shell/shell/common/QuickTile.qml`
- `old2/mzm-shell/shell/modules/Taskbar.qml`
- `old2/mzm-shell/shell/modules/VerticalBar.qml`
- `old2/mzm-shell/shell/modules/OSD.qml`
- `old2/mzm-shell/shell/modules/Toasts.qml`
- `old2/mzm-shell/shell/modules/Wallpaper.qml`
- `old2/mzm-shell/shell/services/Settings.qml`
- `old2/config/niri/nested.kdl`

Added:

- `old2/mzm-shell/shell/common/LiquidGlass.qml`
- `old2/mzm-shell/shell/common/liquid-glass.frag`
- `old2/mzm-shell/shell/common/liquid-glass.frag.qsb`
- `old2/config/applications/essential-settings.desktop`
- `old2/config/applications/vitrine.desktop`
- `old2/config/applications/systemsettings.desktop`
- `old2/config/applications/kdesystemsettings.desktop`
- `old2/config/mzm-shell/settings.json`
- `old2/docs/MZM_SHELL_LIQUID_GLASS.md`
- `.gitignore` (repo root)

Upstream `README.md`, `LICENSE`, `install.sh`, backend sources and the rest of
the shell are unchanged.

## Validation performed

Environment: WSL2 root session, nested Niri `winit` output 1280x800, private
D-Bus, temp HOME with installed `mzm-shell` launcher, backend and adapted shell.

- Nested Niri startup: valid config (`niri validate`), one `mzm-shell:wallpaper`
  background layer, one `mzm-shell:bar` top layer; shell starts from the Niri
  startup spawn. No duplicate shell/backend/bar processes in the final process
  list (one Niri, one `qs -c mzm-shell`, one `mzm-shell-backend`, plus the two
  launched apps).
- Shell load: Quickshell reports `Configuration Loaded`; no QML or shader
  errors. Only an upstream Qt package-version warning and missing optional
  `wl-paste` warning are logged.
- Launcher: opened via IPC; search text rendered; launched `vitrine` via
  keyboard input; Vitrine window became focused.
- Settings and Vitrine preserved: launcher search for "System Settings" returns
  only our "System Settings" entry (description "Configure Essential desktop
  settings"), launches `essential-settings`; both apps run and render with
  Niri's rounded corners.
- Application launching and window focusing: launching a new app focuses it;
  `mzm-shell-backend focus-window` (the same call used by dock items) returned
  `{"ok":true}` and switched focus from Settings to Vitrine and back to
  Settings as reported by `niri msg --json windows`.
- Quick settings, shell settings panel, clipboard panel, notification toast,
  notification center and OSD pill opened; DND/notification IPC calls respond;
  OSD was triggered with a backend error message (`wpctl` unavailable in the
  test container) and rendered in the glass pill.
- Background blur and glass rendering: dark/light glass surfaces and toast
  render; over a white-background test terminal, the launcher right half shows
  a frosted blurred backdrop with text fully blurred while readability is
  preserved; over a dark window the same surface shows the dark blur. Blur is
  therefore active through Niri's ext-background-effect region.
- Theme and layout: dark and light mode checked; light pearl glass toast,
  launcher and bar checked; `barPosition: left` hot-reload checked (vertical
  bar).
- Screenshots inspected: base dashboard, dark/light launcher, launcher over
  Vitrine/bright terminal, quick settings, clipboard, settings panel,
  notifications/toasts, OSD, light base/toast/launcher, vertical bar, Vitrine
  and Essential Settings windows.

## Known limitations

- Niri 26.04 does not expose live backdrop sampling/refraction to layer-shell
  clients, so there is no true distorted refraction of window content behind
  glass; blur is compositor-side and the rim/bevel/specular/dispersion layer is
  drawn by the QML shader.
- Multi-monitor was not exercised because the nested `winit` backend exposes a
  single 1280x800 output; mzm-shell's per-screen `Variants` code is unchanged
  and still used.
- Audio (PipeWire/`wpctl`), `wl-clipboard` (`wl-paste`), `bluetoothctl`,
  `brightnessctl`, `gammastep`/`wlsunset` and `matugen` are not available in
  this test environment; the shell degrades gracefully and the clipboard
  watcher logs a missing-`wl-paste` warning. Volume/brightness sliders and
  hardware-key OSD therefore could not be validated against real devices; the
  OSD message path was validated instead.
- The wallpaper right-click context menu is part of the background layer, so
  it has the glass overlay but not a separate compositor blur region; it is
  not a correctness issue for the main panels.
- Quickshell 0.3.2 on the system warns that it was built against Qt 6.12.0
  while the system is Qt 6.12.1; this is an existing package warning.
