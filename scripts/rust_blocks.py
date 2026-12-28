"""Where a `{` closes, for the `audit_*.py` readers: every gate that reads the
catalog matches the braces of 38,000 factories, and a loop over characters was
most of its time (40 s of `structural_audit::every_audit_gate_holds`'s 106)."""

import re

BRACE = re.compile(r"[{}]")


def close(src, open_at):
    """Index of the `}` closing the `{` at `open_at`; `len(src)` if none does."""
    depth = 0
    for m in BRACE.finditer(src, open_at):
        depth += 1 if m.group() == "{" else -1
        if depth == 0:
            return m.start()
    return len(src)


def body(src, start):
    """`src` from `start` to the close of the first `{` after it."""
    return src[start : close(src, src.index("{", start)) + 1]
