#!/usr/bin/env python3
"""Run every `scripts/audit_*.py` that has a `--gate` and report its exit code.

Each gated script names its input in its docstring as
`target/debug/dump_cards <flags> > /tmp/<file>`; the dump for each distinct
flag set is built once. A script whose docstring names no dump runs with no
input argument. Exits 1 when any gate fails. Gates rot silently otherwise:
nothing runs them, and a concurrent card commit can turn one red.

An `audit_*.py` without a `--gate` is in `REPORT_ONLY` or this fails: seven
that could only pass or fail sat red outside the suite until 2026-12-25. A new
one has a reviewed allowlist and a `--gate`, or is listed with the reason.

    cargo build -p crabomination --bin dump_cards
    python3 scripts/audit_gates.py [--verbose]

`--list-dumps` prints the distinct dump argvs as JSON; `CRAB_GATE_DUMPS=<index>`
(a JSON `{flags: path}` file) reads those dumps instead of running the binary —
the suite's `structural_audit::every_audit_gate_holds` writes them in-process.
"""

import ast
import json
import shlex
from concurrent.futures import ThreadPoolExecutor
import os
import re
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DUMP = os.path.join(ROOT, "target", "debug", "dump_cards")
FLAGS = re.compile(r"dump_cards((?: +--?[\w-]+(?: +\"[^\"]*\"| +'[^']*'| +[^>\s-][^>\s]*)?)*) *>")


# Scripts nothing gates: what they print is a lead to read, not a verdict.
REPORT_ONLY = {
    # Exploratory: rows need a read, and most of them are fine.
    "audit_activated_costs.py", "audit_activation_condition.py", "audit_answer_log.py", "audit_card_names.py",
    "audit_catalog_stats.py", "audit_decision_plumbing.py", "audit_doc_drift.py",
    "audit_dropped_may.py", "audit_effect_oracle.py", "audit_free_grants.py",
    "audit_graveyard_take.py", "audit_intervening_if.py", "audit_invented_trigger_dump.py", "audit_keyword_costs.py",
    "audit_missing_static.py", "audit_mv_thresholds.py", "audit_oracle_verbs.py", "audit_panics.py",
    "audit_pt_thresholds.py", "audit_pt_values.py", "audit_pump_amounts.py", "audit_same_encoding.py", "audit_same_text.py",
    "audit_self_restrictions.py", "audit_static_deficit.py", "audit_target_controller.py", "audit_up_to_one.py",
    "audit_when_you_do.py",
    # Its rows are comments and tests in files under constant edit.
    "audit_cr_citations.py",
    # Clean, or nearly, but a minute or more each: too long for the suite.
    "audit_keyword_drift.py", "audit_printed_body.py", "audit_printed_body_injections.py", "audit_variant_coverage.py",
}

# A dump shorter than this is a broken one, and a gate passes on it: a script
# finds nothing wrong with no cards.
FEWEST_LINES = {'--grep ""': 25_000}
FEWEST_LINES_ANY = 100


def unaccounted():
    """Scripts neither gated nor in `REPORT_ONLY`, and entries that are stale."""
    scripts = {n for n in os.listdir(os.path.join(ROOT, "scripts")) if n.startswith("audit_") and n.endswith(".py")}
    gated = {name for name, _, _ in gated_scripts()}
    return sorted(scripts - {"audit_gates.py"} - gated - REPORT_ONLY), sorted(REPORT_ONLY - (scripts - gated))


def gated_scripts():
    for name in sorted(os.listdir(os.path.join(ROOT, "scripts"))):
        if not (name.startswith("audit_") and name.endswith(".py")) or name == "audit_gates.py":
            continue
        path = os.path.join(ROOT, "scripts", name)
        src = open(path, encoding="utf-8").read()
        if "--gate" not in src:
            continue
        doc = ast.get_docstring(ast.parse(src)) or ""
        m = FLAGS.search(doc)
        yield name, path, (m.group(1).strip() if m else None)


def main():
    verbose = "--verbose" in sys.argv
    scripts = list(gated_scripts())
    if "--list-dumps" in sys.argv:
        flags = sorted({f for _, _, f in scripts if f is not None})
        print(json.dumps({f: ["dump_cards", *shlex.split(f)] for f in flags}))
        return
    index = os.environ.get("CRAB_GATE_DUMPS")
    dumps = json.load(open(index)) if index else {}
    tmp = tempfile.mkdtemp(prefix="crab_gates_")
    for _, _, flags in scripts:
        if flags is not None and flags not in dumps:
            out = os.path.join(tmp, f"dump{len(dumps)}.tsv")
            with open(out, "w") as f:
                subprocess.run(f"{DUMP} {flags}", shell=True, stdout=f, check=True, cwd=ROOT)
            dumps[flags] = out
    short = []
    for flags, path in dumps.items():
        with open(path, encoding="utf-8") as f:
            lines = sum(1 for _ in f)
        if lines < FEWEST_LINES.get(flags, FEWEST_LINES_ANY):
            short.append(f"dump_cards {flags}: {lines} lines")

    def run(item):
        name, path, flags = item
        args = [sys.executable, path] + ([dumps[flags]] if flags is not None else []) + ["--gate"]
        began = time.perf_counter()
        return name, subprocess.run(args, capture_output=True, text=True, cwd=ROOT), time.perf_counter() - began

    failed = short
    unlisted, stale = unaccounted()
    failed += [f"{name}: no --gate and not in REPORT_ONLY" for name in unlisted]
    failed += [f"{name}: in REPORT_ONLY, but gated or gone" for name in stale]
    for what in failed:
        print(f"FAIL {what}")
    with ThreadPoolExecutor(max_workers=4) as pool:
        for name, r, took in pool.map(run, scripts):
            tail = (r.stdout + r.stderr).strip().splitlines()[-1:] or [""]
            print(f"{'FAIL' if r.returncode else 'ok  '} {name:40} {took:5.1f}s {tail[0][:90]}")
            if r.returncode:
                failed.append(name)
                if verbose:
                    print(r.stdout[-2000:], r.stderr[-2000:])
    print(f"# {len(failed)} failing gate(s): {'; '.join(failed)}", file=sys.stderr)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
