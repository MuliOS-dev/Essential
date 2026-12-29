# Essential DE for MuliOS

Essential DE is MuliOS's fork of COSMIC for Arch Linux. It is the desktop
environment shipped in MuliOS: the compositor, session, panel, launcher, dock,
apps, applets, Settings, icons, wallpapers, and MuliOS defaults. The Settings
app is packaged as `cosmic-settings` and renamed to **Settings** with the
Essential pages added.

## Contents

- `packaging/cosmic-settings`: Arch package that replaces stock
  `cosmic-settings` with the combined **Settings** app: all COSMIC pages plus
  System Update, MuliOS Profiles, System Information and MuliOS Information.
- `packaging/mupdate`: MUpdate script installed at `/usr/local/bin/mupdate`,
  the backend for the System Update page.
- `packaging/essential-de`: Arch package for dependencies, frost and tiling
  defaults, service enablement, requirement checks and wallpaper.
- `packaging/mulios-profiles`: Arch package for the standalone MuliOS Profiles
  app. The Profiles page is also built into Settings.
- `packaging/essential-desktop`: metapackage that depends on `essential-de`,
  `cosmic-settings` and `mulios-profiles`.
- `scripts/generate-release-manifest.py` and
  `.github/workflows/release-packages.yml`: build and publish Essential Desktop
  Arch packages with `essential-release.json`, checksums and optional
  signatures on GitHub Releases.
- `apps/mulios-profiles`: libcosmic app source and tests. The app calls the
  real `mulios-profile` command found in the allowed source at
  `MuliOS-Arch/packaging/linux-mulios-profiles/mulios-profile.py`.
- `assets/icons/MuliOS`: MuliOS 27 icon theme with 967 regular files (964
  SVG icons plus metadata and licenses) and 64 relative alias symlinks that map
  COSMIC and Pop icon names used by COSMIC 1.12 apps to MuliOS SVGs. It falls
  back to Cosmic and hicolor for remaining names.
- `assets/wallpapers/mulios`: six MuliOS 27 wallpapers, day and night 4K PNG
  pairs for bloom, canopy and leaf.
- `assets/wallpapers/essential-frost.jpg`: Essential wallpaper asset.
- `scripts/build-packages.sh`: builds a package as a normal user in a fresh
  working directory.
- `scripts/vm-test.sh`: downloads a fresh Arch cloud image, boots it with QEMU
  and KVM, creates normal user `builder`, builds `cosmic-settings` and
  `essential-de` as that user, installs both, checks requirements, boots to
  `cosmic-greeter`, saves a screenshot, then auto-logs in a new user `testuser`
  to check the desktop defaults.
- `scripts/vm`: cloud-init user-data, meta-data and the QMP screenshot helper.

## Look and defaults

- Essential DE (MuliOS's COSMIC fork) with frosted blur, light translucency,
  rounded corners and calm animation.
- Frost is on for windows, panel, applets and system interface for new users.
- `frosted_maximized_apps` is false.
- Floating windows with autotile off.
- Thin top panel and bottom dock.
- MuliOS 27 icons replace the stock Cosmic icons. The theme maps COSMIC app
  and panel icons, Screenshot actions, appearance illustrations and Pop-only
  UI names to MuliOS SVGs, so no COSMIC icon falls back to stock artwork. The
  light mode wallpaper is
  `leaf-day-3840x2160.png` and the dark mode wallpaper is
  `leaf-night-3840x2160.png`; all six MuliOS wallpapers are installed in
  `/usr/share/backgrounds/mulios`.
- `cosmic-wallpapers` is not installed. `essential-de` overrides the stock
  cosmic-bg backgrounds and the 16 system theme bundle backgrounds through
  `/usr/local/share/cosmic`, and sets the Settings Wallpaper folder to
  `/usr/share/backgrounds/mulios` so only the six MuliOS wallpapers appear.
- `cosmic-greeter` login, NetworkManager, PipeWire and WirePlumber, Bluetooth
  and power-profiles-daemon.
- One **Settings** app replaces COSMIC Settings. It keeps every COSMIC page
  and adds System Update, MuliOS Profiles, System Information and MuliOS
  Information pages. Vitrine stays.
- The binary name `cosmic-settings` and app ID `com.system76.CosmicSettings`
  stay the same for session compatibility.

The combined `cosmic-settings 1:1.12.0-6` package ships the stock frost and
panel defaults under `/usr/share/cosmic` with the MuliOS default icon theme.
`essential-de` adds the missing `autotile = false` default, the MuliOS icons,
the wallpapers, the dark/light background defaults, the MuliOS Settings
wallpaper folder and the MuliOS theme bundle background overrides. The MuliOS
profile and installer own the service enablement links, and `scripts/test.sh`
verifies the package contents and defaults.

## Build

Run as a normal user, never as root:

```
./scripts/build-packages.sh cosmic-settings
./scripts/build-packages.sh essential-de
./scripts/build-packages.sh essential-desktop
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
