import unittest

from fra_specialists import complete, menus


def activation(source, target, cost=None, ability=0, name="A"):
    action = (f"ActivateAbility {{ card_id: CardId({source}), ability_index: {ability}, "
              f"target: Some(Permanent(CardId({target}))), additional_targets: [], "
              f"x_value: None, mode: None }} [{source}={name}, {target}=B]")
    return dict(action=action, cost=cost, features={"kind": "activate"})


class Specialists(unittest.TestCase):
    audit = dict(casts=[], activations=["A", "C"])
    passed = dict(action="PassPriority", cost=None, features={"kind": "pass"})

    def test_require_paired_valid_samples(self):
        for results in ("", "W", "WX"):
            self.assertFalse(complete([dict(results="WL"), dict(results=results)]))
        self.assertTrue(complete([dict(results="WL"), dict(results="DD")]))

    def test_only_the_target_can_change(self):
        arms = [activation(1, 2), activation(1, 3), activation(4, 3),
                activation(1, 2, ability=1), activation(4, 5, name="unrelated")]
        self.assertEqual(list(menus(arms, self.audit)), [("target", [0, 1])])

    def test_payment_keeps_target_and_source(self):
        arms = [activation(1, 2), activation(1, 2, "D"), activation(1, 3, "D"),
                activation(4, 2, "D"), self.passed]
        self.assertEqual(list(menus(arms, self.audit)),
                         [("timing", [0, 4]), ("payment", [0, 1])])

    def test_passing_is_never_a_chosen_activation(self):
        arms = [self.passed, activation(1, 2), activation(4, 5, name="unrelated")]
        self.assertEqual(list(menus(arms, self.audit)), [("timing", [1, 0])])
