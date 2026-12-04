#!/usr/bin/env python3
"""Measures what the README claims about speed, on this machine.

    cargo build --release && python3 tools/bench.py

Standard library only; Unix only (it needs a pseudo-terminal). Three things:
  1. `nebo --bench`: catalogue load, ephemeris and frame times, measured from inside.
  2. Cold start: wall-clock time of a whole `nebo --once` process drawing a 200x60 frame, 40 runs.
  3. Idle: CPU time the interactive atlas burns over 20 s, paused and in real time, in a pseudo-terminal:
     the sky alone, and with the satellites that are in the cache (run `nebo --sats active` once, online,
     to have them all).
Nothing here touches the network or the saved location: Greenwich is given on the command line, --offline.
"""

import fcntl
import os
import pathlib
import pty
import select
import statistics
import struct
import subprocess
import sys
import termios
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXE = str(pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target") / "release" / "nebo")
PLACE = ["--offline", "--lat", "51.4769", "--lon", "0"]


SKY = [*PLACE, "--hide", "satellites,rocks"]


def atlas_cpu(seconds, keys, args=SKY):
    """CPU seconds (user + system) of an atlas session: start, press `keys`, sit for `seconds`, quit."""
    pid, fd = pty.fork()
    if pid == 0:
        os.environ.update(TERM="xterm-256color", COLORTERM="truecolor")
        os.execv(EXE, [EXE, *args])
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 60, 200, 0, 0))

    def drain(for_s):
        end = time.time() + for_s
        while time.time() < end:
            if select.select([fd], [], [], 0.05)[0]:
                try:
                    os.read(fd, 1 << 16)
                except OSError:
                    return

    drain(0.5)
    os.write(fd, keys.encode())
    drain(seconds)
    os.write(fd, b"q")
    for _ in range(100):  # keep reading while it leaves, or it blocks on a full pseudo-terminal
        drain(0.05)
        done, status, usage = os.wait4(pid, os.WNOHANG)
        if done:
            assert status == 0, f"the atlas exited with {status}"
            return usage.ru_utime + usage.ru_stime
    os.kill(pid, 9)
    sys.exit("the atlas did not quit")


if __name__ == "__main__":
    if not os.path.exists(EXE):
        sys.exit("build first: cargo build --release")
    print(subprocess.run([EXE, "--bench"], check=True, capture_output=True, text=True).stdout, end="", flush=True)

    for what, args in (("the sky alone", SKY), ("with the traffic in the cache", PLACE)):
        runs = []
        for _ in range(40):
            t = time.perf_counter()
            subprocess.run([EXE, *args, "--once", "--text", "--size", "200x60"], check=True, stdout=subprocess.DEVNULL)
            runs.append((time.perf_counter() - t) * 1e3)
        print(f"cold start        {statistics.median(runs):7.2f} ms   a whole `nebo --once` process, 200x60, {what} (fastest of 40: {min(runs):.2f} ms)")

    base = atlas_cpu(0.0, " ")
    paused = atlas_cpu(20.0, " ") - base
    live = atlas_cpu(20.0, "") - base
    # a difference of two sessions' totals, which scatter by a millisecond or two: paused, the atlas sleeps
    # until a key, and anything under about 2 ms here is that scatter
    print(f"idle, paused      {paused / 20 * 100:7.3f} %    of one core over 20 s ({paused * 1e3:.1f} ms of CPU; under 2 ms is noise)")
    print(f"idle, real time   {live / 20 * 100:7.3f} %    of one core over 20 s, one frame a second ({live * 1e3:.1f} ms of CPU)")
    # with satellites up it draws four frames a second; the start costs more too (the element sets are read)
    for what, args in (("the bright satellites", PLACE), ("every active satellite", [*PLACE, "--sats", "active"])):
        live = atlas_cpu(20.0, "", args) - atlas_cpu(0.0, " ", args)
        print(f"  with {what:<22} {live / 20 * 100:7.3f} % ({live * 1e3:.1f} ms of CPU)")
