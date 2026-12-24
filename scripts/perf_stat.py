#!/usr/bin/env python3
"""Hardware counters for one command, without the `perf` binary.

    scripts/perf_stat.py [--repeat N] [--cpus LIST] -- <command> [args...]

Opens user-space-only counters (cycles, instructions, branches, branch
misses, L1i misses, iTLB misses, front-end stalls where the PMU has them;
the default five run unscaled: six PMU slots, the NMI watchdog holds one)
on the child with `perf_event_open(2)` and `inherit`, so every thread the
command spawns is counted. `kernel.perf_event_paranoid` = 2 (this box's
default) allows exactly this: own processes, `exclude_kernel`.

Counters the CPU lacks print `n/a`. More events than PMU slots multiplex;
values are scaled by enabled/running time and the running share is printed,
so a `scaled 62 %` line is an estimate, not a count.

`--cpus` pins the child with `sched_setaffinity` (same syntax as `taskset
-c`), which is how two binaries are compared on one CCD (PERF "(V4)").
`--repeat` runs the command N times and prints the mean and spread of each
counter; the command's own stdout is discarded after the first run.

Why it exists: PERF candidate (U) is a wall-clock loss at flat Ir that the
callgrind cache simulator could not see ("needs real counters").
"""
import argparse
import ctypes
import os
import statistics
import struct
import sys

SYS_PERF_EVENT_OPEN = 298  # x86_64

PERF_TYPE_HARDWARE = 0
PERF_TYPE_HW_CACHE = 3

HW = {
    "cycles": 0,
    "instructions": 1,
    "branches": 4,
    "branch-misses": 5,
    "stalled-cycles-frontend": 7,
    "stalled-cycles-backend": 8,
}
# id | op << 8 | result << 16; L1I = 1, ITLB = 4, op READ = 0, result MISS = 1
HW_CACHE = {
    "L1-icache-misses": 1 | (0 << 8) | (1 << 16),
    "iTLB-misses": 4 | (0 << 8) | (1 << 16),
    "L1-dcache-misses": 0 | (0 << 8) | (1 << 16),
}

FLAG_DISABLED = 1 << 0
FLAG_INHERIT = 1 << 1
FLAG_EXCLUDE_KERNEL = 1 << 5
FLAG_EXCLUDE_HV = 1 << 6
FLAG_ENABLE_ON_EXEC = 1 << 12

READ_FORMAT_TOTAL_TIME_ENABLED = 1
READ_FORMAT_TOTAL_TIME_RUNNING = 2

libc = ctypes.CDLL(None, use_errno=True)
libc.syscall.restype = ctypes.c_long


def attr(type_, config):
    # struct perf_event_attr, PERF_ATTR_SIZE_VER5 (112 bytes) is enough.
    size = 112
    buf = bytearray(size)
    flags = (FLAG_DISABLED | FLAG_INHERIT | FLAG_EXCLUDE_KERNEL | FLAG_EXCLUDE_HV
             | FLAG_ENABLE_ON_EXEC)
    struct.pack_into("<IIQQQQQ", buf, 0, type_, size, config, 0, 0,
                     READ_FORMAT_TOTAL_TIME_ENABLED | READ_FORMAT_TOTAL_TIME_RUNNING, flags)
    return (ctypes.c_char * size).from_buffer(buf), buf


def open_event(pid, type_, config):
    cbuf, keep = attr(type_, config)
    fd = libc.syscall(SYS_PERF_EVENT_OPEN, cbuf, pid, -1, -1, 0)
    if fd < 0:
        return None
    return fd


def parse_cpus(spec):
    cpus = set()
    for part in spec.split(","):
        if "-" in part:
            a, b = part.split("-")
            cpus.update(range(int(a), int(b) + 1))
        else:
            cpus.add(int(part))
    return cpus


def run_once(cmd, cpus, quiet, events):
    r, w = os.pipe()
    pid = os.fork()
    if pid == 0:
        os.close(w)
        if cpus:
            os.sched_setaffinity(0, cpus)
        os.read(r, 1)  # wait until the counters are attached
        if quiet:
            devnull = os.open(os.devnull, os.O_WRONLY)
            os.dup2(devnull, 1)
        try:
            os.execvp(cmd[0], cmd)
        finally:
            os._exit(127)
    os.close(r)
    fds = {}
    for name in events:
        if name in HW:
            fds[name] = open_event(pid, PERF_TYPE_HARDWARE, HW[name])
        else:
            fds[name] = open_event(pid, PERF_TYPE_HW_CACHE, HW_CACHE[name])
    if all(fd is None for fd in fds.values()):
        os.kill(pid, 9)
        sys.exit(f"perf_event_open failed (errno {ctypes.get_errno()}); "
                 "check /proc/sys/kernel/perf_event_paranoid")
    t0 = os.times().elapsed
    os.write(w, b"x")
    os.close(w)
    _, status = os.waitpid(pid, 0)
    wall = os.times().elapsed - t0
    out = {}
    for name, fd in fds.items():
        if fd is None:
            out[name] = None
            continue
        value, enabled, running = struct.unpack("<QQQ", os.read(fd, 24))
        os.close(fd)
        if running == 0:
            out[name] = None
            continue
        out[name] = (value * enabled / running, running / enabled if enabled else 0.0)
    return out, wall, os.waitstatus_to_exitcode(status)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--repeat", type=int, default=1)
    ap.add_argument("--cpus", default=None)
    ap.add_argument("--events", default="cycles,instructions,branch-misses,"
                    "stalled-cycles-frontend,L1-icache-misses",
                    help="comma list; 5 run unscaled here (6 PMU slots, the NMI watchdog holds one). all: "
                    + ",".join(list(HW) + list(HW_CACHE)))
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    cmd = a.cmd[1:] if a.cmd and a.cmd[0] == "--" else a.cmd
    if not cmd:
        ap.error("no command")
    cpus = parse_cpus(a.cpus) if a.cpus else None
    events = [e for e in a.events.split(",") if e]
    bad = [e for e in events if e not in HW and e not in HW_CACHE]
    if bad:
        ap.error(f"unknown events {bad}")
    runs = []
    for i in range(a.repeat):
        out, wall, code = run_once(cmd, cpus, quiet=i > 0, events=events)
        if code != 0:
            sys.exit(f"command exited {code} on run {i + 1}")
        runs.append((out, wall))
    names = events
    print(f"# {len(runs)} run(s): {' '.join(cmd)}", file=sys.stderr)
    for name in names:
        vals = [r[0][name] for r in runs]
        if any(v is None for v in vals):
            print(f"{name:>26}  n/a", file=sys.stderr)
            continue
        xs = [v[0] for v in vals]
        share = min(v[1] for v in vals)
        mean = statistics.fmean(xs)
        sd = statistics.stdev(xs) / mean * 100 if len(xs) > 1 and mean else 0.0
        note = "" if share > 0.999 else f"  scaled {share * 100:.0f} %"
        print(f"{name:>26}  {mean:>18,.0f}  ±{sd:.2f} %{note}", file=sys.stderr)

    def ratio(n, d):
        try:
            return statistics.fmean(r[0][n][0] / r[0][d][0] for r in runs)
        except (TypeError, ZeroDivisionError, KeyError):
            return None

    ipc = ratio("instructions", "cycles")
    bm = ratio("branch-misses", "branches")
    walls = [r[1] for r in runs]
    if ipc is not None:
        print(f"{'IPC':>26}  {ipc:.3f}", file=sys.stderr)
    if bm is not None:
        print(f"{'branch-miss rate':>26}  {bm * 100:.3f} %", file=sys.stderr)
    fe = ratio("stalled-cycles-frontend", "cycles")
    if fe is not None:
        print(f"{'front-end stall share':>26}  {fe * 100:.2f} %", file=sys.stderr)
    sd = statistics.stdev(walls) / statistics.fmean(walls) * 100 if len(walls) > 1 else 0.0
    print(f"{'wall s':>26}  {statistics.fmean(walls):.3f}  ±{sd:.2f} %", file=sys.stderr)


if __name__ == "__main__":
    main()
