#!/usr/bin/env python3
"""Make the file people download out of built programs.

    python3 packaging/package.py windows --game crabomination_client.exe
    python3 packaging/package.py mac --game arm64/crabomination_client --game x86_64/crabomination_client
    python3 packaging/package.py linux --game crabomination_client --server crabomination_server

It goes into `downloads/` (`--out`). The programs are built with

    cargo build --profile download --features download -p crabomination_client

(and `-p crabomination_server`), which `.github/workflows/downloads.yml` does
for all three systems. The names have no version in them, so that
`releases/latest/download/crabomination-windows.zip` is always the newest one.
"""

import argparse
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent


def version():
    toml = (HERE.parent / "crabomination_client/Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "([^"]+)"', toml, re.M)[1]


def texts(folder, readme, newline="\n"):
    """README.txt and LICENSES.txt."""
    legal = (HERE / "legal.txt").read_text(encoding="utf-8")
    text = (HERE / readme).read_text(encoding="utf-8")
    # What is after it in the file goes before the legal lines.
    text, places = text.split("@REST@\n")
    text = (text + places + ("\n" if places else "") + legal).replace("@VERSION@", version())
    (folder / "README.txt").write_text(text, encoding="utf-8", newline=newline)
    subprocess.run([sys.executable, HERE / "licenses.py", folder / "LICENSES.txt"], check=True)


def program(built, to):
    shutil.copy(built, to)
    to.chmod(0o755)


def windows(args, work, out):
    folder = work / "Crabomination"
    folder.mkdir()
    [game] = args.game
    if b"VCRUNTIME140" in Path(game).read_bytes().upper():
        sys.exit(f"{game} needs the Visual C++ runtime, which not everyone has: build it with +crt-static")
    program(game, folder / "Crabomination.exe")
    # Notepad reads UTF-8, and older ones only these line ends.
    texts(folder, "windows.txt", newline="\r\n")
    with zipfile.ZipFile(out / "crabomination-windows.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for file in sorted(folder.iterdir()):
            z.write(file, f"Crabomination/{file.name}")


def mac(args, work, out):
    """An app for both kinds of Mac, signed with nobody's name: without any
    signature, a downloaded one is called damaged and can't be opened at all."""
    folder = work / "Crabomination"
    app = folder / "Crabomination.app/Contents"
    (app / "MacOS").mkdir(parents=True)
    (app / "Resources").mkdir()
    subprocess.run(["lipo", "-create", *args.game, "-output", app / "MacOS/Crabomination"], check=True)
    (app / "MacOS/Crabomination").chmod(0o755)
    shutil.copy(HERE / "icon.icns", app / "Resources/icon.icns")
    plist = (HERE / "Info.plist").read_text(encoding="utf-8")
    (app / "Info.plist").write_text(plist.replace("@VERSION@", version()), encoding="utf-8")
    subprocess.run(["codesign", "--force", "--sign", "-", app.parent], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app.parent], check=True)
    texts(folder, "mac.txt")
    # `ditto` keeps what an app needs that `zipfile` would lose.
    subprocess.run(["ditto", "-c", "-k", "--keepParent", folder, out / "crabomination-mac.zip"], check=True)


def linux(args, work, out):
    [game] = args.game
    for name, built, readme in [
        ("crabomination", game, "linux.txt"),
        ("crabomination_server", args.server, "server.txt"),
    ]:
        if not built:
            continue
        folder = work / name
        folder.mkdir()
        program(built, folder / name)
        texts(folder, readme)
        if name == "crabomination":
            shutil.copy(HERE / "icon.png", folder / "icon.png")
        with tarfile.open(out / f"{name.replace('_', '-')}-linux.tar.gz", "w:gz", compresslevel=9) as tar:

            def nobodys(info):
                info.uid = info.gid = 0
                info.uname = info.gname = "root"
                return info

            tar.add(folder, name, filter=nobodys)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("system", choices=["windows", "mac", "linux"])
    p.add_argument("--game", action="append", required=True)
    p.add_argument("--server")
    p.add_argument("--out", default="downloads", type=Path)
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        globals()[args.system](args, Path(work), args.out.resolve())
    for file in sorted(args.out.iterdir()):
        print(f"{file}: {file.stat().st_size / 1e6:.0f} MB")


if __name__ == "__main__":
    main()
