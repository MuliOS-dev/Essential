# essential-de package

`essential-de` is the base package for Essential DE, MuliOS's fork of COSMIC.
It installs the MuliOS desktop defaults, icons, wallpapers, and enablement.

## Dependencies

The package depends on:

- `cosmic-session` and `cosmic-settings` for the Essential DE desktop.
- `cosmic-greeter` and `greetd` for login.
- `networkmanager`, `pipewire`, `pipewire-pulse` and `wireplumber` for network
  and audio.
- `bluez` and `bluez-utils` for Bluetooth.
- `power-profiles-daemon` for power profiles.
- `polkit` for privileged actions.

The package does not depend on `cosmic-wallpapers`. It installs the MuliOS 27
icon theme at `/usr/share/icons/MuliOS` and six MuliOS wallpapers (bloom,
canopy and leaf, day and night 4K PNGs) at `/usr/share/backgrounds/mulios`.

## Defaults

Verified from the stock `cosmic-settings 1:1.12.0-2` package files:

- `Dark`, `Light`, `Dark.Builder` and `Light.Builder` already ship
  `/usr/share/cosmic/<id>/v2/frosted = Medium`.
- They already ship `frosted_windows`, `frosted_panel`, `frosted_applets` and
  `frosted_system_interface` as `true`.
- They already ship `frosted_maximized_apps = false`.
- `CosmicPanel` already ships `["Panel","Dock"]`, top panel `Top` / `XS` and
  dock `Bottom`.

The package adds the missing tiling default file:

```
/usr/share/cosmic/com.system76.CosmicComp/v1/autotile = false
```

Users can still turn frost off in Settings. User settings override the system
defaults.

## Icons and wallpapers

The combined `cosmic-settings 1:1.12.0-7` package sets the system default
`icon_theme` in the Dark, Light, Dark.Builder and Light.Builder v2 configs to
`MuliOS`. Greeter, panel, shell and apps use the MuliOS 27 icon theme. The theme
inherits `Cosmic,hicolor` for remaining fallbacks.

All 964 pack SVGs parse and render. The theme also holds 64 relative symlinks
that map COSMIC and Pop icon names requested by COSMIC 1.12 apps to genuine
MuliOS SVGs:

- 22 COSMIC app and panel button icons (`com.system76.CosmicFiles`,
  `com.system76.CosmicSettings`, `com.system76.CosmicLauncher`,
  `com.system76.CosmicPanelAppButton` and others) that stock COSMIC ships only
  in hicolor.
- 3 Cosmic Screenshot action icons (`screenshot-screen-symbolic`,
  `screenshot-selection-symbolic`, `screenshot-window-symbolic`).
- 15 Settings appearance and accessibility illustrations from hicolor.
- 24 Pop fallback names still requested by COSMIC Files, Player, Viewer, Store,
  OSD, Settings and the desktop portal (`folder-public`, `view-grid-symbolic`,
  `media-playlist-repeat-song-symbolic`, `preferences-desktop-display` and
  others).

The battery applet names are already part of the pack. A drained charging
battery uses `cosmic-applet-battery-level-0-charging-symbolic`, which is the
same MuliOS artwork as `battery-empty-charging-symbolic` and
`scalable/status/battery-empty-charging.svg`.

The stock `cosmic-bg` package ships its COSMIC wallpapers in
`/usr/share/cosmic/com.system76.CosmicBackground*/v1/all`. `essential-de`
installs the same keys under `/usr/local/share/cosmic`, the first XDG data
directory, with these sources:

- Shared fallback and Dark: `/usr/share/backgrounds/mulios/leaf-night-3840x2160.png`.
- Light: `/usr/share/backgrounds/mulios/leaf-day-3840x2160.png`.

All six MuliOS wallpapers are selectable in Settings > Wallpaper. The system
default `current-folder` for Settings > Wallpaper is
`/usr/share/backgrounds/mulios`, so the stock COSMIC wallpapers do not appear
in the list. User settings override this default.

The stock `cosmic-theme-bundles` package stays installed for the system theme
cards. Its `Background` configs are overridden under `/usr/local/share/cosmic`
for all 16 dark and light bundles: dark bundles use
`/usr/share/backgrounds/mulios/leaf-night-3840x2160.png` and light bundles use
`/usr/share/backgrounds/mulios/leaf-day-3840x2160.png`. The theme cards and
bundle selection therefore show and set the MuliOS leaf wallpapers instead of
the stock COSMIC images. The wallpaper files from `cosmic-theme-bundles` stay
on disk, but the default Settings folder and every theme bundle use the MuliOS
wallpapers.

## Transparent panel and clock island

For each new user, `/etc/skel/.config/cosmic` keeps the top panel transparent
and puts the clock in a small rounded island at the top center:

- `CosmicPanel/v1/entries = ["Panel","Dock","Island"]`.
- `CosmicPanel.Panel/v1/opacity = 0.0`, `plugins_center = None` and
  `exclusive_zone = false`. The Workspaces, Applications and status applets
  stay in the panel; `plugins_wings` trims the default Tiling toggle only.
- `CosmicPanel.Island/v1` is a top panel for only `CosmicAppletTime` with
  `expand_to_edges = false`, `exclusive_zone = true`, `margin = 0` and
  `anchor_gap = true`. It uses the stock frosted panel background and rounded
  pill shape. The island sits flush with the top edge.
- `CosmicPanel.Dock/v1/plugins_center` trims the dock to the launcher, app list
  and minimize applets. Workspaces and Applications stay on the top panel.

The stock panel files in `/usr/share/cosmic` stay unchanged, so the package
does not conflict with `cosmic-panel`. Existing users keep their files. To use
the same look for an existing user without panel settings, copy
`/etc/skel/.config/cosmic` into the user's config or repeat it in Settings under
Desktop > Panel.

To restore the stock full-width bar for a user, remove only the skel files:

```
rm -rf ~/.config/cosmic/com.system76.CosmicPanel.Island
rm -f ~/.config/cosmic/com.system76.CosmicPanel/v1/entries \
  ~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/opacity \
  ~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_center \
  ~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_wings \
  ~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/exclusive_zone
```

After the next login, the stock `Panel` with the center clock and full opacity
is back.

## Service enablement

The MuliOS live overlay and installer enable the system services and audio
user units. `essential-de` does not ship service units, timers, helper
binaries or systemd symlinks. MuliOS ships the needed symlinks in
`/etc/systemd/system` and `/etc/systemd/user`, including the display manager,
NetworkManager, Bluetooth, power profiles, PipeWire and WirePlumber links.
`greetd.service` is not enabled. `cosmic-greeter.service` starts
`greetd --config /etc/greetd/cosmic-greeter.toml` and wants the greeter daemon.

## Build

Run as a normal user, from this directory:

```
makepkg --cleanbuild
```

The build must not run as root.
