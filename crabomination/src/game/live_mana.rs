//! What a mana source makes on this board: its amount (Gaea's Cradle, Cabal
//! Coffers, Metalworker) and its colours (Bloom Tender, Mox Amber, Chrome Mox)
//! where the printed ability states neither.
//!
//! Two readers, and one answer for both. The payer ([`GameState::source_yield`]):
//! a source tapped for one pip was taken to make one mana, so {2} off a Sol Ring
//! tapped a land too, a Cradle with no creatures was tapped for {G} beside a
//! Forest and the cast failed, and no coloured pip found a Bloom Tender
//! (2026-12-24). The bot's estimate ([`GameState::live_source_amount`],
//! [`GameState::extra_land_mana`]): it counted a Cradle as one mana whatever the
//! board, and a candidate past its total is never probed.
//!
//! Commander games and hand-paying seats only ([`GameState::weighs_mana_sources`]):
//! a duel's bots keep the payment order their nets were trained on.

use super::GameState;
use super::actions::color_index;
use super::effects::EffectContext;
use super::mana_shape::{is_countable_mana_ability, mana_ability_output, mana_body};
use crate::card::{CardInstance, CardType, Supertype};
use crate::effect::{ActivatedAbility, Effect, ExtraManaKind, ManaPayload, StaticEffect, Value};
use crate::mana::{Color, ColorSet};

/// (makes too much, by how much it misses, costs mana itself).
pub(crate) type TapMiss = (bool, u32, bool);

fn add_colors(out: &mut Vec<Color>, colors: ColorSet) {
    for c in colors.iter() {
        if !out.contains(&c) {
            out.push(c);
        }
    }
}

impl GameState {
    /// Does `player`'s payment weigh what each source makes?
    pub(crate) fn weighs_mana_sources(&self, player: usize) -> bool {
        self.players[player].manual_mana || self.commander_game()
    }

    /// The colours `c`'s mana ability `eff` could make now, for a palette read off
    /// the board; `None` when the definition states it, or states that it can't be
    /// known. The two cube Moxen wait for the duel nets' retrain.
    pub(crate) fn live_palette(&self, c: &CardInstance, eff: &Effect) -> Option<ColorSet> {
        let Effect::AddMana { pool, .. } = mana_body(eff) else { return None };
        let p = c.controller;
        Some(match pool {
            ManaPayload::AnyColorOfSource => self.computed_permanent(c.id).map_or(ColorSet::empty(), |cp| cp.colors),
            // "Add one mana of the chosen color" (`mana_summary_of`'s note).
            ManaPayload::ChosenColorOfSource => c.chosen_color.map_or(ColorSet::empty(), ColorSet::single),
            ManaPayload::AnyColorAmongYourPermanents | ManaPayload::OneOfEachColorAmongYourPermanents => {
                self.colors_among_your_permanents(p).into_iter().collect()
            }
            ManaPayload::AnyColorAmongPermanents => self.colors_among_all_permanents().into_iter().collect(),
            ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents => {
                self.colors_among_your_permanents_where(p, true).into_iter().collect()
            }
            ManaPayload::AnyColorAmongExiledWithSource | ManaPayload::OneOfEachColorAmongExiledWithSource => {
                self.colors_exiled_with(c.id)
            }
            ManaPayload::AnyColorAmongLegendaryCreatureCardsInYourGraveyard => self.graveyard_mana_colors(p, false).into_iter().collect(),
            ManaPayload::AnyColorAmongCardsInYourGraveyard => self.graveyard_mana_colors(p, true).into_iter().collect(),
            ManaPayload::DevotionOfChosenColor if self.weighs_mana_sources(p) => {
                Color::ALL.into_iter().filter(|col| self.devotion_to(p, &[*col]) > 0).collect()
            }
            ManaPayload::AnyColorAmongLegendaries if self.weighs_mana_sources(p) => {
                self.legendary_mana_colors(p).into_iter().collect()
            }
            ManaPayload::ImprintedCardColor if self.weighs_mana_sources(p) => self
                .exile
                .iter()
                .find(|x| x.exiled_with == Some(c.id))
                .map_or(ColorSet::empty(), |x| self.color_set_here(x)),
            _ => return None,
        })
    }

    /// The colours among `p`'s graveyard cards (Corrupted Grafstone), or
    /// only its legendary creature cards (The Grey Havens), as they lie.
    pub(crate) fn graveyard_mana_colors(&self, p: usize, any: bool) -> Vec<Color> {
        let mut out = Vec::new();
        for c in self.players[p].graveyard.iter() {
            if any || (c.definition.supertypes.contains(&Supertype::Legendary) && self.computed_is_creature(c)) {
                add_colors(&mut out, self.color_set_here(c));
            }
        }
        out
    }

    /// The colours among legendary creatures and planeswalkers `p` controls (Mox
    /// Amber), in battlefield order.
    pub(crate) fn legendary_mana_colors(&self, p: usize) -> Vec<Color> {
        let mut out = Vec::new();
        for cp in self.battlefield.iter().filter(|c| c.controller == p).filter_map(|c| self.computed_permanent(c.id)) {
            if cp.supertypes().contains(&Supertype::Legendary)
                && (cp.card_types().contains(&CardType::Creature) || cp.card_types().contains(&CardType::Planeswalker))
            {
                add_colors(&mut out, cp.colors);
            }
        }
        out
    }

    /// What `player` could spend on anything: by colour, and in all.
    pub(crate) fn spendable_mana(&self, player: usize) -> ([u32; 5], u32) {
        let pool = &self.players[player].mana_pool;
        let mut by = [0; 5];
        for c in Color::ALL {
            by[color_index(c)] = pool.amount(c) + pool.rider_amount(c);
        }
        (by, by.iter().sum::<u32>() + pool.colorless_amount() + pool.rider_colorless_amount())
    }

    /// [`Self::source_yield`] of `c`'s ability `idx` with any doubler; a granted
    /// ability, not read here, is taken to make one.
    pub(crate) fn tap_yield(&self, c: &CardInstance, idx: usize, color: Option<Color>) -> u32 {
        let Some(a) = c.definition.activated_abilities.get(idx) else { return 1 };
        let doubled = self.mana_production_multiplier_for_source(c.controller, c.id);
        self.source_yield(c, &a.effect, color).saturating_mul(doubled)
    }

    /// Which of `c`'s mana abilities to tap toward `left` generic mana: `first`, or
    /// one of `others` (an ability, a colour it makes) at no dearer a cost rank whose
    /// net fits better (Nykthos's {2} for devotion over its {C}). With the ability,
    /// how it misses `left`, and the colour to name. `None` when all come out dry.
    pub(crate) fn generic_tap(
        &self,
        c: &CardInstance,
        first: usize,
        others: impl Iterator<Item = (usize, Color)>,
        left: u32,
    ) -> Option<(TapMiss, usize, Option<Color>)> {
        let ability = |idx: usize| c.definition.activated_abilities.get(idx);
        let rank = |idx: usize| ability(idx).map_or(0, GameState::mana_source_cost_rank);
        let top = rank(first);
        let tax = self.mana_source_tax(c.id);
        std::iter::once((first, None))
            .chain(others.filter(|&(i, _)| i != first).map(|(i, col)| (i, Some(col))))
            .filter(|&(i, _)| rank(i) <= top)
            .filter_map(|(i, col)| {
                let own = ability(i).map_or(0, |a| a.mana_cost.cmc()) + tax;
                let net = self.tap_yield(c, i, col).saturating_sub(own);
                (net > 0).then_some(((net > left, net.abs_diff(left), own > 0), i, col))
            })
            .min_by_key(|&(miss, ..)| miss)
    }

    /// The first of `c`'s free-tap or costed abilities that makes {C}.
    pub(crate) fn colorless_tap(&self, c: &CardInstance) -> Option<usize> {
        c.definition.activated_abilities.iter().position(|a| {
            super::actions::is_mana_ability(&a.effect)
                && !super::mana_shape::is_x_sized_mana_ability(a)
                && a.effect.any_nested(&|e| match e {
                    Effect::AddMana { pool: ManaPayload::Colorless(_), .. } => true,
                    Effect::AddMana { pool: ManaPayload::Restricted(inner, r), .. } => {
                        r.is_rider() && matches!(**inner, ManaPayload::Colorless(_))
                    }
                    _ => false,
                })
        })
    }

    /// What `p` makes once by sacrificing itself and nothing dearer (a Treasure, a
    /// Lotus Petal), and the colours; not a creature that could fight.
    pub(crate) fn one_shot_mana(&self, p: &CardInstance, granted: &[&ActivatedAbility]) -> Option<(u32, ColorSet)> {
        if p.definition.is_creature() && (p.power() > 0 || p.summoning_sick) {
            return None;
        }
        p.definition
            .activated_abilities
            .iter()
            .chain(granted.iter().copied())
            .filter(|a| a.sac_cost && super::mana_shape::countable_but_for_its_sacrifice(a))
            .map(|a| {
                let colors = self.live_palette(p, &a.effect).unwrap_or_else(|| mana_ability_output(&a.effect).1);
                (self.live_amount(p, &a.effect).unwrap_or_else(|| mana_ability_output(&a.effect).0), colors)
            })
            .max_by_key(|&(n, colors)| (n, colors.len()))
            .filter(|&(n, _)| n > 0)
    }

    /// What `p` adds to a seat's total past its best free tap `free`, for an ability
    /// that costs mana (a Signet, Cabal Coffers, Nykthos): the cost to open it, and
    /// what it nets.
    pub(crate) fn mana_amplifier(&self, p: &CardInstance, free: u32) -> Option<(u32, u32)> {
        p.definition
            .activated_abilities
            .iter()
            .filter(|a| !a.mana_cost.symbols.is_empty() && a.remove_counter_x.is_none() && a.condition.is_none())
            .filter(|a| {
                let free_twin = ActivatedAbility { mana_cost: Default::default(), ..(*a).clone() };
                is_countable_mana_ability(&free_twin)
            })
            .filter_map(|a| {
                let makes = match mana_body(&a.effect) {
                    Effect::AddMana { pool: ManaPayload::DevotionOfChosenColor, .. } => {
                        Color::ALL.into_iter().map(|col| self.source_yield(p, &a.effect, Some(col))).max()?
                    }
                    _ => self.source_yield(p, &a.effect, None),
                };
                let own = a.mana_cost.cmc();
                let net = makes.saturating_sub(own).saturating_sub(free);
                (net > 0).then_some((own, net))
            })
            .max_by_key(|&(own, net)| (net, std::cmp::Reverse(own)))
    }

    /// The mana one activation of `c`'s ability `eff` makes now, for `color` where
    /// one is chosen, before any doubling.
    pub(crate) fn source_yield(&self, c: &CardInstance, eff: &Effect, color: Option<Color>) -> u32 {
        fn add(g: &GameState, c: &CardInstance, eff: &Effect, color: Option<Color>) -> u32 {
            if let (Effect::AddMana { pool: ManaPayload::DevotionOfChosenColor, .. }, Some(col)) = (eff, color) {
                return g.devotion_to(c.controller, &[col]).max(0) as u32;
            }
            match eff {
                Effect::Seq(v) => v.iter().map(|e| add(g, c, e, color)).sum(),
                Effect::If { cond, then, else_ } => {
                    let ctx = EffectContext::for_ability(c.id, c.controller, None);
                    add(g, c, if g.evaluate_predicate(cond, &ctx) { then } else { else_ }, color)
                }
                Effect::EachPlayerDoes { body, .. } => add(g, c, body, color),
                _ => match mana_body(eff) {
                    Effect::AddMana { .. } => g.live_amount(c, eff).unwrap_or_else(|| mana_ability_output(eff).0),
                    _ => 0,
                },
            }
        }
        add(self, c, eff, color)
    }

    /// The most one activation of `p` makes now, its amounts read off the board;
    /// `None` when every amount is printed.
    pub(crate) fn live_source_amount(
        &self,
        p: &CardInstance,
        granted: &[&ActivatedAbility],
        no_tap: bool,
    ) -> Option<u32> {
        let mut best = 0;
        let mut live = false;
        for a in p.definition.activated_abilities.iter().chain(granted.iter().copied()) {
            if no_tap && a.tap_cost {
                continue;
            }
            // A storage land's bank, less the {1} that opens it.
            if let Some(kind) = a.remove_counter_x
                && matches!(mana_body(&a.effect), Effect::AddMana { .. })
            {
                live = true;
                best = best.max(p.counter_count(kind).saturating_sub(a.mana_cost.cmc()));
                continue;
            }
            if !is_countable_mana_ability(a) {
                continue;
            }
            best = best.max(match self.live_amount(p, &a.effect) {
                Some(n) => {
                    live = true;
                    n
                }
                None => mana_ability_output(&a.effect).0,
            });
        }
        live.then_some(best)
    }

    /// `None` when the amount is printed.
    fn live_amount(&self, c: &CardInstance, eff: &Effect) -> Option<u32> {
        let Effect::AddMana { pool, .. } = mana_body(eff) else { return None };
        let seat = c.controller;
        let ctx = EffectContext::for_ability(c.id, seat, None);
        let revealed = match eff {
            Effect::RevealAnyNumberFromHand { filter, .. } => {
                self.players[seat].hand.iter().filter(|c| self.evaluate_requirement_on_card(filter, c, seat)).count() as i32
            }
            _ => 0,
        };
        fn value(g: &GameState, ctx: &EffectContext, revealed: i32, v: &Value) -> i32 {
            match v {
                Value::CardsRevealedThisEffect => revealed,
                Value::Times(a, b) => value(g, ctx, revealed, a).saturating_mul(value(g, ctx, revealed, b)),
                _ => g.evaluate_value(v, ctx),
            }
        }
        match pool {
            ManaPayload::Colorless(v)
            | ManaPayload::OfColor(_, v)
            | ManaPayload::OfColors(_, v)
            | ManaPayload::AnyOneColor(v)
            | ManaPayload::AnyColors(v)
            | ManaPayload::DifferentColors(v)
                if !matches!(v, Value::Const(_)) =>
            {
                Some(value(self, &ctx, revealed, v).max(0) as u32)
            }
            ManaPayload::OneOfEachColorAmongYourPermanents
            | ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents
            | ManaPayload::OneOfEachColorAmongExiledWithSource => {
                self.live_palette(c, eff).map(|colors| colors.len())
            }
            // One mana of a colour there may be none of.
            _ => self.live_palette(c, eff).map(|colors| u32::from(!colors.is_empty())),
        }
    }

    /// CR 605.1b — the additional mana `seat`'s untapped lands bring with them.
    pub(crate) fn extra_land_mana(&self, seat: usize) -> u32 {
        let lands: Vec<&CardInstance> =
            self.battlefield.iter().filter(|c| c.controller == seat && !c.tapped && self.is_land_now(c)).collect();
        let mut extra = 0;
        for src in self.battlefield.iter().chain(self.command_zone_sources()) {
            for sa in self.live_statics(src).iter() {
                let StaticEffect::ExtraManaOnLandTap { enchanted_only, filter, extra: kind, while_monarch } = &sa.effect
                else {
                    continue;
                };
                if *while_monarch && self.monarch != Some(src.controller) {
                    continue;
                }
                let each = match kind {
                    ExtraManaKind::AnyColors(n) => *n,
                    ExtraManaKind::FixedBySourceIntensity(_) => self.intensity_of(src.id),
                    ExtraManaKind::Mirror
                    | ExtraManaKind::MirrorAnyPermanent
                    | ExtraManaKind::Fixed(_)
                    | ExtraManaKind::ChosenColor
                    | ExtraManaKind::AnyColor => 1,
                    // Conditional on the colour made, the board or the payment.
                    _ => 0,
                };
                if each == 0 {
                    continue;
                }
                let hits = lands
                    .iter()
                    .filter(|l| {
                        (!*enchanted_only || src.attached_to == Some(l.id))
                            && self.evaluate_requirement_static_on(filter, l, src.controller, Some(src.id))
                    })
                    .count() as u32;
                extra += each * hits;
            }
        }
        extra
    }
}

#[cfg(test)]
mod tests {
    use crate::card::CardDefinition;
    use crate::catalog;
    use crate::mana::{ManaCost, cost, g, generic, r, u};
    use crate::game::*;
    use crate::server::bot::mana_upper_bound;

    fn pod() -> GameState {
        let mut g = multi_player_game(3);
        let cmdr = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(cmdr);
        g
    }

    fn ready(g: &mut GameState, f: impl Fn() -> crate::card::CardDefinition) -> crate::card::CardId {
        let id = g.add_card_to_battlefield(0, f());
        g.clear_sickness(id);
        id
    }

    #[test]
    fn a_pod_seat_counts_what_its_sources_make() {
        let mut g = pod();
        ready(&mut g, catalog::gaeas_cradle);
        assert_eq!(mana_upper_bound(&g, 0), 0, "no creatures");
        for _ in 0..4 {
            ready(&mut g, catalog::grizzly_bears);
        }
        assert_eq!(mana_upper_bound(&g, 0), 4);
        ready(&mut g, catalog::metalworker);
        assert_eq!(mana_upper_bound(&g, 0), 5, "a fifth creature, no artifact to reveal");
        g.add_card_to_hand(0, catalog::sol_ring());
        g.add_card_to_hand(0, catalog::ornithopter());
        assert_eq!(mana_upper_bound(&g, 0), 9);
    }

    /// CR 605.3a — a board of Signets and no land pays for nothing, and says so at
    /// once (factorial in the Signets: a pod game never ended); one Island pays for
    /// them all.
    #[test]
    fn cr_605_3a_signets_alone_pay_for_nothing_quickly() {
        let mut g = pod();
        g.step = TurnStep::PreCombatMain;
        for _ in 0..14 {
            ready(&mut g, catalog::dimir_signet);
        }
        let rock = g.add_card_to_hand(0, catalog::hedron_archive());
        let cast = GameAction::CastSpell { card_id: rock, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(!g.would_accept(cast.clone()));
        ready(&mut g, catalog::island);
        assert!(g.would_accept(cast));
    }

    /// CR 601.2f — with Skyseer's Chariot naming Mountain a Mountain nets less than
    /// nothing, so twenty pay for no generic cost, at once (5-seat pod, seed 33771
    /// game 267 never ended: each asked all the others for its {2}).
    #[test]
    fn cr_601_2f_a_taxed_land_pays_for_no_generic_cost() {
        let mut g = pod();
        g.step = TurnStep::PreCombatMain;
        let chariot = g.add_card_to_battlefield(1, catalog::skyseers_chariot());
        g.battlefield_find_mut(chariot).unwrap().named_card = Some("Mountain".into());
        for _ in 0..20 {
            ready(&mut g, catalog::mountain);
        }
        let rock = g.add_card_to_hand(0, catalog::hedron_archive());
        let cast = GameAction::CastSpell { card_id: rock, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(!g.would_accept(cast.clone()));
        for _ in 0..4 {
            ready(&mut g, catalog::island);
        }
        assert!(g.would_accept(cast));
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let burn = GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(g.would_accept(burn), "two Islands pay a Mountain's {{2}}");
    }

    #[test]
    fn a_pod_seat_counts_a_storage_lands_bank() {
        let mut g = pod();
        let reef = ready(&mut g, catalog::dreadship_reef);
        assert_eq!(mana_upper_bound(&g, 0), 1);
        g.battlefield_find_mut(reef).unwrap().add_counters(crate::card::CounterType::Storage, 5);
        assert_eq!(mana_upper_bound(&g, 0), 4);
    }

    #[test]
    fn a_pod_seat_counts_additional_and_doubled_mana() {
        let mut g = pod();
        let forest = ready(&mut g, catalog::forest);
        ready(&mut g, catalog::forest);
        let growth = ready(&mut g, catalog::wild_growth);
        g.battlefield_find_mut(growth).unwrap().attached_to = Some(forest);
        assert_eq!(mana_upper_bound(&g, 0), 3);
        ready(&mut g, catalog::miraris_wake);
        assert_eq!(mana_upper_bound(&g, 0), 5);
        g.battlefield_find_mut(forest).unwrap().tapped = true;
        assert_eq!(mana_upper_bound(&g, 0), 2);
    }

    fn pays(game: &GameState, mana: ManaCost) -> Option<(Vec<&'static str>, u32)> {
        let mut game = game.clone();
        let probe = CardDefinition {
            name: "Probe",
            card_types: vec![crate::card::CardType::Artifact],
            cost: mana,
            ..Default::default()
        };
        let id = game.add_card_to_hand(0, probe);
        game.priority.player_with_priority = 0;
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        game.perform_action(cast).ok()?;
        let tapped = game.battlefield.iter().filter(|c| c.tapped).map(|c| c.definition.name).collect();
        Some((tapped, game.players[0].mana_pool.total()))
    }

    /// CR 601.2g — a payment stops when the pool covers the cost, and picks the
    /// source that fits what is owed.
    #[test]
    fn a_payment_counts_what_each_source_makes() {
        let mut g = pod();
        ready(&mut g, catalog::forest);
        ready(&mut g, catalog::sol_ring);
        ready(&mut g, catalog::forest);
        assert_eq!(pays(&g, cost(&[generic(2)])), Some((vec!["Sol Ring"], 0)));
        assert_eq!(pays(&g, cost(&[generic(1)])), Some((vec!["Forest"], 0)));
        assert_eq!(pays(&g, cost(&[generic(4)])).map(|p| p.1), Some(0));
        ready(&mut g, catalog::gaeas_cradle);
        assert_eq!(pays(&g, cost(&[generic(4)])).map(|p| p.1), Some(0), "a Cradle with no creatures isn't tapped");
        assert!(pays(&g, cost(&[crate::mana::g(), crate::mana::g()])).is_some());
        for _ in 0..5 {
            ready(&mut g, catalog::grizzly_bears);
        }
        let pip = crate::mana::g;
        assert_eq!(pays(&g, cost(&[generic(3), pip(), pip()])).map(|p| p.0.len()), Some(1), "the Cradle alone");
        assert_eq!(pays(&g, cost(&[pip()])), Some((vec!["Forest"], 0)));
    }

    /// Colours read off the board pay coloured pips.
    #[test]
    fn a_payment_finds_colors_read_off_the_board() {
        let mut g = pod();
        ready(&mut g, catalog::bloom_tender);
        ready(&mut g, catalog::goblin_guide);
        let gr = cost(&[r(), self::g()]);
        assert_eq!(pays(&g, gr), Some((vec!["Bloom Tender"], 0)));
        assert!(pays(&g, cost(&[u()])).is_none());

        let mut g = pod();
        ready(&mut g, catalog::mox_amber);
        assert!(pays(&g, cost(&[r()])).is_none());
        ready(&mut g, catalog::krenko_mob_boss);
        assert_eq!(pays(&g, cost(&[r()])), Some((vec!["Mox Amber"], 0)));
    }

    /// CR 107.4c — a {C} pip is paid with colorless mana, and the payer finds it.
    #[test]
    fn cr_107_4c_a_payment_taps_for_colorless_pips() {
        let pip = crate::mana::ManaSymbol::Colorless;
        let mut g = pod();
        for f in [catalog::forest, catalog::wastes, catalog::forest, catalog::forest] {
            ready(&mut g, f);
        }
        assert_eq!(pays(&g, cost(&[pip(1)])), Some((vec!["Wastes"], 0)));
        assert_eq!(pays(&g, cost(&[generic(2), pip(1)])).map(|p| (p.0.len(), p.1)), Some((3, 0)));
        assert!(pays(&g, cost(&[pip(2)])).is_none());
        ready(&mut g, catalog::sol_ring);
        assert_eq!(pays(&g, cost(&[pip(2)])), Some((vec!["Sol Ring"], 0)));
        assert_eq!(pays(&g, cost(&[generic(4), pip(1)])).map(|p| p.1), Some(0));

        // {C/G}{C/U}: the Wastes for the blue one, a Forest for the green.
        let or = crate::mana::ManaSymbol::ColorlessHybrid;
        let mut g = pod();
        for f in [catalog::forest, catalog::forest, catalog::wastes] {
            ready(&mut g, f);
        }
        let either = cost(&[or(crate::mana::Color::Blue), or(crate::mana::Color::Green)]);
        assert_eq!(pays(&g, either).map(|p| (p.0.len(), p.1)), Some((2, 0)));
        assert!(pays(&g, cost(&[or(crate::mana::Color::Blue), or(crate::mana::Color::Blue)])).is_none());
    }

    /// Sources that cost mana to use: what they net counts, and only once opened.
    #[test]
    fn signets_coffers_and_nykthos_net_their_mana() {
        let mut g = pod();
        ready(&mut g, catalog::dimir_signet);
        assert_eq!(mana_upper_bound(&g, 0), 0, "nothing opens it");
        ready(&mut g, catalog::swamp);
        ready(&mut g, catalog::swamp);
        assert_eq!(mana_upper_bound(&g, 0), 3);
        assert_eq!(pays(&g, cost(&[generic(3)])).map(|p| p.1), Some(0));
        assert_eq!(pays(&g, cost(&[generic(2)])), Some((vec!["Swamp", "Swamp"], 0)));

        let mut g = pod();
        for _ in 0..4 {
            ready(&mut g, catalog::swamp);
        }
        ready(&mut g, catalog::cabal_coffers);
        assert_eq!(mana_upper_bound(&g, 0), 6);
        assert!(pays(&g, cost(&[generic(6)])).is_some());

        let mut g = pod();
        for _ in 0..3 {
            ready(&mut g, catalog::forest);
        }
        ready(&mut g, catalog::nykthos_shrine_to_nyx);
        assert_eq!(mana_upper_bound(&g, 0), 4, "no devotion: its own {{C}}");
        for _ in 0..3 {
            ready(&mut g, catalog::leatherback_baloth);
        }
        // {G}{G}{G} three times over.
        assert_eq!(mana_upper_bound(&g, 0), 10);
        assert!(pays(&g, cost(&[generic(10)])).is_some());
        assert!(pays(&g, cost(&[generic(11)])).is_none());
    }
}
