import json
from pathlib import Path
import tempfile
import unittest

from fra_decisions import NAMES, SCALES, cast_first, confirm, example, tags
from fra_replay import verify


def arm(name, outcomes, live):
    f = dict.fromkeys(SCALES, 0)
    f.update(kind="land", source=1, target=0, payment=0, now=live, next=live,
             available=[1]*5, missing=[0]*5, refreshed=[1]*5)
    return dict(features=f, results=outcomes, action=f"PlayLand(CardId(1)) [1={name}]", cost=None)


def branch():
    return dict(state={"global": [0]*65, "groups": [[], [], [], [[2, [[1, 1.0]]]]]},
                turn=2, arms=[arm("Swamp", "LLLL", []), arm("Island", "WWWW", ["Blue"])])


class Decisions(unittest.TestCase):
    def test_training_weights_and_separate_outcomes(self):
        b = branch()
        train, audit = example(b, "one", "train", {"Blue"})
        valid, _ = example(b, "one", "valid", {"Blue"})
        self.assertEqual(len(NAMES), 45)
        self.assertEqual(train["weight"], 2)
        self.assertEqual(valid["weight"], 1)
        self.assertEqual(train["actions"], valid["actions"])
        self.assertEqual(audit["selected_tags"], "delay double future")
        for i, action in zip(audit["order"], train["actions"]):
            self.assertEqual(action["value"], float(i))
            self.assertEqual(action["features"][NAMES.index("revival_targets")], .2)
            self.assertEqual(action["visits"], 4)
        b["arms"][1]["results"] = "WWLL"
        changed, _ = example(b, "one", "train", set())
        self.assertEqual(changed["weight"], 1)
        for a, c in zip(train["actions"], changed["actions"]):
            self.assertEqual(a["features"], c["features"])
        b["arms"][0]["results"] = "WWXL"
        self.assertIsNone(example(b, "one", "train", set()))

    def test_fixed_rule_never_reads_outcomes(self):
        a, b = branch()["arms"]
        a["results"], b["results"] = "WWWW", "LLLL"
        self.assertIs(cast_first([a, b]), b)
        a["features"].update(tapped=True, missing=[0, 1, 0, 0, 0], refreshed=[0]*5)
        self.assertEqual(tags(a, b, set()), {"delay", "future", "tap", "missing"})

    def test_prepared_source_is_not_its_target(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "abc_0_0_0.txt"
            path.write_text(" 1. p1 CastPrepareSpell [55=Blossom-Blessed Angel, "
                            "53=Theorix Metamage] ~~ T30 PreCombatMain | lib 7/5 stack 1\n")
            self.assertEqual(list(verify(path, path, 8)), [])

    def test_confirmation_excludes_screening_deals(self):
        game = "abc_0_1"
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            original = base / (game + "_0.txt")
            original.write_text("   3. p0 PlayLand(CardId(1)) [1=Swamp]\n")
            (base / "abc").mkdir()
            copy = base / "abc" / original.name
            b = dict(branch(), seat=0, index=0)
            for a in b["arms"]:
                a["results"] *= 3
            row, audit = example(b, game, "train", set())
            self.assertEqual(row["weight"], 2)
            for a in b["arms"]:
                a["results"] += "WL"*32
            copy.write_text(original.read_text() + "# branches " + json.dumps(b))
            confirm(row, audit, original, base, game, 1)
            self.assertEqual(row["weight"], 1)
            for a in row["actions"]:
                self.assertEqual((a["value"], a["visits"]), (.5, 64))
            b["arms"][0]["results"] = "W"*76
            copy.write_text(original.read_text() + "# branches " + json.dumps(b))
            with self.assertRaisesRegex(ValueError, "Unmatched"):
                confirm(row, audit, original, base, game, 1)

    def test_missing_land_root_or_incomplete_menu(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "abcd_0_1_0.txt"
            copy = Path(folder) / "copy.txt"
            lines = ("# snap T2 PreCombatMain active p0 || p0 hand [Swamp:0; Island:0] || p1 hand []\n"
                     "   3. p0 PlayLand(CardId(1)) [1=Swamp]\n")
            path.write_text(lines)
            copy.write_text(lines)
            with self.assertRaisesRegex(ValueError, "Missing land"):
                list(verify(path, copy, land=True))
            b = dict(branch(), seat=0, index=0)
            copy.write_text(lines + "# branches " + json.dumps(b))
            self.assertEqual(len(list(verify(path, copy, land=True))), 1)
            b["arms"][1]["action"] = "PlayLand(CardId(2)) [2=Forest]"
            copy.write_text(lines + "# branches " + json.dumps(b))
            with self.assertRaisesRegex(ValueError, "Incomplete land"):
                list(verify(path, copy, land=True))


if __name__ == "__main__":
    unittest.main()
