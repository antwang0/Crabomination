import unittest
from fra_one_ply import KINDS, parse


class Coverage(unittest.TestCase):
    @staticmethod
    def log(changed):
        return "\n".join(f"one-ply {kind} [3, 1, 10, 9, 0, 0, 1, 1, {changed}]" for kind in KINDS)

    def test_reports_partial_evaluations(self):
        totals = parse(self.log(0), True)["all"]
        self.assertEqual(totals["actions"], 50)
        self.assertEqual(totals["evaluated"], 45)

    def test_audit_never_changes_actions(self):
        with self.assertRaises(ValueError):
            parse(self.log(1), True)

    def test_reject_partial_log(self):
        with self.assertRaises(ValueError):
            parse(self.log(1).splitlines()[0], False)
