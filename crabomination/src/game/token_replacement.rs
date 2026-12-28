//! CR 614.1a — token replacements applied per token as it is minted, so
//! "that many" holds: "If you would create one or more tokens, you may
//! instead create that many [option] tokens" (Jinnie Fay, Jetmir's Second),
//! and "If you would create a [name] token, create [another] instead"
//! (Fisher's Talent).

use super::GameState;
use crate::card::{CardDefinition, Keyword, TokenDefinition};
use std::sync::Arc;

impl GameState {
    /// The token `ctrl` gets instead of `def`. Divine Visitation's
    /// `CreatureTokensBecome` is not a choice: the first one applies to a
    /// creature token. A `TokensMayBecome` static (Jinnie Fay) is: "you may
    /// instead create that many" of one option, any token kind — asked once
    /// per creation event and reused for the rest of its tokens
    /// (`token_replacement_pick`). The ballot leads with the headless pick:
    /// the biggest option (haste breaking a tie) when it beats a creature
    /// token's own body, else the token as printed.
    pub(crate) fn token_replacement_for(&mut self, ctrl: usize, def: &CardDefinition) -> Option<Arc<CardDefinition>> {
        if let Some(copy) = self.mirrormind_copy(ctrl, def) {
            return Some(copy);
        }
        // The mandatory rewrites. A token `TokensBecome` rewrites (Holo-Engineer's
        // artifact creatures) is then a creature and an artifact token the
        // narrower two apply to (CR 616.1f), so they win over it.
        let (mut creature, mut artifact, mut any) = (None, None, None);
        for sa in self.battlefield.iter().filter(|c| c.controller == ctrl).flat_map(|c| self.live_statics(c).iter()) {
            match &sa.effect {
                crate::effect::StaticEffect::CreatureTokensBecome { into } => _ = creature.get_or_insert(into),
                crate::effect::StaticEffect::ArtifactTokensBecome { into } => _ = artifact.get_or_insert(into),
                crate::effect::StaticEffect::TokensBecome { into } => _ = any.get_or_insert(into),
                _ => {}
            }
        }
        let reaches = |is: bool, kind: crate::card::CardType| is || any.is_some_and(|t| t.card_types.contains(&kind));
        let mandatory = creature
            .filter(|_| reaches(def.is_creature(), crate::card::CardType::Creature))
            .or(artifact.filter(|_| reaches(def.is_artifact(), crate::card::CardType::Artifact)))
            .or(any);
        if let Some(into) = mandatory {
            return Some(crabomination_base::tokens::token_card_arc(into));
        }
        let offers = |c: &crate::card::CardInstance| {
            c.controller == ctrl
                && self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::TokensMayBecome { .. }))
        };
        let source = self.battlefield.iter().find(|c| offers(c))?.id;
        let options: Vec<TokenDefinition> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == ctrl)
            .flat_map(|c| self.live_statics(c).iter())
            .filter_map(|sa| match &sa.effect {
                crate::effect::StaticEffect::TokensMayBecome { options } => Some(options),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        // One creation event, one answer: the batch shares `def`'s allocation.
        let key = (std::ptr::from_ref(def) as usize, ctrl);
        let pick = match self.scratch.token_replacement_pick {
            Some((p, c, i)) if (p, c) == key => i as usize,
            _ => {
                let i = self.ask_token_replacement(ctrl, source, def, &options);
                self.scratch.token_replacement_pick = Some((key.0, key.1, i as u8));
                i
            }
        };
        pick.checked_sub(1).and_then(|k| options.get(k)).map(crabomination_base::tokens::token_card_arc)
    }

    /// Jinnie Fay's ballot: 0 keeps `def`, `k` takes `options[k - 1]`. The
    /// headless pick leads; a headless seat is not asked.
    fn ask_token_replacement(
        &mut self,
        ctrl: usize,
        source: crate::card::CardId,
        def: &CardDefinition,
        options: &[TokenDefinition],
    ) -> usize {
        let base = def.power + def.toughness;
        let best = options
            .iter()
            .enumerate()
            .filter(|(_, o)| def.is_creature() && o.power + o.toughness > base)
            .max_by_key(|(_, o)| (o.power + o.toughness, o.keywords.contains(&Keyword::Haste)))
            .map_or(0, |(k, _)| k + 1);
        let mut order = vec![best];
        order.extend((0..=options.len()).filter(|&i| i != best));
        if !self.seat_prompts(ctrl) && matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            return best;
        }
        let label = |i: usize| match i {
            0 => format!("Keep {}", def.name),
            k => {
                let o = &options[k - 1];
                format!("{} {}/{}", o.name, o.power, o.toughness)
            }
        };
        let decision = crate::decision::Decision::ChooseOption {
            source,
            prompt: "Create these tokens instead?".to_string(),
            options: order.iter().map(|&i| label(i)).collect(),
        };
        match self.ask_entering(ctrl, &decision) {
            crate::decision::DecisionAnswer::Amount(n) => order.get(n as usize).copied().unwrap_or(best),
            _ => best,
        }
    }

    /// CR 614.1a — the extra tokens a `name` mint also creates under `ctrl`
    /// (Bilbo, Fellow Conspirator's Treasure beside each Food). Empty, and
    /// unallocated, when nothing applies.
    pub(crate) fn named_token_extras(&self, ctrl: usize, name: &str) -> Vec<crate::card::TokenDefinition> {
        self.battlefield
            .iter()
            .filter(|c| c.controller == ctrl)
            .flat_map(|c| self.live_statics(c).iter())
            .filter_map(|sa| match &sa.effect {
                crate::effect::StaticEffect::TokenNamedAlsoMints { name: n, also } if n == name => Some(also.clone()),
                _ => None,
            })
            .collect()
    }

    /// The token `ctrl` gets instead of `def` under a `TokenNamedBecomes`
    /// static they control (a Class's gated level counts only once reached).
    /// Chained, since a Shark made in place of a Fish is then a Shark being
    /// created (CR 614.5 lets each replacement apply once): at most one pass
    /// per such static.
    pub(crate) fn named_token_replacement(&self, ctrl: usize, def: &CardDefinition) -> Option<Arc<CardDefinition>> {
        use crate::effect::StaticEffect;
        let rules: Vec<(&str, &crate::card::TokenDefinition)> = self
            .battlefield
            .iter()
            .flat_map(|c| self.live_statics(c).iter().map(move |sa| (c, sa)))
            .filter_map(|(c, sa)| {
                if c.controller != ctrl {
                    return match &sa.effect {
                        StaticEffect::OpponentsTokenNamedBecomes { name, into } if self.reaches_foe(c.controller, ctrl) => {
                            Some((name.as_str(), into))
                        }
                        _ => None,
                    };
                }
                let eff = match &sa.effect {
                    StaticEffect::WhileClassLevelAtLeast { n, inner } if c.level() >= *n => inner.as_ref(),
                    other => other,
                };
                match eff {
                    StaticEffect::TokenNamedBecomes { name, into } => Some((name.as_str(), into)),
                    _ => None,
                }
            })
            .collect();
        if rules.is_empty() {
            return None;
        }
        let mut used = vec![false; rules.len()];
        let mut name: String = def.name.to_string();
        let mut out: Option<&crate::card::TokenDefinition> = None;
        while let Some(i) = (0..rules.len()).find(|&i| !used[i] && rules[i].0 == name) {
            used[i] = true;
            out = Some(rules[i].1);
            name = rules[i].1.name.clone();
        }
        out.map(crabomination_base::tokens::token_card_arc)
    }

    /// Mirrormind Crown — the first token batch `ctrl` creates each turn
    /// "may instead" be copies of the equipped creature. Asked once, on the
    /// batch's first token; the batch is the resolution that started it
    /// (`mirrormind_active`). A decline still spends the turn's first time.
    fn mirrormind_copy(&mut self, ctrl: usize, def: &CardDefinition) -> Option<Arc<CardDefinition>> {
        let (crown, host) = self.battlefield.iter().find_map(|c| {
            (c.controller == ctrl
                && self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::FirstTokensEachTurnCopyEquipped)))
            .then_some(c.attached_to)
            .flatten()
            .map(|h| (c.id, h))
        })?;
        let copy = self.battlefield_find(host).filter(|h| self.computed_is_creature(h))?.copiable_definition();
        if self.turn.mirrormind_used.contains(&crown) {
            return (self.scratch.mirrormind_active == Some(crown)).then_some(copy);
        }
        self.turn.mirrormind_used.push(crown);
        if !self.ask_mirrormind(ctrl, crown, host, def) {
            return None;
        }
        self.scratch.mirrormind_active = Some(crown);
        Some(copy)
    }

    /// The Crown's "you may instead": the headless pick takes the copies
    /// unless the token is a creature with a bigger body than the host's, or
    /// the copies would take the seat to the token-doubler ceiling (CR
    /// 614.13: a Crowned Mondrak made 933 Mondraks, 8 seats 31971 game 2).
    fn ask_mirrormind(&mut self, ctrl: usize, crown: crate::card::CardId, host: crate::card::CardId, def: &CardDefinition) -> bool {
        let body = self.computed_permanent(host).map_or(0, |c| c.power.saturating_add(c.toughness));
        let take = (!def.is_creature() || body >= def.power + def.toughness) && !self.token_copy_is_runaway_doubler(ctrl, host);
        if !self.seat_prompts(ctrl) && matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            return take;
        }
        let host_name = self.battlefield_find(host).map_or_else(String::new, |c| c.definition.name.to_string());
        let (copies, keep) = (format!("Copies of {host_name}"), format!("Keep {}", def.name));
        let options = if take { vec![copies, keep] } else { vec![keep, copies] };
        let decision = crate::decision::Decision::ChooseOption {
            source: crown,
            prompt: "Create copies of the equipped creature instead?".to_string(),
            options,
        };
        match self.ask_entering(ctrl, &decision) {
            crate::decision::DecisionAnswer::Amount(n) => (n == 0) == take,
            _ => take,
        }
    }

    /// `ctrl`'s would-be Treasure is something else instead (The No Mana Bard, Dockbreacher): no token.
    pub(crate) fn treasure_replaced(&mut self, ctrl: usize, events: &mut Vec<crate::game::GameEvent>) -> bool {
        use crate::effect::StaticEffect;
        let more = self.players[ctrl].treasures_created_this_turn > 0;
        let found = self.battlefield.iter().find_map(|c| {
            self.live_statics(c).iter().find_map(|sa| match sa.effect {
                StaticEffect::TreasuresBecomeLifeLoss { life } => Some((c.controller, c.id, Some(life))),
                StaticEffect::OpponentsExtraTreasuresBecomeDraws if more && self.reaches_foe(c.controller, ctrl) => {
                    Some((c.controller, c.id, None))
                }
                _ => None,
            })
        });
        let Some((seat, source, life)) = found else { return false };
        match life {
            Some(life) => {
                let foes = self.player_ballot(seat, true);
                if let Some(victim) = self.name_seat(seat, source, &foes, "Which opponent loses life?") {
                    self.adjust_life_emit(victim, -life, events);
                }
            }
            None => {
                self.draw_n(seat, 1, events);
            }
        }
        true
    }

    /// `seat`'s poison counters stay (Quest Compleated Beast).
    pub(crate) fn keeps_poison(&self, seat: usize) -> bool {
        self.battlefield.iter().any(|c| {
            self.reaches_foe(c.controller, seat)
                && self.live_statics(c).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::OpponentsKeepPoison))
        })
    }
}
