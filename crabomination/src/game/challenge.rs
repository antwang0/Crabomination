//! The Theros challenge decks (Face the Hydra, Battle the Horde, Defeat a God): one seat's deck plays itself against the
//! others, the heroes. The turn it takes is a card in its command zone (`catalog::face_the_hydra` and its kin); here are
//! the table and the rules of the playmats no card can carry:
//!
//! - It has no life total. What the Horde would lose it mills; what the Hydra would lose a Head of a hero's choice is dealt,
//!   and what Xenagos would, Xenagos Ascended. `life` is what is left to get through, for the views and the bots.
//! - It draws nothing. Its permanents go to its graveyard, wherever they are sent.
//! - Its creatures may be attacked themselves (not the Horde's), and nobody chooses to attack or block with them.
//!
//! The heroes are a team that takes its turns one after another; more than one share a life total against the Horde.

use serde::{Deserialize, Serialize};

use crate::card::{CardDefinition, CardId, CardInstance, CardType, Keyword, Zone};
use crate::catalog;
use crate::effect::{Effect, PlayerRef, Selector, Value};
use crate::game::types::{GameEvent, PendingTriggerPush, StackItem};
use crate::game::GameState;
use crate::variant::Difficulty;

/// Which deck plays itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeKind {
    Hydra,
    Horde,
    Xenagos,
}

/// The challenge a game is ([`GameState::seat_challenge`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    pub kind: ChallengeKind,
    pub seat: usize,
    /// The deck's own cards: every id from the first to before the second.
    cards: (u32, u32),
    /// `life` as [`GameState::settle_challenge`] left it.
    life: i32,
}

impl ChallengeKind {
    fn rules(self, heroes: usize) -> CardDefinition {
        match self {
            Self::Hydra => catalog::face_the_hydra(),
            Self::Horde => catalog::battle_the_horde(1 + heroes as i32),
            Self::Xenagos => catalog::defeat_a_god(),
        }
    }

    fn deck(self) -> Vec<CardDefinition> {
        match self {
            Self::Hydra => catalog::hydra_deck(),
            Self::Horde => catalog::horde_deck(),
            Self::Xenagos => catalog::xenagos_deck(),
        }
    }

    /// What of the deck is on the battlefield as the game begins, by name.
    fn vanguard(self, difficulty: Difficulty) -> Vec<(&'static str, usize)> {
        let more = difficulty as usize;
        match self {
            Self::Hydra => vec![("Hydra Head", 2 + more)],
            Self::Horde => vec![],
            Self::Xenagos => vec![("Xenagos Ascended", 1), ("Rollicking Throng", 1 + more)],
        }
    }

    /// What the heroes call it.
    fn name(self) -> &'static str {
        match self {
            Self::Hydra => "The Hydra",
            Self::Horde => "The Horde",
            Self::Xenagos => "Xenagos",
        }
    }

    /// The Hero cards a hero may start with.
    pub fn heroes_allowed(self) -> usize {
        if self == Self::Hydra { 2 } else { 3 }
    }
}

impl GameState {
    /// Make `seat` the challenge deck's, whatever it held, and the others its heroes, before opening hands are dealt. The
    /// heroes go first, `seat` last; the Horde's first turn comes after some of theirs.
    pub fn seat_challenge(&mut self, kind: ChallengeKind, difficulty: Difficulty, seat: usize) {
        let heroes: Vec<usize> = (0..self.players.len()).filter(|&p| p != seat).collect();
        let me = &mut self.players[seat];
        me.library.clear();
        me.hand.clear();
        me.command.clear();
        me.commanders.clear();
        me.commander_identity = Default::default();
        me.sideboard.clear();
        me.name = kind.name().into();
        let mut deck = kind.deck();
        let mut out = Vec::new();
        for (name, copies) in kind.vanguard(difficulty) {
            for _ in 0..copies {
                let i = deck.iter().position(|d| d.name == name).expect("a card of the deck");
                out.push(deck.swap_remove(i));
            }
        }
        let first = self.next_id;
        for def in out {
            self.add_card_to_battlefield(seat, def);
        }
        for def in deck {
            let id = self.next_id();
            self.players[seat].library.push(CardInstance::new(id, def, seat));
        }
        let cards = (first, self.next_id);
        self.shuffle_library_silently(seat);
        self.seat_conspiracy(seat, kind.rules(heroes.len()), None);

        let first_hero = (seat + 1) % self.players.len();
        let shared = (kind == ChallengeKind::Horde && heroes.len() > 1).then(|| self.players[first_hero].life);
        let _ = self.assign_teams(vec![heroes.clone(), vec![seat]]);
        if let Some(team) = self.teams.iter_mut().find(|t| t.members == heroes) {
            team.shared_life = shared;
        }
        self.set_starting_player(first_hero);
        if kind == ChallengeKind::Horde {
            self.players[seat].skip_turns = 3 - difficulty as u32;
        }
        self.challenge = Some(Challenge { kind, seat, cards, life: 0 });
        self.settle_challenge(&mut Vec::new());
    }

    /// Put `def`, a Hero card, on the battlefield for `seat` before the game begins.
    pub fn seat_hero(&mut self, seat: usize, def: CardDefinition) -> CardId {
        let life = def.life_modifier;
        let id = self.add_card_to_battlefield(seat, def);
        self.players[seat].starting_life = self.players[seat].starting_life.saturating_add(life);
        let total = self.effective_life(seat).saturating_add(life);
        self.set_life(seat, total);
        self.players[seat].life_at_turn_start = total;
        id
    }

    /// The seat of the challenge deck, if this is such a game.
    pub fn challenge_seat(&self) -> Option<usize> {
        self.challenge.as_ref().map(|c| c.seat)
    }

    /// `id` is a card of the challenge deck.
    pub(crate) fn of_challenge(&self, id: CardId) -> bool {
        self.challenge.as_ref().is_some_and(|c| (c.cards.0..c.cards.1).contains(&id.0))
    }

    /// `card` may be attacked itself: a creature of the Hydra's or of Xenagos's.
    pub(crate) fn attackable_creature(&self, card: &CardInstance) -> bool {
        self.challenge.as_ref().is_some_and(|c| c.kind != ChallengeKind::Horde && c.seat == card.controller)
            && self.computed_has_card_type(card, CardType::Creature)
    }

    /// Nobody chooses to attack with the deck's creatures: Heads never do, the others when a card says so.
    pub(crate) fn challenge_holds_back(&self, card: &CardInstance, kws: &[Keyword]) -> bool {
        self.challenge.as_ref().is_some_and(|c| {
            c.seat == card.controller && (c.kind == ChallengeKind::Hydra || !kws.contains(&Keyword::MustAttack))
        })
    }

    /// Where a permanent of the deck goes for `to`: "If one would move to any zone other than the graveyard, instead …".
    pub(crate) fn challenge_destination(&self, id: CardId, to: Zone) -> Option<Zone> {
        if to == Zone::Graveyard || !self.of_challenge(id) {
            return None;
        }
        let kept = to == Zone::Library && self.challenge.as_ref().is_some_and(|c| c.kind != ChallengeKind::Hydra);
        (!kept).then_some(Zone::Graveyard)
    }

    /// `StaticEffect::CantLeaveWhile`: `id` stays where it is.
    pub(crate) fn cant_leave(&self, id: CardId) -> bool {
        self.battlefield.find_by_id(id).is_some_and(|c| {
            self.live_statics(c).iter().any(|sa| {
                matches!(&sa.effect, crate::effect::StaticEffect::CantLeaveWhile { filter }
                    if self.battlefield.iter().any(|o| {
                        self.evaluate_requirement_static(filter, &crate::game::Target::Permanent(o.id), c.controller, Some(id))
                    }))
            })
        })
    }

    /// What there is left to get through: 0 beats the Horde.
    fn challenge_life(&self, c: &Challenge) -> i32 {
        let left = |p: &CardInstance| {
            let t = self.computed_permanent(p.id).map_or(p.toughness(), |cp| cp.toughness);
            t.saturating_sub(p.damage as i32).max(1)
        };
        let bodies = || self.battlefield.iter().filter(|p| p.controller == c.seat && self.computed_is_creature(p));
        match c.kind {
            ChallengeKind::Horde => {
                let cast = self.stack.iter().filter(|s| matches!(s, StackItem::Spell { caster, .. } if *caster == c.seat));
                (self.players[c.seat].library.len() + bodies().count() + cast.count()) as i32
            }
            _ => bodies().map(left).fold(0i32, i32::saturating_add).max(1),
        }
    }

    /// Part of every state-based sweep: what the deck lost since the last one is milled or dealt to a creature, and `life`
    /// says again what is left.
    pub(crate) fn settle_challenge(&mut self, events: &mut Vec<GameEvent>) {
        let Some(c) = self.challenge.clone() else { return };
        if !self.players[c.seat].is_alive() {
            return;
        }
        let lost = c.life.saturating_sub(self.players[c.seat].life).max(0);
        if lost > 0 {
            match c.kind {
                ChallengeKind::Horde => {
                    let mill = Effect::Mill { who: Selector::Player(PlayerRef::Seat(c.seat)), amount: Value::Const(lost) };
                    let ctx = crate::game::effects::EffectContext::for_spell(c.seat, None, 0, 0);
                    let _ = self.run_effect(&mill, &ctx, events);
                }
                kind => self.pass_on_challenge_damage(kind, c.seat, lost),
            }
        }
        let life = self.challenge_life(&c);
        self.players[c.seat].life = life;
        if self.challenge.as_ref().is_some_and(|c| c.life != life)
            && let Some(c) = self.challenge.as_mut()
        {
            c.life = life;
        }
    }

    /// "If the Hydra would be dealt damage or lose life, instead deal that much damage to a Head of your choice."
    fn pass_on_challenge_damage(&mut self, kind: ChallengeKind, seat: usize, amount: i32) {
        let Some(source) = self.players[seat].command.first().map(|c| c.id) else { return };
        let body = match kind {
            ChallengeKind::Hydra => crate::card::SelectionRequirement::HasCreatureType(crate::card::CreatureType::Head),
            _ => crate::card::SelectionRequirement::HasName("Xenagos Ascended".into()),
        };
        let hit = Effect::DealDamage { to: crate::effect::shortcut::chosen_one(), amount: Value::Const(amount) };
        let effect =
            crate::effect::shortcut::choose_one_then(Selector::EachPermanent(body), PlayerRef::HostileOpponent, hit);
        self.push_pending_trigger(
            PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                actor: None,
                source,
                controller: seat,
                effect,
                subject: None,
                event_amount: 0,
                mode: None,
                intervening_if: None,
            },
            None,
        );
    }

    /// `Effect::CastTopOfLibrary`: the top `count` cards are revealed, then each is cast, the last of them on top.
    pub(crate) fn cast_top_of_library(
        &mut self,
        count: usize,
        ctx: &crate::game::effects::EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), crate::game::GameError> {
        let top: Vec<(CardId, &'static str, bool)> = self.players[ctx.controller]
            .library
            .iter()
            .take(count)
            .map(|c| (c.id, c.definition.name, c.definition.is_land()))
            .collect();
        for &(_, name, land) in &top {
            events.push(GameEvent::TopCardRevealed { player: ctx.controller, card_name: name, is_land: land });
        }
        let casts = top.into_iter().map(|(card, ..)| Effect::CastFreeNaming {
            card,
            player: ctx.controller,
            zone: Zone::Library,
            exile_after: false,
            fits: Some(Box::new(crate::card::SelectionRequirement::Any)),
        });
        self.run_effect(&Effect::Seq(casts.collect()), ctx, events)
    }
}
