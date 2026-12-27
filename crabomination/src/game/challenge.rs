//! The Theros challenge decks: one seat is the Hydra, the Horde or Xenagos, and plays itself. What the inserts' rules say
//! happens each turn is a card in that seat's command zone; what they replace is here.
//!
//! The rules: <https://mtgpl.readthedocs.io/en/latest/THS_hydra.html> (and `BNG_horde`, `JOU_god`).

use serde::{Deserialize, Serialize};

use super::effects::EntityRef;
use super::{GameEvent, GameState};
use crate::card::{CardDefinition, CardId, CardInstance, CardType, CreatureType, EventKind, EventScope, EventSpec, SelectionRequirement as R, TriggeredAbility};
use crate::catalog;
use crate::effect::{Effect, PlayerRef, Predicate, Selector, Value, ZoneDest};
use crate::game::types::TurnStep;

/// Which of the three it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChallengeKind {
    /// Face the Hydra: win when a turn ends without a Head in play.
    Hydra,
    /// Battle the Horde: its library is its life.
    Horde,
    /// Defeat a God: Xenagos can leave only once his Revelers have.
    God,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    pub seat: usize,
    pub kind: ChallengeKind,
    /// Life it would have lost since the last sweep: cards off the Horde's library, damage to a Head.
    pub owed: u32,
}

impl ChallengeKind {
    pub const ALL: [Self; 3] = [Self::Hydra, Self::Horde, Self::God];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hydra => "Face the Hydra",
            Self::Horde => "Battle the Horde",
            Self::God => "Defeat a God",
        }
    }

    /// The usual difficulty: Heads to start with, turns before the Horde's first, Rollicking Throngs.
    pub fn usual_level(self) -> usize {
        match self {
            Self::Hydra | Self::God => 2,
            Self::Horde => 3,
        }
    }

    fn deck(self) -> Vec<CardDefinition> {
        match self {
            Self::Hydra => catalog::hydra_challenge_deck(),
            Self::Horde => catalog::horde_challenge_deck(),
            Self::God => catalog::god_challenge_deck(),
        }
    }

    /// The names that start on the battlefield.
    fn opening(self, level: usize) -> Vec<&'static str> {
        match self {
            Self::Hydra => vec!["Hydra Head"; level],
            Self::Horde => vec![],
            Self::God => [catalog::XENAGOS].into_iter().chain(std::iter::repeat_n("Rollicking Throng", level)).collect(),
        }
    }

    /// The insert, as a card in the seat's command zone. A trigger listed first resolves last.
    fn rules(self) -> CardDefinition {
        let on = |kind, effect| TriggeredAbility { event: EventSpec::new(kind, EventScope::YourControl), effect };
        let main = EventKind::StepBegins(TurnStep::PreCombatMain);
        let triggered_abilities = match self {
            Self::Hydra => {
                let head = || R::HasCreatureType(CreatureType::Head);
                let awake = |f: R| Value::count(Selector::EachPermanent(f.and(R::Untapped)));
                let elite = Value::Times(Value::Const(2).into(), awake(catalog::elite_head()).into());
                let bites = Effect::DealDamage {
                    to: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::Sum(vec![awake(R::HasName("Hydra Head".into())), elite]),
                };
                let mut grows = on(
                    EventKind::PermanentLeavesBattlefield,
                    Effect::LookTopPutMatchingOntoBattlefield {
                        count: Value::Const(2),
                        filter: head(),
                        then: None,
                        max: None,
                        tapped: false,
                        exile_rest: false,
                        rest_to_graveyard: true,
                        mandatory: true,
                    },
                );
                grows.event = grows.event.with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: head() });
                vec![on(main.clone(), bites), on(main, catalog::challenge_casts(1)), grows]
            }
            Self::Horde | Self::God => vec![on(main, catalog::challenge_casts(2))],
        };
        CardDefinition {
            name: self.label(),
            card_types: vec![CardType::Vanguard],
            // It has no hand.
            hand_modifier: -7,
            triggered_abilities,
            ..Default::default()
        }
    }
}

impl GameState {
    /// `seat` plays the challenge by itself against everyone else, who are one team. `level`: [`ChallengeKind::usual_level`].
    /// Before the opening hands are dealt.
    pub fn seat_challenge(&mut self, seat: usize, kind: ChallengeKind, level: usize) {
        let n = self.players.len();
        let rest: Vec<usize> = (0..n).filter(|&s| s != seat).collect();
        let sides = if seat == 0 { vec![vec![seat], rest] } else { vec![rest, vec![seat]] };
        let _ = self.assign_teams(sides);
        let p = &mut self.players[seat];
        p.library.clear();
        p.hand.clear();
        p.sideboard.clear();
        p.command.clear();
        p.commanders.clear();
        let mut deck = kind.deck();
        let mut opening = Vec::new();
        for name in kind.opening(level) {
            if let Some(at) = deck.iter().position(|d| d.name == name) {
                opening.push(deck.swap_remove(at));
            }
        }
        for def in deck {
            self.add_card_to_library(seat, def);
        }
        self.players[seat].library.shuffle(&mut self.rng.draw());
        for def in opening {
            let id = self.add_card_to_battlefield(seat, def);
            self.clear_sickness(id);
        }
        self.seat_vanguard(seat, kind.rules());
        if kind == ChallengeKind::Horde {
            // The heroes' first turns: everyone's one, then as many again as it skips.
            self.players[seat].skip_turns = level.saturating_sub(1) as u32;
        }
        self.challenge = Some(Challenge { seat, kind, owed: 0 });
        self.set_starting_player((seat + 1) % n);
    }

    /// A Hero of the Hero's Path, on the battlefield as the game begins.
    pub fn seat_hero(&mut self, seat: usize, def: CardDefinition) -> CardId {
        let (hand, life) = (def.hand_modifier, def.life_modifier);
        let p = &mut self.players[seat];
        if let Some(max) = p.max_hand_size.as_mut() {
            *max = max.saturating_add_signed(hand as isize);
        }
        p.life += life;
        p.starting_life += life;
        p.life_at_turn_start += life;
        let id = self.add_card_to_battlefield(seat, def);
        self.clear_sickness(id);
        id
    }

    /// Whether `seat` plays a challenge deck.
    pub fn is_challenge_seat(&self, seat: usize) -> bool {
        self.challenge.is_some_and(|ch| ch.seat == seat)
    }

    /// "You can attack Heads directly", "you attack Xenagos Ascended and his Revelers directly": the Horde alone is
    /// attacked as a player is.
    pub(crate) fn attacked_directly(&self, c: &CardInstance) -> bool {
        self.challenge.is_some_and(|ch| ch.kind != ChallengeKind::Horde && c.controller == ch.seat) && self.computed_is_creature(c)
    }

    /// Whether the challenge's own seat can't be attacked, only what it controls.
    pub(crate) fn challenge_hides_behind_its_own(&self, seat: usize) -> bool {
        self.challenge.is_some_and(|ch| ch.seat == seat && ch.kind != ChallengeKind::Horde)
    }

    /// Who defends an attacked battle, or a creature attacked directly (CR 508.5).
    pub(crate) fn battle_defender(&self, c: &CardInstance) -> Option<usize> {
        c.protected_by.or_else(|| self.attacked_directly(c).then_some(c.controller))
    }

    /// "If the Hydra would be dealt damage, instead deal that much damage to a Head of your choice."
    pub(crate) fn head_taking_damage(&mut self, seat: usize, amount: u32) -> Option<CardId> {
        let ch = self.challenge.filter(|ch| ch.seat == seat && ch.kind == ChallengeKind::Hydra)?;
        let left = |g: &Self, id| g.computed_permanent(id).map_or(0, |cp| cp.toughness) - g.battlefield_find(id).map_or(0, |c| c.damage as i32);
        let mut heads: Vec<(bool, i32, CardId)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == ch.seat && self.attacked_directly(c))
            .map(|c| (left(self, c.id) > amount as i32, left(self, c.id), c.id))
            .collect();
        // One it kills, the sturdiest of those; else the nearest to falling.
        heads.sort_by_key(|&(stands, left, id)| (stands, if stands { left } else { -left }, id));
        let ids: Vec<CardId> = heads.iter().map(|h| h.2).collect();
        let hero = if self.same_team(self.active_player_idx, seat) { (seat + 1) % self.players.len() } else { self.active_player_idx };
        let ask = format!("Deal {amount} damage to which Head?");
        self.person_picks(hero, None, ask, &ids, (1, 1), crate::decision::PickValue::Cost)
            .and_then(|picked| picked.first().copied())
            .or_else(|| ids.first().copied())
    }

    /// Where a permanent of the challenge's own goes instead: into its graveyard, wherever else it was bound but a library
    /// (a Head, even then). `None`: `dest` stands.
    pub(crate) fn challenge_grave(&self, id: CardId, dest: &ZoneDest) -> Option<ZoneDest> {
        let ch = self.challenge?;
        let keeps = match dest {
            ZoneDest::Graveyard | ZoneDest::Battlefield { .. } => true,
            ZoneDest::Library { .. } => ch.kind != ChallengeKind::Hydra,
            _ => false,
        };
        (!keeps && self.battlefield.find_by_id(id).is_some_and(|c| c.owner == ch.seat)).then_some(ZoneDest::Graveyard)
    }

    /// "Xenagos Ascended can't leave the battlefield as long as a Reveler is on the battlefield."
    pub(crate) fn held_by_the_revel(&self, id: CardId) -> bool {
        self.challenge.is_some_and(|ch| ch.kind == ChallengeKind::God)
            && self.battlefield.find_by_id(id).is_some_and(|c| c.definition.name == catalog::XENAGOS)
            && self.battlefield.iter().any(|c| c.definition.subtypes.creature_types.contains(&CreatureType::Reveler))
    }

    /// State-based: what the seat's lost life costs it, and whether the challenge is won.
    pub(crate) fn settle_challenge(&mut self, events: &mut Vec<GameEvent>) {
        let Some(ch) = self.challenge else { return };
        if ch.owed > 0 {
            self.challenge = Some(Challenge { owed: 0, ..ch });
            match ch.kind {
                ChallengeKind::Horde => {
                    let ctx = super::effects::EffectContext::for_ability(CardId(0), ch.seat, None);
                    let mill = Effect::Mill { who: Selector::You, amount: Value::Const(ch.owed as i32) };
                    let _ = self.run_effect(&mill, &ctx, events);
                }
                ChallengeKind::Hydra => {
                    if let Some(head) = self.head_taking_damage(ch.seat, ch.owed) {
                        self.deal_damage_to_from(EntityRef::Permanent(head), ch.owed, None, events);
                    }
                }
                ChallengeKind::God => {}
            }
        }
        if ch.kind == ChallengeKind::Horde
            && self.players[ch.seat].library.is_empty()
            && self.stack.is_empty()
            && !self.battlefield.iter().any(|c| c.controller == ch.seat && self.computed_is_creature(c))
        {
            self.challenge_is_won();
        }
    }

    /// "At the end of any turn, if there are no Heads on the battlefield, you win!"
    pub(crate) fn challenge_turn_ends(&mut self) {
        if self.challenge.is_some_and(|ch| ch.kind == ChallengeKind::Hydra)
            && !self.battlefield.iter().any(|c| c.definition.subtypes.creature_types.contains(&CreatureType::Head))
        {
            self.challenge_is_won();
        }
    }

    fn challenge_is_won(&mut self) {
        let Some(ch) = self.challenge else { return };
        self.players[ch.seat].eliminated = true;
        self.players[ch.seat].loss_cause.get_or_insert(crate::player::LossCause::Other);
    }
}
