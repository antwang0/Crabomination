"""The printed name in a card factory's source body, for the `audit_*.py` readers.

The first `name: "…"` in a body is often a token's or a back face's, and a card
built through `..legend("Name", …)` has none: `audit_player_static_target.py`
judged Balefang by its Baneslayer Angel token, and three readers never saw a
helper-built card at all (2026-12-22). The factory's own identifier settles it.
"""

import re
import unicodedata

LITERAL = re.compile(r'"((?:[^"\\\n]|\\.)*)"')


def slug(name):
    folded = "".join(c for c in unicodedata.normalize("NFKD", name) if not unicodedata.combining(c))
    folded = folded.replace("\\", "").lower()
    return {re.sub(r"[^a-z0-9]+", "_", folded.replace("'", r)).strip("_") for r in ("", "_")}


def match(ident, body, *fallbacks):
    """A match whose `group(1)` is the string spelling `ident`, else the first
    of `fallbacks` (patterns) that hits, else `None`."""
    for m in LITERAL.finditer(body):
        if ident in slug(m.group(1)):
            return m
    return next((m for m in (f.search(body) for f in fallbacks) if m), None)


def oracle(card):
    """Every face's rules text: a multi-face card keeps it under `card_faces`
    and has no top-level `oracle_text` (2,700 of the cache's cards)."""
    if not isinstance(card, dict):
        return ""
    return card.get("oracle_text") or "\n".join(f.get("oracle_text") or "" for f in card.get("card_faces") or [])
