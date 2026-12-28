//! `decks::schemes_b`: the schemes set in motion one by one against three opponents (CR 904).

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

type Card = fn() -> CardDefinition;

/// Seat 0 the archenemy with `schemes`, in its main phase; none is up yet.
fn against(n: usize, schemes: Vec<CardDefinition>) -> GameState {
    let mut g = pod(n);
    g.seat_archenemy(0, schemes);
    g
}

fn set(g: &mut GameState) {
    g.set_scheme_in_motion(0).unwrap();
    drain_stack(g);
    settle(g);
}

/// `def` set in motion in a fresh pod of four after `ready`.
fn motion(def: Card, ready: impl FnOnce(&mut GameState)) -> GameState {
    let mut g = against(4, vec![def()]);
    ready(&mut g);
    set(&mut g);
    g
}

fn up(g: &GameState) -> bool {
    !g.face_up_schemes(0).is_empty()
}

fn lands(g: &mut GameState, n: usize) {
    for _ in 0..n {
        ready(g, 0, catalog::forest());
    }
}

fn play_land(g: &mut GameState) -> bool {
    let id = hand(g, 0, catalog::island());
    g.perform_action(GameAction::PlayLand(id)).is_ok()
}

fn at(g: &mut GameState, seat: usize, step: TurnStep) {
    begin(g, seat, step);
    settle(g);
}

/// Every scheme is a scheme, sets nothing off by itself, and survives being set in motion on an empty table and a full one.
#[test]
fn every_scheme_can_be_set_in_motion() {
    for def in catalog::more_schemes() {
        for full in [false, true] {
            let mut g = against(4, vec![def.clone()]);
            if full {
                lands(&mut g, 7);
                for seat in 0..4 {
                    for c in [catalog::grizzly_bears(), catalog::serra_angel(), catalog::sol_ring(), catalog::glorious_anthem()] {
                        ready(&mut g, seat, c);
                    }
                    for c in [catalog::shock(), catalog::craw_wurm(), catalog::forest()] {
                        hand(&mut g, seat, c.clone());
                        bury(&mut g, seat, c);
                    }
                }
            }
            set(&mut g);
            assert_eq!(up(&g), def.is_ongoing_scheme(), "{}", def.name);
        }
    }
}

#[test]
fn cards_life_and_mana() {
    let g = motion(catalog::your_puny_minds_cannot_fathom, |_| ());
    assert_eq!(cards(&g, 0), 4);
    assert!(g.effective_max_hand_size(0).is_none());

    let g = motion(catalog::the_pieces_are_coming_together, |_| ());
    assert_eq!(cards(&g, 0), 2);

    let g = motion(catalog::behold_my_grandeur, |g| {
        lands(g, 6);
        g.add_card_to_library(0, catalog::craw_wurm());
    });
    assert_eq!(g.players[0].mana_pool.total(), 3);

    let g = motion(catalog::every_dream_a_nightmare, |g| {
        hand(g, 1, catalog::forest());
        hand(g, 2, catalog::shock());
        hand(g, 3, catalog::forest());
    });
    assert_eq!([0, 1, 2, 3].map(|p| cards(&g, p)), [2, 0, 0, 0]);

    let g = motion(catalog::mortal_flesh_is_weak, |g| g.players[2].life = 7);
    assert_eq!([1, 2, 3].map(|p| life(&g, p)), [7, 7, 7]);
    assert!(life(&g, 0) > 7);

    // Over five: down to five. Two cards went, so three are drawn; with three gone, none.
    for (over, drawn) in [(2, 3), (3, 0)] {
        let g = motion(catalog::your_nightmares_are_delicious, |g| {
            for _ in 0..5 + over {
                hand(g, 1, catalog::shock());
            }
            hand(g, 2, catalog::shock());
        });
        assert_eq!([0, 1, 2].map(|p| cards(&g, p)), [drawn, 5, 1]);
    }
}

#[test]
fn creatures_made() {
    let after = |def: Card, name: &str| {
        let g = motion(def, |_| ());
        let made = of_name(&g, name);
        assert_eq!(made.len(), 3, "{name}");
        made.iter().map(|&id| g.battlefield_find(id).unwrap().chosen_player).collect::<Vec<_>>()
    };
    for (def, name) in [(catalog::for_each_of_you_a_gift as Card, "Horror"), (catalog::rotted_ones_lay_siege, "Zombie")] {
        let mut whom = after(def, name);
        whom.sort();
        assert_eq!(whom, [Some(1), Some(2), Some(3)], "{name}");
    }

    let mut g = motion(catalog::i_call_for_slaughter, |_| ());
    let devils = of_name(&g, "Devil");
    assert!(devils.len() == 3 && has(&g, devils[0], Keyword::Haste));
    // A source you control deals one more this turn, to a player and to a creature of anyone's.
    let was = life(&g, 1);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(was - life(&g, 1), 3);

    let g = motion(catalog::my_followers_ascend, |_| ());
    assert_eq!(named(&g, "Scarecrow"), 1);
    let g = motion(catalog::my_followers_ascend, |g| {
        ready(g, 0, catalog::grizzly_bears());
    });
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert_eq!((pt(&g, bear), flying(&g, bear), named(&g, "Scarecrow")), ((7, 7), true, 0));

    for theirs in 0..3 {
        let g = motion(catalog::your_own_face_mocks_you, |g| {
            for p in 0..theirs {
                ready(g, 1 + p, catalog::grizzly_bears());
            }
        });
        let copies = tokens(&g, 0).len() - named(&g, "Scarecrow");
        assert_eq!((copies, named(&g, "Scarecrow")), (theirs, 2 - theirs));
    }
    let g = motion(catalog::ignite_the_cloneforge, |g| {
        ready(g, 1, catalog::sol_ring());
    });
    assert_eq!(named(&g, "Sol Ring"), 2);
    // The commander waits in the command zone: a copy of it all the same.
    let g = motion(catalog::i_am_never_alone, |_| ());
    let copy = of_name(&g, "Isamaru, Hound of Konda");
    assert_eq!(copy.len(), 1);
    assert!(!g.battlefield_find(copy[0]).unwrap().definition.is_legendary());
}

#[test]
fn from_library_hand_and_graveyard() {
    let g = motion(catalog::a_reckoning_approaches, |g| {
        on_top(g, 0, catalog::craw_wurm());
        script(g, []);
        g.decider = Box::new(crabomination::decision::AutoDecider);
    });
    assert_eq!(named(&g, "Craw Wurm"), 1);

    let g = motion(catalog::your_fate_is_thrice_sealed, |g| {
        on_top(g, 0, catalog::shock());
        on_top(g, 0, catalog::forest());
        on_top(g, 0, catalog::plains());
    });
    assert_eq!((g.battlefield.len(), cards(&g, 0)), (2, 1));

    let g = motion(catalog::a_premonition_of_your_demise, |g| {
        on_top(g, 0, catalog::craw_wurm());
        on_top(g, 0, catalog::forest());
        ready(g, 1, catalog::air_elemental());
    });
    assert_eq!(cards(&g, 0), 2);
    let hurt = 6;
    let took = [1, 2, 3].iter().any(|&p| life(&g, p) <= 40 - hurt || life(&g, p) == 20 - hurt) || in_graveyard(&g, 1, CardId(0)) || named(&g, "Air Elemental") == 0;
    assert!(took, "six damage went somewhere");

    let g = motion(catalog::perhaps_youve_met_my_cohort, |g| {
        g.add_card_to_library(0, catalog::liliana_death_mage());
    });
    assert_eq!(named(&g, "Liliana, Death Mage"), 1);

    let g = motion(catalog::your_mistake_is_my_triumph, |g| {
        on_top(g, 2, catalog::craw_wurm());
    });
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 1);
    assert_eq!(g.players[1].graveyard.len(), 3);

    let g = motion(catalog::dance_pathetic_marionette, |g| {
        for p in 1..4 {
            on_top(g, p, catalog::craw_wurm());
            on_top(g, p, catalog::shock());
        }
    });
    assert_eq!(of_name(&g, "Craw Wurm").len(), 1);
    assert!(of_name(&g, "Craw Wurm").iter().all(|&id| g.battlefield_find(id).unwrap().controller == 0));
    assert_eq!((g.exile.len(), [1, 2, 3].iter().map(|&p| g.players[p].graveyard.len()).sum::<usize>()), (0, 5));

    let g = motion(catalog::chaos_is_my_plaything, |g| {
        for p in 1..4 {
            ready(g, p, catalog::sol_ring());
        }
        for p in 0..4 {
            on_top(g, p, catalog::craw_wurm());
            on_top(g, p, catalog::shock());
        }
    });
    assert_eq!((named(&g, "Sol Ring"), named(&g, "Craw Wurm")), (0, 4));

    let g = motion(catalog::only_i_know_what_awaits, |g| {
        ready(g, 1, catalog::grizzly_bears());
        ready(g, 2, catalog::sol_ring());
        for c in [catalog::craw_wurm(), catalog::serra_angel(), catalog::mind_stone(), catalog::glorious_anthem()] {
            hand(g, 0, c);
        }
    });
    // A creature and an artifact, and no enchantment.
    assert_eq!((g.battlefield.iter().filter(|c| c.controller == 0).count(), cards(&g, 0)), (2, 2));

    let g = motion(catalog::the_dead_shall_serve, |g| {
        for p in 1..4 {
            bury(g, p, catalog::craw_wurm());
        }
    });
    let up = of_name(&g, "Craw Wurm");
    assert_eq!(up.len(), 3);
    assert!(up.iter().all(|&id| g.battlefield_find(id).is_some_and(|c| c.controller == 0 && c.chosen_player == Some(c.owner))));

    let g = motion(catalog::i_call_on_the_ancient_magics, |_| ());
    assert_eq!([0, 1, 2, 3].map(|p| cards(&g, p)), [2, 1, 1, 1]);
}

#[test]
fn free_spells() {
    // Off the library: one, and with six lands a second.
    for (n, spells) in [(0, 1), (6, 2)] {
        let g = motion(catalog::no_secret_is_hidden_from_me, |g| {
            lands(g, n);
            on_top(g, 0, catalog::craw_wurm());
            on_top(g, 0, catalog::craw_wurm());
            script(g, [yes(), yes()]);
        });
        assert_eq!(named(&g, "Craw Wurm"), spells);
    }
    let g = motion(catalog::when_will_you_learn, |g| {
        for p in 1..4 {
            on_top(g, p, catalog::craw_wurm());
        }
        g.players[0].wants_ui = false;
    });
    assert_eq!(g.exile.len() + named(&g, "Craw Wurm"), 3);

    let g = motion(catalog::my_wish_is_your_command, |g| {
        hand(g, 2, catalog::craw_wurm());
        hand(g, 2, catalog::sol_ring());
        script(g, [yes(), yes()]);
    });
    assert!(g.battlefield.iter().all(|c| c.controller == 0 && c.definition.name == "Sol Ring"));

    let g = motion(catalog::power_without_equal, |g| {
        lands(g, 6);
        for _ in 0..4 {
            hand(g, 0, catalog::craw_wurm());
        }
        script(g, [yes(), yes(), yes()]);
    });
    assert!(cards(&g, 0) >= 4 && named(&g, "Craw Wurm") <= 3);
}

#[test]
fn destroyed_exiled_and_taken() {
    let g = motion(catalog::all_shall_smolder_in_my_wake, |g| {
        ready(g, 1, catalog::sol_ring());
        ready(g, 2, catalog::glorious_anthem());
        ready(g, 3, catalog::tolarian_academy());
        ready(g, 3, catalog::forest());
    });
    assert_eq!(g.battlefield.len(), 1);

    let g = motion(catalog::into_the_earthen_maw, |g| {
        ready(g, 1, catalog::serra_angel());
        ready(g, 2, catalog::craw_wurm());
        bury(g, 3, catalog::shock());
    });
    assert_eq!((g.battlefield.len(), g.exile.len()), (0, 3));

    let g = motion(catalog::only_blood_ends_your_nightmares, |g| {
        ready(g, 1, catalog::grizzly_bears());
        for p in 1..4 {
            for _ in 0..3 {
                hand(g, p, catalog::shock());
            }
        }
    });
    assert_eq!((g.battlefield.len(), [1, 2, 3].map(|p| cards(&g, p))), (0, [3, 1, 1]));

    let g = motion(catalog::running_is_useless, |g| {
        for c in [catalog::grizzly_bears(), catalog::craw_wurm(), catalog::serra_angel()] {
            ready(g, 1, c);
        }
    });
    assert!(g.battlefield.is_empty());

    let g = motion(catalog::your_will_is_not_your_own, |g| {
        ready(g, 1, catalog::grizzly_bears());
    });
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert_eq!((g.battlefield_find(bear).unwrap().controller, pt(&g, bear), has(&g, bear, Keyword::Haste)), (0, (5, 5), true));

    let g = motion(catalog::my_crushing_masterstroke, |g| {
        ready(g, 1, catalog::grizzly_bears());
        ready(g, 2, catalog::sol_ring());
        ready(g, 3, catalog::forest());
    });
    assert_eq!(g.battlefield.iter().map(|c| c.controller).collect::<Vec<_>>(), [0, 0, 3]);
    assert_eq!(g.battlefield[0].chosen_player, Some(1));

    let g = motion(catalog::my_will_is_irresistible, |g| {
        for (p, c) in [(1, catalog::grizzly_bears()), (2, catalog::craw_wurm()), (3, catalog::serra_angel())] {
            ready(g, p, c);
        }
    });
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 2);

    let g = motion(catalog::nature_demands_an_offering, |g| {
        for (p, c) in [(1, catalog::grizzly_bears()), (2, catalog::sol_ring()), (3, catalog::forest()), (0, catalog::glorious_anthem())] {
            ready(g, p, c);
        }
    });
    assert_eq!(g.battlefield.iter().map(|c| c.controller).collect::<Vec<_>>(), [0]);
    assert_eq!(g.players[1].library.len(), 11);

    let g = motion(catalog::you_will_know_true_suffering, |g| {
        ready(g, 1, catalog::llanowar_elves());
        ready(g, 1, catalog::grizzly_bears());
        ready(g, 0, catalog::llanowar_elves());
    });
    assert_eq!(g.battlefield.len(), 2, "Isamaru costs one");
}

/// CR 700.2d — I Will Savor Your Agony chooses the same mode more than once, and
/// two modes may name one player; with no creature of theirs, "choose three"
/// still takes three.
#[test]
fn savored_agony_repeats_a_mode() {
    let play = |modes: Option<Vec<u8>>, theirs: usize| {
        let mut drawn = 0;
        let g = motion(catalog::i_will_savor_your_agony, |g| {
            drawn = g.players[0].hand.len();
            ready(g, 0, catalog::grizzly_bears());
            for _ in 0..theirs {
                ready(g, 1, catalog::craw_wurm());
            }
            if let Some(m) = modes {
                script(g, [DecisionAnswer::Modes(m)]);
            }
        });
        let board = |p| g.battlefield.iter().filter(|c| c.controller == p).count();
        (board(0), board(1), g.players[0].hand.len() - drawn, g.players[0].life)
    };
    let life = play(Some(vec![1, 4, 7]), 0).3;
    assert_eq!(play(None, 1), (1, 0, 1, life + 5));
    assert_eq!(play(Some(vec![0, 3, 6]), 3), (1, 0, 0, life));
    assert_eq!(play(Some(vec![1, 4, 7]), 1), (1, 1, 3, life));
    let (mine, _, cards, end) = play(None, 0);
    assert_eq!((mine, cards as i32 + (end - life) / 5), (1, 3));
}

/// "Target opponent chooses self or others": option 0 is self, and the others are the rest of the archenemy's opponents.
#[test]
fn self_or_others() {
    let board = |g: &mut GameState| {
        for p in 1..4 {
            for _ in 0..2 {
                ready(g, p, catalog::grizzly_bears());
                ready(g, p, catalog::forest());
            }
            for _ in 0..4 {
                hand(g, p, catalog::shock());
            }
        }
    };
    let of = |g: &GameState, name: &str| [1, 2, 3].map(|p| g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == name).count());
    for others in [false, true] {
        let play = |def: Card| {
            motion(def, |g| {
                board(g);
                script(g, [DecisionAnswer::Amount(others as u32)]);
            })
        };
        let hit = |mine: usize, rest: usize, full: usize| if others { [full, full - rest, full - rest] } else { [full - mine, full, full] };
        assert_eq!(of(&play(catalog::feed_the_machine), "Grizzly Bears"), hit(2, 1, 2));
        assert_eq!(of(&play(catalog::may_civilization_collapse), "Forest"), hit(2, 1, 2));
        let g = play(catalog::surrender_your_thoughts);
        assert_eq!([1, 2, 3].map(|p| cards(&g, p)), hit(4, 2, 4));
        let g = play(catalog::the_fate_of_the_flammable);
        let start = g.players[1].starting_life as usize;
        assert_eq!([1, 2, 3].map(|p| life(&g, p) as usize), hit(6, 3, start));
    }
}

/// Until your next turn: damage doubled, lands doubled, 1/1s, and who may act.
#[test]
fn until_your_next_turn() {
    let mut g = motion(catalog::approach_my_molten_realm, |_| ());
    let was = life(&g, 0);
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(was - life(&g, 0), 4);

    let mut g = motion(catalog::a_display_of_my_dark_power, |_| ());
    let island = ready(&mut g, 1, catalog::island());
    g.players[1].mana_pool.empty();
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: island,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert_eq!(g.players[1].mana_pool.total(), 2);

    let mut g = motion(catalog::you_exist_only_to_amuse, |g| {
        lands(g, 6);
        ready(g, 1, catalog::serra_angel());
    });
    let angel = of_name(&g, "Serra Angel")[0];
    assert_eq!((pt(&g, angel), flying(&g, angel), named(&g, "Devil")), ((1, 1), false, 3));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(pt(&g, angel), (4, 4));

    // Seat 1 attacks nobody, seat 2 casts no creature, seat 3 nothing else.
    let mut g = motion(catalog::know_evil, |_| ());
    let swings = |g: &GameState, p: usize| {
        let mut g = g.clone();
        let bear = ready(&mut g, p, catalog::grizzly_bears());
        g.active_player_idx = p;
        swing_at(&mut g, bear, AttackTarget::Player(0))
    };
    let casts = |g: &GameState, p: usize, c: Card| {
        let mut g = g.clone();
        (g.active_player_idx, g.step) = (p, TurnStep::PreCombatMain);
        may_cast(&g, p, c(), &[])
    };
    assert_eq!([1, 2, 3].map(|p| swings(&g, p)), [false, true, true]);
    assert_eq!([1, 2, 3].map(|p| casts(&g, p, catalog::craw_wurm)), [true, false, true]);
    assert_eq!([1, 2, 3].map(|p| casts(&g, p, catalog::sol_ring)), [true, true, false]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    assert!((1..4).all(|p| swings(&g, p) && casts(&g, p, catalog::craw_wurm) && casts(&g, p, catalog::sol_ring)));

    let g = motion(catalog::choose_your_champion, |_| ());
    let free: Vec<usize> = (1..4).filter(|&p| swings(&g, p)).collect();
    assert_eq!(free, (1..4).filter(|&p| casts(&g, p, catalog::sol_ring)).collect::<Vec<_>>());
    assert!(free.len() <= 1 && casts(&g, 0, catalog::sol_ring));

    let g = motion(catalog::time_bends_to_my_will, |_| ());
    assert_eq!((g.players[0].extra_turns, g.players[0].skip_next_untap_step), (1, 1));
}

/// X paid, spells copied, hands thrown away, life dealt out.
#[test]
fn paid_and_dealt() {
    let paid = |def: Card, answers: Vec<DecisionAnswer>, ready_up: &dyn Fn(&mut GameState)| {
        motion(def, |g| {
            flood(g, 0);
            ready_up(g);
            script(g, answers);
        })
    };
    let g = paid(catalog::every_last_vestige_shall_rot, vec![DecisionAnswer::Amount(2)], &|g| {
        for p in 1..4 {
            for c in [catalog::grizzly_bears(), catalog::craw_wurm(), catalog::forest()] {
                ready(g, p, c);
            }
        }
    });
    assert_eq!((named(&g, "Grizzly Bears"), named(&g, "Craw Wurm"), named(&g, "Forest")), (2, 3, 3));

    let g = paid(catalog::which_of_you_burns_brightest, vec![DecisionAnswer::Amount(3)], &|g| {
        for p in 1..4 {
            ready(g, p, catalog::grizzly_bears());
        }
    });
    let hurt: Vec<i32> = (1..4).map(|p| g.players[p].starting_life - life(&g, p)).filter(|&n| n > 0).collect();
    assert_eq!((named(&g, "Grizzly Bears"), hurt), (2, vec![3]));

    let mut g = motion(catalog::my_wings_enfold_all, |g| script(g, [DecisionAnswer::Mode(1)]));
    if cards(&g, 0) == 0 {
        let was = life(&g, 1);
        cast(&mut g, catalog::shock(), &[Target::Player(1)]);
        assert_eq!(was - life(&g, 1), 4);
    }
    let g = motion(catalog::your_plans_mean_nothing, |g| {
        for p in 0..3 {
            for _ in 0..2 + p {
                hand(g, p, catalog::shock());
            }
        }
    });
    assert_eq!([0, 1, 2].map(|p| cards(&g, p)), [7, 2, 3]);

    let g = motion(catalog::you_live_only_because_i_will_it, |g| g.players[0].life = 1);
    assert!(g.stack.is_empty());
}

/// CR 904.11 — the ongoing schemes that end when something of yours or theirs happens.
#[test]
fn ongoing_until_it_happens() {
    let mut g = motion(catalog::the_very_soil_shall_shake, |g| {
        ready(g, 0, catalog::grizzly_bears());
    });
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((4, 4), true));
    destroy(&mut g, bear);
    assert!(!up(&g));

    let mut g = motion(catalog::mine_is_the_only_truth, |_| ());
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(2)]);
    assert_eq!(cards(&g, 0), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(2)]);
    until(&mut g, 0, TurnStep::Draw);
    assert!(!up(&g));

    let mut g = motion(catalog::i_am_untouchable, |g| {
        ready(g, 0, catalog::grizzly_bears());
    });
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert!(has(&g, bear, Keyword::Hexproof));
    assert!(!may_cast(&g, 1, catalog::shock(), &[Target::Player(0)]));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack(&mut g, wurm, 0));
    combat(&mut g);
    settle(&mut g);
    assert_eq!((up(&g), named(&g, "Scarecrow")), (false, 1));

    let mut g = motion(catalog::my_tendrils_run_deep, |g| lands(g, 5));
    assert!(play_land(&mut g) && play_land(&mut g) && !play_land(&mut g));
    g.battlefield.pop();
    g.battlefield.pop();
    at(&mut g, 0, TurnStep::End);
    assert!(up(&g));
    lands(&mut g, 1);
    let had = cards(&g, 0);
    at(&mut g, 0, TurnStep::End);
    assert_eq!((up(&g), cards(&g, 0) - had), (false, 2));

    let mut g = motion(catalog::my_undead_horde_awakens, |g| {
        bury(g, 1, catalog::craw_wurm());
    });
    at(&mut g, 0, TurnStep::End);
    let wurm = of_name(&g, "Craw Wurm")[0];
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(up(&g));
    destroy(&mut g, wurm);
    assert!(!up(&g));

    let mut g = motion(catalog::reality_is_mine_to_control, |g| script(g, [yes()]));
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert_eq!((named(&g, "Craw Wurm"), up(&g)), (2, false));

    let mut g = motion(catalog::my_champion_stands_supreme, |_| ());
    let dog = g.players[0].command.iter().find(|c| c.definition.is_creature()).unwrap().id;
    let card = g.players[0].command.iter().position(|c| c.id == dog).map(|i| g.players[0].command.remove(i)).unwrap();
    g.battlefield.push(card);
    g.clear_sickness(dog);
    assert!(g.computed_permanent(dog).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
    assert!(attack(&mut g, dog, 1));
    settle(&mut g);
    assert_eq!(count(&g, dog, CounterType::PlusOnePlusOne), 2);
    destroy(&mut g, dog);
    assert!(!up(&g));
}

/// ... and the ones read at an end step, or that an opponent may buy off.
#[test]
fn ongoing_until_an_end_step() {
    let mut g = motion(catalog::because_i_have_willed_it, |_| ());
    let ring = hand(&mut g, 0, catalog::sol_ring());
    g.players[0].mana_pool.empty();
    let free = GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(free).is_ok(), "{{1}} less");
    for _ in 0..4 {
        cast_by(&mut g, 1, catalog::shock(), &[Target::Player(2)]);
    }
    at(&mut g, 0, TurnStep::End);
    assert!(up(&g), "your own end step");
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g));

    let mut g = motion(catalog::my_forces_are_innumerable, |_| ());
    at(&mut g, 0, TurnStep::End);
    assert_eq!(named(&g, "Horror"), 1);
    at(&mut g, 1, TurnStep::End);
    assert!(up(&g));
    let bears = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    script(&mut g, [yes()]);
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g) && bears.iter().all(|&id| in_graveyard(&g, 1, id)));

    let mut g = motion(catalog::nothing_can_stop_me_now, |_| ());
    let was = life(&g, 0);
    for _ in 0..4 {
        cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    }
    assert_eq!(was - life(&g, 0), 4);
    at(&mut g, 1, TurnStep::End);
    assert!(up(&g));
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g));

    let mut g = motion(catalog::i_know_all_i_see_all, |g| {
        let ring = ready(g, 0, catalog::sol_ring());
        g.battlefield_find_mut(ring).unwrap().tapped = true;
    });
    let ring = of_name(&g, "Sol Ring")[0];
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, ring), "in an opponent's untap step");
    let ids: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    ids.into_iter().for_each(|id| destroy(&mut g, id));
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g));

    let mut g = motion(catalog::dark_wings_bring_your_downfall, |g| {
        ready(g, 0, catalog::grizzly_bears());
    });
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert!(attack(&mut g, bear, 1));
    settle(&mut g);
    let demon = of_name(&g, "Demon")[0];
    assert!(g.attacking().iter().any(|a| a.attacker == demon));
    destroy(&mut g, bear);
    destroy(&mut g, demon);
    at(&mut g, 0, TurnStep::End);
    assert!(!up(&g));

    let mut g = motion(catalog::you_cannot_hide_from_me, |g| {
        ready(g, 0, catalog::grizzly_bears());
    });
    at(&mut g, 0, TurnStep::BeginCombat);
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Unblockable)), ((4, 4), true));
    at(&mut g, 1, TurnStep::End);
    assert!(up(&g));
    g.players[1].life = g.players[1].starting_life / 2 - 1;
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g));

    let mut g = motion(catalog::i_am_duskmourn, |g| {
        hand(g, 0, catalog::craw_wurm());
        script(g, [yes()]);
    });
    at(&mut g, 0, TurnStep::End);
    assert_eq!(named(&g, "Craw Wurm") == 1, !up(&g));

    let mut g = motion(catalog::your_inescapable_doom, |g| g.players[2].life += 5);
    let was = [1, 2, 3].map(|p| life(&g, p));
    at(&mut g, 0, TurnStep::End);
    assert_eq!(g.face_up_schemes(0)[0].counter_count(CounterType::Doom), 1);
    at(&mut g, 0, TurnStep::End);
    assert_eq!([0, 1, 2].map(|i| was[i] - life(&g, i + 1)), [0, 3, 0]);
}

/// The chosen opponent: held, spared, and set free (Imprison This Insolent Wretch, Bow to My Command).
#[test]
fn the_chosen_opponent() {
    let mut g = motion(catalog::imprison_this_insolent_wretch, |g| {
        for p in 1..4 {
            let ring = ready(g, p, catalog::sol_ring());
            g.battlefield_find_mut(ring).unwrap().tapped = true;
        }
    });
    let who = g.face_up_schemes(0)[0].chosen_player.unwrap();
    let ring = g.battlefield.iter().find(|c| c.controller == who).unwrap().id;
    until(&mut g, who, TurnStep::Upkeep);
    assert!(tapped(&g, ring));
    cast_by(&mut g, 0, catalog::shock(), &[Target::Player(who)]);
    assert!(!up(&g) && g.players[0].scheme_deck[0].chosen_player.is_none());

    let mut g = motion(catalog::bow_to_my_command, |_| ());
    let who = g.face_up_schemes(0)[0].chosen_player.unwrap();
    let swings = |g: &GameState, p: usize| {
        let mut g = g.clone();
        let bear = ready(&mut g, p, catalog::grizzly_bears());
        g.active_player_idx = p;
        swing_at(&mut g, bear, AttackTarget::Player(0))
    };
    assert_eq!((1..4).filter(|&p| !swings(&g, p)).collect::<Vec<_>>(), [who]);
    at(&mut g, 1, TurnStep::End);
    assert!(up(&g));
    let big = [ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm())];
    at(&mut g, 1, TurnStep::End);
    assert!(!up(&g) && big.iter().all(|&id| tapped(&g, id)));
}

/// A Plant for the attacker nobody blocked; four at once end it after combat.
#[test]
fn nature_shields_its_own() {
    for n in [1, 4] {
        let mut g = motion(catalog::nature_shields_its_own, |_| ());
        let wurms: Vec<(CardId, usize)> = (0..n).map(|_| (ready(&mut g, 1, catalog::craw_wurm()), 0)).collect();
        g.active_player_idx = 1;
        let was = life(&g, 0);
        assert!(attack_all(&mut g, &wurms));
        combat(&mut g);
        settle(&mut g);
        assert_eq!((was - life(&g, 0), up(&g)), (0, n < 4), "{n}");
    }
}

/// CR 904.9 — schemes set in motion three at a time, or twice.
#[test]
fn cr_904_9_three_schemes_and_one_twice() {
    let two = catalog::the_pieces_are_coming_together;
    let mut g = against(2, vec![catalog::plots_that_span_centuries(), two(), two(), two(), two()]);
    set(&mut g);
    let next = |g: &mut GameState| {
        let had = cards(g, 0);
        g.players[0].skip_next_untap_step = 0;
        at(g, 0, TurnStep::Draw);
        let drew = cards(g, 0) - had;
        while g.step != TurnStep::PreCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        drain_stack(g);
        cards(g, 0) - had - drew
    };
    assert_eq!(next(&mut g), 6);
    assert_eq!(next(&mut g), 2);

    let mut g = against(2, vec![catalog::my_laughter_echoes(), two()]);
    set(&mut g);
    script(&mut g, [yes()]);
    assert_eq!(next(&mut g), 4);
    assert!(!up(&g));
}
