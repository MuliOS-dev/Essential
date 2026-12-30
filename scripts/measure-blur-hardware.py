#!/usr/bin/env python3
"""Measure COSMIC blur performance on real hardware (stock COSMIC 1.12.0).

Compares all blur on, panel+dock only, and all blur off with 1, 3 and 5
windows, idle and while the user drags a window. Records cosmic-comp CPU,
frame pacing (via a tiny Wayland presentation-time probe), RSS, GPU and VRAM
where the system exposes them. Also guides 100 minimize/restore cycles and
measures cosmic-comp RSS before/after. Restores the user's blur settings on
exit (including Ctrl+C).

Run inside the COSMIC Wayland session as your normal user, not root.
"""
import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

VARIANT_LIST = ["Dark", "Light", "Dark.Builder", "Light.Builder"]
KEYS = [
    "frosted_windows",
    "frosted_system_interface",
    "frosted_panel",
    "frosted_applets",
]
CONFIG_ROOT = Path(os.environ.get("XDG_CONFIG_HOME", str(Path.home() / ".config"))) / "cosmic"
SYSTEM_ROOT = Path(os.environ.get("ESSENTIAL_BLUR_SYSTEM_ROOT", "/usr/share/cosmic"))
SCENARIOS = {
    "all-on": {
        "frosted_windows": "true",
        "frosted_system_interface": "true",
        "frosted_panel": "true",
        "frosted_applets": "true",
    },
    "panel-dock": {
        "frosted_windows": "false",
        "frosted_system_interface": "false",
        "frosted_panel": "true",
        "frosted_applets": "true",
    },
    "blur-off": {
        "frosted_windows": "false",
        "frosted_system_interface": "false",
        "frosted_panel": "false",
        "frosted_applets": "false",
    },
}
CLK_TCK = os.sysconf("SC_CLK_TCK")


def die(message):
    print(f"\nERROR: {message}", file=sys.stderr)
    raise SystemExit(1)


def user_path(variant, key):
    return CONFIG_ROOT / f"com.system76.CosmicTheme.{variant}" / "v2" / key


def system_path(variant, key):
    return SYSTEM_ROOT / f"com.system76.CosmicTheme.{variant}" / "v2" / key


def variant_exists(variant):
    return user_path(variant, "frosted_windows").parent.parent.exists() or (
        system_path(variant, "frosted_windows").parent.parent.exists()
    )


def atomic_write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.essential-hw-{os.getpid()}")
    tmp.write_bytes(data if isinstance(data, bytes) else data.encode())
    tmp.chmod(0o644)
    os.replace(tmp, path)


def active_mode():
    for candidate in (
        CONFIG_ROOT / "com.system76.CosmicTheme.Mode" / "v1" / "is_dark",
        SYSTEM_ROOT / "com.system76.CosmicTheme.Mode" / "v1" / "is_dark",
    ):
        if candidate.is_file():
            value = candidate.read_text().strip()
            return "Dark" if value == "true" else "Light"
    return "Dark"


def force_live_refresh():
    """Apply restored theme values live on stock cosmic-comp 1.12.0."""
    mode = active_mode()
    if not system_path(mode, "frosted_windows").parent.exists():
        return
    name_file = user_path(mode, "name")
    backup = name_file.read_bytes() if name_file.exists() else None
    atomic_write(name_file, '"Essential live refresh"')
    time.sleep(2.0)
    if backup is not None:
        atomic_write(name_file, backup)
    else:
        try:
            name_file.unlink()
        except FileNotFoundError:
            pass
    time.sleep(0.4)


def backup_blur_config():
    backups = {}
    for variant in VARIANT_LIST:
        if not variant_exists(variant):
            continue
        backups[variant] = {}
        for key in KEYS:
            up = user_path(variant, key)
            sp = system_path(variant, key)
            if up.is_file():
                backups[variant][key] = {"existed": True, "data": up.read_bytes()}
            else:
                backups[variant][key] = {
                    "existed": False,
                    "system": sp.read_bytes() if sp.is_file() else None,
                }
    return backups


def write_scenario(updates):
    for variant in VARIANT_LIST:
        if not variant_exists(variant):
            continue
        for key in KEYS:
            atomic_write(user_path(variant, key), updates[key])
    force_live_refresh()


def restore_blur_config(backups):
    if not backups:
        return
    # Write effective values explicitly so the compositor applies them live.
    for variant, entries in backups.items():
        for key, info in entries.items():
            if info["existed"]:
                atomic_write(user_path(variant, key), info["data"])
            elif info["system"] is not None:
                atomic_write(user_path(variant, key), info["system"])
    force_live_refresh()
    # Put back the exact file set: remove temporary overrides that did not exist.
    for variant, entries in backups.items():
        for key, info in entries.items():
            if not info["existed"]:
                try:
                    user_path(variant, key).unlink()
                except FileNotFoundError:
                    pass
        try:
            user_path(variant, "frosted_windows").parent.rmdir()
        except OSError:
            pass


def find_comp_pid():
    result = subprocess.run(["pgrep", "-x", "cosmic-comp"], text=True, capture_output=True)
    pids = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    if not pids:
        die("cosmic-comp is not running")
    return int(pids[0])


def proc_metrics(pid):
    try:
        stat = Path(f"/proc/{pid}/stat").read_text()
        close = stat.rfind(")")
        fields = stat[close + 2 :].split()
        ticks = int(fields[11]) + int(fields[12])
        status = Path(f"/proc/{pid}/status").read_text()
        rss_kb = hwm_kb = 0
        for line in status.splitlines():
            if line.startswith("VmRSS:"):
                rss_kb = int(line.split()[1])
            elif line.startswith("VmHWM:"):
                hwm_kb = int(line.split()[1])
        return {"ticks": ticks, "rss_mb": rss_kb / 1024.0, "hwm_mb": hwm_kb / 1024.0}
    except (FileNotFoundError, ProcessLookupError, IndexError, ValueError):
        return None


class GpuSampler:
    def __init__(self):
        self.mode = None
        self.source = "unavailable"
        self.error = None
        self.total_vram_mb = None
        if shutil.which("nvidia-smi"):
            self.mode = "nvidia"
            self.source = "nvidia-smi GPU 0 (total GPU use)"
            return
        for card in sorted(Path("/sys/class/drm").glob("card[0-9]*")):
            dev = card / "device"
            busy = dev / "gpu_busy_percent"
            if busy.is_file():
                self.mode = "sysfs"
                self.device = dev
                self.source = f"sysfs {busy} + mem_info_vram_used"
                try:
                    total = dev / "mem_info_vram_total"
                    if total.is_file():
                        self.total_vram_mb = int(total.read_text().strip()) / (1024 * 1024)
                except (OSError, ValueError):
                    pass
                return
        vendor = ""
        for card in sorted(Path("/sys/class/drm").glob("card[0-9]*")):
            vf = card / "device" / "vendor"
            if vf.is_file():
                vendor = vf.read_text().strip()
                break
        if vendor == "0x8086":
            self.error = "unavailable: Intel GPU counters need intel_gpu_top; use it separately"
        else:
            self.error = "unavailable: no NVIDIA or AMD GPU counters found"

    def sample(self):
        try:
            if self.mode == "nvidia":
                out = subprocess.run(
                    ["nvidia-smi", "--query-gpu=utilization.gpu,memory.used,memory.total",
                     "--format=csv,noheader,nounits"],
                    text=True, capture_output=True, timeout=3, check=True,
                ).stdout.strip().splitlines()
                if not out:
                    return None
                parts = [p.strip() for p in out[0].split(",")]
                util = float(parts[0])
                vram = float(parts[1])
                if len(parts) > 2:
                    self.total_vram_mb = float(parts[2])
                return {"gpu_percent": util, "vram_mb": vram}
            if self.mode == "sysfs":
                util = float((self.device / "gpu_busy_percent").read_text().strip())
                vram_file = self.device / "mem_info_vram_used"
                vram = (
                    float(vram_file.read_text().strip()) / (1024 * 1024)
                    if vram_file.is_file()
                    else None
                )
                return {"gpu_percent": util, "vram_mb": vram}
        except (OSError, ValueError, subprocess.SubprocessError) as exc:
            self.error = f"sampling error: {exc}"
        return None


def build_probe(tmpdir):
    repo_root = Path(__file__).resolve().parent
    xml_layer = repo_root / "hardware" / "wlr-layer-shell-unstable-v1.xml"
    xml_xdg = Path("/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml")
    xml_pres = Path("/usr/share/wayland-protocols/stable/presentation-time/presentation-time.xml")
    scanner = shutil.which("wayland-scanner")
    cc = shutil.which("cc") or shutil.which("gcc")
    pkg = shutil.which("pkg-config")
    missing = []
    if not scanner:
        missing.append("wayland-scanner (package wayland)")
    if not cc:
        missing.append("cc/gcc (package base-devel)")
    if not pkg:
        missing.append("pkg-config (package pkgconf)")
    if not xml_layer.is_file():
        missing.append(f"missing {xml_layer}")
    if not xml_xdg.is_file():
        missing.append(f"missing {xml_xdg} (package wayland-protocols)")
    if not xml_pres.is_file():
        missing.append(f"missing {xml_pres} (package wayland-protocols)")
    if missing:
        return None, "probe build unavailable: " + "; ".join(missing)
    try:
        cflags = subprocess.check_output(
            ["pkg-config", "--cflags", "--libs", "wayland-client"], text=True
        ).split()
    except subprocess.CalledProcessError:
        return None, "probe build unavailable: wayland-client development files missing (package wayland)"
    build = Path(tmpdir) / "probe"
    build.mkdir(parents=True, exist_ok=True)
    commands = [
        [scanner, "client-header", str(xml_layer), str(build / "wlr-layer-shell-unstable-v1-client-protocol.h")],
        [scanner, "private-code", str(xml_layer), str(build / "wlr-layer-shell-unstable-v1-protocol.c")],
        [scanner, "client-header", str(xml_xdg), str(build / "xdg-shell-client-protocol.h")],
        [scanner, "private-code", str(xml_xdg), str(build / "xdg-shell-protocol.c")],
        [scanner, "client-header", str(xml_pres), str(build / "presentation-time-client-protocol.h")],
        [scanner, "private-code", str(xml_pres), str(build / "presentation-time-protocol.c")],
    ]
    try:
        for cmd in commands:
            subprocess.run(cmd, check=True, capture_output=True, text=True)
        probe_bin = build / "frame-probe"
        subprocess.run(
            [cc, "-O2", "-I", str(build), "-o", str(probe_bin),
             str(repo_root / "hardware" / "frame-probe.c"),
             str(build / "wlr-layer-shell-unstable-v1-protocol.c"),
             str(build / "presentation-time-protocol.c"),
             str(build / "xdg-shell-protocol.c")] + cflags + ["-lm"],
            check=True, capture_output=True, text=True,
        )
        return probe_bin, None
    except subprocess.CalledProcessError as exc:
        detail = (exc.stderr or exc.stdout or str(exc)).strip().splitlines()
        return None, "probe build failed: " + (detail[-1] if detail else str(exc))


def run_measurement(pid, probe, duration, gpu, drag):
    before = proc_metrics(pid)
    if before is None:
        die("cosmic-comp disappeared before measurement")
    probe_info = {"status": "UNAVAILABLE"}
    rss_samples = [before["rss_mb"]]
    gpu_samples = []
    t0 = time.monotonic()
    proc = None
    if probe is not None:
        env = os.environ.copy()
        proc = subprocess.Popen(
            [str(probe), str(duration)], stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, env=env,
        )
    if drag:
        print("  DRAG NOW: drag the topmost Appearance window back and forth.", flush=True)
    else:
        print(f"  Measuring idle for {duration}s - do not touch the mouse.", flush=True)
    while True:
        time.sleep(0.5)
        sample = proc_metrics(pid)
        if sample is None:
            die("cosmic-comp disappeared during measurement")
        rss_samples.append(sample["rss_mb"])
        if gpu is not None:
            gs = gpu.sample()
            if gs is not None:
                gpu_samples.append(gs)
        if proc is not None and proc.poll() is not None:
            break
        if proc is None and time.monotonic() - t0 >= duration:
            break
    if proc is not None:
        try:
            out, err = proc.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            proc.terminate()
            try:
                out, err = proc.communicate(timeout=3)
            except subprocess.TimeoutExpired:
                out, err = "", "probe did not exit"
        if proc.returncode != 0:
            probe_info = {"status": "ERROR", "error": (err or "").strip() or f"exit {proc.returncode}"}
        else:
            try:
                probe_info = json.loads(out.strip().splitlines()[-1])
                probe_info["status"] = "ok"
            except (json.JSONDecodeError, IndexError, KeyError) as exc:
                probe_info = {"status": "ERROR", "error": f"bad probe output: {exc}; raw={out[:200]!r}"}
    after = proc_metrics(pid)
    elapsed = max(0.001, time.monotonic() - t0)
    cpu_percent = ((after["ticks"] - before["ticks"]) / CLK_TCK) / elapsed * 100.0
    rss_mean = sum(rss_samples) / len(rss_samples)
    gpu_percent_mean = gpu_percent_max = vram_mb_end = vram_mb_max = None
    if gpu_samples:
        gpu_percent_mean = sum(g["gpu_percent"] for g in gpu_samples) / len(gpu_samples)
        gpu_percent_max = max(g["gpu_percent"] for g in gpu_samples)
        vr = [g["vram_mb"] for g in gpu_samples if g["vram_mb"] is not None]
        if vr:
            vram_mb_end = vr[-1]
            vram_mb_max = max(vr)
    row = {
        "duration_s": round(elapsed, 2),
        "cosmic_comp_pid": pid,
        "cpu_percent_one_core": round(cpu_percent, 2),
        "rss_mb_end": round(after["rss_mb"], 1),
        "rss_mb_mean": round(rss_mean, 1),
        "rss_delta_mb": round(after["rss_mb"] - before["rss_mb"], 2),
        "hwm_mb": round(after["hwm_mb"], 1),
        "frame_timing": probe_info,
        "gpu_percent_mean": round(gpu_percent_mean, 2) if gpu_percent_mean is not None else None,
        "gpu_percent_max": round(gpu_percent_max, 2) if gpu_percent_max is not None else None,
        "vram_mb_end": round(vram_mb_end, 1) if vram_mb_end is not None else None,
        "vram_mb_max": round(vram_mb_max, 1) if vram_mb_max is not None else None,
        "gpu_source": gpu.source if gpu is not None else "unavailable",
        "gpu_total_vram_mb": gpu.total_vram_mb if gpu is not None else None,
        "gpu_error": gpu.error if gpu is not None else None,
    }
    print(
        f"  result: CPU={row['cpu_percent_one_core']}% "
        f"RSS={row['rss_mb_end']}MB HWM={row['hwm_mb']}MB "
        f"frame={probe_info.get('avg_interval_ms', probe_info.get('error', probe_info.get('status')))}",
        flush=True,
    )
    return row


def launch_window():
    env = os.environ.copy()
    env.setdefault("XDG_CURRENT_DESKTOP", "COSMIC")
    return subprocess.Popen(
        ["/usr/bin/cosmic-settings", "appearance"],
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True,
    )


def stop_windows(windows):
    for proc in windows:
        if proc.poll() is None:
            proc.terminate()
    deadline = time.monotonic() + 4.0
    while time.monotonic() < deadline and any(p.poll() is None for p in windows):
        time.sleep(0.1)
    for proc in windows:
        if proc.poll() is None:
            print("WARNING: one measurement window did not exit after SIGTERM", file=sys.stderr)
    windows.clear()
    time.sleep(0.8)


def run_memory_cycles(pid, windows, gpu):
    print("\n== Memory minimize/restore test ==", flush=True)
    stop_windows(windows)
    windows.append(launch_window())
    time.sleep(2.0)
    print("A single Appearance window is open. For each batch: click its minimize button,")
    print("then click the Settings icon in the dock to restore it. Repeat 10 times per batch.")
    print("Keep the window restored after the last click of each batch.", flush=True)
    before = proc_metrics(pid)
    if before is None:
        die("cosmic-comp disappeared before memory test")
    samples = []
    for batch in range(1, 11):
        try:
            input(f"Batch {batch}/10: do 10 minimize/restore cycles, then press Enter... ")
        except EOFError:
            die("input closed during memory test")
        time.sleep(0.5)
        m = proc_metrics(pid)
        if m is None:
            die("cosmic-comp disappeared during memory test")
        samples.append({"cycle": batch * 10, **m})
        print(f"  after {batch * 10} cycles: RSS={m['rss_mb']:.1f} MB HWM={m['hwm_mb']:.1f} MB", flush=True)
    time.sleep(3.0)
    after = proc_metrics(pid)
    stop_windows(windows)
    time.sleep(2.0)
    closed = proc_metrics(pid)
    result = {
        "cycles": 100,
        "pid": pid,
        "rss_before_mb": round(before["rss_mb"], 1),
        "hwm_before_mb": round(before["hwm_mb"], 1),
        "samples": [
            {"cycle": s["cycle"], "rss_mb": round(s["rss_mb"], 1), "hwm_mb": round(s["hwm_mb"], 1)}
            for s in samples
        ],
        "rss_after_100_mb": round(after["rss_mb"], 1) if after else None,
        "rss_delta_mb": round(after["rss_mb"] - before["rss_mb"], 1) if after else None,
        "hwm_after_100_mb": round(after["hwm_mb"], 1) if after else None,
        "rss_after_window_close_mb": round(closed["rss_mb"], 1) if closed else None,
    }
    print(
        f"  before={result['rss_before_mb']} MB after100={result['rss_after_100_mb']} MB "
        f"delta={result['rss_delta_mb']} MB after_close={result['rss_after_window_close_mb']} MB",
        flush=True,
    )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--output", default=f"blur-hardware-results-{time.strftime('%Y%m%d-%H%M%S')}.json")
    parser.add_argument("--duration", type=float, default=8.0, help="seconds per measurement (default 8)")
    parser.add_argument("--skip-memory", action="store_true", help="skip the guided 100-cycle memory test")
    args = parser.parse_args()
    if args.duration < 3.0 or args.duration > 120.0:
        die("--duration must be between 3 and 120 seconds")
    if os.geteuid() == 0:
        die("run as your normal desktop user, not root")
    if not os.environ.get("WAYLAND_DISPLAY") or not os.environ.get("XDG_RUNTIME_DIR"):
        die("run this inside the COSMIC Wayland session (WAYLAND_DISPLAY/XDG_RUNTIME_DIR missing)")
    if not Path("/usr/bin/cosmic-settings").is_file():
        die("/usr/bin/cosmic-settings not found")
    pid = find_comp_pid()
    gpu = GpuSampler()
    tmpdir = tempfile.mkdtemp(prefix="essential-blur-hw-")
    windows = []
    backups = {}
    results = []
    metadata = {
        "started": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "cosmic_comp_pid": pid,
        "kernel": os.uname().release,
        "duration_requested_s": args.duration,
        "gpu_source": gpu.source,
        "gpu_total_vram_mb": gpu.total_vram_mb,
        "gpu_error": gpu.error,
    }
    try:
        version = subprocess.run(["pacman", "-Q", "cosmic-comp"], text=True, capture_output=True)
        if version.returncode == 0:
            metadata["cosmic_comp_version"] = version.stdout.strip()
        probe, probe_error = build_probe(tmpdir)
        metadata["frame_probe"] = str(probe) if probe else "UNAVAILABLE"
        if probe_error:
            metadata["frame_probe_error"] = probe_error
            print(f"NOTE: {probe_error}", flush=True)
        print(f"cosmic-comp PID {pid}; GPU source: {gpu.source}", flush=True)
        if gpu.error:
            print(f"NOTE: {gpu.error}", flush=True)
        backups = backup_blur_config()
        if not backups:
            die("no COSMIC theme directories found")
        print("Temporarily changing blur settings; original files will be restored on exit.")
        print("A tiny 32x32 animated probe overlay appears in the bottom-right corner.")
        print("It measures compositor frame pacing. Do not drag the probe; drag the Appearance window.")
        for scenario in ("all-on", "panel-dock", "blur-off"):
            print(f"\n== Scenario: {scenario} ==", flush=True)
            stop_windows(windows)
            write_scenario(SCENARIOS[scenario])
            time.sleep(1.0)
            launched = 0
            for count in (1, 3, 5):
                while launched < count:
                    launched += 1
                    windows.append(launch_window())
                    time.sleep(1.5)
                if count > 1:
                    try:
                        input(f"Arrange the {count} Appearance windows so each is at least partly visible, then press Enter... ")
                    except EOFError:
                        die("input closed while arranging windows")
                label = f"{scenario}-{count}w-idle"
                print(f"[{label}]", flush=True)
                row = {"label": label, "scenario": scenario, "windows": count, "mode": "idle",
                       **run_measurement(pid, probe, args.duration, gpu, drag=False)}
                results.append(row)
                label = f"{scenario}-{count}w-drag"
                print(f"[{label}]", flush=True)
                try:
                    input("Press Enter, then drag the topmost Appearance window back and forth during the measurement... ")
                except EOFError:
                    die("input closed before drag measurement")
                row = {"label": label, "scenario": scenario, "windows": count, "mode": "drag",
                       **run_measurement(pid, probe, args.duration, gpu, drag=True)}
                print("  Stop dragging.", flush=True)
                results.append(row)
                if find_comp_pid() != pid:
                    die("cosmic-comp restarted during the measurements")
        memory = None
        if not args.skip_memory:
            memory = run_memory_cycles(pid, windows, gpu)
        else:
            stop_windows(windows)
        output = {
            "metadata": metadata,
            "measurements": results,
            "memory": memory,
        }
        out_path = Path(args.output)
        out_path.write_text(json.dumps(output, indent=2) + "\n")
        print(f"\nWrote {out_path}")
        print("Summary:")
        for r in results:
            ft = r["frame_timing"]
            ft_text = (
                f"fps={ft.get('fps')} avg={ft.get('avg_interval_ms')}ms p95={ft.get('p95_interval_ms')}ms"
                if ft.get("status") == "ok" else ft.get("error", "unavailable")
            )
            print(
                f"  {r['label']:22} CPU={r['cpu_percent_one_core']:6.2f}% "
                f"RSS={r['rss_mb_end']:6.1f}MB GPU={r['gpu_percent_mean']} VRAM={r['vram_mb_end']} "
                f"frame: {ft_text}"
            )
        if memory:
            print(
                f"  memory: before={memory['rss_before_mb']}MB after100={memory['rss_after_100_mb']}MB "
                f"delta={memory['rss_delta_mb']}MB after_close={memory['rss_after_window_close_mb']}MB"
            )
    finally:
        stop_windows(windows)
        try:
            restore_blur_config(backups)
        except Exception as exc:
            print(f"WARNING: could not restore blur settings: {exc}", file=sys.stderr)
        shutil.rmtree(tmpdir, ignore_errors=True)


if __name__ == "__main__":
    def handle_sigterm(signum, frame):
        raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, handle_sigterm)
    try:
        main()
    except KeyboardInterrupt:
        print("\nInterrupted; blur settings restored if backups were made.", file=sys.stderr)
        raise SystemExit(130)
