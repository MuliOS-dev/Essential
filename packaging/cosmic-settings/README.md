# cosmic-settings package

This package replaces stock `cosmic-settings` with the same COSMIC 1.12
Settings app patched to include the Essential settings, renamed to **Settings**.

## Repo changes

`essential-settings.patch` applies to upstream COSMIC settings commit
`455d8b67e0069d61c48334923652e7b87f4aa2dc` and adds:

- Window title and desktop entry name `Settings`.
- `System Update` (sidebar): reads `mupdate status --json` for MUpdate version,
  last pulled commit, branch and EoS Policy status. Runs
  `pkexec /usr/local/bin/mupdate update -y` with live output.
- `MuliOS Profiles` (sidebar): profile selection, status, preview, diff, dry run
  and privileged apply through `pkexec mulios-profile`. The page is shown only
  when `mulios-profile` is on `PATH`.
- `System Information` (sidebar): read-only hardware, kernel, session, service
  and component details.
- `MuliOS Information` (bottom of sidebar): MuliOS version, Git branch,
  release information and contributors.
- All existing COSMIC pages stay in place.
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
