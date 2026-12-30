# cosmic-settings package

This package replaces stock `cosmic-settings` with the same COSMIC 1.12
Settings app patched to include the Essential settings, renamed to **Settings**.

## Repo changes

`essential-settings.patch` applies to upstream COSMIC settings commit
`455d8b67e0069d61c48334923652e7b87f4aa2dc` and adds:

- Window title and desktop entry name `Settings`.
- `System Update` (sidebar): reads `mupdate status --json --online` for MUpdate
  version, channel, eligibility checks, package and boot preflight, backup and
  recovery state, transaction history and EoS Policy status. It displays
  blocked, unknown, intervention and safe states from the backend and runs
  `pkexec /usr/local/bin/mupdate update -y` with live output. The update button
  stays disabled unless the backend established `safe` with all required checks
  passing, or `up_to_date` for rolling updates.
- `MuliOS Profiles` (sidebar): always discoverable. Profile selection, status,
  preview, diff, dry run and privileged apply use `mulios-profile` through
  `pkexec`. If the backend is missing, the page explains the problem and shows
  a Retry button that reruns discovery. It does not hide the page at startup.
- `System Information` (sidebar): read-only hardware, kernel, session, service
  and component details.
- `MuliOS Information` (bottom of sidebar): MuliOS version, Git branch,
  release information and contributors. Backend errors distinguish a missing
  MUpdate executable, missing helper, failed command, invalid response and an
  unavailable service. Error details are sanitized and shortened.
- All existing COSMIC pages stay in place. `Network & wireless` keeps its
  Wi-Fi and Wired entries visible with an unavailable status when no matching
  adapter exists, so both pages stay reachable.
- The default icon theme in the Dark and Light theme and builder configs is
  `MuliOS`. The `essential-de` package installs that icon theme.

The binary name (`cosmic-settings`) and app ID
(`com.system76.CosmicSettings`) stay the same so the COSMIC session and
desktop files keep working.

## Build

Run as a normal user, from this directory:

```
makepkg --cleanbuild
```

or from the repository root:

```
./scripts/build-packages.sh cosmic-settings
```

The package keeps Arch's COSMIC 1.12 build flags (`mold`, release build) and
installs the same files as the stock package.
