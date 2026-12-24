# Fixtures

These files are raw output from the real allowed source
`MuliOS-Arch/packaging/linux-mulios-profiles/mulios-profile.py` (with the schema
`profile-schema.json` next to it). They were captured on 2026-12-24 with:

```
MULIOS_PROFILE_DIR=/tmp/mp-fixtures \
MULIOS_PROFILE_SCHEMA=.../profile-schema.json \
MULIOS_PROFILE_SYSCTL_DIR=/tmp/mp-fixtures/sysctl-none \
python3 .../mulios-profile.py <command>
```

Commands:

- `list.txt`: `list`
- `status.json`: `status --json`
- `preview_gaming.json`: `preview gaming --json`
- `diff_gaming.json`: `diff gaming --json`

The fixtures are test data only. The app never reads them at runtime.
