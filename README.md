# Essential DE for MuliOS

Essential DE is a small package set for stock COSMIC 1.12 on Arch Linux. It
does not patch COSMIC and it does not ship a compositor, second shell, fork or
scrolling layout.

## Contents

- `packaging/essential-de`: Arch package for dependencies, frost and tiling
  defaults, service enablement, requirement checks and wallpaper.
- `packaging/mulios-profiles`: Arch package for the MuliOS Profiles app.
- `apps/mulios-profiles`: libcosmic app source and tests. The app calls the
  real `mulios-profile` command found in the allowed source at
  `MuliOS-Arch/packaging/linux-mulios-profiles/mulios-profile.py`.
- `assets/wallpapers/essential-frost.jpg`: Essential wallpaper asset.
- `scripts/build-packages.sh`: builds a package as a normal user in a fresh
  working directory.
- `scripts/vm-test.sh`: downloads a fresh Arch cloud image, boots it with QEMU
  and KVM, creates normal user `builder`, builds `essential-de` as that user,
  installs it, checks requirements, boots to `cosmic-greeter`, saves a
  screenshot, then auto-logs in a new user `testuser` to check the desktop
  defaults.
- `scripts/vm`: cloud-init user-data, meta-data and the QMP screenshot helper.

## Look and defaults

- Stock COSMIC 1.12 with frosted blur, light translucency, rounded corners and
  calm animation.
- Frost is on for windows, panel, applets and system interface for new users.
- `frosted_maximized_apps` is false.
- Floating windows with autotile off.
- Thin top panel and bottom dock.
- `cosmic-greeter` login, NetworkManager, PipeWire and WirePlumber, Bluetooth
  and power-profiles-daemon.
- COSMIC Settings and Vitrine stay. Essential DE does not duplicate desktop
  options in a second settings app.

The stock `cosmic-settings 1:1.12.0-2` package already ships the required frost
and panel defaults under `/usr/share/cosmic`. `essential-de` adds the missing
`autotile = false` default and `essential-de-check` fails loudly if any required
default, command or service link is missing or different.

## Build

Run as a normal user, never as root:

```
./scripts/build-packages.sh essential-de
./scripts/build-packages.sh mulios-profiles
```

The Profiles app pins libcosmic to commit
`be7937d5c2495d002311709d0e68c3f8f845265a` from the COSMIC 1.12.0
`epoch-1.12.0` tag.

## Tests

Backend tests use fixtures captured from the real `mulios-profile.py` script:

```
cd apps/mulios-profiles
cargo test --locked
```

VM test, run from a user that can read this repository and use `/dev/kvm`:

```
./scripts/vm-test.sh
```

The script saves logs and screenshots in `evidence/vm-test/`. Package builds run
inside the fresh VM as normal user `builder`. The script uses QMP quit or
SIGTERM to stop QEMU; it never uses SIGKILL. It does not run `pacman -Syu` on
this machine or in the VM, and it does not install anything on the host.
