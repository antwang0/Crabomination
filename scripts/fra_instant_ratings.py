"""Merge matched FRA nonland reratings and compare against the archived GIH data."""
import argparse
import csv
import json
from pathlib import Path

from fra_card_eval import spearman


def read(folder, arm):
    data = {}
    for sample in ("all", "rare", "focus"):
        with (folder/f"{arm}-{sample}"/"set_played.tsv").open() as f:
            for r in csv.DictReader(f, delimiter="\t"):
                # Focus repeats the first swaps. Replace rather than double count.
                if r["name"] not in data or int(r["n"]) >= int(data[r["name"]]["n"]):
                    data[r["name"]] = r
    return data


def compare(folder, cards, one_ply=False):
    if one_ply:
        cards = [c for c in cards if c["types"] == "Instant"]
        def load(arm):
            with (folder/arm/"set_played.tsv").open() as f:
                return {r["name"]: r for r in csv.DictReader(f, delimiter="\t")}
    else:
        def load(arm):
            return read(folder, arm)
    base, trial = map(load, ("base", "trial"))
    expected = {c["name"] for c in cards if c["types"] != "Land"}
    if set(base) != expected or set(trial) != expected:
        raise ValueError("Unmatched set coverage")
    rows = []
    for c in cards:
        if c["name"] not in expected:
            continue
        a, b = base[c["name"]], trial[c["name"]]
        if a["n"] != b["n"] or a["pred_gain"] != b["pred_gain"]:
            raise ValueError(f"Different swaps for {c['name']}")
        before, after = float(a["played_gain"]), float(b["played_gain"])
        rows.append(dict(name=c["name"], types=c["types"], n=int(a["n"]),
                         base_pp=before, trial_pp=after, change_pp=round(after-before, 3),
                         base_half95=a["played_ci"], trial_half95=b["played_ci"],
                         gih_pct=c["gih"], gih_n=c["gih_n"]))
    with (folder/"ratings.tsv").open("w") as out:
        writer = csv.DictWriter(out, fieldnames=rows[0], delimiter="\t")
        writer.writeheader()
        writer.writerows(sorted(rows,key=lambda r: -r["trial_pp"]))
    with (folder/"correlation.tsv").open("w") as out:
        write = csv.writer(out,delimiter="\t").writerow
        write("group pilot n spearman lower95 upper95".split())
        groups = ("Instant","Instant_50","Instant_80") if one_ply else (
            "all","Instant","Instant_100","other","Creature","Sorcery")
        for group in groups:
            sample = [r for r in rows if r["gih_pct"] is not None and
                      (group=="all" or group in r["types"]
                       or (group.startswith("Instant_") and r["types"]=="Instant" and r["n"]>=int(group.split("_")[1]))
                       or (group=="other" and r["types"]!="Instant"))]
            for arm in ("base","trial"):
                rho, n, bounds = spearman([r[arm+"_pp"] for r in sample], [r["gih_pct"] for r in sample])
                write([group,arm,n,*(f"{x:.4f}" for x in (rho,*bounds))])


    with (folder/"correlation.tsv").open() as f:
        rho = [r for r in csv.DictReader(f, delimiter="\t") if r["group"] == "Instant"]
    payload = json.dumps(dict(rows=rows, rho=rho, onePly=one_ply), allow_nan=False).replace("<", r"\u003c")
    template = Path(__file__).with_suffix(".html").read_text()
    (folder/"ratings.html").write_text(template.replace("__DATA__", payload))


if __name__=="__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder",type=Path)
    p.add_argument("--one-ply", action="store_true", help="Compare the dedicated instant-only one-ply runs")
    args = p.parse_args()
    report = Path("tournament_data/fra_pool_report.html").read_text()
    compare(args.folder, json.JSONDecoder().raw_decode(report.split("const DATA = ",1)[1])[0]["cards"], args.one_ply)
