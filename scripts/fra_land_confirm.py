"""Generate extra deals for land decisions that gained >=25 pp on both halves."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
from fra_replay import index, score, verify


def replay(deck, prefix, out):
    # The gauntlet stores salt ^ 2 in the trace filename. At opponent
    # index zero its salt multiplier is odd and invertible modulo 2^64.
    seed = ((int(prefix, 16) ^ 2) * pow(0x9E3779B97F4A7C15, -1, 2**64)) % 2**64
    out.mkdir(parents=True)
    env = dict(os.environ, RUST_MIN_STACK="268435456", CRAB_NET="nets/fra-v9-s43.safetensors",
               CRAB_TRACE_NAMES="1", CRAB_GY_AUDIT="1", CRAB_LAND_AUDIT="1",
               CRAB_DUMP_TRACES=str(out), CRAB_GY_BRANCHES="76")
    env.pop("CRAB_GY_THEORIX_MAX", None)
    subprocess.run(["target/release-fast/fra_card_eval", "--gauntlet", deck,
                    "--pilot", "net67-fixes", "--field-mix", "sealed17",
                    "--field", "1", "--pairs", "1", "--threads", "1", "--seed", str(seed)],
                   env=env, check=True)


def jobs(raw, out):
    tournament = Path("tournament_data")
    colours = tournament / "diagnostics/colours"
    for folder in sorted((raw / "land/train").iterdir()):
        name = folder.name
        deck = next(p / (name + ".txt") for p in (tournament / "fra_round2", colours, colours / "all")
                    if (p / (name + ".txt")).is_file())
        orig, copies = index(folder/"original"), index(folder/"replay")
        prefixes = set()
        for game, path in sorted(copies.items()):
            prefix, pair, _ = game.split("_")
            if pair != "0":
                raise ValueError("Expected pair-zero trace key")
            for _, b, _ in verify(orig[game], path, land=True):
                if any("X" in a["results"] for a in b["arms"]):
                    continue
                _, screen, test, _ = score(b["arms"])
                if min(screen, test) >= .25:
                    prefixes.add(prefix)
        for prefix in sorted(prefixes):
            dest = out / name / prefix
            if not dest.exists():
                yield deck, prefix, dest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    with ThreadPoolExecutor(max_workers=6) as pool:
        list(pool.map(lambda job: replay(*job), jobs(args.raw, args.out)))
