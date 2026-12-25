#!/usr/bin/env python3
"""Try a download as somebody who just got it: unpack it, start the game, and
start a match in it.

    python3 packaging/try.py downloads/crabomination-linux.tar.gz --pictures shots/

The program is in a folder it can't write to, and is started from another, with
nothing of the repository around. Works with a software renderer; on Linux
under Xvfb. Leaves `menu.png` and `match.png`, for somebody to look at.
"""

import argparse
import os
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile
import zlib
from pathlib import Path

WINDOWS, MAC = sys.platform == "win32", sys.platform == "darwin"


def unpack(archive, to):
    if archive.name.endswith(".tar.gz"):
        with tarfile.open(archive) as tar:
            tar.extractall(to, filter="data")
    elif MAC:
        # As Finder does it.
        subprocess.run(["ditto", "-x", "-k", archive, to], check=True)
    else:
        with zipfile.ZipFile(archive) as z:
            z.extractall(to)


def folders(home):
    """Where the game keeps settings, and everything else."""
    if WINDOWS:
        return Path(os.environ["APPDATA"], "crabomination"), Path(os.environ["LOCALAPPDATA"], "crabomination")
    if MAC:
        return (home / "Library/Application Support/crabomination",) * 2
    return home / ".config/crabomination", home / ".local/share/crabomination"


def pixels(png):
    """A picture's rows of (r, g, b), without a library for it."""
    data, at, packed = png.read_bytes(), 8, b""
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        chunk = data[at + 8 : at + 8 + size]
        at += size + 12
        if kind == b"IHDR":
            width, height, depth, color = struct.unpack(">IIBB", chunk[:10])
        elif kind == b"IDAT":
            packed += chunk
    n = {2: 3, 6: 4}[color]
    assert depth == 8, depth
    raw, stride = zlib.decompress(packed), width * n
    before, rows = bytearray(stride), []
    for y in range(height):
        start = y * (stride + 1)
        how, line = raw[start], bytearray(raw[start + 1 : start + 1 + stride])
        for i in range(stride):
            left = line[i - n] if i >= n else 0
            up, corner = before[i], before[i - n] if i >= n else 0
            if how == 1:
                line[i] = (line[i] + left) & 255
            elif how == 2:
                line[i] = (line[i] + up) & 255
            elif how == 3:
                line[i] = (line[i] + (left + up) // 2) & 255
            elif how == 4:
                guess = left + up - corner
                line[i] = (line[i] + min((left, up, corner), key=lambda v: abs(guess - v))) & 255
        rows.append([tuple(line[i : i + 3]) for i in range(0, stride, n)])
        before = line
    return rows


def show(rows, across=128):
    """The picture, small, in the log: two pixels to a character."""
    step = len(rows[0]) // across

    def average(x, y):
        spot = [rows[j][i] for j in range(y, min(y + step, len(rows))) for i in range(x, x + step)]
        return tuple(sum(p[c] for p in spot) // len(spot) for c in range(3))

    for y in range(0, len(rows) - 2 * step + 1, 2 * step):
        line = ""
        for x in range(0, across * step, step):
            (a, b, c), (d, e, f) = average(x, y), average(x, y + step)
            line += f"\x1b[38;2;{a};{b};{c}m\x1b[48;2;{d};{e};{f}m\u2580"
        print(line + "\x1b[0m")
    sys.stdout.flush()


def main():
    # A Windows terminal would refuse the preview's characters.
    sys.stdout.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser()
    p.add_argument("archive", type=Path)
    p.add_argument("--pictures", type=Path, default=Path("."))
    args = p.parse_args()
    args.pictures.mkdir(parents=True, exist_ok=True)
    pictures = args.pictures.resolve()

    work = Path(tempfile.mkdtemp())
    home, empty = work / "home", work / "empty"
    home.mkdir()
    empty.mkdir()
    unpack(args.archive, work / "unpacked")
    [top] = (work / "unpacked").iterdir()
    game = top / ("Crabomination.exe" if WINDOWS else "Crabomination.app/Contents/MacOS/Crabomination" if MAC else "crabomination")
    for name in ("README.txt", "LICENSES.txt"):
        assert (top / name).stat().st_size > 1000, name
    for folder in [top, *(d for d in top.rglob("*") if d.is_dir())]:
        folder.chmod(0o555)

    env = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_CONFIG", "XDG_DATA", "CRAB", "CARGO"))}
    if not WINDOWS:
        env["HOME"] = str(home)
    config, data = folders(home)
    config.mkdir(parents=True, exist_ok=True)
    (config / "config.toml").write_text('[graphics]\nrender_quality = "low"\n', encoding="utf-8")

    def run(*options, seconds):
        print(">", game.name, *options, flush=True)
        started = time.monotonic()
        done = subprocess.run(
            [game, *options], cwd=empty, env=env, timeout=seconds,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        said = done.stdout.decode("utf-8", "replace")
        print(said, flush=True)
        print(f"It took {time.monotonic() - started:.0f} seconds.", flush=True)
        crash = data / "crash.txt"
        if crash.exists():
            sys.exit(f"It crashed:\n{crash.read_text(encoding='utf-8')}")
        if done.returncode != 0:
            sys.exit(f"It ended with {done.returncode}")
        return said

    def picture(name, *options, delay):
        file = pictures / f"{name}.png"
        said = run("--window", "1280x800", "--screenshot", file, "--screenshot-delay", str(delay), *options, seconds=1200)
        rows = pixels(file)
        show(rows)
        # A window that was never drawn has one color, or a few.
        colors = len({color for row in rows for color in row})
        assert colors > 2000, f"there is nothing on {file}: {colors} colors"
        return said, rows

    assert run("--version", seconds=60).startswith("Crabomination "), "--version"
    _, menu = picture("menu", "--menu", delay=20)
    # The game's name, in gold at the top left: the fonts are there.
    top = [color for row in menu[: len(menu) // 6] for color in row[: len(row) // 2]]
    gold = sum(r > 180 and 130 < g < 230 and b < 150 for r, g, b in top)
    assert gold > 300, f"no title on the menu: {gold} gold pixels"
    said, _ = picture("match", "--play", "sealed", delay=40)
    for net in ("value net loaded", "policy net loaded"):
        assert net in said, f"the bot plays without its {net.split(' loaded')[0]}"
    for file in ("assets/cardback.png", "assets/fonts/Unbounded-ExtraLight.subset.ttf"):
        assert (data / file).exists(), f"{file} isn't in {data}"
    assert not any(empty.iterdir()), f"it wrote where it was started: {list(empty.iterdir())}"
    art = list((data / "assets/cards").glob("*.jpg"))
    print(f"It works. {len(art)} card pictures downloaded.")


if __name__ == "__main__":
    main()
