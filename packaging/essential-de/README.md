# essential-de package

`essential-de` installs the Essential DE defaults and enablement on stock COSMIC
1.12. It does not patch COSMIC and it does not ship a compositor, shell, fork or
scrolling layout.

## Dependencies

The package depends on:

- `cosmic-session` and `cosmic-settings` for the stock COSMIC desktop.
- `cosmic-greeter` and `greetd` for login.
- `networkmanager`, `pipewire`, `pipewire-pulse` and `wireplumber` for network
  and audio.
- `bluez` and `bluez-utils` for Bluetooth.
- `power-profiles-daemon` for power profiles.
- `polkit` for privileged actions, including the Profiles app.
- `cosmic-wallpapers` for stock wallpapers.

The package also installs the Essential wallpaper at
`/usr/share/backgrounds/essential/essential-frost.jpg`.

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

Users can still turn frost off in COSMIC Settings. User settings override the
system defaults.

## Service enablement

The package installs these symlinks:

- `/etc/systemd/system/display-manager.service` ->
  `/usr/lib/systemd/system/cosmic-greeter.service`
- `multi-user.target.wants`: `NetworkManager.service`, `bluetooth.service`,
  `power-profiles-daemon.service`
- `default.target.wants`: `pipewire.service`, `pipewire-pulse.service`

The `wireplumber` and `pipewire-pulse` packages enable
`pipewire.service.wants/wireplumber.service` and
`sockets.target.wants/pipewire-pulse.socket` globally in their own post_install
scripts. `essential-de` does not own those links, to avoid file conflicts.
`essential-de-check` verifies all four audio links exist.

`greetd.service` is not enabled. `cosmic-greeter.service` starts
`greetd --config /etc/greetd/cosmic-greeter.toml` and wants the greeter daemon.

## Requirement check

`essential-de-check` tests the required commands, frost defaults, tiling
default, panel defaults, service links and graphical target. It exits 1 on the
first failed run and lists every failure. The package `post_install` script
runs it and prints a loud error if anything is missing.

## Build

Run as a normal user, from this directory:

```
makepkg --cleanbuild
```

The build must not run as root.
