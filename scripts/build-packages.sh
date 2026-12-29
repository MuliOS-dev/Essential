#!/usr/bin/env bash
# Build packages in a fresh working directory as a normal user.
set -euo pipefail

if [ "$(id -u)" -eq 0 ]; then
  echo "ERROR: run this script as a normal user, not root." >&2
  exit 1
fi

repo_root=$(cd "$(dirname "$0")/.." && pwd)
targets=("$@")
if [ "${#targets[@]}" -eq 0 ]; then
  targets=(essential-de)
fi

work_root=${ESSENTIAL_BUILD_DIR:-"$HOME/essential-build"}
out_root=${ESSENTIAL_OUT_DIR:-}
mkdir -p "$work_root"
work_dir=$(mktemp -d "$work_root/run.XXXXXX")
trap 'rm -rf "$work_dir"' EXIT

mkdir -p "$work_dir/repo"
tar -C "$repo_root" --exclude=./old --exclude=./.git --exclude=./evidence --exclude=./build -cf - README.md apps packaging assets \
  | tar -C "$work_dir/repo" -xf -

for target in "${targets[@]}"; do
  case "$target" in
    essential-de)
      package_dir="$work_dir/repo/packaging/essential-de"
      ;;
    cosmic-settings)
      package_dir="$work_dir/repo/packaging/cosmic-settings"
      ;;
    mulios-profiles)
      package_dir="$work_dir/repo/packaging/mulios-profiles"
      ;;
    essential-desktop)
      package_dir="$work_dir/repo/packaging/essential-desktop"
      ;;
    *)
      echo "ERROR: unknown package target: $target" >&2
      exit 1
      ;;
  esac
  echo "==> Building $target as $(id -un) in $package_dir"
  (cd "$package_dir" && makepkg --cleanbuild --noconfirm)
  if [ -n "$out_root" ]; then
    mkdir -p "$out_root"
    cp -v "$package_dir"/*.pkg.tar.zst "$out_root/"
    for sig in "$package_dir"/*.pkg.tar.zst.sig; do
      [ -e "$sig" ] && cp -v "$sig" "$out_root/"
    done
  fi
  ls -l "$package_dir"/*.pkg.tar.zst
done
