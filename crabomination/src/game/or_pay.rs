//! CR 601.2b — "as an additional cost, sacrifice a creature or pay {3}", "you may collect evidence":
//! which half is the caster's to say. A person is asked as the cast begins; a bot pays with the
//! resource while it has one.

use super::GameState;
use super::types::GameAction;
use crate::card::AdditionalCastCost as A;
use crate::card::{CardInstance, SelectionRequirement};
use crate::decision::OptionalKind;

impl GameState {
    /// The cast now being made pays the mana half (`Some(true)`), the other one, or what the engine
    /// thinks best.
    pub(crate) fn or_pay(&self) -> Option<bool> {
        self.scratch.or_pay
    }

    /// Whether `cost`'s mana half is being paid, `have` being whether the other one can be.
    pub(crate) fn pays_mana_half(&self, have: bool) -> bool {
        !have || self.or_pay() == Some(true)
    }

    /// Asks the person making `action` which half they pay. The answer lasts the cast
    /// (`GameState::rehearse` clears it).
    pub(crate) fn ask_or_pay(&mut self, action: &GameAction) {
        let p = self.priority.player_with_priority;
        if self.scratch.rehearsal.is_none() || !self.poses_to_person(p) || !action.is_cast() {
            return;
        }
        let Some(id) = action.cast_card_id() else { return };
        self.ask_granted_alt(p, id, action);
        let card = self.find_card_anywhere(id);
        let twice = matches!(action, GameAction::CastFlashback { .. })
            .then(|| card.and_then(|c| self.second_flashback_question(p, c)))
            .flatten();
        let asked = twice.or_else(|| card?.definition.additional_cast_cost.iter().find_map(|cost| self.or_pay_question(p, card?, cost)));
        let Some(question) = asked else { return };
        self.scratch.or_pay = self.person_says(p, Some(id), question, OptionalKind::Neutral);
    }

    /// CR 118.9a — of several alternative costs given to the spell, the one its caster names (Henzie's blitz beside Fist of Suns).
    fn ask_granted_alt(&mut self, p: usize, id: crate::card::CardId, action: &GameAction) {
        use super::actions::AltCastZone as Z;
        let zone = match action {
            GameAction::CastFromCommandZone { alternative: true, .. } => Z::Command,
            GameAction::CastSpellGrantedAlternative { .. } => Z::Hand,
            GameAction::CastSpellAlternative { .. } => Z::Hand,
            _ => return,
        };
        let printed = self.find_card_anywhere(id).is_some_and(|c| c.definition.alternative_cost.is_some());
        if printed && !matches!(action, GameAction::CastSpellGrantedAlternative { .. }) {
            return;
        }
        let all: Vec<_> = (0..8).map_while(|n| self.granted_alternative_nth(p, zone, id, n)).collect();
        let named = || all.iter().map(crate::server::view::named_alt_cost_label).collect();
        self.scratch.granted_alt = self.person_picks_option(p, Some(id), "Which alternative cost?", all.len(), named);
    }

    /// CR 601.2b — "sacrifice a creature or discard a card": the option `p` names, else
    /// [`pick_one_of_cost`](Self::pick_one_of_cost)'s.
    pub(crate) fn choose_one_of_cost(&mut self, p: usize, options: &[A]) -> Option<A> {
        let open: Vec<&A> = options.iter().filter(|o| self.additional_costs_payable(p, std::slice::from_ref(*o))).collect();
        let named = open.iter().map(|o| cost_text(o)).collect::<Vec<_>>();
        let open: Vec<A> = open.into_iter().cloned().collect();
        match self.person_picks_option(p, None, "Which cost do you pay?", open.len(), || named) {
            Some(i) => open.into_iter().nth(i),
            None => self.pick_one_of_cost(p, options),
        }
    }

    /// The question `cost` puts, "yes" being the mana half; `None` with nothing to choose.
    fn or_pay_question(&self, p: usize, card: &CardInstance, cost: &A) -> Option<String> {
        let mine = |f: &SelectionRequirement, untapped: bool| {
            self.battlefield.iter().any(|b| {
                b.controller == p && !(untapped && b.tapped) && self.evaluate_requirement_static_on(f, b, p, None)
            })
        };
        let pays = |n: u32| format!("Pay {{{n}}} more");
        Some(match cost {
            A::SacrificeOrPay { filter, pay, pay_pips } => {
                let fits = |b: &CardInstance| {
                    b.controller == p && self.sacrificeable_for_cost(b) && self.evaluate_requirement_static_on(filter, b, p, None)
                };
                if !self.battlefield.iter().any(fits) {
                    return None;
                }
                let mut symbols = if *pay > 0 { vec![crate::mana::generic(*pay)] } else { Vec::new() };
                symbols.extend(pay_pips.iter().map(|&c| crate::mana::ManaSymbol::Colored(c)));
                format!("Pay {} more, rather than sacrifice for it?", crate::mana::cost(&symbols).summary())
            }
            A::ExileFromGraveyardOrPay { filter, count, pay } => {
                let have = me_matches(self, p, filter);
                (have >= *count as usize).then_some(())?;
                format!("Pay {} more, rather than exile cards from your graveyard?", pay.summary())
            }
            A::DiscardOrPay { pay } => {
                self.players[p].hand.iter().any(|c| c.id != card.id).then_some(())?;
                format!("{}, rather than discard a card?", pays(*pay))
            }
            A::BlightOrPay { n, pay } => {
                self.battlefield.iter().any(|c| c.controller == p && self.computed_is_creature(c)).then_some(())?;
                format!("{}, rather than blight {n}?", pays(*pay))
            }
            A::ForageOrPay { pay } => {
                self.can_forage_without(p, card.id).then_some(())?;
                format!("{}, rather than forage?", pays(*pay))
            }
            A::TapOrPay { filter, pay } => {
                mine(filter, true).then_some(())?;
                format!("{}, rather than tap a permanent?", pays(*pay))
            }
            A::PayLifeOrPay { life, pay } => {
                self.cost_life_payable(p, *life).then_some(())?;
                format!("{}, rather than pay {life} life?", pays(*pay))
            }
            A::SacrificeOrPayLife { filter, life } => {
                (mine(filter, false) && self.cost_life_payable(p, *life)).then_some(())?;
                format!("Pay {life} life, rather than sacrifice for it?")
            }
            A::CollectEvidence { amount, optional: true } => {
                self.graveyard_can_collect_evidence(p, *amount).then_some(())?;
                format!("Cast it without collecting evidence {amount}?")
            }
            _ => return None,
        })
    }
}

fn me_matches(g: &GameState, p: usize, filter: &SelectionRequirement) -> usize {
    g.players[p].graveyard.iter().filter(|c| g.evaluate_requirement_on_card(filter, c, p)).count()
}

/// A cost as its button says it.
fn cost_text(cost: &A) -> String {
    match cost {
        A::SacrificePermanent { count: 1, .. } => "Sacrifice a permanent".into(),
        A::SacrificePermanent { count, .. } => format!("Sacrifice {count} permanents"),
        A::Discard { count: 1, .. } => "Discard a card".into(),
        A::Discard { count, .. } => format!("Discard {count} cards"),
        A::PayLife { amount } => format!("Pay {amount} life"),
        A::ExileFromGraveyard { count, .. } => format!("Exile {count} from your graveyard"),
        A::ReturnToHand { count, .. } => format!("Return {count} to hand"),
        A::TapPermanents { count, .. } => format!("Tap {count}"),
        A::ExilePermanent { count, .. } => format!("Exile {count} you control"),
        other => spaced(format!("{other:?}").split([' ', '{', '(']).next().unwrap_or_default()),
    }
}

/// "RevealFromHand" as "Reveal from hand".
fn spaced(camel: &str) -> String {
    camel.char_indices().fold(String::new(), |mut out, (i, c)| {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        out
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_cost_with_no_words_of_its_own_is_still_readable() {
        assert_eq!(super::spaced("RevealFromHand"), "Reveal from hand");
    }
}
