import unittest
import numpy as np

from fra_reserve_report import check_swaps, rank_samples


class ReservationReportTests(unittest.TestCase):
    def test_archive_comparison_requires_same_cut(self):
        ref = {('A', 5): ('UB', 'X', 0, 25.)}
        new = {('A', 5): ('UB', 'X', 0, -25.), ('A', 6): ('UW', 'Y', 1, 0.)}
        check_swaps(ref, new, subset=True)
        with self.assertRaises(ValueError):
            check_swaps(ref, new)
        new['A', 5] = ('UB', 'Y', 0, 25.)
        with self.assertRaises(ValueError):
            check_swaps(ref, new, subset=True)

    def test_identical_pilots_have_zero_paired_change(self):
        names = ['A', 'B', 'C', 'D']
        data = {(name, j): ('UB', 'X', 0, (i+1)*j*(-1)**j)
                for i, name in enumerate(names) for j in range(7)}
        result = rank_samples({'a': data, 'b': data}, data.keys(), names, [1, 2, 3, 4], 100)
        self.assertEqual(result['a'][0], 1.)
        np.testing.assert_array_equal(result['a'][1] - result['b'][1], np.zeros(100))
