# mulios-profiles package

This package installs the MuliOS Profiles libcosmic app and its desktop entry.

## Backend interface

The app uses the real `mulios-profile` command found in the allowed source at
`MuliOS-Arch/packaging/linux-mulios-profiles/mulios-profile.py`. It uses these
commands only:

- `mulios-profile list`
- `mulios-profile status --json`
- `mulios-profile preview <profile> --json`
- `mulios-profile diff <profile> --json`
- `mulios-profile apply <profile> --dry-run`
- `pkexec mulios-profile apply <profile>`

If `mulios-profile` is not in `PATH`, the app shows a missing-command screen and
does not show fake profiles. If `pkexec` is missing, Apply shows an error.

The backend command is not packaged here. The `linux-mulios-profiles` package
provides it on MuliOS systems.

## Test

From `apps/mulios-profiles`:

```
cargo test --locked
```

Fixtures in `tests/fixtures` come from the real `mulios-profile.py` script. See
`tests/fixtures/README.md`.

## Build

Run as a normal user, from this directory:

```
makepkg --cleanbuild
```

The package pins libcosmic to commit
`be7937d5c2495d002311709d0e68c3f8f845265a`, the revision used by the COSMIC
1.12.0 `epoch-1.12.0` tag.
