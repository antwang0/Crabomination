import unittest

import numpy as np

from fra_hidden import fit, keys, metrics, paired, HISTORY


class Hidden(unittest.TestCase):
    def test_missed_land_vs_board(self):
        # Same board. A land (bit 0) held through a missed land drop
        # (bit 5) is much less likely than one held without that evidence.
        choices = [[0, 33]]*20 + [[1, 0]]*20
        w = fit(choices, True)
        self.assertGreater(w[0], 0)
        self.assertLess(w[0]+w[5], 0)
        self.assertTrue((fit(choices, False)[HISTORY] == 0).all())

    def test_sample_scoring(self):
        row = dict(seed=4, seat=1, turn=2, hand=["A", "A"], n=4, hits=6, cards=2,
                   brier=.1, ll=.6, truth=[True]+[False]*4, events=[3, 0, 0, 0, 0])
        scores, _, _ = metrics([row])
        self.assertEqual(scores["hand_hit"][0], .75)
        self.assertEqual(scores["land"][0], .0625)
        self.assertAlmostEqual(scores["event_brier"][0], .0125)
        with self.assertRaises(ValueError):
            keys([row, row])
        self.assertNotEqual(keys([row]), keys([dict(row, hand=["B", "A"])]))

    def test_paired_error_clusters_both_seats_and_turns(self):
        self.assertAlmostEqual(paired(np.array([1., 1., -1., -1.]), [1, 1, 2, 2]), 1.96)
        with self.assertRaises(ValueError):
            paired(np.array([1., -1.]), [1, 1])
