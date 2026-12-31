//! CR 508.5 / 608.2h — what an attacker that has left combat was attacking.
//! "Defending player", "attacking that player" and "tapped and attacking" in
//! an attack trigger still name that player once the attacker is gone.

use super::GameState;
use super::types::{AttackTarget, TurnStep};
use super::effects::{EffectContext, EntityRef};
use crate::card::{CardId, CardInstance};
use crate::effect::Selector;
use smallvec::SmallVec;

impl GameState {
    /// What `attacker` is attacking, or was as it left combat.
    pub(crate) fn attack_or_last_known(&self, attacker: CardId) -> Option<AttackTarget> {
        let of = |a: &super::types::Attack| (a.attacker == attacker).then_some(a.target);
        self.attacking
            .iter()
            .find_map(of)
            .or_else(|| self.left_while_attacking.iter().rev().find_map(of))
            .or_else(|| self.removed_attacks.iter().rev().find_map(of))
    }

    /// What `id` is blocking (`as_blocker`) or being blocked by, or, once it has
    /// left combat, was (CR 113.7a): "destroy that creature" of a block trigger
    /// whose source was bounced in response.
    pub(crate) fn blocks_or_last_known(&self, id: CardId, as_blocker: bool) -> SmallVec<[CardId; 4]> {
        let mut out: SmallVec<[CardId; 4]> = if as_blocker {
            self.attackers_blocked_by(id).into()
        } else {
            self.blockers_of(id).into_iter().collect()
        };
        if out.is_empty() && !self.is_blocking(id) && !self.attacking.iter().any(|a| a.attacker == id) {
            out.extend(self.combat_blocks().iter().filter_map(|&(b, a)| {
                if as_blocker { (b == id).then_some(a) } else { (a == id).then_some(b) }
            }));
        }
        out
    }

    /// The card with that id, or the token of that id that left this turn, as it was.
    pub(crate) fn this_turns_card(&self, id: CardId) -> Option<&CardInstance> {
        self.find_card_anywhere(id).or_else(|| self.turn.gone_tokens.iter().rev().find(|c| c.id == id))
    }

    /// CR 603.7 / 510.2 — `DelayedKind::WhenCardDealtDamageThisTurn`, lethal damage included: one
    /// trigger for a combat step's damage, one for each other damage event.
    pub(crate) fn fire_dealt_damage_watches(&mut self, events: &[super::GameEvent]) {
        use super::types::DelayedKind as K;
        if !self.delayed_triggers.iter().any(|dt| matches!(dt.kind, K::WhenCardDealtDamageThisTurn(_) | K::WhenCardDealtDamageByAttackerThisTurn(_))) {
            return;
        }
        for dt in self.delayed_triggers.clone() {
            let (id, by_attacker) = match dt.kind {
                K::WhenCardDealtDamageThisTurn(id) => (id, false),
                K::WhenCardDealtDamageByAttackerThisTurn(id) => (id, true),
                _ => continue,
            };
            let (mut at_once, mut hits) = (0, Vec::new());
            for e in events {
                match e {
                    super::GameEvent::DamageDealt { to_card: Some(c), amount, combat, from_card, .. }
                        if *c == id && *amount > 0 && (!by_attacker || from_card.is_some_and(|a| self.is_or_was_attacking(a))) =>
                    {
                        if *combat { at_once += amount } else { hits.push(*amount) }
                    }
                    _ => {}
                }
            }
            hits.extend((at_once > 0).then_some(at_once));
            for amount in hits {
                self.push_stack(
                    super::TriggerPush::new(dt.source, dt.controller, dt.effect.clone())
                        .event_amount(amount)
                        .trigger_source(Some(EntityRef::Permanent(id)))
                        .build(),
                );
            }
        }
    }

    /// `id` was just exiled off the battlefield: the event, and its "from the battlefield"
    /// twin (Ketramose, Soulherder).
    pub(crate) fn push_exiled_off_field(&self, id: CardId, events: &mut Vec<super::GameEvent>) {
        events.push(super::GameEvent::PermanentExiled { card_id: id });
        let was = self.departed_snapshot(id).map(|c| c.controller).or_else(|| self.find_card_anywhere(id).map(|c| c.owner));
        if let Some(player) = was {
            events.push(super::GameEvent::CardExiledFrom { card_id: id, player, from: crate::effect::exile_from::BATTLEFIELD });
        }
    }

    /// `sel`, where a `BlockedAttacker` that has left still counts: its size is its last-known one (CR 608.2h).
    pub(crate) fn resolve_with_blocked_lki(&self, sel: &Selector, ctx: &EffectContext) -> Vec<EntityRef> {
        let found = self.resolve_selector(sel, ctx);
        let named = match sel {
            Selector::Take { inner, .. } => &**inner,
            s => s,
        };
        match ctx.source {
            Some(src) if found.is_empty() && matches!(named, Selector::BlockedAttacker) => {
                // Its blocker is one still, of nothing: what was declared says whom.
                self.combat_blocks().iter().filter(|b| b.0 == src).take(1).map(|b| EntityRef::Permanent(b.1)).collect()
            }
            _ => found,
        }
    }

    /// `attacker` left combat: nothing blocks it any more. CR 509.1g — what did
    /// is a blocking creature still, until combat ends or it leaves too (Hezrou,
    /// Goblin Swine-Rider). Commander games only; a duel forgets it, as its nets
    /// and traces were recorded.
    pub(crate) fn release_blockers_of(&mut self, attacker: CardId) {
        let stays = self.commander_game();
        self.block_map.retain(|_, atks| {
            atks.retain(|a| *a != attacker);
            stays || !atks.is_empty()
        });
    }

    /// Whether attackers were declared this combat, some of them perhaps gone
    /// since (CR 506.4): a creature can still be put into it attacking.
    pub(crate) fn combat_has_attackers(&self) -> bool {
        !self.attacking.is_empty()
            || (matches!(
                self.step,
                TurnStep::DeclareAttackers
                    | TurnStep::DeclareBlockers
                    | TurnStep::FirstStrikeDamage
                    | TurnStep::CombatDamage
            ) && self.players.get(self.active_player_idx).is_some_and(|p| p.attacked_this_turn))
    }

    /// The resolving ability's source as it is on the battlefield, or as it
    /// last was there (CR 113.7a) — "a token that's a copy of this creature".
    pub(crate) fn source_or_last_known(&self, id: CardId) -> Option<&CardInstance> {
        self.battlefield_find(id).or_else(|| self.departed_snapshot(id))
    }

    /// The resolving ability's source or subject that left the battlefield as
    /// other than the card it is now (a Clone, a transformed face, a token): what a
    /// "token that's a copy of it" copies (Molten Echoes, 2015-06-22). Otherwise
    /// the card itself, whose values no other effect touched.
    pub(crate) fn departed_as_something_else(&self, id: CardId) -> Option<&CardInstance> {
        self.lki_snapshot(id)
            .filter(|l| self.find_card_in_zones(id).is_none_or(|c| c.definition.name != l.definition.name))
    }

    /// Where the resolving ability's choices ("choose a color", "choose a card
    /// type") are kept: its source, or that source's last known information
    /// once it has left (Rith, the Awakener killed in response).
    pub(crate) fn source_choices(&self, id: CardId) -> Option<&CardInstance> {
        self.source_or_last_known(id)
            .or_else(|| self.scratch.spell_choices.as_deref().filter(|c| c.id == id))
            .or_else(|| self.find_card_anywhere(id))
    }

    /// Whose question it is, for the prompt: a permanent, a spell mid-resolution, or what either last was.
    pub(crate) fn asker_name(&self, source: Option<CardId>, known: Option<&'static str>) -> String {
        known.or_else(|| self.source_choices(source?).map(|c| c.definition.name)).unwrap_or_default().to_string()
    }

    /// "If a red card is discarded this way": some card was, by this resolution (Chandra Ablaze, empty-handed).
    pub(crate) fn discarded_this_resolution(&self) -> bool {
        self.scratch.cards_discarded_per_player_this_resolution.iter().any(|(_, n)| *n > 0)
    }

    /// The color the resolving effect's source had chosen for it.
    pub(crate) fn chosen_color_of(&self, ctx: &crate::game::effects::EffectContext) -> Option<crate::mana::Color> {
        self.source_choices(ctx.source?)?.chosen_color
    }

    /// [`Self::source_choices`] to write.
    /// An instant or sorcery is in no zone while it resolves: its choices ride
    /// the scratch ("choose a color", Wash Out).
    pub(crate) fn source_choices_mut(&mut self, id: CardId) -> Option<&mut CardInstance> {
        if self.battlefield_find(id).is_some() {
            return self.battlefield_find_mut(id);
        }
        if self.leaves_bf_lki.contains_key(&id) {
            return self.leaves_bf_lki.get_mut(&id);
        }
        // A scheme's choice is written on it, in the command zone.
        if self.command_card(id).is_some_and(|c| c.definition.is_scheme() || c.definition.is_vanguard()) {
            return self.command_card_mut(id);
        }
        if self.scratch.spell_choices.as_ref().is_none_or(|c| c.id != id) {
            let caster = self.scratch.resolving_source.as_ref().filter(|(rid, ..)| *rid == id)?.1;
            let definition = self.scratch.resolving_spell_snapshot.as_ref()?.definition.clone();
            self.scratch.spell_choices = Some(Box::new(CardInstance::new(id, definition, caster)));
        }
        self.scratch.spell_choices.as_deref_mut()
    }

    /// "If a creature dealt damage by this creature this turn would die, exile it instead": its own
    /// (Kumano's Pupils) or an attachment's, which reads its host (Kumano's Blessing).
    pub(crate) fn damage_exiles_what_it_kills(&self, source: CardId) -> bool {
        self.battlefield.iter().any(|c| {
            c.definition.damage_exiles_if_dies
                && (c.id == source || c.attached_to == Some(source))
                && !self.lost_all_abilities(c.id)
        })
    }

    /// The resolving ability's source left the battlefield, and what it exiles comes back by a
    /// second trigger of its own (Oblivion Ring, Fiend Hunter): that one has gone by with nothing to
    /// return, so the exile is for good (Fiend Hunter, 2011-09-22).
    pub(crate) fn departed_source_returns_by_trigger(&self, ctx: &crate::game::effects::EffectContext) -> bool {
        ctx.source.and_then(|s| self.departed_snapshot(s).or_else(|| self.find_card_anywhere(s))).is_some_and(|c| {
            self.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::ExileReturnIsLeaveTrigger))
        })
    }

    pub(crate) fn departed_snapshot(&self, id: CardId) -> Option<&CardInstance> {
        self.leaves_bf_lki.get(&id).or_else(|| self.died_card_snapshots.get(&id))
    }
}
