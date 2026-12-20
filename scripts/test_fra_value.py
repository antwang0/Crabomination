from contextlib import redirect_stdout
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np

from fra_value import PUBLIC, WIDTH, Data, adjust, build, load, predict


class Value(unittest.TestCase):
    def test_logit_correction_bounded(self):
        p = adjust(np.array([.2, .5, .5]), np.array([0., -20., 20.]))
        self.assertAlmostEqual(p[0], .2)
        self.assertAlmostEqual(p[1]+p[2], 1.)
        self.assertLess(p[2], .68)

    def test_control_cannot_see_forecasts_and_true_events_never_train(self):
        x = np.zeros((128, WIDTH))
        x[:, 0] = .5
        x[64:, PUBLIC] = 1
        data = Data(np.arange(128), np.zeros(128), x, x[:, PUBLIC], np.zeros((128, 7)))
        with redirect_stdout(io.StringIO()):
            control = build(data, data, False)
            full = build(data, data, True)
            data.events[:] = 1
            self.assertEqual(full, build(data, data, True))
        self.assertTrue(np.all(np.array(control["hidden"])[:, PUBLIC:] == 0))
        self.assertAlmostEqual(np.ptp(predict(control, x)), 0)
        self.assertGreater(np.ptp(predict(full, x)), .01)

    def test_reject_leakage_and_impossible_samples(self):
        with TemporaryDirectory() as d, redirect_stdout(io.StringIO()):
            p = Path(d)/"data"
            row = dict(game=3, turn=7, window=0, x=[.5]*WIDTH, y=1, events=[0]*7)
            p.write_text(json.dumps(row))
            seen = set()
            load(p, seen)
            with self.assertRaises(ValueError):
                load(p, seen)
            row["x"][-1] = .11
            p.write_text(json.dumps(row))
            with self.assertRaises(ValueError):
                load(p, set())
