#!/usr/bin/env python3
"""Write the licenses of everything a download is made of.

    python3 packaging/licenses.py LICENSES.txt

Most of the libraries' licenses ask that their notice goes along with a copy of
the program. This reads them from the sources cargo built from, one entry per
text with the libraries it covers, and adds the fonts'.
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROGRAMS = ("crabomination_client", "crabomination_server")
FONTS = {
    "Inter": "Inter-OFL.txt",
    "Unbounded": "Unbounded-OFL.txt",
    "Noto (symbols)": "fallback/OFL.txt",
}
NOTICE = re.compile(r"^(li[cs]en[cs]e|copying|notice|copyright|unlicense)", re.I)


def libraries():
    """Every library either program is built with, on any system."""
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked"],
            cwd=ROOT, check=True, stdout=subprocess.PIPE,
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] in PROGRAMS]
    seen = set(todo)
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            # Tools for tests and build scripts aren't in the program.
            if dep["pkg"] not in seen and any(k["kind"] is None for k in dep["dep_kinds"]):
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    return sorted((packages[i] for i in seen if packages[i]["source"]), key=lambda p: (p["name"], p["version"]))


def main(out):
    texts, bare = defaultdict(list), []
    for p in libraries():
        name = f"{p['name']} {p['version']}"
        folder = Path(p["manifest_path"]).parent
        files = [f for f in sorted(folder.iterdir()) if f.is_file() and NOTICE.match(f.name)]
        if not files and p.get("license_file"):
            files = [folder / p["license_file"]]
        if not files:
            by = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p["authors"])
            bare.append(f"{name}: {p['license']}" + (f" ({by})" if by else ""))
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            texts[text].append(name)
    for name, file in FONTS.items():
        text = (ROOT / "crabomination_client/assets/fonts" / file).read_text(encoding="utf-8").strip()
        texts[text].append(f"the font {name}")
    line = "=" * 78
    parts = [
        "Crabomination is made with the libraries and fonts below, and with Rust's\n"
        "standard library (https://github.com/rust-lang/rust, MIT or Apache-2.0).\n"
    ]
    for text, names in sorted(texts.items(), key=lambda t: (-len(t[1]), t[1])):
        parts.append(f"{line}\n{', '.join(dict.fromkeys(names))}\n{line}\n\n{text}\n")
    if bare:
        parts.append(f"{line}\nThese name a license, and come without its text\n{line}\n\n" + "\n".join(bare) + "\n")
    Path(out).write_text("\n".join(parts), encoding="utf-8")
    print(f"{out}: {len(texts)} texts, {len(bare)} libraries without one")


if __name__ == "__main__":
    main(sys.argv[1])
