#!/usr/bin/env python3
"""Build essential-release.json and SHA256SUMS for an Essential release."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
MULIOS_RE = re.compile(r"^[0-9]{2}\.[0-9]{2}\.[0-9]{2}-(stable|beta|dev)(\.[0-9]+)?$")
MUPDATE_RE = re.compile(r"^a[0-9]+\.[0-9]+\.[0-9]+$")
PACKAGE_SUFFIX = ".pkg.tar.zst"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def package_name(filename: str) -> str:
    if not filename.endswith(PACKAGE_SUFFIX):
        raise ValueError(f"not an Arch package: {filename}")
    stem = filename[: -len(PACKAGE_SUFFIX)]
    parts = stem.rsplit("-", 3)
    if len(parts) != 4 or not parts[0] or not parts[1] or not parts[2] or not parts[3]:
        raise ValueError(f"cannot parse package name from {filename}")
    return parts[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--min-mulios", required=True)
    parser.add_argument("--min-mupdate", required=True)
    parser.add_argument("--packages-dir", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--sums", type=Path)
    parser.add_argument("--channel", default="stable")
    args = parser.parse_args()

    if not VERSION_RE.fullmatch(args.version):
        parser.error(f"invalid Essential version: {args.version}")
    if not MULIOS_RE.fullmatch(args.min_mulios):
        parser.error(f"invalid MuliOS version: {args.min_mulios}")
    if not MUPDATE_RE.fullmatch(args.min_mupdate):
        parser.error(f"invalid MUpdate version: {args.min_mupdate}")
    if args.channel not in {"stable", "beta", "dev"}:
        parser.error(f"invalid channel: {args.channel}")

    packages_dir = args.packages_dir
    files = sorted(packages_dir.glob(f"*{PACKAGE_SUFFIX}"))
    if not files:
        parser.error(f"no Arch packages found in {packages_dir}")

    packages = []
    seen = set()
    for path in files:
        name = package_name(path.name)
        if name in seen:
            parser.error(f"duplicate package name: {name}")
        seen.add(name)
        entry = {
            "name": name,
            "filename": path.name,
            "sha256": sha256(path),
        }
        if path.with_name(path.name + ".sig").is_file():
            entry["signature"] = path.name + ".sig"
        packages.append(entry)

    required = {"essential-desktop", "essential-de", "cosmic-settings", "mulios-profiles"}
    missing = sorted(required - seen)
    if missing:
        parser.error(f"missing required packages: {', '.join(missing)}")

    manifest = {
        "schema_version": 1,
        "component": "essential-desktop",
        "version": args.version,
        "channel": args.channel,
        "min_mulios_version": args.min_mulios,
        "min_mupdate_version": args.min_mupdate,
        "packages": packages,
    }
    args.output.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

    sums_path = args.sums or args.output.with_name("SHA256SUMS")
    lines = [f"{entry['sha256']}  {entry['filename']}" for entry in packages]
    lines.append(f"{sha256(args.output)}  {args.output.name}")
    sums_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"Wrote {args.output} with {len(packages)} packages and {sums_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
