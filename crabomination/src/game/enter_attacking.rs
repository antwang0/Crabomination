//! CR 508.4 — a permanent put onto the battlefield attacking (Mobilize,
//! Myriad, Ninjutsu, "create a token that's tapped and attacking") was never
//! declared as an attacker, so "whenever ~ attacks" doesn't trigger. Every
//! such site funnels here so none emits `GameEvent::AttackerDeclared`
//! (otherwise General Kreat's tokens minted tokens without bound).
//!
//! Also the CR 506.3 read of an attack's defender ("creatures attacking you").

use super::GameState;
use super::effects::EffectContext;
use super::types::{Attack, AttackTarget, GameError, Target};
use crate::card::{CardId, CardType};
use crate::effect::{Effect, Selector};

impl GameState {
    /// `Effect::JoinCombatAttackingChosen` — CR 508.4: each of `what` not yet
    /// attacking joins combat tapped, attacking a defending player (any
    /// opponent, CR 802.2) or planeswalker of theirs its controller chooses.
    /// Headless, and the default, is the source's defender, else the first
    /// player being attacked, else the first opponent in turn order. The asks
    /// come first and are replayed by a re-run, which names the movers it
    /// resolved.
    pub(crate) fn join_combat_attacking_chosen(
        &mut self,
        what: &Selector,
        cleanup: crate::effect::AttackingTokenCleanup,
        tap: bool,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Result<(), GameError> {
        // Only once attackers have been declared this combat (CR 508.4). A
        // re-run after combat ended while the pick waited is moot, and its
        // logged pick goes with it.
        let declared = matches!(
            self.step,
            crate::game::types::TurnStep::DeclareAttackers
                | crate::game::types::TurnStep::DeclareBlockers
                | crate::game::types::TurnStep::FirstStrikeDamage
                | crate::game::types::TurnStep::CombatDamage
                | crate::game::types::TurnStep::EndCombat
        );
        // A re-run (its pick logged) that finds combat emptied meanwhile is
        // moot too (CR 506.4 — the attackers it would join are gone).
        let outlived = self.attacking.is_empty() && !self.scratch.resolution_answer_log.is_empty();
        if !declared || outlived {
            self.clear_answer_log();
            return Ok(());
        }
        let movers: Vec<(CardId, usize)> = self
            .resolve_selector(what, ctx)
            .into_iter()
            .filter_map(|e| e.as_card_id())
            .filter(|id| !self.attacking.iter().any(|a| a.attacker == *id))
            .filter_map(|id| self.battlefield_find(id).map(|c| (id, c.controller)))
            .collect();
        let source_target = ctx
            .source
            .and_then(|src| self.attack_or_last_known(src))
            .filter(|t| self.defender_for(*t).is_some());
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut picks: Vec<(CardId, AttackTarget)> = Vec::new();
        for &(id, controller) in &movers {
            let Some(legal) = self.enters_attacking_options(controller, source_target) else { continue };
            let default = legal[0].clone();
            let ask = legal.len() > 1
                && (self.seat_prompts(controller) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto));
            let pick = if ask {
                let ids: Vec<CardId> = movers.iter().map(|m| m.0).collect();
                let Some(t) = self.ask_seat_target_logged(
                    &mut cursor,
                    controller,
                    "Choose what it's attacking".into(),
                    source,
                    legal,
                    effect,
                ) else {
                    super::effects::rewrap_parked(&mut self.suspend_signal, |_| {
                        let what = Selector::ExactObjects(ids);
                        if tap {
                            Effect::JoinCombatAttackingChosen { what, cleanup }
                        } else {
                            Effect::JoinCombatAttackingUntapped { what, cleanup }
                        }
                    });
                    return Ok(());
                };
                t
            } else {
                default
            };
            picks.push((id, self.attack_target_of(pick)));
        }
        self.clear_answer_log();
        for (id, target) in picks {
            if tap && let Some(c) = self.battlefield.find_by_id_mut(id) {
                c.tapped = true;
            }
            if self.put_into_combat_attacking(id, target) && cleanup != crate::effect::AttackingTokenCleanup::None {
                self.attacking_token_cleanup.push((id, cleanup));
            }
        }
        Ok(())
    }

    /// Whether `controller` is asked what a creature put into combat attacks:
    /// more than one thing to attack, and a seat (or script) to ask.
    pub(crate) fn picks_what_it_attacks(&self, controller: usize, default: AttackTarget) -> bool {
        (self.seat_prompts(controller) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto))
            && self.enters_attacking_options(controller, Some(default)).is_some_and(|l| l.len() > 1)
    }

    /// CR 508.4 — what a creature `controller` puts into combat may attack:
    /// a defending player (CR 506.2 / 802.2: every opponent of the attacking
    /// player, attacked or not; the attacked seats lead), a planeswalker they
    /// control, or a battle they protect. `default` (if legal) comes first,
    /// else the first attacked seat. `None` when there is nothing to attack.
    fn enters_attacking_options(&self, controller: usize, default: Option<AttackTarget>) -> Option<Vec<Target>> {
        let mut seats: Vec<usize> =
            self.attacking.iter().filter_map(|a| self.defender_for(a.target)).filter(|&p| self.players[p].is_alive()).collect();
        seats.sort_unstable();
        seats.dedup();
        let active = self.active_player_idx;
        for p in self.seats_in_turn_order_from(active) {
            if !seats.contains(&p) && self.players[p].is_alive() && !self.same_team(p, active) {
                seats.push(p);
            }
        }
        let mut legal: Vec<Target> = Vec::new();
        for &p in seats.iter().filter(|&&p| !self.same_team(p, controller)) {
            legal.push(Target::Player(p));
            legal.extend(
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == p && self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                    .map(|c| Target::Permanent(c.id)),
            );
            legal.extend(
                self.battlefield
                    .iter()
                    .filter(|c| c.protected_by == Some(p) && self.computed_has_card_type(c, crate::card::CardType::Battle))
                    .map(|c| Target::Permanent(c.id)),
            );
        }
        let default = match default {
            Some(AttackTarget::Player(p)) => Some(Target::Player(p)),
            Some(AttackTarget::Planeswalker(pw) | AttackTarget::Battle(pw)) => Some(Target::Permanent(pw)),
            None => None,
        }
        .filter(|t| legal.contains(t))
        .or_else(|| legal.first().cloned())?;
        legal.retain(|t| *t != default);
        legal.insert(0, default);
        Some(legal)
    }

    fn attack_target_of(&self, pick: Target) -> AttackTarget {
        match pick {
            Target::Player(p) => AttackTarget::Player(p),
            Target::Permanent(b) if self.battlefield_find(b).is_some_and(|c| c.protected_by.is_some()) => {
                AttackTarget::Battle(b)
            }
            Target::Permanent(pw) => AttackTarget::Planeswalker(pw),
        }
    }

    /// Mark `id` (already on the battlefield) as attacking `target`, without
    /// declaring it (CR 508.4): it never "attacked", so `attacked_this_turn`
    /// stays off. Returns false if it isn't on the battlefield,
    /// or it entered but is never an attacking creature (CR 506.3a-c): it isn't
    /// a creature, an attacking player doesn't control it (an Akroan Horse
    /// copy entering under an opponent's control), or its defender left.
    pub(crate) fn put_into_combat_attacking(&mut self, id: CardId, target: AttackTarget) -> bool {
        let Some(ctrl) = self.battlefield.find_by_id(id).map(|c| c.controller) else { return false };
        if !self.same_team(ctrl, self.active_player_idx)
            || !self.computed_permanent(id).is_some_and(|cp| cp.card_types().contains(&CardType::Creature))
            || match target {
                AttackTarget::Player(p) => !self.players.get(p).is_some_and(|pl| pl.is_alive()),
                AttackTarget::Planeswalker(pw) | AttackTarget::Battle(pw) => self.battlefield.find_by_id(pw).is_none(),
            }
        {
            return false;
        }
        self.note_attack_defender(target);
        self.attacking.push(Attack { attacker: id, target });
        true
    }

    /// Kira Nerys, Firebrand (`StaticEffect::YourCreaturesEnterAttacking`) —
    /// an entering creature of a seat that controls an attacking creature
    /// enters tapped and attacking (CR 508.4: never declared). Its controller
    /// chooses the defender as it enters; headless, the first attack of that seat's still in combat.
    pub(crate) fn apply_enters_attacking_replacement(&mut self, id: CardId) {
        if self.attacking.is_empty() || self.attacking.iter().any(|a| a.attacker == id) {
            return;
        }
        let Some(seat) = self.battlefield.find_by_id(id).map(|c| c.controller) else { return };
        let replaces = self.battlefield.iter().any(|s| {
            s.controller == seat
                && s.id != id
                && s.definition.static_abilities.iter().any(|sa| {
                    self.static_active_is(&sa.effect, s, |e| matches!(e, crate::effect::StaticEffect::YourCreaturesEnterAttacking))
                })
        });
        if !replaces {
            return;
        }
        let Some(first) = self
            .attacking
            .iter()
            .find(|a| self.battlefield.find_by_id(a.attacker).is_some_and(|c| c.controller == seat))
            .map(|a| a.target)
        else {
            return;
        };
        if !self.computed_permanent(id).is_some_and(|cp| cp.card_types().contains(&CardType::Creature)) {
            return;
        }
        let Some(legal) = self.enters_attacking_options(seat, Some(first)) else { return };
        let asks = self.poses_to_person(seat) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        let pick = if legal.len() > 1 && asks {
            let answer = self.decide_for(seat, &crate::decision::Decision::ChooseTarget {
                optional: false,
                extra_cast_slot: false,
                source: id,
                legal: legal.clone(),
                source_name: self.find_card_anywhere(id).map_or(String::new(), |c| c.definition.name.to_string()),
                description: "Choose what it's attacking".into(),
            });
            match answer {
                crate::decision::DecisionAnswer::Target(t) if legal.contains(&t) => t,
                _ => legal[0].clone(),
            }
        } else {
            legal[0].clone()
        };
        let target = self.attack_target_of(pick);
        if let Some(c) = self.battlefield.find_by_id_mut(id) {
            c.tapped = true;
        }
        self.put_into_combat_attacking(id, target);
    }

    /// What the permanent `ctx.source` is attached to is attacking — an
    /// attachment's own combat trigger reads its host (CR 603.3a).
    pub(crate) fn attack_of_source_host(&self, ctx: &crate::game::effects::EffectContext) -> Option<AttackTarget> {
        let host = self.source_or_last_known(ctx.source?)?.attached_to?;
        self.attack_or_last_known(host)
    }

    /// Whether `id` is attacking the player `seat` itself (CR 506.3) — not
    /// a planeswalker or battle of theirs.
    pub(crate) fn creature_is_attacking_seat(&self, id: CardId, seat: usize) -> bool {
        self.attacking.iter().any(|a| a.attacker == id && a.target == AttackTarget::Player(seat))
    }

    /// `id` attacks the player `source` last chose (its `chosen_player`), or
    /// the one it enchants (Curse of Hospitality).
    pub(crate) fn attacking_chosen_player_of(&self, id: CardId, source: Option<CardId>) -> bool {
        source
            .and_then(|s| self.battlefield_find(s))
            .and_then(|c| c.chosen_player.or(c.attached_to_player))
            .is_some_and(|p| self.creature_is_attacking_seat(id, p))
    }

    /// `id` (a permanent, or a spell by its caster) is controlled by the
    /// player `source` chose.
    pub(crate) fn controlled_by_chosen_player_of(&self, id: CardId, source: Option<CardId>) -> bool {
        let chooser = |s| self.battlefield_find(s).or_else(|| self.command_card(s));
        let Some(p) = source.and_then(chooser).and_then(|c| c.chosen_player) else {
            return false;
        };
        match self.battlefield_find(id) {
            Some(c) => c.controller == p,
            None => self.stack_spell_caster(id) == Some(p),
        }
    }

    /// `id` attacks the player the firing trigger event named.
    pub(crate) fn attacking_trigger_player(&self, id: CardId) -> bool {
        self.trigger_event_player_scratch.is_some_and(|p| self.creature_is_attacking_seat(id, p))
    }

    /// `id` attacks `seat` or a planeswalker `seat` controls.
    pub(crate) fn creature_is_attacking_seat_or_its_planeswalker(&self, id: CardId, seat: usize) -> bool {
        self.attacking.iter().any(|a| {
            a.attacker == id
                && match a.target {
                    AttackTarget::Player(p) => p == seat,
                    AttackTarget::Planeswalker(pw) => self.battlefield_find(pw).is_some_and(|c| c.controller == seat),
                    AttackTarget::Battle(_) => false,
                }
        })
    }

    /// `id` attacks an opponent of `seat`, or a planeswalker one controls.
    pub(crate) fn creature_is_attacking_an_opponent_of(&self, id: CardId, seat: usize) -> bool {
        self.attacking.iter().any(|a| {
            a.attacker == id
                && match a.target {
                    AttackTarget::Player(p) => self.players[p].is_alive() && !self.same_team(p, seat),
                    AttackTarget::Planeswalker(pw) => self
                        .battlefield_find(pw)
                        .is_some_and(|c| !self.same_team(c.controller, seat)),
                    AttackTarget::Battle(_) => false,
                }
        })
    }

    /// Attacking an opponent of `seat` directly (not a planeswalker or
    /// battle of theirs).
    /// Attacking a battle (CR 310.5, 506.3).
    pub(crate) fn creature_is_attacking_a_battle(&self, id: CardId) -> bool {
        self.attacking.iter().any(|a| a.attacker == id && matches!(a.target, AttackTarget::Battle(_)))
    }

    pub(crate) fn creature_is_attacking_opponent_player(&self, id: CardId, seat: usize) -> bool {
        self.attacking
            .iter()
            .any(|a| a.attacker == id && matches!(a.target, AttackTarget::Player(p) if self.players[p].is_alive() && !self.same_team(p, seat)))
    }
}
