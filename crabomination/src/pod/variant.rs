//! `CRAB_POD_VARIANT=<name>`: the pod's decks under another multiplayer
//! variant or option (CR 801-811, 901, 904). A sweep tool — a plain pod only
//! plays Free-for-All Commander, so the team, range, plane and scheme code met
//! no bot. A seat count a variant can't hold plays the plain pod.

use rand::seq::SliceRandom;

use crate::card::CardDefinition;
use crate::catalog;
use crate::format::Format;
use crate::game::{AttackOption, GameState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Variant {
    /// CR 810 with Commander decks: shared turns, 60 shared life.
    TwoHeadedGiant,
    /// CR 809, three seats a team.
    Emperor,
    /// CR 807.
    GrandMelee,
    /// CR 811, two teams.
    AlternatingTeams,
    /// CR 808: two teams seated together, their own turns.
    TeamVsTeam,
    /// CR 801 at range 1.
    LimitedRange,
    /// CR 803.
    AttackLeft,
    AttackRight,
    /// CR 804, with teams.
    DeployCreatures,
    /// CR 901, each seat with its own planar deck.
    Planechase,
    /// CR 904, seat 0 the archenemy.
    Archenemy,
}

const ALL: &[(&str, Variant)] = &[
    ("2hg", Variant::TwoHeadedGiant),
    ("emperor", Variant::Emperor),
    ("grand", Variant::GrandMelee),
    ("alternating", Variant::AlternatingTeams),
    ("teams", Variant::TeamVsTeam),
    ("range1", Variant::LimitedRange),
    ("left", Variant::AttackLeft),
    ("right", Variant::AttackRight),
    ("deploy", Variant::DeployCreatures),
    ("planechase", Variant::Planechase),
    ("archenemy", Variant::Archenemy),
];

/// Read once; an unknown name stops the run rather than sweeping plain pods.
pub(crate) fn from_env() -> Option<Variant> {
    static ON: std::sync::OnceLock<Option<Variant>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let name = std::env::var("CRAB_POD_VARIANT").ok().filter(|n| !n.is_empty())?;
        let names: Vec<&str> = ALL.iter().map(|v| v.0).collect();
        let found = ALL.iter().find(|v| v.0 == name).map(|v| v.1);
        assert!(found.is_some(), "CRAB_POD_VARIANT={name}: one of {names:?}");
        found
    })
}

fn planes() -> Vec<CardDefinition> {
    vec![
        catalog::academy_at_tolaria_west(),
        catalog::krosa(),
        catalog::lethe_lake(),
        catalog::panopticon(),
        catalog::sanctum_of_serra(),
        catalog::the_eon_fog(),
        catalog::the_fourth_sphere(),
        catalog::the_hippodrome(),
        catalog::goldmeadow(),
        catalog::shiv(),
        catalog::fields_of_summer(),
        catalog::naar_isle(),
        catalog::undercity_reaches(),
        catalog::planewide_disaster(),
        catalog::mutual_epiphany(),
    ]
}

fn schemes() -> Vec<CardDefinition> {
    let one = [
        catalog::i_delight_in_your_convulsions(),
        catalog::delight_in_the_hunt(),
        catalog::evil_comes_to_fruition(),
        catalog::kneel_before_my_legions(),
        catalog::all_in_good_time(),
        catalog::embrace_my_diabolical_vision(),
        catalog::fear_my_authority(),
        catalog::i_bask_in_your_silent_awe(),
    ];
    // CR 904.3 — at least twenty, no more than two of one name.
    one.iter().chain(&one).cloned().collect()
}

impl Variant {
    /// Set up before the mulligans, with every seat's deck loaded.
    pub(crate) fn apply(self, g: &mut GameState) {
        let n = g.players.len();
        let halves = |n: usize| vec![(0..n / 2).collect::<Vec<_>>(), (n / 2..n).collect()];
        match self {
            Variant::TwoHeadedGiant if n >= 4 && n.is_multiple_of(2) => {
                g.apply_format(Format::TwoHeadedGiant);
                g.priority_to_actor = true;
                for p in &mut g.players {
                    p.life = 60;
                    p.starting_life = 60;
                    p.life_at_turn_start = 60;
                }
                for t in &mut g.teams {
                    t.shared_life = Some(60);
                }
            }
            Variant::Emperor if n >= 6 && n.is_multiple_of(3) => g.set_emperor_variant(n / 3, 3),
            Variant::GrandMelee if n >= 3 => g.set_grand_melee_variant(),
            Variant::AlternatingTeams if n >= 4 && n.is_multiple_of(2) => g.set_alternating_teams(2, n / 2),
            Variant::TeamVsTeam if n >= 4 => {
                let _ = g.assign_teams(halves(n));
            }
            Variant::LimitedRange if n >= 3 => {
                g.range_of_influence = Some(1);
                g.refresh_range_matrix();
            }
            Variant::AttackLeft => g.attack_option = AttackOption::AttackLeft,
            Variant::AttackRight => g.attack_option = AttackOption::AttackRight,
            Variant::DeployCreatures if n >= 4 => {
                let _ = g.assign_teams(halves(n));
                g.deploy_creatures = true;
            }
            Variant::Planechase => {
                for seat in 0..n {
                    let mut deck = planes();
                    deck.shuffle(&mut g.rng.draw());
                    g.seat_planar_deck(seat, deck);
                }
                g.set_starting_plane(g.active_player_idx);
            }
            Variant::Archenemy if n >= 3 => {
                let mut deck = schemes();
                deck.shuffle(&mut g.rng.draw());
                g.seat_archenemy(0, deck);
                // CR 904.13b — Archenemy Commander: 60 life a side.
                for p in &mut g.players {
                    p.life = 60;
                    p.starting_life = 60;
                    p.life_at_turn_start = 60;
                }
                if let Some(team) = g.teams.iter_mut().find(|t| t.members.len() > 1) {
                    team.shared_life = Some(60);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pod::{Pilot, build_pod_template, play_pod_game_observed, pod_field};
    use crate::recommend::StopReason;

    /// Every variant plays the opening turns of a bot game with no panic and
    /// no stall (CR 801-811, 901, 904); whole games are the sweep's.
    #[test]
    fn every_multiplayer_variant_plays_a_pod_game() {
        std::thread::scope(|s| {
            for &(name, v) in ALL {
                s.spawn(move || {
                    let mut t = build_pod_template(&pod_field(if v == Variant::Emperor { 6 } else { 4 }));
                    t.rng.reseed(5);
                    v.apply(&mut t);
                    let seats = t.players.len();
                    let o = play_pod_game_observed(&t, &vec![Pilot::default(); seats], 60, 5, None, None, None);
                    assert!(matches!(o.stop, StopReason::GameOver | StopReason::ActionCap), "{name}: {:?}", o.stop);
                });
            }
        });
    }

    /// CR 807.3 — a Grand Melee's seating draw takes each deck along with its
    /// player: every card is owned by the seat it now sits in.
    #[test]
    fn cr_807_3_a_seating_draw_moves_every_loaded_card() {
        let mut g = build_pod_template(&pod_field(4));
        g.rng.reseed(7);
        Variant::GrandMelee.apply(&mut g);
        for (seat, p) in g.players.iter().enumerate() {
            assert!(p.library.iter().chain(p.command.iter()).all(|c| c.owner == seat && c.controller == seat));
            assert!(p.commanders.iter().all(|id| p.command.iter().any(|c| c.id == *id)));
        }
    }
}
