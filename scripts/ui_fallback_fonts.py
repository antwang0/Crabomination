"""Build the client's text font and its symbol fallback fonts.

The text font is Inter Medium cut down to what a player can meet: the letters
of `TEXT_RANGES` and every symbol a client string literal uses that Inter
draws. Beside it goes Inter Bold with the characters of a number and nothing
else, for P/T, life and damage. The fallbacks hold the symbols it lacks, each subset out of the first
Noto font that has it.

Bevy's text stack (parley + fontique) only falls back to fonts it has been
handed, so a symbol in neither renders as a box. The client registers these subsets as
fontique fallbacks (`theme::register_symbol_fallbacks`), and
`theme::tests::every_ui_symbol_has_a_glyph` fails when a new symbol lands in
the source without one — rerun this script then.

Sources, first match wins (all SIL OFL 1.1; `OFL.txt` ships beside them):
  Noto Sans Symbols 2, Noto Sans Symbols, Noto Sans Math — geometric shapes,
      dingbats, arrows, box drawing (Arch: `noto-fonts`, /usr/share/fonts/noto)
  Noto Emoji — monochrome pictographs, so they tint with the text colour like
      every other glyph (https://github.com/google/fonts/tree/main/ofl/notoemoji;
      the variable font, instanced here at weight 400)
  Inter — the npm package `inter-ui`, `web/Inter-Medium.woff2` and
      `web/Inter-Bold.woff2` (needs `brotli` to read); its license ships as `Inter-OFL.txt`

Usage:
    pip install fonttools brotli
    python scripts/ui_fallback_fonts.py --text inter-ui/web   # the two Inter files only
    python scripts/ui_fallback_fonts.py --emoji NotoEmoji[wght].ttf [--noto-dir DIR]
    python scripts/ui_fallback_fonts.py --list      # what is missing, and from where
    python scripts/ui_fallback_fonts.py --only NotoSansMath   # rewrite one subset

`--only STEM[,STEM]` rewrites just those subsets and leaves the others as
they are, so a symbol a Noto font covers can land without the Noto Emoji
source (`noto-fonts` ships only the colour emoji font). Emoji is the last
source, so leaving it out never moves a symbol between the others.
(`uv run --with fonttools python scripts/ui_fallback_fonts.py ...` when
fontTools isn't installed.)
"""
import argparse
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

REPO = Path(__file__).resolve().parent.parent
CLIENT_SRC = REPO / "crabomination_client" / "src"
ASSETS = REPO / "crabomination_client" / "assets" / "fonts"
UI_FONT = ASSETS / "Inter-Medium.subset.ttf"
NUMBER_FONT = ASSETS / "Inter-Bold.numbers.ttf"
NUMBER_CHARS = "0123456789+-\u2212/\u00d7.,X"
OUT_DIR = ASSETS / "fallback"

# (output stem, file name under --noto-dir, or None for --emoji). Order is
# the fallback order the client registers.
SOURCES = [
    ("NotoSansSymbols2", "NotoSansSymbols2-Regular.ttf"),
    ("NotoSansSymbols", "NotoSansSymbols-Regular.ttf"),
    ("NotoSansMath", "NotoSansMath-Regular.ttf"),
    ("NotoEmoji", None),
]

# The letters the text font keeps, for card names, player names and chat:
# Latin with its accents, Greek, Cyrillic, and punctuation.
TEXT_RANGES = [
    (0x20, 0x7E), (0xA0, 0x24F), (0x2B0, 0x2FF), (0x300, 0x33F), (0x370, 0x3FF), (0x400, 0x45F), (0x490, 0x491),
    (0x1E00, 0x1EFF), (0x2010, 0x205F), (0x2070, 0x209F), (0x20A0, 0x20BF), (0x2113, 0x2122), (0x2150, 0x215F),
]
# Kerning and accents, even-width digits for numbers that change in place,
# and punctuation that sits right beside capitals.
TEXT_FEATURES = ["kern", "mark", "mkmk", "ccmp", "locl", "calt", "case", "tnum"]

STRING = re.compile(r'"(?:[^"\\]|\\.)*"')
ESCAPE = re.compile(r"\\u\{([0-9a-fA-F]+)\}")


def used_symbols():
    """Non-ASCII characters in string literals of the client's source, as they
    are or as `\\u{25c0}`, comments skipped. Variation selectors are
    formatting, not glyphs."""
    chars = set()
    for path in CLIENT_SRC.rglob("*.rs"):
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.lstrip().startswith("//"):
                continue
            for lit in STRING.findall(line):
                lit = ESCAPE.sub(lambda m: chr(int(m[1], 16)), lit)
                chars.update(c for c in lit if ord(c) > 127 and not 0xFE00 <= ord(c) <= 0xFE0F)
    return chars


def cmap(font):
    return set(font.getBestCmap())


def even_width_digits_only(font):
    """Inter's `tnum` widens the hyphen, the colon and the like too, which
    reads as gaps in running text. The client asks for it everywhere, so it is
    cut down to the digits."""
    digits = {font.getBestCmap()[ord(d)] for d in "0123456789"}
    gsub = font["GSUB"].table
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag != "tnum":
            continue
        for index in record.Feature.LookupListIndex:
            for table in gsub.LookupList.Lookup[index].SubTable:
                table = getattr(table, "ExtSubTable", table)
                table.mapping = {k: v for k, v in table.mapping.items() if k in digits}


def write_inter(source, out, unicodes):
    font = TTFont(source)
    font.flavor = None
    even_width_digits_only(font)
    opts = subset.Options()
    opts.layout_features = TEXT_FEATURES
    opts.name_IDs = ["*"]
    opts.hinting = False
    opts.notdef_outline = True
    sub = subset.Subsetter(opts)
    sub.populate(unicodes=unicodes)
    sub.subset(font)
    font.save(out)
    print(f"wrote {out.relative_to(REPO)} ({out.stat().st_size} bytes, {len(cmap(font))} characters)")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--text", help="folder with Inter Medium and Bold; rewrites those two and nothing else")
    ap.add_argument("--noto-dir", default="/usr/share/fonts/noto")
    ap.add_argument("--emoji", help="Noto Emoji variable font (NotoEmoji[wght].ttf)")
    ap.add_argument("--list", action="store_true", help="report only; write nothing")
    ap.add_argument("--only", help="comma-separated subset stems to rewrite; the rest are kept")
    args = ap.parse_args()
    if args.text:
        letters = {c for lo, hi in TEXT_RANGES for c in range(lo, hi + 1)}
        write_inter(Path(args.text) / "Inter-Medium.woff2", UI_FONT, letters | {ord(c) for c in used_symbols()})
        write_inter(Path(args.text) / "Inter-Bold.woff2", NUMBER_FONT, {ord(c) for c in NUMBER_CHARS})
        return 0
    only = set(args.only.split(",")) if args.only else None

    have = cmap(TTFont(UI_FONT))
    missing = sorted(c for c in used_symbols() if ord(c) not in have)
    fonts = {}
    for stem, name in SOURCES:
        if name is None and not args.emoji:
            continue
        path = Path(args.emoji) if name is None else Path(args.noto_dir) / name
        font = TTFont(path)
        if name is None and "fvar" in font:
            font = instancer.instantiateVariableFont(font, {"wght": 400})
        fonts[stem] = font

    assigned = {stem: [] for stem in fonts}
    unmatched = []
    for c in missing:
        stem = next((s for s, f in fonts.items() if ord(c) in cmap(f)), None)
        (assigned[stem] if stem else unmatched).append(c)
    for stem, chars in assigned.items():
        print(f"{stem:18} {len(chars):3}  {''.join(chars)}")
    if unmatched:
        print(f"NO SOURCE          {len(unmatched):3}  {''.join(unmatched)}  (change the literal or add a source)")
    if args.list:
        return 0 if not unmatched else 1
    if only is not None:
        unknown = only - set(fonts)
        if unknown:
            sys.exit(f"--only: no source loaded for {', '.join(sorted(unknown))}")
    elif not args.emoji:
        sys.exit("--emoji is required to write the fonts (the pictographs come from it)")

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for old in OUT_DIR.glob("*.ttf"):
        if only is None or old.name.split(".")[0] in only:
            old.unlink()
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    for stem, chars in assigned.items():
        if not chars or (only is not None and stem not in only):
            continue
        sub = subset.Subsetter(opts)
        sub.populate(unicodes=[ord(c) for c in chars])
        font = fonts[stem]
        sub.subset(font)
        out = OUT_DIR / f"{stem}.subset.ttf"
        font.save(out)
        print(f"wrote {out.relative_to(REPO)} ({out.stat().st_size} bytes)")
    if only is not None:
        return 0
    return 0 if not unmatched else 1


if __name__ == "__main__":
    sys.exit(main())
