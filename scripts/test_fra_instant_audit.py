import unittest
import numpy as np

from fra_card_eval import ranks
from fra_instant_audit import combine, grouped_rank, bootstrap


class InstantAuditTests(unittest.TestCase):
    def test_same_deck_counts_once(self):
        a = {('A', 1): ('WU', 'X', 0, 50.)}
        b = {('A', 1): ('WU', 'X', 0, 0.), ('A', 2): ('WG', 'Y', 0, -50.)}
        self.assertEqual(combine(a, b), {('A', 1): 25., ('A', 2): -50.})
        b['A', 1] = ('WU', 'Y', 0, 0.)
        with self.assertRaises(ValueError):
            combine(a, b)

    def test_rank_ties(self):
        x = np.array([[1., 1., 3.], [-1., 1., 0.]])
        np.testing.assert_allclose(grouped_rank(x) - .5, np.stack([ranks(row) for row in x]))

    def test_shared_deck_weights(self):
        data = {(name, j): i + j * 10 for j in range(4) for i, name in enumerate('abcd')}
        bounds, intervals = bootstrap(data, list('abcd'), [1., 2., 3., 4.], 100)
        self.assertEqual(bounds, [1., 1.])
        np.testing.assert_array_equal(intervals, [[4, 3, 2, 1]] * 2)
