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
import subprocess
import sys
import tarfile
import tempfile
import zipfile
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


def main():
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
        done = subprocess.run(
            [game, *options], cwd=empty, env=env, timeout=seconds,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        said = done.stdout.decode("utf-8", "replace")
        print(said, flush=True)
        crash = data / "crash.txt"
        if crash.exists():
            sys.exit(f"It crashed:\n{crash.read_text(encoding='utf-8')}")
        if done.returncode != 0:
            sys.exit(f"It ended with {done.returncode}")
        return said

    def picture(name, *options, delay):
        file = pictures / f"{name}.png"
        said = run("--window", "1280x800", "--screenshot", file, "--screenshot-delay", str(delay), *options, seconds=600)
        # One color, or a window that was never drawn, packs to next to nothing.
        size = file.stat().st_size
        assert size > 60_000, f"{file} has nothing on it ({size} bytes)"
        return said

    assert run("--version", seconds=60).startswith("Crabomination "), "--version"
    picture("menu", "--menu", delay=20)
    said = picture("match", "--play", "sealed", delay=40)
    for net in ("value net loaded", "policy net loaded"):
        assert net in said, f"the bot plays without its {net.split(' loaded')[0]}"
    for file in ("assets/cardback.png", "assets/fonts/Unbounded-ExtraLight.subset.ttf"):
        assert (data / file).exists(), f"{file} isn't in {data}"
    assert not any(empty.iterdir()), f"it wrote where it was started: {list(empty.iterdir())}"
    art = list((data / "assets/cards").glob("*.jpg"))
    print(f"It works. {len(art)} card pictures downloaded.")


if __name__ == "__main__":
    main()
