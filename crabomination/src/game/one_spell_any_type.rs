//! CR 609.4b — North Star: "For one spell this turn, you may spend mana as though
//! it were mana of any type to pay that spell's mana cost." The spell is the first
//! one the payer's mana doesn't pay for as it is.

use super::actions::{PaymentReceipt, PaymentSnapshot};
use super::{GameError, GameState};
use crate::mana::{ManaCost, SpellKind};

impl GameState {
    pub(crate) fn pay_for_one_spell_with_any_type(
        &mut self,
        payer: usize,
        cost: &ManaCost,
        snapshot: PaymentSnapshot,
        forced_only: bool,
        kind: &SpellKind,
        spend_float: Option<bool>,
    ) -> Result<PaymentReceipt, GameError> {
        let typed = self
            .clone()
            .try_pay_after_snapshot_mode_typed(payer, cost, snapshot.clone(), false, kind, spend_float)
            .is_ok();
        if typed || self.players[payer].may_spend_any_color_this_turn {
            return self.try_pay_after_snapshot_mode_typed(payer, cost, snapshot, forced_only, kind, spend_float);
        }
        self.players[payer].may_spend_any_color_this_turn = true;
        let paid = self.try_pay_after_snapshot_mode_typed(payer, cost, snapshot, forced_only, kind, spend_float);
        self.players[payer].may_spend_any_color_this_turn = false;
        if paid.is_ok() {
            self.players[payer].any_type_spells_this_turn -= 1;
        }
        paid
    }
}
