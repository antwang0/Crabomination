//! CR 601.2b / 602.2b — a modal activated ability's mode is the activator's,
//! chosen with its targets. A generator that offered the activation with
//! `mode: None` aimed its target at mode 0's slot and left the mode to the
//! resolution decider, so Breya's "3 damage / -4/-4 / gain 5" only ever
//! fired with a player-shaped target. Each mode is its own candidate.

use crate::effect::Effect;

/// The modes a generator offers for `source`'s activated ability `effect`:
/// every mode of a top-level `ChooseMode` (with its own body, for targeting),
/// each mode `source` may still choose of a "choose one that hasn't been
/// chosen" (CR 700.2a — chosen on activation, `game/unchosen_mode.rs`), or the
/// effect itself as one mode-less candidate.
pub(super) fn mode_variants<'a>(
    state: &crate::game::GameState,
    seat: usize,
    source: crate::card::CardId,
    effect: &'a Effect,
) -> Vec<(Option<usize>, &'a Effect)> {
    match effect {
        Effect::ChooseMode(ms) if ms.len() > 1 => ms.iter().enumerate().map(|(i, m)| (Some(i), m)).collect(),
        Effect::ChooseUnchosenMode { modes } | Effect::ChooseUnchosenModeThisTurn { modes }
        | Effect::ChooseModeUnlikeLast { modes } => state
            .unchosen_mode_menu(effect, seat, source)
            .into_iter()
            .map(|(i, _)| (Some(i), &modes[i]))
            .collect(),
        other => vec![(None, other)],
    }
}

/// The effect and mode a generator auto-targets a variant with: a
/// `ChooseMode` through its mode, anything else (an unchosen-mode body
/// included) as the variant's own body.
pub(super) fn targeting_pair<'a>(whole: &'a Effect, mode: Option<usize>, body: &'a Effect) -> (&'a Effect, Option<usize>) {
    if matches!(whole, Effect::ChooseMode(_)) { (whole, mode) } else { (body, None) }
}

#[cfg(test)]
mod tests {
    use crate::game::types::{GameAction, Target, TurnStep};

    /// CR 700.2a — Kargan Intimidator's "one that hasn't been chosen this
    /// turn" is offered mode by mode, a spent mode left out.
    #[test]
    fn an_unchosen_mode_activation_offers_only_the_modes_left() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let k = g.add_card_to_battlefield(0, crate::catalog::kargan_intimidator());
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let effect = g.battlefield_find(k).unwrap().definition.activated_abilities[0].effect.clone();
        let modes = |g: &crate::game::GameState| -> Vec<Option<usize>> {
            super::mode_variants(g, 0, k, &effect).into_iter().map(|(m, _)| m).collect()
        };
        assert_eq!(modes(&g), vec![Some(0), Some(1), Some(2)]);
        g.record_unchosen_mode(&effect, k, 1);
        assert_eq!(modes(&g), vec![Some(0), Some(2)]);
    }

    /// Breya's sacrifice ability is offered mode by mode, each aimed by its
    /// own slot: with an opposing Serra Angel the -4/-4 mode kills it.
    #[test]
    fn a_pod_bot_picks_breyas_mode_with_its_own_target() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::breya_etherium_shaper());
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::ornithopter());
        }
        let angel = g.add_card_to_battlefield(1, crate::catalog::serra_angel());
        g.players[0].mana_pool.add_colorless(2);
        let pick = super::super::bot::pick_sacrifice_value(&g, 0, &super::super::bot::EvalWeights::default());
        assert!(
            matches!(pick, Some(GameAction::ActivateAbility { mode: Some(1), target: Some(Target::Permanent(t)), .. }) if t == angel),
            "{pick:?}"
        );
    }
}
