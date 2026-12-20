import csv
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from fra_instant import fit, read, select, summarize, trial
from fra_instant_ratings import read as ratings


def example(v):
    x = [0.]*36
    x[0] = 1.
    a = dict(x=x, action="CastSpell", hold=False, results=[.5]*4, used=4)
    b = dict(x=x.copy(), action="PassPriority", hold=True, results=[v]*4, used=1)
    b["x"][5:8] = [-1.,1.,1.]
    b["x"][10] = v
    return dict(name="Unsummon", game=4, seat=0, kind="cast", arms=[a,b])


class Instant(unittest.TestCase):
    def test_replay_selection_uses_no_outcomes(self):
        model = fit([example(0)]*40+[example(1)]*10)
        good = example(1)
        self.assertEqual(select(model,good),1)
        self.assertEqual(select(model,example(0)),0)
        good["arms"][1]["results"] = [0.]*4
        self.assertEqual(select(model,good),1)

    def test_no_partial_or_misaligned_comparisons(self):
        with TemporaryDirectory() as tmp:
            p = Path(tmp)/"rows"
            for results in ([0.]*3, [0.,.5,1.,-1.]):
                row = example(1)
                row["arms"][1]["results"] = results
                p.write_text(json.dumps(row))
                with self.assertRaises(ValueError):
                    read(p)

    def test_holding_and_later_use_are_distinct(self):
        rows = [example(0),example(1)]
        stream = io.StringIO()
        summarize(rows,fit(rows),csv.writer(stream))
        total = next(csv.DictReader(io.StringIO(stream.getvalue())))
        self.assertEqual(float(total["later_cast_pct"]),25.)
        self.assertEqual(float(total["hold_delta_pp"]),0.)

    def test_overlapping_swaps_are_not_pooled(self):
        with TemporaryDirectory() as tmp:
            for part, n in (("all",48),("focus",160),("rare",3)):
                d = Path(tmp)/f"test-{part}"
                d.mkdir()
                (d/"set_played.tsv").write_text(f"name\tn\nA\t{n}\n")
            self.assertEqual(ratings(Path(tmp),"test")["A"]["n"],"160")

    def test_swap_change_is_paired_with_original_deck(self):
        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for arm in ("base", "trial"):
                with (folder/f"swaps-{arm}.tsv").open("w") as stream:
                    write = csv.writer(stream, delimiter="\t").writerow
                    write(["opponent"]+[f"{name}.txt {stat}" for name in "abcdef"
                                       for stat in ("wins", "losses")])
                    for opp in ("UB", "WB"):
                        choice = [2,0] if arm == "trial" else [1,1]
                        write([opp]+[1,1]*3+choice+[1,1]*2)
            trial(folder, swaps=True)
            with (folder/"swaps.tsv").open() as stream:
                first, second, third = csv.DictReader(stream, delimiter="\t")
            self.assertEqual((first["list"], first["swap"]), ("a","d"))
            self.assertEqual(float(first["change_pp"]), 50.)
            self.assertEqual(float(second["change_pp"]), 0.)
            self.assertEqual(float(third["change_pp"]), 0.)
