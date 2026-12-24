import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np

from fra_ply_study import bootstrap, field, label, result, attribution
from fra_instant_ratings import compare


class PairedStudy(unittest.TestCase):
    def test_paired_spread_uses_differences(self):
        a = np.array([0., 50., 50., 0.])
        self.assertEqual(result(a, a + 50), [25, 75, 50, 0])

    def test_reject_shifted_and_incomplete_pairs(self):
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            header = "opponent\ta.txt wins\ta.txt losses\n"
            (d/"a.tsv").write_text(header+"WB\t2\t0\nUG\t1\t1\n")
            for body in ("UG\t1\t1\nWB\t2\t0\n", "WB\t1\t0\nUG\t1\t1\n"):
                (d/"b.tsv").write_text(header+body)
                with self.assertRaises(ValueError):
                    field(d, ["a","b"], ["a"])

    def test_change_label_keeps_commas_in_card_names(self):
        self.assertEqual(label("CastSpell { ... } [1=Tinybones, Pocket Nuisance, 2=Rat]"),
                         "CastSpell Tinybones, Pocket Nuisance")
        self.assertEqual(label("SubmitDecision(Target(Some(...)))"), "prompt Target")

    def test_confirmation_is_relative_to_combat_on_the_same_opponents(self):
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            for name in ("base", "attack", "block", "combat", "instant", "combined"):
                wins = 2 if name == "combined" else 1
                (d/f"{name}.tsv").write_text(
                    "opponent\tivan_ub.txt wins\tivan_ub.txt losses\n"
                    + f"WB\t{wins}\t{2-wins}\nUG\t{wins}\t{2-wins}\n")
            attribution(d, confirm=True)
            with (d/"effects.tsv").open() as f:
                rows = list(csv.DictReader(f, delimiter="\t"))
            row = next(r for r in rows if r["reference"] == "combat")
            self.assertEqual((row["pilot"], float(row["delta_pp"])), ("combined", 50.))

    def test_identical_ratings_with_ties(self):
        cards = [dict(name=str(i), types="Instant", gih=51+i, gih_n=501) for i in range(20)]
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            for arm in ("base","trial"):
                (d/arm).mkdir()
                with (d/arm/"set_played.tsv").open("w") as f:
                    write = csv.writer(f,delimiter="\t").writerow
                    write("name n pred_gain played_gain played_ci".split())
                    for i in range(20):
                        write([i,80,i,i//2,2.5])
            compare(d, cards, True)
            bootstrap(d)
            self.assertTrue((d/"paired-bootstrap.tsv").read_text().endswith("0.0000\t0.0000\n"))
            self.assertIn('"onePly": true', (d/"ratings.html").read_text())
