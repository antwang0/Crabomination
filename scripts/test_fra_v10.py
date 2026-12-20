import unittest

import numpy as np

from fra_v10 import arrays, center, fit
from fra_v10_eval import GROUPS, DECKS, paired


class Heads(unittest.TestCase):
    def test_center_is_per_menu(self):
        sizes = np.array([2, 3])
        idx = np.repeat(np.arange(2), sizes)
        np.testing.assert_allclose(center(np.array([0, 2, 3, 6, 9]), idx,
                                          np.array([0, 2]), sizes), [-1, 1, -3, 0, 3])

    def test_arms_and_labels_stay_aligned_and_ablation_is_exact(self):
        pair = [dict(cards=[4, 0, 0], features=[v]*45, value=v) for v in [1., 0.]]
        rows = [(dict(actions=pair, weight=1, state={"global": [0.]*65}),
                 dict(order="[1,0]", category="land"))]
        data = arrays(rows, [.6], [4])
        x, y, actual, *_ = data
        self.assertEqual(x.shape, (2, 57))
        self.assertEqual(y[actual[0]], 0)
        for variant, block in [("v10a", slice(29, 45)), ("v10b", slice(7, 29))]:
            w, _, _, _ = fit(data, rows, variant, 43)
            self.assertTrue(np.all(w[block] == 0))


class Paired(unittest.TestCase):
    def test_shared_opponents_and_differences(self):
        row = {k: .5 for k in ["all", *GROUPS, *DECKS]}
        control = [("WB", row), ("RG", row)]
        changed = [("WB", dict(row, all=.7)), ("RG", dict(row, all=.3))]
        _, _, _, delta, half = next(paired(control, changed))
        self.assertAlmostEqual(delta, 0)
        self.assertAlmostEqual(half, 39.2)
        with self.assertRaises(ValueError):
            list(paired(control, changed[::-1]))


if __name__ == "__main__":
    unittest.main()
