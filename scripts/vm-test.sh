#!/usr/bin/env bash
# Fresh Arch cloud VM test for essential-de.
# No SIGKILL is used. QEMU is stopped with QMP quit or SIGTERM.
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work_dir=${VM_WORK_DIR:-"$repo_root/build/vm-test"}
evidence_dir=${EVIDENCE_DIR:-"$repo_root/evidence/vm-test"}
base_image=${VM_BASE_IMAGE:-"$work_dir/Arch-Linux-x86_64-cloudimg.qcow2"}
image_url="https://geo.mirror.pkgbuild.com/images/latest/Arch-Linux-x86_64-cloudimg.qcow2"
ssh_port=${VM_SSH_PORT:-2222}
qemu_bin=${QEMU_BIN:-qemu-system-x86_64}
qmp_socket="$work_dir/qmp.sock"
serial_log="$evidence_dir/serial.log"
serial_after_reboot="$evidence_dir/serial-greeter.log"
serial_desktop="$evidence_dir/serial-desktop.log"
qemu_pid_file="$work_dir/qemu.pid"
vm_overlay="$work_dir/vm.qcow2"
seed_iso="$work_dir/seed.iso"
key_file="$work_dir/id_ed25519"
vm_started=0

mkdir -p "$work_dir" "$evidence_dir"

stop_vm() {
  if [ "$vm_started" -eq 1 ] && [ -S "$qmp_socket" ]; then
    python3 "$repo_root/scripts/vm/qmp.py" "$qmp_socket" quit >/dev/null 2>&1 || true
    vm_started=0
  fi
  if [ -f "$qemu_pid_file" ]; then
    pid=$(cat "$qemu_pid_file" 2>/dev/null || true)
    if [ -n "${pid:-}" ] && kill -0 "$pid" 2>/dev/null; then
      kill -TERM "$pid" 2>/dev/null || true
      for _ in $(seq 1 30); do
        if ! kill -0 "$pid" 2>/dev/null; then
          break
        fi
        sleep 1
      done
      if kill -0 "$pid" 2>/dev/null; then
        echo "WARNING: QEMU pid $pid did not stop after SIGTERM; leaving it running." >&2
      fi
    fi
  fi
}
trap stop_vm EXIT

if [ ! -f "$base_image" ]; then
  echo "==> Downloading fresh Arch cloud image"
  curl -fL --retry 3 -o "$base_image.part" "$image_url"
  mv "$base_image.part" "$base_image"
else
  echo "==> Using existing Arch cloud image: $base_image"
fi

if [ ! -f "$key_file" ]; then
  ssh-keygen -q -t ed25519 -N "" -f "$key_file" -C essential-vm-test
fi
pubkey=$(cat "$key_file.pub")

sed "s|__SSH_PUBKEY__|$pubkey|" "$repo_root/scripts/vm/user-data.yaml" > "$work_dir/user-data"
cp "$repo_root/scripts/vm/meta-data" "$work_dir/meta-data"
rm -f "$seed_iso"
xorriso -as mkisofs -output "$seed_iso" -volid cidata -joliet -rock \
  "$work_dir/user-data" "$work_dir/meta-data" >/dev/null

rm -f "$vm_overlay" "$qmp_socket" "$qemu_pid_file" "$serial_log" "$serial_after_reboot" "$serial_desktop"
qemu-img create -q -f qcow2 -F qcow2 -b "$base_image" "$vm_overlay"
qemu-img resize -q "$vm_overlay" 20G

ssh_cmd() {
  ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR \
    -o ConnectTimeout=5 -i "$key_file" -p "$ssh_port" builder@127.0.0.1 "$@"
}

wait_for_ssh() {
  local deadline=$((SECONDS + 240))
  while [ "$SECONDS" -lt "$deadline" ]; do
    if ssh_cmd true >/dev/null 2>&1; then
      return 0
    fi
    if [ -f "$qemu_pid_file" ] && ! kill -0 "$(cat "$qemu_pid_file")" 2>/dev/null; then
      echo "ERROR: QEMU exited before SSH was ready." >&2
      return 1
    fi
    sleep 2
  done
  echo "ERROR: SSH did not become ready." >&2
  return 1
}

reboot_and_wait() {
  ssh_cmd 'sudo systemctl reboot' >/dev/null 2>&1 || true
  sleep 5
  wait_for_ssh
}

screenshot() {
  local ppm=$1
  local png=$2
  python3 "$repo_root/scripts/vm/qmp.py" "$qmp_socket" screendump "$ppm" >/dev/null
  convert "$ppm" "$png"
}

echo "==> Starting fresh Arch VM"
"$qemu_bin" \
  -enable-kvm -cpu host -smp 4 -m 4096 \
  -machine q35 \
  -drive "file=$vm_overlay,if=virtio,format=qcow2" \
  -drive "file=$seed_iso,media=cdrom,readonly=on" \
  -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22" \
  -device virtio-net-pci,netdev=net0 \
  -vga none -device virtio-vga \
  -display none \
  -qmp "unix:$qmp_socket,server=on,wait=off" \
  -serial "file:$serial_log" \
  -pidfile "$qemu_pid_file" \
  >"$evidence_dir/qemu-stdout.log" 2>"$evidence_dir/qemu-stderr.log" &
vm_started=1

if ! wait_for_ssh; then
  echo "---- serial log tail ----" >&2
  tail -80 "$serial_log" >&2 || true
  echo "---- qemu stderr ----" >&2
  cat "$evidence_dir/qemu-stderr.log" >&2 || true
  exit 1
fi
echo "==> SSH is ready"

echo "==> Waiting for cloud-init"
ssh_cmd 'if command -v cloud-init >/dev/null 2>&1; then cloud-init status --wait || true; fi' | tee "$evidence_dir/cloud-init.log"
ssh_cmd 'uname -a; id; cat /etc/os-release' | tee "$evidence_dir/vm-os.log"
ssh_cmd 'systemctl get-default; readlink -f /etc/systemd/system/default.target 2>/dev/null || true' | tee "$evidence_dir/default-target-before-install.log"

echo "==> Copying package sources into the VM"
tar -C "$repo_root" --exclude=./old --exclude=./.git --exclude=./evidence --exclude=./build -cf - README.md apps packaging assets \
  | ssh_cmd 'mkdir -p ~/essential-src && tar -xf - -C ~/essential-src'

echo "==> Installing build and runtime dependencies in the VM"
ssh_cmd 'set -eo pipefail; sudo pacman -Sy --noconfirm; sudo pacman -S --noconfirm --needed base-devel cargo clang git just mold pkgconf cosmic-session cosmic-greeter cosmic-settings networkmanager pipewire pipewire-pulse wireplumber bluez bluez-utils power-profiles-daemon polkit vulkan-swrast' \
  | tee "$evidence_dir/pacman-deps.log"

echo "==> Building cosmic-settings as normal user builder in the fresh VM"
ssh_cmd 'set -eo pipefail; cd ~/essential-src/packaging/cosmic-settings; makepkg --noconfirm --cleanbuild; ls -l cosmic-settings-*.pkg.tar.zst' \
  | tee "$evidence_dir/makepkg-cosmic-settings.log"

ssh_cmd 'set -eo pipefail; cd ~/essential-src/packaging/cosmic-settings; sudo pacman -U --noconfirm cosmic-settings-*.pkg.tar.zst' \
  | tee "$evidence_dir/pacman-install-cosmic-settings.log"

echo "==> Building essential-de as normal user builder in the fresh VM"
ssh_cmd 'set -eo pipefail; cd ~/essential-src/packaging/essential-de; makepkg --noconfirm --cleanbuild; ls -l essential-de-*.pkg.tar.zst' \
  | tee "$evidence_dir/makepkg-essential-de.log"

echo "==> Installing essential-de in the VM"
ssh_cmd 'set -eo pipefail; cd ~/essential-src/packaging/essential-de; sudo pacman -U --noconfirm essential-de-*.pkg.tar.zst' \
  | tee "$evidence_dir/pacman-install.log"

echo "==> Running essential-de-check"
if ! ssh_cmd 'essential-de-check' 2>&1 | tee "$evidence_dir/essential-de-check.log"; then
  echo "ERROR: essential-de-check failed." >&2
  exit 1
fi

echo "==> Creating new user testuser"
ssh_cmd 'set -eo pipefail; sudo useradd -m -G wheel -s /bin/bash testuser; echo "testuser:testpass" | sudo chpasswd; id testuser; if sudo test -e /home/testuser/.config/cosmic; then echo USER_COSMIC_CONFIG_PRESENT; else echo USER_HAS_NO_COSMIC_CONFIG; fi; for f in /usr/share/cosmic/com.system76.CosmicTheme.Dark/v2/frosted /usr/share/cosmic/com.system76.CosmicTheme.Dark/v2/icon_theme /usr/share/cosmic/com.system76.CosmicTheme.Light/v2/icon_theme /usr/local/share/cosmic/com.system76.CosmicBackground.Dark/v1/all /usr/local/share/cosmic/com.system76.CosmicBackground.Light/v1/all /usr/share/cosmic/com.system76.CosmicComp/v1/autotile; do printf "%s = " "$f"; cat "$f"; done' \
  | tee "$evidence_dir/new-user-defaults.log"

echo "==> Rebooting to cosmic-greeter"
reboot_and_wait
deadline=$((SECONDS + 120))
greeter_ready=0
while [ "$SECONDS" -lt "$deadline" ]; do
  if ssh_cmd 'systemctl is-active --quiet cosmic-greeter.service && pgrep -x cosmic-greeter >/dev/null && pgrep -x greetd >/dev/null' >/dev/null 2>&1; then
    greeter_ready=1
    break
  fi
  sleep 2
done
if [ "$greeter_ready" -ne 1 ]; then
  echo "ERROR: cosmic-greeter did not start." >&2
  ssh_cmd 'systemctl status cosmic-greeter.service --no-pager || true; journalctl -b -u cosmic-greeter.service --no-pager || true' >&2 || true
  exit 1
fi
sleep 8
screenshot "$evidence_dir/greeter.ppm" "$evidence_dir/greeter.png"
rm -f "$evidence_dir/greeter.ppm"
ssh_cmd 'systemctl is-active cosmic-greeter.service; systemctl status cosmic-greeter.service --no-pager; ps -eo pid,user,comm | grep -E "greetd|cosmic-greeter|cosmic-comp" || true; loginctl list-sessions --no-legend; systemctl --failed --no-pager || true' \
  > "$evidence_dir/greeter-state.log" 2>&1
cp "$serial_log" "$serial_after_reboot"

echo "==> Configuring greetd initial_session for new user testuser (VM only)"
ssh_cmd 'set -eo pipefail; sudo cp /etc/greetd/cosmic-greeter.toml /etc/greetd/cosmic-greeter.toml.test-original; printf "\n[initial_session]\ncommand = \"start-cosmic\"\nuser = \"testuser\"\n" | sudo tee -a /etc/greetd/cosmic-greeter.toml >/dev/null; cat /etc/greetd/cosmic-greeter.toml'

echo "==> Rebooting into new user COSMIC desktop"
reboot_and_wait
deadline=$((SECONDS + 120))
desktop_ready=0
while [ "$SECONDS" -lt "$deadline" ]; do
  if ssh_cmd 'pgrep -u testuser -x cosmic-comp >/dev/null && pgrep -u testuser -x cosmic-session >/dev/null' >/dev/null 2>&1; then
    desktop_ready=1
    break
  fi
  sleep 2
done
if [ "$desktop_ready" -ne 1 ]; then
  echo "ERROR: testuser COSMIC session did not start." >&2
  ssh_cmd 'loginctl list-sessions --no-legend || true; journalctl -b -u cosmic-greeter.service --no-pager || true; ps -eo pid,user,comm | grep -E "cosmic|greetd" || true' >&2 || true
  exit 1
fi
sleep 15
screenshot "$evidence_dir/desktop-testuser.ppm" "$evidence_dir/desktop-testuser.png"
rm -f "$evidence_dir/desktop-testuser.ppm"
ssh_cmd 'id testuser; loginctl list-sessions --no-legend; ps -eo pid,user,comm | grep -E "cosmic-(comp|panel|session|settings-daemon)|wireplumber|pipewire" || true; if sudo test -e /home/testuser/.config/cosmic; then echo USER_COSMIC_CONFIG_EXISTS; find /home/testuser/.config/cosmic -type f -printf "%P = " -exec cat {} \; 2>/dev/null || true; else echo USER_HAS_NO_COSMIC_CONFIG; fi; sudo -u testuser XDG_RUNTIME_DIR=/run/user/$(id -u testuser) systemctl --user is-active pipewire pipewire-pulse wireplumber 2>&1 || true; systemctl is-active NetworkManager bluetooth power-profiles-daemon 2>&1 || true' \
  > "$evidence_dir/desktop-state.log" 2>&1
cp "$serial_log" "$serial_desktop"

echo "==> VM test complete; evidence in $evidence_dir"
