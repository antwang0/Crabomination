//! The eighty-eighth Commander run: pod-sweep finds.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// CR 704.3 / 704.5d / 704.5f — the check repeats after a pass whose only
/// action was silent: the Treasure sacrificed to pay the escape sits in the
/// graveyard for the first pass (the Aberration is 1/1), 704.5d removes it,
/// and the repeat must find the 0/0. Bug fix (pod seed 3137768): the repeat
/// keyed on events, token removal emits none, and the Aberration lived.
#[test]
fn cr_704_3_a_silent_token_removal_repeats_the_check() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let aberration = g.add_card_to_battlefield(1, catalog::consuming_aberration());
    let cunning = g.add_card_to_graveyard(0, catalog::satyrs_cunning());
    let gy: Vec<CardId> = (0..2).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    let treasure = g.add_token_to_battlefield(0, &crabomination::game::effects::treasure_token());
    g.clear_sickness(treasure);
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastEscape {
        card_id: cunning,
        exile_cards: gy,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("escape");
    assert!(g.battlefield_find(treasure).is_none(), "the Treasure paid");
    assert!(g.players[0].graveyard.is_empty());
    assert!(g.battlefield_find(aberration).is_none(), "a 0/0 Aberration dies before p0 acts again");
}

/// CR 704.3 / 702.95e — a soulbond pair broken by a control change takes its
/// bonus with it, and the repeat kills the damaged creature it was holding
/// up. Bug fix: the break emits no event and ended the check.
#[test]
fn cr_704_3_a_broken_soulbond_pair_repeats_the_check() {
    let mut g = two_player_game();
    let wolfir = g.add_card_to_battlefield(0, catalog::wolfir_silverheart());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(wolfir).unwrap().soulbond_partner = Some(bear);
    g.battlefield_find_mut(bear).unwrap().soulbond_partner = Some(wolfir);
    assert_eq!(g.computed_permanent(wolfir).unwrap().toughness, 8, "paired: +4/+4");
    g.battlefield_find_mut(wolfir).unwrap().damage = 6;
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    g.check_state_based_actions();
    assert!(g.battlefield_find(wolfir).is_none(), "a 4/4 with 6 damage dies once unpaired");
}
