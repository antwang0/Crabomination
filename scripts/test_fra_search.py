import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np

from fra_distill import dataset, evaluate, reweight, train
import fra_search_report as report


class SearchTests(unittest.TestCase):
    def test_reweighted_estimates(self):
        events = np.array([[[1, 0], [0, 0], [0, 1]]])
        adjusted, ess = reweight(events, np.array([[.98, .1]]))
        self.assertGreater(adjusted[0, 0], 1/3)
        self.assertLess(adjusted[0, 1], 1/3)
        self.assertTrue(1 <= ess[0] <= 3)
        identical, ess = reweight(events * 0, np.ones((1, 2)))
        self.assertEqual(identical.sum(), 0)
        self.assertAlmostEqual(ess[0], 3)

    def test_teacher_multiple_menus(self):
        rows = [dict(x=[.1]*27, y=[0]*7, prior=[[1]*7]*3,
                     a=[[1]+[0]*14] + [[0]*15]*(n-1), v=[.2]*(n-1)+[.8], best=n-1)
                for n in [2, 10, 3]]
        with TemporaryDirectory() as d:
            path = Path(d) / 'roots'
            path.write_text(''.join(json.dumps(r)+'\n' for r in rows))
            data = dataset(path)
            self.assertTrue(np.all(dataset(path, False)[0][:, 23:] == 0))
            output = evaluate(train(data, epochs=2), data)
            self.assertEqual(output['arms'], 15)
            self.assertAlmostEqual(output['base_regret_pp'], 60)
            self.assertTrue(np.isfinite(output['value_rmse']))

    def test_pair_validation(self):
        old = report.D
        self.addCleanup(setattr, report, 'D', old)
        with TemporaryDirectory() as d:
            report.D = Path(d)
            path = report.D / 'trial.tsv'
            header = 'opponent\tme.txt wins\tme.txt losses\n'
            path.write_text(header + 'UB\t1\t1\nWG\t2\t0\n')
            labels, scores = report.field('trial')
            self.assertEqual(labels, ['UB', 'WG'])
            self.assertEqual(scores['me'].tolist(), [50, 100])
            path.write_text(header + 'UB\t1\t0\n')
            with self.assertRaises(ValueError):
                report.field('trial')
