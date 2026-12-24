//! Vedalken Squirrel-Whacker's dice. `Effect::RollDiceSetBasePt` — "as this
//! creature enters, roll a d`sides` twice; its base power becomes the first
//! result and its base toughness the second" — and
//! `StaticEffect::MayExchangeD6WithSelfBasePt`, the replacement on each d6
//! its controller rolls: "you may exchange one result with this creature's
//! base power or base toughness" (CR 706.6). The base P/T is one layer-7b
//! set the creature owns, rewritten in place by an exchange. A person is asked
//! each time; every other seat swaps a 1 or 2 for a base stat of 5 or more.

use crate::card::{CardId, StaticEffect};
use crate::game::effects::EffectContext;
use crate::game::layers::{AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification, PtSublayer};
use crate::game::{GameError, GameEvent, GameState};

/// A roll at most this low is worth trading away.
const LOW_ROLL: u8 = 2;
/// A base stat at least this high is worth trading for a low roll.
const HIGH_STAT: i32 = 5;

impl GameState {
    /// CR 706.3a — one roll of `faces` triggers whatever watches rolls: once
    /// for the roll, once for each die, once for each natural maximum.
    pub(super) fn announce_roll(&mut self, player: usize, sides: u8, faces: &[u8], events: &mut Vec<GameEvent>) {
        if faces.is_empty() {
            return;
        }
        if self.last_roll_naturals != faces {
            self.last_roll_naturals = faces.to_vec();
        }
        events.push(GameEvent::DiceRolled {
            player,
            count: faces.len() as u32,
            high: faces.iter().copied().max().unwrap_or(0),
        });
        for &result in faces {
            events.push(GameEvent::DieResult { player, result });
            if result == sides {
                events.push(GameEvent::RolledNaturalMax { player });
            }
        }
    }

    pub(super) fn roll_dice_set_base_pt(
        &mut self,
        sides: u8,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(source) = ctx.source else { return Ok(()) };
        let sides = sides.max(2);
        let a = self.roll_one_die(ctx.controller, sides);
        let b = self.roll_one_die(ctx.controller, sides);
        self.announce_roll(ctx.controller, sides, &[a, b], events);
        let timestamp = self.next_timestamp();
        self.add_continuous_effect(ContinuousEffect {
            timestamp,
            source,
            affected: AffectedPermanents::just(source),
            layer: Layer::L7PowerTough,
            sublayer: Some(PtSublayer::SetValue),
            duration: EffectDuration::Indefinite,
            modification: Modification::SetPowerToughness(a as i32, b as i32),
        });
        Ok(())
    }

    /// CR 706.6 — a d6 `player` just rolled, after any exchange with the base
    /// P/T of a Squirrel-Whacker they control.
    pub(crate) fn exchange_d6_with_base_pt(&mut self, player: usize, mut face: u8) -> u8 {
        let person = self.poses_to_person(player);
        if face > LOW_ROLL && !person {
            return face;
        }
        let whackers: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| {
                c.controller == player
                    && self.live_statics(c)
                        .iter()
                        .any(|sa| matches!(sa.effect, StaticEffect::MayExchangeD6WithSelfBasePt))
            })
            .map(|c| c.id)
            .collect();
        for id in whackers {
            let set = self.continuous_effects.iter().rposition(|e| {
                e.source == id
                    && e.sublayer == Some(PtSublayer::SetValue)
                    && matches!(e.modification, Modification::SetPowerToughness(..))
            });
            let Some(set) = set else { continue };
            let Modification::SetPowerToughness(p, t) = self.continuous_effects[set].modification else { continue };
            // 0 keeps the roll, 1 takes the base power for it, 2 the toughness.
            let options = || {
                vec![
                    format!("Keep the {face}"),
                    format!("Exchange it with base power {p}"),
                    format!("Exchange it with base toughness {t}"),
                ]
            };
            let headless = if face > LOW_ROLL || p.max(t) < HIGH_STAT { 0 } else if p >= t { 1 } else { 2 };
            let pick = self.person_picks_option(player, Some(id), "You rolled a six-sided die", 3, options).unwrap_or(headless);
            if pick == 0 {
                continue;
            }
            let rolled = i32::from(face);
            let (taken, left) = if pick == 1 { (p, (rolled, t)) } else { (t, (p, rolled)) };
            self.continuous_effects[set].modification = Modification::SetPowerToughness(left.0, left.1);
            face = taken.clamp(0, i32::from(u8::MAX)) as u8;
            if !person {
                break;
            }
        }
        face
    }

    /// CR 706.6 — Monitor Monitor's paid reroll of a low die `player` rolled,
    /// once each turn per Monitor. A person is asked die by die; any other seat
    /// rerolls a face in the bottom third.
    pub(crate) fn paid_die_reroll(&mut self, player: usize, sides: u8, face: u8) -> u8 {
        let low = u32::from(face) * 3 <= u32::from(sides);
        if !low && !self.poses_to_person(player) {
            return face;
        }
        let slot = crate::game::DONE_THIS_TURN_SLOT;
        let monitor = self.battlefield.iter().find_map(|c| {
            (c.controller == player && !self.triggered_once_per_turn_used.contains(&(c.id, slot)))
                .then(|| {
                    self.live_statics(c).iter().find_map(|sa| match sa.effect {
                        StaticEffect::MayPayToRerollDieOncePerTurn { generic } => Some((c.id, generic)),
                        _ => None,
                    })
                })
                .flatten()
        });
        let Some((id, generic)) = monitor else { return face };
        let prompt = format!("You rolled a {face} on a d{sides}: pay {{{generic}}} to reroll it?");
        if !self.person_says(player, Some(id), prompt, crate::decision::OptionalKind::default()).unwrap_or(low) {
            return face;
        }
        if !self.pay_generic(player, generic) {
            return face;
        }
        self.triggered_once_per_turn_used.insert((id, slot));
        let rolled = rand::RngExt::random_range(&mut self.rng.draw(), 1..=sides);
        match self.decider.decide(&crate::decision::Decision::DieRoll { player, sides, rolled }) {
            crate::decision::DecisionAnswer::DieRoll(f) => f.clamp(1, sides),
            _ => rolled,
        }
    }
}
