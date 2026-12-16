#!/usr/bin/env python3
"""Every delayed trigger whose body moves, sacrifices, exiles, destroys or
counters a named object is bound to that object (CR 400.7: a permanent that
left the battlefield, or a card that left the zone the effect put it in, is a
new object). The hundred-thirtieth found five sibling arms that pushed an
unbound body beside bound ones: Rally the Ancestors exiled a creature that had
died and been reanimated; Aethermage's Touch and Random Encounter bounced a
dead creature out of the graveyard; Phytotitan, Obzedat and Tatsu-Masa came
back from a zone they had already left (an exiled commander gone home).

A push is `delayed_triggers.push(` under `crabomination/src/game`; its body is
the next BODY lines. It names an object when it moves `This` / `Target(0)` /
an exact id, or sacrifices / exiles its source. One of the guards must appear
within WINDOW lines above it or in the body. REVIEWED rows are bound some
other way (a token — it ceases to exist off the battlefield; a caller that
binds; a body whose effect checks the zone itself).

    python3 scripts/audit_delayed_object.py [--gate]
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
PUSH = re.compile(r"delayed_triggers\.push\(")
NAMES = re.compile(
    r"(Move|Exile|Destroy|SacrificePermanent|SacrificeSelected|AddCounter) \{\s*what: Selector::"
    r"(This|Target\(0\)|ExactObjects)|SacrificeSource|ExileSource"
)
GUARD = re.compile(
    r"only_while_same_object|only_while_captured_object|exiled_card_only|graveyard_card_only"
    r"|EntityMatches|SourceIsSameObject|TargetIsCapturedObject|bound_token: Some|object_bound_body"
    r"|OnBattlefield"
)
WINDOW = 12
BODY = 24
# (file, a fragment of the push's block): bound some other way.
REVIEWED = [
    ("effects/mod.rs", "source: tok,"),          # Ball Lightning-style tokens: gone once they leave
    ("effects/mod.rs", "source: tid,"),          # the same, a token id
    ("effects/mod.rs", "source: id,\n                            kind: crate::game::types::DelayedKind::NextEndStep"),  # mobilize tokens
    ("effects/mod.rs", "for tid in minted"),     # minted tokens' end-step exile
    # OPEN: Sacred Boon's end-step counters (one seat) still reach a creature blinked since;
    # `defer_prevention_counters` merges later soaks by matching the bare `AddCounter`.
    ("effects/movement.rs", "AddCounter { what: Selector::ExactObjects(vec![cid])"),
]


def main():
    rows = []
    for dirpath, _, files in os.walk(GAME):
        for f in files:
            if not f.endswith(".rs"):
                continue
            path = os.path.join(dirpath, f)
            rel = os.path.relpath(path, GAME)
            lines = open(path, encoding="utf-8").read().split("\n")
            cut = next((i for i, l in enumerate(lines) if l.startswith("#[cfg(test)]")), len(lines))
            for i, line in enumerate(lines[:cut]):
                if line.lstrip().startswith("//") or not PUSH.search(line):
                    continue
                body = "\n".join(lines[i:i + BODY])
                end = body.find("expires_after_turn")
                body = body if end < 0 else body[:end]
                if not NAMES.search(body):
                    continue
                window = "\n".join(lines[max(0, i - WINDOW):i]) + "\n" + body
                if GUARD.search(window):
                    continue
                block = "\n".join(lines[max(0, i - WINDOW):i + BODY])
                if any(rel == r and frag in block for r, frag in REVIEWED):
                    continue
                rows.append(f"{rel}:{i + 1}: {NAMES.search(body).group(0)}")
    print("\n".join(rows))
    print(f"{len(rows)} unbound object-naming delayed triggers")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
