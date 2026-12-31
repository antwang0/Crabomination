#!/usr/bin/env python3
"""What a card did against what it prints: the numbers of `meta_sweep told` checked against the text.

    meta_sweep told > told.tsv                  (a minute at opt-level 1)
    scripts/told_rows.py told.tsv [--ev self] [--show REGEX] [--all] [--names FILE]
    scripts/told_rows.py told.tsv --sides       targets that say whose side the seat is on: a gift to
                                                an opponent, a harm to its own (~40 cards, 2026-12-27)
    EV=worn meta_sweep told > worn.tsv; scripts/told_rows.py worn.tsv --worn
                                                an Aura or Equipment on a 2/2: the bonus and the keywords, to
                                                the number (1,091 agree, 2026-12-27; what is left is conditional)
    scripts/told_rows.py told.tsv --players     a player target that is hurt and the seat itself, or helped and
                                                an opponent

A spell (`self`), an entry (`etb`) or an ability (`act0`..) was run on one board, every optional part taken, X = 2; a row is a
number, a token, a keyword or a move the text names and the run doesn't show. A lead, not a bug: a target may have died of it.
"""
import argparse, collections, json, pathlib, re

ROOT = pathlib.Path(__file__).resolve().parent.parent
NUM = {w: i for i, w in enumerate("zero one two three four five six seven eight nine ten eleven twelve thirteen".split())} | {"a": 1, "an": 1, "x": 2}
KW = "flying|first strike|double strike|deathtouch|haste|hexproof|indestructible|lifelink|menace|reach|trample|vigilance|shroud|fear|intimidate|infect|wither|horsemanship|shadow|skulk|defender|flash"
n = lambda w: NUM.get(w.lower(), int(w) if w.isdigit() else None)


def body(name, card, ev):
    """The clause that ran."""
    text = re.sub(r"\([^)]*\)", "", card.get("oracle_text") or "\n".join(f.get("oracle_text") or "" for f in card.get("card_faces") or [] if isinstance(f, dict)))
    lines = [l.strip() for l in text.replace("−", "-").split("\n") if l.strip()]
    if ev == "self":
        return "\n".join(l for l in lines if not re.match(r"(this spell costs|kicker|flashback|cast this spell|as an additional)", l, re.I))
    if ev == "etb":
        return "\n".join(l for l in lines if re.match(r"(?:[\w' ]+ — )?when(ever)? .{0,60}\benters", l, re.I))
    acts = [l for l in lines if re.match(r'[^"•.]{1,120}: ', l) or re.match(r"equip|cycling|crew", l, re.I)]
    acts = [l for l in acts if not re.match(r"cycling|equip|crew", l, re.I)]
    i = int(ev[3:])
    return acts[i] if i < len(acts) else ""


def check(t, did):
    """The clauses of `t` that `did` doesn't show."""
    out = []
    life = lambda p: [int(m) for m in re.findall(rf"\bp{p} life ([+-]\d+)", did)]
    flat = t.lower()
    loose = re.search(r"\bif\b|\bunless\b|for each|where x|equal to|choose|instead|may|half|twice|would|roll|flip|divided", flat)
    for m in re.finditer(r"you gain (\w+) life", flat):
        k = n(m[1])
        if k and not loose and life(0) != [k]:
            out.append(f"gain {k}: {life(0)}")
    for m in re.finditer(r"(each opponent|target player|target opponent|that player) loses (\w+) life", flat):
        k = n(m[2])
        got = [v for p in (1, 2, 3, 0) for v in life(p)]
        if k and not loose and -k not in got:
            out.append(f"lose {k}: {got}")
    for m in re.finditer(r"create (\w+) (?:tapped )?(?:legendary )?(\d+)/(\d+) ([^.]*?)tokens?", flat):
        k = n(m[1])
        made = len(re.findall(r"NEW \*", did))
        if k and not loose and made < k:
            out.append(f"{k} tokens: {made}")
    for m in re.finditer(r"\bgets? ([+-]\w+)/([+-]\w+)(?: and gains? ([^.]*?))? until end of turn", flat):
        if loose or "x" in m[1] + m[2]:
            continue
        dp, dt = int(m[1]), int(m[2])
        ok = any(int(c) - int(a) == dp and int(d) - int(b) == dt for a, b, c, d in re.findall(r"(-?\d+)/(-?\d+) -> (-?\d+)/(-?\d+)", did))
        if not ok and "GONE" not in did and (dp or dt):
            out.append(f"pump {m[1]}/{m[2]}")
    for m in re.finditer(r"draws? (\w+) cards?", flat):
        k = n(m[1])
        drawn = len(re.findall(r"CARD [^;]*? p\d lib to p\d (?:hand|gy|lib)", did)) + len(re.findall(r"CARD [^;]*? p\d lib to exile", did))
        if k and not loose and drawn < k:
            out.append(f"draw {k}: {drawn}")
    if "destroy" in flat and not loose and "GONE" not in did and "until end of turn" not in flat:
        out.append("destroys nothing")
    if re.search(r"\bexile (target|all|each)", flat) and not loose and "exile" not in did.replace("AT ", ""):
        out.append("exiles nothing")
    if re.search(r"return (target|all|each)", flat) and not loose and not re.search(r"to p\d hand|to p\d lib|NEW ", did):
        out.append("returns nothing")
    for m in re.finditer(r"(\w+) \+1/\+1 counters?", flat):
        k = n(m[1])
        if k and not loose and "PlusOnePlusOne" not in did:
            out.append("no +1/+1 counter")
    if not loose:
        gained = re.findall(r"gains? ([^.\"]*?) until end of turn", flat)
        for g in gained:
            for w in re.findall(KW, g):
                if w.replace(" ", "") not in did.lower():
                    out.append(f"no {w}")
    if did == "NOTHING":
        out.append("NOTHING")
    return out


GOOD = "Flying Lifelink Deathtouch Indestructible Hexproof Trample Haste DoubleStrike FirstStrike Protection Vigilance Menace".split()
BAD = "CantBlock CantAttack Defender Goad".split()


def sides(did):
    """Targets on the wrong side of the table."""
    aim = re.match(r"AT ([^;]*)", did)
    if not aim:
        return []
    out = []
    for who, name, change in re.findall(r"(p\d) ([^:;]*?): ([^;]*)", did):
        if f"{who} {name}" not in aim[1]:
            continue
        before, after = change.split("->")[0], change.split("->")[-1]
        pt = re.search(r"(-?\d+)/(-?\d+) -> (-?\d+)/(-?\d+)", change)
        worth = sum(int(pt[i + 2]) - int(pt[i]) for i in (1, 2)) if pt else 0
        worth += sum(w in after and w not in before for w in GOOD) - 2 * sum(w in after and w not in before for w in BAD)
        worth += bool(re.search("PlusOnePlusOne|Shield", change)) - 2 * bool(re.search("MinusOne|Stun", change))
        if who != "p0" and worth > 0:
            out.append(f"helps {who} {name}")
        if who == "p0" and worth < 0:
            out.append(f"hurts its own {name}")
    for who, name, to in re.findall(r"GONE (p\d) ([^;]*?) to ([^;]*)", did):
        if who == "p0" and f"p0 {name}" in aim[1] and "hand" not in to:
            out.append(f"loses its own {name}")
    return out


def worn(t, did):
    """What an Aura or Equipment prints for its host and the host doesn't show."""
    t = re.sub(r'\([^)]*\)|"[^"]*"', "", t)
    if re.search(r"(equipped|enchanted) [^.\n]*(for each|where|equal|base power)|as long as|unless", t, re.I):
        return []
    clauses = re.findall(r"(?:^|\. |, )(?:Equipped|Enchanted) (?:creature|permanent) ((?:gets?|has|is)\b[^.\n]*)", t, re.I | re.M)
    clauses = [c for c in clauses if "until" not in c]
    if not clauses:
        return []
    row = re.search(r"Grizzly Bears: ([^;]*)", did)
    row = row[1] if row else ""
    pt = re.search(r"(-?\d+)/(-?\d+) -> (-?\d+)/(-?\d+)", row)
    got = tuple(int(pt[i + 2]) - int(pt[i]) for i in (1, 2)) if pt else (0, 0)
    pumps = [(int(a), int(b)) for c in clauses for a, b in re.findall(r"([+-]\d+)/([+-]\d+)", c)]
    want = tuple(sum(p[i] for p in pumps) for i in (0, 1)) if pumps else (0, 0)
    out = [] if want == got else [f"bonus {want}: {got}"]
    named = [k for c in clauses for k in re.findall(rf"\b(?:{KW})\b", c) if "lose" not in c]
    return out + [f"no {k}" for k in named if k.replace(" ", "") not in row.lower()]


def players(did):
    """Player targets on the wrong side of the table."""
    aim = re.match(r"AT ([^;]*)", did)
    out = []
    for q in re.findall(r"\bp(\d)(?=,| \||$)", aim[1].strip()) if aim else []:
        if q == "0" and re.search(r"p0 life -|p0 lib to p0 gy", did):
            out.append("hurts itself")
        if q != "0" and re.search(rf"p{q} life \+|p{q} lib to p{q} hand", did):
            out.append(f"helps p{q}")
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tsv")
    ap.add_argument("--ev")
    ap.add_argument("--show")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--names")
    ap.add_argument("--sides", action="store_true")
    ap.add_argument("--worn", action="store_true")
    ap.add_argument("--players", action="store_true")
    a = ap.parse_args()
    cache = json.loads((ROOT / "scripts/.scryfall_cache.json").read_text())
    names = set(pathlib.Path(a.names).read_text().split("\n")) if a.names else None
    kinds = collections.Counter()
    for line in open(a.tsv):
        name, ev, did = line.rstrip("\n").split("\t", 2)
        if a.ev and ev != a.ev or names and name not in names or not isinstance(cache.get(name), dict):
            continue
        whole = a.sides or a.worn or a.players
        t = body(name, cache[name], ev) if not whole else cache[name].get("oracle_text") or "-"
        if not t:
            continue
        bad = sides(did) if a.sides else worn(t, did) if a.worn else players(did) if a.players else check(t, did)
        if (bad or a.all) and (not a.show or re.search(a.show, " | ".join(bad))):
            kinds.update(b.split(":")[0].split(" ")[0] for b in bad)
            print(f"# {name} [{ev}] {' | '.join(bad)}\n  {t.replace(chr(10), ' / ')}\n  => {did[:600]}")
    print(kinds)


if __name__ == "__main__":
    main()
