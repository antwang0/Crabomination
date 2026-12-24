from collections import Counter
import csv
from fra_colours import variants
import json
from math import comb
from pathlib import Path
import tempfile
import unittest

from fra_graveyard import summarise
from fra_replay import score, verify, label
from fra_mana import chance, choose, cost, payable, splits


class Mana(unittest.TestCase):
    def test_first_land(self):
        self.assertAlmostEqual(chance(1, ("W",), ("Plains",), (9,)), 1 - comb(30, 6) / comb(39, 6))
        self.assertEqual(chance(1, ("G",), ("Transformative Commons",), (2,)), 0)

    def test_dual_cannot_pay_two_pips(self):
        names = ["Vigorbloom Annex", "Swamp"]
        self.assertFalse(payable(("G", "W"), names, 1))
        self.assertTrue(payable(("B/G", "W"), names, 1))

    def test_last_draw_tapped(self):
        # Exactly one dual and one basic in the whole deck. Both must be
        # seen by turn two, with the dual in the first six of seven slots.
        self.assertAlmostEqual(chance(2, ("G", "W"), ("Plains", "Vigorbloom Annex"), (1, 1)),
                               6/39 * 6/38)

    def test_late_tapped_source(self):
        # With a turn to spare, one tapped land can be used if in the first six.
        self.assertAlmostEqual(chance(1, ("G",), ("Formidable Commons",), (1,), 1), 6/39)
        self.assertEqual(chance(2, ("G", "G"), ("Forest", "Island"), (1, 15), 2), 0)
        self.assertEqual(chance(2, ("B", "G"), ("Formidable Commons", "Island"), (1, 15)), 0)
        self.assertGreater(chance(2, ("BG", "B"), ("Forest", "Swamp"), (1, 1)), 0)

    def test_mana_only_and_single_splash(self):
        pool = Counter({"main": 12, "other": 12, "early": 1, "late": 1, "double": 1,
                        "hybrid": 1, "Vigorbloom Annex": 1})
        base = Counter({"main": 12, "other": 12, "Plains": 8, "Swamp": 8})
        costs = dict(main=cost("{W}"), other=cost("{B}"), early=cost("{G}"),
                     late=cost("{3}{G}"), double=cost("{2}{G}{G}"), hybrid=cost("{3}{W/G}"))
        ratings = dict(main=1, other=2, early=10, double=9, hybrid=8, late=7)
        results = list(variants(base, pool, costs, ratings, "G"))
        self.assertEqual([name for name, _, _ in results], ["pair", "add1", "add3"])
        splash = results[1][2]
        self.assertEqual(splash["late"], 1)
        self.assertEqual(splash["main"], 11)
        self.assertGreater(splash["Forest"] + splash["Vigorbloom Annex"], 0)
        for _, _, deck in results:
            self.assertEqual(deck.total(), 40)
            self.assertLessEqual(deck["Vigorbloom Annex"], 1)
        self.assertEqual(base["main"], 12)

    def test_cost(self):
        self.assertEqual(cost("{2}{W}{B/G}"), (4, ("W", "BG")))
        self.assertEqual(cost("{X}{W}"), (2, ("W",)))
        with self.assertRaises(ValueError):
            cost("{W/P}")

    def test_guard_preserves_splash(self):
        rows = [(.8, (9, 1), {"a": .9, "b": .1}), (.7, (7, 3), {"a": .8, "b": .3})]
        self.assertEqual(choose(rows, (7, 3), .05), rows[1])
        self.assertEqual(choose(rows, (7, 3), 1), rows[0])

    def test_enumerate(self):
        self.assertEqual(len(set(splits(15, 3))), comb(17, 2))


class Replay(unittest.TestCase):
    def test_holdout_never_breaks_screening_ties(self):
        base, other = {"results": "WLLL"}, {"results": "LWWW"}
        self.assertIs(score([base, other])[0], base)
        self.assertEqual(score([base, {"results": "WWLL"}])[1:], (.5, 0., 2))

    def test_invalid_is_not_a_loss(self):
        base = {"results": "LLWX"}
        self.assertEqual(score([base, {"results": "WWLL"}])[1:], (1., -1., 1))
        self.assertIsNone(score([{"results": "XWWW"}, base]))

    def test_source_with_comma(self):
        self.assertEqual(label({"action": "ActivateAbility [14=Gallia, Tragic Host]", "cost": "Hydra"}),
                         "Gallia, Tragic Host (exile Hydra)")

    def test_prepared_pair_requires_correct_library_and_move(self):
        with tempfile.TemporaryDirectory() as d:
            a = Path(d) / "abc_0_0_1.txt"
            b = Path(d) / "abc_0_0_2.txt"
            action = "CastPrepareSpell { creature_id: CardId(41) } [41=Theorix Metamage]"
            row = {"turn": 4, "seat": 1, "index": 0, "library": 5,
                   "arms": [{"action": action}, {"action": "PassPriority"}]}
            moves = f"# start p0 hand: \n# snap T4\n    2. p1 {action}  ~~  T4 lib 7/5 stack 1\n"
            a.write_text(moves + "= winner 0 turns 8 actions 2\n")
            b.write_text(moves + "# branches " + json.dumps(row) + "\n= winner 0 turns 8 actions 3\n")
            self.assertEqual(list(verify(a, b, 8)), [(3, row, None)])
            with self.assertRaises(ValueError):
                list(verify(a, b, 4))

    def test_trace_validation(self):
        with tempfile.TemporaryDirectory() as d:
            a = Path(d) / "aaa_0_1_5.txt"
            b = Path(d) / "aaa_0_1_6.txt"
            audit = {"turn": 3, "seat": 0, "activations": ["A"], "casts": ["B"]}
            row = {"turn": 3, "seat": 0, "index": 0, "arms": [{"action": "PassPriority"},
                     {"action": "ActivateAbility [1=A]", "cost": None},
                     {"action": "CastFlashback [2=B]", "cost": None}]}
            moves = "# start p0 hand: \n# gy " + json.dumps(audit) + "\n  2. p0 PassPriority  ~~  T3\n"
            a.write_text(moves + "= winner 0 turns 3 actions 2\n")
            b.write_text(moves + "# branches " + json.dumps(row) + "\n= winner 0 turns 3 actions 3\n")
            self.assertEqual(list(verify(a, b)), [(2, row, audit)])
            b.write_text(b.read_text().replace("winner 0", "winner 1"))
            with self.assertRaises(ValueError):
                list(verify(a, b))


class Graveyard(unittest.TestCase):
    def test_opportunities_are_per_turn_and_deck_a(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            rows = [{"turn": 1, "seat": 1, "casts": ["A"], "activations": ["B"], "pass": True,
                     "post": True, "target": None, "chosen": None}]
            rows += [dict(rows[0], chosen="B", target="C", **{"pass": False}), dict(rows[0], seat=0, turn=2)]
            (folder / "seed_1_0_9.txt").write_text("".join("# gy " + json.dumps(r) + "\n" for r in rows))
            out = folder / "results.tsv"
            summarise(folder, out)
            with out.open() as f:
                a, b = csv.DictReader(f, delimiter="\t")
            self.assertEqual((a["card"], a["competing"], a["passed_postcombat"]), ("A", "1", "1"))
            self.assertEqual((b["card"], b["target"], b["used"], b["passed_postcombat"]), ("B", "C", "1", "0"))


if __name__ == "__main__":
    unittest.main()
