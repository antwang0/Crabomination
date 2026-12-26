//! `Effect::ExchangeCreaturesBetween` — Cultural Exchange: any number of one
//! player's creatures for as many of another's.

use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::effects::{EffectContext, EntityRef};

impl GameState {
    pub(super) fn exchange_creatures_between(&mut self, a: &Selector, b: &Selector, ctx: &EffectContext, effect: &Effect) {
        let seat = |g: &Self, s: &Selector| g.resolve_selector(s, ctx).into_iter().find_map(|e| match e {
                EntityRef::Player(p) => Some(p),
                _ => None,
            });
        let (Some(pa), Some(pb)) = (seat(self, a), seat(self, b)) else { return };
        // CR 701.12b — an exchange with oneself does nothing.
        if pa == pb {
            return;
        }
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        // Weakest first; the pick a headless caster makes trades its worst for
        // the other side's best, as long as each swap gains.
        let bodies = |g: &Self, p: usize| -> Vec<(i32, CardId, String)> {
            let mut v: Vec<_> = g
                .battlefield
                .iter()
                .filter(|c| c.controller == p && g.computed_is_creature(c))
                .map(|c| {
                    let cp = g.computed_permanent(c.id);
                    (cp.map_or(0, |cp| cp.power.saturating_add(cp.toughness)), c.id, c.definition.name.to_string())
                })
                .collect();
            v.sort_by_key(|&(w, id, _)| (w, id));
            v
        };
        let (mut of_a, mut of_b) = (bodies(self, pa), bodies(self, pb));
        if pa == me {
            of_b.reverse();
        } else {
            of_a.reverse();
        }
        let gains = |i: usize| if pa == me { of_b[i].0 > of_a[i].0 } else { pb == me && of_a[i].0 > of_b[i].0 };
        let most = of_a.len().min(of_b.len());
        let n = (0..most).take_while(|&i| gains(i)).count();
        let cards = |v: &[(i32, CardId, String)]| v.iter().map(|(_, id, name)| (*id, name.clone())).collect::<Vec<_>>();
        let first = |v: &[(i32, CardId, String)], n: usize| v.iter().take(n).map(|x| x.1).collect::<Vec<_>>();
        let mut cursor = 0;
        let ask = |g: &mut Self, cursor: &mut usize, v: &[(i32, CardId, String)], who: usize, min: usize, max: usize, auto| {
            let whose = g.players[who].name.clone();
            g.ask_seat_cards_logged(
                cursor,
                me,
                format!("Exchange which creatures {whose} controls?"),
                source,
                cards(v),
                min as u32,
                max as u32,
                PickValue::Free(n as u32),
                effect,
                auto,
            )
        };
        if most == 0 {
            return;
        }
        let Some(mut ours) = ask(self, &mut cursor, &of_a, pa, 0, most, first(&of_a, n)) else { return };
        let mut theirs = Vec::new();
        if !ours.is_empty() {
            let k = ours.len();
            let Some(picked) = ask(self, &mut cursor, &of_b, pb, k, k, first(&of_b, k)) else { return };
            theirs = picked;
        }
        self.clear_answer_log();
        // CR 701.12a — the whole exchange or none of it.
        for side in [&mut ours, &mut theirs] {
            side.sort_unstable();
            side.dedup();
        }
        if ours.len() != theirs.len() {
            return;
        }
        for (id, to) in ours.into_iter().map(|id| (id, pb)).chain(theirs.into_iter().map(|id| (id, pa))) {
            self.layer_control(id, to, None);
        }
    }
}
