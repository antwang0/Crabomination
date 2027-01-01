//! Pure-query helpers over `GameState`: `evaluate_value` (numeric expressions),
//! `evaluate_predicate` (boolean conditions), `evaluate_requirement_static`
//! and `evaluate_requirement_on_card` (selection-requirement matching).
//!
//! These are read-only and called from the resolver match arms in
//! `mod.rs` (and from `auto_target_for_effect_avoiding` in `targeting.rs`).

use crate::game::KeywordSlice;

use super::{EffectContext, EntityRef};
use crate::card::{CardId, CardInstance, CardType, SelectionRequirement, Supertype};
use crate::effect::{Predicate, Value};
use crate::mana::ManaSymbol;
use crate::game::{GameState, PresenceGate, StackItem, Target};

/// One requirement walk's memo of the three layer-4 presence gates the
/// printed evaluator consults — see [`GameState::requirement_on_permanent`].
/// Built once per requirement by the caller and read per permanent; `false`
/// from a gate is authoritative, `true` sends that leaf to the walker.
///
/// Each read is the gate's *body*, not its `GameState` wrapper: a second
/// caller of the wrapper de-inlines it in the walker (PERF `(-182)`).
#[derive(Default)]
pub(crate) struct PrintedGates {
    card: std::cell::Cell<Option<bool>>,
    creature: std::cell::Cell<Option<bool>>,
    land: std::cell::Cell<Option<bool>>,
    color: std::cell::Cell<Option<bool>>,
}

impl PrintedGates {
    #[inline]
    fn card(&self, g: &GameState) -> bool {
        if let Some(v) = self.card.get() {
            return v;
        }
        let v = g.presence_gate(PresenceGate::Card, || g.card_type_change_unscoped());
        self.card.set(Some(v));
        v
    }
    #[inline]
    fn creature(&self, g: &GameState) -> bool {
        if let Some(v) = self.creature.get() {
            return v;
        }
        // The engine's one gate for the family (its lane plus the effect
        // list's fold, PERF `(-208)`), not a second copy of its walk.
        let v = g.creature_type_change_in_scope();
        self.creature.set(Some(v));
        v
    }
    #[inline]
    fn land(&self, g: &GameState) -> bool {
        if let Some(v) = self.land.get() {
            return v;
        }
        let v = g.land_types_may_change();
        self.land.set(Some(v));
        v
    }
    /// CR 613.5 layer 5 — `AddColor` / `SetColors` / `LoseAllColors`.
    ///
    /// The hot caller `card_color_change_unscoped`'s doc asks to carry its own
    /// valid flag (rather than widen `CardMemo`): one walk per *filter*, in
    /// front of a walk that asks the filter of every permanent.
    #[inline]
    fn color(&self, g: &GameState) -> bool {
        if let Some(v) = self.color.get() {
            return v;
        }
        let v = g.card_color_change_unscoped();
        self.color.set(Some(v));
        v
    }
}

/// The printed card type **every** battlefield object satisfying `req` must
/// have, when one of `req`'s top-level conjuncts names one. `.and()` nests to
/// the LEFT, so this walks that spine and reads only bare conjuncts — a type
/// under an `Or` or `Not` constrains nothing. A `false` from any conjunct of
/// an `And` is `false` for the whole filter, which is what makes a partial
/// pre-test sound where a partial evaluation would not be.
///
/// One walk per *filter*, in front of a walk over every permanent: a filter
/// naming a card type rejects much of the board on that one test. Pair it
/// with [`printed_type_rejects`], which answers exactly what the walker's
/// `card_type` closure answers.
///
/// ⚠ Widening it (also carrying `Nonland`/`Noncreature`/controller) was
/// measured twice and lost, PERF `(-302)`: the pre-test is priced by what
/// every KEPT candidate pays, not by what a rejected one saves.
pub(crate) fn required_printed_card_type(
    req: &SelectionRequirement,
) -> Option<crate::card::CardType> {
    use SelectionRequirement as R;
    use crate::card::CardType as T;
    fn leaf(r: &SelectionRequirement) -> Option<T> {
        match r {
            // Not `HasCardType`: that arm reads the adventure/omen half.
            R::Creature => Some(T::Creature),
            R::Land => Some(T::Land),
            R::Artifact => Some(T::Artifact),
            R::Enchantment => Some(T::Enchantment),
            R::Planeswalker => Some(T::Planeswalker),
            _ => None,
        }
    }
    let mut node = req;
    loop {
        match node {
            R::And(a, b) => {
                if let Some(t) = leaf(b) {
                    return Some(t);
                }
                node = a;
            }
            other => return leaf(other),
        }
    }
}

/// `true` when the printed types alone say `c` cannot be a `t`, under exactly
/// the conditions `printed_requirement_impl`'s `card_type` closure answers
/// under: no layer-4 card-type source in scope (the [`PrintedGates`]
/// question, asked once per walk by [`GameState::printed_type_prefilter`]),
/// not bestowed, and — for `Creature` — not one of CR 604.3's
/// off-battlefield creatures (Grist). `c` is a battlefield permanent.
#[inline]
pub(crate) fn printed_type_rejects(t: &crate::card::CardType, c: &CardInstance) -> bool {
    if c.bestowed {
        return false;
    }
    // CR 604.3 — Grist is a creature everywhere but the battlefield, and the
    // walker's `Creature` arm declines there rather than read printed types.
    if *t == crate::card::CardType::Creature && c.definition.creature_off_battlefield {
        return false;
    }
    !c.definition.card_types.contains(t)
}

/// How deep `GameState::entering_mint_estimate` may nest through re-entry
/// pricing (a blink's return re-prices the returning permanent's own mint).
const ENTERING_MINT_MAX_NEST: u8 = 4;

/// OTJ's five outlaw creature types.
pub(crate) const OUTLAW_TYPES: [crate::card::CreatureType; 5] = {
    use crate::card::CreatureType::*;
    [Assassin, Mercenary, Pirate, Rogue, Warlock]
};

/// OTJ — a card is an outlaw if it has an Assassin, Mercenary, Pirate, Rogue,
/// or Warlock creature type (Changeling satisfies any type). Off the
/// battlefield that includes a Kindred card, which carries creature types
/// without being a creature (the 2024-04-12 rulings' "outlaw card"); the
/// battlefield arm reads the layered type line instead.
pub(crate) fn card_is_outlaw(card: &CardInstance) -> bool {
    (card.definition.is_creature()
        || card.definition.card_types.contains(&crate::card::CardType::Kindred))
        && (card.has_keyword(&crate::card::Keyword::Changeling)
            || OUTLAW_TYPES.iter().any(|t| card.definition.subtypes.creature_types.contains(t)))
}

/// Equinox — `(targeted, mass)`: does this spell's effect destroy lands by
/// pointing at one, and/or by sweeping them?
pub(crate) fn effect_destroys_lands(e: &crate::effect::Effect) -> (bool, bool) {
    use crate::effect::{Effect, Selector};
    let or = |a: (bool, bool), b: (bool, bool)| (a.0 || b.0, a.1 || b.1);
    match e {
        Effect::Seq(v) => v.iter().map(effect_destroys_lands).fold((false, false), or),
        Effect::MayDo { body, .. } => effect_destroys_lands(body),
        Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::DestroyAndRemember { what } => {
            match what {
                Selector::Target(_) | Selector::TargetFiltered { .. } => (true, false),
                Selector::EachPermanent(f) => (false, filter_can_match_land(f)),
                _ => (false, false),
            }
        }
        Effect::DestroyTargets { filter } | Effect::DestroyTargetsPolymorph { filter } => {
            (filter_can_match_land(filter), false)
        }
        Effect::DestroyEachMatchingWithManaValue { filter, .. }
        | Effect::DestroyEachMatchingWithPowerAtLeast { filter, .. } => {
            (false, filter_can_match_land(filter))
        }
        Effect::DestroyLandOfEachBasicType => (false, true),
        _ => (false, false),
    }
}

/// Can a selection requirement match a land at all? Conservative: only
/// filters that positively admit lands count.
fn filter_can_match_land(f: &SelectionRequirement) -> bool {
    use SelectionRequirement as R;
    match f {
        R::Any | R::Permanent | R::Land | R::IsNonbasicLand | R::HasLandType(_) => true,
        R::And(a, b) => filter_can_match_land(a) && filter_can_match_land(b),
        R::Or(a, b) => filter_can_match_land(a) || filter_can_match_land(b),
        _ => false,
    }
}

/// The `exhausted_abilities` slot of `Effect::MarkTriggeredOnce`, past any ability index.
pub(crate) const TRIGGERED_ONCE: usize = usize::MAX;

impl GameState {
    /// `R::StartedTurnUntapped` — on the battlefield since before this turn
    /// and untapped as it began (`CardInstance::tapped_at_turn_start`).
    fn started_turn_untapped(&self, card: &crate::card::CardInstance) -> bool {
        !card.tapped_at_turn_start
            && card.entered_turn != Some(self.turn_number)
            && self.battlefield_find(card.id).is_some()
    }

    /// `R::IsPreparedSpell` — `card`'s definition is a permanent's own
    /// prepare spell (the `Arc` `cast_prepare_spell` shares into the copy).
    /// CR 205.4a — `card` is basic: printed so, or a land Rootpath Purifier
    /// makes basic (one its controller controls, or in that player's library).
    fn is_basic_card(&self, card: &crate::card::CardInstance) -> bool {
        card.definition.supertypes.contains(&Supertype::Basic) || self.rootpath_basic(card)
    }

    pub(crate) fn rootpath_basic(&self, card: &crate::card::CardInstance) -> bool {
        card.definition.is_land()
            && self.battlefield.iter().any(|s| {
                self.live_statics(s)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::LandsAndLibraryLandsAreBasic))
                    && match self.battlefield_find(card.id) {
                        Some(c) => c.controller == s.controller,
                        None => self.players.get(s.controller).is_some_and(|pl| pl.library.iter().any(|c| c.id == card.id)),
                    }
            })
    }

    fn is_prepared_spell(&self, card: &crate::card::CardInstance) -> bool {
        self.battlefield.iter().any(|c| {
            c.definition.prepare_spell.as_ref().is_some_and(|d| std::sync::Arc::ptr_eq(d, &card.definition))
        })
    }

    /// CR 613.4 — a card's base power and toughness: a battlefield
    /// permanent's after layers 7a/7b (`ComputedPermanent::base_pt`, exact
    /// for the small N every reader asks about), anything else's printed or CDA pair.
    pub(crate) fn base_pt_of(&self, card: &crate::card::CardInstance) -> (i32, i32) {
        self.computed_permanent(card.id)
            .map_or_else(
                || {
                    let or = |power, printed| self.zoned_cda_pt(card, power).unwrap_or(printed);
                    (or(true, card.definition.power), or(false, card.definition.toughness))
                },
                |cp| cp.base_pt(),
            )
    }

    /// `R::ManaValueEqualsOneAmong` / `ManaValueLessThanOneAmong` /
    /// `ManaValueOneAboveOneAmong` — `fits` the mana value of some battlefield
    /// permanent matching `filter` from `controller`'s side.
    fn mana_value_matches_one_among(
        &self,
        filter: &crate::card::SelectionRequirement,
        controller: usize,
        source: Option<CardId>,
        fits: impl Fn(u32) -> bool,
    ) -> bool {
        self.battlefield.iter().any(|c| {
            fits(self.zone_mana_value(c))
                && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), controller, source)
        })
    }

    /// Every counter (keyword counters included, CR 122.1) on the
    /// permanents `seat` controls.
    pub(crate) fn counters_among_permanents_of(&self, seat: usize) -> u32 {
        self.battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .map(|c| c.total_counters())
            .fold(0u32, u32::saturating_add)
    }

    /// One of the five board/resource tallies the EXO Keeper and Oath cycles
    /// compare between two seats.
    pub fn player_tally(&self, seat: usize, what: crate::card::PlayerTally) -> i64 {
        use crate::card::PlayerTally;
        match what {
            PlayerTally::Life => self.players[seat].life as i64,
            PlayerTally::CardsInHand => self.players[seat].hand.len() as i64,
            PlayerTally::CreaturesControlled => self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && self.computed_is_creature(c))
                .count() as i64,
            PlayerTally::LandsControlled => self.lands_controlled_by(seat) as i64,
            PlayerTally::NonbasicLandsControlled => self
                .battlefield
                .iter()
                .filter(|c| {
                    c.controller == seat
                        && self.is_land_now(c)
                        && !self.has_supertype_now(c, crate::card::Supertype::Basic)
                })
                .count() as i64,
            PlayerTally::CreatureCardsInGraveyard => self.players[seat]
                .graveyard
                .iter()
                .filter(|c| self.computed_is_creature(c))
                .count() as i64,
        }
    }

    /// CR 700.5 — `player`'s devotion to `colors`: the number of mana
    /// symbols matching any listed color among the mana costs of
    /// permanents they control. A hybrid / Phyrexian / mono-hybrid pip
    /// counts once if it contains any of the colors.
    pub fn devotion_to(&self, player: usize, colors: &[crate::mana::Color]) -> i32 {
        let matches = |c: &crate::mana::Color| colors.contains(c);
        let pips = self
            .battlefield
            .iter()
            .filter(|card| card.controller == player)
            .flat_map(|card| card.definition.cost.symbols.iter())
            .filter(|sym| match sym {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::MonoHybrid(_, c)
                | ManaSymbol::ColorlessHybrid(c) => matches(c),
                ManaSymbol::Hybrid(a, b) => matches(a) || matches(b),
                _ => false,
            })
            .count() as i32;
        // CR 700.5 — Altar of the Pantheon adds 1 to every non-empty devotion
        // query (to each color and combination).
        let bonus = if colors.is_empty() {
            0
        } else {
            self.battlefield
                .iter()
                .filter(|card| card.controller == player)
                .filter(|card| {
                    self.live_statics(card).iter().any(|s| {
                        matches!(s.effect, crate::effect::StaticEffect::DevotionBonus)
                    })
                })
                .count() as i32
        };
        pips + bonus
    }

    /// Tokens `e` would mint if it resolved now under `ctx`: `CreateToken` /
    /// `CreateTokenCopyOf` counts, one per `Populate`, `Seq` summed, and a
    /// `ForEach` scaled by how many its selector picks, each mint under the
    /// controller's doublers (CR 614.13). The bot's board-bound gates read
    /// it; anything else counts 0.
    pub(crate) fn effect_token_estimate(&self, e: &crate::effect::Effect, ctx: &EffectContext) -> i64 {
        use crate::effect::Effect;
        match e {
            Effect::CreateToken { who, count, definition } | Effect::CreateTokenAttacking { who, count, definition, .. } => {
                let n = self.evaluate_value(count, ctx).max(0) as u32;
                let creature = definition.card_types.contains(&crate::card::CardType::Creature);
                // A Mondrak board turned one Romana II copy into 901 tokens.
                if n == 0 {
                    return 0;
                }
                let under = |p: usize| {
                    let made = self.token_replacement_estimate(p, self.scaled_token_count(p, n, creature), &definition.name);
                    let fanned = made.saturating_add(made.saturating_mul(self.token_entry_fanout(p, definition)));
                    fanned.saturating_add(self.end_step_token_echo(p, fanned))
                };
                // Each recipient's doublers, not the caster's: Rapid
                // Hybridization on one of ten Exalted Sunborns handed their
                // controller 512 Frog Lizards (5 seats 32164 game 2712). An
                // unresolved recipient (a target not yet chosen) prices as yours.
                if matches!(who, crate::effect::PlayerRef::You) {
                    return under(ctx.controller);
                }
                let to = self.resolve_players(who, ctx);
                if to.is_empty() { under(ctx.controller) } else { to.into_iter().map(under).fold(0i64, i64::saturating_add) }
            }
            Effect::CreateTokenCopyOf { who, count, source, .. } => {
                let n = self.evaluate_value(count, ctx).max(0) as u32;
                // A copy of a creature is a creature token: Ojer Taq triples it.
                let copied: Vec<&crate::game::CardInstance> = self
                    .resolve_selector(source, ctx)
                    .iter()
                    .filter_map(|e| e.as_card_id().and_then(|id| self.battlefield_find(id)))
                    .collect();
                let creature = copied.iter().any(|c| self.computed_is_creature(c));
                if n == 0 {
                    return 0;
                }
                let name = copied.first().map_or("", |c| c.definition.name);
                // Each recipient's doublers, as `CreateToken`.
                let under = |p: usize| {
                    // CR 614.13 — a copy of a multiplier past the doubler ceiling
                    // makes every later mint outgrow the board: Mirage Mockery
                    // copying a third Mondrak made eleven, and Council of Reeds'
                    // next copy 2,048 (3 seats 32092 game 890).
                    let made = self.token_replacement_estimate(p, self.scaled_token_count(p, n, creature), name);
                    // All `made` copies of a doubler count toward the ceiling:
                    // kicked Rite of Replication's five copies of Ojer Taq were
                    // fifteen triplers (5 seats 32167 game 1299).
                    let doublings = i64::from(self.token_doubling_equivalents(p));
                    let past_ceiling = |c: &crate::game::CardInstance| {
                        let w = i64::from(GameState::token_multiplier_weight(c));
                        w > 0 && doublings.saturating_add(made.saturating_mul(w)) >= i64::from(crate::recommend::TOKEN_DOUBLER_CEILING)
                    };
                    if copied.iter().any(|c| past_ceiling(c) || self.token_copy_is_runaway_doubler(p, c.id)) {
                        return crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                    }
                    let sagas = copied.iter().map(|c| self.saga_copy_mint(p, c)).fold(0i64, i64::saturating_add);
                    made.saturating_add(made.saturating_mul(sagas))
                };
                let to = match who {
                    crate::effect::PlayerRef::You => Vec::new(),
                    _ => self.resolve_players(who, ctx),
                };
                if to.is_empty() { under(ctx.controller) } else { to.into_iter().map(under).fold(0i64, i64::saturating_add) }
            }
            // CR 603.2 — a mill of the controller fires their "whenever you
            // mill one or more creature cards" mints, priced as if one is
            // milled: Sidisi, Brood Tyrant cast under ten Parallel Lives
            // minted 942 Zombies off its own ETB mill (8 seats 32113 game 1217).
            Effect::Mill { who, amount } => {
                let seat = ctx.controller;
                if self.evaluate_value(amount, ctx) <= 0
                    || !self.resolve_selector(who, ctx).iter().any(|e| matches!(e, EntityRef::Player(p) if *p == seat))
                {
                    return 0;
                }
                self.mill_mint_estimate(seat, ctx.source)
            }
            // CR 603.6a — a mass return's ETB mints, each read with the others
            // already in (they enter at once): Raise the Past returned 29 Hare
            // Apparents under Delney + Panharmonicon, 924 Rabbits (8 seats
            // 32111 game 2793). Each entering creature card also feeds the
            // entering-copy triggers (Preston, the Vanisher).
            Effect::Move { what, to: crate::effect::ZoneDest::Battlefield { controller, .. } } => {
                let moved = self.resolve_selector(what, ctx);
                let entering: Vec<CardInstance> = moved
                    .iter()
                    .filter_map(|e| e.as_card_id())
                    .filter(|&id| self.battlefield_find(id).is_none())
                    .filter_map(|id| self.find_card_anywhere(id).cloned())
                    .collect();
                // A permanent moved back onto the battlefield is a blink's
                // return (an exile first in the same `Seq`): Airbender
                // Ascension's end-step blink (7 seats 32325 game 187).
                let to = self.resolve_player(controller, ctx).unwrap_or(ctx.controller);
                moved
                    .iter()
                    .filter_map(|e| e.as_card_id().and_then(|id| self.battlefield_find(id)))
                    .map(|c| self.reentry_mint(c, to))
                    .fold(self.mass_entry_mint(&entering, ctx.controller), i64::saturating_add)
            }
            // The same for "return all ... from your graveyard": Ascend from
            // Avernus at X = 18 returned 28 Hare Apparents beside Delney, the
            // board cap in one resolution (5 seats 32293 game 1007).
            Effect::ReturnAllMatchingFromGraveyardToBattlefield { who, filter, .. } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let filter = filter.resolve_x(ctx.x_value);
                let entering: Vec<CardInstance> = self.players[p]
                    .graveyard
                    .iter()
                    .filter(|c| self.evaluate_requirement_static(&filter, &Target::Permanent(c.id), ctx.controller, ctx.source))
                    .cloned()
                    .collect();
                self.mass_entry_mint(&entering, ctx.controller)
            }
            // CR 603.6a / 111.7 — a flicker's return fires each returning
            // card's own ETB mint (tokens don't come back): Eerie Interlude on
            // 20 Hare Apparents under Panharmonicon + Delney at an 896-permanent
            // board, ~1,200 Rabbits at the end step (7 seats 32323 game 1248).
            Effect::ExileAndReturnToOwner { what }
            | Effect::ExileAndReturnUnderYourControl { what }
            | Effect::ExileReturnToOwnerNextEndStep { what, .. }
            | Effect::ExileReturnAtOwnersNextEndStep { what }
            | Effect::ExileReturnNextEndStep { what, .. }
            | Effect::ExileReturnAtYourNextUpkeep { what } => {
                let under_you = matches!(e, Effect::ExileAndReturnUnderYourControl { .. });
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                self.resolve_selector(what, ctx)
                    .iter()
                    .filter_map(|t| t.as_card_id().and_then(|id| self.battlefield_find(id)))
                    .map(|c| self.reentry_mint(c, if under_you { ctx.controller } else { c.owner }))
                    .fold(0i64, |n, m| n.saturating_add(m).min(cap))
            }
            // A token copy of a random permanent card from the graveyard: a
            // copied multiplier past the ceiling is board-bound (Sin, Spira's
            // Punishment drew Parallel Lives on attack, 943 Arcane Signets: 8
            // seats 32113 game 1217); otherwise one token under the doublers.
            Effect::ExileRandomGraveyardCopyTapped { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let seat = ctx.controller;
                let mut cards = self.players[p].graveyard.iter().filter(|c| c.definition.is_permanent()).peekable();
                if cards.peek().is_none() {
                    return 0;
                }
                let runaway = cards.any(|c| {
                    let w = Self::token_multiplier_weight(c);
                    w > 0
                        && self.token_doubling_equivalents(seat).saturating_add(self.scaled_token_count(seat, 1, false).saturating_mul(w))
                            >= crate::recommend::TOKEN_DOUBLER_CEILING
                });
                if runaway {
                    return crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                }
                // A land card repeats the process (CR 111.1: each copy is a land
                // entering): graveyard lands under three doublers and eight
                // Tireless Provisioners minted 512 Foods a land in one attack (8
                // seats 32351 game 2277). Every land counted: the safe side.
                let lands = self.players[p].graveyard.iter().filter(|c| c.definition.is_land()).count() as i64;
                let land_tokens = lands.saturating_mul(i64::from(self.scaled_token_count(seat, 1, false)));
                let landfall = if land_tokens > 0 { self.landfall_token_estimate_any_board(seat) } else { 0 };
                let last = self.players[p].graveyard.iter().any(|c| c.definition.is_permanent() && !c.definition.is_land());
                let last = if last { i64::from(self.scaled_token_count(seat, 1, true)) } else { 0 };
                last.saturating_add(land_tokens.saturating_mul(landfall.saturating_add(1)))
                    .min(crate::recommend::MAX_BATTLEFIELD as i64 + 1)
            }
            // CR 701.36 — one creature token's copy under the doublers; a forced
            // pick (every creature token a runaway) is board-bound outright
            // (Song of the Worldsoul populating Ojer Taqs: 990, `--a dflt`
            // 32062 6 seats game 581).
            Effect::Populate { .. } => {
                let p = ctx.controller;
                let mut tokens = self.battlefield.iter().filter(|c| c.is_token && c.controller == p && self.computed_is_creature(c));
                let Some(first) = tokens.next() else { return 0 };
                if self.populate_copy_runs_away(p, first.id) && tokens.all(|c| self.populate_copy_runs_away(p, c.id)) {
                    return crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                }
                i64::from(self.scaled_token_count(p, 1, true))
            }
            // CR 702.116a — myriad: a token copy of the source attacking each
            // other opponent. A copied tripler compounds (Auton Soldier as Ojer
            // Taq: 243 + 729 copies in one attack, 8-seat pod 31958 game 7).
            Effect::Myriad | Effect::CopiesAttackEachOtherOpponent { .. } => {
                let Some(src) = ctx.source.and_then(|id| self.battlefield_find(id)) else { return 0 };
                let copies = self.opponents_of(ctx.controller).len().saturating_sub(1);
                let creature = self.computed_is_creature(src);
                let weight = GameState::token_multiplier_weight(src);
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                let (mut total, mut extra) = (0i64, 0u32);
                for _ in 0..copies {
                    let mut made = i64::from(self.scaled_token_count(ctx.controller, 1, creature));
                    for _ in 0..extra {
                        if made >= cap {
                            break;
                        }
                        made *= 2;
                    }
                    total = (total + made).min(cap);
                    extra = extra.saturating_add((made.min(64) as u32).saturating_mul(weight));
                }
                // CR 603.6a — each copy enters and fires the source's own "when
                // this enters" mint: five Aang and Katara with myriad made 15
                // copies, ~47 Allies each (7 seats 32301 game 654).
                let etb: i64 = src
                    .definition
                    .triggered_abilities
                    .iter()
                    .filter(|t| {
                        t.event.kind == crate::card::EventKind::EntersBattlefield
                            && t.event.scope == crate::card::EventScope::SelfSource
                    })
                    .map(|t| self.effect_token_estimate(&t.effect, ctx))
                    .fold(0i64, i64::saturating_add);
                total.saturating_add(total.saturating_mul(etb)).min(cap)
            }
            // CR 707.10f — a copy of a permanent spell resolves as a token; a
            // copied multiplier compounds over the later copies (See Double
            // copying Ojer Taq under Mondrak: 996 Ojers, audit 31959 5 seats
            // seed 3199380).
            Effect::CopySpell { what, count }
            | Effect::CopySpellMayChooseTargets { what, count }
            | Effect::CopySpellWithRiders { what, count, .. } => {
                let n = self.evaluate_value(count, ctx).max(0) as u32;
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                let ids: Vec<CardId> = match what {
                    crate::effect::Selector::TriggerSource => ctx.trigger_source.into_iter().collect(),
                    crate::effect::Selector::This => ctx.source.map(EntityRef::Card).into_iter().collect(),
                    _ => self.resolve_selector(what, ctx),
                }
                .into_iter()
                .filter_map(|e| match e {
                    EntityRef::Permanent(c) | EntityRef::Card(c) => Some(c),
                    _ => None,
                })
                .collect();
                let mut total = 0i64;
                for id in ids {
                    let Some(card) = self.stack.iter().find_map(|si| match si {
                        StackItem::Spell { card, .. } if card.id == id => Some(card),
                        _ => None,
                    }) else {
                        continue;
                    };
                    // A copy of a token instant / sorcery mints as it does:
                    // Thousand-Year Storm copied Rise from the Tides into 981
                    // Zombies (7 seats 32064 game 1977).
                    if !card.definition.is_permanent() {
                        let mut sctx = EffectContext::for_spell(ctx.controller, None, 0, 0);
                        sctx.source = Some(id);
                        let each = self.effect_token_estimate(&card.definition.effect, &sctx);
                        total = total.saturating_add(each.saturating_mul(i64::from(n))).min(cap);
                        continue;
                    }
                    let creature = card.definition.is_creature();
                    let weight = GameState::token_multiplier_weight(card);
                    let mut extra = 0u32;
                    for _ in 0..n {
                        let mut made = self.token_replacement_estimate(
                            ctx.controller,
                            self.scaled_token_count(ctx.controller, 1, creature),
                            card.definition.name,
                        );
                        for _ in 0..extra {
                            if made >= cap {
                                break;
                            }
                            made *= 2;
                        }
                        total = (total + made).min(cap);
                        extra = extra.saturating_add((made.min(64) as u32).saturating_mul(weight));
                    }
                }
                total
            }
            // CR 707.10 — a copy of a triggered ability on the stack mints what
            // it mints: Firebender Ascension copying Myrel, Shield of Argive's
            // "X Soldiers, X the Soldiers you control" (31963 7 seats game 1216).
            Effect::CopyAbility { what, times } => {
                let n = i64::from(self.evaluate_value(times, ctx).max(0));
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                let mut total = 0i64;
                for t in self.resolve_selector(what, ctx) {
                    let Some(pos) = t.as_card_id().and_then(|cid| self.stack_ability_pos(cid, Some(ctx.controller)))
                    else {
                        continue;
                    };
                    let StackItem::Trigger { source, effect, .. } = &self.stack[pos] else { continue };
                    let mut tctx = EffectContext::for_spell(ctx.controller, None, 0, 0);
                    tctx.source = Some(*source);
                    total = (total + n.saturating_mul(self.effect_token_estimate(effect, &tctx))).min(cap);
                }
                total
            }
            // A modal spell is priced at its largest mode.
            Effect::ChooseModesCast { modes, .. } | Effect::ChooseMode(modes) => {
                modes.iter().map(|m| self.effect_token_estimate(m, ctx)).max().unwrap_or(0)
            }
            Effect::MayDo { body, .. } => self.effect_token_estimate(body, ctx),
            Effect::Investigate { body } | Effect::OneSearch { body, .. } => self.effect_token_estimate(body, ctx),
            // "Create a token for each excess damage": the count reads 0 until
            // the damage resolves, so price it at the damage dealt before it
            // (Windswift Slice off a 2,203-power Priest of Titania under
            // Doubling Season, 979 Elf Warriors: 5 seats 32111 game 2347).
            Effect::Seq(es) => {
                let mut dealt = 0i32;
                let mut n = 0i64;
                for e in es {
                    match e {
                        Effect::DealDamage { amount, .. } | Effect::DealDamageFrom { amount, .. } => {
                            dealt = dealt.max(self.evaluate_value(amount, ctx));
                        }
                        Effect::CreateToken { who, count: Value::ExcessDamageDealtThisResolution, definition } => {
                            let priced =
                                Effect::CreateToken { who: who.clone(), count: Value::Const(dealt), definition: definition.clone() };
                            n = n.saturating_add(self.effect_token_estimate(&priced, ctx));
                            continue;
                        }
                        _ => {}
                    }
                    n = n.saturating_add(self.effect_token_estimate(e, ctx));
                }
                n
            }
            // A branch the estimate can't settle is priced at its larger arm.
            Effect::If { then, else_, .. } => {
                self.effect_token_estimate(then, ctx).max(self.effect_token_estimate(else_, ctx))
            }
            // "For each token you control, create a token that's a copy of it"
            // (Second Harvest) prices each copy by what it copies: a Food's
            // copy is a Food mint (Academy Manufactor), 31955 game 726.
            Effect::ForEach { selector, body }
                if matches!(&**body, Effect::CreateTokenCopyOf { source: crate::effect::Selector::TriggerSource, .. }) =>
            {
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                let seat = ctx.controller;
                // CR 614.13 — the copies land together, so the copied doublers'
                // doublings sum: Second Harvest took a seat to ten Parallel
                // Lives, each copy under the ceiling alone (8 seats 32113 game 1217).
                let (base, per) = (self.token_doubling_equivalents(seat), self.scaled_token_count(seat, 1, false));
                let mut added = 0u32;
                let mut total = 0i64;
                for item in self.resolve_selector(selector, ctx) {
                    if total >= cap {
                        break;
                    }
                    let w = item.as_card_id().and_then(|id| self.battlefield_find(id)).map_or(0, GameState::token_multiplier_weight);
                    if w > 0 {
                        added = added.saturating_add(per.saturating_mul(w));
                        if base.saturating_add(added) >= crate::recommend::TOKEN_DOUBLER_CEILING {
                            return cap;
                        }
                    }
                    let mut ictx = ctx.clone();
                    ictx.trigger_source = Some(item);
                    total += self.effect_token_estimate(body, &ictx);
                }
                total.min(cap)
            }
            Effect::ForEach { selector, body } => {
                let n = self.resolve_selector(selector, ctx).len() as i64;
                if n == 0 { 0 } else { n * self.effect_token_estimate(body, ctx) }
            }
            Effect::TargetsExactlyX { body } => self.effect_token_estimate(body, ctx),
            // Once per chosen target. A token copy of a doubler (CR 614.13)
            // doubles every later target's copies: Doppelgang at X 5 copying
            // Adrix and Nev minted thousands of Lotus Cobras (3-seat sweep
            // seed 927222) while the gate priced it at 0.
            Effect::ApplyToTargets { effect: body, .. } => {
                let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                let (mut total, mut extra) = (0i64, 0u32);
                for t in &ctx.targets {
                    let mut tctx = ctx.clone();
                    tctx.targets = vec![t.clone()];
                    let mut made = self.effect_token_estimate(body, &tctx);
                    for _ in 0..extra {
                        if made >= cap {
                            break;
                        }
                        made *= 2;
                    }
                    total = (total + made).min(cap);
                    let weight = match t {
                        crate::game::types::Target::Permanent(id) => {
                            self.battlefield_find(*id).map_or(0, GameState::token_multiplier_weight)
                        }
                        _ => 0,
                    };
                    if weight > 0 && body.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. })) {
                        extra = extra.saturating_add((made.min(64) as u32).saturating_mul(weight));
                    }
                }
                total
            }
            // Inkshield: a mint per damage prevented, priced at the power of
            // everything attacking the caster — 932 Inklings off a Cat swing
            // (8 seats 32094 game 1889).
            Effect::WheneverCombatDamageToYouPreventedThisTurn { body } => {
                let power: i64 = self
                    .attacking
                    .iter()
                    .filter(|a| a.target == crate::game::types::AttackTarget::Player(ctx.controller))
                    .filter_map(|a| self.battlefield_find(a.attacker))
                    .map(|c| i64::from(self.effective_power(c).max(0)))
                    .fold(0i64, i64::saturating_add);
                if power == 0 {
                    return 0;
                }
                let mut tctx = ctx.clone();
                tctx.event_amount = power.min(crate::recommend::MAX_BATTLEFIELD as i64) as u32;
                self.effect_token_estimate(body, &tctx)
            }
            // A trigger that targets a player as it goes on the stack prices its
            // largest pick: Ferrafor counting an Ozolith seat's counters made
            // 989 Saprolings under Ojer Taq (4 seats 32094 game 1364).
            Effect::TargetPlayerThen { then, .. } => {
                if ctx.targets.iter().any(|t| matches!(t, crate::game::types::Target::Player(_))) {
                    return self.effect_token_estimate(then, ctx);
                }
                self.living_seats()
                    .map(|p| {
                        let mut pctx = ctx.clone();
                        pctx.targets = vec![crate::game::types::Target::Player(p)];
                        self.effect_token_estimate(then, &pctx)
                    })
                    .max()
                    .unwrap_or(0)
            }
            // An unpaid tax mints: priced as if nobody pays (Smothering Tithe's
            // Treasure; 7 seats 32139 game 246).
            Effect::UnlessPlayerPays { then, .. } => self.effect_token_estimate(then, ctx),
            // CR 701.14a — each fighter is dealt the other's power: a Sekki or
            // Hornet Nest fighter mints that many. Prizefight pitted Sekki
            // against a 113-power Mutagen Man under three doublers, 904 Spirits
            // (8 seats 32062 game 171, `--a dflt`).
            Effect::Fight { attacker, defender } => {
                let one = |s: &crate::effect::Selector| {
                    self.resolve_selector(s, ctx).first().and_then(|e| e.as_card_id()).and_then(|id| self.battlefield_find(id))
                };
                let (Some(a), Some(d)) = (one(attacker), one(defender)) else { return 0 };
                self.damage_mint_estimate(a, self.effective_power(d))
                    .saturating_add(self.damage_mint_estimate(d, self.effective_power(a)))
            }
            _ => 0,
        }
    }

    /// Tokens `recipient` mints for its controller when dealt `amount` damage:
    /// Sekki's prevent-and-trade static and "whenever ~ is dealt damage" mints.
    pub(crate) fn damage_mint_estimate(&self, recipient: &CardInstance, amount: i32) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let seat = recipient.controller;
        let mut n = 0i64;
        for sa in self.live_statics(recipient).iter() {
            if let crate::effect::StaticEffect::PreventDamageToSelfTradingCounters { token, .. } = &sa.effect {
                let creature = token.card_types.contains(&crate::card::CardType::Creature);
                n += self.token_replacement_estimate(seat, self.scaled_token_count(seat, amount as u32, creature), &token.name);
            }
        }
        let mut tctx = EffectContext::for_spell(seat, None, 0, 0);
        tctx.source = Some(recipient.id);
        tctx.event_amount = amount as u32;
        for t in &recipient.definition.triggered_abilities {
            if t.event.kind == crate::card::EventKind::DealtDamage && t.event.scope == crate::card::EventScope::SelfSource {
                n += self.effect_token_estimate(&t.effect, &tctx);
            }
        }
        n
    }

    /// Permanent `cid` was put onto the battlefield by being cast, from any
    /// zone. One already gone reads its last-known object (CR 603.10a / 608.2h):
    /// a Karmic Guide cast into an opposing Elesh Norn was still cast.
    fn permanent_was_cast(&self, cid: CardId) -> bool {
        let object = self
            .battlefield
            .find_by_id(cid)
            .or_else(|| self.died_card_snapshots.get(&cid))
            .or_else(|| self.leaves_bf_lki.get(&cid));
        object.is_some_and(|c| {
            !c.is_token
                && (c.cast_from_hand
                    || c.cast_from_exile
                    || c.cast_from_library
                    || c.cast_from_graveyard
                    || c.cast_from_command
                    || c.cast_via_flashback
                    || c.cast_from_suspend
                    || c.cast_from_escape)
        })
    }

    /// `n` tokens named `name` minted for `seat`, after the mint replacements
    /// the multipliers don't cover: Academy Manufactor makes a Clue / Food /
    /// Treasure mint one of each (CR 614.1a), a second three, each Chatterfang adds that
    /// many Squirrels, and each Peregrin Took one more Food per mint, itself
    /// doubled. Over-counts a Chatterfang whose rider a copy skips.
    pub(crate) fn token_replacement_estimate(&self, seat: usize, n: u32, name: &str) -> i64 {
        use crate::effect::StaticEffect;
        let n = i64::from(n);
        let (mut per_token, mut per_mint, mut per_mint_cft) = (0i64, 0i64, 0i64);
        let of_each = 3i64.pow(self.one_of_each_makers(seat));
        let cft = |name: &str| matches!(name, "Clue" | "Food" | "Treasure");
        for c in self.battlefield.iter().filter(|c| c.controller == seat) {
            for sa in self.live_statics(c).iter() {
                match &sa.effect {
                    StaticEffect::TokenCreationAddsTokenPerToken { .. } => per_token += 1,
                    StaticEffect::TokenCreationAddsToken { definition } => {
                        per_mint += 1;
                        per_mint_cft += i64::from(cft(&definition.name));
                    }
                    _ => {}
                }
            }
        }
        let n = if cft(name) { n * of_each } else { n };
        // The rider is minted like any token (`mint_tokens_scaled`): Academy
        // Manufactor makes Peregrin Took's Food one of each too — 12 a
        // Nuka-Cola Treasure under Doubling Season, not 8 (5 seats 32040 game 586).
        let per_mint = per_mint + (of_each - 1) * per_mint_cft;
        let extra = if per_mint > 0 && n > 0 { per_mint * i64::from(self.scaled_token_count(seat, 1, false)) } else { 0 };
        n + n * per_token + extra
    }

    /// Tokens the spells and triggers already on the stack would mint as
    /// they resolve — the board a new token effect has to fit beside.
    pub(crate) fn pending_stack_tokens(&self) -> i64 {
        let _memo = crate::game::token_scale_memo::Scope::open(self);
        crate::game::token_scale_memo::cached_stack(self, || self.pending_stack_tokens_uncached())
    }

    /// Stops at the board bound: every reader subtracts it from
    /// `BOARD_GATE` room, and pricing 424 stacked Second Harvests against
    /// ~300 tokens each took 27 minutes of one 6-seat pod (32721 game 938).
    fn pending_stack_tokens_uncached(&self) -> i64 {
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        let mut total = 0i64;
        for (i, si) in self.stack.iter().enumerate() {
            if total >= cap {
                return cap;
            }
            total = total.saturating_add(match si {
                StackItem::Trigger { source, controller, effect, trigger_source, .. } => {
                    let mut tctx = EffectContext::for_spell(*controller, None, 0, 0);
                    tctx.source = Some(*source);
                    tctx.trigger_source = *trigger_source;
                    self.effect_token_estimate(effect, &tctx)
                }
                StackItem::Spell { card, caster, x_value, .. } => {
                    let mut tctx = EffectContext::for_spell(*caster, None, 0, 0);
                    tctx.source = Some(card.id);
                    self.entering_mint_estimate(card, *caster, *x_value)
                        .saturating_add(self.stacked_permanent_count_mint(card, *caster, &self.stack[i + 1..]))
                        .saturating_add(self.effect_token_estimate(&card.definition.effect, &tctx))
                }
            });
        }
        total.min(cap)
    }

    /// Tokens `seat`'s "whenever you mill" triggers mint off one mill: the
    /// battlefield's, plus `entering`'s own when it isn't there yet (an ETB or
    /// attack mill priced before the card lands). Each mints once per batch.
    fn mill_mint_estimate(&self, seat: usize, entering: Option<CardId>) -> i64 {
        use crate::card::{EventKind, EventScope};
        let mints = |c: &CardInstance| {
            let mut ctx = EffectContext::for_spell(seat, None, 0, 0);
            ctx.source = Some(c.id);
            c.definition
                .triggered_abilities
                .iter()
                .filter(|t| {
                    t.event.kind == EventKind::CardMilled
                        && matches!(t.event.scope, EventScope::YourControl | EventScope::AnyPlayer)
                        // A mill that mills again would price itself forever.
                        && !t.effect.any_nested(&|e| matches!(e, crate::effect::Effect::Mill { .. }))
                })
                .map(|t| self.effect_token_estimate(&t.effect, &ctx))
                .fold(0i64, i64::saturating_add)
        };
        let own = entering
            .filter(|&id| self.battlefield_find(id).is_none())
            .and_then(|id| self.find_card_anywhere(id))
            .map_or(0, mints);
        self.battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .map(mints)
            .fold(own, i64::saturating_add)
    }

    /// Tokens a new copy of Saga `c` mints for `p` over its chapters (CR
    /// 715.3a: it enters with a lore counter, then gains one a turn); a
    /// chapter's token copy is one scaled token, not a recursion. Romana II
    /// copied City of Death tokens under four Adrix and Nev, each copy 16
    /// Treasures then five copies of 16 (7 seats 32222 game 60). 0 for a non-Saga.
    ///
    /// CR 614.13 — a chapter whose only token targets are `p`'s doublers
    /// compounds: each copy is another doubler for the next chapter. Three
    /// Blind Mice entered on two lore counters under Doubling Season, so II
    /// fired beside I and could take only a Doubling Season token: 16, then
    /// the board cap (3 seats 32316 game 1343).
    pub(crate) fn saga_copy_mint(&self, p: usize, c: &CardInstance) -> i64 {
        if c.definition.saga_chapters.is_empty() {
            return 0;
        }
        let copies = |e: &crate::effect::Effect| e.any_nested(&|e| matches!(e, crate::effect::Effect::CreateTokenCopyOf { .. }));
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        let tokens = || self.battlefield.iter().filter(|t| t.controller == p && t.is_token);
        let w = tokens().map(|t| i64::from(GameState::token_multiplier_weight(t))).max().unwrap_or(0);
        // A Treasure / Food / Clue shields only the chapters that fire on
        // entry; it is spent before a later one: City of Death's own Treasures
        // went for mana and IV could copy only an Adrix and Nev token (6 seats
        // 32325 game 870).
        let lasts = |acts: &[crate::effect::ActivatedAbility]| !acts.iter().any(|a| a.sac_cost);
        let plain_now = tokens().any(|t| GameState::token_multiplier_weight(t) == 0);
        let mut plain_later = tokens().any(|t| GameState::token_multiplier_weight(t) == 0 && lasts(&t.definition.activated_abilities));
        // CR 714.3b — chapters up to the entering lore count trigger together,
        // their targets chosen before any of them makes a token.
        let entry_lore = if w > 0 && !plain_later && c.definition.saga_chapters.iter().any(|(_, e)| copies(e)) {
            let mut g = self.clone();
            let mut s = c.clone();
            s.controller = p;
            let id = s.id;
            g.battlefield.push(s);
            g.scaled_counter_count_on(id, crate::card::CounterType::Lore, 1)
        } else {
            1
        };
        let mut doublings = i64::from(self.token_doubling_equivalents(p));
        let mut extra = 0u32;
        let mut made_plain = false;
        let ctx = EffectContext::for_trigger(c.id, p, None, 0);
        let mut total = 0i64;
        for (chapter, e) in &c.definition.saga_chapters {
            let plain = if *chapter > entry_lore {
                plain_later |= made_plain;
                plain_later
            } else {
                plain_now
            };
            let n = if copies(e) {
                let made = (i64::from(self.scaled_token_count(p, 1, false)) << extra.min(16)).min(cap);
                if w > 0 && !plain {
                    doublings = doublings.saturating_add(made.saturating_mul(w));
                    if doublings >= i64::from(crate::recommend::TOKEN_DOUBLER_CEILING) {
                        return cap;
                    }
                    extra = extra.saturating_add(u32::try_from(made.saturating_mul(w)).unwrap_or(u32::MAX));
                }
                made
            } else {
                let n = self.effect_token_estimate(e, &ctx);
                made_plain |= n > 0
                    && e.any_nested(&|e| {
                        matches!(e, crate::effect::Effect::CreateToken { definition, .. } if lasts(&definition.activated_abilities))
                    });
                n
            };
            total = total.saturating_add(n);
        }
        total
    }

    /// The tokens `entering` (cards entering at once under `seat`) mint: each
    /// self-ETB mint read with the others already in (CR 603.6a), plus the
    /// entering-copy triggers each one feeds (Preston, the Vanisher).
    fn mass_entry_mint(&self, entering: &[CardInstance], seat: usize) -> i64 {
        let minting = |c: &CardInstance| {
            c.definition.triggered_abilities.iter().any(|t| {
                t.event.kind == crate::card::EventKind::EntersBattlefield
                    && t.event.scope == crate::card::EventScope::SelfSource
                    && t.effect.any_nested(&|e| {
                        matches!(e, crate::effect::Effect::CreateToken { .. } | crate::effect::Effect::CreateTokenCopyOf { .. })
                    })
            })
        };
        let copies = entering.iter().map(|c| self.entering_copy_mint(seat, c)).fold(0i64, i64::saturating_add);
        if !entering.iter().any(minting) {
            return copies;
        }
        let mut g = self.clone();
        for c in entering {
            let mut c = c.clone();
            c.controller = seat;
            g.battlefield.push(c);
        }
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        entering
            .iter()
            .filter(|c| minting(c))
            .fold(copies.min(cap), |n, c| n.saturating_add(g.entering_mint_estimate(c, seat, 0)).min(cap))
    }

    /// Tokens permanent `c` mints re-entering under `seat` (a blink's return,
    /// CR 400.7): its own ETB mints plus the entering-copy triggers it feeds
    /// (Preston, the Vanisher). A token doesn't come back (CR 111.7).
    pub(crate) fn reentry_mint(&self, c: &CardInstance, seat: usize) -> i64 {
        if c.is_token {
            return 0;
        }
        self.entering_mint_estimate(c, seat, 0).saturating_add(self.entering_copy_mint(seat, c))
    }

    /// A permanent card's own "when this enters" mint, once per fire (CR
    /// 603.2d); 0 for a non-permanent. Thrumming Stone's ripple stacked twelve
    /// free Hare Apparents under Panharmonicon + Delney, each priced at 0, to
    /// 816 Rabbits (8 seats 32070 game 617).
    pub(crate) fn entering_mint_estimate(&self, card: &CardInstance, caster: usize, x: u32) -> i64 {
        if !card.definition.is_permanent() {
            return 0;
        }
        // A blink among its own triggers re-prices its own entry (and two
        // such permanents each other's): `mass_entry_mint` puts the entrant on
        // the board, so the return finds it there. Bounded nesting — the
        // unbounded walk overflowed a pod worker's stack (7 seats 32755 game
        // 374). Deeper re-entries price 0.
        thread_local!(static DEPTH: std::cell::Cell<u8> = const { std::cell::Cell::new(0) });
        struct Nest(u8);
        impl Drop for Nest {
            fn drop(&mut self) {
                DEPTH.set(self.0);
            }
        }
        let depth = DEPTH.get();
        if depth >= ENTERING_MINT_MAX_NEST {
            return 0;
        }
        DEPTH.set(depth + 1);
        let _nest = Nest(depth);
        let mut ctx = EffectContext::for_spell(caster, None, 0, x);
        ctx.source = Some(card.id);
        // CR 701.36 — a recurring populate (Growing Ranks' upkeep, Nesting
        // Dovehawk's combat) whose only picks are runaway doublers is mandatory
        // once it lands: two Exalted Sunborn tokens grew to 983 (6 seats 32111
        // game 1349). Priced board-bound at the cast.
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        let runaway = |e: &crate::effect::Effect| {
            matches!(e, crate::effect::Effect::Populate { .. }) && self.effect_token_estimate(e, &ctx) >= cap
        };
        if card.definition.triggered_abilities.iter().any(|t| t.effect.any_nested(&runaway)) {
            return cap;
        }
        let each: i64 = card
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| {
                t.event.kind == crate::card::EventKind::EntersBattlefield
                    && t.event.scope == crate::card::EventScope::SelfSource
            })
            .map(|t| self.effect_token_estimate(&t.effect, &ctx))
            .sum();
        // Its own "at the beginning of the end step" mint fires this turn:
        // Thalisse cast after a Rabble Rousing swing echoed ~400 tokens made
        // that turn, doubled (7 seats 32111 game 1061).
        let end_step: i64 = card
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| t.event.kind == crate::card::EventKind::StepBegins(crate::game::types::TurnStep::End))
            .map(|t| self.effect_token_estimate(&t.effect, &ctx))
            .fold(0i64, i64::saturating_add);
        let etb = if each == 0 { 0 } else { each.saturating_mul(self.entering_etb_fires(caster, card)) };
        etb.saturating_add(end_step)
    }

    /// Tokens the spell `id` would mint if `caster` cast it now: its own
    /// effect's, plus — once the board is already large — the token triggers on
    /// the stack and one resolution of each "whenever you cast a spell" token
    /// trigger `caster` controls (Leitmotif Composer). The bot skips a cast that
    /// would carry the battlefield past the simulator's bound.
    pub(crate) fn spell_token_estimate(&self, id: CardId, caster: usize) -> i64 {
        self.spell_token_estimate_cast(id, caster, &[], 0)
    }

    /// [`Self::spell_token_estimate`] for a cast with its `targets` and `x`
    /// chosen: a per-target or X-scaled token spell is priced as cast.
    pub(crate) fn spell_token_estimate_cast(&self, id: CardId, caster: usize, targets: &[Target], x: u32) -> i64 {
        let _memo = crate::game::token_scale_memo::Scope::open(self);
        let mut ctx = EffectContext::for_spell(caster, None, 0, x);
        ctx.targets = targets.to_vec();
        let own = match self.find_card_anywhere(id) {
            Some(card)
                // "For each token you control, create a token that's a copy"
                // (Second Harvest) is a `ForEach`: with Exalted Sunborn tokens
                // out it minted 766 more and board-capped a pod (seed
                // 99300254) while the gate priced it at 0.
                if matches!(
                    card.definition.effect,
                    crate::effect::Effect::CreateToken { .. }
                        | crate::effect::Effect::CreateTokenCopyOf { .. }
                        | crate::effect::Effect::Populate { .. }
                        | crate::effect::Effect::Move { .. }
                        | crate::effect::Effect::ReturnAllMatchingFromGraveyardToBattlefield { .. }
                        | crate::effect::Effect::ExileAndReturnToOwner { .. }
                        | crate::effect::Effect::ExileAndReturnUnderYourControl { .. }
                        | crate::effect::Effect::ExileReturnToOwnerNextEndStep { .. }
                        | crate::effect::Effect::ExileReturnAtOwnersNextEndStep { .. }
                        | crate::effect::Effect::ExileReturnNextEndStep { .. }
                        | crate::effect::Effect::ExileReturnAtYourNextUpkeep { .. }
                        | crate::effect::Effect::ForEach { .. }
                        | crate::effect::Effect::Investigate { .. }
                        | crate::effect::Effect::Seq(_)
                        | crate::effect::Effect::TargetsExactlyX { .. }
                        | crate::effect::Effect::ApplyToTargets { .. }
                        | crate::effect::Effect::CopySpell { .. }
                        | crate::effect::Effect::CopySpellMayChooseTargets { .. }
                        | crate::effect::Effect::CopySpellWithRiders { .. }
                        | crate::effect::Effect::ChooseModesCast { .. }
                        | crate::effect::Effect::ChooseMode(_)
                        // A kicker / condition split (Rite of Replication's
                        // five copies of Ojer Taq read 0: 5 seats 32167 game
                        // 1299); the arm prices the larger branch.
                        | crate::effect::Effect::If { .. }
                ) =>
            {
                ctx.source = Some(id);
                let each = self.effect_token_estimate(&card.definition.effect, &ctx);
                // CR 702.40a / 702.69a — the spell's own storm / gravestorm copies mint too.
                let copies = self.cast_copy_estimate(caster, card).saturating_add(self.storm_copy_estimate(card, caster) as i64);
                if each == 0 { 0 } else { each.saturating_mul(1 + copies) }
            }
            _ => 0,
        };
        // CR 707.10f — a copy of a permanent spell becomes a token that enters
        // and mints too: The Sixth Doctor's copy of Vrestin for X 10 under six
        // Elspeth, Storm Slayers was priced once, 640 of 1,280 (5 seats 32160
        // game 899).
        let own = own.saturating_add(self.find_card_anywhere(id).map_or(0, |c| match self.entering_mint_estimate(c, caster, x) {
            0 => 0,
            each => each.saturating_mul(1 + self.cast_copy_estimate(caster, c)),
        }));
        let own = own.saturating_add(self.cast_counter_mint_estimate(caster));
        if self.find_card_anywhere(id).is_some_and(|c| self.cast_copies_compound(caster, c)) {
            return crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        }
        // A deep stack lands first even over a small board: ten Thousand-Year
        // Storm copies of Rise from the Tides waited over 30 permanents while
        // the next free cast was priced alone (7 seats 32064 game 1977).
        if self.battlefield.len() < crate::recommend::MAX_BATTLEFIELD / 4 && self.stack.len() < 4 {
            return own;
        }
        // Token triggers already waiting on the stack land first: five Surge
        // to Victory copies cast back to back each saw the board before the
        // previous copy's Composer triggers resolved.
        let mut fan_out: i64 = self.pending_stack_tokens();
        // Each land the spell puts onto the battlefield fires the board's
        // landfall token triggers: Worldsoul's Rage for X 4 under 540 Scute
        // Swarms and a Greenwarden stacked 4,320 triggers (seed 2811250).
        if let Some(card) = self.find_card_anywhere(id) {
            let lands = self.effect_land_entry_estimate(&card.definition.effect, &ctx);
            if lands > 0 {
                fan_out += lands * self.landfall_token_estimate(caster);
            }
        }
        for c in self.battlefield.iter().filter(|c| c.controller == caster) {
            for t in &c.definition.triggered_abilities {
                if t.event.kind == crate::card::EventKind::SpellCast
                    && t.event.scope == crate::card::EventScope::YourControl
                {
                    ctx.source = Some(c.id);
                    fan_out += self.effect_token_estimate(&t.effect, &ctx);
                }
            }
        }
        own + fan_out
    }

    /// Tokens `seat`'s landfall triggers would mint off one more land: each
    /// Scute Swarm past six lands copies itself, so a board of them doubles
    /// on every land drop (two 1,000-game pods ended at the board cap on a
    /// Tricky Terrain turn of extra land drops). Small boards read 0.
    pub(crate) fn landfall_token_estimate(&self, seat: usize) -> i64 {
        let _memo = crate::game::token_scale_memo::Scope::open(self);
        if self.battlefield.len() < crate::recommend::MAX_BATTLEFIELD / 4 {
            return 0;
        }
        self.landfall_token_estimate_any_board(seat)
    }

    /// [`Self::landfall_token_estimate`] without the small-board early out:
    /// a deep stack of landfall triggers grows a small board past the gate
    /// before any of them resolves (Kodama of the East Tree under Meloku,
    /// 8 seats 32161 game 2983).
    pub(crate) fn landfall_token_estimate_any_board(&self, seat: usize) -> i64 {
        let _memo = crate::game::token_scale_memo::Scope::open(self);
        let mut ctx = EffectContext::for_spell(seat, None, 0, 0);
        let mut n = 0;
        for c in self.battlefield.iter().filter(|c| c.controller == seat) {
            for t in &c.definition.triggered_abilities {
                if t.event.kind == crate::card::EventKind::LandPlayed
                    && t.event.scope == crate::card::EventScope::YourControl
                {
                    ctx.source = Some(c.id);
                    n += self.effect_token_estimate(&t.effect, &ctx);
                }
            }
        }
        // Ancient Greenwarden fires each of them once more (a 540-Swarm board
        // under one stacked 4,320 triggers off four lands, seed 2811250).
        n * (1 + self.land_entry_trigger_extra_fires(seat) as i64)
    }

    /// Lands `e` would put onto the battlefield — an upper bound over the
    /// counted shapes, read only by the board gates' landfall fan-out.
    pub(crate) fn effect_land_entry_estimate(&self, e: &crate::effect::Effect, ctx: &EffectContext) -> i64 {
        use crate::effect::{Effect, ZoneDest};
        let n = |v: &crate::effect::Value| i64::from(self.evaluate_value(v, ctx).max(0));
        match e {
            Effect::DeployLandsFromHandAndGraveyard { count }
            | Effect::PutLandsFromHandOntoBattlefieldTapped { count }
            | Effect::DigForLandToBattlefield { count }
            | Effect::LookTopTakeOneDeployLandsRestGraveyard { count }
            | Effect::RevealUntilLandsToBattlefield { count, .. }
            | Effect::SearchUpToN { to: ZoneDest::Battlefield { .. }, count, .. } => n(count),
            Effect::SearchEachBasicLandType { .. } => 5,
            // "Return all land cards from your graveyard to the battlefield"
            // (Splendid Reclamation): 13 lands under 399 Scute Swarms and
            // Ancient Greenwarden stacked 4,050 copies (7 seats, audit seed
            // 3219772).
            Effect::Move { what: what @ crate::effect::Selector::CardsInZone { .. }, to: ZoneDest::Battlefield { .. } } => self
                .resolve_selector(what, ctx)
                .iter()
                .filter_map(|e| match e {
                    EntityRef::Card(id) => self.find_card_anywhere(*id),
                    _ => None,
                })
                .filter(|c| c.definition.is_land())
                .count() as i64,
            Effect::Search { to: ZoneDest::Battlefield { .. }, .. } => 1,
            // Land tokens are lands entering too (CR 111.1): Awaken the Woods
            // for X 14 under 830 Scute Swarms stacked 4,096 copies (6 seats
            // 32194 game 1176).
            Effect::CreateToken { count, definition, .. } if definition.card_types.contains(&CardType::Land) => {
                let creature = definition.card_types.contains(&CardType::Creature);
                i64::from(self.scaled_token_count(ctx.controller, n(count).min(i64::from(u32::MAX)) as u32, creature))
            }
            // A token copy of a land is a land entering (CR 707.2 / 111.1):
            // Second Harvest copied twelve Forest Dryads under Parallel Lives
            // beside 448 Scute Swarms, 4,096 copies (6 seats 32250 game 713).
            Effect::CreateTokenCopyOf { count, source, .. } => {
                let lands: Vec<bool> = self
                    .resolve_selector(source, ctx)
                    .iter()
                    .filter_map(|e| match e {
                        EntityRef::Permanent(id) => self.battlefield_find(*id),
                        _ => None,
                    })
                    .filter(|c| self.is_land_now(c))
                    .map(|c| self.computed_is_creature(c))
                    .collect();
                let each = n(count).min(i64::from(u32::MAX)) as u32;
                lands.into_iter().map(|creature| i64::from(self.scaled_token_count(ctx.controller, each, creature))).sum()
            }
            // "For each …" binds each entity as the body's trigger source.
            Effect::ForEach { selector, body } => {
                let mut sub = ctx.clone();
                self.resolve_selector(selector, ctx)
                    .into_iter()
                    .map(|ent| {
                        sub.trigger_source = Some(ent);
                        self.effect_land_entry_estimate(body, &sub)
                    })
                    .sum()
            }
            Effect::Seq(es) => es.iter().map(|e| self.effect_land_entry_estimate(e, ctx)).sum(),
            Effect::MayDo { body, .. } | Effect::OneSearch { body, .. } => self.effect_land_entry_estimate(body, ctx),
            Effect::If { then, else_, .. } => {
                self.effect_land_entry_estimate(then, ctx).max(self.effect_land_entry_estimate(else_, ctx))
            }
            _ => 0,
        }
    }

    /// "Sacrifice any number of [filter]. When you do, up to that many target
    /// …" (Campsite Cuisine, Swashbuckler Extraordinaire): the payoff's legal
    /// targets now, past which a sacrifice buys nothing from it (CR 601.2c).
    /// `None` when `source`'s abilities hold no such X-capped payoff.
    pub(crate) fn sacrifice_payoff_slots(&self, seat: usize, source: Option<CardId>, filter: &SelectionRequirement) -> Option<u32> {
        use crate::effect::Effect;
        let src = source.and_then(|s| self.battlefield_find(s))?;
        let def = &src.definition;
        let found = std::cell::RefCell::new(None);
        // The targets must be the reflexive trigger's whole body: Nyssa of
        // Traken's also draws that many, so every sacrifice still pays.
        let payoff = |e: &Effect| {
            if let Effect::ReflexiveTrigger { body } = e
                && let Effect::CapTargetsAtX { body } = &**body
                && let Effect::ApplyToTargets { filter, .. } = &**body
            {
                *found.borrow_mut() = Some(filter.clone());
                return true;
            }
            false
        };
        let sacs = |e: &Effect| matches!(e, Effect::SacrificeAnyNumber { filter: f, .. } if f == filter);
        let effects = def.triggered_abilities.iter().map(|t| &t.effect).chain(def.activated_abilities.iter().map(|a| &a.effect));
        for e in effects {
            if e.any_nested(&sacs) && e.any_nested(&payoff) {
                let tf = found.borrow_mut().take()?;
                let n = self.battlefield.iter().filter(|c| self.evaluate_requirement_static_on(&tf, c, seat, source)).count();
                return Some(n as u32);
            }
        }
        None
    }

    /// Tokens `seat`'s "whenever you sacrifice a [Food]" triggers would mint
    /// for one sacrifice of `victim` (Nuka-Cola Vending Machine's Treasure
    /// under Doubling Season and Peregrin Took), and its "whenever a creature
    /// you control dies" ones when `victim` is a creature (CR 700.4; Nick
    /// Valentine's investigate), and its "whenever a permanent you control
    /// leaves" ones (The Ooze). Read by the free-sacrifice hint's board gate.
    pub(crate) fn sacrifice_token_estimate(&self, seat: usize, victim: CardId) -> i64 {
        use crate::card::{EventKind, EventScope};
        let dies = self.battlefield_find(victim).is_some_and(|c| self.computed_is_creature(c));
        let weight = self.battlefield_find(victim).map_or(0, Self::token_multiplier_weight);
        let mut n = 0i64;
        for src in self.battlefield.iter().filter(|s| s.controller == seat) {
            for t in &src.definition.triggered_abilities {
                let died = dies && t.event.kind == EventKind::CreatureDied;
                // A death or sacrifice leaves the battlefield: The Ooze makes a
                // Mutagen per counter on the leaver (980 off one Ozolith-fed
                // creature under Doubling Season, 8 seats 32136 game 1533).
                let kind = t.event.kind == EventKind::PermanentSacrificed
                    || died
                    || t.event.kind == EventKind::PermanentLeavesBattlefield;
                let scoped = match t.event.scope {
                    EventScope::YourControl | EventScope::AnyPlayer => true,
                    EventScope::AnotherOfYours => src.id != victim,
                    _ => false,
                };
                if !kind || !scoped {
                    continue;
                }
                let mut tctx = EffectContext::for_trigger(src.id, seat, None, 0);
                tctx.trigger_source = Some(EntityRef::Permanent(victim));
                if t.event.filter.as_ref().is_some_and(|f| !self.evaluate_predicate(f, &tctx)) {
                    continue;
                }
                let e = self.effect_token_estimate(&t.effect, &tctx);
                // CR 603.2d — Drivnod fires a death trigger again. A copy of a
                // token multiplier compounds over the fires: Ratadrabik on a
                // dying Ojer Taq under three Drivnods made 2, then 18, then
                // 987 Ojer Taqs (7 seats 32096 game 914).
                let fires = if died { 1 + self.death_trigger_extra_fires(seat, src.id) } else { 1 };
                let copies = |x: &crate::effect::Effect| {
                    matches!(x, crate::effect::Effect::CreateTokenCopyOf { source: crate::effect::Selector::TriggerSource, .. })
                };
                if e > 0 && weight > 0 && t.effect.any_nested(&copies) {
                    let mut doublings = self.token_doubling_equivalents(seat);
                    let mut made = self.scaled_token_count(seat, 1, true);
                    for _ in 0..fires {
                        doublings = doublings.saturating_add(made.saturating_mul(weight));
                        if doublings >= crate::recommend::TOKEN_DOUBLER_CEILING {
                            return crate::recommend::MAX_BATTLEFIELD as i64 + 1;
                        }
                        made = 1u32.checked_shl(doublings).unwrap_or(u32::MAX);
                    }
                }
                n = n.saturating_add(e.saturating_mul(fires as i64));
            }
        }
        // Its own "when this dies" mint: Goldvein Hydra's Treasure per counter
        // (246 counters under Doubling Season + Primal Vigor: 986 Treasures,
        // 6 seats 32074 game 1686).
        // A "when this leaves" mint too: Nadier, Agent of the Duskenel's Elf
        // Warrior per power (CR 603.10a).
        if let Some(v) = self.battlefield_find(victim) {
            let mut vctx = EffectContext::for_trigger(victim, v.controller, None, 0);
            vctx.source = Some(victim);
            for t in v.definition.triggered_abilities.iter().filter(|t| {
                t.event.scope == EventScope::SelfSource
                    && ((dies && t.event.kind == EventKind::CreatureDied)
                        || t.event.kind == EventKind::PermanentLeavesBattlefield)
            }) {
                n += self.effect_token_estimate(&t.effect, &vctx);
            }
        }
        n
    }

    /// `effect` destroys, exiles or bounces its target and the permanent `t`'s
    /// leave mints would carry the board past [`crate::recommend::BOARD_GATE`]:
    /// a copied Noxious Gearhulk killed an Ouroboroid with ~470 counters into
    /// its controller's The Ooze (8 seats 32150 game 457).
    pub(crate) fn removal_mint_runs_away(&self, effect: &crate::effect::Effect, t: &crate::game::Target) -> bool {
        use crate::effect::{Effect, ZoneDest};
        let crate::game::Target::Permanent(id) = *t else { return false };
        let Some(victim) = self.battlefield_find(id) else { return false };
        let removes = effect.any_nested(&|e| {
            matches!(
                e,
                Effect::Destroy { .. }
                    | Effect::DestroyNoRegen { .. }
                    | Effect::Exile { .. }
                    | Effect::Move { to: ZoneDest::Exile | ZoneDest::Hand(_) | ZoneDest::Graveyard, .. }
            )
        });
        if !removes {
            return false;
        }
        let d = self.sacrifice_token_estimate(victim.controller, id);
        d > 0 && self.battlefield.len() as i64 + d > crate::recommend::BOARD_GATE as i64
    }

    /// `effect` puts +1/+1 counters on the permanent `t` whose own leave mint
    /// counts its power or counters, and that mint would then carry the board
    /// past [`crate::recommend::BOARD_GATE`]: Death's Presence and Reyhan fed
    /// Nadier, Agent of the Duskenel to ~480 power, 960 Elf Warriors when it
    /// left (6 seats 32183 game 587). CR 122.6 — Doubling Season scales the put.
    pub(crate) fn counter_mint_runs_away(&self, effect: &crate::effect::Effect, ctx: &EffectContext, t: &crate::game::Target) -> bool {
        use crate::card::{CounterType, EventKind, EventScope};
        use crate::effect::{Effect, Selector, Value};
        let crate::game::Target::Permanent(id) = *t else { return false };
        let Some(c) = self.battlefield_find(id) else { return false };
        let Some(amount) = effect.find_nested(&|e| match e {
            Effect::AddCounter { kind: CounterType::PlusOnePlusOne, amount, .. } => Some(amount),
            _ => None,
        }) else {
            return false;
        };
        let mut vctx = EffectContext::for_trigger(id, c.controller, None, 0);
        vctx.source = Some(id);
        // The mint's count before the put and whether its tokens are creatures.
        let own = c
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| {
                t.event.scope == EventScope::SelfSource
                    && matches!(t.event.kind, EventKind::PermanentLeavesBattlefield | EventKind::CreatureDied)
            })
            .find_map(|t| {
                t.effect.find_nested(&|e| match e {
                    Effect::CreateToken { count: v @ (Value::PowerOf(s) | Value::CountersOn { what: s, kind: CounterType::PlusOnePlusOne }), definition, .. }
                        if matches!(**s, Selector::This) =>
                    {
                        Some((self.evaluate_value(v, &vctx).max(0) as u32, definition.card_types.contains(&crate::card::CardType::Creature)))
                    }
                    _ => None,
                })
            });
        // The controller's "whenever a creature you control leaves, a token per
        // +1/+1 counter on it" (The Ooze): Mutagens sacrificed into Mutagen
        // Man under Doubling Season + Primal Vigor, then an opponent's exile,
        // 984 Mutagens (4 seats 32244 game 2603).
        let per_counter = |e: &Effect| {
            matches!(e, Effect::CreateToken { count: Value::CountersOn { what, kind: CounterType::PlusOnePlusOne }, .. }
                if matches!(**what, Selector::TriggerSource))
        };
        let watchers = self
            .battlefield
            .iter()
            .filter(|w| w.controller == c.controller)
            .flat_map(|w| w.definition.triggered_abilities.iter())
            .filter(|t| {
                matches!(t.event.kind, EventKind::PermanentLeavesBattlefield | EventKind::CreatureDied)
                    && matches!(t.event.scope, EventScope::YourControl | EventScope::AnotherOfYours)
                    && t.effect.any_nested(&per_counter)
            })
            .count() as u32;
        if own.is_none() && watchers == 0 {
            return false;
        }
        let (base, creature) = own.unwrap_or((0, false));
        let k = self.evaluate_value(amount, ctx).max(1) as u32;
        let placed = self.scaled_counter_count_on(id, CounterType::PlusOnePlusOne, k);
        let made = if own.is_some() { self.scaled_token_count(c.controller, base.saturating_add(placed), creature) } else { 0 };
        let held = c.counter_count(CounterType::PlusOnePlusOne).saturating_add(placed);
        let made = made.saturating_add(watchers.saturating_mul(self.scaled_token_count(c.controller, held, false)));
        self.battlefield.len() as i64 + i64::from(made) > crate::recommend::BOARD_GATE as i64
    }

    /// Of `candidates` (one seat's permanents, all but one about to die), the
    /// one to keep when the others' death mints would carry the board past
    /// [`crate::recommend::BOARD_GATE`]: the biggest minter. `None` while they fit.
    pub(crate) fn board_bound_keep(&self, seat: usize, candidates: &[CardId]) -> Option<CardId> {
        let mints: Vec<(i64, CardId)> = candidates.iter().map(|&id| (self.sacrifice_token_estimate(seat, id), id)).collect();
        let total = mints.iter().fold(0i64, |a, (m, _)| a.saturating_add(*m));
        let room = crate::recommend::BOARD_GATE as i64 - self.battlefield.len() as i64 - self.pending_stack_tokens();
        if total <= room {
            return None;
        }
        mints.iter().max_by_key(|(m, id)| (*m, std::cmp::Reverse(*id))).map(|(_, id)| *id)
    }

    /// CR 603.2 / 603.6a — tokens the board's "whenever another [Dragon] you
    /// control enters" mints add per `definition` token entering under `p`,
    /// each under its fires (Panharmonicon). One level deep, read only on a
    /// crowded board: 190 Utvara Hellkite attack triggers made a Dragon and
    /// five Ganax Treasures each, priced as one (fuzzed 5 seats 32363 game 192).
    fn token_entry_fanout(&self, p: usize, definition: &crate::card::TokenDefinition) -> i64 {
        use crate::card::{EventKind, EventScope};
        thread_local!(static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if self.battlefield.len() < crate::recommend::BOARD_GATE / 16 || INSIDE.with(|f| f.get()) {
            return 0;
        }
        let listens = |c: &CardInstance| {
            c.definition.triggered_abilities.iter().any(|t| {
                t.event.kind == EventKind::EntersBattlefield
                    && matches!(t.event.scope, EventScope::YourControl | EventScope::AnotherOfYours | EventScope::AnyPlayer)
            })
        };
        if !self.battlefield.iter().any(listens) {
            return 0;
        }
        INSIDE.with(|f| f.set(true));
        let probe = CardInstance::new_token(CardId(u32::MAX), crabomination_base::tokens::token_card_arc(definition), p);
        let mut n = 0i64;
        for src in self.battlefield.iter().filter(|c| listens(c)) {
            for t in &src.definition.triggered_abilities {
                let hears = t.event.kind == EventKind::EntersBattlefield
                    && match t.event.scope {
                        EventScope::YourControl | EventScope::AnotherOfYours => src.controller == p,
                        EventScope::AnyPlayer => true,
                        _ => false,
                    }
                    && match t.event.filter.as_ref() {
                        Some(Predicate::EntityMatches { what: crate::effect::Selector::TriggerSource, filter }) => {
                            self.evaluate_requirement_on_card(filter, &probe, src.controller)
                        }
                        _ => true,
                    };
                if !hears {
                    continue;
                }
                let ctx = EffectContext::for_trigger(src.id, src.controller, None, 0);
                let e = self.effect_token_estimate(&t.effect, &ctx);
                if e > 0 {
                    n = n.saturating_add(e.saturating_mul(self.entering_etb_fires(src.controller, &probe).max(1)));
                }
            }
        }
        INSIDE.with(|f| f.set(false));
        n
    }

    /// CR 603.2 — tokens `p`'s end-step "X tokens, where X is the number of
    /// tokens you created this turn" mints add for `made` more this turn,
    /// each under `p`'s doublers. Read only on a crowded board: Deploy to the
    /// Front's 264 Soldiers under Thalisse, Reverent Medium echoed past the
    /// board bound (8 seats 32774 game 1625).
    fn end_step_token_echo(&self, p: usize, made: i64) -> i64 {
        use crate::card::{EventKind, Value};
        use crate::effect::{Effect, PlayerRef};
        if made <= 0 || self.battlefield.len() < crate::recommend::BOARD_GATE / 16 {
            return 0;
        }
        let echoes = |e: &Effect| matches!(e, Effect::CreateToken { count: Value::TokensCreatedThisTurn(PlayerRef::You), .. });
        self.battlefield
            .iter()
            .filter(|c| c.controller == p)
            .flat_map(|c| c.definition.triggered_abilities.iter())
            .filter(|t| matches!(t.event.kind, EventKind::StepBegins(crate::game::TurnStep::End)) && t.effect.any_nested(&echoes))
            .map(|_| i64::from(self.scaled_token_count(p, u32::try_from(made).unwrap_or(u32::MAX), true)))
            .fold(0i64, i64::saturating_add)
    }

    /// Triggers and other permanents' tokens one hit of `attacker` on a player
    /// fires from the board's "deals combat damage to a player" abilities,
    /// each once more per Felix Five-Boots static (`felix`) its controller
    /// has. The attack gate's stack half: 15 Felix copies under Impostor
    /// Syndrome and 13 Edrics stacked 8,528 triggers in one combat (8 seats
    /// 32165 game 49). Filters other than the dealer's own are not read.
    pub(crate) fn combat_hit_load(&self, attacker: CardId, felix: usize) -> (i64, i64) {
        use crate::card::{EventKind, EventScope};
        let Some(c) = self.battlefield_find(attacker) else { return (0, 0) };
        let ctrl = c.controller;
        let (mut triggers, mut tokens) = (0i64, 0i64);
        for src in self.battlefield.iter() {
            for t in &src.definition.triggered_abilities {
                if t.event.kind != EventKind::DealsCombatDamageToPlayer {
                    continue;
                }
                let hears = match t.event.scope {
                    EventScope::SelfSource => src.id == attacker,
                    EventScope::YourControl => src.controller == ctrl,
                    EventScope::AnotherOfYours => src.controller == ctrl && src.id != attacker,
                    EventScope::AnyPlayer => true,
                    _ => false,
                };
                if !hears {
                    continue;
                }
                let mut tctx = EffectContext::for_trigger(src.id, src.controller, None, 0);
                tctx.trigger_source = Some(EntityRef::Permanent(attacker));
                if let Some(f @ Predicate::EntityMatches { what: crate::effect::Selector::TriggerSource, .. }) = t.event.filter.as_ref()
                    && !self.evaluate_predicate(f, &tctx)
                {
                    continue;
                }
                let fires = 1 + if src.controller == ctrl { felix as i64 } else { 0 };
                triggers += fires;
                // The attacker's own mint is `attack_token_estimate`'s.
                if src.id != attacker {
                    tokens = tokens.saturating_add(self.effect_token_estimate(&t.effect, &tctx).saturating_mul(fires));
                }
            }
        }
        (triggers, tokens)
    }

    /// Tokens `attacker`'s own "whenever this attacks" or "deals combat
    /// damage to a player" triggers would mint now, how many more a later
    /// fire mints per token an earlier fire made ([`Self::attack_mint_growth`]),
    /// and how many times they fire (Harmonic Prodigy doubles a Wizard's).
    pub(crate) fn attack_token_estimate(&self, attacker: CardId) -> (i64, i64, usize) {
        let Some(c) = self.battlefield_find(attacker) else { return (0, 0, 1) };
        let mut ctx = EffectContext::for_spell(c.controller, None, 0, 0);
        ctx.source = Some(attacker);
        let (mut n, mut growth) = (0, 0);
        // Its own combat-damage-to-a-player mint counts as if unblocked (the
        // safe side): Cadira under Doubling Season tripled the tokens each
        // swing into a Worship seat, 772 Rabbits (6 seats 32077 game 303).
        // CR 702.116a — a granted attack trigger mints too: Legion Loyalty's
        // myriad on 963 Soldiers under Anointed Procession (6 seats 32104 game
        // 2741). Grants are read only on a board big enough to matter.
        let crowded = self.battlefield.len() >= crate::recommend::BOARD_GATE / 16;
        let mut granted: Vec<crate::card::TriggeredAbility> = if crowded {
            self.granted_triggers(attacker).cloned().chain(self.statics_granted_triggers_for(c)).collect()
        } else {
            Vec::new()
        };
        // CR 702.6e — an attachment's `equipped_bonus` triggers (not in either
        // list above) on any board: The Reaver Cleaver's "that many Treasures"
        // on a 108-power double striker dealing 216 a step went 47 -> 263 ->
        // the cap in one combat (7 seats 32364 game 1358).
        granted.extend(
            self.battlefield
                .iter()
                .filter(|e| e.attached_to == Some(attacker))
                .filter_map(|e| self.live_bonus(e))
                .flat_map(|b| b.triggered_abilities.iter().cloned()),
        );
        // CR 510.2 / 603.2 — a combat-damage mint's "that many" is the damage,
        // read as the attacker's power unblocked, once per damage step (double
        // strike); a player trigger and a planeswalker one don't both count.
        let (mut to_player, mut to_walker) = (0i64, 0i64);
        let mut dctx: Option<EffectContext> = None;
        for t in c.definition.triggered_abilities.iter().chain(granted.iter()) {
            use crate::card::EventKind as K;
            if t.event.scope != crate::card::EventScope::SelfSource
                || !matches!(t.event.kind, K::Attacks | K::DealsCombatDamageToPlayer | K::DealsCombatDamageToPlaneswalker)
            {
                continue;
            }
            if t.event.kind == K::Attacks {
                n += self.effect_token_estimate(&t.effect, &ctx);
                // Read with no tokens yet too: Cadira's count starts at 0.
                growth = growth.max(self.attack_mint_growth(&t.effect, &ctx));
                continue;
            }
            let dctx = dctx.get_or_insert_with(|| {
                let mut d = ctx.clone();
                d.event_amount = self.combat_hit_amount(c, self.effective_power(c).max(0) as u32);
                d
            });
            let strikes = if self.computed_permanent(attacker).is_some_and(|cp| cp.keywords().has_kw(&crate::card::Keyword::DoubleStrike)) {
                2
            } else {
                1
            };
            let first = self.effect_token_estimate(&t.effect, dctx);
            let m = if strikes == 2 && first > 0 {
                first.saturating_add(self.second_strike_mint(c, &t.effect, dctx, first))
            } else {
                first
            };
            if t.event.kind == K::DealsCombatDamageToPlayer {
                to_player = to_player.saturating_add(m);
                growth = growth.max(self.attack_mint_growth(&t.effect, dctx));
            } else {
                to_walker = to_walker.saturating_add(m);
            }
        }
        n = n.saturating_add(to_player.max(to_walker));
        // CR 603.3b — a "double the +1/+1 counters on it" attack trigger
        // (Byrke, Long Ear of the Law) may resolve before a power-counted
        // mint: Jacked Rabbit under Doubling Season and Branching Evolution
        // made 980 Rabbits in one swing (6 seats 32191 game 2728).
        if n > 0 {
            let boost = self.attack_counter_boost(c);
            if boost > 0 {
                let p = i64::from(self.effective_power(c).max(1));
                n = n.saturating_mul(p.saturating_add(boost)) / p;
            }
        }
        // Isshin doubles every attack-caused trigger (CR 603.2d) besides the
        // ally/type doublers.
        let fires = if n > 0 {
            1 + crate::game::actions::ally_trigger_extra_fires(self, c.controller, attacker)
                + self.attack_trigger_extra_fires(c.controller)
        } else {
            1
        };
        // Another permanent's "whenever a [Warrior] attacks" (Najeela, the
        // Blade-Blossom) mints for this attacker too, once per fire of its own
        // source — Isshin doubled a Najeela pod's Warriors past the board
        // bound in one combat (8-seat sweep seed 990448). Added to every fire
        // of the attacker's own triggers: an over-count only trims more. Read
        // only on a board already big enough for one combat to near the bound.
        let controller = c.controller;
        let mut other = 0i64;
        // The attacker's own "whenever a Dragon you control attacks" hears it
        // too (Utvara Hellkite); only an "another" scope skips it.
        for src in self.battlefield.iter().filter(|_| crowded) {
            for t in &src.definition.triggered_abilities {
                let scoped = match t.event.scope {
                    crate::card::EventScope::AnyPlayer => true,
                    crate::card::EventScope::YourControl => src.controller == controller,
                    crate::card::EventScope::AnotherOfYours => src.controller == controller && src.id != attacker,
                    _ => false,
                };
                if t.event.kind != crate::card::EventKind::Attacks || !scoped {
                    continue;
                }
                let mut tctx = EffectContext::for_trigger(src.id, src.controller, None, 0);
                tctx.trigger_source = Some(EntityRef::Permanent(attacker));
                if t.event.filter.as_ref().is_some_and(|f| !self.evaluate_predicate(f, &tctx)) {
                    continue;
                }
                let e = self.effect_token_estimate(&t.effect, &tctx);
                if e > 0 {
                    let fires = 1
                        + crate::game::actions::ally_trigger_extra_fires(self, src.controller, src.id)
                        + self.attack_trigger_extra_fires(src.controller);
                    other += e * fires as i64;
                }
            }
        }
        (n + other, growth, fires)
    }

    /// Combat damage `c` deals a player at `power` after the doubling
    /// replacements (CR 614.1a): its attachments' (The Sound of Drums) and the
    /// board's (Furnace of Rath). A 108-power hit dealt 216.
    fn combat_hit_amount(&self, c: &CardInstance, power: u32) -> u32 {
        let attached = self.attached_combat_damage_doubling(Some(c.id), None, power);
        attached.saturating_mul(1u32 << self.damage_doublers().min(8))
    }

    /// A double striker's second-step "that many" mint, read at its power
    /// grown by the first step's `first` tokens (CR 510.4): Adaptive Omnitool's
    /// +1/+1 per artifact turned 216 first-strike Treasures into 1,512 more (7
    /// seats 32364 game 1358). The growth per token is probed on a clone.
    fn second_strike_mint(&self, c: &CardInstance, e: &crate::effect::Effect, dctx: &EffectContext, first: i64) -> i64 {
        fn minted(e: &crate::effect::Effect) -> Option<&std::sync::Arc<crate::card::TokenDefinition>> {
            match e {
                crate::effect::Effect::CreateToken { definition, .. } => Some(definition),
                crate::effect::Effect::Seq(es) => es.iter().find_map(minted),
                _ => None,
            }
        }
        let Some(def) = minted(e) else { return first };
        let mut probe = self.clone();
        let mut ev = Vec::new();
        probe.mint_token_onto_battlefield(crabomination_base::tokens::token_card_arc(def), c.controller, false, &mut ev);
        let p0 = i64::from(self.effective_power(c).max(0));
        let p1 = probe.battlefield_find(c.id).map_or(p0, |pc| i64::from(probe.effective_power(pc).max(0)));
        let grown = p0.saturating_add((p1 - p0).max(0).saturating_mul(first));
        let mut d = dctx.clone();
        d.event_amount = self.combat_hit_amount(c, u32::try_from(grown).unwrap_or(u32::MAX));
        self.effect_token_estimate(e, &d)
    }

    /// The +1/+1 counters `c`'s controller's "whenever a creature you control
    /// attacks, double the counters on it" triggers (and Sovereign Okinec
    /// Ahau's "power over base" one) add to `c` as it attacks, each fire
    /// doubling the last under the counter doublers.
    fn attack_counter_boost(&self, c: &CardInstance) -> i64 {
        use crate::card::CounterType::PlusOnePlusOne;
        let start = c.counter_count(PlusOnePlusOne);
        if start == 0 {
            return 0;
        }
        let mut fires = 0u32;
        for src in self.battlefield.iter().filter(|s| s.controller == c.controller) {
            for t in &src.definition.triggered_abilities {
                let scoped = match t.event.scope {
                    crate::card::EventScope::YourControl => true,
                    crate::card::EventScope::AnotherOfYours => src.id != c.id,
                    crate::card::EventScope::SelfSource => src.id == c.id,
                    _ => false,
                };
                // Sovereign Okinec Ahau's "counters equal to the difference" on
                // each creature with power over base is another doubling of
                // the counters (its own attack, so any scope may carry it):
                // after Byrke it took Jacked Rabbit to ~445 power under
                // Doubling Season, 890 Rabbits (8 seats 32301 game 2504).
                let over_base = matches!(&t.effect, crate::effect::Effect::AddCountersForPowerOverBase { .. });
                if t.event.kind != crate::card::EventKind::Attacks
                    || !(scoped || over_base)
                    || !(over_base
                        || matches!(&t.effect, crate::effect::Effect::DoubleCountersOnEach {
                            what: crate::effect::Selector::TriggerSource | crate::effect::Selector::This,
                            kind: PlusOnePlusOne,
                        }))
                {
                    continue;
                }
                fires += 1
                    + crate::game::actions::ally_trigger_extra_fires(self, src.controller, src.id) as u32
                    + self.attack_trigger_extra_fires(src.controller) as u32;
            }
        }
        let mut n = start;
        for _ in 0..fires.min(8) {
            n = n.saturating_add(self.scaled_counter_count_on(c.id, PlusOnePlusOne, n));
        }
        i64::from(n - start)
    }

    /// Tokens a later fire of attack trigger `e` mints per token an earlier
    /// fire made: a `ForEach` fan-out copies every token that entered this
    /// turn (Redoubled Stormsinger, 1); "create X, X = the [Soldiers] you
    /// control" counts its own tokens, each one mint under the doublers —
    /// Myrel under Mondrak, Ojer Taq and Roaming Throne made 1,014 permanents
    /// in one attack (2 seats 32010 game 416).
    fn attack_mint_growth(&self, e: &crate::effect::Effect, ctx: &EffectContext) -> i64 {
        use crate::effect::{Effect, PlayerRef};
        match e {
            Effect::ForEach { .. } => 1,
            Effect::Seq(es) => es.iter().map(|e| self.attack_mint_growth(e, ctx)).max().unwrap_or(0),
            Effect::CreateToken { count: Value::PermanentCountControlledByMatching(PlayerRef::You, filter), definition, .. }
            | Effect::CreateTokenAttacking {
                count: Value::PermanentCountControlledByMatching(PlayerRef::You, filter),
                definition,
                ..
            } => {
                let probe = CardInstance::new_token(
                    CardId(u32::MAX),
                    crabomination_base::tokens::token_card_arc(definition),
                    ctx.controller,
                );
                if !self.evaluate_requirement_on_card(filter, &probe, ctx.controller) {
                    return 0;
                }
                let creature = definition.card_types.contains(&CardType::Creature);
                self.token_replacement_estimate(ctx.controller, self.scaled_token_count(ctx.controller, 1, creature), &definition.name)
            }
            // "A Rabbit for each token you control" reads the attack's own
            // Citizens too (Cadira beside Rabble Rousing, 6 seats 32140 game 625).
            Effect::CreateToken { count: Value::CountOf(sel), definition, .. } => match &**sel {
                crate::effect::Selector::EachPermanent(filter) => self.attack_mint_growth(
                    &Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::PermanentCountControlledByMatching(PlayerRef::You, filter.clone()),
                        definition: definition.clone(),
                    },
                    ctx,
                ),
                _ => 0,
            },
            _ => 0,
        }
    }

    /// Tokens `seat`'s "whenever you attack" triggers mint for a declaration
    /// of `attackers` creatures (Rabble Rousing's "that many" Citizens).
    pub(crate) fn you_attack_token_estimate(&self, seat: usize, attackers: u32) -> i64 {
        let mut n = 0i64;
        let extra = self.attack_trigger_extra_fires(seat);
        for src in self.battlefield.iter().filter(|s| s.controller == seat) {
            for t in src.definition.triggered_abilities.iter().filter(|t| t.event.kind == crate::card::EventKind::YouAttack) {
                let mut ctx = EffectContext::for_trigger(src.id, seat, None, 0);
                ctx.source = Some(src.id);
                ctx.event_amount = attackers;
                // CR 603.2d — each fire mints, as `combat.rs` counts them: a
                // legendary-trigger doubler fired Sakashima's and Irma's Rabble
                // Rousing copies twice, 8 fires priced as 6 (6 seats 32211 game 3946).
                let fires = 1
                    + extra
                    + crate::game::actions::ally_trigger_extra_fires(self, seat, src.id)
                    + self.source_trigger_extra_fires(src.id);
                n = n.saturating_add(self.effect_token_estimate(&t.effect, &ctx).saturating_mul(fires as i64));
            }
        }
        n
    }

    /// Tokens `seat`'s "whenever you cast a spell" triggers mint for one cast
    /// (Song of the Worldsoul's populate), filters ignored — the safe side for
    /// a board gate.
    pub(crate) fn you_cast_token_estimate(&self, seat: usize) -> i64 {
        use crate::card::{EventKind, EventScope};
        let mut n = 0i64;
        let mut flip_mint: Option<i64> = None;
        for src in self.battlefield.iter().filter(|s| s.controller == seat) {
            for t in src.definition.triggered_abilities.iter().filter(|t| {
                t.event.kind == EventKind::SpellCast && t.event.scope == EventScope::YourControl
            }) {
                let mut ctx = EffectContext::for_trigger(src.id, seat, None, 0);
                ctx.source = Some(src.id);
                n = n.saturating_add(self.effect_token_estimate(&t.effect, &ctx));
                // CR 705.1 — a coin-flip cast trigger (Krark, the Thumbless)
                // feeds "whenever you win a coin flip" mints once a fire, each
                // flip read as a win: 32 Harmonic Prodigies fired Krark 33 times
                // a cast beside 16 Tavern Scoundrels, 949 Treasures (4 seats
                // 32355 game 1981).
                if t.effect.any_nested(&|e| matches!(e, crate::effect::Effect::FlipCoin { .. })) {
                    let mint = *flip_mint.get_or_insert_with(|| self.won_flip_token_estimate(seat));
                    let fires = 1 + crate::game::actions::ally_trigger_extra_fires(self, seat, src.id) as i64;
                    n = n.saturating_add(mint.saturating_mul(fires));
                }
            }
        }
        n
    }

    /// Tokens `seat`'s "whenever you win a coin flip" triggers mint for one
    /// won flip, each trigger's own extra fires counted.
    fn won_flip_token_estimate(&self, seat: usize) -> i64 {
        use crate::card::{EventKind, EventScope};
        let mut n = 0i64;
        for src in self.battlefield.iter().filter(|s| s.controller == seat) {
            for t in src.definition.triggered_abilities.iter().filter(|t| {
                t.event.kind == EventKind::WonContest { clash: false } && t.event.scope == EventScope::YourControl
            }) {
                let mut ctx = EffectContext::for_trigger(src.id, seat, None, 0);
                ctx.source = Some(src.id);
                let fires = 1 + crate::game::actions::ally_trigger_extra_fires(self, seat, src.id) as i64;
                n = n.saturating_add(self.effect_token_estimate(&t.effect, &ctx).saturating_mul(fires));
            }
        }
        n
    }

    /// Tokens `seat`'s end-step "for each +1/+1 counter you put this turn"
    /// mints (Iridescent Hornbeetle) will make once one more spell's cast
    /// triggers put counters on each creature (Defiler of Vigor): the pending
    /// mint plus the cast's share, 0 when the cast adds no counters. Six
    /// green casts under Defiler + Hardened Scales left 948 Insects for the
    /// end step (6 seats 32121 game 1258).
    pub(crate) fn cast_counter_mint_estimate(&self, seat: usize) -> i64 {
        use crate::effect::{Effect, Selector, Value};
        let end = crate::card::EventKind::StepBegins(crate::game::types::TurnStep::End);
        let mints = |e: &Effect| {
            e.any_nested(&|e| {
                matches!(e, Effect::CreateToken { count: Value::PlusOneCountersPutOnYourCreaturesThisTurn(_), .. })
            })
        };
        let yours = || self.battlefield.iter().filter(move |c| c.controller == seat);
        let minters: Vec<_> = yours()
            .flat_map(|c| c.definition.triggered_abilities.iter().map(move |t| (c.id, t)))
            .filter(|(_, t)| t.event.kind == end && t.event.scope == crate::card::EventScope::YourControl && mints(&t.effect))
            .collect();
        if minters.is_empty() {
            return 0;
        }
        let per_cast = std::cell::Cell::new(0i64);
        for c in yours() {
            for t in c.definition.triggered_abilities.iter().filter(|t| {
                t.event.kind == crate::card::EventKind::SpellCast && t.event.scope == crate::card::EventScope::YourControl
            }) {
                t.effect.any_nested(&|e| {
                    if let Effect::AddCounter { what: Selector::EachPermanent(r), kind: crate::card::CounterType::PlusOnePlusOne, amount } = e {
                        let each = match amount {
                            Value::Const(n) => i64::from(*n).max(1),
                            _ => 1,
                        };
                        let n = yours().filter(|o| self.evaluate_requirement_on_card(r, o, seat)).count() as i64;
                        // Under the seat's adders and doublers (Hardened Scales,
                        // Innkeeper's Talent: 976 Insects, 6 seats 32151 game 228).
                        let each = i64::from(self.scaled_counter_count(
                            seat,
                            crate::card::CounterType::PlusOnePlusOne,
                            u32::try_from(each).unwrap_or(u32::MAX),
                            true,
                        ));
                        per_cast.set(per_cast.get().saturating_add(n.saturating_mul(each)));
                    }
                    false
                });
            }
        }
        let per_cast = per_cast.get();
        if per_cast == 0 {
            return 0;
        }
        let counters = per_cast;
        let mut total = 0i64;
        for (id, t) in minters {
            let ctx = EffectContext::for_trigger(id, seat, None, 0);
            let pending = self.effect_token_estimate(&t.effect, &ctx);
            let share = i64::from(self.scaled_token_count(seat, u32::try_from(counters.min(4096)).unwrap_or(4096), true));
            total = total.saturating_add(pending).saturating_add(share);
        }
        total
    }

    /// Copies `seat`'s "whenever you cast" triggers would make of `card` cast
    /// now (CR 707.10): Thousand-Year Storm's count reads this cast as cast.
    /// Its copies of Rise from the Tides were priced at none, to 981 Zombies
    /// (7 seats 32064 game 1977).
    pub(crate) fn cast_copy_estimate(&self, seat: usize, card: &CardInstance) -> i64 {
        let mut n = 0i64;
        for src in self.battlefield.iter().filter(|s| s.controller == seat) {
            for t in src.definition.triggered_abilities.iter().filter(|t| {
                t.event.kind == crate::card::EventKind::SpellCast && t.event.scope == crate::card::EventScope::YourControl
            }) {
                let mut ctx = EffectContext::for_trigger(src.id, seat, None, 0);
                ctx.trigger_source = Some(crate::game::effects::EntityRef::Card(card.id));
                // The spell isn't on the stack yet: a cast filter reads the card
                // (The Sixth Doctor's "historic spell" priced none).
                let heard = match t.event.filter.as_ref() {
                    None => true,
                    Some(crate::effect::Predicate::CastSpellMatches(f)) if !f.mentions_source_context() => {
                        self.evaluate_requirement_on_card(f, card, seat)
                    }
                    Some(f) => self.evaluate_predicate(f, &ctx),
                };
                if !heard {
                    continue;
                }
                n = n.saturating_add(self.spell_copy_count(seat, &t.effect, &ctx));
            }
        }
        // Pending "when you next cast an instant or sorcery spell this turn,
        // copy it" watchers: a flashbacked Galvanic Iteration copied under
        // copies left 24 copies waiting, and Rise from the Tides made 911
        // Zombies (7 seats 32175 game 18).
        use crate::game::types::DelayedKind as DK;
        let def = &card.definition;
        for dt in self.delayed_triggers.iter().filter(|d| d.controller == seat) {
            let heard = match &dt.kind {
                DK::YourNextSpellCastThisTurn => true,
                DK::YourNextInstantSorceryCastThisTurn => def.is_instant() || def.is_sorcery(),
                DK::YourNextSpellOfTypeThisTurn(t) => def.card_types.contains(t),
                DK::YourNextSpellMatchingThisTurn(f) => !f.mentions_source_context() && self.evaluate_requirement_on_card(f, card, seat),
                _ => false,
            };
            if heard {
                let mut ctx = EffectContext::for_trigger(dt.source, seat, None, 0);
                ctx.trigger_source = Some(crate::game::effects::EntityRef::Card(card.id));
                n = n.saturating_add(self.spell_copy_count(seat, &dt.effect, &ctx));
            }
        }
        n
    }

    /// Copies `effect` makes of the spell it was triggered by (its
    /// `TriggerSource`), Twinning Staff's extra included.
    fn spell_copy_count(&self, seat: usize, effect: &crate::effect::Effect, ctx: &EffectContext) -> i64 {
        use crate::effect::{Effect, Selector, Value};
        // Thousand-Year Storm's count, settled as its trigger goes on the stack.
        if let Effect::WithX { x: Value::AsTriggered(v), body } = effect {
            let this_cast = matches!(&**v, Value::Diff(a, _) if matches!(**a, Value::InstantsOrSorceriesCastThisTurn(_)));
            let x = self.evaluate_value(v, ctx).max(0) + i32::from(this_cast);
            let ctx = EffectContext { x_value: x.max(0) as u32, ..ctx.clone() };
            return self.spell_copy_count(seat, body, &ctx);
        }
        let copies = std::cell::Cell::new(0i64);
        effect.any_nested(&|e| {
            if let Effect::CopySpell { what: Selector::TriggerSource, count }
            | Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count }
            | Effect::CopySpellWithRiders { what: Selector::TriggerSource, count, .. } = e
            {
                let this_cast = matches!(count, Value::Diff(a, _) if matches!(**a, Value::InstantsOrSorceriesCastThisTurn(_)));
                copies.set(i64::from(self.evaluate_value(count, ctx).max(0)) + i64::from(this_cast));
            }
            // One copy each (The Sixth Doctor's non-legendary copy).
            if let Effect::CopySpellNonLegendary { what: Selector::TriggerSource }
            | Effect::CopySpellNotLegendary { what: Selector::TriggerSource, .. }
            | Effect::CopySpellAsOneOne { what: Selector::TriggerSource, .. }
            | Effect::CopySpellAddingTypes { what: Selector::TriggerSource, .. }
            | Effect::CopySpellForPlayer { what: Selector::TriggerSource, .. } = e
            {
                copies.set(1);
            }
            false
        });
        // CR 707.10 — Twinning Staff adds one to each copy effect.
        if copies.get() > 0 {
            let plus = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat)
                .flat_map(|c| self.live_statics(c).iter())
                .filter(|sa| matches!(sa.effect, crate::effect::StaticEffect::SpellCopiesPlusOne))
                .count();
            copies.set(copies.get() + plus as i64);
        }
        copies.get()
    }

    /// Whether `attacker`'s attack or its combat damage to a player makes a
    /// token copy of it: its own trigger, or one of its controller's
    /// ("whenever a nontoken creature you control deals combat damage to a
    /// player, create a token that's a copy of it" — Impostor Syndrome).
    /// Its own myriad copies it once a second opponent is alive (CR 702.116a).
    pub(crate) fn combat_copies_attacker(&self, attacker: CardId) -> bool {
        use crate::card::{EventKind, EventScope};
        use crate::effect::{Effect, Selector};
        let Some(c) = self.battlefield_find(attacker) else { return false };
        let myriad_copies = self.opponents_of(c.controller).len() >= 2;
        self.battlefield.iter().filter(|s| s.controller == c.controller).any(|src| {
            src.definition.triggered_abilities.iter().any(|t| {
                let own = t.event.scope == EventScope::SelfSource;
                let heard = match t.event.scope {
                    EventScope::SelfSource => src.id == attacker,
                    EventScope::YourControl => true,
                    EventScope::AnotherOfYours => src.id != attacker,
                    _ => false,
                };
                if !heard || !matches!(t.event.kind, EventKind::Attacks | EventKind::DealsCombatDamageToPlayer) {
                    return false;
                }
                let copies = |e: &Effect| match e {
                    Effect::CreateTokenCopyOf { source: Selector::TriggerSource, .. } => true,
                    Effect::CreateTokenCopyOf { source: Selector::This, .. } => own,
                    Effect::Myriad | Effect::CopiesAttackEachOtherOpponent { .. } => own && myriad_copies,
                    _ => false,
                };
                if !t.effect.any_nested(&copies) {
                    return false;
                }
                let mut tctx = EffectContext::for_trigger(src.id, src.controller, None, 0);
                tctx.trigger_source = Some(EntityRef::Permanent(attacker));
                t.event.filter.as_ref().is_none_or(|f| self.evaluate_predicate(f, &tctx))
            })
        })
    }

    pub(crate) fn evaluate_value(&self, v: &Value, ctx: &EffectContext) -> i32 {
        match v {
            Value::HalfLibrarySizeRoundedUp(who) => self
                .resolve_player(who, ctx)
                .map(|p| ((self.players[p].library.len() as i32) + 1) / 2)
                .unwrap_or(0),
            Value::HalfLifeRoundedUp(who) => self
                .resolve_player(who, ctx)
                .map(|p| (self.players[p].life.max(0) + 1) / 2)
                .unwrap_or(0),
            // CR 105.4 — a permanent that is exactly two colors contributes
            // its unordered pair; count the distinct pairs (Niv-Mizzet).
            Value::DistinctTwoColorPairsControlled(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut pairs: Vec<crate::mana::ColorSet> = Vec::new();
                for c in self.battlefield.iter().filter(|c| c.controller == p) {
                    let Some(cp) = self.computed_permanent(c.id) else { continue };
                    if cp.colors.len() != 2 {
                        continue;
                    }
                    if !pairs.contains(&cp.colors) {
                        pairs.push(cp.colors);
                    }
                }
                pairs.len() as i32
            }
            // `Move`-to-graveyard writes only the id set; every other death writes both.
            Value::PermanentsPutIntoGraveyardThisTurn => (self.permanents_to_graveyard_this_turn as usize)
                .max(self.deaths.graveyard_from_battlefield_this_turn.len())
                as i32,
            Value::ArtifactsToGraveyardFromBattlefieldThisTurn => self
                .players
                .iter()
                .flat_map(|p| p.graveyard.iter())
                .filter(|c| {
                    self.computed_has_card_type(c, crate::card::CardType::Artifact)
                        && self.deaths.graveyard_from_battlefield_this_turn.contains(&c.id)
                })
                .count() as i32,
            // CR 406.3a — a face-down card has no mana value anyone can read.
            Value::GreatestManaValueInExile => self
                .exile
                .iter()
                .filter(|c| !c.face_down)
                .map(|c| self.zone_mana_value(c) as i32)
                .max()
                .unwrap_or(0),
            Value::GreatestManaValueInGraveyard(who) => self
                .resolve_player(who, ctx)
                .map(|p| {
                    self.players[p]
                        .graveyard
                        .iter()
                        .map(|c| self.zone_mana_value(c) as i32)
                        .max()
                        .unwrap_or(0)
                })
                .unwrap_or(0),
            Value::Const(n) => *n,
            Value::CountOf(s) => self.resolve_selector(s, ctx).len() as i32,
            Value::PartyCount => {
                use crate::card::{CreatureType as CT, Keyword};
                let roles = [CT::Cleric, CT::Rogue, CT::Warrior, CT::Wizard];
                // Per creature you control, which of the four roles it can fill
                // (a Changeling fills all — CR 702.73). One creature fills at
                // most one slot, so party size is a max bipartite matching.
                let creatures: Vec<[bool; 4]> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && self.computed_is_creature(c))
                    .filter_map(|c| self.computed_permanent(c.id))
                    .map(|cp| {
                        let changeling = cp.keywords().has_kw(&Keyword::Changeling);
                        std::array::from_fn(|i| {
                            changeling || cp.subtypes().creature_types.contains(&roles[i])
                        })
                    })
                    .collect();
                // Kuhn's algorithm: match each role to a distinct creature.
                fn augment(
                    role: usize,
                    creatures: &[[bool; 4]],
                    seen: &mut [bool],
                    to_role: &mut [Option<usize>],
                ) -> bool {
                    for (ci, has) in creatures.iter().enumerate() {
                        if has[role] && !seen[ci] {
                            seen[ci] = true;
                            if to_role[ci].is_none()
                                || augment(to_role[ci].unwrap(), creatures, seen, to_role)
                            {
                                to_role[ci] = Some(role);
                                return true;
                            }
                        }
                    }
                    false
                }
                let mut to_role: Vec<Option<usize>> = vec![None; creatures.len()];
                (0..4)
                    .filter(|&role| {
                        let mut seen = vec![false; creatures.len()];
                        augment(role, &creatures, &mut seen, &mut to_role)
                    })
                    .count() as i32
            }
            Value::CountMatching { sel, filter } => self
                .resolve_selector(sel, ctx)
                .into_iter()
                .filter(|e| match e {
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => {
                        self.evaluate_requirement_static(filter, &Target::Permanent(*cid), ctx.controller, ctx.source)
                    }
                    EntityRef::Player(_) => matches!(filter, SelectionRequirement::Player),
                })
                .count() as i32,
            // "The power of X" totals over every entity X resolves to: a
            // single-entity selector reads its one power, a fan-out
            // (`EachPermanent(filter)`) sums (Orysa Tide Choreographer's
            // "total toughness ≥ 10"). Same convention as `CountersOn`.
            Value::BlockersOf(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| e.as_permanent_id())
                .map(|id| self.blocker_count_of(id) as i32)
                .sum(),
            Value::CreaturesBlockedBy(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| e.as_permanent_id())
                .map(|id| self.attackers_blocked_by(id).len() as i32)
                .sum(),
            Value::PowerOf(s) => self.resolve_with_blocked_lki(s, ctx).iter()
                .filter_map(|e| {
                    // `as_card_id` (not `as_permanent_id`): a dies-trigger
                    // subject arrives as `EntityRef::Card` once the creature
                    // is in the graveyard (Anax's "if its power was 4+").
                    let cid = e.as_card_id()?;
                    // CR 603.10 — a leaves-battlefield trigger ("when this
                    // dies, deals damage equal to its power") reads the
                    // dying object's last-known power, counters/pumps
                    // included, in preference to the graveyard's printed P/T.
                    // Covers both the trigger's source and its dead subject.
                    if let Some(snap) = self.lki_snapshot(cid).or_else(|| self.trigger_subject_lki(cid, ctx)) {
                        return Some(snap.power());
                    }
                    // Battlefield first, then graveyard / exile / hand for a card
                    // that changed zones but whose power is still read (Lorehold
                    // Excavation's "X = its power" with the target in the
                    // graveyard). Off the battlefield the printed power (no
                    // counters).
                    // CR 613 — on the battlefield it's the *computed* power
                    // (`CardInstance::power()` is blind to layer-7 statics like
                    // Glorious Anthem). `effective_power` falls back to the
                    // instance read inside a gather, where no computed view exists.
                    if let Some(c) = self.battlefield_find(cid) {
                        return Some(self.effective_power(c));
                    }
                    // CR 608.2h — a target this resolution removed (Swords).
                    if let Some(snap) = self.target_lki(cid) {
                        return Some(snap.power());
                    }
                    // Every other zone — the library and the stack included
                    // (Sapling of Colfenor reads a revealed top card) — at
                    // the printed value, or its CDA's (CR 604.3).
                    self.off_battlefield_pt(cid, true)
                })
                .fold(0, i32::saturating_add),
            Value::BaseToughnessOf(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| e.as_card_id().and_then(|cid| self.find_card_anywhere(cid)).map(|c| self.base_pt_of(c).1))
                .fold(0, i32::saturating_add),
            Value::ToughnessOf(s) => self.resolve_with_blocked_lki(s, ctx).iter()
                .filter_map(|e| {
                    // `as_card_id` (mirrors `PowerOf`): a dies-trigger subject
                    // arrives as `EntityRef::Card` once it's in the graveyard,
                    // so "gain life equal to its toughness" (Proper Burial) can
                    // read the dead creature's last-known toughness (CR 603.10).
                    let cid = e.as_card_id()?;
                    if let Some(snap) = self.lki_snapshot(cid).or_else(|| self.trigger_subject_lki(cid, ctx)) {
                        return Some(snap.toughness());
                    }
                    // CR 613, as in `PowerOf` above.
                    if let Some(c) = self.battlefield_find(cid) {
                        return Some(self.effective_toughness(c));
                    }
                    if let Some(snap) = self.target_lki(cid) {
                        return Some(snap.toughness());
                    }
                    // Every other zone, as in `PowerOf`.
                    self.off_battlefield_pt(cid, false)
                })
                .fold(0, i32::saturating_add),
            Value::MarkedDamageOn(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| {
                    let cid = e.as_card_id()?;
                    // CR 603.10 LKI first (a dies-trigger reads the damage that
                    // was marked when it left), then the live permanent.
                    if let Some(snap) = self.lki_snapshot(cid) {
                        return Some(snap.damage as i32);
                    }
                    self.battlefield_find(cid).map(|c| c.damage as i32)
                })
                .sum(),
            Value::ExcessDamageDealtThisTurnTo(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| {
                    // The victim has usually died by now. The tally is per-turn
                    // history, which a card keeps into its next zone (LKI for
                    // death triggers), so the graveyard card still carries it.
                    let cid = e.as_card_id()?;
                    self.battlefield_find(cid)
                        .or_else(|| self.died_card_snapshots.get(&cid))
                        .or_else(|| self.leaves_bf_lki.get(&cid))
                        .or_else(|| self.find_card_anywhere(cid))
                        .map(|c| c.excess_damage_this_turn as i32)
                })
                .fold(0, i32::saturating_add),
            Value::LifeOf(p) => self.resolve_player(p, ctx).map(|p| self.players[p].life).unwrap_or(0),
            Value::PlayerSpeed(p) => self.resolve_player(p, ctx).map(|p| self.players[p].speed as i32).unwrap_or(0),
            // Max over the resolved set (`LifeLostThisTurn`'s convention): a
            // single-valued ref reads its one hand, `EachPlayer` the biggest.
            // Ill-Gotten Gains is `Discard { who: EachPlayer, amount:
            // HandSizeOf(EachPlayer) }` and the arm caps each discard at that
            // seat's hand, so the max empties every hand.
            Value::HandSizeOf(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].hand.len() as i32)
                .max()
                .unwrap_or(0),
            Value::UnspentManaOf(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].mana_pool.floating() as i32)
                .max()
                .unwrap_or(0),
            Value::OpponentsWithHandSizeAtLeast(n) => self
                .opponents_of(ctx.controller)
                .into_iter()
                .filter(|&p| self.players[p].is_alive() && self.players[p].hand.len() >= *n as usize)
                .count() as i32,
            Value::PlayersWithGreaterTally(tally) => {
                let mine = self.player_tally(ctx.controller, *tally);
                self.living_seats().filter(|&p| self.player_tally(p, *tally) > mine).count() as i32
            }
            // "each opponent who …" — a teammate never counts (CR 102.3).
            Value::PlayersWithFewerTally(tally) => {
                let mine = self.player_tally(ctx.controller, *tally);
                self.opponents_of(ctx.controller)
                    .into_iter()
                    .filter(|&p| self.players[p].is_alive() && self.player_tally(p, *tally) < mine)
                    .count() as i32
            }
            // CR 800.4a — a player who has left the game is nobody's opponent.
            Value::OpponentsWithHandSizeAtMost(n) => self
                .opponents_of(ctx.controller)
                .into_iter()
                .filter(|&o| self.players[o].hand.len() <= *n as usize)
                .count() as i32,
            Value::SourceResolutionsThisTurn => ctx
                .source
                .and_then(|id| self.ability_resolutions_this_turn.get(&id))
                .map_or(0, |n| *n as i32),
            Value::SourceActivationsThisTurn => ctx
                .source
                .and_then(|s| self.battlefield_find(s))
                .map_or(0, |c| c.once_per_turn_used.len() as i32),
            Value::OpponentsBelowHalfStartingLife => self
                .opponents_of(ctx.controller)
                .into_iter()
                .filter(|&o| i64::from(self.effective_life(o)) * 2 < i64::from(self.players[o].starting_life))
                .count() as i32,
            Value::MostCardsInAnOpponentsGraveyard { filter } => self
                .opponents_of(ctx.controller)
                .into_iter()
                .map(|q| {
                    self.players[q]
                        .graveyard
                        .iter()
                        .filter(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        .count() as i32
                })
                .max()
                .unwrap_or(0),
            Value::OpponentCount => self.opponents_of(ctx.controller).len() as i32,
            Value::CreaturesExiledFromControlThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].creatures_exiled_from_control_this_turn as i32)
                .sum(),
            Value::UnlockedDoorsControlled(who) => self
                .resolve_player(who, ctx)
                .map(|p| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == p && c.definition.room.is_some())
                        .map(|c| c.unlocked_doors.count_ones() as i32)
                        .sum()
                })
                .unwrap_or(0),
            // CR 700.2 — how many modes the resolved spell chose. A plain
            // `ChooseMode` spell records one; modal-cast spells record the set.
            Value::ModesChosenOf(sel) => self
                .resolve_selector(sel, ctx)
                .into_iter()
                .find_map(|e| e.as_card_id())
                .and_then(|cid| {
                    self.stack.iter().find_map(|si| match si {
                        crate::game::types::StackItem::Spell { card, mode, .. }
                            if card.id == cid =>
                        {
                            Some(card.modes_chosen.len().max(usize::from(mode.is_some())) as i32)
                        }
                        _ => None,
                    })
                })
                .unwrap_or(0),
            Value::LifeGainedThisTurn(p) => self.resolve_player(p, ctx).map(|p| self.players[p].life_gained_this_turn as i32).unwrap_or(0),
            Value::ReturnedToHandThisTurn(p) => {
                self.resolve_player(p, ctx).map_or(0, |p| self.players[p].returned_to_hand_this_turn as i32)
            }
            Value::DilemmasFacedThisTurn(p) => {
                self.resolve_player(p, ctx).map_or(0, |p| self.players[p].dilemmas_faced_this_turn as i32)
            }
            Value::PlusOneCounterOnYourPermanentThisTurn(p) => self
                .resolve_player(p, ctx)
                .is_some_and(|p| self.turn.p1p1_on_permanent_seats >> p.min(63) & 1 == 1)
                as i32,
            Value::LandYouControlledDiedThisTurn(p) => self
                .resolve_player(p, ctx)
                .is_some_and(|p| self.turn.land_died_seats >> p.min(63) & 1 == 1)
                as i32,
            Value::PlusOneCountersPutOnYourCreaturesThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.own_p1p1_counters_this_turn(p) as i32)
                .unwrap_or(0),
            // Max over the resolved set, so `EachOpponent` reads "the most
            // life any opponent lost this turn" (Spinerock Knoll).
            Value::LifeLostThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| self.players[p].life_lost_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::TotalLifeLostThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| self.players[p].life_lost_this_turn as i32)
                .sum(),
            Value::EnergyOf(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].energy as i32)
                .sum(),
            Value::EnergySpentThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].energy_spent_this_turn as i32)
                .sum(),
            // Summed across the resolved set: "damage dealt to your opponents
            // this turn" counts every opponent's total (Petrified Wood-Kin).
            Value::DamageTakenThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| self.players[p].damage_taken_this_turn as i32)
                .sum(),
            Value::AttachedToPlayerMatching { who, filter } => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.auras_attached_to_player(p, filter, ctx.controller).len() as i32)
                .sum(),
            Value::AttractionsVisitedThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.attractions_visited_this_turn(p) as i32)
                .sum(),
            Value::PlayersWhoRolledThisTurn(p, face) => {
                let bit = 1u32 << u32::from(*face).min(31);
                self.resolve_players(p, ctx).iter().filter(|&&p| self.players[p].die_faces_this_turn & bit != 0).count() as i32
            }
            Value::DiceRolledThisTurn(p) => {
                self.resolve_players(p, ctx).iter().map(|&p| self.players[p].dice_rolled_this_turn as i32).sum()
            }
            Value::MostDamageTakenThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| self.players[p].damage_taken_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::NoncombatDamageTakenThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| {
                    let pl = &self.players[p];
                    pl.damage_taken_this_turn.saturating_sub(pl.combat_damage_taken_this_turn) as i32
                })
                .sum(),
            Value::RedNoncombatDamageDealtThisTurn(p) => {
                let seats = self.resolve_players(p, ctx);
                self.turn
                    .red_noncombat_damage_this_turn
                    .iter()
                    .filter(|(s, _)| seats.contains(s))
                    .map(|&(_, n)| n as i32)
                    .sum()
            }
            Value::PlayersWithLandsAtLeastMore(n) => {
                let lands = |seat: usize| self.lands_controlled_by(seat);
                let mine = lands(ctx.controller);
                (0..self.players.len())
                    .filter(|&s| s != ctx.controller && self.players[s].is_alive())
                    .filter(|&s| lands(s) >= mine + *n as usize)
                    .count() as i32
            }
            Value::PlayersDealtCombatDamageThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .filter(|&&p| self.players[p].combat_damage_taken_this_turn > 0)
                .count() as i32,
            Value::PlayersDealtCombatDamageThisTurnBy { who, by } => self
                .resolve_players(who, ctx)
                .iter()
                .filter(|&&p| {
                    self.players[p].creatures_that_combat_damaged_me_this_turn.iter().any(|&c| {
                        self.evaluate_requirement_static(by, &Target::Permanent(c), ctx.controller, ctx.source)
                    })
                })
                .count() as i32,
            Value::CombatDamageTakenThisTurn(p) => self
                .seats_over_turn(p, ctx)
                .iter()
                .map(|&p| self.players[p].combat_damage_taken_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::AsTriggered(v) => self.evaluate_value(v, ctx),
            Value::DamageDealtThisTurnTo(s) => self
                .resolve_selector(s, ctx)
                .iter()
                .filter_map(|e| e.as_card_id())
                .filter_map(|id| self.battlefield_find(id).or_else(|| self.leaves_bf_lki.get(&id)))
                .map(|c| c.damage_dealt_to_this_turn as i32)
                .sum(),
            Value::DamageDealtToSourceThisTurn => ctx
                .source
                .and_then(|id| {
                    self.battlefield_find(id).or_else(|| self.leaves_bf_lki.get(&id))
                })
                .map(|c| c.damage_dealt_to_this_turn as i32)
                .unwrap_or(0),
            Value::DamageToSourceThisTurnFromOthersNamedSame => ctx
                .source
                .and_then(|id| {
                    self.battlefield_find(id).or_else(|| self.leaves_bf_lki.get(&id))
                })
                .map(|c| {
                    c.damage_by_source_name_this_turn
                        .iter()
                        .filter(|(name, _)| *name == c.definition.name)
                        .map(|(_, n)| *n as i32)
                        .sum()
                })
                .unwrap_or(0),
            Value::CreaturesDiedThisResolution => self.creatures_died_this_resolution as i32,
            Value::CardsInExileOwnedBy(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&seat| self.exile.iter().filter(|c| c.owner == seat).count() as i32)
                .sum(),
            Value::CreaturesAttackedWithThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].creatures_attacked_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::NoncreatureSpellsCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].noncreature_spells_cast_this_game_turn as i32)
                .max()
                .unwrap_or(0),
            Value::SpellsCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].spells_cast_this_game_turn as i32)
                .max()
                .unwrap_or(0),
            Value::HistoricSpellsCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].historic_spells_cast_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::GreatestManaValueNotedForSource => self.noted_exiled_mana_value(ctx.source) as i32,
            Value::PileOrGuessEffectsThisTurn => self.pile_or_guess_effects_this_turn as i32,
            Value::SpellsCastThisTurnTotal => {
                self.players.iter().map(|p| p.spells_cast_this_game_turn as i32).sum()
            }
            Value::SpellsOfColorCastThisTurn(p, color) => self
                .resolve_players(p, ctx)
                .into_iter()
                .map(|q| self.players[q].spell_casts_this_turn.iter().filter(|c| c.colors.contains(color)).count() as i32)
                .sum(),
            Value::OtherSpellsCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| (self.players[p].spells_cast_this_game_turn as i32 - 1).max(0))
                .max()
                .unwrap_or(0),
            Value::InstantsOrSorceriesCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].instants_or_sorceries_cast_this_turn as i32)
                .sum(),
            Value::GreatestInstantOrSorceryManaValueCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .map(|&p| self.players[p].greatest_is_mana_value_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::LifeGainEventsThisTurn => self.players.iter().map(|p| p.life_gain_events_this_turn as i32).sum(),
            Value::DistinctManaValuesPlayedThisTurn => {
                let you = &self.players[ctx.controller];
                let mut seen: Vec<u32> = you
                    .spell_ids_cast_this_turn
                    .iter()
                    .take_while(|&&id| Some(id) != ctx.source)
                    .filter_map(|&id| self.find_card_anywhere(id))
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                if you.lands_played_this_turn > 0 {
                    seen.push(0);
                }
                seen.sort_unstable();
                seen.dedup();
                seen.len() as i32
            }
            Value::TotalManaValueOfOtherSpellsCastThisTurn(p) => self
                .resolve_players(p, ctx)
                .iter()
                .flat_map(|&p| self.players[p].spell_ids_cast_this_turn.iter())
                .filter(|&&id| Some(id) != ctx.source)
                .filter_map(|&id| self.find_card_anywhere(id))
                .map(|c| c.definition.cost.cmc() as i32)
                .sum(),
            Value::CreaturesAttackingPlayer(who) => self.resolve_player(who, ctx).map_or(0, |p| {
                self.attacking
                    .iter()
                    .filter(|a| a.target == crate::game::types::AttackTarget::Player(p))
                    .count() as i32
            }),
            Value::AttackersOfPlayerMatching { who, filter } => {
                self.resolve_player(who, ctx).map_or(0, |p| {
                    self.attacking
                        .iter()
                        .filter(|a| a.target == crate::game::types::AttackTarget::Player(p))
                        .filter(|a| {
                            self.battlefield_find(a.attacker)
                                .is_some_and(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        })
                        .count() as i32
                })
            }
            Value::OpponentsAttackedThisTurn => {
                // The list survives until the seat's next turn (O-Kagachi's
                // "last turn"), so off-turn it is not "this turn".
                let me = ctx.controller;
                if !self.on_active_team(me) {
                    return 0;
                }
                self.players[me].attacked_players_this_turn.iter().filter(|&&d| d != me).count() as i32
            }
            Value::OpponentsAttackedThisCombat => self.opponents_attacked_this_combat() as i32,
            Value::OpponentsYouAttackedThisCombat => self.players_declared_attacked_this_combat() as i32,
            Value::ArtifactDamageToPlayerThisTurn { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.turn.artifact_damage_to_players_this_turn
                    .iter()
                    .find(|(seat, _)| *seat == p)
                    .map_or(0, |(_, n)| *n as i32)
            }
            Value::HalfGreatestSorceryDamageThisTurn { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.turn.sorcery_damage_this_turn
                    .iter()
                    .filter(|(_, caster, _)| *caster == p)
                    .map(|(_, _, dmg)| (dmg / 2) as i32)
                    .max()
                    .unwrap_or(0)
            }
            Value::CounterKindsAmong { who, filter } => self.count_counter_kinds_among(who, filter, ctx),
            Value::DistinctPowerYouControl => {
                let mut powers: Vec<i32> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && self.computed_is_creature(c))
                    .map(|c| self.effective_power(c))
                    .collect();
                powers.sort_unstable();
                powers.dedup();
                powers.len() as i32
            }
            Value::DistinctNamesControlledMatching(filter) => {
                let mut names: Vec<&str> = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == ctx.controller
                            && self.evaluate_requirement_static(
                                filter,
                                &crate::game::types::Target::Permanent(c.id),
                                ctx.controller,
                                ctx.source,
                            )
                    })
                    .map(|c| c.definition.name)
                    .collect();
                names.sort_unstable();
                names.dedup();
                names.len() as i32
            }
            Value::DistinctlyNamedGatesControlled => {
                let mut names: Vec<String> = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == ctx.controller
                            && self.permanent_has_land_type(c, crate::card::LandType::Gate)
                    })
                    .map(|c| c.definition.name.to_string())
                    .collect();
                names.sort_unstable();
                names.dedup();
                names.len() as i32
            }
            Value::DifferentlyNamedCreatureTokensControlled => {
                let mut names: Vec<String> = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == ctx.controller
                            && c.is_token
                            && self.computed_is_creature(c)
                    })
                    .map(|c| c.definition.name.to_string())
                    .collect();
                names.sort_unstable();
                names.dedup();
                names.len() as i32
            }
            Value::OozesInExileAndGraveyard => {
                let p = ctx.controller;
                let is_ooze = |c: &crate::card::CardInstance| {
                    c.owner == p
                        && !c.face_down
                        && (c.definition.name == "Slime Against Humanity"
                            || self.card_off_battlefield_has_creature_type(c, crate::card::CreatureType::Ooze))
                };
                let gy = self.players[p].graveyard.iter().filter(|c| !c.is_token && is_ooze(c)).count();
                let ex = self.exile.iter().filter(|c| is_ooze(c)).count();
                (gy + ex) as i32
            }
            Value::TotalToughnessControlled => {
                let ids: Vec<_> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && self.computed_is_creature(c))
                    .map(|c| c.id)
                    .collect();
                ids.iter()
                    .filter_map(|id| self.computed_permanent(*id))
                    .fold(0i32, |a, cp| a.saturating_add(cp.toughness.max(0)))
            }
            Value::TotalPowerControlled => {
                let ids: Vec<_> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && self.computed_is_creature(c))
                    .map(|c| c.id)
                    .collect();
                ids.iter()
                    .filter_map(|id| self.computed_permanent(*id))
                    .fold(0i32, |a, cp| a.saturating_add(cp.power.max(0)))
            }
            Value::SourceCrewerCount => ctx
                .source
                .and_then(|s| self.battlefield_find(s).or_else(|| self.lki_snapshot(s)).or_else(|| self.leaves_bf_lki.get(&s)))
                .map(|c| c.crewed_by.len() as i32)
                .unwrap_or(0),
            Value::GraveyardSizeOf(p) => self.resolve_player(p, ctx).map(|p| self.players[p].graveyard_card_count() as i32).unwrap_or(0),
            Value::GreatestGraveyardSizeAmong(who) => self
                .resolve_players(who, ctx)
                .iter()
                .map(|&p| self.players[p].graveyard_card_count() as i32)
                .max()
                .unwrap_or(0),
            Value::SmallestHandSizeAmong(who) => self
                .resolve_players(who, ctx)
                .iter()
                .map(|&p| self.players[p].hand.len() as i32)
                .min()
                .unwrap_or(0),
            Value::GraveyardsWithAtLeast(n) => self
                .players
                .iter()
                .filter(|p| p.is_alive() && p.graveyard_card_count() >= *n as usize)
                .count() as i32,
            Value::GreatestPowerAmongCards(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| match e {
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => self.off_battlefield_pt(cid, true),
                    EntityRef::Player(_) => None,
                })
                .max()
                .unwrap_or(0)
                .max(0),
            Value::GreatestPowerOrToughnessAmong(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| e.as_permanent_id())
                .filter_map(|cid| self.computed_permanent(cid).map(|c| c.power.max(c.toughness)))
                .max()
                .unwrap_or(0)
                .max(0),
            Value::MaxGraveyardSize => self
                .players
                .iter()
                .filter(|p| p.is_alive())
                .map(|p| p.graveyard_card_count() as i32)
                .max()
                .unwrap_or(0),
            Value::LibrarySizeOf(p) => self.resolve_player(p, ctx).map(|p| self.players[p].library.len() as i32).unwrap_or(0),
            Value::XFromCost => ctx.x_value as i32,
            Value::GreatestSacrificedPowerThisResolution => self
                .scratch
                .sacrificed_lki_this_resolution
                .iter()
                .map(|c| c.power())
                .max()
                .unwrap_or(0),
            Value::DamageToPlayerBySourceThisTurn(p) => {
                let (Some(src), Some(p)) = (ctx.source, self.resolve_player(p, ctx)) else { return 0 };
                self.players[p]
                    .damage_by_source_this_turn
                    .iter()
                    .find(|(s, _)| *s == src)
                    .map_or(0, |&(_, n)| n as i32)
            }
            Value::InstantsCastThisTurn(p) => self.resolve_player(p, ctx).map_or(0, |p| {
                let pl = &self.players[p];
                pl.instants_or_sorceries_cast_this_turn.saturating_sub(pl.sorceries_cast_this_turn) as i32
            }),
            Value::DamageDealtBySourceThisTurn => {
                let Some(src) = ctx.source else { return 0 };
                self.turn
                    .damage_by_source_this_turn
                    .iter()
                    .find(|(s, _)| *s == src)
                    .map_or(0, |&(_, n)| n as i32)
            }
            // Players carry their own per-source totals and the tallies of
            // permanents that left; the board carries the rest.
            Value::CastCounterRemovalOr(default) => match &self.scratch.pending_cast_counter_plan {
                Some((n, _)) => *n as i32,
                None => self.evaluate_value(default, ctx),
            },
            Value::GreatestDamageFromOneSourceThisTurn => {
                let to_players = self.players.iter().map(|p| p.greatest_hit_this_turn).max().unwrap_or(0);
                let to_permanents =
                    self.battlefield.iter().map(|c| c.max_damage_from_single_source()).max().unwrap_or(0);
                to_players.max(to_permanents) as i32
            }
            // As they died: one back in play is a new object (CR 400.7).
            Value::CreatureDeathsThisTurnMatching { filter } => self
                .deaths
                .creature_deaths_this_turn
                .iter()
                .filter(|c| self.evaluate_requirement_on_card_inner(filter, c, ctx.controller))
                .count() as i32,
            Value::CreatureDeathsThisTurnTotalPower { filter } => self
                .deaths
                .creature_deaths_this_turn
                .iter()
                .filter(|c| self.evaluate_requirement_on_card_inner(filter, c, ctx.controller))
                .map(|c| c.power().max(0))
                .fold(0i32, i32::saturating_add),
            Value::TurnNumber => self.turn_number as i32,
            Value::RandomBetween(lo, hi) => {
                use rand::RngExt;
                let (lo, hi) = (self.evaluate_value(lo, ctx), self.evaluate_value(hi, ctx));
                if hi <= lo { lo } else { self.rng.draw().random_range(lo..=hi) }
            }
            // Turn 1 starts without an `advance_turn`, so it is not in the
            // tally: it belongs to `starting_player` (CR 103.5).
            Value::EquipsActivatedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map_or(0, |p| self.players[p].equips_activated_this_turn as i32),
            Value::TurnsBegunBy(p) => self
                .resolve_player(p, ctx)
                .map(|p| (self.players[p].turns_begun + u32::from(p == self.starting_player)) as i32)
                .unwrap_or(0),
            Value::DraftNoteNumber { agg } => {
                let notes = &self.players[ctx.controller].draft_notes;
                // A resolving instant/sorcery is already off the stack, so
                // fall back to the cast's stamped name.
                ctx.source
                    .and_then(|id| self.find_card_anywhere(id))
                    .map(|c| c.definition.name)
                    .or(ctx.source_name)
                    .map(|name| match agg {
                        crate::effect::DraftNoteAgg::Max => notes.max_number(name),
                        crate::effect::DraftNoteAgg::Sum => notes.sum_numbers(name),
                    })
                    .unwrap_or(0) as i32
            }
            Value::TriggerEventAmount => ctx.event_amount as i32,
            Value::TriggerManaProduced => (ctx.event_amount >> 8) as i32,
            Value::LastDieRoll => self.last_die_roll as i32,
            Value::StickersOn(what, measure) => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| e.as_permanent_id().or_else(|| e.as_card_id()))
                .filter_map(|id| self.find_card_anywhere(id).or_else(|| self.leaves_bf_lki.get(&id)))
                .flat_map(|c| c.stickers.iter())
                .map(|(id, _)| crate::game::stickers::measure_sticker(*id, *measure))
                .sum(),
            Value::GenericManaIn(what) => {
                let id = self
                    .resolve_selector(what, ctx)
                    .into_iter()
                    .find_map(|e| e.as_permanent_id().or_else(|| e.as_card_id()));
                let x = |id| {
                    self.stack.iter().find_map(|si| match si {
                        StackItem::Spell { card, x_value, .. } if card.id == id => Some(*x_value as i32),
                        _ => None,
                    })
                };
                id.and_then(|id| self.find_card_anywhere(id)).map_or(0, |c| {
                    c.definition
                        .cost
                        .symbols
                        .iter()
                        .map(|m| match m {
                            crate::mana::ManaSymbol::Generic(n) => *n as i32,
                            crate::mana::ManaSymbol::X => x(c.id).unwrap_or(0),
                            _ => 0,
                        })
                        .sum()
                })
            }
            Value::TypeLineWords(what) => {
                let id = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id());
                id.map_or(0, |id| self.type_line_words(id))
            }
            Value::NameStickerUniqueVowels => self.last_name_sticker_vowels as i32,
            Value::StormCount => self.spells_cast_this_turn.saturating_sub(1) as i32,
            Value::DungeonsCompleted => {
                self.players[ctx.controller].dungeons_completed as i32
            }
            Value::DistinctDungeonsCompleted => {
                let done = &self.players[ctx.controller].completed_dungeons;
                done.iter().enumerate().filter(|&(i, d)| !done[..i].contains(d)).count() as i32
            }
            Value::ControllerExperience => self.players[ctx.controller].experience as i32,
            Value::MutateCount => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .or(ctx.source)
                .and_then(|id| self.source_or_last_known(id))
                .map(|c| c.mutate_stack.len().saturating_sub(1) as i32)
                .unwrap_or(0),
            Value::DevotionTo(colors) => self.devotion_to(ctx.controller, colors),
            Value::DevotionToHybrid => self
                .battlefield
                .iter()
                .filter(|c| c.controller == ctx.controller)
                .flat_map(|c| c.definition.cost.symbols.iter())
                .filter(|s| {
                    matches!(
                        s,
                        ManaSymbol::Hybrid(..)
                            | ManaSymbol::MonoHybrid(..)
                            | ManaSymbol::ColorlessHybrid(_)
                            | ManaSymbol::PhyrexianHybrid(..)
                    )
                })
                .count() as i32,
            Value::LongestManaCurve => {
                let curve: std::collections::BTreeSet<u32> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && !c.is_token && !self.is_land_now(c))
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                let (mut best, mut run, mut last) = (0, 0, None);
                for mv in curve {
                    run = if last.is_some_and(|l| l + 1 == mv) { run + 1 } else { 1 };
                    best = best.max(run);
                    last = Some(mv);
                }
                best
            }
            Value::RootUp(v) => f64::from(self.evaluate_value(v, ctx).max(0)).sqrt().ceil() as i32,
            Value::LargestCreatureTypeCount => {
                // Greatest number of the controller's creatures sharing a
                // creature type; changelings count for every type.
                use crate::fxhash::HashMap;
                let mut counts: HashMap<crate::card::CreatureType, i32> = HashMap::default();
                let mut changelings = 0i32;
                for c in self.battlefield.iter().filter(|c| c.controller == ctx.controller) {
                    let Some(cp) = self.computed_permanent(c.id) else { continue };
                    if !cp.card_types().contains(&crate::card::CardType::Creature) {
                        continue;
                    }
                    if cp.keywords().has_kw(&crate::card::Keyword::Changeling) {
                        changelings += 1;
                        continue;
                    }
                    for t in &cp.subtypes().creature_types {
                        *counts.entry(*t).or_default() += 1;
                    }
                }
                counts.values().max().copied().unwrap_or(0) + changelings
            }
            Value::GreatestCardsDrawnThisTurnByAnOpponent => self
                .seats_over_turn(&crate::effect::PlayerRef::EachOpponent, ctx)
                .into_iter()
                .map(|q| self.players[q].cards_drawn_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::DistinctCreatureTypesAmongYourCreatures
            | Value::DistinctCreatureTypesAmongYourNonBorgCreatures
            | Value::DistinctCreatureTypesAmongYourOtherNonBorgCreatures => {
                let skip_borg = !matches!(v, Value::DistinctCreatureTypesAmongYourCreatures);
                let skip = match (v, ctx.trigger_source) {
                    (Value::DistinctCreatureTypesAmongYourOtherNonBorgCreatures, Some(EntityRef::Permanent(id))) => Some(id),
                    _ => None,
                };
                let mut seen: Vec<crate::card::CreatureType> = Vec::new();
                // CR 614.12 — "already control": not a token entering in the
                // same batch.
                for c in self.battlefield.iter().filter(|c| {
                    c.controller == ctx.controller && Some(c.id) != skip && !(skip.is_some() && self.entered_with_token_batch(c))
                }) {
                    let Some(cp) = self.computed_permanent(c.id) else { continue };
                    if !cp.card_types().contains(&crate::card::CardType::Creature)
                        || (skip_borg && cp.is_type(crate::card::CreatureType::Borg))
                    {
                        continue;
                    }
                    // CR 702.73a — every creature type: more than any cap.
                    if cp.keywords().has_kw(&crate::card::Keyword::Changeling) {
                        return 1000;
                    }
                    for t in &cp.subtypes().creature_types {
                        if !seen.contains(t) {
                            seen.push(*t);
                        }
                    }
                }
                seen.len() as i32
            }
            Value::AttachmentsOn { what, filter } => {
                let Some(host) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id())
                else {
                    return 0;
                };
                self.battlefield
                    .iter()
                    .filter(|c| c.attached_to == Some(host))
                    .filter(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                    .count() as i32
            }
            Value::AttachmentsOnDyingSubject { filter } => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .and_then(|host| self.auras_at_death.get(&host))
                .map(|riders| {
                    riders
                        .iter()
                        .filter_map(|(id, _)| self.find_card_anywhere(*id))
                        .filter(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        .count() as i32
                })
                .unwrap_or(0),
            Value::SpellsCastNotFromHandThisTurn(who) => self
                .resolve_player(who, ctx)
                .map(|p| {
                    let pl = &self.players[p];
                    pl.spells_cast_this_game_turn.saturating_sub(pl.spells_cast_from_hand_this_turn) as i32
                })
                .unwrap_or(0),
            Value::AurasYouControlledOnDyingSubject => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .and_then(|host| self.auras_at_death.get(&host))
                // The riders hold what else was attached, too.
                .map(|riders| {
                    let aura = |id: CardId| self.find_card_anywhere(id).is_none_or(|a| !a.definition.is_equipment());
                    riders.iter().filter(|&&(id, c)| c == ctx.controller && aura(id)).count() as i32
                })
                .unwrap_or(0),
            Value::CountersOn { what, kind } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| {
                    let cid = match e {
                        EntityRef::Permanent(c) | EntityRef::Card(c) => c,
                        _ => return None,
                    };
                    // CR 122.2 strips counters on zone change, so a
                    // die-trigger that reads "its +1/+1 counters"
                    // (Ambitious Augmenter's transfer) consults the
                    // leaves-battlefield LKI snapshot (CR 603.10); the
                    // dispatch-time `died_card_snapshots` cache covers
                    // filter evaluation before the trigger resolves.
                    self.battlefield_find(cid)
                        // Covers both the resolving trigger's source and its
                        // dead subject (Sporogenesis' "for each fungus counter
                        // on that creature").
                        .or_else(|| self.lki_snapshot(cid))
                        .or_else(|| self.died_card_snapshots.get(&cid))
                        .or_else(|| self.players.iter().find_map(
                            |p| p.graveyard.iter().find(|c| c.id == cid)))
                        .or_else(|| self.exile.iter().find(|c| c.id == cid))
                        // CR 901.7 — a face-up plane can carry counters.
                        .or_else(|| self.command_card(cid))
                        .map(|c| c.counter_count(*kind))
                        // The spell now resolving is in no zone at all.
                        .or_else(|| self.resolving_spell(cid).map(|s| s.counters.iter().find(|(k, _)| k == kind).map_or(0, |(_, n)| *n)))
                        .map(|n| n.min(i32::MAX as u32) as i32)
                })
                // "The number of [counter] on X" totals across X's entities:
                // single selectors read their one count, fan-outs sum
                // (Reflective Anatomy; locked in by
                // `tests::stx::reflective_anatomy_pumps_target_by_total_counters`).
                // Saturating: a doubling board's counters passed `i32::MAX`.
                .fold(0i32, i32::saturating_add),
            Value::ForetoldCardsOwnedInExile(who) => {
                let seats = self.resolve_players(who, ctx);
                self.exile
                    .iter()
                    .filter(|c| seats.contains(&c.owner) && self.is_foretold(c))
                    .count() as i32
            }
            Value::TotalCountersOn { what } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| {
                    let cid = match e {
                        EntityRef::Permanent(c) | EntityRef::Card(c) => c,
                        _ => return None,
                    };
                    // Same LKI fallback chain as `CountersOn` so a source
                    // sacrificed as a cost (Twitching Doll) or a dead
                    // die-trigger source (Ambitious Augmenter) reads its last
                    // counter total (CR 603.10 / 608.2). Keyword counters
                    // count toward "counters on it" too (CR 122.1).
                    self.battlefield_find(cid)
                        .or_else(|| self.lki_snapshot(cid))
                        .or_else(|| self.died_card_snapshots.get(&cid))
                        .or_else(|| {
                            self.players
                                .iter()
                                .find_map(|p| p.graveyard.iter().find(|c| c.id == cid))
                        })
                        .or_else(|| self.exile.iter().find(|c| c.id == cid))
                        .map(|inst| i32::try_from(inst.total_counters()).unwrap_or(i32::MAX))
                })
                .fold(0i32, i32::saturating_add),
            Value::ExcessDamageDealtThisResolution => self.excess_damage_this_resolution as i32,
            Value::DamageDealtThisResolution => self.damage_dealt_this_resolution as i32,
            Value::FaceDownCreatures => self
                .battlefield
                .iter()
                .filter(|c| c.face_down && self.computed_is_creature(c))
                .count() as i32,
            Value::CounteredSpellManaSpent => self.countered_spell_mana_spent as i32,
            Value::CounteredSpellManaValue => self.countered_spell_mana_value as i32,
            Value::ChosenNumber => self.chosen_number_this_resolution as i32,
            Value::EmergeSacrificedToughness => ctx
                .source
                .and_then(|s| self.emerged_this_turn.iter().find(|(id, ..)| *id == s))
                .map_or(0, |(_, t, _)| *t),
            Value::ChosenNumberOfSource => ctx
                .source
                .and_then(|s| self.source_choices(s))
                .and_then(|c| c.chosen_number)
                .unwrap_or(0) as i32,
            Value::NonlandCardsExiledThisEffect => self.nonland_cards_exiled_this_effect as i32,
            // Saturating: a runaway board (a doubled-again counter count, a
            // huge X) summed past i32 and aborted an audit pod's attack
            // look-ahead (seed 16200250 game 3, `--a dflt`).
            Value::Sum(vs) => vs.iter().map(|v| self.evaluate_value(v, ctx)).fold(0i32, i32::saturating_add),
            Value::Diff(a, b) => self.evaluate_value(a, ctx).saturating_sub(self.evaluate_value(b, ctx)),
            Value::Times(a, b) => self.evaluate_value(a, ctx).saturating_mul(self.evaluate_value(b, ctx)),
            Value::Min(a, b) => self.evaluate_value(a, ctx).min(self.evaluate_value(b, ctx)),
            Value::Max(a, b) => self.evaluate_value(a, ctx).max(self.evaluate_value(b, ctx)),
            Value::NonNeg(v) => self.evaluate_value(v, ctx).max(0),
            Value::HalvedRoundUp(v) => (self.evaluate_value(v, ctx).max(0) + 1) / 2,
            Value::HalvedRoundDown(v) => self.evaluate_value(v, ctx).max(0) / 2,
            Value::IfAtLeast { value, threshold, then, else_ } => {
                if self.evaluate_value(value, ctx) >= *threshold {
                    self.evaluate_value(then, ctx)
                } else {
                    self.evaluate_value(else_, ctx)
                }
            }
            Value::SacrificedPower => self.sacrificed_power.unwrap_or(0),
            Value::Negate(inner) => -self.evaluate_value(inner, ctx),
            Value::CountersRemovedThisEffect => self.counters_removed_this_effect as i32,
            Value::CountersRemovedAsCost => self.counters_removed_as_cost as i32,
            Value::ExiledForCostManaValue => self.exiled_for_cost_mana_value.unwrap_or(0),
            Value::NoncreatureSubtypesInAllGraveyards => {
                fn add<T: std::fmt::Debug>(seen: &mut std::collections::HashSet<String>, of: &[T]) {
                    seen.extend(of.iter().map(|t| format!("{t:?}")));
                }
                let mut seen = std::collections::HashSet::new();
                for c in self.players.iter().flat_map(|p| p.graveyard.iter()) {
                    let s = &c.definition.subtypes;
                    add(&mut seen, &s.land_types);
                    add(&mut seen, &s.artifact_subtypes);
                    add(&mut seen, &s.enchantment_subtypes);
                    add(&mut seen, &s.spell_subtypes);
                    add(&mut seen, &s.planeswalker_subtypes);
                    add(&mut seen, &s.battle_subtypes);
                }
                seen.len() as i32
            }
            Value::CardsNamedLikeSourceInAllGraveyards => {
                let Some(name) = ctx
                    .source
                    .and_then(|id| self.find_card_anywhere(id))
                    .map(|c| c.definition.name)
                    .or(ctx.source_name)
                else {
                    return 0;
                };
                self.graveyard_cards_named(name)
            }
            // The Odyssey Shrine cycle — the *cast spell* is the trigger's
            // subject, so read its name rather than the enchantment's.
            Value::CardsNamedLikeTriggerSpellInAllGraveyards => {
                let Some(name) = ctx
                    .trigger_source
                    .and_then(|e| e.as_card_id())
                    .and_then(|id| self.find_card_anywhere(id).map(|c| c.definition.name))
                    .or_else(|| {
                        ctx.trigger_source.and_then(|e| e.as_card_id()).and_then(|id| {
                            self.stack.iter().find_map(|si| match si {
                                crate::game::StackItem::Spell { card, .. } if card.id == id => {
                                    Some(card.definition.name)
                                }
                                _ => None,
                            })
                        })
                    })
                else {
                    return 0;
                };
                self.graveyard_cards_named(name)
            }
            Value::RevealedForCostPower => self.revealed_for_cost.map_or(0, |(p, _)| i32::from(p)),
            Value::RevealedForCostManaValue => self.revealed_for_cost.map_or(0, |(_, mv)| i32::from(mv)),
            Value::GreatestManaValueAmongPermanents(who) => self
                .resolve_player(who, ctx)
                .map(|p| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == p)
                        .map(|c| self.zone_mana_value(c) as i32)
                        .max()
                        .unwrap_or(0)
                })
                .unwrap_or(0),
            Value::SacrificedTotalPower => self.sacrificed_total_power,
            Value::SacrificedCount => self.sacrificed_count as i32,
            Value::CardTypesAmongCostSacrificed => {
                let mut types: Vec<crate::card::CardType> = Vec::new();
                for id in &self.scratch.cost_sacrificed_batch {
                    let Some(c) = self
                        .died_card_snapshots
                        .get(id)
                        .or_else(|| self.leaves_bf_lki.get(id))
                        .or_else(|| self.find_card_anywhere(*id))
                    else {
                        continue;
                    };
                    for t in &c.definition.card_types {
                        if !types.contains(t) {
                            types.push(t.clone());
                        }
                    }
                }
                types.len() as i32
            }
            Value::CommandersSacrificedThisResolution => self
                .scratch
                .cards_sacrificed_this_resolution
                .iter()
                .filter(|id| self.is_commander(**id))
                .count() as i32,
            Value::SacrificedThisResolutionBy { who, filter } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.scratch
                    .sacrificed_lki_this_resolution
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && crate::game::layers::requirement_matches_card(filter, c, p)
                    })
                    .count() as i32
            }
            Value::TappedForCostPower => self.tapped_for_cost_power.unwrap_or(0),
            Value::ChosenForCostPowerOr(n) => {
                let chosen = ctx.source.and_then(|s| {
                    self.find_card_anywhere(s)
                        .map(|c| c.cost_tapped)
                        .or_else(|| self.resolving_spell(s).map(|r| r.cost_tapped))
                        .flatten()
                });
                let beheld = (ctx.x_value > 0).then_some(ctx.x_value as i32);
                chosen.and_then(|id| self.power_for_tap_cost(id, false)).or(beheld).unwrap_or(*n)
            }
            Value::ChosenForCostPower => ctx
                .source
                .and_then(|s| {
                    self.find_card_anywhere(s)
                        .map(|c| c.cost_tapped)
                        .or_else(|| self.resolving_spell(s).map(|r| r.cost_tapped))
                        .flatten()
                })
                .and_then(|id| self.power_for_tap_cost(id, false))
                .unwrap_or(ctx.x_value as i32),
            Value::TreasureManaSpentToActivate => self.scratch.treasure_mana_spent_to_activate as i32,
            Value::TimesPaidThisEffect => self.scratch.times_paid_this_effect as i32,
            Value::SacrificedToughness => self.sacrificed_toughness.unwrap_or(0),
            Value::SacrificedManaValue => self.sacrificed_mana_value.unwrap_or(0) as i32,
            Value::CardsDiscardedThisEffect => self.cards_discarded_this_resolution as i32,
            Value::CardsDrawnThisEffect => self.cards_drawn_this_resolution as i32,
            Value::EnergyPaidThisEffect => self.energy_paid_this_resolution as i32,
            Value::PermanentsReturnedThisEffect => self.permanents_returned_this_resolution as i32,
            Value::PermanentsTappedThisEffect => self.permanents_tapped_this_resolution as i32,
            Value::CardsRevealedThisEffect => self.cards_revealed_this_resolution as i32,
            Value::SurveilKeptOnTopThisEffect => self.scratch.surveil_kept_top_this_resolution as i32,
            Value::LandCardsRevealedThisEffect => self.scratch.parley_lands_revealed as i32,
            Value::ParleyGreatestManaValue => self.scratch.parley_greatest_mv as i32,
            Value::DiscoveredManaValue => self.scratch.discovered_mana_value as i32,
            Value::LastExiledPower => match self.scratch.exiled_card_ids_this_resolution.last() {
                Some(id) => self
                    .lki_snapshot(*id)
                    .map(|snap| snap.power())
                    .or_else(|| self.off_battlefield_pt(*id, true))
                    .unwrap_or(0),
                None => 0,
            },
            Value::LastExiledManaValue => self
                .scratch.exiled_card_ids_this_resolution
                .last()
                .and_then(|id| self.find_card_anywhere(*id))
                .map(|c| self.zone_mana_value(c) as i32)
                .unwrap_or(0),
            Value::MaxCardsDiscardedThisEffectByAnyPlayer => self
                .scratch.cards_discarded_per_player_this_resolution
                .values()
                .copied()
                .max()
                .unwrap_or(0) as i32,
            Value::NonlandCardsDiscardedThisEffectBy(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.nonland_discarded_this_resolution(p))
                .sum::<u32>() as i32,
            Value::CreatureCardsDiscardedThisEffect => {
                self.creature_cards_discarded_this_resolution as i32
            }
            Value::GreatestDiscardedManaValueThisEffect => {
                self.greatest_discarded_mv_this_resolution as i32
            }
            Value::CardsMilledThisEffectMatching { filter } => self
                .scratch.last_moved_cards
                .iter()
                .filter(|&&cid| {
                    self.milled_card(cid).is_some_and(|(seat, c)| self.evaluate_requirement_on_card(filter, c, seat))
                })
                .count() as i32,
            Value::CreatureCardsMilledThisEffect => self
                .scratch.last_moved_cards
                .iter()
                .filter(|&&cid| self.milled_card(cid).is_some_and(|(_, c)| self.computed_is_creature(c)))
                .count() as i32,
            Value::DistinctManaValuesInExileWithCounter { counter } => {
                let p = ctx.controller;
                let mut mvs: Vec<u32> = self.exile.iter()
                    .filter(|c| c.owner == p
                        && !c.definition.is_land()
                        && c.counter_count(*counter) > 0)
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                mvs.sort_unstable();
                mvs.dedup();
                mvs.len() as i32
            }
            Value::DistinctManaValuesAmongControlledNonland => {
                let p = ctx.controller;
                let mut mvs: Vec<u32> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == p && !self.is_land_now(c))
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                mvs.sort_unstable();
                mvs.dedup();
                mvs.len() as i32
            }
            Value::DistinctManaValuesInGraveyardMatching { who, filter } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut mvs: Vec<u32> = self.players[p]
                    .graveyard
                    .iter()
                    .filter(|c| {
                        self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(c.id),
                            ctx.controller,
                            ctx.source,
                        )
                    })
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                mvs.sort_unstable();
                mvs.dedup();
                mvs.len() as i32
            }
            Value::CommanderCastsFromCommandZone(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.players[p]
                    .commanders
                    .iter()
                    .map(|id| self.commander_cast_count.get(id).copied().unwrap_or(0) as i32)
                    .sum()
            }
            Value::HighestCommanderTax(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let casts = |id| self.commander_cast_count.get(id).copied().unwrap_or(0);
                2 * self.players[p].commanders.iter().map(casts).max().unwrap_or(0) as i32
            }
            Value::CommanderCastsOf(what) => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| match e {
                    EntityRef::Card(id) | EntityRef::Permanent(id) => {
                        self.commander_cast_count.get(&id).copied()
                    }
                    _ => None,
                })
                .map(|n| n as i32)
                .sum(),
            Value::DistinctManaValuesInHand(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut mvs: Vec<u32> = self.players[p].hand.iter().map(|c| self.zone_mana_value(c)).collect();
                mvs.sort_unstable();
                mvs.dedup();
                mvs.len() as i32
            }
            Value::DistinctManaValuesInGraveyard(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut mvs: Vec<u32> = self.players[p]
                    .graveyard
                    .iter()
                    .map(|c| self.zone_mana_value(c))
                    .collect();
                mvs.sort_unstable();
                mvs.dedup();
                mvs.len() as i32
            }
            Value::GreatestPowerControlled { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == p && self.computed_is_creature(c))
                    .filter_map(|c| self.computed_permanent(c.id).map(|cp| cp.power))
                    .max()
                    .unwrap_or(0)
            }
            Value::GreatestPowerControlledLookBack { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let live = self.evaluate_value(&Value::GreatestPowerControlled { who: crate::effect::PlayerRef::Seat(p) }, ctx);
                let dead = self
                    .died_card_snapshots
                    .values()
                    .filter(|c| c.controller == p && self.computed_is_creature(c) && self.battlefield_find(c.id).is_none())
                    .map(|c| c.power())
                    .max()
                    .unwrap_or(0);
                live.max(dead)
            }
            Value::GreatestPowerControlledAndGraveyard => {
                let p = ctx.controller;
                let bf = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == p && self.computed_is_creature(c))
                    .filter_map(|c| self.computed_permanent(c.id).map(|cp| cp.power));
                let gy = self.players[p]
                    .graveyard
                    .iter()
                    .filter(|c| self.computed_is_creature(c))
                    .map(|c| self.pt_here(c, true));
                bf.chain(gy).max().unwrap_or(0)
            }
            Value::PermanentsDestroyedThisResolution => {
                self.permanents_destroyed_this_resolution as i32
            }
            Value::CreaturesDestroyedThisResolutionControlledBy(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.scratch
                    .destroyed_controllers_this_resolution
                    .iter()
                    .filter(|&&(c, creature, _, _)| creature && c == p)
                    .count() as i32
            }
            Value::NontokenCreaturesDestroyedThisResolutionControlledBy(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.scratch
                    .destroyed_controllers_this_resolution
                    .iter()
                    .filter(|&&(c, creature, token, _)| creature && !token && c == p)
                    .count() as i32
            }
            Value::PermanentsDestroyedThisResolutionControlledBy(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                self.scratch.destroyed_controllers_this_resolution.iter().filter(|&&(c, _, _, _)| c == p).count() as i32
            }
            Value::PermanentsDestroyedThisResolutionControlledByOrToken(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let d = &self.scratch.destroyed_controllers_this_resolution;
                d.iter().filter(|&&(c, _, token, _)| token || c == p).count() as i32
            }
            Value::PlayersWithPermanentsDestroyedThisResolution => {
                let d = &self.scratch.destroyed_controllers_this_resolution;
                d.iter().enumerate().filter(|&(i, &(c, ..))| !d[..i].iter().any(|&(e, ..)| e == c)).count() as i32
            }
            Value::NonartifactCreaturesDestroyedThisResolution => self
                .scratch
                .destroyed_controllers_this_resolution
                .iter()
                .filter(|&&(_, creature, _, artifact)| creature && !artifact)
                .count() as i32,
            Value::ConvergedValue => ctx.converged_value as i32,
            Value::DistinctColorsSpent => ctx.mana_spent_by_color.iter().filter(|(_, n)| *n > 0).count() as i32,
            Value::CreaturesThatCombatDamagedAPlayerThisTurn(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut seen: Vec<CardId> = Vec::new();
                for (seat, pl) in self.players.iter().enumerate() {
                    if seat == p {
                        continue;
                    }
                    for &id in pl.creatures_that_combat_damaged_me_this_turn.iter() {
                        let theirs = match self.battlefield_find(id) {
                            Some(c) => c.controller == p,
                            None => self.find_card_owner(id) == Some(p),
                        };
                        if theirs && !seen.contains(&id) {
                            seen.push(id);
                        }
                    }
                }
                seen.len() as i32
            }
            Value::CaveManaSpentToCastSource => ctx.source.map_or(0, |id| {
                let n = self.find_card_anywhere(id).map(|c| c.cast_cave_mana);
                i32::from(n.or_else(|| self.resolving_spell(id).map(|s| s.cast_cave_mana)).unwrap_or(0))
            }),
            Value::DesertManaSpentToCastSource => ctx.source.map_or(0, |id| {
                let n = self.find_card_anywhere(id).map(|c| c.cast_desert_mana);
                i32::from(n.or_else(|| self.resolving_spell(id).map(|s| s.cast_desert_mana)).unwrap_or(0))
            }),
            Value::TreasureManaSpentToCastSource => ctx
                .source
                .and_then(|id| self.find_card_anywhere(id))
                .map_or(0, |c| i32::from(c.cast_treasure_mana)),
            Value::SnowManaSpentToCastSource => ctx.source.map_or(0, |id| {
                let n = self.find_card_anywhere(id).map(|c| c.cast_snow_mana);
                i32::from(n.or_else(|| self.resolving_spell(id).map(|s| s.cast_snow_mana)).unwrap_or(0))
            }),
            Value::CreatureManaSpentToCastTriggerSource => match ctx.trigger_source {
                Some(EntityRef::Card(id) | EntityRef::Permanent(id)) => {
                    self.find_card_anywhere(id).map_or(0, |c| i32::from(c.cast_creature_mana))
                }
                _ => 0,
            },
            Value::ArtifactManaSpentToCastSource => ctx
                .source
                .and_then(|id| self.find_card_anywhere(id))
                .map_or(0, |c| i32::from(c.cast_artifact_mana)),
            Value::CardTypesAmongPermanentsAndGraveyard(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0 };
                let mut kinds: Vec<&crate::card::CardType> = Vec::new();
                let cards = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == p)
                    .chain(self.players[p].graveyard.iter().filter(|c| !c.is_token));
                for c in cards {
                    for t in &c.definition.card_types {
                        if !kinds.contains(&t) {
                            kinds.push(t);
                        }
                    }
                }
                kinds.len() as i32
            }
            Value::TypeLineCountOf(what) => {
                let Some(id) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_card_id()) else {
                    return 0;
                };
                let count = |sup: usize, types: usize, sub: &crate::card::Subtypes| {
                    // Changeling's every-creature-type reads as the listed ones only.
                    sup + types
                        + sub.creature_types.len()
                        + sub.land_types.len()
                        + sub.artifact_subtypes.len()
                        + sub.enchantment_subtypes.len()
                        + sub.spell_subtypes.len()
                        + sub.planeswalker_subtypes.len()
                        + sub.battle_subtypes.len()
                };
                if let Some(cp) = self.computed_permanent(id) {
                    count(cp.supertypes().len(), cp.card_types().len(), cp.subtypes()) as i32
                } else if let Some(c) = self.find_card_anywhere(id) {
                    let d = &c.definition;
                    count(d.supertypes.len(), d.card_types.len(), &d.subtypes) as i32
                } else {
                    0
                }
            }
            Value::CardTypesInGraveyard(who) => self
                .resolve_player(who, ctx)
                .map(|p| self.distinct_card_types_in_graveyard(p) as i32)
                .unwrap_or(0),
            Value::PermanentTypesInGraveyard(who) => self
                .resolve_player(who, ctx)
                .map(|p| self.distinct_permanent_types_in_graveyard(p) as i32)
                .unwrap_or(0),
            Value::CardTypesInAllGraveyards => {
                self.distinct_card_types_in_all_graveyards() as i32
            }
            Value::LastDiscardedCardTypes => self.last_discarded_card_types as i32,
            Value::CardTypesAmong(sel) => self.card_types_among(sel, ctx),
            Value::PlayersIn(who) => self.resolve_players(who, ctx).len() as i32,
            Value::OpponentsControllingAnyOf(sel) => self.opponents_controlling_any_of(sel, ctx),
            Value::CastSpellTargetsMatching(filter) => self.cast_spell_targets_matching(filter, ctx) as i32,
            Value::GreatestSameStoredResult => ctx
                .source
                .and_then(|id| self.battlefield_find(id))
                .map(|c| {
                    let mut best = 0;
                    for face in 1..=20u8 {
                        let n = c.stored_die_results.iter().filter(|r| **r == face).count();
                        best = best.max(n);
                    }
                    best as i32
                })
                .unwrap_or(0),
            // Mana Echoes — "creatures you control that share a creature type
            // with it". Changelings share with everything (CR 702.73a).
            Value::CreaturesSharingTypeWith(subject) => {
                let Some(sid) = self
                    .resolve_selector(subject, ctx)
                    .into_iter()
                    .find_map(|e| e.as_card_id())
                else {
                    return 0;
                };
                let Some(subj) = self.find_card_anywhere(sid) else { return 0 };
                // CR 205.3 — both sides' current types (Arcane Adaptation, a Maskwood Nexus).
                let (wild, types) = self.creature_types_now(subj);
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == ctx.controller && self.computed_is_creature(c))
                    .filter(|c| {
                        let (w, ts) = self.creature_types_now(c);
                        wild || w || ts.iter().any(|t| types.contains(t))
                    })
                    .count() as i32
            }
            Value::LastRevealedManaValue => {
                self.last_revealed_from_hand.map(|(_, mv)| mv).unwrap_or(0) as i32
            }
            Value::CastDiscardedManaValue => ctx
                .source
                .and_then(|s| {
                    // A resolving spell is out of every zone: its snapshot.
                    self.resolving_spell(s)
                        .and_then(|r| r.cast_choices.discarded_mana_value())
                        .or_else(|| self.find_card_anywhere(s).and_then(|c| c.cast_discarded_mana_value))
                })
                .unwrap_or(0) as i32,
            Value::LastDiscardedManaValue => self
                .last_discarded_mana_value
                .or(self.cost_discarded_mana_value)
                // A spell's cast-time discard, read by the permanent it became.
                .or_else(|| ctx.source.and_then(|s| self.find_card_anywhere(s)).and_then(|c| c.cast_discarded_mana_value))
                .unwrap_or(0) as i32,
            Value::CardsDiscardedThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].cards_discarded_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::CardsPutIntoGraveyardFromHandOrLibraryThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| {
                    let pl = &self.players[p];
                    (pl.binned_from_library_this_turn.len() + pl.cards_discarded_this_turn as usize) as i32
                })
                .max()
                .unwrap_or(0),
            Value::CardsPutIntoGraveyardFromLibraryThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].binned_from_library_this_turn.len() as i32)
                .max()
                .unwrap_or(0),
            Value::DistinctManaCostsInGraveyard(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| {
                    let mut costs: Vec<Vec<String>> = self.players[p]
                        .graveyard
                        .iter()
                        .filter(|c| !c.definition.is_land() && !c.definition.cost.symbols.is_empty())
                        .map(|c| {
                            let mut syms: Vec<String> =
                                c.definition.cost.symbols.iter().map(|s| format!("{s:?}")).collect();
                            syms.sort();
                            syms
                        })
                        .collect();
                    costs.sort();
                    costs.dedup();
                    costs.len() as i32
                })
                .max()
                .unwrap_or(0),
            Value::CreatureCardsPutIntoGraveyardThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].creature_cards_to_graveyard_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::CardsPutIntoGraveyardThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].cards_to_graveyard_this_turn as i32)
                .max()
                .unwrap_or(0),
            Value::CardsPutIntoGraveyardNotFromBattlefieldThisTurn(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| {
                    let from_field = &self.deaths.graveyard_from_battlefield_this_turn;
                    self.players[p].graveyard_ids_this_turn.iter().filter(|id| !from_field.contains(id)).count() as i32
                })
                .max()
                .unwrap_or(0),
            Value::SquadCount => ctx
                .source
                .and_then(|s| {
                    let here = self.battlefield_find(s).map(|c| c.squad_count);
                    here.or_else(|| self.resolving_spell(s).map(|c| c.squad_count))
                })
                .map(|n| n as i32)
                .unwrap_or(0),
            // A permanent reads its own stamped count; a resolving spell
            // (Spell Contortion) reads the count threaded onto the context.
            Value::OneIf(pred) => self.evaluate_predicate(pred, ctx) as i32,
            Value::DevouredMatching(filter) => ctx
                .source
                .and_then(|s| self.find_card_anywhere(s))
                .map(|me| {
                    me.devoured
                        .iter()
                        .filter(|c| crate::game::layers::requirement_matches_card(filter, c, ctx.controller))
                        .count() as i32
                })
                .unwrap_or(0),
            Value::SourceCastManaOfColor(color) => {
                let of = |spent: &[(crate::mana::Color, u32)]| {
                    spent.iter().find(|(c, _)| c == color).map_or(0, |(_, n)| *n as i32)
                };
                match ctx.source.and_then(|s| self.find_card_anywhere(s)) {
                    Some(c) => of(&c.cast_mana_spent_by_color),
                    // A resolving spell is out of every zone (Primitive Justice).
                    None => of(&ctx.mana_spent_by_color),
                }
            }
            Value::TimesKicked => ctx
                .source
                .and_then(|s| self.battlefield_find(s))
                .map(|c| c.kick_count as i32)
                .unwrap_or(ctx.kick_count as i32),
            Value::CastSpellTimesKicked => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .and_then(|cid| {
                    self.stack.iter().find_map(|si| match si {
                        StackItem::Spell { card, .. } if card.id == cid => {
                            Some(card.kick_count as i32)
                        }
                        _ => None,
                    })
                })
                .unwrap_or(0),
            Value::CastSpellPipsOf(color) => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .and_then(|cid| self.find_card_anywhere(cid))
                .map(|card| {
                    card.definition
                        .cost
                        .symbols
                        .iter()
                        .filter(|sym| match sym {
                            ManaSymbol::Colored(c)
                            | ManaSymbol::Phyrexian(c)
                            | ManaSymbol::MonoHybrid(_, c)
                            | ManaSymbol::ColorlessHybrid(c) => c == color,
                            ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => a == color || b == color,
                            _ => false,
                        })
                        .count() as i32
                })
                .unwrap_or(0),
            Value::CastSpellManaSpent => {
                // Prefer the stack item's `mana_spent` while the just-cast spell
                // is still on the stack (cast-time trigger evaluation); else the
                // context's `mana_spent` (set by `fire_spell_cast_triggers`, or
                // by the spell's own resolution context).
                if let Some(EntityRef::Card(cid)) = ctx.trigger_source
                    && let Some(ms) = self.stack.iter().find_map(|si| match si {
                        StackItem::Spell { card, mana_spent, .. } if card.id == cid => {
                            Some(*mana_spent as i32)
                        }
                        _ => None,
                    })
                {
                    return ms;
                }
                if ctx.mana_spent > 0 {
                    return ctx.mana_spent as i32;
                }
                // ETB rider reading the cost after the spell left the stack:
                // the value was stamped onto the entered permanent.
                ctx.source
                    .and_then(|s| self.battlefield_find(s))
                    .map(|c| c.cast_mana_spent as i32)
                    .unwrap_or(ctx.mana_spent as i32)
            }
            Value::LoyaltyOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .find_map(|e| match e {
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => self
                        .battlefield_find(cid)
                        .or_else(|| {
                            self.players.iter().find_map(|p| {
                                p.graveyard.iter().find(|c| c.id == cid)
                            })
                        })
                        .or_else(|| self.exile.iter().find(|c| c.id == cid))
                        .map(|c| {
                            c.counter_count(crate::card::CounterType::Loyalty) as i32
                        }),
                    EntityRef::Player(_) => None,
                })
                .unwrap_or(0),
            Value::ManaValueOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .find_map(|e| match e {
                    // CR 202.3e, 608.2h — the spell that set this off, countered
                    // since: as it was on the stack, its X and half with it.
                    EntityRef::Card(cid)
                        if ctx.trigger_source == Some(e)
                            && let Some(StackItem::Spell { card, x_value, .. }) = self.spell_countered_since(cid) =>
                    {
                        Some(Self::spell_mana_value(card, *x_value) as i32)
                    }
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => self
                        .battlefield_find(cid)
                        // CR 608.2h — a target this resolution removed.
                        .or_else(|| self.target_lki(cid))
                        .or_else(|| {
                            self.players.iter().find_map(|p| {
                                p.graveyard
                                    .iter()
                                    .find(|c| c.id == cid)
                                    .or_else(|| p.hand.iter().find(|c| c.id == cid))
                                    .or_else(|| p.library.iter().find(|c| c.id == cid))
                            })
                        })
                        .or_else(|| self.exile.iter().find(|c| c.id == cid))
                        // Walk the stack last so a SpellCast trigger's
                        // filter predicate can read the mana value of the
                        // spell that just went on the stack but hasn't
                        // resolved yet (Up the Beanstalk, Mind's Desire,
                        // etc.).
                        .or_else(|| self.stack.iter().find_map(|si| match si {
                            StackItem::Spell { card, .. } if card.id == cid => Some(&**card),
                            _ => None,
                        }))
                        .or_else(|| self.players.iter().find_map(|p| p.command.iter().find(|c| c.id == cid)))
                        .or_else(|| self.leaves_bf_lki.get(&cid))
                        .map(|c| self.zone_mana_value(c) as i32),
                    EntityRef::Player(_) => None,
                })
                .unwrap_or(0),
            Value::TotalManaValueOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| match e {
                    // Any zone: a graveyard/exile card has a mana value too
                    // (Necropolis reads the card it exiled as a cost).
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => {
                        self.find_card_anywhere(cid).map(|c| self.zone_mana_value(c) as i32)
                    }
                    EntityRef::Player(_) => None,
                })
                .sum(),
            Value::HighestManaValueAmong(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| match e {
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => {
                        self.battlefield_find(cid)
                            .or_else(|| self.find_card_anywhere(cid))
                            .map(|c| self.zone_mana_value(c) as i32)
                    }
                    EntityRef::Player(_) => None,
                })
                .max()
                .unwrap_or(0),
            // ⚠ NOT `commander_identity_colors`: it answers "any colour" for a
            // seat with no commander (so `AnyColorInCommanderIdentity` fixing
            // stays fixing in a cube), and as a COST that reads as five — War
            // Room outside Commander would charge five life. CR 903.4 counts an
            // absent commander's identity as zero, which is what the raw
            // `commander_identity_set` answers; shared with Commander's Plate so
            // the two can't drift.
            Value::GreatestCommanderManaValue(who) => self
                .resolve_players(who, ctx)
                .first()
                .map_or(0, |&seat| self.greatest_commander_mana_value(seat) as i32),
            Value::GreatestCommanderManaValueInPlayOrCommandZone(who) => self
                .resolve_players(who, ctx)
                .first()
                .map_or(0, |&seat| self.greatest_commander_mana_value_in_play_or_command_zone(seat) as i32),
            Value::CommandersColorIdentityCount(who) => self
                .resolve_players(who, ctx)
                .first()
                .map(|&seat| {
                    let set = self.commander_identity_set(seat);
                    crate::mana::Color::ALL.iter().filter(|c| set.contains(**c)).count() as i32
                })
                .unwrap_or(0),
            // Every zone, the stack included: "each of that spell's colors"
            // reads a spell mid-cast (Ancient Cornucopia).
            Value::ManaSymbolsIn { what, color } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| e.as_permanent_id().or(e.as_card_id()))
                .map(|cid| {
                    self.find_card_anywhere(cid)
                        .or_else(|| self.scratch.sacrificed_token_lki.as_deref().filter(|c| c.id == cid))
                        .map_or(0, |c| c.definition.cost.pips_of(*color) as i32)
                })
                .sum(),
            Value::ColorCountOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .find_map(|e| match e {
                    // CR 105.2 — a permanent's current colours (an animation's
                    // colour, Painter's Servant), a card's printed ones.
                    EntityRef::Permanent(cid) | EntityRef::Card(cid)
                        if self.battlefield.find_by_id(cid).is_some() && self.card_color_change_unscoped() =>
                    {
                        Some(self.card_colors_anywhere(cid).len() as i32)
                    }
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => self
                        .find_card_anywhere(cid)
                        .or_else(|| self.scratch.sacrificed_token_lki.as_deref().filter(|c| c.id == cid))
                        .map(|c| self.colors_here(c).len() as i32),
                    EntityRef::Player(_) => None,
                })
                .unwrap_or(0),
            Value::NotedCreatureTypesOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| e.as_permanent_id().and_then(|id| self.battlefield_find(id)))
                .map(|c| c.noted_creature_types.len() as i32)
                .sum(),
            Value::ColorsAmongYoursAndSpellsCastThisTurn => {
                let seat = ctx.controller;
                let mut set = crate::mana::ColorSet::default();
                let recolored = self.card_color_change_unscoped();
                for c in self.battlefield.iter().filter(|c| c.controller == seat) {
                    for col in self.colors_now(c, recolored) {
                        set.insert(col);
                    }
                }
                if let Some(p) = self.players.get(seat) {
                    for cast in p.spell_casts_this_turn.iter() {
                        set = set.union(cast.colors);
                    }
                }
                set.len() as i32
            }
            Value::CardTypesAmongSpellsCastThisTurn => {
                let mut set = crate::card::CardTypeSet::empty();
                for cast in self.players.get(ctx.controller).into_iter().flat_map(|p| p.spell_casts_this_turn.iter()) {
                    for t in cast.card_types.iter() {
                        set.insert(&t);
                    }
                }
                set.iter().count() as i32
            }
            Value::DistinctColorsAmong(s) => {
                let mut seen: crate::fxhash::HashSet<crate::mana::Color> =
                    crate::fxhash::HashSet::default();
                for ent in self.resolve_selector(s, ctx) {
                    if let Some(cid) = ent.as_permanent_id()
                        && let Some(c) = self.battlefield_find(cid)
                    {
                        // CR 105.2 — current colours when anything recolours.
                        if self.card_color_change_unscoped() {
                            seen.extend(self.card_colors_anywhere(cid));
                        } else {
                            seen.extend(c.definition.printed_colors());
                        }
                    }
                }
                seen.len() as i32
            }
            Value::DistinctPlaneswalkerTypesAmong(s) => {
                let mut seen: Vec<crate::card::PlaneswalkerSubtype> = Vec::new();
                for ent in self.resolve_selector(s, ctx) {
                    if let Some(cid) = ent.as_permanent_id()
                        && let Some(c) = self.battlefield_find(cid)
                    {
                        for t in &c.definition.subtypes.planeswalker_subtypes {
                            if !seen.contains(t) {
                                seen.push(*t);
                            }
                        }
                    }
                }
                seen.len() as i32
            }
            Value::DistinctTypesInTopOfLibrary { who, count } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0; };
                let n = self.evaluate_value(count, ctx).max(0) as usize;
                let mut seen: crate::fxhash::HashSet<CardType> =
                    crate::fxhash::HashSet::default();
                for card in self.players[p].library.iter().take(n) {
                    for t in &card.definition.card_types {
                        seen.insert(t.clone());
                    }
                }
                seen.len() as i32
            }
            Value::CardsInExileOwnedMatching { who, filter } => {
                let seats = self.resolve_players(who, ctx);
                let ids: Vec<CardId> =
                    self.exile.iter().filter(|c| !c.is_token && seats.contains(&c.owner)).map(|c| c.id).collect();
                ids.into_iter()
                    .filter(|id| {
                        self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(*id),
                            ctx.controller,
                            ctx.source,
                        )
                    })
                    .count() as i32
            }
            Value::CardsInGraveyardMatching { who, filter } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0; };
                let ids: Vec<CardId> =
                    self.players[p].graveyard.iter().filter(|c| !c.is_token).map(|c| c.id).collect();
                ids.into_iter()
                    .filter(|id| {
                        self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(*id),
                            ctx.controller,
                            ctx.source,
                        )
                    })
                    .count() as i32
            }
            // "A creature card with flying is in a graveyard" (Cairn Wanderer)
            // reads the cards as they are in the graveyard (CR 400.7), not a
            // death snapshot of what they were on the battlefield. Reading the
            // snapshot also made the count change when the snapshots were
            // cleared, an input the state-level gather memo does not witness
            // (a strict six-seat pod, seed 23033).
            Value::CardsInAllGraveyardsMatching { filter } => self
                .players
                .iter()
                .flat_map(|p| p.graveyard.iter())
                .filter(|c| !c.is_token && self.evaluate_requirement_on_card(filter, c, ctx.controller))
                .count() as i32,
            Value::CardsInOpponentsGraveyardsMatching { filter } => {
                let ids: Vec<CardId> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !self.same_team(*i, ctx.controller))
                    .flat_map(|(_, p)| p.graveyard.iter())
                    .filter(|c| !c.is_token)
                    .map(|c| c.id)
                    .collect();
                ids.into_iter()
                    .filter(|id| {
                        self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(*id),
                            ctx.controller,
                            ctx.source,
                        )
                    })
                    .count() as i32
            }
            Value::CardsInHandMatching { who, filter } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0; };
                // "Cards with the same name as that permanent" (The End):
                // concretize against the first target's name, as Pack Hunt's
                // search does.
                let named;
                let filter = if filter.mentions_target_name() {
                    let target_name = ctx.targets.iter().find_map(|t| match t {
                        crate::game::Target::Permanent(id) => self.find_card_anywhere(*id).map(|c| c.definition.name),
                        _ => None,
                    });
                    named = filter.resolve_target_name(target_name);
                    &named
                } else {
                    filter
                };
                let ids: Vec<CardId> = self.players[p].hand.iter().map(|c| c.id).collect();
                ids.into_iter()
                    .filter(|id| {
                        self.evaluate_requirement_static(
                            filter,
                            &crate::game::Target::Permanent(*id),
                            ctx.controller,
                            ctx.source,
                        )
                    })
                    .count() as i32
            }
            Value::DistinctTypesInGraveyard { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return 0; };
                let mut seen: crate::fxhash::HashSet<CardType> =
                    crate::fxhash::HashSet::default();
                for card in &self.players[p].graveyard {
                    for t in &card.definition.card_types {
                        seen.insert(t.clone());
                    }
                }
                seen.len() as i32
            }
            Value::DistinctCardTypesExiledWith => {
                let Some(src) = ctx.source else { return 0; };
                let mut seen: crate::fxhash::HashSet<CardType> =
                    crate::fxhash::HashSet::default();
                for card in self.exile.iter().filter(|c| c.exiled_with == Some(src)) {
                    for t in &card.definition.card_types {
                        seen.insert(t.clone());
                    }
                }
                seen.len() as i32
            }
            Value::DistinctManaValuesExiledWith => {
                let Some(src) = ctx.source else { return 0 };
                let mut seen: crate::fxhash::HashSet<u32> = crate::fxhash::HashSet::default();
                for card in self.exile.iter().filter(|c| c.exiled_with == Some(src)) {
                    seen.insert(self.zone_mana_value(card));
                }
                seen.len() as i32
            }
            Value::CardsExiledWithSourceMatching(filter) => {
                let Some(src) = ctx.source else { return 0 };
                self.exile
                    .iter()
                    .filter(|c| c.exiled_with == Some(src))
                    .filter(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                    .count() as i32
            }
            Value::UntappedLandsActivePlayerHadAtTurnStart => i32::from(self.untapped_lands_at_turn_start),
            Value::CardsExiledWithSourceCount => {
                let Some(src) = ctx.source else { return 0; };
                self.exile.iter().filter(|c| c.exiled_with == Some(src)).count() as i32
            }
            Value::CardsDrawnThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].cards_drawn_this_turn as i32)
                .unwrap_or(0),
            Value::FoodsSacrificedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map_or(0, |p| self.players[p].foods_sacrificed_this_turn as i32),
            Value::CreatureTypesInPlay => {
                let mut seen: Vec<crate::card::CreatureType> = Vec::new();
                for c in self.battlefield.iter().filter(|c| self.computed_is_creature(c)) {
                    let Some(cp) = self.computed_permanent(c.id) else { continue };
                    if !cp.keywords().has_kw(&crate::card::Keyword::Changeling) {
                        seen.extend(cp.subtypes().creature_types.iter().filter(|t| !seen.contains(t)).copied().collect::<Vec<_>>());
                    }
                }
                seen.len() as i32
            }
            Value::CluesSacrificedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].clues_sacrificed_this_turn as i32)
                .unwrap_or(0),
            Value::CardsDrawnThisTurnByOpponents => self
                .living_seats()
                .filter(|&q| q != ctx.controller && !self.same_team(q, ctx.controller))
                .map(|q| self.players[q].cards_drawn_this_turn as i32)
                .sum(),
            Value::CardsDrawnThisStep(p) => self
                .resolve_player(p, ctx)
                .map(|p| {
                    let me = &self.players[p];
                    // Asked of the card that was drawn, the first is the first however many came with it.
                    let first = me.first_drawn_this_step.is_some_and(|id| ctx.trigger_source == Some(EntityRef::Card(id)));
                    if first { me.cards_drawn_this_step.min(1) as i32 } else { me.cards_drawn_this_step as i32 }
                })
                .unwrap_or(0),
            Value::LandsPlayedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].lands_played_this_turn as i32)
                .unwrap_or(0),
            Value::LandsEnteredThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].lands_entered_this_turn as i32)
                .unwrap_or(0),
            Value::ArtifactsEnteredThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].artifacts_entered_this_turn as i32)
                .unwrap_or(0),
            Value::TokensCreatedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].tokens_created_this_turn as i32)
                .unwrap_or(0),
            Value::TreasuresCreatedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].treasures_created_this_turn as i32)
                .unwrap_or(0),
            Value::CardsCycledThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].cards_cycled_this_turn as i32)
                .unwrap_or(0),
            Value::MountsVehiclesEnteredThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].mounts_vehicles_entered_this_turn as i32)
                .unwrap_or(0),
            Value::EquipmentSpacecraftEnteredThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].equipment_spacecraft_entered_this_turn as i32)
                .unwrap_or(0),
            // Geralf, the Fleshwright — count this turn's arrivals of a type,
            // excluding the trigger's own subject. The entrant may have left,
            // so look it up anywhere rather than on the battlefield.
            Value::OtherCreaturesOfTypeEnteredThisTurn(ct) => {
                let subject = ctx.trigger_source.and_then(|e| e.as_permanent_id());
                self.players[ctx.controller]
                    .creatures_entered_this_turn
                    .iter()
                    .filter(|id| Some(**id) != subject)
                    .filter(|id| {
                        // On the battlefield, its current types (CR 205.3).
                        if self.battlefield.find_by_id(**id).is_some() {
                            return self.permanent_has_creature_type(**id, *ct);
                        }
                        self.this_turns_card(**id).is_some_and(|c| self.card_off_battlefield_has_creature_type(c, *ct))
                    })
                    .count() as i32
            }
            // A token that left has ceased to exist and is not found; one still
            // here is a token. Either way it is not counted.
            Value::LastRollFaceCount(face) => {
                self.last_roll_naturals.iter().filter(|f| **f == *face).count() as i32
            }
            Value::LastRollDice => self.last_roll_naturals.len() as i32,
            Value::WordsInNameOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| self.entity_name(e))
                .map(|name| super::names::words(name) as i32)
                .sum(),
            Value::MostWordsInNameAmong(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| self.entity_name(e))
                .map(|name| super::names::words(name) as i32)
                .max()
                .unwrap_or(0),
            Value::UniqueVowelsInNameOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| self.entity_name(e))
                .map(|name| crate::sticker::unique_vowels(name) as i32)
                .sum(),
            Value::PickedLettersInNameOf(s) => self
                .resolve_selector(s, ctx)
                .into_iter()
                .filter_map(|e| self.entity_name(e))
                .map(|name| super::names::letters(name, self.last_die_roll) as i32)
                .sum(),
            Value::ChosenLetterInNameOf(s) => {
                let Some(letter) = ctx.source.and_then(|id| self.source_choices(id)).and_then(|c| c.chosen_number) else { return 0 };
                self.resolve_selector(s, ctx)
                    .into_iter()
                    .filter_map(|e| self.entity_name(e))
                    .map(|name| super::names::letters(name, letter as u8 + 1) as i32)
                    .sum()
            }
            Value::LastRollSpread => {
                let faces = &self.last_roll_naturals;
                i32::from(faces.iter().max().copied().unwrap_or(0)) - i32::from(faces.iter().min().copied().unwrap_or(0))
            }
            Value::LastRollDistinctResults => {
                let mut faces = self.last_roll_naturals.clone();
                faces.sort_unstable();
                faces.dedup();
                faces.len() as i32
            }
            Value::CreaturesEnteredThisTurn(p) => {
                let Some(seat) = self.resolve_player(p, ctx) else { return 0 };
                self.players[seat].creatures_entered_this_turn.len() as i32
            }
            Value::NontokenCreaturesEnteredThisTurn(p) => {
                let Some(seat) = self.resolve_player(p, ctx) else { return 0 };
                self.players[seat]
                    .creatures_entered_this_turn
                    .iter()
                    .filter(|id| self.find_card_anywhere(**id).is_some_and(|c| !c.is_token))
                    .count() as i32
            }
            // Selvala, Eager Trailblazer — distinct computed powers.
            Value::DistinctPowersAmongCreaturesControlled(p) => {
                let Some(seat) = self.resolve_player(p, ctx) else { return 0 };
                self.distinct_creature_powers(seat, usize::MAX) as i32
            }
            Value::ContractCountersOf(p) => {
                self.resolve_player(p, ctx).map_or(0, |p| self.players[p].contracts.len() as i32)
            }
            Value::PoisonCountersOf(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.effective_poison(p) as i32)
                .unwrap_or(0),
            Value::BasePowerOf(what) => self
                .resolve_selector(what, ctx)
                .into_iter()
                .find_map(|e| e.as_card_id())
                .and_then(|id| self.last_known_base_power(id))
                .unwrap_or(0),
            Value::RadCountersAmong(who) => self
                .resolve_players(who, ctx)
                .iter()
                .map(|&p| self.players[p].rad_counters as i32)
                .sum(),
            Value::CountersAmongPlayers => self
                .players
                .iter()
                .filter(|p| !p.eliminated)
                .map(|p| p.counter_total() as i32)
                .sum(),
            // CR 810.10a — a team's are counted once.
            Value::PoisonCountersAmong(who) => {
                let seats = self.resolve_players(who, ctx);
                let first = |i: usize, p: usize| !self.pool_mates(p).any(|q| seats[..i].contains(&q));
                seats.iter().enumerate().filter(|&(i, &p)| first(i, p)).map(|(_, &p)| self.effective_poison(p) as i32).sum()
            }
            Value::PlayersWithPoisonAtLeast { who, at_least } => self
                .resolve_players(who, ctx)
                .iter()
                .filter(|&&p| self.effective_poison(p) >= *at_least)
                .count() as i32,
            Value::PlayersWhoLostLifeThisTurn => {
                self.players.iter().filter(|p| p.is_alive() && p.lost_life_this_turn).count() as i32
            }
            // One who has left the game since still counts (Teysa, Opulent Oligarch).
            Value::OpponentsWhoLostLifeThisTurn => self
                .seats_over_turn(&crate::effect::PlayerRef::EachOpponent, ctx)
                .into_iter()
                .filter(|p| self.players[*p].lost_life_this_turn)
                .count() as i32,
            Value::OpponentsDealtDamageThisTurn => self
                .opponents_of(ctx.controller)
                .into_iter()
                .filter(|p| self.players[*p].was_dealt_damage_this_turn)
                .count() as i32,
            Value::MulticoloredSpellsCastThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].multicolored_spells_cast_this_turn as i32)
                .unwrap_or(0),
            Value::CreaturesShorterThanSource => {
                let height = |c: &crate::card::CardInstance| self.effective_toughness(c).saturating_add(c.definition.cost.cmc() as i32);
                let Some(me) = ctx.source.and_then(|s| self.battlefield_find(s)).map(height) else { return 0 };
                self.battlefield.iter().filter(|c| self.computed_is_creature(c) && height(c) < me).count() as i32
            }
            Value::GraveyardSizeBeforeDeaths(p) => {
                let Some(p) = self.resolve_player(p, ctx) else { return 0 };
                let landed = |c: &&CardInstance| {
                    c.owner == p && !c.is_token && self.players[p].graveyard.iter().any(|g| g.id == c.id)
                };
                self.players[p].graveyard_card_count() as i32
                    - self.died_card_snapshots.values().filter(landed).count() as i32
            }
            Value::TotalToxicOf(what) => {
                self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id()).map_or(0, |id| self.total_toxic(id))
            }
            Value::GreatestToxicAmongControlled(p) => {
                let Some(p) = self.resolve_player(p, ctx) else { return 0 };
                self.compute_battlefield()
                    .iter()
                    .filter(|c| c.controller == p)
                    .map(|c| {
                        c.keywords()
                            .iter()
                            .map(|k| match k {
                                crate::card::Keyword::Toxic(n) => *n as i32,
                                _ => 0,
                            })
                            .sum::<i32>()
                    })
                    .max()
                    .unwrap_or(0)
            }
            Value::CreaturesDiedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].creatures_died_this_turn as i32)
                .unwrap_or(0),
            Value::CreaturesLeftBattlefieldThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].creatures_left_battlefield_count as i32)
                .unwrap_or(0),
            // Summed over a many-player ref (The Balrog, Durin's Bane's "each
            // permanent sacrificed this turn" reads `EachPlayer`).
            Value::PermanentsSacrificedThisTurn(p) => self
                .resolve_players(p, ctx)
                .into_iter()
                .map(|p| self.players[p].permanents_sacrificed_this_turn as i32)
                .sum(),
            Value::ArtifactsOrCreaturesSacrificedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].artifacts_or_creatures_sacrificed_this_turn as i32)
                .unwrap_or(0),
            Value::CardTypesSacrificedThisTurn(p) => self
                .resolve_player(p, ctx)
                .map(|p| self.players[p].sacrificed_card_types_this_turn.count_ones() as i32)
                .unwrap_or(0),
            Value::CreaturesDiedThisTurnTotal => self
                .players
                .iter()
                .map(|p| p.creatures_died_this_turn as i32)
                .sum(),
            Value::ControllerCreaturesDiedThisTurn => {
                self.players[ctx.controller].creatures_died_this_turn as i32
            }
            Value::ZuberasDiedThisTurnTotal => self
                .players
                .iter()
                .map(|p| p.zuberas_died_this_turn as i32)
                .sum(),
            Value::LifeAtTurnStart(p) => {
                self.resolve_player(p, ctx).map(|p| self.players[p].life_at_turn_start).unwrap_or(0)
            }
            // CR 800.4a — a player who left the game isn't "among all players".
            Value::LowestLifeTotal => self
                .players
                .iter()
                .filter(|p| p.is_alive())
                .map(|p| p.life)
                .min()
                .unwrap_or(0),
            Value::LowestOpponentLife => self
                .opponents_of(ctx.controller)
                .into_iter()
                .map(|q| self.players[q].life)
                .min()
                .unwrap_or(0),
            Value::MostControlledByAnOpponent(filter) => self
                .opponents_of(ctx.controller)
                .into_iter()
                .map(|q| {
                    self.battlefield
                        .iter()
                        .filter(|c| {
                            c.controller == q
                                && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), q, ctx.source)
                        })
                        .count() as i32
                })
                .max()
                .unwrap_or(0),
            Value::HighestLifeTotal => self
                .players
                .iter()
                .filter(|p| p.is_alive())
                .map(|p| p.life)
                .max()
                .unwrap_or(0),
            Value::Pow2(inner) => {
                let exp = self.evaluate_value(inner, ctx).clamp(0, 30);
                1i32.checked_shl(exp as u32).unwrap_or(i32::MAX)
            }
            Value::StartingLifeTotal => self.players[ctx.controller].starting_life,
            Value::HalfDown(inner) => self.evaluate_value(inner, ctx) / 2,
            Value::DivDown(inner, by) => {
                if *by == 0 { 0 } else { self.evaluate_value(inner, ctx) / *by as i32 }
            }
            Value::DivDownBy(a, b) => {
                let by = self.evaluate_value(b, ctx);
                if by <= 0 { 0 } else { self.evaluate_value(a, ctx) / by }
            }
            Value::PermanentCountControlledBy(p) => self
                .resolve_player(p, ctx)
                .map(|seat| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == seat)
                        .count() as i32
                })
                .unwrap_or(0),
            Value::PermanentCountControlledByMatching(p, filter) => {
                self.permanent_count_controlled_by_matching(p, filter, ctx, usize::MAX)
            }
            Value::PlayerCount => self.alive_count() as i32,
            Value::CreatureCountControlledBy(p) => self
                .resolve_player(p, ctx)
                .map(|seat| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == seat && self.computed_is_creature(c))
                        .count() as i32
                })
                .unwrap_or(0),
            Value::MostCountersOnOneOfYours => {
                self.battlefield.iter().filter(|c| c.controller == ctx.controller).map(|c| c.counter_sum() as i32).max().unwrap_or(0)
            }
            Value::PlanarDieRollsThisTurn => self.players.iter().map(|p| p.planar_die_rolls_this_turn as i32).sum(),
            Value::GreatestSharedCreatureTypeCount => {
                self.greatest_shared_type_count(ctx.controller) as i32
            }
            Value::TimesDescendedThisTurn => self
                .players
                .get(ctx.controller)
                .map(|pl| pl.descend_count_this_turn as i32)
                .unwrap_or(0),
            Value::NonbasicLandCountControlledBy(p) => self
                .resolve_player(p, ctx)
                .map(|seat| {
                    self.battlefield
                        .iter()
                        .filter(|c| {
                            c.controller == seat
                                && self.is_land_now(c)
                                && !c.definition.is_basic()
                        })
                        .count() as i32
                })
                .unwrap_or(0),
            Value::SnowPermanentCountControlledBy(p) => self
                .resolve_player(p, ctx)
                .map(|seat| {
                    self.battlefield
                        .iter()
                        .filter(|c| {
                            c.controller == seat
                                && self.computed_permanent(c.id).map_or(c.definition.is_snow(), |cp| {
                                    cp.supertypes().contains(&crate::card::Supertype::Snow)
                                })
                        })
                        .count() as i32
                })
                .unwrap_or(0),
            Value::DomainCount(p) => self
                .resolve_player(p, ctx)
                .map(|seat| self.domain_count(seat) as i32)
                .unwrap_or(0),
            Value::SameNamedInAllGraveyards => {
                let Some(name) = ctx.source_name.filter(|n| !n.is_empty()) else { return 0 };
                self.players
                    .iter()
                    .flat_map(|p| p.graveyard.iter())
                    .filter(|c| !c.is_token && c.definition.name == name)
                    .count() as i32
            }
            Value::SpellsCastFromOutsideDeck(who) => self
                .resolve_players(who, ctx)
                .into_iter()
                .map(|p| self.players[p].spells_cast_from_outside_deck as i32)
                .sum(),
            Value::SourceIntensity => ctx.source.map_or(0, |s| self.intensity_of(s) as i32),
            Value::TimesSourceAttackedThisGame => ctx
                .source
                .and_then(|s| self.battlefield_find(s))
                .map_or(0, |c| i32::from(c.times_attacked_this_game)),
            Value::IntensityOf(what) => self.selected_cards(what, ctx).first().map_or(0, |&id| self.intensity_of(id) as i32),
            Value::NoncreatureSpellsSinceLastTurn(who) => self.resolve_player(who, ctx).map_or(0, |p| {
                let pl = &self.players[p];
                let mark = pl.noncreature_spells_at_turns[usize::from(!self.on_active_team(p))];
                (pl.noncreature_spells_cast_this_game - mark) as i32
            }),
            Value::LifeGainedThisGame(who) => {
                self.resolve_player(who, ctx).map_or(0, |p| self.players[p].life_gained_this_game as i32)
            }
            Value::TurnsBegunSinceForetold => ctx
                .source
                .filter(|id| self.foretold_casts_this_turn.contains(id))
                .and_then(|id| self.find_card_anywhere(id).or_else(|| self.stack_spell_card(id)))
                .map_or(0, |c| self.turns_begun_by(c.owner).saturating_sub(c.foretold_at) as i32),
            Value::StartingDeckSizeOf(who) => {
                self.resolve_player(who, ctx).map_or(0, |p| self.players[p].starting_deck_size as i32)
            }
            Value::RememberedAmountOfSource => {
                let Some(src) = ctx.source else { return 0 };
                self.find_card_anywhere(src)
                    .or_else(|| self.died_card_snapshots.get(&src))
                    .and_then(|c| c.remembered_amount)
                    .unwrap_or(0)
            }
            Value::IfPred { pred, then, else_ } => {
                if self.evaluate_predicate(pred, ctx) {
                    self.evaluate_value(then, ctx)
                } else {
                    self.evaluate_value(else_, ctx)
                }
            }
        }
    }

    /// CR 702.43 — distinct basic land types among lands `seat` controls (0–5).
    pub(crate) fn domain_count(&self, seat: usize) -> usize {
        use crate::card::LandType::*;
        [Plains, Island, Swamp, Mountain, Forest]
            .into_iter()
            .filter(|lt| {
                self.battlefield.iter().any(|c| {
                    c.controller == seat
                        && self.is_land_now(c)
                        && self.permanent_has_land_type(c, *lt)
                })
            })
            .count()
    }

    /// The colours of the object in target slot `slot`, wherever it
    /// currently is (battlefield, stack, or a terminal zone). `None` when the
    /// slot is empty or holds a player.
    fn target_colors(&self, ctx: &EffectContext, slot: u8) -> Option<Vec<crate::mana::Color>> {
        let Some(crate::game::types::Target::Permanent(cid)) = ctx.targets.get(slot as usize)
        else {
            return None;
        };
        self.find_card_anywhere(*cid)
            .or_else(|| {
                self.stack.iter().find_map(|si| match si {
                    crate::game::types::StackItem::Spell { card, .. } if card.id == *cid => {
                        Some(&**card)
                    }
                    _ => None,
                })
            })
            .map(|c| self.colors_here(c))
    }

    /// Distinct computed powers among `seat`'s creatures, counted up to `cap`
    /// (coven asks for 3). Stops at the cap: coven is read inside the gather of
    /// a coven-gated static, so a full walk there is per-permanent board² work
    /// (Loot pod seed 0xad8: over an hour in debug).
    pub(crate) fn distinct_creature_powers(&self, seat: usize, cap: usize) -> usize {
        let mut seen: smallvec::SmallVec<[i32; 8]> = smallvec::SmallVec::new();
        for c in self.battlefield.iter() {
            if seen.len() >= cap {
                break;
            }
            if c.controller != seat || !self.computed_is_creature(c) {
                continue;
            }
            if let Some(cp) = self.computed_permanent_on(c)
                && !seen.contains(&cp.power)
            {
                seen.push(cp.power);
            }
        }
        seen.len()
    }

    /// A trigger's target prompt text. "X — or Y instead if …" triggers
    /// (Desperate Futurescribe) describe the branch their condition picks
    /// now; `effect_short_text` alone always read the `then` branch, so the
    /// prompt promised a +1/+1 counter on a turn with no scry or surveil
    /// (bug fix 2026-12-03). The condition is re-checked at resolution; a
    /// condition that reads the not-yet-chosen target names both branches.
    pub(crate) fn trigger_prompt_text(&self, pending: &crate::game::types::PendingTriggerPush) -> String {
        let ctx = EffectContext::for_trigger(pending.source, pending.controller, None, pending.mode.unwrap_or(0));
        let mut e = &pending.effect;
        while let crate::effect::Effect::If { cond, then, else_ } = e {
            if format!("{cond:?}").contains("Target") {
                let (a, b) = (then.effect_short_text(), else_.effect_short_text());
                return match (a.is_empty(), b.is_empty()) {
                    (false, false) if a != b => format!("{a} — or {b}"),
                    (true, _) => b,
                    _ => a,
                };
            }
            e = if self.evaluate_predicate(cond, &ctx) { then } else { else_ };
        }
        let s = e.effect_short_text();
        if s.trim().is_empty() { pending.effect.prompt_text() } else { s }
    }

    /// Declared attackers `who` controls matching `filter` — "whenever you
    /// attack with one or more …", and its "that many" fixed at trigger time.
    pub(crate) fn attackers_matching_count(
        &self,
        who: &crate::effect::PlayerRef,
        filter: &crate::card::SelectionRequirement,
        ctx: &EffectContext,
    ) -> u32 {
        let Some(p) = self.resolve_player(who, ctx) else { return 0 };
        self.attacking
            .iter()
            .filter(|a| {
                self.battlefield_find(a.attacker).is_some_and(|c| c.controller == p)
                    && self.evaluate_requirement_static(filter, &Target::Permanent(a.attacker), ctx.controller, ctx.source)
            })
            .count() as u32
    }

    pub fn evaluate_predicate(&self, p: &Predicate, ctx: &EffectContext) -> bool {
        match p {
            Predicate::True => true,
            Predicate::False => false,
            Predicate::Not(q) => !self.evaluate_predicate(q, ctx),
            Predicate::All(qs) => qs.iter().all(|q| self.evaluate_predicate(q, ctx)),
            Predicate::Any(qs) => qs.iter().any(|q| self.evaluate_predicate(q, ctx)),
            Predicate::SelectorExists(s) => !self.resolve_selector(s, ctx).is_empty(),
            Predicate::YouDiscardedGreatestManaValueThisEffect => {
                let (mut mine, mut theirs): (Option<u32>, u32) = (None, 0);
                for id in self.scratch.discarded_card_ids_this_resolution.iter() {
                    let Some(c) = self.find_card_anywhere(*id) else { continue };
                    let mv = self.zone_mana_value(c);
                    if c.owner == ctx.controller {
                        mine = Some(mine.map_or(mv, |m| m.max(mv)));
                    } else {
                        theirs = theirs.max(mv);
                    }
                }
                mine.is_some_and(|m| m >= theirs)
            }
            Predicate::SelectorCountAtLeast { sel, n } => {
                self.resolve_selector(sel, ctx).len() as i32 >= self.evaluate_value(n, ctx)
            }
            Predicate::OpponentDealtNoncombatDamageLastTurn => {
                self.opponents_of(ctx.controller).iter().any(|&o| self.players[o].dealt_noncombat_damage_last_turn)
            }
            Predicate::TwoShareACardType(sel) => {
                let types: Vec<Vec<crate::card::CardType>> = self
                    .resolve_selector(sel, ctx)
                    .into_iter()
                    .filter_map(|e| e.as_card_id())
                    .filter_map(|id| self.find_card_anywhere(id))
                    .map(|c| c.definition.card_types.to_vec())
                    .collect();
                types.iter().enumerate().any(|(i, a)| types[i + 1..].iter().any(|b| a.iter().any(|t| b.contains(t))))
            }
            Predicate::DiscardedSharesCardTypeWith { who, with } => {
                let (Some(a), Some(b)) = (self.resolve_player(who, ctx), self.resolve_player(with, ctx)) else {
                    return false;
                };
                let types_of = |seat: usize| -> Vec<crate::card::CardType> {
                    self.scratch
                        .discarded_card_ids_this_resolution
                        .iter()
                        .filter_map(|id| self.find_card_anywhere(*id))
                        .filter(|c| c.owner == seat)
                        .flat_map(|c| c.definition.card_types.iter().cloned())
                        .collect()
                };
                let mine = types_of(b);
                types_of(a).iter().any(|t| mine.contains(t))
            }
            Predicate::AllMatchingShareAColor(filter) => {
                // Common Cause — intersect the colours of every match; a
                // colourless one empties the set immediately.
                let mut shared: Option<Vec<crate::mana::Color>> = None;
                for c in &self.battlefield {
                    if !self.evaluate_requirement_static(
                        filter,
                        &crate::game::types::Target::Permanent(c.id),
                        c.controller,
                        ctx.source,
                    ) {
                        continue;
                    }
                    let colors = self.colors_here(c);
                    shared = Some(match shared {
                        None => colors,
                        Some(prev) => prev.into_iter().filter(|k| colors.contains(k)).collect(),
                    });
                    if shared.as_ref().is_some_and(|s| s.is_empty()) {
                        return false;
                    }
                }
                true
            }
            Predicate::ColorIsMostCommonAmongPermanents(k) => {
                self.most_common_permanent_colors().contains(k)
            }
            Predicate::TappedLandForManaThisTurn(who) => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].tapped_land_for_mana_this_turn),
            Predicate::ControlsLandOfEachBasicType(who) => {
                use crate::card::LandType::*;
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                [Plains, Island, Swamp, Mountain, Forest].iter().all(|t| {
                    self.battlefield.iter().any(|c| {
                        c.controller == p
                            && self
                                .computed_permanent(c.id)
                                .is_some_and(|cp| cp.subtypes().land_types.contains(t))
                    })
                })
            }
            Predicate::ControlsCreatureOfEachColor(who) => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                crate::mana::Color::ALL.iter().all(|k| {
                    self.battlefield.iter().any(|c| {
                        c.controller == p
                            && self.computed_permanent(c.id).is_some_and(|cp| {
                                cp.card_types().contains(&crate::card::CardType::Creature)
                                    && cp.colors.contains(k)
                            })
                    })
                })
            }
            // A threshold on a board count stops counting at the threshold: 696
            // Phoenix Fleet Airships each asking "eight or more named …" in
            // every layer gather was a full-board count apiece (a 4-seat pod
            // game spent 1,954 s, nearly all of it here; seed 31798 game 699).
            Predicate::ValueAtLeast(Value::PermanentCountControlledByMatching(p, filter), b) => {
                let need = self.evaluate_value(b, ctx);
                need <= 0 || self.permanent_count_controlled_by_matching(p, filter, ctx, need as usize) >= need
            }
            Predicate::ValueAtMost(Value::PermanentCountControlledByMatching(p, filter), b) => {
                let most = self.evaluate_value(b, ctx);
                most >= 0
                    && self.permanent_count_controlled_by_matching(p, filter, ctx, most as usize + 1) <= most
            }
            Predicate::ValueAtLeast(a, b) => self.evaluate_value(a, ctx) >= self.evaluate_value(b, ctx),
            Predicate::ValueAtMost(a, b) => self.evaluate_value(a, ctx) <= self.evaluate_value(b, ctx),
            Predicate::ValueEquals(a, b) => self.evaluate_value(a, ctx) == self.evaluate_value(b, ctx),
            Predicate::ValueIsOdd(v) => self.evaluate_value(v, ctx).rem_euclid(2) == 1,
            Predicate::ValueIsPrime(v) => {
                let n = self.evaluate_value(v, ctx) as i64;
                n >= 2 && (2..=((n as f64).sqrt() as i64)).all(|d| n % d != 0)
            }
            // CR 105 — Dead Ringers' "unless either one is a color the other
            // isn't": both slots must carry exactly the same colour set.
            Predicate::TargetsHaveIdenticalColors(a, b) => {
                match (self.target_colors(ctx, *a), self.target_colors(ctx, *b)) {
                    (Some(x), Some(y)) => {
                        x.iter().all(|c| y.contains(c)) && y.iter().all(|c| x.contains(c))
                    }
                    _ => false,
                }
            }
            Predicate::TargetSharesColorWithControlled { slot, filter } => {
                let Some(colors) = self.target_colors(ctx, *slot) else { return false };
                !colors.is_empty()
                    && self.battlefield.iter().any(|c| {
                        c.controller == ctx.controller
                            && self.evaluate_requirement_on_card(filter, c, ctx.controller)
                            && if self.card_color_change_unscoped() {
                                self.card_colors_anywhere(c.id).iter().any(|x| colors.contains(x))
                            } else {
                                c.definition.printed_colors().iter().any(|x| colors.contains(x))
                            }
                    })
            }
            Predicate::TargetSharesColorWithTappedMana { slot } => {
                let mana = crate::game::tapped_mana_colors(ctx.event_amount);
                match ctx.targets.get(*slot as usize) {
                    Some(crate::game::types::Target::Permanent(cid)) => {
                        self.card_colors_anywhere(*cid).iter().any(|c| mana.contains(c))
                    }
                    _ => false,
                }
            }
            Predicate::CanSacrifice { who, filter } => self.resolve_player(who, ctx).is_some_and(|p| {
                !self.sacrifice_shielded(ctx, p) && !self.sacrifice_candidates(p, filter, ctx.source).is_empty()
            }),
            Predicate::CanTakeCounters { what, kind, amount } => {
                let n = self.evaluate_value(amount, ctx).max(0) as u32;
                self.resolve_selector(what, ctx).iter().filter_map(|e| e.as_permanent_id()).any(|id| {
                    self.battlefield_find(id).is_some() && self.scaled_counter_count_on(id, *kind, n) > 0
                })
            }
            Predicate::CanSearchLibrary { who } => {
                self.resolve_player(who, ctx).is_some_and(|p| !self.player_search_locked_by_opponent(p))
            }
            Predicate::PlayerSacrificedThisResolution(pref) => self
                .resolve_player(pref, ctx)
                .is_some_and(|p| self.scratch.players_sacrificed_this_resolution.contains(&p)),
            Predicate::ExcessDamageDealtThisResolution => self.excess_damage_this_resolution > 0,
            Predicate::OnEventTeam { who, second } => self.resolve_player(who, ctx).is_some_and(|p| (p % 2 == 1) == *second),
            Predicate::IsTurnOf(pref) => self.resolve_player(pref, ctx).is_some_and(|p| self.on_active_team(p)),
            Predicate::CanPlayLandNow(pref) => self.resolve_player(pref, ctx).is_some_and(|p| {
                self.on_active_team(p) && self.can_player_play_land(p)
            }),
            Predicate::CostReturnedHadNonbasicLandType => self.cost_returned_nonbasic_land_type,
            Predicate::CastForetold => ctx.source.is_some_and(|id| self.foretold_casts_this_turn.contains(&id)),
            Predicate::TriggerCardExiledWithSource => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .and_then(|id| self.find_card_anywhere(id))
                .is_some_and(|c| c.exiled_with.is_some() && c.exiled_with == ctx.source),
            Predicate::PlayersLostAtLeast(n) => {
                self.players.iter().filter(|p| !p.is_alive()).count() >= usize::from(*n)
            }
            Predicate::SamePlayer(a, b) => {
                match (self.resolve_player(a, ctx), self.resolve_player(b, ctx)) {
                    (Some(x), Some(y)) => x == y,
                    _ => false,
                }
            }
            Predicate::PlayerIsOpponent { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| !self.same_team(p, ctx.controller)),
            Predicate::YourMainPhase => {
                self.step.is_main_phase() && self.on_active_team(ctx.controller) && !ctx.spell_is_copy
            }
            Predicate::SourceFirstAttackThisTurn => ctx
                .source
                .and_then(|s| self.battlefield_find(s))
                .is_some_and(|c| c.times_attacked_this_turn == 1),
            Predicate::SourceCastAtSorceryTiming => {
                self.step.is_main_phase()
                    && self.on_active_team(ctx.controller)
                    && self.stack.iter().all(|si| match si {
                        StackItem::Spell { card, .. } => Some(card.id) == ctx.source,
                        StackItem::Trigger { source, .. } => Some(*source) == ctx.source,
                    })
            }
            Predicate::ActivePlayerControls(sel) => self
                .resolve_selector(sel, ctx)
                .into_iter()
                .filter_map(|e| e.as_permanent_id())
                .any(|cid| {
                    self.battlefield_find(cid).is_some_and(|c| self.on_active_team(c.controller))
                }),
            Predicate::CurrentStepIs(step) => self.step == *step,
            // An **unbound target slot** is "no entity", not "every entity":
            // `all` over an empty selector is vacuously true, so an unchosen
            // target ran the `then` branch (Eagle of Deliverance drew off a
            // counter put on nothing). Scoped to the slot: over
            // `EachPermanent(…)` the empty set is a separate open defect
            // (ENGINE_BACKLOG).
            Predicate::EntityMatches { what, filter } => {
                let ents = self.resolve_selector(what, ctx);
                // "If the exiled card is a God card": the card in exile, not the
                // permanent it was (a sleeping God had no God type).
                let exiled_card = matches!(filter, SelectionRequirement::And(a, _) if **a == SelectionRequirement::InExile);
                // "If a creature card is put into a graveyard this way" likewise.
                let buried_card = matches!(filter, SelectionRequirement::And(a, _) if **a == SelectionRequirement::InGraveyard);
                !ents.is_empty()
                    && ents.into_iter().all(|e| match e {
                        EntityRef::Permanent(cid) | EntityRef::Card(cid)
                            if exiled_card && self.exile.iter().any(|c| c.id == cid) =>
                        {
                            self.exile
                                .iter()
                                .find(|c| c.id == cid)
                                .is_some_and(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        }
                        EntityRef::Permanent(cid) | EntityRef::Card(cid)
                            if buried_card && self.battlefield_find(cid).is_none() =>
                        {
                            self.players
                                .iter()
                                .find_map(|p| p.graveyard.iter().rev().find(|c| c.id == cid))
                                .is_some_and(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        }
                        // CR 608.2h — the sacrificed permanent as it was.
                        EntityRef::Card(cid)
                            if matches!(what, crate::effect::Selector::SacrificedCard)
                                && self.scratch.sacrificed_token_lki.as_ref().is_some_and(|c| c.id == cid) =>
                        {
                            self.scratch
                                .sacrificed_token_lki
                                .as_deref()
                                .is_some_and(|c| self.evaluate_requirement_on_card(filter, c, ctx.controller))
                        }
                        EntityRef::Permanent(cid) | EntityRef::Card(cid) => self
                            .evaluate_requirement_static(
                                filter,
                                &Target::Permanent(cid),
                                ctx.controller,
                                ctx.source,
                            ),
                        // A player answers the player atoms too ("a player who
                        // attacked you" — O-Kagachi), not only a bare `Player`.
                        EntityRef::Player(p) => self.evaluate_requirement_static(
                            filter,
                            &Target::Player(p),
                            ctx.controller,
                            ctx.source,
                        ),
                    })
            }
            Predicate::EntityMatchesAny { what, filter } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .any(|e| match e {
                    EntityRef::Permanent(cid) | EntityRef::Card(cid) => {
                        self.evaluate_requirement_static(filter, &Target::Permanent(cid), ctx.controller, ctx.source)
                    }
                    EntityRef::Player(p) => {
                        self.evaluate_requirement_static(filter, &Target::Player(p), ctx.controller, ctx.source)
                    }
                }),
            Predicate::LifeGainedThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].life_gained_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::FirstBatchThisTurn { who, kind } => self
                .resolve_player(who, ctx)
                .map(|p| {
                    let pl = &self.players[p];
                    match kind {
                        crate::effect::FirstBatchKind::TokensCreated => pl.token_batches_this_turn == 1,
                        crate::effect::FirstBatchKind::Surveiled => pl.surveil_batches_this_turn == 1,
                        crate::effect::FirstBatchKind::LifeLost => pl.life_loss_batches_this_turn == 1,
                        crate::effect::FirstBatchKind::LandsToGraveyard => pl.first_batches_this_turn[0] == 1,
                        crate::effect::FirstBatchKind::NonlandDiscarded => pl.first_batches_this_turn[1] == 1,
                        // A cast trigger's filter is read before its event is tallied.
                        crate::effect::FirstBatchKind::TreasureSpellCast => pl.first_batches_this_turn[2] == 0,
                        crate::effect::FirstBatchKind::OmenCast => pl.first_batches_this_turn[3] == 0,
                    }
                })
                .unwrap_or(false),
            Predicate::PlayedLandNotFromHandThisTurn { who } => {
                self.resolve_player(who, ctx).is_some_and(|p| self.players[p].played_land_not_from_hand_this_turn)
            }
            Predicate::SpellTargetsOnlyOne { what, filter } => {
                let Some(id) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_card_id()) else {
                    return false;
                };
                self.stack.iter().any(|s| match s {
                    crate::game::types::StackItem::Spell { card, target: Some(t), additional_targets, .. } if card.id == id => {
                        additional_targets.iter().all(|a| a == t)
                            && matches!(t, Target::Permanent(_))
                            && self.evaluate_requirement_static(filter, t, ctx.controller, ctx.source)
                    }
                    _ => false,
                })
            }
            Predicate::ScriedOrSurveiledThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].scry_batches_this_turn | self.players[p].surveil_batches_this_turn != 0),
            Predicate::SurveiledThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].surveil_batches_this_turn != 0),
            Predicate::FirstLifeGainThisTurn { who } => self
                .resolve_player(who, ctx)
                .map(|p| !self.players[p].gained_life_earlier_this_turn)
                .unwrap_or(false),
            Predicate::ChoseModesAtLeast(n) => ctx.spree_modes.len() >= *n as usize,
            Predicate::CastOwnNameThisGameAtLeast(n) => ctx
                .source
                .and_then(|s| self.find_card_anywhere(s))
                .map(|c| c.definition.name)
                .or(ctx.source_name)
                .is_some_and(|name| {
                    self.players[ctx.controller]
                        .spells_cast_by_name_this_game
                        .get(name)
                        .copied()
                        .unwrap_or(0)
                        >= *n
                }),
            Predicate::ExpendReached(n) => {
                // CR 700.14 — fired only on the cost-payment that pushes the
                // turn's spell-mana total from below `n` up to at least `n`.
                self.expend_prev_total < *n && ctx.event_amount >= *n
            }
            Predicate::DiscardedThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].cards_discarded_this_turn > 0),
            Predicate::HasCityBlessing { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].city_blessing),
            // "Until end of turn" effects and boons ride one too; only a planeswalker's is an emblem.
            Predicate::HasEmblem { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].emblems.iter().any(|e| !e.this_turn && !e.until_your_next_turn && e.boon.is_none())),
            Predicate::IsDay => self.day_night == Some(crate::game::types::DayNight::Day),
            Predicate::IsNight => self.day_night == Some(crate::game::types::DayNight::Night),
            Predicate::DieResultAtLeast(n) => ctx.event_amount >= *n as u32,
            Predicate::SourceMarkedThisTurn => ctx.source.is_some_and(|s| self.sources_marked_this_turn.contains(&s)),
            Predicate::IsMonarch { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.monarch == Some(p)),
            Predicate::WasMonarchAtTurnStart { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.monarch_at_turn_start == Some(p)),
            Predicate::CompletedDungeon { who, name } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].completed_dungeons.iter().any(|d| d == name)),
            Predicate::CastSpellNamedThisTurn { who, name } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].spell_names_cast_this_turn.contains(&name.as_str())),
            Predicate::HasInitiative { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.initiative == Some(p)),
            Predicate::ControlsOwnCommander { who } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    // `commanders` is the seat's own designation list, so the
                    // controller test is what makes a stolen commander not
                    // count (CR 903.3 — designation follows the card, control
                    // does not).
                    self.battlefield
                        .iter()
                        .any(|c| c.controller == p && self.is_own_commander_object(p, c.id))
                })
            }
            Predicate::CastWithMarkedMana { what, mark } => {
                let bit = 1u8.checked_shl((*mark).into()).unwrap_or(0);
                self.resolve_selector(what, ctx)
                    .into_iter()
                    .filter_map(|e| e.as_card_id())
                    .any(|id| self.find_card_anywhere(id).is_some_and(|c| c.cast_marked_mana & bit != 0))
            }
            Predicate::SnowOfItsColorSpentToCast { what } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| e.as_card_id())
                .any(|id| {
                    self.find_card_anywhere(id).is_some_and(|c| {
                        let own = self.colors_here(c).iter().fold(0u8, |m, col| {
                            m | crate::mana::Color::ALL.iter().position(|a| a == col).map_or(0, |i| 1 << i)
                        });
                        c.cast_snow_colors & own != 0
                    })
                }),
            Predicate::SpellWasAssisted { what } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| e.as_card_id())
                .any(|id| self.assister_of(id).is_some()),
            Predicate::CastWithTreasureMana { what } => self
                .resolve_selector(what, ctx)
                .into_iter()
                .filter_map(|e| e.as_card_id())
                .any(|id| self.find_card_anywhere(id).is_some_and(|c| c.cast_with_treasure_mana)),
            Predicate::ControlsLandsWithSameNameAtLeast { who, at_least } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    let mut names: Vec<&str> = self
                        .battlefield
                        .iter()
                        .filter(|c| c.controller == p && self.is_land_now(c))
                        .map(|c| c.definition.name)
                        .collect();
                    names.sort_unstable();
                    names.chunk_by(|a, b| a == b).any(|g| g.len() as u32 >= *at_least)
                })
            }
            Predicate::ControlsSameNamedAtLeast { who, filter, at_least } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    let mut names: Vec<&str> = self
                        .battlefield
                        .iter()
                        .filter(|c| c.controller == p && self.evaluate_requirement_on_card(filter, c, p))
                        .map(|c| c.definition.name)
                        .collect();
                    names.sort_unstable();
                    names.chunk_by(|a, b| a == b).any(|g| g.len() as u32 >= *at_least)
                })
            }
            Predicate::SpeedAtLeast { who, speed } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].speed >= *speed),
            Predicate::PlayerDamagedThisTurn { who } => self
                .seats_over_turn(who, ctx)
                .into_iter()
                .any(|p| self.players[p].was_dealt_damage_this_turn),
            Predicate::HasEnduringStory { who } => {
                self.resolve_players(who, ctx).into_iter().any(|p| self.players[p].enduring_story)
            }
            Predicate::SourceDamagedAnotherCreatureThisTurn => {
                ctx.source.is_some_and(|s| self.turn.creature_damage_sources.contains(&s))
            }
            Predicate::ExcessDamagedPermanentThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.turn.excess_damaged_seats.contains(&p)),
            Predicate::PlayerLostLifeThisTurn { who } => self
                .seats_over_turn(who, ctx)
                .into_iter()
                .any(|p| self.players[p].lost_life_this_turn),
            Predicate::PlayerDrewLastTurn { who } => self.resolve_players(who, ctx).into_iter().any(|p| self.players[p].drew_last_turn),
            Predicate::PlayerLostLifeLastTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].lost_life_last_turn),
            Predicate::PermanentPutIntoHandThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].permanent_to_hand_this_turn),
            Predicate::PlayerGainedLifeThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].life_gained_this_turn > 0),
            Predicate::AttackingPlayerLeftAnotherOpponentUnattacked => {
                let a = self.active_player_idx;
                (0..self.players.len()).any(|d| {
                    d != a
                        && d != ctx.controller
                        && self.players[d].is_alive()
                        && !self.same_team(a, d)
                        && !self.attacking.iter().any(|atk| self.defender_for(atk.target) == Some(d))
                })
            }
            Predicate::PlayerDrewAtLeastThisTurn { who, n } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].cards_drawn_this_turn >= *n),
            Predicate::PlayerLifeAtMost { who, life } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.effective_life(p) <= *life),
            Predicate::PlayerLifeExactly { who, life } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.effective_life(p) == *life),
            Predicate::PlayerLifeAtLeast { who, life } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.effective_life(p) >= *life),
            Predicate::PlayerLifeAtLeastAboveStarting { who, delta } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.effective_life(p) >= self.players[p].starting_life + *delta),
            Predicate::PlayerLifeAtMostHalfStarting { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.effective_life(p) <= self.players[p].starting_life / 2),
            Predicate::PlayerHasMostLife { who } => {
                let max_life = (0..self.players.len())
                    .filter(|&p| !self.players[p].eliminated)
                    .map(|p| self.effective_life(p))
                    .max()
                    .unwrap_or(i32::MIN);
                self.resolve_players(who, ctx)
                    .into_iter()
                    .any(|p| self.effective_life(p) >= max_life)
            }
            Predicate::YouControlPermanentOfSourcesChosenColor => {
                let Some(color) = ctx.source.and_then(|s| self.source_choices(s)).and_then(|c| c.chosen_color) else {
                    return false;
                };
                self.battlefield.iter().filter(|c| c.controller == ctx.controller).any(|c| {
                    self.computed_permanent_on(c).is_some_and(|cp| cp.colors.contains(color))
                })
            }
            Predicate::PlayerHasMostLifeAmongOpponents { who } => {
                let max_life = self
                    .opponents_of(ctx.controller)
                    .into_iter()
                    .map(|p| self.effective_life(p))
                    .max()
                    .unwrap_or(i32::MIN);
                self.resolve_players(who, ctx).into_iter().any(|p| self.effective_life(p) >= max_life)
            }
            Predicate::PlayerControlsMostOf { who, filter } => {
                let count = |p: usize| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == p)
                        .filter(|c| {
                            self.evaluate_requirement_static(
                                filter,
                                &Target::Permanent(c.id),
                                p,
                                ctx.source,
                            )
                        })
                        .count()
                };
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    let mine = count(p);
                    (0..self.players.len())
                        .filter(|&q| q != p && !self.players[q].eliminated)
                        .all(|q| count(q) < mine)
                })
            }
            Predicate::PlayerValueExceedsEachOther { who, value } => {
                let read = |p: usize| {
                    let mut seat = ctx.clone();
                    seat.controller = p;
                    self.evaluate_value(value, &seat)
                };
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    let mine = read(p);
                    (0..self.players.len())
                        .filter(|&q| q != p && !self.players[q].eliminated)
                        .all(|q| read(q) < mine)
                })
            }
            Predicate::PlayerHasLessLifeThanOpponent { who } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    let my_life = self.effective_life(p);
                    (0..self.players.len()).any(|o| {
                        !self.same_team(o, p) && !self.players[o].eliminated && self.effective_life(o) > my_life
                    })
                })
            }
            // "a permanent OTHER than this one" — Last Laugh's self-gate.
            Predicate::TriggerSourceIsSelf => {
                match (ctx.source, ctx.trigger_source) {
                    (Some(me), Some(e)) => e.as_card_id() == Some(me),
                    _ => false,
                }
            }
            Predicate::TriggerSourceHasColor(color) => {
                let Some(id) = ctx.trigger_source.and_then(|e| e.as_card_id()) else { return false };
                if let Some(cp) = self.battlefield_find(id).and_then(|c| self.computed_permanent_on(c)) {
                    return cp.colors.contains(color);
                }
                match &self.scratch.resolving_source {
                    Some((rid, _, colors, _)) if *rid == id => colors.contains(color),
                    _ => self.find_card_anywhere(id).is_some_and(|c| self.color_set_here(c).contains(color)),
                }
            }
            Predicate::TriggerSourceIsSourceHost => {
                let host = ctx
                    .source
                    .and_then(|s| self.battlefield_find(s))
                    .and_then(|c| c.attached_to);
                match (host, ctx.trigger_source) {
                    (Some(want), Some(e)) => e.as_card_id() == Some(want),
                    _ => false,
                }
            }
            Predicate::TriggerSourceIsSourcesChosenPermanent => {
                let stamped = ctx
                    .source
                    .and_then(|s| {
                        self.battlefield_find(s)
                            .or_else(|| self.died_card_snapshots.get(&s))
                            .or_else(|| self.leaves_bf_lki.get(&s))
                    })
                    .and_then(|c| c.chosen_permanent);
                match (stamped, ctx.trigger_source) {
                    (Some(want), Some(e)) => e.as_card_id() == Some(want),
                    _ => false,
                }
            }
            Predicate::AbilityOnStackTargetsOnlySource => {
                // Asked as the targeting object is announced: it is the top of
                // the stack, so a spell aimed at the source doesn't qualify.
                ctx.source.is_some_and(|src| {
                    self.ability_targeting_only(src).is_some_and(|i| i + 1 == self.stack.len())
                })
            }
            Predicate::SourceAttackedThisTurn => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .map(|c| c.attacked_this_turn)
                .unwrap_or(false),
            Predicate::SourceSacrificedToEmerge => {
                ctx.source.is_some_and(|s| self.emerged_this_turn.iter().any(|(_, _, sac)| *sac == s))
            }
            Predicate::TriggerSourceEmerged => ctx.trigger_source.and_then(|e| e.as_permanent_id()).is_some_and(|id| {
                self.permanent_was_cast(id) && self.emerged_this_turn.iter().any(|(cast, ..)| *cast == id)
            }),
            Predicate::SourceAttackedBattleThisTurn => {
                ctx.source.is_some_and(|id| self.turn.battle_attackers_this_turn.contains(&id))
            }
            Predicate::IsExtraTurn => self.current_turn_is_extra,
            Predicate::CastMatchingSpellThisTurn { who, filter } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    self.players[p].spell_ids_cast_this_turn.iter().any(|id| {
                        self.find_card_anywhere(*id).is_some_and(|c| self.evaluate_requirement_on_card(filter, c, p))
                    })
                })
            }
            Predicate::BoonReady(id) => self
                .players
                .iter()
                .any(|p| p.emblems.iter().any(|e| e.boon.is_some_and(|(b, n)| b == *id && n > 0))),
            Predicate::ExploredThisTurn { who } => {
                self.resolve_player(who, ctx).is_some_and(|p| self.players[p].explored_this_turn)
            }
            Predicate::AnySharesCreatureTypeWithTriggerSource(sel) => {
                let Some(EntityRef::Card(id) | EntityRef::Permanent(id)) = ctx.trigger_source else { return false };
                let Some(subject) = self.find_card_anywhere(id) else { return false };
                let mine = self.creature_types_now(subject);
                self.selected_cards(sel, ctx).into_iter().filter_map(|id| self.find_card_anywhere(id)).any(|c| {
                    Self::types_share(&mine, &self.creature_types_now(c))
                })
            }
            Predicate::HasBoon { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].emblems.iter().any(|e| e.boon.is_some_and(|(_, n)| n > 0))),
            Predicate::SourceTriggeredOnce => ctx
                .source
                .and_then(|s| self.battlefield_find(s))
                .is_some_and(|c| c.exhausted_abilities.contains(&TRIGGERED_ONCE)),
            Predicate::CastSpellNotFromStartingDeck => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, caster, .. } if card.id == cid => self.is_from_outside_deck(card, *caster),
                    _ => false,
                })
            }
            Predicate::YouChoseForSource => ctx.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| {
                c.chosen_player.is_some() && c.remembered_amount == i32::try_from(ctx.controller).ok()
            }),
            Predicate::WasStartingPlayer { who } => self.resolve_player(who, ctx) == Some(self.starting_player),
            Predicate::YouHaveBegunAnExtraTurnThisGame => {
                self.players.get(ctx.controller).is_some_and(|p| p.extra_turns_begun > 0)
            }
            Predicate::YourStartingDeckHadAtLeast(n) => {
                self.players.get(ctx.controller).is_some_and(|p| p.starting_deck_size >= *n)
            }
            Predicate::SourceIsMonstrous => ctx
                .source
                .and_then(|cid| self.source_or_last_known(cid))
                .map(|c| c.monstrous)
                .unwrap_or(false),
            Predicate::SourceIsRenowned => ctx
                .source
                .and_then(|cid| self.source_or_last_known(cid))
                .map(|c| c.renowned)
                .unwrap_or(false),
            Predicate::SourceIsHarnessed => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .is_some_and(|c| c.harnessed),
            Predicate::SourceIsEquipped => {
                ctx.source.is_some_and(|cid| self.attached_equipment_count(cid) > 0)
            }
            Predicate::SourceIsSuspected => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .map(|c| c.suspected)
                .unwrap_or(false),
            Predicate::SourceIsBestowedAura => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .map(|c| c.bestowed)
                .unwrap_or(false),
            Predicate::CardsAboveSourceInGraveyard { filter, at_least, adjacent } => ctx.source.is_some_and(|src| {
                self.players.iter().enumerate().any(|(p, pl)| {
                    // The last card is the top one.
                    pl.graveyard.iter().position(|c| c.id == src).is_some_and(|i| {
                        pl.graveyard
                            .iter()
                            .skip(i + 1)
                            .take(if *adjacent { 1 } else { usize::MAX })
                            .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
                            .count()
                            >= *at_least as usize
                    })
                })
            }),
            Predicate::SourceOnBattlefield => {
                ctx.source.is_some_and(|cid| self.battlefield_find(cid).is_some())
            }
            Predicate::SourceIsSameObjectOnBattlefield { battlefield_timestamp } => {
                ctx.source.is_some_and(|cid| {
                    self.battlefield_find(cid)
                        .is_some_and(|c| c.battlefield_timestamp == *battlefield_timestamp)
                })
            }
            Predicate::TargetIsCapturedObject { battlefield_timestamp } => match ctx.targets.first() {
                Some(Target::Permanent(cid)) => self
                    .find_card_anywhere(*cid)
                    .is_some_and(|c| c.battlefield_timestamp == *battlefield_timestamp),
                _ => false,
            },
            // Wall of Caltrops — every blocker on the creature the source is
            // blocking matches `filter`, and at least one of them isn't the
            // source.
            Predicate::SourceCoBlockersAllMatch { filter } => {
                let Some(src) = ctx.source else { return false };
                let Some(attackers) = self.block_map.get(&src) else { return false };
                attackers.iter().any(|atk| {
                    let peers: Vec<CardId> = self
                        .block_map
                        .iter()
                        .filter(|(_, blocked)| blocked.contains(atk))
                        .map(|(b, _)| *b)
                        .collect();
                    peers.iter().any(|b| *b != src)
                        && peers.iter().all(|b| {
                            self.battlefield_find(*b).is_some_and(|c| {
                                self.evaluate_requirement_on_card(filter, c, c.controller)
                            })
                        })
                })
            }
            Predicate::SourceIsCreature => ctx
                .source
                .is_some_and(|cid| match self.computed_permanent(cid) {
                    Some(c) => c.card_types().contains(&crate::card::CardType::Creature),
                    // CR 603.10a — as it last was (Phyrexian Totem's own death).
                    None => self
                        .died_card_snapshots
                        .get(&cid)
                        .or_else(|| self.leaves_bf_lki.get(&cid))
                        .is_some_and(|c| c.definition.is_creature() || c.damage > 0),
                }),
            Predicate::SourceSaddled => ctx
                .source
                .and_then(|cid| self.source_or_last_known(cid))
                .map(|c| c.saddled)
                .unwrap_or(false),
            Predicate::SourceCastFromEscape => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .map(|c| c.cast_from_escape)
                .unwrap_or(false),
            Predicate::TriggerSourceWasCast => match ctx.trigger_source {
                Some(EntityRef::Permanent(cid)) | Some(EntityRef::Card(cid)) => self.permanent_was_cast(cid),
                _ => false,
            },
            Predicate::SourceWasCast => ctx.source.is_some_and(|cid| self.permanent_was_cast(cid)),
            Predicate::SourceCastFromOwnersHand => ctx
                .source
                .and_then(|cid| self.battlefield.find_by_id(cid))
                .is_some_and(|c| !c.is_token && c.cast_from_hand),
            Predicate::SourceChampionedSomething => ctx.source.is_some_and(|cid| {
                self.exile
                    .iter()
                    .any(|c| c.cold_any(|k| k.exiled_by.as_ref().is_some_and(|l| l.source == cid)))
            }),
            Predicate::TriggerBlocksSource => match (ctx.trigger_source, ctx.source) {
                (Some(EntityRef::Permanent(blocker)), Some(src)) => {
                    self.blocks(blocker, src)
                }
                _ => false,
            },
            Predicate::TriggerObjectNameMatchesNamedCard => {
                let named = ctx
                    .source
                    .and_then(|cid| self.find_card_anywhere(cid))
                    .and_then(|c| c.named_card.clone());
                let cast_name = match ctx.trigger_source {
                    Some(EntityRef::Card(id)) => {
                        self.find_card_anywhere(id).map(|c| c.definition.name.to_string())
                    }
                    _ => None,
                };
                matches!((named, cast_name), (Some(n), Some(c)) if n == c)
            }
            Predicate::TriggerObjectIsChosenType => {
                let chosen = ctx
                    .source
                    .and_then(|cid| self.find_card_anywhere(cid))
                    .and_then(|c| c.chosen_creature_type);
                // CR 603.10a — a dying token has already ceased to exist
                // (CR 704.5d) by the time a died trigger checks it, so its
                // types come from the dispatch-time snapshot (Species
                // Specialist naming Human, a Human token dying).
                let obj = ctx.trigger_source.and_then(|e| e.as_card_id()).and_then(|id| {
                    self.find_card_anywhere(id)
                        .or_else(|| self.died_card_snapshots.get(&id))
                        .or_else(|| self.leaves_bf_lki.get(&id))
                });
                match (chosen, obj) {
                    (Some(ct), Some(card)) if self.battlefield.find_by_id(card.id).is_some() => {
                        self.permanent_has_creature_type(card.id, ct)
                    }
                    (Some(ct), Some(card)) => self.card_off_battlefield_has_creature_type(card, ct),
                    _ => false,
                }
            }
            Predicate::PlayerAttackedThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].attacked_this_turn),
            Predicate::AttackedWithSpacecraftThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].attacked_with_spacecraft_this_turn),
            Predicate::YouAttackedPlayerThisTurn { who } => {
                let me = ctx.controller;
                self.on_active_team(me)
                    && self
                        .resolve_players(who, ctx)
                        .into_iter()
                        .any(|p| self.players[me].attacked_players_this_turn.contains(&p))
            }
            Predicate::EnergyPaidThisTurnAtLeast { who, n } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].energy_spent_this_turn >= *n),
            Predicate::DealtCombatDamageToPlayerThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].dealt_combat_damage_to_player_this_turn),
            Predicate::SourceHasDealtDamage | Predicate::SourceHasDealtCombatDamage => {
                ctx.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| c.has_dealt_damage)
            }
            Predicate::AttackedByYourAssassinThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].attacked_by_assassins_of & (1u64 << ctx.controller) != 0),
            Predicate::FreerunningUnlocked { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].freerunning_unlocked_this_turn),
            Predicate::AnotherCreatureEnteredControlLastTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| {
                    self.players[p]
                        .creatures_entered_last_turn
                        .iter()
                        .any(|&cid| Some(cid) != ctx.source)
                }),
            Predicate::CastBlueOrBlackThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].cast_blue_or_black_this_turn),
            Predicate::SpellsOfTypeCastThisTurnAtMost { who, card_type, n } => {
                self.resolve_players(who, ctx).into_iter().all(|p| {
                    self.players[p].spell_casts_this_turn.iter().filter(|c| c.card_types.contains(card_type)).count()
                        <= *n as usize
                })
            }
            Predicate::CastSpellThisTurnWith { who, colors, types } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    self.players[p].spell_casts_this_turn.iter().any(|c| {
                        (colors.is_empty() || colors.iter().any(|k| c.colors.contains(k)))
                            && (types.is_empty()
                                || types.iter().any(|t| c.card_types.contains(t)))
                    })
                })
            }
            Predicate::CastSpellThisTurnWithout { who, types } => self.resolve_players(who, ctx).into_iter().any(|p| {
                self.players[p].spell_casts_this_turn.iter().any(|c| !types.iter().any(|t| c.card_types.contains(t)))
            }),
            Predicate::CastSpellWithManaValueAtLeastThisTurn { who, at_least } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].spell_casts_this_turn.iter().any(|c| u32::from(c.mana_value) >= *at_least)),
            Predicate::DamagedByCreaturesThisTurnAtLeast { who, at_least } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| {
                    self.players[p].creatures_that_damaged_me_this_turn.len() >= *at_least as usize
                }),
            Predicate::LandsEnteredThisTurnAtLeast { who, at_least } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].lands_entered_this_turn >= *at_least),
            Predicate::CreatureSpellCounteredByOpponentThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].creature_spell_countered_by_opponent_this_turn),
            Predicate::NoncreaturePermanentDestroyedByOpponentThisTurn { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| self.players[p].noncreature_destroyed_by_opponent_this_turn),
            Predicate::CreatureEnteredThisTurnMatching { who, filter } => {
                self.resolve_players(who, ctx).into_iter().any(|p| {
                    self.players[p].creatures_entered_this_turn.iter().any(|&cid| {
                        let there = crate::game::types::Target::Permanent(cid);
                        self.evaluate_requirement_static(filter, &there, p, ctx.source)
                            // A token gone since is judged as it was (Cleaving Reaper).
                            || self.turn.gone_tokens.iter().any(|t| {
                                t.id == cid && self.evaluate_requirement_on_card(filter, t, p)
                            })
                    })
                })
            }
            Predicate::DiscardedNonlandThisEffect { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| {
                    self.scratch.nonland_cards_discarded_per_player_this_resolution
                        .get(&p)
                        .copied()
                        .unwrap_or(0)
                        > 0
                }),
            Predicate::LastDiscardedHasCreatureType(ct) => {
                self.turn.last_discarded_every_type || self.last_discarded_creature_types.contains(ct)
            }
            Predicate::DiscardedThisEffect { who } => self
                .resolve_players(who, ctx)
                .into_iter()
                .any(|p| {
                    self.scratch.cards_discarded_per_player_this_resolution
                        .get(&p)
                        .copied()
                        .unwrap_or(0)
                        > 0
                }),
            Predicate::CardsLeftGraveyardThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].cards_left_graveyard_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::CreatureCardsLeftGraveyardThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].creature_cards_left_graveyard_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::OpponentCastSpellSinceYourTurn { who } => self
                .resolve_players(who, ctx)
                .iter()
                .any(|&p| u64::from(self.opponent_cast_since_your_turn) & crate::game::seat_bit(p) != 0),
            Predicate::CombatDamagedSinceYourTurn { who } => self
                .resolve_players(who, ctx)
                .iter()
                .any(|&p| u64::from(self.combat_damaged_since_your_turn) & crate::game::seat_bit(p) != 0),
            Predicate::SearchedLibraryThisTurn { who } => self
                .resolve_players(who, ctx)
                .iter()
                .any(|&p| self.players[p].searched_library_this_turn),
            Predicate::ProwlTypeDealtCombatDamage { types } => {
                let pl = &self.players[ctx.controller];
                pl.prowl_any_type_this_turn
                    || types.iter().any(|t| pl.prowl_types_this_turn.contains(t))
            }
            Predicate::TypeDealtCombatDamageByAnyone { types } => self.players.iter().any(|pl| {
                pl.prowl_any_type_this_turn || types.iter().any(|t| pl.prowl_types_this_turn.contains(t))
            }),
            Predicate::CreatureCardsToGraveyardThisTurnAtLeast(n) => {
                self.players.iter().map(|p| p.creature_cards_to_graveyard_this_turn).sum::<u32>()
                    >= *n
            }
            Predicate::SourcesYouControlledDealtDamageThisTurnAtLeast(n) => {
                self.turn.damage_sources_this_turn
                    .iter()
                    .filter(|(seat, _, _)| *seat == ctx.controller)
                    .count() as u32
                    >= *n
            }
            Predicate::SourceYouControlledDealtDamageThisTurnAtLeast(n) => self
                .turn
                .damage_sources_this_turn
                .iter()
                .any(|&(seat, _, dealt)| seat == ctx.controller && dealt >= *n),
            Predicate::CardsToGraveyardThisTurnAtLeast { who, at_least } => self
                .resolve_players(who, ctx)
                .iter()
                .any(|&p| self.players[p].cards_to_graveyard_this_turn >= *at_least),
            Predicate::SpellsCastThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                let cast = |p: usize| self.players[p].spells_cast_this_game_turn >= n;
                match who {
                    crate::effect::PlayerRef::EachTeammate => self.resolve_players(who, ctx).into_iter().any(cast),
                    _ => self.resolve_player(who, ctx).is_some_and(cast),
                }
            }
            Predicate::SpellsCastThisTurnEquals { who, count } => {
                let n = self.evaluate_value(count, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].spells_cast_this_game_turn == n)
                    .unwrap_or(false)
            }
            Predicate::NoSpellCastFromHandThisTurn { who } => self
                .resolve_player(who, ctx)
                .map(|p| self.players[p].spells_cast_from_hand_this_turn == 0)
                .unwrap_or(false),
            Predicate::SubjectsFirstCountersThisTurn => ctx
                .trigger_source
                .and_then(|e| e.as_card_id())
                .is_some_and(|id| self.turn.counter_batches.iter().any(|&(c, n)| c == id && n == 1)),
            Predicate::FirstNoncreatureSpellThisTurn => self.noncreature_spells_cast_this_turn == 1,
            Predicate::NoSpellsCastLastTurn => self.spells_cast_last_turn == 0,
            Predicate::TwoOrMoreSpellsCastLastTurn => self.spells_cast_last_turn >= 2,
            Predicate::CreaturesDiedThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].creatures_died_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::CreatureDiedThisTurnMatching { filter } => self
                .deaths
                .creature_deaths_this_turn
                .iter()
                .any(|c| self.evaluate_requirement_on_card_inner(filter, c, ctx.controller)),
            Predicate::DistinctCounterKindsAmongCreaturesAtLeast { who, at_least } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let mut kinds = crate::fxhash::HashSet::default();
                for c in self.battlefield.iter().filter(|c| {
                    c.controller == p && self.computed_is_creature(c)
                }) {
                    for (kind, n) in &c.counters {
                        if *n > 0 {
                            kinds.insert(*kind);
                        }
                    }
                }
                kinds.len() as u32 >= *at_least
            }
            Predicate::PermanentsSacrificedThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].permanents_sacrificed_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::SacrificedArtifactThisTurn { who } => self
                .resolve_player(who, ctx)
                .map(|p| self.players[p].artifacts_sacrificed_this_turn > 0)
                .unwrap_or(false),
            Predicate::SacrificedFoodThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].foods_sacrificed_this_turn > 0),
            Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                let total: u32 = self
                    .players
                    .iter()
                    .map(|p| p.creatures_died_this_turn)
                    .sum();
                total >= n
            }
            Predicate::CardsInExileAtLeast(n) => self.exile.len() as u32 >= *n,
            Predicate::CardsExiledThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                // `EachPlayer` = the player-agnostic printed wording ("if
                // one or more cards were put into exile this turn" — Ennis,
                // Debate Moderator): what the zone itself counted.
                if matches!(who, crate::effect::PlayerRef::EachPlayer) {
                    u32::from(self.exile.arrivals()) >= n
                } else {
                    self.resolve_player(who, ctx)
                        .map(|p| self.players[p].cards_exiled_this_turn >= n)
                        .unwrap_or(false)
                }
            }
            Predicate::InstantsOrSorceriesCastThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].instants_or_sorceries_cast_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::CreaturesCastThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].creatures_cast_this_turn >= n)
                    .unwrap_or(false)
            }
            Predicate::NoncreatureSpellsCastThisTurnAtLeast { who, at_least } => {
                let n = self.evaluate_value(at_least, ctx).max(0) as u32;
                self.resolve_player(who, ctx)
                    .map(|p| self.players[p].noncreature_spells_cast_this_game_turn >= n)
                    .unwrap_or(false)
            }
            // "A spell that targets [filter]": any of its targets, not only
            // slot 0 (a two-target spell whose second target is yours).
            Predicate::CastSpellTargetsMatch(filter) => self.cast_spell_targets_matching(filter, ctx) > 0,
            Predicate::CastSpellTargetsOnlyOneMatching(filter) => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                let Some((target, extra)) = self.stack.iter().find_map(|si| match si {
                    StackItem::Spell { card, target, additional_targets, .. } if card.id == cid => {
                        Some((target.clone(), additional_targets.clone()))
                    }
                    _ => None,
                }) else {
                    return false;
                };
                // Several targets, all of them it, are "only" it.
                match (&target, extra.iter().all(|x| Some(x) == target.as_ref())) {
                    (Some(t), true) => {
                        self.evaluate_requirement_static(filter, t, ctx.controller, ctx.source)
                    }
                    _ => false,
                }
            }
            Predicate::ResolvingInstantOrSorceryTargetsOnlyTriggerTarget => {
                let Some(snap) = self.scratch.resolving_spell_snapshot.as_deref() else { return false };
                let Some(t) = ctx.targets.first() else { return false };
                (snap.definition.is_instant() || snap.definition.is_sorcery())
                    && snap.target.as_ref() == Some(t)
                    && snap.additional_targets.iter().all(|a| a == t)
            }
            Predicate::CastSpellMatches(filter) => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                // A filter read against the trigger's source ("a spell of the
                // chosen color" — Paradise Plume) needs the source-aware walker;
                // the card walker answers those atoms `false`.
                if filter.mentions_source_context() {
                    return self.evaluate_requirement_static(
                        filter,
                        &Target::Permanent(cid),
                        ctx.controller,
                        ctx.source,
                    );
                }
                // CR 202.3e — the X a stack spell was cast for counts in its
                // mana value (Braingeyser for 3 is a 5 to Leitmotif Composer):
                // `face_view_of`, under the card walker.
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        self.evaluate_requirement_on_card(filter, card, ctx.controller)
                    }
                    _ => false,
                })
            }
            Predicate::CastSpellFirstMatchingThisTurn(filter) => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                let caster = self
                    .stack
                    .iter()
                    .find_map(|si| match si {
                        StackItem::Spell { card, .. } if card.id == cid => Some(card.controller),
                        _ => None,
                    })
                    .unwrap_or(ctx.controller);
                self.players[caster]
                    .spell_ids_cast_this_turn
                    .iter()
                    .find(|id| {
                        self.find_card_anywhere(**id).is_some_and(|c| {
                            self.evaluate_requirement_on_card(filter, c, caster)
                        })
                    })
                    == Some(&cid)
            }
            Predicate::AuraHostIsCheaperOpponentPermanent => {
                let Some(EntityRef::Permanent(aura_id)) = ctx.trigger_source else {
                    return false;
                };
                let Some(aura) = self.battlefield_find(aura_id) else { return false };
                let Some(host) = aura.attached_to.and_then(|h| self.battlefield_find(h)) else {
                    return false;
                };
                !self.is_land_now(host)
                    && self.opponents_of(ctx.controller).contains(&host.controller)
                    && self.zone_mana_value(host) <= self.zone_mana_value(aura)
            }
            Predicate::CastSpellIsOmen => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else { return false };
                self.is_omen_on_stack(cid)
            }
            Predicate::CastSpellIsAdventure => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.adventuring,
                    _ => false,
                })
            }
            // Thought Prison — the cast spell shares a colour or mana value
            // with the imprinted card.
            Predicate::CastSharesColorOrManaValueWithExiledBySource => {
                let Some(src) = ctx.source else { return false };
                let Some(imprint) = self.exile.iter().find(|c| c.exiled_with == Some(src)) else {
                    return false;
                };
                let (colors, mv) =
                    (self.colors_here(imprint), self.zone_mana_value(imprint));
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.find_card_anywhere(cid).is_some_and(|trig| {
                    self.zone_mana_value(trig) == mv
                        || self.colors_here(trig).iter().any(|c| colors.contains(c))
                })
            }
            // Soul Foundry — "{X}, {T}: … X is the mana value of that card."
            Predicate::ExiledWithSourceManaValueIsX => {
                let Some(src) = ctx.source else { return false };
                self.exile
                    .iter()
                    .find(|c| c.exiled_with == Some(src))
                    .is_some_and(|c| self.zone_mana_value(c) == ctx.x_value)
            }
            Predicate::SharesCardTypeWithExiledBySource => {
                let Some(src) = ctx.source else { return false };
                // Card types of whatever this source exiled (CR — the
                // "exiled card"). No exiled card → the clause is false.
                let exiled_types: Vec<CardType> = self
                    .exile
                    .iter()
                    .filter(|c| c.exiled_with == Some(src))
                    .flat_map(|c| c.definition.card_types.clone())
                    .collect();
                if exiled_types.is_empty() {
                    return false;
                }
                // The triggering card (cast spell on the stack, or the played
                // land now on the battlefield).
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.find_card_anywhere(cid).is_some_and(|trig| {
                    trig.definition
                        .card_types
                        .iter()
                        .any(|t| exiled_types.contains(t))
                })
            }
            Predicate::CastSpellWasKicked => {
                // A spell asks it of its target (Ertai's Trickery).
                let cid = match (ctx.trigger_source, ctx.targets.first()) {
                    (Some(EntityRef::Card(c)), _) | (None, Some(&Target::Permanent(c))) => c,
                    _ => return false,
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.is_kicked_spell(),
                    _ => false,
                })
            }
            Predicate::CastSpellUsedTeamwork => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        card.kicked
                            && matches!(
                                card.definition.kicker_action_cost,
                                Some(crate::card::AdditionalCastCost::TapTotalPower { .. })
                            )
                    }
                    _ => false,
                })
            }
            Predicate::CastSpellWasKickedWith(n) => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.kicked_options.contains(n),
                    _ => false,
                })
            }
            Predicate::ActivationCostHasX => self.activation_cost_has_x(ctx),
            Predicate::CastSpellHasX => {
                // Locate the just-cast spell via the trigger source and
                // peek at its printed mana cost. Used by "whenever you
                // cast a spell with {X} in its cost" Quandrix triggers.
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        card.definition.cost.has_x()
                    }
                    _ => false,
                })
            }
            Predicate::ManaSpentOfColorAtLeast { color, at_least } => {
                ctx.mana_spent_by_color
                    .iter()
                    .find(|(c, _)| c == color)
                    .is_some_and(|(_, n)| *n >= *at_least)
            }
            Predicate::ColorlessManaSpentAtLeast(n) => {
                let colored: u32 = ctx.mana_spent_by_color.iter().map(|(_, k)| *k).sum();
                ctx.mana_spent.saturating_sub(colored) >= *n
            }
            Predicate::SourceCastWithColorSpent { color, at_least } => {
                ctx.source
                    .and_then(|s| self.find_card_anywhere(s))
                    .map(|c| &c.cast_mana_spent_by_color)
                    .and_then(|bc| bc.iter().find(|(c, _)| c == color))
                    .is_some_and(|(_, n)| *n >= *at_least)
            }
            Predicate::SourceCastWithOneColorSpent { at_least } => ctx
                .source
                .and_then(|s| self.find_card_anywhere(s))
                .is_some_and(|c| c.cast_mana_spent_by_color.iter().any(|(_, n)| *n >= *at_least)),
            Predicate::SourceCastInOneColorAtMost => ctx
                .source
                .and_then(|s| self.find_card_anywhere(s))
                .is_some_and(|c| c.cast_mana_spent_by_color.iter().filter(|(_, n)| *n > 0).count() <= 1),
            Predicate::CastSpellSharesChosenColorOfSource => {
                let Some(color) = ctx.source.and_then(|s| self.source_choices(s)).and_then(|c| c.chosen_color) else {
                    return false;
                };
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        self.colors_here(card).contains(&color)
                    }
                    _ => false,
                })
            }
            Predicate::CastSpellNoColoredManaSpent => {
                // Read the just-cast spell's per-color payment off the stack.
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        card.cast_mana_spent_by_color.iter().all(|(_, n)| *n == 0)
                    }
                    _ => false,
                })
            }
            Predicate::CastSpellColorlessManaSpent { spent } => {
                // Colorless {C} spent = total mana spent − the colored breakdown
                // (whatever's left was paid with {C}, incl. for generic pips).
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                let c_spent = self.stack.iter().find_map(|si| match si {
                    StackItem::Spell { card, mana_spent, .. } if card.id == cid => {
                        let colored: u32 =
                            card.cast_mana_spent_by_color.iter().map(|(_, n)| *n).sum();
                        Some(mana_spent.saturating_sub(colored) > 0)
                    }
                    _ => None,
                });
                c_spent.unwrap_or(false) == *spent
            }
            Predicate::CastSpellManaSpentAtLeast(min) => {
                // Prefer the just-cast spell's `StackItem::Spell.mana_spent`; fall
                // back to `ctx.mana_spent` (set at cast-trigger-push time) so Opus
                // filters at `fire_spell_cast_triggers` see the right value.
                if let Some(EntityRef::Card(cid)) = ctx.trigger_source
                    && let Some(ms) = self.stack.iter().find_map(|si| match si {
                        StackItem::Spell { card, mana_spent, .. } if card.id == cid => {
                            Some(*mana_spent)
                        }
                        _ => None,
                    })
                {
                    return ms >= *min;
                }
                ctx.mana_spent >= *min
            }
            Predicate::SourceGainedCounterThisTurn => {
                ctx.source
                    .is_some_and(|cid| self.turn.counter_batches.iter().any(|&(c, _)| c == cid))
            }
            // An exiled or buried card keeps counters of its own (an egg, a flame).
            // CR 608.2h — of a source that has left, as it last was.
            Predicate::SourceHasCountersAtLeast { counter, n } => ctx
                .source
                .and_then(|cid| self.source_or_last_known(cid).or_else(|| self.find_card_anywhere(cid)))
                .map(|c| c.counter_count(*counter) >= *n)
                .unwrap_or(false),
            Predicate::SourceHasKeywordCounter(kw) => ctx
                .source
                .and_then(|cid| self.battlefield_find(cid))
                .is_some_and(|c| c.keyword_counters.get(kw).is_some()),
            Predicate::SourceClassLevelIs(n) => ctx
                .source
                .and_then(|cid| self.battlefield_find(cid))
                .map(|c| c.level() == *n)
                .unwrap_or(false),
            Predicate::SourceClassLevelAtLeast(n) => ctx
                .source
                .and_then(|cid| self.battlefield_find(cid))
                .map(|c| c.level() >= *n)
                .unwrap_or(false),
            Predicate::CastSpellFromExile => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.cast_from_exile,
                    _ => false,
                })
            }
            Predicate::CastSpellFromHand => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.cast_from_hand,
                    _ => false,
                })
            }
            Predicate::TwoShareAllCardTypes(what) => {
                let sets: Vec<Vec<crate::card::CardType>> = self
                    .resolve_selector(what, ctx)
                    .into_iter()
                    .filter_map(|e| match e {
                        EntityRef::Card(id) | EntityRef::Permanent(id) => self.find_card_anywhere(id),
                        _ => None,
                    })
                    .map(|c| {
                        let mut t = c.definition.card_types.clone();
                        t.sort_by_key(|x| format!("{x:?}"));
                        t
                    })
                    .collect();
                sets.iter().enumerate().any(|(i, a)| sets[i + 1..].contains(a))
            }
            Predicate::FirstSpellCastFromExileThisTurn => {
                self.evaluate_predicate(&Predicate::CastSpellFromExile, ctx)
                    && self.players[ctx.controller].spells_cast_from_exile_this_turn == 1
            }
            Predicate::PlayedCardFromExileThisTurn(who) => self.resolve_player(who, ctx).is_some_and(|p| {
                self.players[p].spells_cast_from_exile_this_turn > 0 || self.players[p].played_land_from_exile_this_turn
            }),
            Predicate::CastSpellHasCascade => self.cast_spell_has_cascade(ctx),
            Predicate::CastSpellFromGraveyard => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.cast_from_graveyard,
                    _ => false,
                })
            }
            Predicate::RingTemptedAtLeast { who, n } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].ring_temptations >= *n),
            Predicate::FirstInstantOrSorceryCastFromGraveyardThisTurn => {
                self.evaluate_predicate(&Predicate::CastSpellFromGraveyard, ctx)
                    && self.players[ctx.controller].instants_sorceries_cast_from_graveyard_this_turn == 1
            }
            Predicate::UsedSourcesLibraryTopGrant => {
                let (Some(src), Some(subject)) = (ctx.source, ctx.trigger_source) else {
                    return false;
                };
                let id = match subject {
                    EntityRef::Card(id) | EntityRef::Permanent(id) => id,
                    _ => return false,
                };
                self.players
                    .get(ctx.controller)
                    .is_some_and(|pl| pl.library_top_grant_used == Some((id, src)))
            }
            Predicate::CastSpellFromLibrary => {
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => card.cast_from_library,
                    _ => false,
                })
            }
            Predicate::CastSpellNotOwnedByYou => {
                // Owner ≠ controller of the just-cast spell: compare its
                // `StackItem::Spell.card.owner` with `ctx.controller` (the
                // caster). `false` if the spell can't be found (shouldn't happen
                // during CastSpell trigger dispatch).
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, .. } if card.id == cid => {
                        card.owner != ctx.controller
                    }
                    _ => false,
                })
            }
            Predicate::CastSpellNotOwnedByCaster => {
                // The caster-relative sibling of `CastSpellNotOwnedByYou`:
                // both sides are read off the stack item, so an `AnyPlayer`
                // listener (Gonti, Night Minister) judges the real caster
                // rather than its own controller.
                let Some(EntityRef::Card(cid)) = ctx.trigger_source else {
                    return false;
                };
                self.stack.iter().any(|si| match si {
                    StackItem::Spell { card, caster, .. } if card.id == cid => {
                        card.owner != *caster
                    }
                    _ => false,
                })
            }
            Predicate::SameNamedInZoneAtLeast { who, zone, at_least } => {
                // The resolving spell's name from `ctx.source_name` (stamped by
                // `for_spell_with_source`; the card is in no zone mid-resolution).
                // Falls back to `ctx.source`'s battlefield entry for activated
                // abilities, which don't stamp it (Page, Loose Leaf's Grandeur
                // cost gate).
                let target_name = ctx.source_name.or_else(|| {
                    ctx.source.and_then(|cid| {
                        self.battlefield
                            .find_by_id(cid)
                            .map(|c| c.definition.name)
                    })
                });
                let Some(target_name) = target_name else {
                    return false;
                };
                let Some(seat) = self.resolve_player(who, ctx) else {
                    return false;
                };
                let n = self.evaluate_value(at_least, ctx).max(0) as usize;
                let count = match zone {
                    crate::card::Zone::Graveyard => self.players[seat]
                        .graveyard
                        .iter()
                        .filter(|c| c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Hand => self.players[seat]
                        .hand
                        .iter()
                        .filter(|c| c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Library => self.players[seat]
                        .library
                        .iter()
                        .filter(|c| c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Exile => self
                        .exile
                        .iter()
                        .filter(|c| c.owner == seat && c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Battlefield => self
                        .battlefield
                        .iter()
                        .filter(|c| c.controller == seat && c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Ante => self.players[seat]
                        .ante
                        .iter()
                        .filter(|c| c.definition.name == target_name)
                        .count(),
                    crate::card::Zone::Stack | crate::card::Zone::Command => 0,
                };
                count >= n
            }
            Predicate::CausedByOpponentSpellOrAbility => self
                .resolution_causer
                .is_some_and(|c| self.opponents_of(ctx.controller).contains(&c)),
            // Stamped from the resolving spell's `cast_from_graveyard` flag;
            // false outside a spell resolution ("cast from a graveyard" is a
            // spell-only concept). It read `!cast_from_hand`, which a cast
            // from exile, the library or the command zone also satisfies.
            Predicate::CastFromGraveyard => ctx.cast_from_graveyard,
            Predicate::IsFirstCombatPhaseThisTurn => self.combat_phases_this_turn <= 1,
            Predicate::CombatPhaseNumberIs(n) => self.combat_phases_this_turn == *n,
            Predicate::IsFirstEndStepThisTurn => self.end_steps_this_turn <= 1,
            Predicate::IsFirstUpkeepThisTurn => self.upkeep_steps_this_turn <= 1,
            Predicate::TriggerSourceFirstTappedThisTurn => match ctx.trigger_source {
                Some(EntityRef::Permanent(id)) | Some(EntityRef::Card(id)) => self
                    .battlefield_find(id)
                    .is_some_and(|c| c.tapped_this_turn && !c.tapped_again_this_turn),
                _ => false,
            },
            Predicate::AnOpponentCastASpellThisTurn => self
                .opponents_of(ctx.controller)
                .into_iter()
                .any(|p| self.players[p].spells_cast_this_game_turn > 0),
            Predicate::AnOpponentIsAttacked => {
                let me = ctx.controller;
                self.attacking.iter().any(|a| self.defender_for(a.target).is_some_and(|d| d != me && !self.same_team(d, me)))
            }
            Predicate::PlayerAttackedYouThisTurn(who) => self
                .resolve_player(who, ctx)
                .and_then(|p| self.players.get(p))
                .is_some_and(|p| p.attacked_players_this_turn.contains(&ctx.controller)),
            Predicate::APlayerAttackedYouLastTurn => {
                self.players.iter().any(|p| p.attacked_players_this_turn.contains(&ctx.controller))
            }
            Predicate::CounterPutOnCreatureThisTurn => self.counter_on_creature.is_some_and(|(t, m)| {
                t == self.turn_number && m & 1u64.checked_shl(ctx.controller as u32).unwrap_or(0) != 0
            }),
            // The placer's bit, 32 up (`counter_on_creature`).
            Predicate::PlusOneCounterPutOnCreatureThisTurn => self.counter_on_creature.is_some_and(|(t, m)| {
                t == self.turn_number && m & 1u64.checked_shl(32 + ctx.controller as u32).unwrap_or(0) != 0
            }),
            Predicate::CastFromHand => {
                // Inverse of CastFromGraveyard. Triggers / activated
                // abilities default `cast_from_hand` to `true` which
                // matches their non-spell-resolution context.
                ctx.cast_from_hand
            }
            Predicate::SacrificedWasArtifact => {
                self.sacrificed_was_artifact.unwrap_or(false)
            }
            Predicate::SacrificedWasOutlaw => {
                self.sacrificed_was_outlaw.unwrap_or(false)
            }
            Predicate::SacrificedWasSuspected => self.scratch.sacrificed_was_suspected.unwrap_or(false),
            Predicate::SacrificedWasModified => self.scratch.sacrificed_was_modified,
            Predicate::SacrificedWasVehicle => {
                self.sacrificed_was_vehicle.unwrap_or(false)
            }
            Predicate::SacrificedWasColor(color) => self
                .sacrificed_colors
                .as_ref()
                .is_some_and(|cs| cs.contains(color)),
            Predicate::LastDiscardedWasMulticolored => {
                self.last_discarded_was_multicolored.unwrap_or(false)
            }
            Predicate::LastDiscardedWasColor(c) => {
                self.discarded_this_resolution() && self.turn.last_discarded_colors.contains(c)
            }
            Predicate::TriggerSourceEnteredStraightFromGraveyard => {
                let Some(cid) = ctx.trigger_source.and_then(|e| e.as_card_id()) else { return false };
                self.entered_from_graveyard_this_turn.contains(&cid)
                    && !self.battlefield_find(cid).is_some_and(|c| c.entered_by_cast)
            }
            Predicate::TriggerSourceEnteredFromGraveyard => {
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.entered_from_graveyard_this_turn.contains(&cid)
                    || self.battlefield_find(cid).is_some_and(|c| c.cast_from_graveyard)
            }
            Predicate::AnOpponentHadCreaturesEnterAtLeast(n) => self.living_seats().any(|q| {
                q != ctx.controller
                    && !self.same_team(q, ctx.controller)
                    && self.players[q].creatures_entered_this_turn.len() >= *n as usize
            }),
            Predicate::TriggerSourceHadCounters => {
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.died_card_snapshots
                    .get(&cid)
                    .is_some_and(|c| c.has_any_counter())
            }
            Predicate::TriggerSourceHadCounter(kind) => {
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.died_card_snapshots.get(&cid).is_some_and(|c| c.counter_count(*kind) > 0)
            }
            Predicate::TriggerSourceEnteredByCast => {
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.battlefield_find(cid).is_some_and(|c| c.entered_by_cast)
            }
            Predicate::TriggerSourceCastWithManaSpent => {
                let cid = match ctx.trigger_source {
                    Some(EntityRef::Card(c)) | Some(EntityRef::Permanent(c)) => c,
                    _ => return false,
                };
                self.battlefield_find(cid).is_some_and(|c| c.entered_by_cast && c.cast_mana_spent > 0)
            }
            // CR 903.3 — "a commander" is any player's: a stolen commander
            // counts for its new controller.
            Predicate::YouControlACommander => self
                .battlefield
                .iter()
                .any(|c| c.controller == ctx.controller && self.is_commander_instance(c)),
            Predicate::DamagedByRedSpellThisTurn => {
                self.turn.last_red_spell_damager.iter().any(|(v, _)| *v == ctx.controller)
            }
            Predicate::ChosenColorLeadsForChosenPlayer => {
                let Some(me) = ctx.source.and_then(|s| self.source_or_last_known(s)) else { return false };
                let (Some(color), Some(seat)) = (me.chosen_color, me.chosen_player) else { return false };
                let tally = |k: crate::mana::Color| {
                    self.battlefield
                        .iter()
                        .filter(|c| c.controller == seat && !c.is_token && self.color_set_here(c).contains(k))
                        .count()
                };
                let mine = tally(color);
                crate::mana::Color::ALL.into_iter().all(|k| k == color || tally(k) < mine)
            }
            Predicate::TwoCardsInHandShareAColor => {
                let mut seen = crate::mana::ColorSet::empty();
                self.players[ctx.controller].hand.iter().any(|c| {
                    let colors = self.off_battlefield_colors(c);
                    let shared = colors.iter().any(|k| seen.contains(k));
                    seen = seen.union(colors);
                    shared
                })
            }
            Predicate::CastConditionHeld => {
                ctx.cast_condition_held
                    || ctx.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| c.cast_condition_held)
            }
            Predicate::UsedGraveyardThisTurn { who } => self
                .resolve_players(who, ctx)
                .iter()
                .any(|&p| self.players[p].used_graveyard_this_turn),
            Predicate::PlayerControlsACommander { who } => {
                let seats = self.resolve_players(who, ctx);
                !seats.is_empty()
                    && seats.iter().all(|&p| {
                        self.battlefield.iter().any(|c| c.controller == p && self.is_commander_instance(c))
                    })
            }
            Predicate::SourceWasNthSpellThisTurn(n) => ctx.source.is_some_and(|src| {
                let cast = &self.players[ctx.controller].spell_ids_cast_this_turn;
                cast.iter().rposition(|id| *id == src) == (*n as usize).checked_sub(1)
            }),
            Predicate::SpellWasKickedWith(n) => ctx.kicked_options.contains(n),
            Predicate::SpellWasKicked => {
                // CR 702.32 — true iff the kicker cost was paid at cast
                // time. Stamped onto `ctx.kicked` from the resolving
                // `CardInstance.kicked` flag; an ability of the permanent it
                // became asks the permanent (Skizzik's end step).
                ctx.kicked || ctx.source.and_then(|s| self.battlefield_find(s)).is_some_and(|c| c.kicked)
            }
            Predicate::SpellWasBargained => {
                // CR 702.176 — true iff the Bargain cost was paid (an
                // artifact/enchantment/token sacrificed) at cast time.
                ctx.bargained
            }
            Predicate::SpellWasMadness => ctx.cast_via_madness,
            Predicate::CastFromOutsideHand => !ctx.cast_from_hand && !ctx.spell_is_copy,
            Predicate::SpellWasCastFromExile => ctx.spell_cast_from_exile,
            Predicate::CastImmediatelyThisResolution => self.scratch.cast_immediately_this_resolution,
            Predicate::SpellWasMayhem => {
                // CR 702.187 — true iff this spell was cast from the graveyard
                // for its Mayhem cost.
                ctx.cast_via_mayhem
            }
            Predicate::SpellWasWaterbend => {
                // CR 701.67 — true iff this spell's optional waterbend cost was paid.
                ctx.cast_via_waterbend
            }
            Predicate::SpellCollectedEvidence => {
                // CR 701.59 — true iff this spell's "collect evidence" cost was paid.
                ctx.cast_collected_evidence
            }
            Predicate::CounterWouldLand { what, kind } => {
                self
                        .resolve_selector(what, ctx)
                        .into_iter()
                        .filter_map(|e| e.as_permanent_id())
                        .any(|cid| self.battlefield_find(cid).is_some() && self.scaled_counter_count_on(cid, *kind, 1) > 0)
            }
            Predicate::AttackerOfTriggererPtEqualsSourceChosenNumber => {
                let seat = match ctx.trigger_source {
                    Some(EntityRef::Player(p)) => Some(p),
                    _ => self.trigger_event_player_scratch,
                };
                let n = ctx.source.and_then(|s| self.source_choices(s)).and_then(|c| c.chosen_number);
                let (Some(seat), Some(n)) = (seat, n) else { return false };
                let n = n as i32;
                self.attacking.iter().any(|a| {
                    a.target == crate::game::AttackTarget::Player(seat)
                        && self
                            .battlefield_find(a.attacker)
                            .is_some_and(|c| self.effective_power(c) == n || self.effective_toughness(c) == n)
                })
            }
            Predicate::SourceDoneThisTurn => ctx
                .source
                .is_some_and(|s| self.triggered_once_per_turn_used.contains(&(s, crate::game::DONE_THIS_TURN_SLOT))),
            Predicate::SourceTriggerUsedThisTurn(i) => ctx
                .source
                .is_some_and(|s| self.triggered_once_per_turn_used.contains(&(s, *i as usize))),
            Predicate::SourceGiftPromised => {
                // CR 702.165 — read the source permanent's persisted gift flag.
                ctx.source
                    .and_then(|s| self.battlefield_find(s))
                    .is_some_and(|c| c.gift_promised)
            }
            Predicate::LastDiscardedManaValueAtMost(n) => {
                // A discard must have happened this resolution and its MV ≤ n.
                self.last_discarded_mana_value.is_some_and(|mv| mv <= *n)
            }
            Predicate::OwnExiledAdventureCard => {
                // CR 716 — the controller owns a card in exile on an Adventure.
                let owner = ctx.controller;
                self.exile.iter().any(|c| c.owner == owner && c.on_adventure)
            }
            Predicate::CastSpellTargetsSource => {
                // CR 702.85 — Heroic. The just-cast spell (trigger source,
                // a card on the stack) targets this trigger's own source.
                match (ctx.source, ctx.trigger_source) {
                    (Some(src), Some(EntityRef::Card(spell_id))) => {
                        self.stack.iter().any(|si| match si {
                            StackItem::Spell { card, target, additional_targets, .. }
                                if card.id == spell_id =>
                            {
                                target
                                    .iter()
                                    .chain(additional_targets.iter())
                                    .any(|t| matches!(t, Target::Permanent(p) if *p == src))
                            }
                            _ => false,
                        })
                    }
                    _ => false,
                }
            }
            Predicate::OpponentControlsAtLeastMoreLands(n) => {
                let you = ctx.controller;
                let lands = |s: usize| self.lands_controlled_by(s) as u32;
                let mine = lands(you);
                self.opponents_of(you).into_iter().any(|o| lands(o) >= mine + *n)
            }
            Predicate::OpponentControlsMoreLandsThanYou => {
                // Any opponent still in the game with strictly more lands than you.
                let you = ctx.controller;
                let mine = self.lands_controlled_by(you);
                self.opponents_of(you).into_iter().any(|o| self.lands_controlled_by(o) > mine)
            }
            Predicate::ForAnyPlayer { who, pred } => self.resolve_players(who, ctx).into_iter().any(|p| {
                let bound = EffectContext { trigger_source: Some(EntityRef::Player(p)), ..ctx.clone() };
                self.evaluate_predicate(pred, &bound)
            }),
            Predicate::AnOpponentHasMoreLife => {
                let you = ctx.controller;
                let your_life = self.players[you].life;
                self.players.iter().enumerate().any(|(i, p)| {
                    i != you && !p.eliminated && !self.same_team(i, you) && p.life > your_life
                })
            }
            Predicate::AnOpponentControlsMoreCreatures => {
                let you = ctx.controller;
                let count_creatures = |seat: usize, g: &Self| {
                    g.battlefield
                        .iter()
                        .filter(|c| c.controller == seat && self.computed_is_creature(c))
                        .count()
                };
                let your_creatures = count_creatures(you, self);
                (0..self.players.len()).any(|i| {
                    i != you
                        && !self.players[i].eliminated
                        && !self.same_team(i, you)
                        && count_creatures(i, self) > your_creatures
                })
            }
            Predicate::AnOpponentControlsAtLeast { filter, n } => {
                self.an_opponent_controls_at_least(ctx.controller, filter, *n, ctx.source)
            }
            Predicate::OnePlayerHasMostCardsInHand => {
                let mut sizes = self.living_seats().map(|p| self.players[p].hand.len());
                let mut best = sizes.next().unwrap_or(0);
                let mut ties = 1;
                for n in sizes {
                    if n > best {
                        (best, ties) = (n, 1);
                    } else if n == best {
                        ties += 1;
                    }
                }
                ties == 1
            }
            Predicate::AnOpponentHasMoreCardsInHand => {
                let you = ctx.controller;
                let your_hand = self.players[you].hand.len();
                self.players.iter().enumerate().any(|(i, p)| {
                    i != you && !p.eliminated && !self.same_team(i, you) && p.hand.len() > your_hand
                })
            }
            Predicate::AnOpponentHasAtLeastAsManyCardsInHand => {
                let you = ctx.controller;
                let your_hand = self.players[you].hand.len();
                self.players.iter().enumerate().any(|(i, p)| {
                    i != you && !p.eliminated && !self.same_team(i, you) && p.hand.len() >= your_hand
                })
            }
            Predicate::CovenActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.distinct_creature_powers(p, 3) >= 3
            }
            Predicate::OilActivityThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].oil_activity_this_turn),
            Predicate::CorruptedActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.players.iter().enumerate().any(|(i, pl)| {
                    i != p && !pl.eliminated && !self.same_team(i, p) && self.effective_poison(i) >= 3
                })
            }
            Predicate::ControlsGreatestPowerCreature { who }
            | Predicate::ControlsGreatestToughnessCreature { who } => {
                let by_toughness = matches!(p, Predicate::ControlsGreatestToughnessCreature { .. });
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let powers: Vec<(usize, i32)> = self
                    .battlefield
                    .iter()
                    .filter(|c| self.computed_is_creature(c))
                    .filter_map(|c| {
                        self.computed_permanent(c.id)
                            .map(|cp| (c.controller, if by_toughness { cp.toughness } else { cp.power }))
                    })
                    .collect();
                let Some(max) = powers.iter().map(|(_, pow)| *pow).max() else { return false };
                powers.iter().any(|(ctrl, pow)| *ctrl == p && *pow >= max)
            }
            Predicate::AttackingAlone => self.attacking.len() + usize::from(self.scratch.team_attack_share.unwrap_or(0)) == 1,
            Predicate::TriggerSourceAttacksItsPlayerAlone => {
                let Some(id) = self
                    .resolve_selector(&crate::effect::Selector::TriggerSource, ctx)
                    .into_iter()
                    .find_map(|e| e.as_permanent_id())
                else {
                    return false;
                };
                match self.attacking.iter().find(|a| a.attacker == id).map(|a| a.target) {
                    Some(t @ crate::game::types::AttackTarget::Player(_)) => {
                        self.attacking.iter().filter(|a| a.target == t).count() == 1
                    }
                    _ => false,
                }
            }
            Predicate::NonlandsShareAnInitial(n) => super::names::most_with_one_initial(
                self.battlefield.iter().filter(|c| !self.is_land_now(c)).map(|c| c.definition.name),
            ) >= usize::from(*n),
            Predicate::YourNamesSpellTheAlphabet => super::names::pangram(
                self.battlefield.iter().filter(|c| c.controller == ctx.controller).map(|c| c.definition.name),
            ),
            Predicate::AttackingWithAtLeast(n) => self.attacking.len() as u32 >= *n,
            Predicate::AttackedWithTotalPowerAtLeast { who, at_least } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let total: i32 = self
                    .attacking
                    .iter()
                    .filter_map(|a| self.battlefield_find(a.attacker).map(|c| (a.attacker, c.controller)))
                    .filter(|(_, ctrl)| *ctrl == p)
                    .filter_map(|(id, _)| self.computed_permanent(id).map(|cp| cp.power.max(0)))
                    .fold(0i32, i32::saturating_add);
                total as u32 >= *at_least
            }
            Predicate::AttackedWithCountAtLeast { who, at_least } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let count = self
                    .attacking
                    .iter()
                    .filter(|a| self.battlefield_find(a.attacker).is_some_and(|c| c.controller == p))
                    .count();
                count as u32 >= *at_least
            }
            // CR 506.2 — the same count, restricted to the attackers pointed
            // at one defender. A Battle is attacked in its own right, so it is
            // never "attacking you" however the protector is set.
            Predicate::AttackedDefenderWithCountAtLeast {
                who,
                defender,
                at_least,
                include_planeswalkers,
            } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let Some(d) = self.resolve_player(defender, ctx) else { return false };
                // One that has left the battlefield since still attacked them
                // (Mangara, the Diplomat, 2020-06-23).
                let left = self.on_active_team(p).then_some(&self.left_while_attacking);
                let count = self
                    .attacking
                    .iter()
                    .filter(|a| {
                        self.battlefield_find(a.attacker).is_some_and(|c| c.controller == p)
                    })
                    .chain(left.into_iter().flat_map(|l| l.iter()))
                    .filter(|a| match a.target {
                        crate::game::types::AttackTarget::Player(seat) => seat == d,
                        crate::game::types::AttackTarget::Planeswalker(pw) => {
                            *include_planeswalkers
                                && self.battlefield_find(pw).is_some_and(|c| c.controller == d)
                        }
                        crate::game::types::AttackTarget::Battle(_) => false,
                    })
                    .count();
                count as u32 >= *at_least
            }
            Predicate::AnAttackedPlayerHasPoisonAtLeast { at_least } => self.attacking.iter().any(|a| {
                matches!(a.target, crate::game::types::AttackTarget::Player(p)
                    if p < self.players.len() && self.effective_poison(p) >= *at_least)
            }),
            Predicate::AttackedWithCreatureMatching { who, filter } => {
                self.attackers_matching_count(who, filter, ctx) > 0
            }
            Predicate::AttackedWithTypeThisTurn { who, ty, n } => self.resolve_player(who, ctx).is_some_and(|p| {
                let pl = &self.players[p];
                let typed = pl.attacked_types_this_turn.iter().find(|(k, _)| k == ty).map_or(0, |&(_, c)| c);
                typed.saturating_add(pl.attacked_changelings_this_turn) >= *n
            }),
            Predicate::PlayerAttackedByMatching { player, filter } => {
                let Some(q) = self.resolve_player(player, ctx) else { return false };
                let at_q = |a: &&crate::game::types::Attack| a.target == crate::game::types::AttackTarget::Player(q);
                self.attacking.iter().filter(at_q).any(|a| {
                    self.battlefield_find(a.attacker).is_some_and(|c| c.controller == ctx.controller)
                        && self.evaluate_requirement_static(
                            filter,
                            &Target::Permanent(a.attacker),
                            ctx.controller,
                            ctx.source,
                        )
                })
                // CR 608.2h — or did, as it left combat (Zurzoth's Devil).
                || self.left_while_attacking.iter().filter(at_q).any(|a| {
                    self.departed_snapshot(a.attacker).is_some_and(|c| {
                        c.controller == ctx.controller && self.evaluate_requirement_on_card(filter, c, ctx.controller)
                    })
                })
            }
            Predicate::CommittedCrimeThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].committed_crime_this_turn),
            Predicate::FaceDownEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].face_down_entered_this_turn),
            Predicate::FaceDownActivityThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].face_down_activity_this_turn),
            Predicate::UnlockedDoorsControlledAtLeast { who, count } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let total: u32 = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == p && c.definition.room.is_some())
                    .map(|c| c.unlocked_doors.count_ones())
                    .sum();
                total >= *count
            }
            Predicate::DistinctUnlockedDoorNamesAtLeast { who, count } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let mut names: Vec<&str> = Vec::new();
                for c in self.battlefield.iter().filter(|c| c.controller == p) {
                    let Some(doors) = c.definition.room.as_ref() else { continue };
                    for (bit, door) in [(1u8, &doors.left), (2u8, &doors.right)] {
                        if c.unlocked_doors & bit != 0 && !names.contains(&door.name.as_str()) {
                            names.push(door.name.as_str());
                        }
                    }
                }
                names.len() as u32 >= *count
            }
            Predicate::ControlsOutlaw { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.battlefield.iter().any(|c| c.controller == p && card_is_outlaw(c))
            }
            Predicate::FirstSpellYouCastThisGame => !self.players[ctx.controller].cast_a_spell_this_game,
            Predicate::ThisSpellWasYourFirstThisGame => {
                ctx.source.is_some() && self.players[ctx.controller].first_spell_this_game == ctx.source
            }
            Predicate::CardsExiledWithSourceShareCardType => {
                let mut linked = self.exile.iter().filter(|c| c.exiled_with.is_some() && c.exiled_with == ctx.source);
                let Some(first) = linked.next() else { return true };
                let mut shared = first.definition.card_types.clone();
                linked.for_each(|c| shared.retain(|t| c.definition.card_types.contains(t)));
                !shared.is_empty()
            }
            Predicate::NoPermanentLeftBattlefieldThisTurn => {
                !self.players.iter().any(|pl| pl.permanent_left_battlefield_this_turn)
            }
            Predicate::RevoltActive { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].permanent_left_battlefield_this_turn),
            Predicate::CreatureLeftBattlefieldThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].creature_left_battlefield_this_turn),
            Predicate::BentAllFourThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].bends_this_turn == 0b1111),
            // CR 800.4a — a departed seat controls nothing and is no player.
            Predicate::AnyPlayerControlsNoCreatures => self.living_seats().any(|seat| {
                !self.battlefield.iter().any(|c| c.controller == seat && self.computed_is_creature(c))
            }),
            Predicate::VoidActive { who } => {
                self.nonland_permanent_left_bf_this_turn
                    || self
                        .resolve_player(who, ctx)
                        .is_some_and(|p| self.players[p].warped_spell_this_turn)
            }
            Predicate::DeliriumActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.delirium_active(p)
            }
            Predicate::DescendActive { who, count } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.players[p]
                    .graveyard
                    .iter()
                    .filter(|c| !c.is_token && c.definition.is_permanent())
                    .count()
                    >= *count as usize
            }
            Predicate::DescendedThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].descended_this_turn),
            Predicate::ArtifactEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].artifacts_entered_this_turn > 0),
            Predicate::FoodEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].foods_entered_this_turn > 0),
            Predicate::OwnsSourceNamedCardInEveryZone { who } => {
                let (Some(seat), Some(src)) = (self.resolve_player(who, ctx), ctx.source) else {
                    return false;
                };
                let Some(name) = self.find_card_anywhere(src).map(|c| c.definition.name) else {
                    return false;
                };
                let owned = |c: &crate::card::CardInstance| {
                    c.owner == seat && c.definition.name == name
                };
                self.exile.iter().any(owned)
                    && self.players[seat].hand.iter().any(owned)
                    && self.players[seat].graveyard.iter().any(owned)
                    && self.battlefield.iter().any(owned)
            }
            Predicate::PlaneswalkerEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].planeswalkers_entered_this_turn > 0),
            Predicate::CreatureEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| !self.players[p].creatures_entered_this_turn.is_empty()),
            Predicate::AnotherCreatureEnteredThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| {
                    self.players[p]
                        .creatures_entered_this_turn
                        .iter()
                        .any(|id| Some(*id) != ctx.source)
                }),
            Predicate::ControlledAsItLeft { filter } => {
                let me = ctx.controller;
                self.battlefield.iter().any(|c| {
                    c.controller == me
                        && Some(c.id) != ctx.source
                        && self.evaluate_requirement_static_on(filter, c, me, ctx.source)
                }) || self.died_card_snapshots.values().any(|c| {
                    c.controller == me && Some(c.id) != ctx.source && self.evaluate_requirement_on_card(filter, c, me)
                })
            }
            Predicate::SourceFoughtThisCombat => ctx.source.is_some_and(|s| {
                self.is_or_was_attacking(s) || self.combat_blocks().iter().any(|(b, _)| *b == s)
            }),
            Predicate::TriggerSourceNameUniqueAmongYourCreatures => {
                let Some(id) = ctx.trigger_source.and_then(|e| e.as_card_id()) else { return false };
                let Some(name) = self.find_card_anywhere(id).map(|c| c.definition.name) else { return false };
                // A nameless creature shares a name with nothing (CR 201.2b).
                if name.is_empty() {
                    return true;
                }
                let me = ctx.controller;
                // One that left and came back is another creature, of that name (CR 400.7).
                let again = ctx.trigger_source_gone == Some(id);
                !self.battlefield.iter().any(|c| {
                    (c.id != id || again) && c.controller == me && self.computed_is_creature(c) && c.definition.name == name
                }) && !self.players[me]
                    .graveyard
                    .iter()
                    .any(|c| self.computed_is_creature(c) && c.definition.name == name)
            }
            Predicate::AnOpponentsTopCardSharesCardTypeWith(sel) => self.an_opponents_top_card_shares_type(sel, ctx),
            Predicate::CelebrationActive { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].nonland_permanents_entered_this_turn >= 2),
            Predicate::ThresholdActive { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].graveyard_card_count() >= 7),
            Predicate::MetalcraftActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                // CR 613 — "three or more artifacts" counts the *computed* type
                // line (Mycosynth Lattice turns Metalcraft on). The layer read is
                // second and gated: a real artifact is already `true` printed, and
                // the memo-backed `card_type_change_unscoped` is `false` on almost
                // every board. Stops at three.
                let typed = self.card_type_change_unscoped();
                let mut n = 0;
                for c in self.battlefield.iter().filter(|c| c.controller == p) {
                    let artifact = self.computed_has_card_type(c, crate::card::CardType::Artifact)
                        || (typed
                            && self.computed_permanent(c.id).is_some_and(|cp| {
                                cp.card_types().contains(&crate::card::CardType::Artifact)
                            }));
                    if artifact {
                        n += 1;
                        if n >= 3 {
                            break;
                        }
                    }
                }
                n >= 3
            }
            Predicate::FerociousActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == p && self.computed_is_creature(c))
                    .any(|c| self.computed_permanent(c.id).is_some_and(|cp| cp.power >= 4))
            }
            Predicate::StackIsEmpty => self.stack.is_empty(),
            Predicate::PlaneswalkedToSourceThisTurn => ctx.source.is_some_and(|s| self.turn.planeswalked_to.contains(&s)),
            Predicate::ThereIsAMonarch => self.monarch.is_some(),
            Predicate::MaxHandSizeIsOdd { who } => {
                self.resolve_player(who, ctx).and_then(|p| self.effective_max_hand_size(p)).is_some_and(|n| n != 7)
            }
            Predicate::HellbentActive { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].hand.is_empty()),
            Predicate::FormidableActive { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let total: i32 = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == p && self.computed_is_creature(c))
                    .filter_map(|c| self.computed_permanent(c.id).map(|cp| cp.power))
                    .fold(0i32, i32::saturating_add);
                total >= 8
            }
            Predicate::ControlsEachGreatestPowerCreature { who } => {
                let Some(p) = self.resolve_player(who, ctx) else { return false };
                let powers: Vec<(usize, i32)> = self
                    .battlefield
                    .iter()
                    .filter(|c| self.computed_is_creature(c))
                    .filter_map(|c| self.computed_permanent(c.id).map(|cp| (c.controller, cp.power)))
                    .collect();
                let Some(best) = powers.iter().map(|(_, pw)| *pw).max() else { return true };
                powers.iter().all(|(ctrl, pw)| *pw < best || *ctrl == p)
            }
            Predicate::ActivatedLoyaltyThisTurn { who } => self
                .resolve_player(who, ctx)
                .is_some_and(|p| self.players[p].activated_loyalty_this_turn),
            Predicate::IncrementSatisfied => {
                // SOS Increment: "if the mana spent is greater than this
                // creature's power or toughness, put a +1/+1 counter on it" — the
                // clauses are OR'd. Evaluated against the listening permanent.
                let Some(source_id) = ctx.source else {
                    return false;
                };
                let Some(source_card) = self.battlefield_find(source_id) else {
                    // If the Increment-bearing creature already left
                    // the battlefield (e.g. countered cast that resolved
                    // a removal spell first), the trigger no-ops.
                    return false;
                };
                // Resolve mana_spent the same way as
                // `CastSpellManaSpentAtLeast` — prefer the stack item
                // if the spell hasn't resolved yet, otherwise fall back
                // to `ctx.mana_spent`.
                let mana_spent = if let Some(EntityRef::Card(cid)) = ctx.trigger_source {
                    self.stack
                        .iter()
                        .find_map(|si| match si {
                            StackItem::Spell { card, mana_spent, .. } if card.id == cid => {
                                Some(*mana_spent)
                            }
                            _ => None,
                        })
                        .unwrap_or(ctx.mana_spent)
                } else {
                    ctx.mana_spent
                };
                // Use the fully-computed stats so continuous effects
                // (anthems, static pumps from other permanents) are
                // reflected — `CardInstance::power()` only sees counters
                // and self-pumps.
                let (p, t) = self
                    .computed_permanent(source_id)
                    .map(|cp| (cp.power, cp.toughness))
                    .unwrap_or_else(|| (source_card.power(), source_card.toughness()));
                (mana_spent as i32 > p) || (mana_spent as i32 > t)
            }
        }
    }

    // ── Requirement evaluation (unchanged API) ──────────────────────────────

    /// Its base power now, or as it left (CR 608.2h): a `*/*`'s is on the snapshot (`lki_clone`).
    pub(crate) fn last_known_base_power(&self, id: CardId) -> Option<i32> {
        if self.battlefield_find(id).is_none()
            && let Some(snap) = self.lki_snapshot(id).or_else(|| self.leaves_bf_lki.get(&id))
            && snap.definition.dynamic_pt.is_some()
        {
            return Some(snap.definition.power);
        }
        self.lki_snapshot(id).or_else(|| self.find_card_anywhere(id)).map(|c| self.base_pt_of(c).0)
    }

    /// Last-known-information-aware power of `src`: its live battlefield power
    /// if present, else the `leaves_bf_lki` snapshot of a just-died source.
    /// Powers source-power-relative filters that resolve in a death trigger.
    pub(crate) fn source_power_lki(&self, src: CardId) -> Option<i32> {
        if let Some(c) = self.battlefield_find(src) {
            return Some(self.effective_power(c));
        }
        self.leaves_bf_lki.get(&src).map(|snap| snap.power())
    }

    /// The caster (controller) of the spell with id `cid` if it's on the stack.
    /// CR 506 — `cid` reached a graveyard at or after the mark the latest
    /// combat's beginning left on its turn tally.
    pub(crate) fn put_into_graveyard_this_combat(&self, cid: CardId) -> bool {
        self.players.iter().any(|p| {
            p.graveyard_ids_this_turn.iter().position(|id| *id == cid).is_some_and(|i| i >= p.graveyard_ids_at_combat as usize)
        })
    }

    pub(crate) fn stack_spell_card(&self, cid: CardId) -> Option<&crate::card::CardInstance> {
        self.stack.iter().find_map(|si| match si {
            StackItem::Spell { card, .. } if card.id == cid => Some(&**card),
            _ => None,
        })
    }

    pub(crate) fn stack_spell_caster(&self, cid: CardId) -> Option<usize> {
        self.stack.iter().find_map(|si| match si {
            StackItem::Spell { card, caster, .. } if card.id == cid => Some(*caster),
            _ => None,
        })
    }

    /// CR 601.2c — check the `SameControllerAsTargetSlot` constraints in `req`
    /// against an explicit slot vector, for the `&self` auto-target walkers
    /// that can't stamp `target_slots_scratch`.
    /// CR 601.2c — `R::SlotsTotalManaValueAtMost`: the candidate's mana
    /// value plus every other chosen slot's is at most `cap`.
    pub(crate) fn slots_total_mana_value_ok(&self, cap: u32, target: &Target, slots: &[Option<Target>]) -> bool {
        let mv = |t: &Target| match t {
            Target::Permanent(id) => self.find_card_anywhere(*id).map_or(0, |c| self.zone_mana_value(c)),
            Target::Player(_) => 0,
        };
        let others = slots.iter().flatten().filter(|t| *t != target).map(mv).fold(0u32, u32::saturating_add);
        mv(target).saturating_add(others) <= cap
    }

    /// [`Self::slots_total_mana_value_ok`] over power: a permanent's computed
    /// power, a card elsewhere its printed power (negative counts as 0).
    pub(crate) fn slots_total_power_ok(&self, cap: u32, target: &Target, slots: &[Option<Target>]) -> bool {
        let others = slots.iter().flatten().filter(|t| *t != target).map(|t| self.slot_power(t)).fold(0u32, u32::saturating_add);
        self.slot_power(target).saturating_add(others) <= cap
    }

    /// A target's power for a total-power budget.
    pub(crate) fn slot_power(&self, t: &Target) -> u32 {
        let Target::Permanent(id) = t else { return 0 };
        let p = match self.computed_permanent(*id) {
            Some(cp) => cp.power,
            None => self.off_battlefield_pt(*id, true).unwrap_or(0),
        };
        p.max(0) as u32
    }

    pub(crate) fn cross_slot_targets_ok(
        &self,
        req: &SelectionRequirement,
        target: &Target,
        slots: &[Option<Target>],
    ) -> bool {
        use SelectionRequirement as R;
        match req {
            R::And(a, b) => {
                self.cross_slot_targets_ok(a, target, slots)
                    && self.cross_slot_targets_ok(b, target, slots)
            }
            R::SlotsTotalManaValueAtMost(cap) => self.slots_total_mana_value_ok(*cap, target, slots),
            R::SlotsTotalPowerAtMost(cap) => self.slots_total_power_ok(*cap, target, slots),
            R::TargetsTakeDistinctTypeSlots(types) => self.targets_take_distinct_type_slots(types, target, slots),
            // No source here: the X form is concretized by every caller
            // that has one (`resolve_x`); unresolved, only its own MV counts.
            R::SlotsTotalManaValueAtMostX => true,
            R::SameControllerAsTargetSlot(slot) => {
                let ctrl_of = |t: &Target| match t {
                    Target::Permanent(cid) => self
                        .battlefield_find(*cid)
                        .map(|c| c.controller)
                        .or_else(|| self.stack_spell_caster(*cid)),
                    Target::Player(p) => Some(*p),
                };
                match slots.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) => ctrl_of(other).is_some() && ctrl_of(other) == ctrl_of(target),
                    None => true,
                }
            }
            R::DifferentControllerFromTargetSlot(slot) => {
                let ctrl_of = |t: &Target| match t {
                    Target::Permanent(cid) => self
                        .battlefield_find(*cid)
                        .map(|c| c.controller)
                        .or_else(|| self.stack_spell_caster(*cid)),
                    Target::Player(p) => Some(*p),
                };
                match slots.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) if other != target => ctrl_of(other) != ctrl_of(target),
                    _ => true,
                }
            }
            R::Or(a, b) => {
                self.cross_slot_targets_ok(a, target, slots)
                    || self.cross_slot_targets_ok(b, target, slots)
            }
            R::OtherThanTargetSlot(slot) => {
                slots.get(*slot as usize).and_then(|t| t.as_ref()).is_none_or(|o| o != target)
            }
            R::SameGraveyardAsTargetSlot(slot) => {
                slots.get(*slot as usize).and_then(|t| t.as_ref()).is_none_or(|o| {
                    self.graveyard_holding(o).is_some() && self.graveyard_holding(o) == self.graveyard_holding(target)
                })
            }
            R::InGraveyardOfTargetSlotController(slot) => {
                slots.get(*slot as usize).and_then(|t| t.as_ref()).is_none_or(|o| {
                    self.target_slot_controller(o).is_some_and(|p| self.graveyard_holding(target) == Some(p))
                })
            }
            R::ControlledByOpponentOfTargetSlot(slot) => {
                slots.get(*slot as usize).and_then(|t| t.as_ref()).is_none_or(|o| self.opposes_slot_player(o, target))
            }
            R::ControllerCombatDamagedByTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.slot_combat_damaged_controller(o, target)),
            R::ManaValueAtMostTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.target_mana_value(target) <= self.target_mana_value(o)),
            R::PowerAtMostTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.target_power_at_most(target, o)),
            R::AttachedToTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.target_attached_to(target, o)),
            R::SameToughnessAsTargetSlot(slot) => {
                slots.get(*slot as usize).and_then(|t| t.as_ref()).is_none_or(|o| {
                    self.target_toughness(o).is_some() && self.target_toughness(o) == self.target_toughness(target)
                })
            }
            R::SharesCreatureTypeWithTargetSlot(slot) => self.targets_have_a_common_type(target, slots, *slot),
            R::SharesNoCreatureTypeWithTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| !self.targets_share_creature_type(o, target)),
            R::SharesCardTypeWithTargetSlot(slot) => slots
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.targets_share_card_type(o, target)),
            R::NameDiffersFromOtherTargets => self.name_differs_from_other_targets(target, slots),
            R::ManaValueDiffersFromOtherTargets => self.mana_value_differs_from_other_targets(target, slots),
            _ => true,
        }
    }

    /// The seat whose graveyard holds a targeted card, or a targeted player's
    /// own ("X target cards from **target player's** graveyard" — Suffer the
    /// Past); `None` for a card off the graveyards.
    /// The controller of a chosen permanent target (a spell's caster on the
    /// stack); a player target is itself.
    /// CR 102.3 — `target`'s controller is an opponent of the player slot `o`
    /// names (a permanent slot stands for its controller).
    fn opposes_slot_player(&self, o: &Target, target: &Target) -> bool {
        match (self.target_slot_controller(o), self.target_slot_controller(target)) {
            (Some(p), Some(c)) => !self.same_team(p, c),
            _ => false,
        }
    }

    fn target_slot_controller(&self, t: &Target) -> Option<usize> {
        match t {
            Target::Permanent(cid) => {
                self.battlefield_find(*cid).map(|c| c.controller).or_else(|| self.stack_spell_caster(*cid))
            }
            Target::Player(p) => Some(*p),
        }
    }

    fn graveyard_holding(&self, t: &Target) -> Option<usize> {
        match t {
            Target::Permanent(cid) => self.players.iter().position(|p| p.graveyard.iter().any(|c| c.id == *cid)),
            Target::Player(p) => Some(*p),
        }
    }

    /// No other chosen slot names a card with `target`'s name (CR 201.2).
    /// The trigger subject's toughness, last known: the dying creature's
    /// battlefield snapshot when the dispatch still holds it, else the card's
    /// own (graveyard) toughness.
    /// The trigger subject's mana value, last known once it has left.
    pub(crate) fn trigger_subject_mana_value(&self) -> Option<u32> {
        let id = self.scratch.trigger_subject?;
        self.find_card_anywhere(id)
            .or_else(|| self.died_card_snapshots.get(&id))
            .or_else(|| self.leaves_bf_lki.get(&id))
            .map(|c| self.zone_mana_value(c))
    }

    /// CR 702.95 — `cid` is the creature `source` is paired with, or was as
    /// either left the battlefield (CR 603.10a: lethal damage breaks the pair
    /// before "is dealt damage" is heard — Donna Noble).
    fn paired_with(&self, source: Option<CardId>, cid: CardId) -> bool {
        let Some(s) = source else { return false };
        let partner = |id: CardId| {
            self.battlefield_find(id)
                .or_else(|| self.died_card_snapshots.get(&id))
                .or_else(|| self.leaves_bf_lki.get(&id))
                .and_then(|c| c.soulbond_partner)
        };
        partner(s) == Some(cid) || (self.battlefield_find(cid).is_none() && partner(cid) == Some(s))
    }

    /// Whose tallies "an opponent lost life / was dealt damage / drew … this
    /// turn" looks over: a player who has left the game since still counts
    /// (Light Up the Stage, Spinerock Knoll, Sygg, Thought Sponge rulings). "For
    /// each opponent who …" doesn't count them (Gnoll War Band) and keeps
    /// [`Self::resolve_players`].
    fn seats_over_turn(&self, who: &crate::effect::PlayerRef, ctx: &EffectContext) -> Vec<usize> {
        use crate::effect::PlayerRef;
        let mut seats = self.resolve_players(who, ctx);
        if matches!(who, PlayerRef::EachOpponent | PlayerRef::EachOtherPlayer | PlayerRef::EachPlayer) {
            let gone = |&p: &usize| {
                !self.players[p].is_alive() && match who {
                        PlayerRef::EachPlayer => true,
                        PlayerRef::EachOtherPlayer => p != ctx.controller,
                        _ => !self.same_team(p, ctx.controller),
                    }
            };
            seats.extend((0..self.players.len()).filter(gone));
        }
        seats
    }

    /// CR 506.2 — the defending player of the stamped trigger subject, while
    /// it is attacking.
    pub(crate) fn trigger_subject_defender(&self) -> Option<usize> {
        let id = self.scratch.trigger_subject?;
        self.attack_or_last_known(id).and_then(|t| self.defender_for(t))
    }

    /// CR 201.2 — `card` has the trigger subject's name (last known for a
    /// subject that left its zone). An empty name is no name and matches
    /// nothing.
    pub(crate) fn trigger_subject_shares_name(&self, card: &crate::card::CardInstance) -> bool {
        let Some(id) = self.scratch.trigger_subject else { return false };
        self.find_card_anywhere(id)
            .or_else(|| self.died_card_snapshots.get(&id))
            .or_else(|| self.leaves_bf_lki.get(&id))
            .is_some_and(|s| !s.definition.name.is_empty() && s.definition.name == card.definition.name)
    }

    /// CR 205.2 — `id` and the trigger subject share a card type, as either is or was last known.
    fn trigger_subject_shares_type(&self, id: CardId) -> bool {
        let types = |id: CardId| match self.computed_permanent(id) {
            Some(cp) => cp.card_types().to_vec(),
            None => self
                .find_card_anywhere(id)
                .or_else(|| self.leaves_bf_lki.get(&id))
                .map(|c| c.definition.card_types.to_vec())
                .unwrap_or_default(),
        };
        let Some(subject) = self.scratch.trigger_subject else { return false };
        let subject = types(subject);
        types(id).iter().any(|t| subject.contains(t))
    }

    /// `test` on the controllers of `id` and of the trigger subject, last known.
    fn trigger_subject_controller_is(&self, id: CardId, test: impl Fn(usize, usize) -> bool) -> bool {
        let Some(subject) = self.scratch.trigger_subject else { return false };
        self.last_known_controller(id, None).zip(self.last_known_controller(subject, None)).is_some_and(|(a, b)| test(a, b))
    }

    pub(crate) fn trigger_subject_toughness(&self) -> Option<i32> {
        let id = self.scratch.trigger_subject?;
        if let Some(cp) = self.computed_permanent(id) {
            return Some(cp.toughness);
        }
        self.died_card_snapshots
            .get(&id)
            .or_else(|| self.leaves_bf_lki.get(&id))
            .or_else(|| self.find_card_anywhere(id))
            .map(|c| self.card_toughness_anywhere(c))
    }

    /// A card's toughness off the battlefield: its printed toughness plus its
    /// +1/+1 and -1/-1 counters (a Skullbriar keeps them).
    pub(crate) fn card_toughness_anywhere(&self, c: &crate::card::CardInstance) -> i32 {
        if let Some(cp) = self.computed_permanent(c.id) {
            return cp.toughness;
        }
        c.definition.toughness
            + c.counter_count(crate::card::CounterType::PlusOnePlusOne) as i32
            - c.counter_count(crate::card::CounterType::MinusOneMinusOne) as i32
    }

    fn name_differs_from_other_targets(&self, target: &Target, slots: &[Option<Target>]) -> bool {
        let name = |t: &Target| match t {
            Target::Permanent(cid) => self.find_card_anywhere(*cid).map(|c| c.definition.name),
            Target::Player(_) => None,
        };
        let Some(mine) = name(target) else { return true };
        slots.iter().flatten().filter(|o| *o != target).all(|o| name(o) != Some(mine))
    }

    /// `ManaValueDiffersFromOtherTargets` — no other chosen target has this
    /// one's mana value (a card's, wherever it is).
    fn mana_value_differs_from_other_targets(&self, target: &Target, slots: &[Option<Target>]) -> bool {
        let mv = |t: &Target| match t {
            Target::Permanent(cid) => self.find_card_anywhere(*cid).map(|c| self.zone_mana_value(c)),
            Target::Player(_) => None,
        };
        let Some(mine) = mv(target) else { return true };
        slots.iter().flatten().filter(|o| *o != target).all(|o| mv(o) != Some(mine))
    }

    /// A targeted object's creature types, and whether it is every one.
    fn target_creature_types(&self, t: &Target) -> Option<(Vec<crate::card::CreatureType>, bool)> {
        // A card off the battlefield (Raise the Draugr's two graveyard
        // cards) has no computed state; its printed type line answers.
        let Target::Permanent(cid) = t else { return None };
        self.computed_permanent(*cid)
            .map(|cp| (cp.subtypes().creature_types.clone(), cp.keywords().contains(&crate::card::Keyword::Changeling)))
            .or_else(|| {
                self.find_card_anywhere(*cid).map(|c| {
                    let d = &c.definition;
                    (d.subtypes.creature_types.clone(), d.keywords.has_kw(&crate::card::Keyword::Changeling))
                })
            })
    }

    /// `SharesCreatureTypeWithTargetSlot(n)` — one creature type common to
    /// `target` and every target from slot `n` on: "X target creatures of the
    /// creature type of your choice" (Selective Snare) isn't met pair by pair.
    fn targets_have_a_common_type(&self, target: &Target, slots: &[Option<Target>], n: u8) -> bool {
        let others = slots.get(n as usize..).unwrap_or_default();
        if others.first().is_none_or(|t| t.is_none()) {
            return true;
        }
        // `None` is "every type", until the first that isn't.
        let mut common: Option<Vec<crate::card::CreatureType>> = None;
        for t in others.iter().flatten().chain([target]) {
            let Some((types, wild)) = self.target_creature_types(t) else { return false };
            if wild {
                continue;
            }
            match &mut common {
                Some(c) => c.retain(|x| types.contains(x)),
                None => common = Some(types),
            }
        }
        common.is_none_or(|c| !c.is_empty())
    }

    /// Two permanent targets share a creature type (a changeling shares all).
    fn targets_share_creature_type(&self, a: &Target, b: &Target) -> bool {
        match (self.target_creature_types(a), self.target_creature_types(b)) {
            (Some((ta, ca)), Some((tb, cb))) => {
                (ca && !tb.is_empty()) || (cb && !ta.is_empty()) || (ca && cb) || ta.iter().any(|t| tb.contains(t))
            }
            _ => false,
        }
    }

    /// Whether two targeted objects share a card type (CR 205.2a), read off
    /// the computed type line on the battlefield.
    fn targets_share_card_type(&self, a: &Target, b: &Target) -> bool {
        let types = |t: &Target| match t {
            Target::Permanent(cid) => self
                .computed_permanent(*cid)
                .map(|cp| cp.card_types().to_vec())
                .or_else(|| self.find_card_anywhere(*cid).map(|c| c.definition.card_types.clone())),
            Target::Player(_) => None,
        };
        match (types(a), types(b)) {
            (Some(ta), Some(tb)) => ta.iter().any(|t| tb.contains(t)),
            _ => false,
        }
    }

    /// CR 603.10 — the last-known information of a trigger's own subject that
    /// has left the battlefield, outside resolution: a trigger FILTER ("when
    /// this dies, if its power was 3 or greater") reads it as the
    /// requirement walker already does, not the graveyard card's printed P/T.
    fn trigger_subject_lki(&self, cid: CardId, ctx: &EffectContext) -> Option<&CardInstance> {
        if self.battlefield_find(cid).is_some() {
            return None;
        }
        let subject = matches!(ctx.trigger_source, Some(EntityRef::Card(id) | EntityRef::Permanent(id)) if id == cid);
        // As a trigger is checked against its filter, what died in this batch is still among the snapshots (Drizzt Do'Urden).
        subject.then(|| self.leaves_bf_lki.get(&cid)).flatten().or_else(|| {
            (subject || ctx.source == Some(cid)).then(|| self.died_card_snapshots.get(&cid)).flatten()
        })
    }

    /// A targeted object's mana value (CR 202.3); 0 for a player.
    fn target_mana_value(&self, t: &Target) -> u32 {
        match t {
            Target::Permanent(id) => self.find_card_anywhere(*id).map_or(0, |c| self.zone_mana_value(c)),
            Target::Player(_) => 0,
        }
    }

    /// A targeted permanent's current toughness (CR 613); `None` for a player
    /// or an object off the battlefield.
    fn target_toughness(&self, t: &Target) -> Option<i32> {
        match t {
            Target::Permanent(cid) => self.computed_permanent(*cid).map(|cp| cp.toughness),
            Target::Player(_) => None,
        }
    }

    /// Both are permanents and `t`'s power is at most `other`'s.
    fn target_power_at_most(&self, t: &Target, other: &Target) -> bool {
        let power = |t: &Target| match t {
            Target::Permanent(cid) => self.computed_permanent(*cid).map(|cp| cp.power),
            Target::Player(_) => None,
        };
        matches!((power(t), power(other)), (Some(a), Some(b)) if a <= b)
    }

    /// Is `t` a permanent attached to the permanent `other`?
    fn target_attached_to(&self, t: &Target, other: &Target) -> bool {
        match (t, other) {
            (Target::Permanent(a), Target::Permanent(b)) => {
                self.battlefield_find(*a).is_some_and(|c| c.attached_to == Some(*b))
            }
            _ => false,
        }
    }

    /// CR 400.7 — does `def` share a card type with a card this source
    /// exiled (`exiled_with == source`)? Holistic Wisdom's return gate.
    pub(crate) fn shares_card_type_with_exiled_by(
        &self,
        source: Option<crate::card::CardId>,
        def: &crate::card::CardDefinition,
    ) -> bool {
        let Some(src) = source else { return false };
        self.exile
            .iter()
            .filter(|c| c.exiled_with == Some(src))
            .any(|c| c.definition.card_types.iter().any(|t| def.card_types.contains(t)))
    }

    /// Cards in every graveyard counting as named `name` — the card's own
    /// name, or its `counts_as_named_in_graveyard` alias (Pardic Firecat
    /// counting as Flame Burst).
    fn graveyard_cards_named(&self, name: &str) -> i32 {
        self.players
            .iter()
            .flat_map(|p| p.graveyard.iter())
            .filter(|c| !c.is_token)
            .filter(|c| {
                c.definition.name == name
                    || c.definition.counts_as_named_in_graveyard.is_some_and(|a| a == name)
            })
            .count() as i32
    }

    /// Whether `seat` controls at least one land of `lt` — the reading behind
    /// `SelectionRequirement::ControllerControlsLandType` and the Homelands
    /// Island-gated combat riders.
    pub(crate) fn seat_controls_land_type(&self, seat: usize, lt: crate::card::LandType) -> bool {
        self.battlefield
            .iter()
            .any(|c| c.controller == seat && self.permanent_has_land_type(c, lt))
    }

    /// Distinct players being attacked right now: a planeswalker or battle
    /// attack is not an attack on a player (CR 509.1a; Melee ruling 2016-08-23).
    pub(crate) fn opponents_attacked_this_combat(&self) -> u32 {
        use crate::game::types::AttackTarget;
        let mut seats = 0u64;
        for atk in &self.attacking {
            if let AttackTarget::Player(p) = atk.target {
                seats |= 1u64.checked_shl(p as u32).unwrap_or(0);
            }
        }
        seats.count_ones()
    }

    /// CR 702.121 — the distinct players declared as attacked this combat
    /// ("each opponent you attacked this combat"): removed attackers still
    /// count, ones put onto the battlefield attacking don't (Melee ruling).
    pub(crate) fn players_declared_attacked_this_combat(&self) -> u32 {
        self.players.iter().fold(0u16, |m, pl| m | pl.attacked_seats_this_combat).count_ones()
    }

    pub fn evaluate_requirement_static(
        &self,
        req: &SelectionRequirement,
        target: &Target,
        controller: usize,
        source: Option<CardId>,
    ) -> bool {
        // CR 115.1 — a stack ability is a target of its own, not a card.
        if let Target::Permanent(cid) = target
            && crate::game::types::is_stack_ability_id(*cid)
        {
            return self.evaluate_requirement_on_ability(req, *cid, controller, source);
        }
        self.evaluate_requirement_static_hinted(req, target, controller, source, None)
    }

    /// Same question with the battlefield permanent already in hand: the
    /// dominant callers (`auto_targets_for_effect_all_slots`' candidate loop,
    /// the counting filters) are walking the battlefield anyway, so they skip
    /// the linear `battlefield_find`.
    pub fn evaluate_requirement_static_on(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
        source: Option<CardId>,
    ) -> bool {
        // The hint is only equivalent to the walk if `card` *is* the
        // battlefield permanent with that id — a graveyard or hand card
        // handed in here would take the battlefield branch (and the layer
        // view with it). Debug-only, so the 18.7k-test suite is the proof.
        debug_assert!(
            self.battlefield_find(card.id).is_some_and(|c| std::ptr::eq(&**c, &**card)),
            "evaluate_requirement_static_on: hint is not the battlefield permanent it names",
        );
        self.evaluate_requirement_static_hinted(
            req,
            &Target::Permanent(card.id),
            controller,
            source,
            Some(card),
        )
    }

    /// [`required_printed_card_type`] when the printed answer is
    /// authoritative for this board — i.e. no layer-4 card-type source is in
    /// scope. `None` means "no pre-test"; a `Some(t)` is usable with
    /// [`printed_type_rejects`] for every permanent of this walk.
    #[inline]
    pub(crate) fn printed_type_prefilter(
        &self,
        req: &SelectionRequirement,
        gates: &PrintedGates,
    ) -> Option<crate::card::CardType> {
        if gates.card(self) {
            return None;
        }
        required_printed_card_type(req)
    }

    /// [`evaluate_requirement_static_on`](Self::evaluate_requirement_static_on)
    /// for a caller that asks one requirement of many battlefield permanents:
    /// the printed-line evaluator answers first and the walker only the
    /// shapes it declines. `gates` is the caller's per-walk memo of the three
    /// presence gates; build one per requirement, never per permanent.
    ///
    /// The walker's frame is the cost for what a target filter usually is (a
    /// card type, a controller, a subtype) — PERF `(-183)`. Every fast answer
    /// is checked against the walker under `debug_assertions`, so the suite
    /// and `scripts/robustness_grid.sh` keep
    /// [`printed_requirement`](Self::printed_requirement) in step with it.
    #[inline]
    /// CR 506.2 — the player `source` is attacking, or, for an Aura or
    /// Equipment source, the player its host is attacking. `None` outside
    /// combat and whenever neither is an attacker.
    pub(crate) fn defending_player_for_source(&self, source: Option<CardId>) -> Option<usize> {
        let attacker = source.filter(|id| self.attack_or_last_known(*id).is_some()).or_else(|| {
            source
                .and_then(|id| self.source_or_last_known(id))
                .and_then(|c| c.attached_to)
                .filter(|id| self.attack_or_last_known(*id).is_some())
        });
        attacker.and_then(|id| self.attack_or_last_known(id)).and_then(|t| self.defender_for(t))
    }

    /// [`defending_player_for_source`](Self::defending_player_for_source),
    /// then the combat itself. "Defending player" can be printed on something
    /// that isn't the attacker — an instant cast during combat (Yare, Blaze of
    /// Glory) or a trigger off another creature's attack (Nazahn). CR 506.2
    /// defines it relative to an attacker, so it's answerable exactly when the
    /// combat has one defender; with two the filter takes nothing, the safe
    /// direction.
    ///
    /// Separate from the strict walk on purpose: `OwnedByDefendingPlayer`
    /// keeps the answers it already gave, so no shipped trace moves.
    pub(crate) fn defending_player_in_combat(&self, source: Option<CardId>) -> Option<usize> {
        if let Some(d) = self.defending_player_for_source(source) {
            return Some(d);
        }
        let mut only = None;
        for a in self.attacking.iter() {
            let d = self.defender_for(a.target)?;
            match only {
                None => only = Some(d),
                Some(p) if p == d => {}
                Some(_) => return None,
            }
        }
        only
    }

    pub(crate) fn requirement_on_permanent(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
        source: Option<CardId>,
        gates: &PrintedGates,
    ) -> bool {
        match self.printed_requirement(req, card, controller, source, gates) {
            Some(p) => {
                // Naming the requirement and the card is the difference
                // between a rebuild and a fix: the bare message costs a
                // `profiling`/`overflow` build every time it fires, which is
                // the argument `gate_blame` and `CRAB_CAP_DIAG` are built on.
                debug_assert_eq!(
                    p,
                    self.evaluate_requirement_static_on(req, card, controller, source),
                    "printed_requirement disagrees with the requirement walker: \
                     req {req:?} on {} (controller {}, asked by {controller}) source {source:?}",
                    card.definition.name,
                    card.controller,
                );
                p
            }
            None => self.evaluate_requirement_static_on(req, card, controller, source),
        }
    }

    /// The same entry for a card the caller holds in a graveyard. The walker
    /// asked about a graveyard card pays a `battlefield_find` miss and then
    /// `requirement_card_off_battlefield`'s chain to re-find it; this reads
    /// the same object the chain would return — a death snapshot or the
    /// leaves-battlefield LKI first, the graveyard card itself otherwise — and
    /// evaluates it in the off-battlefield zone (PERF `(-185)`).
    pub(crate) fn requirement_on_graveyard_card(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
        source: Option<CardId>,
    ) -> bool {
        let cid = card.id;
        let walk = || self.evaluate_requirement_static(req, &Target::Permanent(cid), controller, source);
        // The walker's lookup order, minus the battlefield miss: an id names
        // one object and this one is in a graveyard.
        let obj = match self.died_card_snapshots.get(&cid) {
            Some(snap) => snap,
            None => match self.leaves_bf_lki.get(&cid) {
                Some(lki) if self.resolving_lki_source == Some(cid) => lki,
                _ => card,
            },
        };
        match self.printed_requirement_impl::<true>(req, obj, controller, source, &PrintedGates::default()) {
            Some(p) => {
                debug_assert_eq!(
                    p,
                    walk(),
                    "printed_requirement (off battlefield) disagrees with the walker: req {req:?} on {} \
                     (owner {}, asked by {controller}) source {source:?}; read {:?} {:?} snapshot={}",
                    card.definition.name,
                    card.owner,
                    obj.definition.card_types,
                    obj.definition.subtypes.creature_types,
                    self.died_card_snapshots.contains_key(&cid),
                );
                p
            }
            None => walk(),
        }
    }

    /// The printed-line twin of the walker's `Target::Permanent` block, for a
    /// permanent the caller holds: three-valued, `None` meaning "ask the
    /// walker". A leaf is answered here only where the walker itself reads the
    /// printed line (card types behind the layer-4 gate and `bestowed`,
    /// subtypes behind theirs) or an instance field / zone scan it reads the
    /// same way. `And`/`Or` short-circuit on a known side.
    ///
    /// **Every arm must read what its walker arm reads.**
    /// `requirement_on_permanent`'s `debug_assert_eq!` is the audit; a leaf
    /// that isn't a bit-for-bit restatement stays out (`PowerAtMost`,
    /// `HasKeyword` — walker-only).
    pub(crate) fn printed_requirement(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
        source: Option<CardId>,
        gates: &PrintedGates,
    ) -> Option<bool> {
        self.printed_requirement_impl::<false>(req, card, controller, source, gates)
    }

    /// The body of [`printed_requirement`](Self::printed_requirement). `OFF`
    /// says which `Target::Permanent` path it stands in for: the battlefield
    /// permanent (layer gates, `bestowed`, controller off the object) or an
    /// off-battlefield card (printed types, a controller only via the stack or
    /// a death snapshot). A const parameter, not a value: a runtime argument
    /// spilled on every recursive call (PERF `(-185)`).
    fn printed_requirement_impl<const OFF: bool>(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
        source: Option<CardId>,
        gates: &PrintedGates,
    ) -> Option<bool> {
        use SelectionRequirement as R;
        // A card whose zone face differs from its printed one (a split card,
        // an X spell — `face_view_of`) is the walker's to answer; so is a Room
        // permanent, whose cost and colors are its unlocked doors' (CR 709.5).
        if if OFF { Self::may_have_zone_face(card) } else { card.definition.room.is_some() } {
            return None;
        }
        let cid = card.id;
        let on_bf = !OFF;
        // The walker's `has_type`: on the battlefield, printed unless a
        // layer-4 card-type source is in scope or the permanent is bestowed;
        // off it, printed unconditionally.
        let card_type = |t: CardType| -> Option<bool> {
            if on_bf && (card.bestowed || gates.card(self)) {
                return None;
            }
            Some(card.definition.card_types.contains(&t) || (!on_bf && self.card_off_battlefield_gains_card_type(card, t)))
        };
        match req {
            R::Any => Some(true),
            R::Player => Some(false),
            R::And(a, b) => {
                let x = self.printed_requirement_impl::<OFF>(a, card, controller, source, gates);
                if x == Some(false) {
                    return Some(false);
                }
                let y = self.printed_requirement_impl::<OFF>(b, card, controller, source, gates);
                match (x, y) {
                    (Some(true), y) => y,
                    (None, Some(false)) => Some(false),
                    _ => None,
                }
            }
            R::Or(a, b) => {
                let x = self.printed_requirement_impl::<OFF>(a, card, controller, source, gates);
                if x == Some(true) {
                    return Some(true);
                }
                let y = self.printed_requirement_impl::<OFF>(b, card, controller, source, gates);
                match (x, y) {
                    (Some(false), y) => y,
                    (None, Some(true)) => Some(true),
                    _ => None,
                }
            }
            R::Not(inner) => self
                .printed_requirement_impl::<OFF>(inner, card, controller, source, gates)
                .map(|v| !v),
            // Off the battlefield, the walker's last-known controller — a
            // spell's caster, a death snapshot's controller, or the controller
            // of an ability of it on the stack (Sporemound's own trigger from
            // the graveyard).
            R::ControlledByYou => Some(if on_bf {
                card.controller == controller
            } else {
                self.last_known_controller(cid, None) == Some(controller)
            }),
            R::ControlledByOpponent => Some(if on_bf {
                !self.same_team(card.controller, controller)
            } else {
                self.last_known_controller(cid, None).is_some_and(|c| !self.same_team(c, controller))
            }),
            R::ProtectedByOpponent => {
                Some(on_bf && card.protected_by.is_some_and(|p| p != controller && !self.same_team(p, controller)))
            }
            R::ControlledByActivePlayer => Some(on_bf && self.is_the_active_player(card.controller)),
            R::ControlledByOpponentToYourLeft => Some(if on_bf {
                self.opponent_to_left_of(controller) == Some(card.controller)
            } else {
                self.last_known_controller(cid, None).is_some_and(|c| self.opponent_to_left_of(controller) == Some(c))
            }),
            R::IsObject(id) => Some(cid == *id),
            R::ControlledBySeat(q) => Some(if on_bf {
                card.controller == *q as usize
            } else {
                self.last_known_controller(cid, None) == Some(*q as usize)
            }),
            // Ownership is stable across zones; the walker's `find_card_anywhere`
            // lands on this object.
            R::OwnedByYou => Some(card.owner == controller),
            R::Permanent => Some(card.definition.is_permanent()),
            // CR 604.3 — Grist's `creature_off_battlefield` clause is the
            // walker's `Creature` arm only (`Noncreature` is `!has_type`):
            // `true` off the battlefield, the walker's question on it.
            R::Creature => {
                let grist = card.definition.creature_off_battlefield;
                if on_bf && grist {
                    return None;
                }
                card_type(CardType::Creature).map(|v| v || (grist && !on_bf))
            }
            R::Land => card_type(CardType::Land),
            R::Artifact => card_type(CardType::Artifact),
            R::Enchantment => card_type(CardType::Enchantment),
            R::Planeswalker => card_type(CardType::Planeswalker),
            R::Nonland => card_type(CardType::Land).map(|v| !v),
            R::Noncreature => card_type(CardType::Creature).map(|v| !v),
            // CR 716 / 702.183 — an adventure/omen spell is its half's types;
            // else the leaf that names the type.
            R::HasCardType(ct) => match card.alt_spell_half() {
                Some(half) => Some(half.card_types.contains(ct)),
                None => match ct {
                    CardType::Creature => {
                        self.printed_requirement_impl::<OFF>(&R::Creature, card, controller, source, gates)
                    }
                    CardType::Instant | CardType::Sorcery => Some(card.definition.card_types.contains(ct)),
                    _ => card_type(ct.clone()),
                },
            },
            // Off the battlefield both subtype arms end on the printed line
            // whatever the gate says: `computed()` is `None` there and the
            // shallow read needs a battlefield permanent too.
            R::HasCreatureType(ct) => {
                if on_bf && (gates.creature(self) || gates.card(self) || self.changeling_grant_in_scope()) {
                    return None;
                }
                if OFF {
                    return Some(self.card_off_battlefield_has_creature_type(card, *ct));
                }
                Some(
                    card.definition.subtypes.creature_types.contains(ct)
                        || card.has_keyword(&crate::card::Keyword::Changeling),
                )
            }
            R::HasLandType(lt) => {
                if on_bf && gates.land(self) {
                    return None;
                }
                Some(
                    card.definition.subtypes.land_types.contains(lt)
                        || (!on_bf && self.card_off_battlefield_gains_land_type(card, *lt)),
                )
            }
            // CR 613.5 layer 5 — the colour arm needs the same gate as its
            // creature-type and land-type neighbours: `printed_color_set` is
            // the whole answer off the battlefield, but on it `SetColors`
            // (Painter's Servant), `AddColor` and `LoseAllColors` reach only
            // the computed view, which the walker reads via `color_set()`.
            // Ungated, the fast path dropped legal targets (the
            // `debug_assert_eq!` below caught it).
            R::HasColor(c) => {
                if on_bf && gates.color(self) {
                    return None;
                }
                Some(if on_bf {
                    card.definition.printed_color_set().contains(c)
                } else {
                    self.off_battlefield_colors(card).contains(c)
                })
            }
            R::IsToken => Some(card.is_token),
            R::RoomDoorUnlocked(bit) => Some(card.unlocked_doors & bit != 0),
            R::NotToken => Some(!card.is_token),
            R::Tapped | R::TappedAsCastTarget => Some(card.tapped),
            R::Untapped => Some(!card.tapped),
            R::Unattached => Some(card.attached_to.is_none() && card.attached_to_player.is_none()),
            R::AttachedToYou => Some(card.attached_to_player == Some(controller)),
            R::EnteredThisTurn => Some(card.entered_turn == Some(self.turn_number)),
            R::EnteredSinceYourLastTurn => {
                Some(card.entered_turn.is_some_and(|t| t > self.players[controller].last_turn_ended))
            }
            R::ControlledSinceYourTurnBegan => Some(!card.summoning_sick),
            R::StartedTurnUntapped => Some(self.started_turn_untapped(card)),
            R::PaidGrantedOffspring => Some(card.paid_granted_offspring()),
            // CR 603.10 — an attacker that just left reads as attacking.
            R::IsAttacking => Some(self.is_or_was_attacking(cid)),
            R::IsAttackingYou => Some(self.creature_is_attacking_seat(cid, controller)),
            R::IsAttackingYouOrYourPlaneswalker => Some(self.creature_is_attacking_seat_or_its_planeswalker(cid, controller)),
            R::IsAttackingAnOpponent => Some(self.creature_is_attacking_an_opponent_of(cid, controller)),
            R::IsAttackingOpponentPlayer => Some(self.creature_is_attacking_opponent_player(cid, controller)),
            R::IsAttackingBattle => Some(self.creature_is_attacking_a_battle(cid)),
            R::IsAttackingChosenPlayerOfSource => Some(self.attacking_chosen_player_of(cid, source)),
            R::IsAttackingSameAsSource => Some(self.attacking_same_as_source(cid, source)),
            R::ControlledByChosenPlayerOfSource => Some(self.controlled_by_chosen_player_of(cid, source)),
            R::IsAttackingTriggerPlayer => Some(self.attacking_trigger_player(cid)),
            R::OtherThanSource => Some(source.is_none_or(|s| cid != s)),
            R::ChosenPermanentOfSource => Some(self.is_chosen_permanent_of(cid, source)),
            R::OtherThanTriggerSubject => Some(self.scratch.trigger_subject != Some(cid)),
            R::ToughnessLessThanTriggerSubject => {
                let t = self.find_card_anywhere(cid).map(|c| self.card_toughness_anywhere(c));
                Some(t.zip(self.trigger_subject_toughness()).is_some_and(|(t, s)| t < s))
            }
            R::ManaValueEqualsTriggerSubject => {
                Some(self.trigger_subject_mana_value().is_some_and(|s| card.definition.cost.cmc() == s))
            }
            R::SameNameAsTriggerSubject => Some(self.trigger_subject_shares_name(card)),
            R::SharesCardTypeWithTriggerSubject => Some(self.trigger_subject_shares_type(cid)),
            R::ControlledByOtherThanTriggerSubjects => Some(self.trigger_subject_controller_is(cid, |a, b| a != b)),
            R::ControlledByOpponentOfTriggerSubjects => Some(self.trigger_subject_controller_is(cid, |a, b| !self.same_team(a, b))),
            R::IsSource => Some(source == Some(cid)),
            R::TurnedFaceUpThisTurn => Some(self.turn.turned_face_up_this_turn.contains(&cid)),
            R::FoughtThisTurn => Some(self.turn.fought_this_turn.contains(&cid)),
            R::HasSuspend => Some(self.find_card_anywhere(cid).is_some_and(crate::card::CardInstance::has_suspend)),
            R::HasAdventure => Some(card.definition.adventure.is_some()),
            R::PairedWithSource => Some(self.paired_with(source, cid)),
            R::IsRingBearer => Some(self.is_a_ring_bearer(cid)),
            R::PutOntoBattlefieldBySource => {
                Some(source.is_some() && card.put_onto_battlefield_by == source)
            }
            R::IsSpellOnStack => Some(self.stack.iter().any(
                |si| matches!(si, StackItem::Spell { card: c, .. } if c.id == cid),
            )),
            // An id names one object, so a battlefield permanent is in no
            // graveyard or exile: the on-battlefield answer is a constant and
            // the scans run only off it. Bare `InGraveyard` is the filter on
            // most targeted triggers a `wants_ui` seat is offered (PERF
            // `(-264)`).
            R::InGraveyard => Some(
                !on_bf && self.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == cid)),
            ),
            R::InYourGraveyard => Some(
                !on_bf
                    && self
                        .players
                        .get(controller)
                        .is_some_and(|p| p.graveyard.iter().any(|c| c.id == cid)),
            ),
            R::InOpponentGraveyard => Some(
                !on_bf
                    && self
                        .players
                        .iter()
                        .enumerate()
                        .any(|(i, p)| !self.same_team(i, controller) && p.graveyard.iter().any(|c| c.id == cid)),
            ),
            R::InExile => Some(!on_bf && (self.exiled_card_or_pile(cid) || self.casting_hop == Some((cid, crate::game::HopFrom::Exile)))),
            R::InCommandZone => Some(!on_bf && (self.players.iter().any(|p| p.command.iter().any(|c| c.id == cid)) || self.casting_hop == Some((cid, crate::game::HopFrom::CommandZone)))),
            R::OnTopOfLibrary => Some(!on_bf && self.is_library_top(cid)),
            R::OnBattlefield => Some(on_bf),
            // A card is never a player, whichever seat the arm asks about.
            R::OpponentPlayer
            | R::YouPlayer
            | R::SourceOwnerPlayer
            | R::SourceEnchantedPlayer
            | R::TriggerPlayer
            | R::PlayerAttackedThisTurn
            | R::PlayerLostLifeThisTurn
            | R::PlayerWithPoison(_)
            | R::PlayerAttackedYouLastTurn => Some(false),
            _ => None,
        }
    }

    /// The hint stands in for `battlefield_find` only when it names the id
    /// being asked about; a mismatch falls back to the walk, so a wrong hint
    /// costs nothing but the compare.
    #[inline]
    fn bf_hint_or_find<'a>(
        &'a self,
        cid: CardId,
        hint: Option<&'a CardInstance>,
    ) -> Option<&'a CardInstance> {
        match hint {
            Some(c) if c.id == cid => Some(c),
            _ => self.battlefield_find(cid),
        }
    }

    /// The off-battlefield half of the requirement walker's card lookup: the
    /// two LKI caches, then graveyards, exile, the stack, libraries and hands.
    /// Out of line because the walk almost always stops at the battlefield.
    ///
    /// Dies-trigger filters (Felisa's "with a +1/+1 counter on it") read the
    /// dying object's last-known battlefield state, not the counter-stripped
    /// graveyard copy (CR 603.10; CR 122.2), so the LKI caches come first.
    /// Library / hand serve "look at top of library" predicates (Lurking
    /// Predators) and discard pickers; hidden-zone reads are
    /// permission-checked at the call site.
    #[inline(never)]
    fn requirement_card_off_battlefield(&self, cid: CardId) -> Option<&CardInstance> {
        if let Some(c) = self.died_card_snapshots.get(&cid) {
            return Some(c);
        }
        if self.resolving_lki_source == Some(cid)
            && let Some(c) = self.leaves_bf_lki.get(&cid)
        {
            return Some(c);
        }
        if let Some(c) = self.players.iter().find_map(|p| p.graveyard.iter().find(|c| c.id == cid)) {
            return Some(c);
        }
        // CR 608.2h — a subject that left as its trigger waited; one in a graveyard is
        // the card a dies trigger asks about ("if it's an instant card" — Cryptic Pursuit).
        if self.resolving_lki_subject == Some(cid)
            && let Some(c) = self.leaves_bf_lki.get(&cid)
        {
            return Some(c);
        }
        // A melded permanent gone to exile is the cards it was.
        if let Some(c) = self.exile.iter().find(|c| c.id == cid || c.pile_left == Some(cid)) {
            return Some(c);
        }
        if let Some(c) = self.stack.iter().find_map(|si| match si {
            StackItem::Spell { card, .. } if card.id == cid => Some(&**card),
            _ => None,
        }) {
            return Some(c);
        }
        if let Some(c) = self.players.iter().find_map(|p| p.library.iter().find(|c| c.id == cid)) {
            return Some(c);
        }
        if let Some(c) = self.players.iter().find_map(|p| p.hand.iter().find(|c| c.id == cid)) {
            return Some(c);
        }
        // CR 608.2h — a token sacrificed as a cost has ceased to exist by the
        // time the ability resolves (Falkenrath Aristocrat's "if it was a Human").
        let left = self.scratch.sacrificed_token_lki.as_deref().filter(|c| c.id == cid).or_else(|| self.leaves_bf_lki.get(&cid));
        left.or_else(|| self.command_card(cid))
    }

    /// The controller the controller leaves (`ControlledByYou` / `…Opponent` /
    /// `…Seat` / `…ActivePlayer`) read: a permanent's, a spell's caster, or —
    /// CR 603.10 — a permanent that just left the battlefield by its
    /// last-known controller (a death trigger's filter).
    pub(super) fn last_known_controller(&self, cid: CardId, hint: Option<&CardInstance>) -> Option<usize> {
        match self.bf_hint_or_find(cid, hint) {
            Some(c) => Some(c.controller),
            None => self
                .stack_spell_caster(cid)
                .or_else(|| self.died_card_snapshots.get(&cid).map(|c| c.controller))
                .or_else(|| self.stack_ability_controller(cid))
                .or_else(|| self.leaves_bf_lki.get(&cid).map(|c| c.controller)),
        }
    }

    /// CR 603.3a — the controller of the topmost ability on the stack whose
    /// source is `cid`: what "target triggered ability you control" reads
    /// once that source has left the battlefield (a dies trigger).
    /// `R::YouControlledAsItDealtDamage`: the turn's damage log names `cid`
    /// under `controller`; a source with no logged damage falls back to its
    /// last-known controller.
    fn controlled_as_it_dealt_damage(&self, cid: CardId, controller: usize, hint: Option<&CardInstance>) -> bool {
        let mut logged = false;
        for &(seat, src, _) in &self.turn.damage_sources_this_turn {
            if src == cid {
                if seat == controller {
                    return true;
                }
                logged = true;
            }
        }
        !logged && self.last_known_controller(cid, hint) == Some(controller)
    }

    fn stack_ability_controller(&self, cid: CardId) -> Option<usize> {
        self.stack.iter().rev().find_map(|si| match si {
            StackItem::Trigger { source, controller, .. } if *source == cid => Some(*controller),
            _ => None,
        })
    }

    fn evaluate_requirement_static_hinted<'a>(
        &'a self,
        req: &SelectionRequirement,
        target: &Target,
        controller: usize,
        source: Option<CardId>,
        hint: Option<&'a CardInstance>,
    ) -> bool {
        use SelectionRequirement as R;
        #[cfg(feature = "trig-census")]
        if crate::zone::trig_census::on() {
            crate::zone::req_census::call();
            if matches!(req, R::And(..) | R::Or(..) | R::Not(..)) {
                crate::zone::req_census::combinator();
            }
        }
        // PERF (-126): tag each recursive call by whether the child is itself
        // a combinator. `nested` is what a flattened `All`/`Any` could
        // collapse; its complement is what an inline leaf path could serve.
        let tick = |_child: &SelectionRequirement| {
            #[cfg(feature = "trig-census")]
            if crate::zone::trig_census::on() {
                crate::zone::req_census::child(matches!(
                    _child,
                    R::And(..) | R::Or(..) | R::Not(..)
                ));
            }
        };
        match req {
            R::Any => true,
            R::Player => matches!(target, Target::Player(_)),
            // Fire and Brimstone — "target player who attacked this turn".
            R::PlayerAttackedThisTurn => {
                matches!(target, Target::Player(p) if self.players[*p].attacked_this_turn)
            }
            R::PlayerWithPoison(n) => {
                matches!(target, Target::Player(p) if self.effective_poison(*p) == *n)
            }
            R::PlayerLostLifeThisTurn => {
                matches!(target, Target::Player(p) if self.players[*p].lost_life_this_turn)
            }
            R::PlayerAttackedYouLastTurn => {
                matches!(target, Target::Player(p) if self.players[*p].attacked_players_this_turn.contains(&controller))
            }
            R::OpponentPlayer => {
                matches!(target, Target::Player(p) if !self.same_team(*p, controller))
            }
            R::YouPlayer => matches!(target, Target::Player(p) if *p == controller),
            R::TriggerPlayer => {
                matches!(target, Target::Player(p) if self.trigger_event_player_scratch == Some(*p))
            }
            R::SourceOwnerPlayer => matches!(target, Target::Player(p)
                if source.and_then(|s| self.find_card_owner(s)) == Some(*p)),
            R::SourceEnchantedPlayer => matches!(target, Target::Player(p)
                if source.and_then(|s| self.battlefield_find(s)).and_then(|c| c.attached_to_player) == Some(*p)),
            R::OpponentTallyDiffers { what, by, fewer } => {
                let Target::Player(p) = target else { return false };
                if self.same_team(*p, controller) {
                    return false;
                }
                let diff = if *fewer {
                    self.player_tally(controller, *what) - self.player_tally(*p, *what)
                } else {
                    self.player_tally(*p, *what) - self.player_tally(controller, *what)
                };
                diff >= *by as i64
            }
            R::And(a, b) => {
                tick(a);
                self.evaluate_requirement_static_hinted(a, target, controller, source, hint) && {
                    tick(b);
                    self.evaluate_requirement_static_hinted(b, target, controller, source, hint)
                }
            }
            R::Or(a, b) => {
                tick(a);
                self.evaluate_requirement_static_hinted(a, target, controller, source, hint) || {
                    tick(b);
                    self.evaluate_requirement_static_hinted(b, target, controller, source, hint)
                }
            }
            R::Not(inner) => {
                tick(inner);
                !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint)
            }
            R::CastAs(spell) => match target {
                Target::Permanent(cid) => self.find_card_anywhere(*cid).is_some_and(|c| {
                    self.evaluate_requirement_static_hinted(spell, target, controller, source, hint)
                        || self.another_face_is(spell, c, controller)
                }),
                Target::Player(_) => false,
            },
            R::ControlledByYou => match target {
                // A `Target::Permanent` can address a spell on the stack (its
                // caster controls it), and a departed object falls back to the
                // CR 603.10 last-known controller in `died_card_snapshots`. The
                // battlefield answers first; the fallbacks are out-of-line
                // `or_else` calls, so they sit behind a branch.
                Target::Permanent(cid) => self.last_known_controller(*cid, hint) == Some(controller),
                Target::Player(p) => *p == controller,
            },
            R::YouControlledAsItDealtDamage => match target {
                Target::Permanent(cid) => self.controlled_as_it_dealt_damage(*cid, controller, hint),
                Target::Player(_) => false,
            },
            // CR 601.2c — "controlled by the same player as slot N". The
            // already-chosen slots live in `target_slots_scratch`, stamped by
            // the cast/activation validator; an unstamped slot passes.
            // CR 601.2c — the slots chosen so far, stamped by the validator.
            R::SlotsTotalManaValueAtMost(cap) => {
                self.slots_total_mana_value_ok(*cap, target, &self.target_slots_scratch)
            }
            R::SlotsTotalPowerAtMost(cap) => self.slots_total_power_ok(*cap, target, &self.target_slots_scratch),
            R::TargetsTakeDistinctTypeSlots(types) => {
                self.targets_take_distinct_type_slots(types, target, &self.target_slots_scratch)
            }
            R::SlotsTotalManaValueAtMostX => {
                let cap = source.and_then(|s| self.find_card_anywhere(s)).map_or(0, |c| c.cast_x_value);
                self.slots_total_mana_value_ok(cap, target, &self.target_slots_scratch)
            }
            R::SameControllerAsTargetSlot(slot) => {
                let ctrl_of = |t: &Target| match t {
                    Target::Permanent(cid) => match self.bf_hint_or_find(*cid, hint) {
                        Some(c) => Some(c.controller),
                        None => self.stack_spell_caster(*cid),
                    },
                    Target::Player(p) => Some(*p),
                };
                match self.target_slots_scratch.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) => ctrl_of(other).is_some() && ctrl_of(other) == ctrl_of(target),
                    None => true,
                }
            }
            R::DifferentControllerFromTargetSlot(slot) => {
                let ctrl_of = |t: &Target| match t {
                    Target::Permanent(cid) => match self.bf_hint_or_find(*cid, hint) {
                        Some(c) => Some(c.controller),
                        None => self.stack_spell_caster(*cid),
                    },
                    Target::Player(p) => Some(*p),
                };
                match self.target_slots_scratch.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) if other != target => ctrl_of(other) != ctrl_of(target),
                    _ => true,
                }
            }
            // CR 601.2c — "**another** target": not the object slot N already
            // holds. Same scratch, same vacuous answer while that slot is
            // unchosen.
            R::SameGraveyardAsTargetSlot(slot) => {
                match self.target_slots_scratch.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) => {
                        self.graveyard_holding(other).is_some()
                            && self.graveyard_holding(other) == self.graveyard_holding(target)
                    }
                    None => true,
                }
            }
            R::InGraveyardOfTargetSlotController(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.target_slot_controller(o).is_some_and(|p| self.graveyard_holding(target) == Some(p))),
            R::ControlledByOpponentOfTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|o| self.opposes_slot_player(o, target)),
            R::ManaValueAtMostTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| self.target_mana_value(target) <= self.target_mana_value(other)),
            R::PowerAtMostTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| self.target_power_at_most(target, other)),
            R::AttachedToTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| self.target_attached_to(target, other)),
            R::SameToughnessAsTargetSlot(slot) => {
                match self.target_slots_scratch.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) => {
                        self.target_toughness(other).is_some()
                            && self.target_toughness(other) == self.target_toughness(target)
                    }
                    None => true,
                }
            }
            R::SharesCreatureTypeWithTargetSlot(slot) => {
                self.targets_have_a_common_type(target, &self.target_slots_scratch, *slot)
            }
            R::SharesNoCreatureTypeWithTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| !self.targets_share_creature_type(other, target)),
            R::SharesCardTypeWithTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| self.targets_share_card_type(other, target)),
            R::ControllerCombatDamagedByTargetSlot(slot) => self
                .target_slots_scratch
                .get(*slot as usize)
                .and_then(|t| t.as_ref())
                .is_none_or(|other| self.slot_combat_damaged_controller(other, target)),
            R::NameDiffersFromOtherTargets => self.name_differs_from_other_targets(target, &self.target_slots_scratch),
            R::ManaValueDiffersFromOtherTargets => {
                self.mana_value_differs_from_other_targets(target, &self.target_slots_scratch)
            }
            R::OtherThanTargetSlot(slot) => {
                match self.target_slots_scratch.get(*slot as usize).and_then(|t| t.as_ref()) {
                    Some(other) => other != target,
                    None => true,
                }
            }
            // Backdraft — "choose a player who cast one or more sorcery
            // spells this turn".
            R::CastSorceryThisTurn => matches!(target, Target::Player(p)
                if self.players.get(*p).is_some_and(|pl| pl.sorceries_cast_this_turn > 0)),
            R::ControlledByActivePlayer => match target {
                Target::Permanent(cid) => {
                    self.last_known_controller(*cid, hint).is_some_and(|p| self.is_the_active_player(p))
                }
                Target::Player(p) => self.is_the_active_player(*p),
            },
            R::ControlledByOpponentToYourLeft => {
                let left = self.opponent_to_left_of(controller);
                match target {
                    Target::Permanent(cid) => left.is_some() && self.last_known_controller(*cid, hint) == left,
                    Target::Player(p) => left == Some(*p),
                }
            }
            R::IsObject(id) => *target == Target::Permanent(*id),
            R::TargetChosenAtRandom => true,
            R::ControlledBySeat(q) => match target {
                Target::Permanent(cid) => self.last_known_controller(*cid, hint) == Some(*q as usize),
                Target::Player(p) => *p == *q as usize,
            },
            R::ControlledByOpponent => match target {
                Target::Permanent(cid) => self
                    .last_known_controller(*cid, hint)
                    .is_some_and(|ctrl| !self.same_team(ctrl, controller)),
                Target::Player(p) => !self.same_team(*p, controller),
            },
            R::ProtectedByOpponent => match target {
                Target::Permanent(cid) => self.bf_hint_or_find(*cid, hint).is_some_and(|c| {
                    c.protected_by.is_some_and(|p| p != controller && !self.same_team(p, controller))
                }),
                Target::Player(_) => false,
            },
            R::ProtectedByTriggerPlayer => match target {
                Target::Permanent(cid) => self
                    .bf_hint_or_find(*cid, hint)
                    .is_some_and(|c| c.protected_by.is_some() && c.protected_by == self.trigger_event_player_scratch),
                Target::Player(_) => false,
            },
            R::ControlledByTriggerPlayer => {
                let Some(who) = self.trigger_event_player_scratch else { return false };
                match target {
                    Target::Permanent(cid) => {
                        let ctrl = match self.bf_hint_or_find(*cid, hint) {
                            Some(c) => Some(c.controller),
                            None => self
                                .stack_spell_caster(*cid)
                                // CR 108.4 — a card in a hidden/terminal zone
                                // has no controller; its owner stands in
                                // (Wrexial's "target instant or sorcery card
                                // in that player's graveyard").
                                .or_else(|| self.find_card_anywhere(*cid).map(|c| c.owner)),
                        };
                        ctrl == Some(who)
                    }
                    Target::Player(p) => *p == who,
                }
            }
            R::OwnedByDefendingPlayer => {
                let Some(defender) = self.defending_player_for_source(source) else {
                    return false;
                };
                match target {
                    Target::Permanent(cid) => {
                        self.find_card_anywhere(*cid).is_some_and(|c| c.owner == defender)
                    }
                    Target::Player(p) => *p == defender,
                }
            }
            // CR 506.2 / 508.1a — the *controlled by* sibling. `ControlledBy…`
            // reads the battlefield controller, which is what "target creature
            // defending player controls" means; the owned-by arm above is for
            // the clauses that reach a hidden zone.
            R::ControlledByDefendingPlayer | R::ControlledByTriggerSubjectsDefender => {
                let subjects = match req {
                    R::ControlledByTriggerSubjectsDefender => self.trigger_subject_defender(),
                    _ => None,
                };
                let Some(defender) = subjects.or_else(|| self.defending_player_in_combat(source)) else {
                    return false;
                };
                match target {
                    Target::Permanent(cid) => match self.bf_hint_or_find(*cid, hint) {
                        Some(c) => c.controller == defender,
                        // CR 108.4 — off the battlefield there is no
                        // controller; the owner stands in, as the sibling
                        // arms do.
                        None => {
                            self.find_card_anywhere(*cid).is_some_and(|c| c.owner == defender)
                        }
                    },
                    Target::Player(p) => *p == defender,
                }
            }
            R::OwnedByYou => match target {
                // Ownership is stable across zones — look the card up anywhere
                // (battlefield / graveyard / exile / stack) so "target creature
                // card in your graveyard" (Meren) resolves.
                Target::Permanent(cid) => self
                    .find_card_anywhere(*cid)
                    .map(|c| c.owner == controller)
                    .unwrap_or(false),
                Target::Player(_) => false,
            },
            R::DealtDamageToControllerThisTurn => match target {
                Target::Permanent(cid) => self.players[controller]
                    .creatures_that_damaged_me_this_turn
                    .contains(cid),
                Target::Player(_) => false,
            },
            // Read off the SOURCE's controller: the sacrificing opponent is
            // the evaluating player of an edict's candidate walk.
            R::CombatDamagedSourceControllerThisTurn => match target {
                Target::Permanent(cid) => {
                    let you = source.and_then(|s| self.last_known_controller(s, None)).unwrap_or(controller);
                    self.players[you].creatures_that_combat_damaged_me_this_turn.contains(cid)
                }
                Target::Player(_) => false,
            },
            // The turn's per-source damage log covers every victim — a blocker
            // that died, a planeswalker — combat or not.
            R::CombatDamagedACreatureThisTurn => {
                matches!(target, Target::Permanent(cid) if self.turn.combat_damaged_a_creature_this_turn.contains(cid))
            }
            R::DealtDamageThisTurnAsSource => match target {
                Target::Permanent(cid) => {
                    self.turn.damage_by_source_this_turn.iter().any(|(s, _)| s == cid)
                        || self.players.iter().any(|pl| pl.creatures_that_damaged_me_this_turn.contains(cid))
                        || self.battlefield.iter().any(|c| c.damaged_by_this_turn.contains(cid))
                }
                Target::Player(_) => false,
            },
            R::DamagedAPlayerThisTurn => match target {
                // CR 603.10 — a dying creature's own trigger reads it off the
                // death snapshot (Wave of Rats).
                Target::Permanent(cid) => self
                    .bf_hint_or_find(*cid, hint)
                    .map(|c| c.controller)
                    .or_else(|| self.died_card_snapshots.get(cid).map(|c| c.controller))
                    .is_some_and(|ctrl| {
                        self.players.iter().enumerate().any(|(p, pl)| {
                            p != ctrl && pl.creatures_that_damaged_me_this_turn.contains(cid)
                        })
                    }),
                Target::Player(_) => false,
            },
            R::CombatDamagedAPlayerThisTurn => match target {
                Target::Permanent(cid) => self
                    .bf_hint_or_find(*cid, hint)
                    .map(|c| c.controller)
                    .or_else(|| self.died_card_snapshots.get(cid).map(|c| c.controller))
                    .is_some_and(|ctrl| {
                        self.players.iter().enumerate().any(|(p, pl)| {
                            p != ctrl && pl.creatures_that_combat_damaged_me_this_turn.contains(cid)
                        })
                    }),
                Target::Player(_) => false,
            },
            R::PlayerDamagedBySourceThisGame => match target {
                Target::Player(p) => source
                    .and_then(|s| self.battlefield_find(s))
                    .is_some_and(|c| c.damaged_players_this_game.contains(p)),
                Target::Permanent(_) => false,
            },
            R::PlayerCombatDamagedBySourceThisTurn => match target {
                Target::Player(p) => source.is_some_and(|s| {
                    self.players[*p].creatures_that_combat_damaged_me_this_turn.contains(&s)
                }),
                Target::Permanent(_) => false,
            },
            R::PlayerDamagedBySourceThisTurn => match target {
                Target::Player(p) => source.is_some_and(|s| {
                    self.players[*p].creatures_that_damaged_me_this_turn.contains(&s)
                }),
                Target::Permanent(_) => false,
            },
            R::ControllerCombatDamagedBySourceThisTurn => match target {
                Target::Permanent(cid) => source.is_some_and(|s| {
                    self.bf_hint_or_find(*cid, hint).is_some_and(|c| {
                        self.players[c.controller].creatures_that_combat_damaged_me_this_turn.contains(&s)
                    })
                }),
                Target::Player(_) => false,
            },
            R::ControllerDescend(n) => {
                // Count permanent cards in the candidate's controller's
                // graveyard (CR 701.x — LCI Descend). For a `SelfHasKeywordWhile`
                // condition the controller arg already is the source's
                // controller, so read it directly.
                let owner = match target {
                    Target::Permanent(cid) => {
                        self.bf_hint_or_find(*cid, hint).map(|c| c.controller).unwrap_or(controller)
                    }
                    Target::Player(p) => *p,
                };
                let count = self.players[owner]
                    .graveyard
                    .iter()
                    .filter(|c| c.definition.is_permanent())
                    .count();
                count >= *n as usize
            }
            R::ControllerDrewAtLeastThisTurn(n) => {
                let owner = match target {
                    Target::Permanent(cid) => {
                        self.bf_hint_or_find(*cid, hint).map(|c| c.controller).unwrap_or(controller)
                    }
                    Target::Player(p) => *p,
                };
                self.players[owner].cards_drawn_this_turn >= *n
            }
            R::ControllerSacrificedArtifactThisTurn => {
                let owner = match target {
                    Target::Permanent(cid) => {
                        self.bf_hint_or_find(*cid, hint).map(|c| c.controller).unwrap_or(controller)
                    }
                    Target::Player(p) => *p,
                };
                self.players[owner].artifacts_sacrificed_this_turn > 0
            }
            R::ControllersTurn => {
                let owner = match target {
                    Target::Permanent(cid) => {
                        self.bf_hint_or_find(*cid, hint).map(|c| c.controller).unwrap_or(controller)
                    }
                    Target::Player(p) => *p,
                };
                self.on_active_team(owner)
            }
            R::ControllerCorrupted => {
                // Off the battlefield (a graveyard card — Geth's Summons) the
                // card's owner is the player asked about.
                let owner = match target {
                    Target::Permanent(cid) => self
                        .bf_hint_or_find(*cid, hint)
                        .map(|c| c.controller)
                        .or_else(|| self.find_card_anywhere(*cid).map(|c| c.owner))
                        .unwrap_or(controller),
                    Target::Player(p) => *p,
                };
                self.effective_poison(owner) >= 3
            }
            // "Any other target": a player is never the source (Matoc,
            // Lavamancer; the three earlier `any_target().and(OtherThanSource)`
            // pingers couldn't aim at a player).
            R::OtherThanSource if matches!(target, Target::Player(_)) => true,
            // CR 122.1 — a player's counters (Mutated Cultist's "or opponent").
            R::WithAnyCounter if matches!(target, Target::Player(_)) => {
                matches!(target, Target::Player(p) if self.players[*p].counter_total() > 0)
            }
            _ => {
                let Target::Permanent(cid) = target else { return false; };
                // Battlefield first, then graveyards, exile and the stack, so
                // reanimation (Goryo's Vengeance, Animate Dead) can validate
                // targets and counterspells (Mystical Dispute) can read a stack
                // spell's colors. Every leg is lazy, the stack included.
                let bf_card = self.bf_hint_or_find(*cid, hint);
                // The seven other places a card can be are one branch away,
                // not eight `Option::or_else` links: this build has no LTO, so
                // each link is an out-of-line call paid on the path where
                // `bf_card` has already answered.
                let card = match bf_card {
                    Some(c) => Some(c),
                    None => self.requirement_card_off_battlefield(*cid),
                };
                let Some(card) = card else { return false; };
                // CR 709.3b / 709.4 / 716.3b — a split / Adventure / Room
                // card off the battlefield is read with its zone's face.
                let face;
                let card = match bf_card {
                    None if Self::may_have_zone_face(card) => match self.face_view_of(card) {
                        Some(v) => {
                            face = v;
                            &face
                        }
                        None => card,
                    },
                    // CR 709.5 — a Room permanent has its unlocked doors' cost.
                    Some(bf) if bf.definition.room.is_some() => match bf.room_battlefield_view() {
                        Some(v) => {
                            face = v;
                            &face
                        }
                        None => card,
                    },
                    _ => card,
                };
                // Layer-4-aware card types for battlefield permanents (CR 613.2):
                // an artifact-ized creature (Phyrexian Scriptures I), an animated
                // land, a devotion-gated god filter by *computed* types; off the
                // battlefield, printed. Taken lazily: most arms never need the
                // layer view.
                type Computed = Option<std::sync::Arc<crate::game::layers::ComputedPermanent>>;
                // `computed()` is `None` exactly when the card isn't a live
                // battlefield permanent — `computed_permanent` returns `None`
                // off the battlefield and takes the printed view mid-gather —
                // so the arms that only need to know *that* ask this instead
                // and never force the cell.
                let computed_absent = || bf_card.is_none() || self.layer_reads_are_printed();
                // No `OnceCell`: one call evaluates one `req`, the arms are
                // exclusive, and composites recurse into a fresh frame, so
                // `computed()`, the card-type gate and the shallow creature-type
                // read each run at most once per invocation. A cell around a
                // once-per-call gate was measured as a loss.
                let computed = || -> Computed {
                    if self.layer_reads_are_printed() {
                        // Mid-recompute: printed types. A fast path, not the guard —
                        // `computed_permanent` enforces reentrancy for every caller.
                        //
                        // CR 613.8: the gather's condition-gated tail is not a
                        // mid-recompute read — a layer-7 condition asking about a
                        // layer-4 type change must see it. `layer_reads_are_printed`
                        // holds both conditions.
                        None
                    } else {
                        bf_card.and_then(|_| self.computed_permanent(*cid))
                    }
                };
                // The card-type family is most of the requirement traffic, and
                // the gather behind `computed()` is expensive. With no layer-4
                // card-type source in scope the printed line gives the same
                // answer, so ask the presence gate first. `bestowed` (CR
                // 702.103d) rewrites the type line without a `Modification`, so
                // it joins the gate off the card itself.
                let has_type = |t: crate::card::CardType| {
                    let gathered =
                        !computed_absent() && (card.bestowed || self.card_type_change_in_scope());
                    if !gathered {
                        // CR 611.3a — off the battlefield, a static's grant
                        // (Biotransference) beside the printed line.
                        let aside = t == crate::card::CardType::Creature
                            && bf_card.is_some()
                            && self.layer_reads_are_printed()
                            && crate::game::as_attached::set_aside_as_creature(card);
                        return card.definition.card_types.contains(&t) && !aside
                            || (bf_card.is_none() && self.card_off_battlefield_gains_card_type(card, t));
                    }
                    match computed() {
                        Some(cp) => cp.card_types().contains(&t),
                        None => card.definition.card_types.contains(&t),
                    }
                };
                // CR 613.2 layer 4 — a creature that gained a type (Jenova's
                // Mutant grant) matches by its *computed* subtypes on the
                // battlefield; off it (die-snapshots included, grants stamped at
                // death) the definition.
                // Mid-gather the computed view is off-limits, but stored layer-4
                // type changes are in `continuous_effects`: read them shallowly so
                // "as long as it's a Wall" sees a retyped permanent (CR 613.8;
                // Mistform Wall).
                // Presence-gated like `has_type` — this arm was where most
                // `computed_permanent` calls came from. `AddCreatureType` /
                // `SetCreatureTypes` are the only writers of
                // `subtypes.creature_types` and `shallow_creature_types` reads the
                // same two, so with neither in scope all three paths give the
                // printed line. No cell, for the reason above.
                let has_ctype = |ct: &crate::card::CreatureType| {
                    // CR 205.1a — a lost card type takes its creature types along.
                    if !self.creature_types_may_change() {
                        return card.definition.subtypes.creature_types.contains(ct);
                    }
                    match computed() {
                        Some(cp) => cp.subtypes().creature_types.contains(ct),
                        None => match self.shallow_creature_types(*cid) {
                            Some(types) => types.contains(ct),
                            None => card.definition.subtypes.creature_types.contains(ct),
                        },
                    }
                };
                // CR 613.2 layer-4 — subtypes/supertypes a permanent gained (or
                // lost) from a continuous effect (Vraska's Treasure, Song of the
                // Dryads' Forest, Sugar Coat's Food, the Ring-bearer's Legendary)
                // read from the *computed* type line on the battlefield.
                let has_atype = |a: &crate::card::ArtifactSubtype| match computed() {
                    Some(cp) => cp.subtypes().artifact_subtypes.contains(a),
                    None => card.definition.subtypes.artifact_subtypes.contains(a),
                };
                // Same gate, same argument: `AddLandType` / `SetLandTypes` /
                // `ReplaceBasicLandType` write `subtypes.land_types`, and a
                // permanent that stops being a land loses them (CR 205.1a).
                let has_ltype = |lt: &crate::card::LandType| {
                    if !self.land_types_may_change() {
                        return card.definition.subtypes.land_types.contains(lt);
                    }
                    match computed() {
                        Some(cp) => cp.subtypes().land_types.contains(lt),
                        // Mid-gather (a CDA counting Swamps): the printed line
                        // plus any static that adds the type (CR 613.1d — Urborg's
                        // Swamps reach Squelching Leeches).
                        None => {
                            card.definition.subtypes.land_types.contains(lt)
                                || (card.definition.is_land() && self.land_type_granted_to(card, *lt))
                        }
                    }
                };
                let has_stype = |st: &Supertype| match computed() {
                    Some(cp) => cp.supertypes().contains(st),
                    None => card.definition.supertypes.contains(st),
                };
                // CR 613.6 layer 6 — a keyword a STATIC grants (Levitation,
                // Akroma's Memorial) lives only in `continuous_effects`, and a
                // layer-6 strip (`RemoveAllAbilities`, `RemoveKeyword`) is equally
                // invisible to `CardInstance::has_keyword`, which reads instance
                // fields only. Ungated like `has_atype` / `has_stype`: `computed()`
                // runs at most once per invocation and the freeze scope's `perms`
                // memo serves repeats.
                let has_kw = |kw: &crate::card::Keyword| {
                    // Gated in both directions: the instance answer stands unless a
                    // continuous effect can move it. Lacking the keyword it can only
                    // GAIN it (`AddKeyword` is the only additive modification), and
                    // `keyword_grant_in_scope` is lane-backed; having it, it can only
                    // LOSE it — the rare branch, so `keyword_removal_in_scope` walks
                    // the board without a lane.
                    let on_instance = card.has_keyword(kw);
                    let can_move = if on_instance {
                        self.keyword_removal_in_scope(|k| k == kw)
                    } else {
                        self.keyword_grant_in_scope(|k| k == kw)
                    };
                    if !can_move {
                        // The ratchet: under `debug-assertions` the computed
                        // view still runs and must agree. The suite and every
                        // sweep cell audit both gates (PERF `(-303)` point 2).
                        debug_assert!(
                            match computed() {
                                Some(cp) => cp.keywords().has_kw(kw) == on_instance,
                                None => true,
                            },
                            "keyword gate said the layers cannot move {kw:?}, and they did",
                        );
                        return on_instance;
                    }
                    match computed() {
                        Some(cp) => cp.keywords().has_kw(kw),
                        None => on_instance,
                    }
                };
                // The payload-carrying twins: `Toxic(n)` / `Modular(n)` match
                // by discriminant, so they cannot go through `has_kw`.
                let has_kw_tag = |sample: &crate::card::Keyword| {
                    let want = std::mem::discriminant(sample);
                    let on_instance = card.has_keyword_tag(sample);
                    let can_move = if on_instance {
                        self.keyword_removal_in_scope(|k| std::mem::discriminant(k) == want)
                    } else {
                        self.keyword_grant_in_scope(|k| std::mem::discriminant(k) == want)
                    };
                    if !can_move {
                        // The same ratchet its sibling carries — it was the
                        // one gated path of the pair without one.
                        debug_assert!(
                            match computed() {
                                Some(cp) => cp
                                    .keywords()
                                    .iter()
                                    .any(|k| std::mem::discriminant(k) == want)
                                    == on_instance,
                                None => true,
                            },
                            "keyword-tag gate said the layers cannot move {sample:?}, and they did",
                        );
                        return on_instance;
                    }
                    match computed() {
                        Some(cp) => {
                            cp.keywords().iter().any(|k| std::mem::discriminant(k) == want)
                        }
                        None => on_instance,
                    }
                };
                // CR 613.5 layer 5 — `printed_color_set` (pips incl. hybrid and
                // Phyrexian, plus colour indicator; empty under Devoid) is the
                // whole answer off the battlefield; on it `SetColors` (Sinister
                // Strength, Painter's Servant), `AddColor` and `LoseAllColors`
                // are in the computed view only.
                let color_set = || -> crate::mana::ColorSet {
                    let printed = card.definition.printed_color_set();
                    // `card_color_change_unscoped` is the sound gate for the
                    // whole layer-5 family (`AddColor` / `SetColors` /
                    // `LoseAllColors`), by the same two routes the type gates
                    // use. Its doc asks a hot caller to give it its own valid
                    // flag rather than fold it into `type_bits`; this is that
                    // caller, and the flag is still owed.
                    if !self.card_color_change_unscoped() {
                        debug_assert!(
                            match computed() {
                                Some(cp) => cp.colors == printed,
                                None => true,
                            },
                            "colour gate said layer 5 is absent, and it was not",
                        );
                        return printed;
                    }
                    match computed() {
                        Some(cp) => cp.colors,
                        None => self.off_battlefield_colors(card),
                    }
                };
                use crate::card::CardType as CT;
                match req {
                    // CR 604.3 — Grist is a creature everywhere but the
                    // battlefield.
                    R::Creature => {
                        has_type(CT::Creature)
                            || (card.definition.creature_off_battlefield && computed_absent())
                    }
                    R::Artifact => has_type(CT::Artifact),
                    R::Enchantment => has_type(CT::Enchantment),
                    R::Planeswalker => has_type(CT::Planeswalker),
                    R::Permanent => card.definition.is_permanent(),
                    R::Land => has_type(CT::Land),
                    R::Nonland => !has_type(CT::Land),
                    R::Noncreature => !has_type(CT::Creature),
                    R::Tapped | R::TappedAsCastTarget => card.tapped,
                    R::Untapped => !card.tapped,
                    R::Unattached => card.attached_to.is_none() && card.attached_to_player.is_none(),
                    R::AttachedToYou => card.attached_to_player == Some(controller),
                    R::DealtDamageThisTurn => card.dealt_damage_this_turn,
                    R::DealtNoncombatDamageThisTurn => card.dealt_noncombat_damage_this_turn,
                    R::DamagedBySourceThisTurn => {
                        source.is_some_and(|s| card.damaged_by_this_turn.contains(&s))
                    }
                    R::CrewedThisTurnByMatching(inner) => card
                        .crewed_by
                        .iter()
                        .any(|s| self.evaluate_requirement_static(inner, &Target::Permanent(*s), controller, source)),
                    R::DamagedThisTurnByMatching(inner) => card
                        .damaged_by_this_turn
                        .iter()
                        .any(|s| match (&**inner, source) {
                            // One that has left: what rode it as it did (Scythe of the Wretched).
                            (R::IsHostOfSource, Some(src)) if self.battlefield_find(*s).is_none() => {
                                self.auras_at_death.get(s).is_some_and(|on| on.iter().any(|&(id, _)| id == src))
                            }
                            _ => self.evaluate_requirement_static(inner, &Target::Permanent(*s), controller, source),
                        }),
                    // Sentinel — "blocking or blocked by this creature",
                    // read off `block_map` in both directions.
                    R::BlockingYourCreature => self
                        .block_map
                        .get(cid)
                        .is_some_and(|a| a.iter().any(|&a| self.battlefield_find(a).is_some_and(|c| c.controller == controller))),
                    R::BlockingOrBlockedBySource => source.is_some_and(|s| {
                        self.block_map.get(&card.id).is_some_and(|atk| atk.contains(&s))
                            || self.block_map.get(&s).is_some_and(|atk| atk.contains(&card.id))
                    }),
                    R::BlockingHostOfSource => source
                        .and_then(|s| self.source_or_last_known(s))
                        .and_then(|s| s.attached_to)
                        .is_some_and(|host| self.block_map.get(&card.id).is_some_and(|atk| atk.contains(&host))),
                    R::BlockingOrBlockedByHostOfSource => source
                        .and_then(|s| self.source_or_last_known(s))
                        .and_then(|s| s.attached_to)
                        .is_some_and(|host| {
                            self.block_map.get(&card.id).is_some_and(|atk| atk.contains(&host))
                                || self.block_map.get(&host).is_some_and(|atk| atk.contains(&card.id))
                        }),
                    // The game-level pair log (PERF `(-285)`: the blocker's
                    // own list was a `CardData` write per blocker declared,
                    // and the log holds the same pairs), still gated on the
                    // source being on the battlefield as the field read was.
                    R::BlockedBySourceThisTurn => source
                        .and_then(|s| self.battlefield_find(s))
                        .is_some_and(|src| self.blocks_declared_this_turn.contains(&(src.id, card.id))),
                    R::BlockedBySourceNowOrAsItLeft => source.is_some_and(|s| {
                        if self.battlefield_find(s).is_some() {
                            self.block_map.get(&s).is_some_and(|atk| atk.contains(&card.id))
                        } else {
                            self.leaves_bf_lki.get(&s).is_some()
                                && matches!(
                                    self.step,
                                    crate::game::TurnStep::DeclareBlockers | crate::game::TurnStep::FirstStrikeDamage | crate::game::TurnStep::CombatDamage | crate::game::TurnStep::EndCombat
                                )
                                && self.combat_blocks().contains(&(s, card.id))
                        }
                    }),
                    // The game-level pair log, not the candidate's own field:
                    // the body that asks is an end-of-combat one and
                    // `resolve_combat` has already dropped `block_map`.
                    R::BlockedSourceThisCombat => source.is_some_and(|s| {
                        self.combat_blocks().contains(&(card.id, s))
                    }),
                    // Brine Hag fires from the graveyard, so the source's own
                    // damage log comes off its leaves-battlefield LKI.
                    R::DealtDamageToSourceThisTurn => source
                        .and_then(|s| {
                            self.battlefield_find(s)
                                .or_else(|| self.leaves_bf_lki.get(&s))
                                .or_else(|| self.died_card_snapshots.get(&s))
                        })
                        .is_some_and(|src| src.damaged_by_this_turn.contains(&card.id)),
                    // CR 105.2/202.2 — color is the union of the mana cost's
                    // colors and the color indicator (tokens, DFC backs), and
                    // empty under Devoid. `printed_colors` folds all three in.
                    R::HasColor(c) => color_set().contains(c),
                    R::HasKeyword(kw) => has_kw(kw),
                    R::HasBlitz => card.definition.alternative_cost.as_ref().is_some_and(|a| a.blitz),
                    R::HasToxic => has_kw_tag(&crate::card::Keyword::Toxic(0)),
                    R::HasCumulativeUpkeep => has_kw_tag(&crate::card::Keyword::CumulativeUpkeep(
                        crate::card::CumulativeUpkeepCost::FlipCoin,
                    )),
                    R::HasModular => has_kw_tag(&crate::card::Keyword::Modular(0)),
                    R::HasHexproof => match computed() {
                        Some(cp) => cp.keywords().iter().any(crate::card::Keyword::is_hexproof),
                        None => card.definition.keywords.iter().any(crate::card::Keyword::is_hexproof),
                    },
                    R::HasProtection => match computed() {
                        Some(cp) => cp.keywords().iter().any(crate::card::Keyword::is_protection),
                        None => card.has_protection(),
                    },
                    R::HasPartner => match computed() {
                        Some(cp) => cp.keywords().iter().any(crate::card::Keyword::is_partner),
                        None => card.has_partner(),
                    },
                    R::HasMutate => card.definition.mutate.is_some(),
                    R::AuraWithEnchantCreature => card.definition.is_aura_with_enchant_creature(),
                    R::HasMorphAbility => card.definition.has_morph_ability(),
                    R::HasFreerunning => card.definition.alternative_cost.as_ref().is_some_and(|a| a.freerunning),
                    R::HasNoAbilities => match computed() {
                        Some(cp) => {
                            card.definition.has_no_abilities_with(cp.keywords(), cp.lost_all_abilities)
                                && (cp.lost_all_abilities || !self.is_granted_an_ability(card))
                        }
                        None => card.definition.has_no_abilities(),
                    },
                    R::HasCyclingAbility => card.definition.has_cycling_ability(),
                    R::HasAffinity => card.definition.has_affinity(),
                    R::IsHarnessed => card.harnessed,
                    R::IsCombined => card.is_combined(),
                    R::HasKickerAbility => card.definition.has_kicker_ability(),
                    R::HasActivatedAbility => card.definition.has_activated_ability(),
                    // Printed or granted (Cryptolith Rite), unless it has lost them.
                    R::HasTapAbility => {
                        !computed().is_some_and(|cp| cp.lost_all_abilities)
                            && card.definition.activated_abilities.iter().any(|a| a.tap_cost)
                            || self.granted_abilities_for(card.id).iter().any(|a| a.tap_cost)
                    }
                    R::HasEmbalmOrEternalize => card.definition.has_embalm_or_eternalize(),
                    R::HasDisturb => card.definition.has_disturb(),
                    R::FaceDownCreatureCard => card.face_down && card.face_up_def.as_ref().is_some_and(|d| d.is_creature()),
                    R::HasUnearth => card.definition.has_unearth(),
                    R::WasUnearthed => self.was_unearthed(card),
                    R::HasMarkedDamage => card.damage > 0,
            R::HasHybridManaInCost => card.definition.cost.has_hybrid(),
            R::HasExhaustAbility => card.definition.activated_abilities.iter().any(|a| a.exhaust),
            R::DrawnThisTurn => self.arrived_in_hand_this_turn(card.id, true),
            R::PutIntoHandThisTurn => self.arrived_in_hand_this_turn(card.id, false),
            R::NamedLikeLastTurnsDamagerOfYou => {
                self.players[controller].last_turns_damager_names.contains(&card.definition.name)
            }
            R::ExiledFromYourGraveyardThisTurn => {
                self.turn.exiled_from_graveyard_this_turn.contains(&(controller as u8, card.id))
            }
                    R::HasFlashback => card.definition.has_flashback_ability(),
                    R::HasMadness => {
                        card.definition.madness_cost().is_some() || self.granted_madness(card.owner, card).is_some()
                    }
                    R::HasWarp => card.definition.alternative_cost.as_ref().is_some_and(|a| a.warp),
                    R::WasCastFromHand => !card.is_token && card.cast_from_hand,
                    R::WasCastFromLibrary => !card.is_token && card.cast_from_library,
                    R::EnteredFromLibrary => card.entered_from_library,
                    R::WasCastFromGraveyard => !card.is_token && card.cast_from_graveyard,
                    R::WasCastFromExile => !card.is_token && card.cast_from_exile,
                    R::EnteredByCast => card.entered_by_cast,
                    R::IsPreparedSpell => self.is_prepared_spell(card),
                    R::SharesCardTypeWithExiledBySource => self
                        .shares_card_type_with_exiled_by(source, &card.definition),
                    // CR 613 — every P/T leaf below reads the *computed* view, so an
                    // anthem or a shrink (The Hippodrome's -5/-0) counts — the
                    // comparison arms included (they read the anthem-blind
                    // `CardInstance::power()` until 2026-09-16).
                    R::PowerAtMost(n) => {
                        self.computed_is_creature(card) && self.effective_power(card) <= *n
                    }
                    R::PowerAtMostSourcePower => {
                        // A death trigger's source has left the battlefield
                        // (Body Launderer): read the card where it now is.
                        self.computed_is_creature(card)
                            && source
                                .and_then(|s| {
                                    self.source_power_lki(s)
                                        .or_else(|| self.find_card_anywhere(s).map(|src| self.effective_power(src)))
                                })
                                .is_some_and(|power| self.effective_power(card) <= power)
                    }
                    R::ToughnessAtMost(n) => {
                        self.computed_is_creature(card) && self.effective_toughness(card) <= *n
                    }
                    R::PowerAtLeast(n) => {
                        self.computed_is_creature(card) && self.effective_power(card) >= *n
                    }
                    R::PowerParity { odd } => {
                        self.computed_is_creature(card)
                            && (self.effective_power(card).rem_euclid(2) == 1) == *odd
                    }
                    R::ToughnessAtLeast(n) => {
                        self.computed_is_creature(card) && self.effective_toughness(card) >= *n
                    }
                    R::ToughnessGreaterThanPower => {
                        self.computed_is_creature(card)
                            && self.effective_toughness(card) > self.effective_power(card)
                    }
                    R::PowerToughnessUnequal => {
                        self.computed_is_creature(card)
                            && self.effective_toughness(card) != self.effective_power(card)
                    }
                    // "…power greater than its base power": what layers 7a/7b
                    // left (CR 613.4), not the printed box, which reads 0 for
                    // every `*`.
                    R::PowerGreaterThanBasePower => {
                        self.computed_is_creature(card)
                            && self.effective_power(card) > self.base_pt_of(card).0
                    }
                    R::PowerDifferentFromBasePower => {
                        self.computed_is_creature(card)
                            && self.effective_power(card) != self.base_pt_of(card).0
                    }
                    R::PowerPlusToughnessAtMost(n) => {
                        self.computed_is_creature(card)
                            && self
                                .effective_power(card)
                                .saturating_add(self.effective_toughness(card))
                                <= *n
                    }
                    R::PowerLessThanSource => {
                        // A source sacrificed to pay for the ability (Lena,
                        // Selfless Champion) is read by last known
                        // information (CR 608.2h).
                        let src_power = source.and_then(|s| match self.battlefield_find(s) {
                            Some(src) => Some(self.effective_power(src)),
                            None => self
                                .died_card_snapshots
                                .get(&s)
                                .or_else(|| self.leaves_bf_lki.get(&s))
                                .map(|c| c.power()),
                        });
                        src_power.is_some_and(|sp| self.computed_is_creature(card) && self.effective_power(card) < sp)
                    }
                    R::GreaterPowerOrToughnessThanSource => {
                        source.and_then(|s| self.battlefield_find(s)).is_some_and(|src| {
                            self.computed_is_creature(card)
                                && (self.effective_power(card) > self.effective_power(src)
                                    || self.effective_toughness(card)
                                        > self.effective_toughness(src))
                        })
                    }
                    R::PowerGreaterThanSource => {
                        source.and_then(|s| self.battlefield_find(s)).is_some_and(|src| {
                            self.computed_is_creature(card)
                                && self.effective_power(card) > self.effective_power(src)
                        })
                    }
                    R::WithCounter(k) => card.counter_count(*k) > 0,
                    R::WithCounterAtLeast(k, n) => card.counter_count(*k) >= *n,
                    R::WithAnyCounter => card.has_any_counter(),
                    R::HasNoCounters => !card.has_any_counter(),
                    R::HasForetell => card.definition.foretell_cost.is_some(),
                    R::ForetoldThisTurn => self.foretold_by_its_owner(card),
                    R::BasePowerOrToughnessIs(n) => {
                        let (p, t) = self.base_pt_of(card);
                        self.computed_is_creature(card) && (p == *n || t == *n)
                    }
                    R::BasePowerOrToughnessAtMost(n) => {
                        let (p, t) = self.base_pt_of(card);
                        self.computed_is_creature(card) && (p <= *n || t <= *n)
                    }
                    R::BasePowerIs(n) => self.computed_is_creature(card) && self.base_pt_of(card).0 == *n,
                    R::BasePowerToughnessIs(p, t) => {
                        self.computed_is_creature(card) && self.base_pt_of(card) == (*p, *t)
                    }
                    R::ExiledInsteadOfDyingThisTurn => self.turn.dies_to_exile_eot.contains(&card.id)
                        && self.exile.iter().any(|c| c.id == card.id),
                    R::HasSupertype(st) => has_stype(st),
                    // Off the battlefield the owner's statics can add types
                    // (Maskwood Nexus, Ashes of the Fallen) — the printed
                    // twin's read (a four-seat strict debug pod, seed 63029:
                    // Phabine in a Maskwood owner's graveyard is a Zombie).
                    R::HasCreatureType(ct) if bf_card.is_none() => {
                        self.card_off_battlefield_has_creature_type(card, *ct)
                    }
                    R::HasCreatureType(ct) => has_ctype(ct) || self.permanent_is_changeling(card),
                    // CR 613.1d — an outlaw on the battlefield reads its
                    // layered types (Vihaan's Treasures, animated as Construct
                    // Assassins, are outlaws until end of turn).
                    R::IsOutlaw => has_type(CT::Creature)
                        && (self.permanent_is_changeling(card)
                            || OUTLAW_TYPES.iter().any(has_ctype)),
                    R::HasLandType(lt) => has_ltype(lt),
                    R::ControllerControlsLandType(lt) => {
                        self.seat_controls_land_type(card.controller, *lt)
                    }
                    R::HasArtifactSubtype(a) => has_atype(a),
                    R::HasEnchantmentSubtype(e) => card.is_enchantment_kind(e),
                    R::HasPlaneswalkerType(pw) => card.definition.subtypes.planeswalker_subtypes.contains(pw),
                    R::IsToken => card.is_token,
                    R::RoomDoorUnlocked(bit) => card.unlocked_doors & bit != 0,
                    R::NotToken => !card.is_token,
                    // CR 605.1a — a permanent's printed mana ability. It fell
                    // to the default arm here, so on the battlefield no
                    // permanent had one: Midnight Arsonist's "artifacts
                    // without mana abilities" took mana rocks too.
                    R::HasManaAbility => card
                        .definition
                        .activated_abilities
                        .iter()
                        .any(|a| crate::game::actions::is_mana_ability(&a.effect)),

                    R::Warped => card.warped,
                    R::Bargained => card.bargained,
                    R::ExiledByWarp => self.warped_into_exile(card.id),
                    R::HasPhyrexianManaInCost => card.definition.cost.has_phyrexian(),
                    // Mitotic Manipulation — "if it has the same name as a permanent".
                    R::SameNameAsAPermanent => {
                        self.battlefield.iter().any(|p| p.definition.name == card.definition.name)
                    }
                    R::SameNameAsACreatureYouControl => self.same_name_as_a_creature_of(card, controller, source),
            R::SameNameAsANontokenPermanent => self.same_name_as_a_nontoken_permanent(card),
                    R::SameNameAsAGraveyardCard => self.same_name_as_a_graveyard_card(card),
                    R::SameNameAsACardInYourGraveyard => {
                        self.players[controller].graveyard.iter().any(|c| c.definition.name == card.definition.name)
                    }
                    R::SharesNameWithAnotherHandCard => self.shares_name_with_another_hand_card(card),
                    R::SacrificedThisTurn => self.turn.sacrificed_this_turn.contains(&card.id),
                    R::IsBasicLand => self.is_land_now(card) && self.is_basic_card(card),
                    R::HasAwaken => card.definition.alternative_cost.as_ref().is_some_and(|a| a.awaken),
                    R::IsNonbasicLand => self.is_land_now(card) && !self.is_basic_card(card),
                    R::ProducesColorless => card.definition.produces_colorless(),
                    // CR 613.1d — a battlefield permanent's snow is its layered
                    // supertype (Thermal Flux toggles it).
                    R::IsSnow => has_stype(&Supertype::Snow),
                    R::IsAttacking => self.is_or_was_attacking(card.id),
                    R::IsAttackingYou => self.creature_is_attacking_seat(card.id, controller),
                    R::IsAttackingYouOrYourPlaneswalker => self.creature_is_attacking_seat_or_its_planeswalker(card.id, controller),
                    R::IsAttackingAnOpponent => {
                        self.creature_is_attacking_an_opponent_of(card.id, controller)
                    }
                    R::IsAttackingOpponentPlayer => self.creature_is_attacking_opponent_player(card.id, controller),
                    R::IsAttackingBattle => self.creature_is_attacking_a_battle(card.id),
                    R::IsAttackingChosenPlayerOfSource => self.attacking_chosen_player_of(card.id, source),
                    R::IsAttackingSameAsSource => self.attacking_same_as_source(card.id, source),
                    R::ControlledByChosenPlayerOfSource => self.controlled_by_chosen_player_of(card.id, source),
                    R::IsAttackingTriggerPlayer => self.attacking_trigger_player(card.id),
                    // CR 509.1h — "unblocked" exists only once blockers are
                    // declared; in the declare attackers step it is neither.
                    R::IsUnblocked => {
                        matches!(
                            self.step,
                            crate::game::TurnStep::DeclareBlockers
                                | crate::game::TurnStep::FirstStrikeDamage
                                | crate::game::TurnStep::CombatDamage
                                | crate::game::TurnStep::EndCombat
                        ) && self.attacking.iter().any(|a| a.attacker == card.id)
                            && !self.blocked_attackers.contains(&card.id)
                    }
                    R::IsBlocked => self.blocked_attackers.contains(&card.id),
                    R::IsBlocking => {
                        self.block_map.contains_key(&card.id) || self.left_while_blocking.contains(&card.id)
                    }
                    // Symmetric: the candidate blocks the source, or the source
                    // blocks the candidate (Gomazoa's "each creature it's
                    // blocking").
                    R::InCombatWithSource => source.is_some_and(|src| {
                        // CR 113.7a — a source that left is asked for its last blocks.
                        if self.battlefield_find(src).is_none() {
                            return self.combat_blocks().iter().any(|&p| p == (src, *cid) || p == (*cid, src));
                        }
                        self.blockers_of(src).contains(cid)
                            || self.attackers_blocked_by(*cid).contains(&src)
                            || self.attackers_blocked_by(src).contains(cid)
                            || self.blockers_of(*cid).contains(&src)
                    }),
                    R::AttackedThisTurn => card.attacked_this_turn,
                    R::AttackedYouThisTurn => 1u16.checked_shl(controller as u32).is_some_and(|b| card.attacked_players & b != 0),
                    R::BlockedThisTurn => card.blocked_this_turn,
                    &R::InCombatSinceYourLastUpkeep { attacked, blocked, was_blocked } => {
                        self.in_combat_since_last_upkeep(card, controller, (attacked, blocked, was_blocked))
                    }
                    R::WasBlockedThisTurn => {
                        self.blocks_declared_this_turn.iter().any(|(_, a)| *a == card.id)
                    }
                    R::FaceDown => card.face_down,
                    R::PutIntoGraveyardThisTurn => {
                        self.players.iter().any(|p| p.graveyard_ids_this_turn.contains(cid))
                    }
                    R::PutIntoGraveyardThisCombat => self.put_into_graveyard_this_combat(*cid),
                    R::PutIntoGraveyardFromLibraryThisTurn => {
                        self.players.iter().any(|p| p.binned_from_library_this_turn.contains(cid))
                    }
                    R::MilledThisTurn => self.players.iter().any(|p| p.milled_ids_this_turn.contains(cid)),
                    // CR 603.4 — entered this turn (stamped on every ETB).
                    R::EnteredThisTurn => card.entered_turn == Some(self.turn_number),
                    R::EnteredSinceYourLastTurn => {
                        card.entered_turn.is_some_and(|t| t > self.players[controller].last_turn_ended)
                    }
                    R::ControlledSinceYourTurnBegan => !card.summoning_sick,
                    R::StartedTurnUntapped => self.started_turn_untapped(card),
                    R::PaidGrantedOffspring => card.paid_granted_offspring(),
                    R::HasSticker(kinds) => card.has_sticker_of(*kinds),
                    R::PowerOrToughnessOfSource => source.and_then(|s| self.battlefield_find(s)).is_some_and(|src| {
                        self.computed_is_creature(card)
                            && (self.effective_power(card) == self.effective_power(src)
                                || self.effective_toughness(card) == self.effective_toughness(src))
                    }),
                    R::CreatureTypesAtLeast(n) => {
                        self.permanent_is_changeling(card)
                            || self.computed_permanent(card.id).map_or_else(
                                || card.definition.subtypes.creature_types.len(),
                                |c| c.subtypes().creature_types.len(),
                            ) >= *n as usize
                    }
                    R::EnteredFromGraveyardThisTurn => {
                        self.entered_from_graveyard_this_turn.contains(cid)
                    }
                    R::EnteredFromExileThisTurn => {
                        self.entered_from_exile_this_turn.contains(cid)
                    }
                    R::EnteredFromHandThisTurn => self.entered_from_hand_this_turn.contains(cid),
                    R::LastDrawnThisTurn => false,
                    // CR 303 — "enchanted" = an Aura is attached. Equipment also
                    // sets `attached_to`, so require the attachment be an
                    // enchantment to exclude it.
                    R::IsEnchanted => self.permanent_is_enchanted(*cid),
                    R::EnchantedByAnotherAura => self.enchanted_by_aura_other_than(*cid, source),
                    R::EnchantedByYourAura => self.enchanted_by_aura_of(*cid, controller),
                    R::IsCommander => (match hint {
                        Some(c) if c.id == *cid => self.is_commander_instance(c),
                        _ => self.is_commander(*cid),
                    }) || self.scratch.unseated_commanders.contains(cid),
                    R::PutIntoGraveyardFromBattlefieldThisTurn => {
                        self.deaths.graveyard_from_battlefield_this_turn.contains(cid)
                    }
                    // CR 301.5 — "equipped" = an Equipment is attached.
                    R::IsEquipped => self.attached_equipment_count(*cid) > 0,
                    R::EquippedByMatching(filter) => self.equipped_by_matching(*cid, filter, controller),
                    R::AttachedByMatching(filter) => self.attached_by_matching(*cid, filter, controller),
                    R::AttachedToMatching(filter) => self.attached_to_matching(card, filter, controller),
                    // CR 701.60 — suspected.
                    R::IsSuspected => card.suspected,
                    R::IsRenowned => card.renowned,
                    R::IsGoaded => self.is_goaded(card),
                    R::HadToAttackThisCombat => self.had_to_attack.contains(cid),
                    // CR 702.103 — on the battlefield as a bestowed Aura.
                    R::IsBestowed => card.bestowed,
                    // CR 301.5 — equipped by at least `n` Equipment (Balan).
                    R::EquippedByAtLeast(n) => {
                        self.attached_equipment_count(*cid) as u32 >= *n
                    }
                    // CR 700.9 — counters, equipped, or enchanted by an Aura
                    // the permanent's own controller controls.
                    R::IsModified => {
                        card.has_any_counter()
                            || self.attached_equipment_count(*cid) > 0
                            || self.enchanted_by_aura_of(*cid, card.controller)
                            // CR 603.10a — a death trigger looks back.
                            || (self.battlefield.find_by_id(*cid).is_none()
                                && self.left_modified_by_attachments(card))
                    }
                    // CR 506.5: attacking alone = card is in attacking AND
                    // there is exactly one declared attacker.
                    // One that has since left the battlefield still counts
                    // (`left_while_attacking`): a death trigger looks back
                    // (CR 603.10a; Thijarian Witness).
                    R::IsAttackingAlone => {
                        self.attacking.len() + self.left_while_attacking.len() == 1
                            && self.is_or_was_attacking(card.id)
                    }
                    // CR 506.5: blocking alone = card is in block_map keys
                    // AND there is exactly one declared blocker.
                    R::IsBlockingAlone => {
                        self.block_map.len() + self.left_while_blocking.len() == 1
                            && (self.block_map.contains_key(&card.id) || self.left_while_blocking.contains(&card.id))
                    }
                    R::IsSpellOnStack => self.stack.iter().any(|si| matches!(si, StackItem::Spell { card: c, .. } if c.id == card.id)),
                    // CR 115 — a stack spell that targets the chooser or a
                    // permanent they control (Hindering Light).
                    R::SpellTargetsControllerOrControlled => self.stack.iter().any(|si| {
                        let StackItem::Spell { card: c, target, additional_targets, .. } = si else { return false };
                        if c.id != card.id { return false; }
                        target.iter().chain(additional_targets.iter()).any(|t| match t {
                            crate::game::types::Target::Player(p) => *p == controller,
                            crate::game::types::Target::Permanent(id) => self
                                .battlefield
                                .iter()
                                .any(|o| o.id == *id && o.controller == controller),
                        })
                    }),
                    R::SpellTargetsCreature => self.stack.iter().any(|si| {
                        let StackItem::Spell { card: c, target, additional_targets, .. } = si else { return false };
                        c.id == card.id
                            && target.iter().chain(additional_targets.iter()).any(|t| {
                                matches!(t, crate::game::types::Target::Permanent(id)
                                    if self.battlefield.find_by_id(*id).is_some_and(|o| self.computed_is_creature(o)))
                            })
                    }),
                    R::AbilityTargetsMatching(inner) => self.stack.iter().any(|si| {
                        let StackItem::Trigger { source: s, target, additional_targets, ability_id, .. } = si
                        else {
                            return false;
                        };
                        *s == card.id
                            && *ability_id == 0
                            && target.iter().chain(additional_targets.iter()).any(|t| {
                                self.evaluate_requirement_static(inner, t, controller, source)
                            })
                    }),
                    R::SpellTargetsMatching(inner) => self.stack.iter().any(|si| {
                        let StackItem::Spell { card: c, target, additional_targets, .. } = si else { return false };
                        c.id == card.id
                            && target.iter().chain(additional_targets.iter()).any(|t| {
                                self.evaluate_requirement_static(inner, t, controller, source)
                            })
                    }),
                    // Equinox — a stack spell whose effect destroys lands, and
                    // that either sweeps them or points at one of yours.
                    R::SpellWouldDestroyALandYouControl => self.stack.iter().any(|si| {
                        let StackItem::Spell { card: c, target, additional_targets, .. } = si
                        else {
                            return false;
                        };
                        if c.id != card.id {
                            return false;
                        }
                        let (targeted, mass) = effect_destroys_lands(&c.definition.effect);
                        if mass {
                            return self
                                .battlefield
                                .iter()
                                .any(|o| o.controller == controller && self.is_land_now(o));
                        }
                        targeted
                            && target.iter().chain(additional_targets.iter()).any(|t| {
                                matches!(t, crate::game::types::Target::Permanent(pid)
                                    if self.battlefield.iter().any(|o| {
                                        o.id == *pid
                                            && o.controller == controller
                                            && self.is_land_now(o)
                                    }))
                            })
                    }),
                    R::TargetsAPermanentYouControlMatching(inner) => {
                        let hits = |t: &crate::game::types::Target| {
                            matches!(t, crate::game::types::Target::Permanent(pid)
                                if self.battlefield.iter().any(|o| o.id == *pid && o.controller == controller)
                                    && self.evaluate_requirement_static(inner, t, controller, source))
                        };
                        self.stack.iter().any(|si| match si {
                            StackItem::Spell { card: c, target, additional_targets, .. } => {
                                c.id == card.id && target.iter().chain(additional_targets.iter()).any(hits)
                            }
                            StackItem::Trigger { source: sid, target, .. } => {
                                *sid == card.id && target.iter().any(hits)
                            }
                        })
                    }
                    // The latest activation of `card` targets only the
                    // evaluating source (Bill Potts).
                    R::ActivatedAbilityTargetsOnlySource => source.is_some_and(|src| {
                        self.stack.iter().rev().find_map(|si| match si {
                            StackItem::Trigger { source: s, activated: true, target, additional_targets, .. }
                                if *s == card.id =>
                            {
                                Some(additional_targets.is_empty()
                                    && *target == Some(crate::game::types::Target::Permanent(src)))
                            }
                            _ => None,
                        }) == Some(true)
                    }),
                    R::ActivatedAbilityTargetsMatching(inner) => self
                        .stack
                        .iter()
                        .rev()
                        .find_map(|si| match si {
                            StackItem::Trigger { source: s, activated: true, target, additional_targets, .. }
                                if *s == card.id =>
                            {
                                Some(target.iter().chain(additional_targets.iter()).any(|t| {
                                    self.evaluate_requirement_static(inner, t, controller, source)
                                }))
                            }
                            _ => None,
                        })
                        == Some(true),
                    R::SpellTargetsOnlySource => source.is_some_and(|src| {
                        self.stack.iter().any(|si| {
                            let StackItem::Spell { card: c, target, additional_targets, .. } = si
                            else {
                                return false;
                            };
                            c.id == card.id
                                && *target == Some(crate::game::types::Target::Permanent(src))
                                && additional_targets.iter().all(|a| Some(a) == target.as_ref())
                        })
                    }),
                    // CR 115.7 — "target spell with a single target": exactly
                    // one filled slot, any object (Ricochet Trap, Redirect
                    // Lightning on a counterspell). An untargeted spell's
                    // stale auto-pick doesn't count (CR 601.2c).
                    R::SpellWithSingleTarget => self.stack.iter().any(|si| match si {
                        StackItem::Spell { card: c, target: Some(_), additional_targets, .. }
                            if c.id == card.id && additional_targets.is_empty() =>
                        {
                            c.definition.effect.requires_target()
                        }
                        _ => false,
                    }),
                    // "Targets only a single permanent or player" (Radiant
                    // Performer): once, at a battlefield permanent or a player.
                    R::SpellTargetsOnlyOneCreature => self.stack.iter().any(|si| match si {
                        StackItem::Spell { card: c, target: Some(Target::Permanent(id)), additional_targets, .. } if c.id == card.id => {
                            c.definition.effect.requires_target()
                                && additional_targets.iter().all(|t| *t == Target::Permanent(*id))
                                && self.battlefield.find_by_id(*id).is_some_and(|o| self.computed_is_creature(o))
                        }
                        _ => false,
                    }),
                    R::SpellTargetsSinglePermanentOrPlayer => self.stack.iter().any(|si| match si {
                        StackItem::Spell { card: c, target: Some(t), additional_targets, .. }
                            if c.id == card.id && additional_targets.is_empty() =>
                        {
                            c.definition.effect.requires_target()
                                && match t {
                                    Target::Player(_) => true,
                                    Target::Permanent(id) => self.battlefield_find(*id).is_some(),
                                }
                        }
                        _ => false,
                    }),
                    R::SpellTargetsOnlyOneOpponentOrTheirs => self.spell_targets_only_one_opponent_or_theirs(card.id, controller),
                    // CR 115.1 — "with one or more targets" (Wyll's Reversal).
                    R::SpellWithAnyTarget => self.stack.iter().any(|si| match si {
                        StackItem::Spell { card: c, target, additional_targets, .. } if c.id == card.id => {
                            target.is_some() || !additional_targets.is_empty()
                        }
                        _ => false,
                    }),
                    // Wash Away's base mode: a stack spell cast from
                    // anywhere but its owner's hand (CR 702.148 bracket).
                    R::SaddledSourceThisTurn => source.is_some_and(|s| {
                        self.battlefield_find(s).is_some_and(|m| m.saddled_by.contains(cid))
                    }),
                    R::CrewedSourceThisTurn => source.is_some_and(|s| {
                        self.battlefield_find(s).is_some_and(|m| m.crewed_by.contains(cid))
                    }),
                    R::SecondSpellCastThisTurn => {
                        self.players.iter().any(|p| p.cast_turns_second_spell == Some(*cid))
                            && self.stack.iter().any(|si| matches!(si, StackItem::Spell { card, .. } if card.id == *cid))
                    }
                    R::SpellNoManaSpent => self.stack.iter().any(|si| matches!(
                        si,
                        StackItem::Spell { card: c, mana_spent, .. } if c.id == card.id && *mana_spent == 0
                    )),
                    R::SpellNotCastFromHand => self.stack.iter().any(|si| matches!(
                        si,
                        StackItem::Spell { card: c, .. } if c.id == card.id && !c.cast_from_hand
                    )),
                    // A stamped ability is targeted by its own id
                    // (`evaluate_requirement_on_ability`); its source names
                    // only an unstamped fixture's.
                    R::HasAbilityOnStack => self.has_unstamped_ability_from(card.id, false),
                    R::HasTriggeredAbilityOnStack => self.has_unstamped_ability_from(card.id, true),
                    R::ManaValueAtMost(n) => card.definition.cost.cmc() <= *n,
                    R::ManaValueAtMostOpponentsAttackedThisCombat => {
                        card.definition.cost.cmc() <= self.players_declared_attacked_this_combat()
                    }
                    R::ManaValueAtMostDevotion(color) => {
                        card.definition.cost.cmc() <= self.devotion_to(controller, &[*color]).max(0) as u32
                    }
                    R::ManaValueAtMostDevotionTo(colors) => {
                        card.definition.cost.cmc() <= self.devotion_to(controller, colors).max(0) as u32
                    }
                    // Battlefield permanents, so the battlefield-aware walker:
                    // `evaluate_requirement_on_card` (the library/hand path) answers
                    // `false` to every battlefield-state predicate, so a `Tapped`
                    // inner filter counted zero. `_static_on` takes the instance, so
                    // no lookup.
                    R::ManaValueAtMostCountersAmongYours => {
                        card.definition.cost.cmc() <= self.counters_among_permanents_of(controller)
                    }
                    // "The number of [inner] YOU control": only the evaluating
                    // player's permanents count (Anticausal Vestige's lands).
                    R::ManaValueAtMostYourCount(inner) => {
                        let n = self
                            .battlefield
                            .iter()
                            .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                            .count() as u32;
                        card.definition.cost.cmc() <= n
                    }
                    R::ToughnessAtMostYourCount(inner) => {
                        let n = self
                            .battlefield
                            .iter()
                            .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                            .count() as i32;
                        self.computed_is_creature(card)
                            && self
                                .computed_permanent(card.id)
                                .map(|cp| cp.toughness)
                                .unwrap_or_else(|| card.toughness())
                                <= n
                    }
                    // Ghastly Demise — "toughness ≤ cards in your graveyard".
                    R::ToughnessAtMostGraveyardCount => {
                        let n = self.players[controller].graveyard_card_count() as i32;
                        self.computed_is_creature(card)
                            && self
                                .computed_permanent(card.id)
                                .map(|cp| cp.toughness)
                                .unwrap_or_else(|| card.toughness())
                                <= n
                    }
                    // Temporary Insanity — "power < cards in your graveyard".
                    R::PowerLessThanYourGraveyardCount => {
                        let n = self.players[controller].graveyard_card_count() as i32;
                        self.computed_is_creature(card)
                            && self
                                .computed_permanent(card.id)
                                .map(|cp| cp.power)
                                .unwrap_or_else(|| card.power())
                                < n
                    }
                    R::PowerAtMostSourceCounters(kind) => {
                        // CR 608.2b — the source may have paid itself as the
                        // ability's cost (Legacy's Allure sacrifices itself),
                        // so fall back to its last-known battlefield counters.
                        let n = source
                            .and_then(|sid| {
                                self.battlefield_find(sid)
                                    .or_else(|| self.died_card_snapshots.get(&sid))
                                    .or_else(|| self.leaves_bf_lki.get(&sid))
                            })
                            .map(|c| c.counter_count(*kind))
                            .unwrap_or(0) as i32;
                        self.computed_is_creature(card)
                            && self
                                .computed_permanent(card.id)
                                .map(|cp| cp.power)
                                .unwrap_or_else(|| card.power())
                                <= n
                    }
                    R::PowerAtMostItsControllersBuriedCreatures => self.power_at_most_buried_creatures(card),
                    R::PowerAtMostYourCount(inner) => {
                        let n = self
                            .battlefield
                            .iter()
                            .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                            .count() as i32;
                        self.computed_is_creature(card)
                            && self
                                .computed_permanent(card.id)
                                .map(|cp| cp.power)
                                .unwrap_or_else(|| card.power())
                                <= n
                    }
                    R::ManaValueAtMostPermanentsInYourGraveyard => {
                        let n = self.players[controller]
                            .graveyard
                            .iter()
                            .filter(|c| c.definition.is_permanent())
                            .count() as u32;
                        card.definition.cost.cmc() <= n
                    }
                    // Unresolved X-relative filter (no X in scope here).
                    R::WithFewerCountersThanX(_) | R::ManaValueAtMostXFromCost | R::ManaValueExactlyXFromCost | R::PowerAtMostXFromCost | R::PowerExactlyXFromCost | R::PowerPlusToughnessExactlyXFromCost | R::ToughnessAtMostXFromCost | R::ManaValueAtMostConverged => false,
                    R::ManaValueAtLeast(n) => card.definition.cost.cmc() >= *n,
                    R::ManaValueExactly(n) => card.definition.cost.cmc() == *n,
                    R::ManaValueEqualsTriggerAmount => {
                        card.definition.cost.cmc() == self.trigger_event_amount_scratch
                    }
                    R::ManaValueEqualsCountersOnSource(kind) => source.is_some_and(|s| {
                        self.find_card_anywhere(s)
                            .is_some_and(|src| card.definition.cost.cmc() == src.counter_count(*kind))
                    }),
                    R::ManaValueLessThanCountersOnSource(kind) => source.is_some_and(|s| {
                        self.find_card_anywhere(s)
                            .is_some_and(|src| card.definition.cost.cmc() < src.counter_count(*kind))
                    }),
                    R::ManaValueAtMostCountersOnSource(kind) => source.is_some_and(|s| {
                        self.find_card_anywhere(s)
                            .is_some_and(|src| card.definition.cost.cmc() <= src.counter_count(*kind))
                    }),
                    R::ManaValueParity { odd } => (card.definition.cost.cmc() % 2 == 1) == *odd,
                    R::ManaValueEqualsSacrificedPlus(off) => {
                        card.definition.cost.cmc()
                            == self.sacrificed_mana_value.unwrap_or(0) + *off
                    }
                    R::ManaValueAtMostSacrificedPlus(off) => {
                        card.definition.cost.cmc()
                            <= self.sacrificed_mana_value.unwrap_or(0) + *off
                    }
                    R::ManaValueLessThanSacrificed => {
                        card.definition.cost.cmc() < self.sacrificed_mana_value.unwrap_or(0)
                    }
                    R::ManaValueLessThanEventAmount => {
                        card.definition.cost.cmc() < self.trigger_event_amount_scratch
                    }
                    R::HasCardType(ct) => {
                        // CR 716 / 702.183 — an Adventure/Omen card is its
                        // instant/sorcery half on the stack; report those types.
                        if let Some(half) = card.alt_spell_half() {
                            half.card_types.contains(ct)
                        } else {
                            match ct {
                                CT::Creature => {
                                    has_type(CT::Creature)
                                        || (card.definition.creature_off_battlefield && computed_absent())
                                }
                                CT::Instant | CT::Sorcery => card.definition.card_types.contains(ct),
                                _ => has_type(ct.clone()),
                            }
                        }
                    }
                    R::Multicolored => color_set().len() >= 2,
                    R::ColorCount(n) => color_set().len() == u32::from(*n),
                    R::IsTransformed => card.transformed,
                    R::HasLevelUp => !card.definition.level_bands.is_empty(),
                    R::PowerAtLeastYourLife => {
                        self.computed_is_creature(card) && self.effective_power(card) >= self.effective_life(controller)
                    }
                    R::ToughnessLessThanSourcePower => source
                        .and_then(|s| self.battlefield_find(s))
                        .is_some_and(|s| self.effective_toughness(card) < self.effective_power(s)),
                    R::SharesLandTypeWithLandYouControl => self.shares_land_type_with_yours(card, controller),
                    R::SameNameAsSpellCastThisTurn => self.name_cast_this_turn(card),
                    R::HasGreatestManaValueAmong(inner) => {
                        let mv = card.definition.cost.cmc();
                        self.evaluate_requirement_static_hinted(inner, target, controller, source, hint)
                            && !self.battlefield.iter().any(|o| {
                                self.zone_mana_value(o) > mv
                                    && self.evaluate_requirement_static_on(inner, o, controller, source)
                            })
                    }
                    R::SharesMostCommonColor => {
                        let top = self.most_common_permanent_colors();
                        color_set().iter().any(|k| top.contains(&k))
                    }
                    R::ManaValueEqualsChosenNumber => {
                        card.definition.cost.cmc() == self.chosen_number_this_resolution
                    }
                    R::ManaValueEqualsOneAmong(f) => {
                        let mv = card.definition.cost.cmc();
                        self.mana_value_matches_one_among(f, controller, source, |o| mv == o)
                    }
                    R::ManaValueOneAboveOneAmong(f) => {
                        let mv = card.definition.cost.cmc();
                        self.mana_value_matches_one_among(f, controller, source, |o| mv == o + 1)
                    }
                    R::ManaValueLessThanOneAmong(f) => {
                        let mv = card.definition.cost.cmc();
                        self.mana_value_matches_one_among(f, controller, source, |o| mv < o)
                    }
                    R::HasNonManaActivatedAbility => has_nonmana_activated(&card.definition),
                    R::SharesNameWithAnotherPermanent => self
                        .battlefield
                        .iter()
                        .any(|c| c.id != card.id && self.permanents_share_a_name(c, card)),
                    R::SharesNameWithAnotherPermanentYouControl => self.battlefield.iter().any(|c| {
                        c.id != card.id && c.controller == controller && self.permanents_share_a_name(c, card)
                    }),
                    // CR 709.5 — a Room with no door unlocked has neither name.
                    R::NameNotSharedWithYourPermanents => !self.battlefield.iter().any(|c| {
                        c.controller == controller
                            && c.definition.name == card.definition.name
                            && !(c.definition.room.is_some() && c.unlocked_doors == 0)
                    }),
                    R::NameNotSharedWithYourTokens => !self.battlefield.iter().any(|c| {
                        c.is_token && c.controller == controller && c.definition.name == card.definition.name
                    }),
                    // CR 702.114 — Devoid CDA: colorless despite colored pips.
                    R::Colorless => color_set().is_empty(),
                    R::Monocolored => color_set().is_monocolored(),
                    R::HasXInCost => card.definition.cost.has_x(),
                    R::HasNoManaCost => card.definition.no_mana_cost,
                    R::ColoredManaSymbolsAtLeast(n) => card.definition.cost.colored_symbol_count() >= *n,
                    // Enforced when a source id is threaded in (resolvers pass
                    // `ctx.source`, cast-time validators `None`); without one it's
                    // permissive and statics' `applies_to` handles "other" via
                    // `AffectedPermanents.exclude_source`.
                    R::OtherThanSource => match source {
                        Some(src_id) => *cid != src_id,
                        None => true,
                    },
                    R::ChosenPermanentOfSource => self.is_chosen_permanent_of(*cid, source),
                    R::OtherThanTriggerSubject => self.scratch.trigger_subject != Some(*cid),
                    R::ToughnessLessThanTriggerSubject => {
                        let t = self.find_card_anywhere(*cid).map(|c| self.card_toughness_anywhere(c));
                        t.zip(self.trigger_subject_toughness()).is_some_and(|(t, s)| t < s)
                    }
                    R::ToughnessLessThanSource => {
                        let src = source.and_then(|s| self.battlefield_find(s)).map(|s| self.effective_toughness(s));
                        let t = self.find_card_anywhere(*cid).map(|c| self.card_toughness_anywhere(c));
                        t.zip(src).is_some_and(|(t, s)| t < s)
                    }
                    R::ManaValueEqualsTriggerSubject => self
                        .find_card_anywhere(*cid)
                        .zip(self.trigger_subject_mana_value())
                        .is_some_and(|(c, s)| c.definition.cost.cmc() == s),
                    R::SameNameAsTriggerSubject => {
                        self.find_card_anywhere(*cid).is_some_and(|c| self.trigger_subject_shares_name(c))
                    }
                    R::SharesCardTypeWithTriggerSubject => self.trigger_subject_shares_type(*cid),
                    R::ControlledByOtherThanTriggerSubjects => self.trigger_subject_controller_is(*cid, |a, b| a != b),
                    R::ControlledByOpponentOfTriggerSubjects => self.trigger_subject_controller_is(*cid, |a, b| !self.same_team(a, b)),
                    // CR 601.2c — "**another** target": the battlefield walker
                    // reads the same stamp the cast/activation validator
                    // leaves, so the UI's candidate list and the picker agree
                    // with the gate that will judge them. Vacuously true when
                    // nothing is stamped, which is every non-targeting walk.
                    R::OtherThanTargetSlot(slot) => self
                        .target_slots_scratch
                        .get(*slot as usize)
                        .and_then(|t| t.as_ref())
                        .is_none_or(|o| *o != Target::Permanent(*cid)),
                    R::NotSourcesChosenPermanent => source
                        .and_then(|s| self.source_choices(s))
                        .and_then(|s| s.chosen_permanent)
                        .is_none_or(|chosen| *cid != chosen),
                    R::IsSource => source == Some(*cid),
                    R::TurnedFaceUpThisTurn => self.turn.turned_face_up_this_turn.contains(cid),
                    R::FoughtThisTurn => self.turn.fought_this_turn.contains(cid),
                    R::HasSuspend => self.find_card_anywhere(*cid).is_some_and(crate::card::CardInstance::has_suspend),
                    R::HasAdventure => {
                        self.find_card_anywhere(*cid).is_some_and(|c| c.definition.adventure.is_some())
                    }
                    R::PairedWithSource => self.paired_with(source, *cid),
                    R::IsRingBearer => self.is_a_ring_bearer(*cid),
                    R::PutOntoBattlefieldBySource => {
                        source.is_some()
                            && self
                                .battlefield_find(*cid)
                                .or_else(|| self.died_card_snapshots.get(cid))
                                .is_some_and(|c| c.put_onto_battlefield_by == source)
                    }
                    R::NotSacrificedThisResolution => {
                        !self.scratch.cards_sacrificed_this_resolution.contains(cid)
                    }
                    R::SharesCardTypeWithFirstSacrificed => {
                        let types = self.computed_permanent(*cid).map(|cp| cp.card_types().clone());
                        self.shares_card_type_with_first_sacrificed(
                            types.as_deref().unwrap_or(&card.definition.card_types),
                        )
                    }
                    R::ManaValueAtMostCastManaSpent => source
                        .and_then(|s| self.battlefield_find(s))
                        .is_some_and(|s| card.definition.cost.cmc() <= s.cast_mana_spent),
                    R::ManaValueAtMostLifeGainedThisTurn => self
                        .players
                        .get(controller)
                        .is_some_and(|p| card.definition.cost.cmc() <= p.life_gained_this_turn),
                    R::ManaValueAtMostLifeLostThisTurn => self
                        .players
                        .get(controller)
                        .is_some_and(|p| card.definition.cost.cmc() <= p.life_lost_this_turn),
                    R::ManaValueAtMostSourcePower => source
                        .and_then(|s| self.source_power_lki(s))
                        .is_some_and(|pw| card.definition.cost.cmc() as i32 <= pw),
                    R::ManaValueAtMostSourceBasePower => source
                        .and_then(|s| self.last_known_base_power(s))
                        .is_some_and(|pw| card.definition.cost.cmc() as i32 <= pw),
                    R::ManaValueLessThanSourcePower => source
                        .and_then(|s| self.source_power_lki(s))
                        .is_some_and(|pw| (card.definition.cost.cmc() as i32) < pw),
                    R::InGraveyard => self
                        .players
                        .iter()
                        .any(|p| p.graveyard.iter().any(|c| c.id == *cid)),
                    R::InYourGraveyard => self
                        .players
                        .get(controller)
                        .is_some_and(|p| p.graveyard.iter().any(|c| c.id == *cid)),
                    R::InOpponentGraveyard => self
                        .players
                        .iter()
                        .enumerate()
                        .any(|(i, p)| !self.same_team(i, controller) && p.graveyard.iter().any(|c| c.id == *cid)),
                    R::InExile => self.exiled_card_or_pile(*cid) || self.casting_hop == Some((*cid, crate::game::HopFrom::Exile)),
                    R::InCommandZone => self.players.iter().any(|p| p.command.iter().any(|c| c.id == *cid)) || self.casting_hop == Some((*cid, crate::game::HopFrom::CommandZone)),
                    R::OnTopOfLibrary => self.is_library_top(*cid),
                    R::OnBattlefield => self.battlefield_find(*cid).is_some(),
                    // Either link, as `SameNameAsExiledWithSource` below: an
                    // until-leaves exile stamps `exiled_by`, not `exiled_with`
                    // (Bronzebeak Foragers' "card exiled with this").
                    R::ExiledWithSource => source.is_some_and(|s| {
                        self.exile.iter().any(|c| {
                            c.id == *cid
                                && (c.exiled_with == Some(s)
                                    || c.cold_any(|k| k.exiled_by.as_ref().is_some_and(|l| l.source == s)))
                        })
                    }),
                    // CR-spec: "the greatest mana value among [filter] they
                    // control" — the candidate must (a) match `inner` and
                    // (b) have an MV ≥ every other matching permanent under
                    // the same controller. Used by SOS End of the Hunt;
                    // ties pass permissively so the auto-target picks among
                    // all max-MV matches.
                    R::HasGreatestManaValueAmongControlled(inner) => {
                        // Candidate must be a battlefield permanent that
                        // matches the inner filter.
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else {
                            return false;
                        };
                        if !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint) {
                            return false;
                        }
                        let cand_mv = self.zone_mana_value(cand);
                        let cand_ctrl = cand.controller;
                        // Walk the same controller's permanents matching
                        // inner; reject if any has a strictly greater MV.
                        !self.battlefield.iter().any(|other| {
                            other.controller == cand_ctrl
                                && other.id != *cid
                                && self.evaluate_requirement_static_on(
                                    inner,
                                    other,
                                    controller,
                                    source,
                                )
                                && self.zone_mana_value(other) > cand_mv
                        })
                    }
                    // Power sibling of the MV variant above — "the greatest
                    // power among [filter] they control" (Professor Onyx −3).
                    // Ties pass permissively; battlefield-only.
                    R::HasGreatestPowerAmongControlled(inner) => {
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else {
                            return false;
                        };
                        if !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint) {
                            return false;
                        }
                        // CR 613 — "greatest power" is the computed power on
                        // both sides; the raw instance read here made an
                        // anthem invisible to the comparison.
                        let cand_pow = self.effective_power(cand);
                        let cand_ctrl = cand.controller;
                        !self.battlefield.iter().any(|other| {
                            other.controller == cand_ctrl
                                && other.id != *cid
                                && self.evaluate_requirement_static_on(
                                    inner,
                                    other,
                                    controller,
                                    source,
                                )
                                && self.effective_power(other) > cand_pow
                        })
                    }
                    R::HasLeastPowerAmongControlled(inner) => {
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else {
                            return false;
                        };
                        if !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint) {
                            return false;
                        }
                        let cand_pow = self.effective_power(cand);
                        let cand_ctrl = cand.controller;
                        !self.battlefield.iter().any(|other| {
                            other.controller == cand_ctrl
                                && other.id != *cid
                                && self.evaluate_requirement_static_on(inner, other, controller, source)
                                && self.effective_power(other) < cand_pow
                        })
                    }
                    R::HasGreatestPowerAmongAllCreatures | R::HasGreaterPowerThanEachOtherCreature => {
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else { return false };
                        if !self.computed_is_creature(cand) {
                            return false;
                        }
                        // CR 613, as in the `AmongControlled` sibling above.
                        let cand_pow = self.effective_power(cand);
                        let strict = matches!(req, R::HasGreaterPowerThanEachOtherCreature);
                        !self.battlefield.iter().any(|other| {
                            other.id != *cid
                                && self.computed_is_creature(other)
                                && (self.effective_power(other) > cand_pow
                                    || strict && self.effective_power(other) == cand_pow)
                        })
                    }
                    R::HasGreatestPowerAmong(inner) => {
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else { return false };
                        if !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint) {
                            return false;
                        }
                        let cand_pow = self.effective_power(cand);
                        !self.battlefield.iter().any(|other| {
                            other.id != *cid
                                && self.evaluate_requirement_static_on(inner, other, controller, source)
                                && self.effective_power(other) > cand_pow
                        })
                    }
                    R::HasLeastPowerAmong(inner) | R::HasLeastToughnessAmong(inner) => {
                        let Some(cand) = self.bf_hint_or_find(*cid, hint) else { return false };
                        if !self.evaluate_requirement_static_hinted(inner, target, controller, source, hint) {
                            return false;
                        }
                        let tough = matches!(req, R::HasLeastToughnessAmong(_));
                        let stat = |g: &Self, c| if tough { g.effective_toughness(c) } else { g.effective_power(c) };
                        let mine = stat(self, cand);
                        !self.battlefield.iter().any(|other| {
                            other.id != *cid
                                && self.evaluate_requirement_static_on(inner, other, controller, source)
                                && stat(self, other) < mine
                        })
                    }
                    R::HasName(name) => {
                        card.definition.has_name(name)
                            || self.has_all_creature_names(card.id, name)
                    }
                    R::NameContains(part) => card.definition.name.contains(part.as_str()),
                    R::NameStartsWith(part) => card.definition.name.starts_with(part.as_str()),
                    R::NameWordsAtLeast(n) => card.definition.name.split_whitespace().count() >= *n as usize,
                    R::NameAlliterative => super::names::alliterative(card.definition.name),
                    R::HasNonKeywordAbility => !card.definition.has_only_keyword_abilities(),
                    R::NameHasPickedLetter => super::names::letters(card.definition.name, self.last_die_roll) > 0,
                    R::NameStartsWithPickedLetter => super::names::starts_with(card.definition.name, self.last_die_roll),
                    R::NameWordsAreChosenNumber => {
                        let picked = source.and_then(|s| self.battlefield_find(s)).and_then(|s| s.chosen_number);
                        picked == Some(super::names::words(card.definition.name) as u32)
                    }
                    R::NameLettersAtLeast(n) => card.definition.name.chars().filter(|c| c.is_alphabetic()).count() >= *n as usize,
                    R::CreatesToken(name) => crate::color_identity::creates_token(&card.definition, name.as_deref()),
                    R::IsPlaytest => crate::catalog::sets::all_factories::is_playtest(card.definition.name),
                    R::OriginallyPrintedIn(set) => set.contains(card.definition.name),
                    R::ManaValueAtMostControllerHand => {
                        card.definition.cost.cmc() as usize <= self.players[controller].hand.len()
                    }
                    R::ManaValueAtMostControlledCount(inner) => {
                        let count = self
                            .battlefield
                            .iter()
                            .filter(|c| {
                                self.evaluate_requirement_static_on(
                                    inner,
                                    c,
                                    controller,
                                    source,
                                )
                            })
                            .count() as u32;
                        card.definition.cost.cmc() <= count
                    }
                    R::ControllerGraveyardAtLeast(n) => {
                        self.players[card.controller].graveyard_card_count() as u32 >= *n
                    }
                    R::ManaValueAtMostControllerGraveyard => {
                        let count = self.players[card.controller].graveyard_card_count() as u32;
                        card.definition.cost.cmc() <= count
                    }
                    R::HasBackFace => card.definition.back_face.is_some() || card.front_face.is_some(),
                    R::HasPrepareSpell => card.definition.prepare_spell.is_some(),
                    R::NameDiffersFromLastMoved => !self.scratch.last_moved_cards.iter().any(|id| {
                        self.find_card_anywhere(*id)
                            .is_some_and(|c| c.definition.name == card.definition.name)
                    }),
                    R::NamedBySource => source
                        .and_then(|sid| self.static_source(sid))
                        .and_then(|s| s.named_card.as_deref())
                        // A resolving spell that named a card is off-zone, so
                        // fall back to the per-resolution scratchpad (Predict).
                        .or(self.scratch.named_card_this_resolution.as_deref())
                        .is_some_and(|n| card.definition.has_name(n)),
                    R::NameBeginsWithChosenLetterOfSource => source
                        .and_then(|sid| self.static_source(sid))
                        .and_then(|s| s.chosen_number)
                        .is_some_and(|n| crate::game::effects::choose_letter::initial(card.definition.name) == Some(n)),
                    R::HasChosenPlaneswalkerTypeOfSource => source
                        .and_then(|sid| self.static_source(sid))
                        .and_then(|s| if s.cold_pristine() { None } else { s.chosen_planeswalker_type })
                        .is_some_and(|t| card.definition.subtypes.planeswalker_subtypes.contains(&t)),
                    R::NameChosenForSource => source.and_then(|sid| self.static_source(sid)).is_some_and(|s| {
                        s.named_card.as_deref().is_some_and(|n| card.definition.has_name(n))
                            || s.cold_any(|k| k.chosen_names.iter().any(|n| card.definition.has_name(n)))
                    }),
                    R::NamedByEitherAgendaOfSource => source
                        .and_then(|sid| self.static_source(sid))
                        .is_some_and(|s| {
                            [s.named_card.as_deref(), s.named_card_2.as_deref()]
                                .iter()
                                .flatten()
                                .any(|n| card.definition.has_name(n))
                        }),
                    R::NameNotedForSource => source
                        .and_then(|sid| self.find_card_anywhere(sid))
                        .is_some_and(|s| {
                            self.players[card.controller]
                                .draft_notes
                                .has_name(s.definition.name, card.definition.name)
                        }),
                    R::PowerAtMostDraftNoteMax => source
                        .and_then(|sid| self.find_card_anywhere(sid))
                        .is_some_and(|s| {
                            let cap = self.players[controller]
                                .draft_notes
                                .max_number(s.definition.name);
                            self.computed_permanent(card.id)
                                .map(|c| c.power)
                                .unwrap_or_else(|| self.pt_here(card, true))
                                <= cap as i32
                        }),
                    // The source is looked up by name, so a resolving spell
                    // (already off the stack) falls back to its stamped name.
                    R::HasDraftNotedColorOfSource => {
                        let name = source
                            .and_then(|sid| self.find_card_anywhere(sid))
                            .map(|s| s.definition.name)
                            .or(self.source_name_scratch);
                        name.is_some_and(|name| {
                            let noted = self
                                .players[controller]
                                .draft_notes
                                .colors
                                .get(name)
                                .cloned()
                                .unwrap_or_default();
                            color_set().iter().any(|c| noted.contains(&c))
                        })
                    }
                    R::HasDraftNotedCreatureTypeOfSource => {
                        let name = source
                            .and_then(|sid| self.find_card_anywhere(sid))
                            .map(|s| s.definition.name)
                            .or(self.source_name_scratch);
                        name.is_some_and(|name| {
                            let noted =
                                self.players[controller].draft_notes.noted_creature_types(name);
                            // Printed types — the anthem this gates is gathered
                            // inside the layer walk, so a computed lookup here
                            // would recurse.
                            card.definition
                                .subtypes
                                .creature_types
                                .iter()
                                .any(|t| noted.contains(t))
                        })
                    }
                    R::IsSourceChosenCardType => source
                        .and_then(|sid| self.source_choices(sid))
                        .and_then(|s| s.chosen_card_type.clone())
                        .is_some_and(|t| card.definition.card_types.contains(&t)),
                    R::SameNameAsTarget | R::SharesCardTypeWithTarget => false,
                    // Shares a creature type with the source: the live
                    // permanent (Haunted One's granted trigger), else its
                    // last-known information (Heirloom Blade's dying host).
                    // A live side answers with its layer-4 types (Titan of
                    // Littjara's chosen type, Rukarumel's grant); no static
                    // reads this leaf, so the layer view cannot recurse here.
                    R::SharesCreatureTypeWithSource => source
                        .and_then(|sid| self.battlefield_find(sid).or_else(|| self.lki_snapshot(sid)))
                        .is_some_and(|s| Self::types_share(&self.creature_types_now(s), &self.creature_types_now(card))),
                    R::SharesColorWithSource => {
                        let theirs = source.map(|sid| self.source_colors_lki(sid)).unwrap_or_default();
                        color_set().iter().any(|c| theirs.contains(&c))
                    }
                    R::IsSourceChosenCreatureType => source
                        .and_then(|sid| self.source_choices(sid))
                        .and_then(|s| s.chosen_creature_type)
                        .or(self.chosen_creature_type_scratch)
                        .or_else(|| self.departed_source_chosen_type(source))
                        .is_some_and(|ct| has_ctype(&ct) || self.permanent_is_changeling(card)),
                    // Extraplanar Lens — "a land with the same name as the
                    // exiled card".
                    // Either link is "exiled with": `exiled_with` (imprint,
                    // `ExileWithSource`) or the until-leaves `exiled_by`
                    // (Circle of Confinement's Vampire name check).
                    R::SharesNameWithSource => source
                        .and_then(|sid| self.battlefield_find(sid).or_else(|| self.lki_snapshot(sid)))
                        .is_some_and(|s| self.permanents_share_a_name(s, card)),
                    R::SameNameAsExiledWithSource => source.is_some_and(|sid| {
                        self.exile
                            .iter()
                            .any(|c| {
                                (c.exiled_with == Some(sid)
                                    || c.cold_any(|k| {
                                        k.exiled_by.as_ref().is_some_and(|l| l.source == sid)
                                    }))
                                    && c.definition.name == card.definition.name
                            })
                    }),
                    // Story Circle — "a source of the chosen colour".
                    R::HasChosenColorOfSource => source
                        .and_then(|sid| self.source_choices(sid))
                        .and_then(|src| src.chosen_color)
                        .is_some_and(|color| color_set().contains(color)),
                    // Roots of Life — "a land of the chosen type".
                    R::HasChosenLandTypeOfSource => source
                        .and_then(|sid| self.source_choices(sid))
                        .and_then(|src| src.chosen_land_type)
                        .is_some_and(|lt| has_ltype(&lt)),
                    // Mourner's Shield — "shares a color with the exiled card".
                    R::SharesColorWithExiledBySource => source.is_some_and(|sid| {
                        self.exile
                            .iter()
                            .find(|c| c.exiled_with == Some(sid))
                            .is_some_and(|imp| {
                                let colors = self.colors_here(imp);
                                color_set().iter().any(|c| colors.contains(&c))
                            })
                    }),
                    // "The permanent this source is attached to" — the
                    // source-precise half of `AttachedToSource` (Necrotic
                    // Plague's granted upkeep sacrifice). A source-blind
                    // caller still answers `true`.
                    R::AttachedToThisSource => source.is_some_and(|sid| card.attached_to == Some(sid)),
                    R::IsHostOfSource => {
                        match source.and_then(|sid| self.battlefield_find(sid)) {
                            Some(src) => src.attached_to == Some(card.id),
                            None => true,
                        }
                    }
                    // Konda's Banner — "creatures that share a color / a
                    // creature type with equipped creature". Inside the layer
                    // gather (an anthem) the helpers read printed — the computed
                    // view would recurse; outside it (a pick filter), current.
                    R::SharesColorWithAttachedHost | R::SharesCreatureTypeWithAttachedHost => {
                        let by_color = matches!(req, R::SharesColorWithAttachedHost);
                        source
                            // CR 603.10 — an Aura sacrificed as its own
                            // ability's cost is already gone when the body
                            // resolves, so fall back to its leave snapshot
                            // for the host link (the ONS Crown cycle).
                            .and_then(|sid| {
                                self.battlefield_find(sid)
                                    .or_else(|| self.died_card_snapshots.get(&sid))
                                    .or_else(|| self.leaves_bf_lki.get(&sid))
                            })
                            .and_then(|src| src.attached_to.or(self.scratch.host_then))
                            .and_then(|host| {
                                self.battlefield_find(host)
                                    .or_else(|| self.leaves_bf_lki.get(&host))
                                    .or_else(|| self.died_card_snapshots.get(&host))
                            })
                            .is_some_and(|host| {
                                if by_color {
                                    let recolored = self.card_color_change_unscoped();
                                    let hc = self.colors_now(host, recolored);
                                    self.colors_now(card, recolored).iter().any(|c| hc.contains(c))
                                } else {
                                    // CR 205.3 — both sides' current types.
                                    Self::types_share(&self.creature_types_now(host), &self.creature_types_now(card))
                                }
                            })
                    }
                    // Zone-agnostic atoms (spell/enchantment subtype, token flags, …)
                    // are evaluated against the located card, keeping the two
                    // walkers from drifting (TODO P3). The `_inner` form: the public
                    // entry would route a battlefield permanent back here.
                    _ => self.evaluate_requirement_on_card_walk(req, card, controller),
                }
            }
        }
    }

    /// CR 201.4a — evaluate a `SelectionRequirement` against a bare
    /// `CardDefinition` (a *name*, not an object in any zone), for the
    /// namespace restriction on "choose a [kind] card name". Takes
    /// `impl Into<Arc<_>>` so a caller holding a definition hands over a
    /// refcount instead of a deep copy.
    pub fn definition_matches_requirement(
        &self,
        def: impl Into<std::sync::Arc<crate::card::CardDefinition>>,
        req: &SelectionRequirement,
        controller: usize,
    ) -> bool {
        let scratch = CardInstance::new(CardId(u32::MAX), def, controller);
        // A bare definition is in no zone by construction, so the public
        // entry's battlefield gate would only pay a miss.
        self.evaluate_requirement_on_card_walk(req, &scratch, controller)
    }

    /// CR 603.10a — an Equipment rode `card`, which has left the battlefield,
    /// as it left (Stone Haven Outfitter).
    fn left_equipped(&self, card: &CardInstance) -> bool {
        self.auras_at_death.get(&card.id).is_some_and(|riders| {
            riders.iter().any(|(a, _)| self.find_card_anywhere(*a).is_some_and(|o| o.definition.is_equipment()))
        })
    }

    /// The Aura half (Dreampod Druid).
    fn left_enchanted(&self, card: &CardInstance) -> bool {
        self.auras_at_death.get(&card.id).is_some_and(|riders| {
            riders.iter().any(|(a, _)| self.find_card_anywhere(*a).is_some_and(|o| self.computed_has_card_type(o, crate::card::CardType::Enchantment)))
        })
    }

    /// CR 700.9 + 603.10a — was `card`, which has left the battlefield,
    /// modified by what rode it as it left (`auras_at_death`): an Equipment,
    /// or an Aura its controller controlled. Counters are the caller's half.
    fn left_modified_by_attachments(&self, card: &CardInstance) -> bool {
        self.auras_at_death.get(&card.id).is_some_and(|riders| {
            riders.iter().any(|(a, ctrl)| {
                *ctrl == card.controller
                    || self.battlefield.find_by_id(*a).is_some_and(|o| self.computed_has_card_type(o, crate::card::CardType::Artifact))
            })
        })
    }

    /// Evaluate a `SelectionRequirement` against a `CardInstance` in any zone.
    ///
    /// **CR 613 / CR 302 — a live battlefield permanent is answered by the
    /// battlefield walker**, which reads the computed view and combat / tap /
    /// attachment state. Dozens of effect arms ("destroy each ~", "each player
    /// sacrifices all but N ~") filter the battlefield through this entry;
    /// reading printed values, "destroy each tapped creature" found nothing and
    /// an animated land survived "destroy all creatures".
    ///
    /// The off-battlefield half is [`Self::evaluate_requirement_on_card_inner`]:
    /// library / graveyard / hand searches, where battlefield-only predicates
    /// legitimately answer `false`.
    pub fn evaluate_requirement_on_card(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
    ) -> bool {
        // Ask about the *live* permanent, not the caller's copy (some
        // callers hold a `mem::take`n or snapshot instance).
        //
        // Through `requirement_on_permanent`, not the walker: the
        // printed-line evaluator answers the common shapes when no
        // layer-4 type source is in scope, so the walker frame is paid
        // only for the rest. Gates memo per call — one requirement of
        // one permanent here.
        if let Some(bf) = self.battlefield_find(card.id) {
            let gates = PrintedGates::default();
            return self.requirement_on_permanent(req, bf, controller, None, &gates);
        }
        self.evaluate_requirement_on_card_inner(req, card, controller)
    }

    /// The zone-agnostic walker behind [`Self::evaluate_requirement_on_card`].
    /// Battlefield-only predicates (Tapped, IsAttacking, …) return false here;
    /// the public entry is what routes a battlefield permanent past them.
    fn evaluate_requirement_on_card_inner(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
    ) -> bool {
        // CR 709.3b / 709.4 / 716.3b / 202.3e — read the card as it is in its
        // zone, once, before the walk.
        if Self::may_have_zone_face(card)
            && let Some(v) = self.face_view_of(card)
        {
            return self.evaluate_requirement_on_card_walk(req, &v, controller);
        }
        self.evaluate_requirement_on_card_walk(req, card, controller)
    }

    /// The walk behind [`Self::evaluate_requirement_on_card_inner`], on a card
    /// already read with its zone's face.
    fn evaluate_requirement_on_card_walk(
        &self,
        req: &SelectionRequirement,
        card: &CardInstance,
        controller: usize,
    ) -> bool {
        use SelectionRequirement as R;
        match req {
            R::Any => true,
            // No slots in scope: the candidate's own mana value is the floor.
            R::SlotsTotalManaValueAtMost(cap) => card.definition.cost.cmc() <= *cap,
            R::SlotsTotalPowerAtMost(cap) => self.pt_here(card, true).max(0) as u32 <= *cap,
            R::SlotsTotalManaValueAtMostX => false,
            // No slots in scope: the card alone takes a type it has.
            R::TargetsTakeDistinctTypeSlots(types) => types.iter().any(|t| card.definition.card_types.contains(t)),
            R::ManaValueEqualsTriggerAmount => {
                card.definition.cost.cmc() == self.trigger_event_amount_scratch
            }
            // Source-less path: the counter count needs the ability's source,
            // which only `evaluate_requirement_static` carries.
            R::ManaValueEqualsCountersOnSource(_)
            | R::ManaValueLessThanCountersOnSource(_)
            | R::ManaValueAtMostCountersOnSource(_)
            | R::PowerAtMostSourceCounters(_) => false,
            R::Player
            | R::OpponentPlayer
            | R::YouPlayer
            | R::SourceOwnerPlayer
            | R::SourceEnchantedPlayer
            | R::TriggerPlayer
            | R::OpponentTallyDiffers { .. }
            | R::PlayerAttackedThisTurn
            | R::PlayerLostLifeThisTurn
            | R::PlayerWithPoison(_)
            | R::PlayerAttackedYouLastTurn => false,
            // Combinators recurse into the inner walk: the public entry has
            // already decided this card is not a battlefield permanent, and
            // re-asking per leaf would pay that lookup once a leaf.
            R::And(a, b) => {
                self.evaluate_requirement_on_card_walk(a, card, controller)
                    && self.evaluate_requirement_on_card_walk(b, card, controller)
            }
            R::Or(a, b) => {
                self.evaluate_requirement_on_card_walk(a, card, controller)
                    || self.evaluate_requirement_on_card_walk(b, card, controller)
            }
            R::Not(inner) => !self.evaluate_requirement_on_card_walk(inner, card, controller),
            R::CastAs(spell) => self.castable_as(spell, card, controller),
            R::ControlledByYou => card.controller == controller,
            R::ControlledByOpponent => !self.same_team(card.controller, controller),
            R::YouControlledAsItDealtDamage => self.controlled_as_it_dealt_damage(card.id, controller, None),
            R::ProtectedByOpponent => {
                card.protected_by.is_some_and(|p| p != controller && !self.same_team(p, controller))
            }
            R::ControlledByActivePlayer => self.is_the_active_player(card.controller),
            R::ControlledBySeat(q) => card.controller == *q as usize,
            R::IsObject(id) => card.id == *id,
            R::ControlledByOpponentToYourLeft => self.opponent_to_left_of(controller) == Some(card.controller),
            R::HasAwaken => card.definition.alternative_cost.as_ref().is_some_and(|a| a.awaken),
            R::PutIntoGraveyardFromBattlefieldThisTurn => {
                self.deaths.graveyard_from_battlefield_this_turn.contains(&card.id)
            }
            R::PutIntoGraveyardThisTurn => {
                self.players.iter().any(|p| p.graveyard_ids_this_turn.contains(&card.id))
            }
            R::PutIntoGraveyardThisCombat => self.put_into_graveyard_this_combat(card.id),
            R::PutIntoGraveyardFromLibraryThisTurn => {
                self.players.iter().any(|p| p.binned_from_library_this_turn.contains(&card.id))
            }
            R::MilledThisTurn => self.players.iter().any(|p| p.milled_ids_this_turn.contains(&card.id)),
            R::ProtectedByTriggerPlayer => {
                card.protected_by.is_some() && card.protected_by == self.trigger_event_player_scratch
            }
            R::ControlledByTriggerPlayer => {
                self.trigger_event_player_scratch == Some(card.controller)
            }
            R::OwnedByYou => card.owner == controller,
            // Source-less path: the defending player needs the ability's
            // source, which only `evaluate_requirement_static` carries.
            R::OwnedByDefendingPlayer | R::ControlledByDefendingPlayer | R::ControlledByTriggerSubjectsDefender => false,
            R::Creature => {
                // CR 604.3 — Grist is a creature everywhere but the battlefield.
                self.computed_is_creature(card)
                    || (card.definition.creature_off_battlefield
                        && self.battlefield_find(card.id).is_none())
            }
            R::Artifact => self.computed_has_card_type(card, crate::card::CardType::Artifact),
            R::Enchantment => self.computed_has_card_type(card, crate::card::CardType::Enchantment),
            R::Planeswalker => self.computed_has_card_type(card, crate::card::CardType::Planeswalker),
            R::Permanent | R::PermanentCard => card.definition.is_permanent(),
            R::ControllerDescend(n) => {
                self.players[controller]
                    .graveyard
                    .iter()
                    .filter(|c| c.definition.is_permanent())
                    .count()
                    >= *n as usize
            }
            // A spell's own caster's, whoever asks (Dragonlord Kolaghan).
            R::SharesNameWithControllerGraveyardCard => self.players
                [self.stack_spell_caster(card.id).unwrap_or(controller)]
                .graveyard
                .iter()
                .any(|c| c.id != card.id && c.definition.name == card.definition.name),
            R::ControllerDrewAtLeastThisTurn(n) => {
                self.players[controller].cards_drawn_this_turn >= *n
            }
            R::ControllerSacrificedArtifactThisTurn => {
                self.players[card.controller].artifacts_sacrificed_this_turn > 0
            }
            R::ControllersTurn => self.on_active_team(card.controller),
            R::ControllerCorrupted => self.effective_poison(card.controller) >= 3,
            R::Land => self.is_land_now(card),
            R::Nonland => !self.is_land_now(card),
            R::Noncreature => !self.computed_is_creature(card),
            // CR 105.2/202.2 — color is the union of the mana cost's colors
            // (incl. hybrid {R/W}, Phyrexian {R/P}, mono-hybrid {2/W}) and the
            // color indicator (tokens, DFC backs), and empty under Devoid.
            // `printed_colors` folds all three in — matching the battlefield
            // path (`colors_from_card`) for cards in hidden zones too.
            R::HasColor(c) => self.off_battlefield_colors(card).contains(c),
            R::HasKeyword(kw) => card.has_keyword(kw),
            R::HasToxic => card.has_toxic(),
            R::HasBlitz => card.definition.alternative_cost.as_ref().is_some_and(|a| a.blitz),
            R::HasCumulativeUpkeep => card.has_cumulative_upkeep(),
            R::HasModular => card.has_modular(),
            R::HasHexproof => card.definition.keywords.iter().any(crate::card::Keyword::is_hexproof),
            R::HasProtection => card.has_protection(),
            R::HasPartner => card.has_partner(),
            R::IsSuspended => card.is_suspended() && self.exile.iter().any(|c| c.id == card.id),
            R::HasMutate => card.definition.mutate.is_some(),
            R::AuraWithEnchantCreature => card.definition.is_aura_with_enchant_creature(),
            R::HasMorphAbility => card.definition.has_morph_ability(),
            R::HasFreerunning => card.definition.alternative_cost.as_ref().is_some_and(|a| a.freerunning),
            R::HasNoAbilities => card.definition.has_no_abilities(),
            R::HasCyclingAbility => card.definition.has_cycling_ability(),
            R::HasAffinity => card.definition.has_affinity(),
            R::IsHarnessed => card.harnessed,
            R::IsCombined => card.is_combined(),
            R::HasKickerAbility => card.definition.has_kicker_ability(),
            R::HasActivatedAbility => card.definition.has_activated_ability(),
            R::HasTapAbility => card.definition.activated_abilities.iter().any(|a| a.tap_cost),
            R::HasEmbalmOrEternalize => card.definition.has_embalm_or_eternalize(),
            R::HasDisturb => card.definition.has_disturb(),
            R::FaceDownCreatureCard => card.face_down && card.face_up_def.as_ref().is_some_and(|d| d.is_creature()),
            R::HasUnearth => card.definition.has_unearth(),
            R::WasUnearthed => self.was_unearthed(card),
            R::HasMarkedDamage => card.damage > 0,
            R::HasHybridManaInCost => card.definition.cost.has_hybrid(),
            R::HasExhaustAbility => card.definition.activated_abilities.iter().any(|a| a.exhaust),
            R::DrawnThisTurn => self.arrived_in_hand_this_turn(card.id, true),
            R::PutIntoHandThisTurn => self.arrived_in_hand_this_turn(card.id, false),
            R::NamedLikeLastTurnsDamagerOfYou => {
                self.players[controller].last_turns_damager_names.contains(&card.definition.name)
            }
            R::ExiledFromYourGraveyardThisTurn => {
                self.turn.exiled_from_graveyard_this_turn.contains(&(controller as u8, card.id))
            }
            R::HasFlashback => card.definition.has_flashback_ability(),
            R::HasMadness => {
                card.definition.madness_cost().is_some() || self.granted_madness(card.owner, card).is_some()
            }
            R::HasWarp => card.definition.alternative_cost.as_ref().is_some_and(|a| a.warp),
            R::WasCastFromHand => !card.is_token && card.cast_from_hand,
            R::WasCastFromLibrary => !card.is_token && card.cast_from_library,
            R::EnteredFromLibrary => card.entered_from_library,
            R::WasCastFromGraveyard => !card.is_token && card.cast_from_graveyard,
            R::WasCastFromExile => !card.is_token && card.cast_from_exile,
            R::EnteredByCast => card.entered_by_cast,
            R::IsPreparedSpell => self.is_prepared_spell(card),
            // No source context in the on-card evaluator; the exile-linked
            // share check only resolves through `evaluate_requirement_static`.
            R::SharesCardTypeWithExiledBySource => false,
            R::PowerAtMost(n) => self.computed_is_creature(card) && self.pt_here(card, true) <= *n,
            R::PowerAtMostSourcePower => false,
            R::PowerAtLeast(n) => self.computed_is_creature(card) && self.pt_here(card, true) >= *n,
            R::PowerParity { odd } => self.computed_is_creature(card) && (self.pt_here(card, true).rem_euclid(2) == 1) == *odd,
            R::ControlledByMonarch => self.monarch == Some(card.controller),
            R::ControlledByPlayerDamagedByAtLeast { filter, n } => {
                let p = card.controller;
                self.players[p]
                    .creatures_that_combat_damaged_me_this_turn
                    .iter()
                    .filter(|id| {
                        self.this_turns_card(**id)
                            .is_some_and(|c| self.evaluate_requirement_on_card(filter, c, controller))
                    })
                    .count() as u32
                    >= *n
            }
            R::DiscardedThisTurn => self.players[card.owner].discarded_this_turn.contains(&card.id),
            // No source/battlefield context in the on-card evaluator (used
            // for hidden-zone cards); the source-relative Mentor check only
            // makes sense for battlefield targets, so it's vacuously false.
            R::PowerLessThanSource | R::ToughnessLessThanSource => false,
            R::GreaterPowerOrToughnessThanSource => false,
            R::PowerGreaterThanSource => false,
            R::ToughnessAtMost(n) => self.computed_is_creature(card) && self.pt_here(card, false) <= *n,
            R::ToughnessAtLeast(n) => self.computed_is_creature(card) && self.pt_here(card, false) >= *n,
            R::ToughnessGreaterThanPower => {
                self.computed_is_creature(card) && self.pt_here(card, false) > self.pt_here(card, true)
            }
            R::PowerToughnessUnequal => {
                self.computed_is_creature(card) && self.pt_here(card, false) != self.pt_here(card, true)
            }
            R::PowerGreaterThanBasePower => {
                self.computed_is_creature(card) && self.pt_here(card, true) > self.base_pt_of(card).0
            }
            R::PowerDifferentFromBasePower => {
                self.computed_is_creature(card) && self.pt_here(card, true) != self.base_pt_of(card).0
            }
            R::PowerPlusToughnessAtMost(n) => {
                self.computed_is_creature(card)
                    && self.pt_here(card, true).saturating_add(self.pt_here(card, false)) <= *n
            }
            R::HasSupertype(st) => card.definition.supertypes.contains(st),
            R::HasCreatureType(ct) => self.card_off_battlefield_has_creature_type(card, *ct),
            R::IsOutlaw => card_is_outlaw(card),
            R::HasLandType(lt) => {
                card.definition.subtypes.land_types.contains(lt) || self.card_off_battlefield_gains_land_type(card, *lt)
            }
            R::ControllerControlsLandType(lt) => {
                self.seat_controls_land_type(card.controller, *lt)
            }
            R::HasArtifactSubtype(a) => card.definition.subtypes.artifact_subtypes.contains(a),
            R::HasEnchantmentSubtype(e) => card.is_enchantment_kind(e),
            R::HasPlaneswalkerType(pw) => card.definition.subtypes.planeswalker_subtypes.contains(pw),
            R::HasSpellSubtype(s) => card.definition.subtypes.spell_subtypes.contains(s),
            R::IsToken => card.is_token,
            R::RoomDoorUnlocked(bit) => card.unlocked_doors & bit != 0,
            R::NotToken => !card.is_token,
            R::HasManaAbility => card
                .definition
                .activated_abilities
                .iter()
                .any(|a| crate::game::actions::is_mana_ability(&a.effect)),

            R::Warped => card.warped,
            R::Bargained => card.bargained,
            R::ExiledByWarp => self.warped_into_exile(card.id),
            // CR 603.4 — entered this turn (hidden-zone cards are never
            // stamped, so this is false off the battlefield).
            R::EnteredThisTurn => card.entered_turn == Some(self.turn_number),
            R::EnteredSinceYourLastTurn => {
                card.entered_turn.is_some_and(|t| t > self.players[controller].last_turn_ended)
            }
            R::ControlledSinceYourTurnBegan => !card.summoning_sick,
            R::StartedTurnUntapped => self.started_turn_untapped(card),
            R::HasSticker(kinds) => card.has_sticker_of(*kinds),
            R::PowerOrToughnessOfSource => false,
            R::CreatureTypesAtLeast(n) => {
                let (every, types) = self.creature_types_now(card);
                every || types.len() >= *n as usize
            }
            R::PaidGrantedOffspring => card.paid_granted_offspring(),
            R::EnteredFromGraveyardThisTurn => {
                self.entered_from_graveyard_this_turn.contains(&card.id)
            }
            R::EnteredFromExileThisTurn => {
                self.entered_from_exile_this_turn.contains(&card.id)
            }
            R::EnteredFromHandThisTurn => self.entered_from_hand_this_turn.contains(&card.id),
            R::LastDrawnThisTurn => self.players[card.owner].last_drawn_card == Some(card.id),
            R::SameNameAsAPermanent => {
                self.battlefield.iter().any(|p| p.definition.name == card.definition.name)
            }
            R::SameNameAsACreatureYouControl => self.same_name_as_a_creature_of(card, controller, None),
            R::SameNameAsANontokenPermanent => self.same_name_as_a_nontoken_permanent(card),
            R::SameNameAsAGraveyardCard => self.same_name_as_a_graveyard_card(card),
            R::SameNameAsACardInYourGraveyard => {
                self.players[controller].graveyard.iter().any(|c| c.definition.name == card.definition.name)
            }
            R::SharesNameWithAnotherHandCard => self.shares_name_with_another_hand_card(card),
            R::SacrificedThisTurn => self.turn.sacrificed_this_turn.contains(&card.id),
            R::HasPhyrexianManaInCost => card.definition.cost.has_phyrexian(),
            R::IsBasicLand => card.definition.is_land() && self.is_basic_card(card),
            R::IsNonbasicLand => card.definition.is_land() && !self.is_basic_card(card),
            R::ProducesColorless => card.definition.produces_colorless(),
            R::IsSnow => card.definition.is_snow(),
            R::ManaValueAtMost(n) => card.definition.cost.cmc() <= *n,
            R::ManaValueAtMostOpponentsAttackedThisCombat => {
                card.definition.cost.cmc() <= self.players_declared_attacked_this_combat()
            }
            // Need the ability's source or the live trigger context, which
            // only the static walker carries.
            R::HasChosenColorOfSource
            | R::HasChosenLandTypeOfSource
            | R::SharesColorWithExiledBySource
            | R::SameNameAsExiledWithSource
            | R::SharesNameWithSource
            | R::NameChosenForSource
            | R::NameBeginsWithChosenLetterOfSource
            | R::HasChosenPlaneswalkerTypeOfSource
            | R::SharesColorWithAttachedHost
            | R::SharesCreatureTypeWithAttachedHost
            | R::SharesCreatureTypeWithSource
            | R::SharesColorWithSource => false,
            R::SharesColorWithSacrificed => {
                let colors = self.colors_here(card);
                self.sacrificed_colors
                    .as_ref()
                    .is_some_and(|cs| cs.iter().any(|c| colors.contains(c)))
            }
            R::ColorCountEqualsSacrificedPlus(n) => self
                .sacrificed_colors
                .as_ref()
                .is_some_and(|cs| self.color_set_here(card).len() as usize == cs.len() + *n as usize),
            // Endemic Plague — "share a creature type with the sacrificed
            // creature". Changeling matches everything (CR 702.73a).
            // CR 205.3 — each side's current types (`creature_types_now`):
            // a Maskwood Nexus or Arcane Adaptation counts on the battlefield.
            R::SharesCreatureTypeWithSacrificed => {
                let mine = self.creature_types_now(card);
                if let Some((id, types, changeling)) = &self.scratch.sacrificed_token_types
                    && self.sacrificed_card == Some(*id)
                {
                    return Self::types_share(&mine, &(*changeling, types.iter().copied().collect()));
                }
                self.sacrificed_card
                    .and_then(|id| {
                        self.died_card_snapshots.get(&id).or_else(|| self.find_card_anywhere(id))
                    })
                    .is_some_and(|s| Self::types_share(&mine, &self.creature_types_now(s)))
            }
            R::SharesCreatureTypeWithLastMoved => {
                let mine = self.creature_types_now(card);
                self.scratch.last_moved_cards.first().is_some_and(|&id| {
                    self.find_card_anywhere(id).is_some_and(|c| Self::types_share(&mine, &self.creature_types_now(c)))
                })
            }
            R::SharesLandTypeWithLastMoved => {
                // The first pick's land types. A last move with none — the
                // sacrificed Myriad Landscape when the first search found
                // nothing — leaves nothing to share, so any basic answers.
                let mine = &card.definition.subtypes.land_types;
                self.scratch
                    .last_moved_cards
                    .first()
                    .and_then(|&id| self.find_card_anywhere(id))
                    .map(|c| &c.definition.subtypes.land_types)
                    .filter(|theirs| !theirs.is_empty())
                    .is_none_or(|theirs| theirs.iter().any(|t| mine.contains(t)))
            }
            // Harsh Mercy — "of a type chosen this way".
            R::IsTypeChosenThisWay => {
                let (every, types) = self.creature_types_now(card);
                every || self.scratch.chosen_creature_types_scratch.iter().any(|t| types.contains(t))
            }
            // Cryptic Gateway — "shares a creature type with EACH creature
            // tapped this way". Changeling matches everything (CR 702.73a).
            R::SharesCreatureTypeWithTapped => {
                let mine = self.creature_types_now(card);
                !self.tapped_for_cost.is_empty()
                    && self.tapped_for_cost.iter().all(|id| {
                        // CR 608.2h: one that left since is as it last was.
                        self.battlefield_find(*id)
                            .or_else(|| self.leaves_bf_lki.get(id))
                            .is_some_and(|t| Self::types_share(&mine, &self.creature_types_now(t)))
                    })
            }
            // Concretized before the walk (`choose_damage_prevention_source`)
            // and slot-aware (`cross_slot_targets_ok`) respectively.
            R::SharesColorWithManaSpent
            | R::SameControllerAsTargetSlot(_)
            | R::DifferentControllerFromTargetSlot(_)
            | R::OtherThanTargetSlot(_)
            | R::SameToughnessAsTargetSlot(_)
            | R::ManaValueAtMostTargetSlot(_)
            | R::PowerAtMostTargetSlot(_)
            | R::AttachedToTargetSlot(_)
            | R::SharesCreatureTypeWithTargetSlot(_)
            | R::SharesNoCreatureTypeWithTargetSlot(_)
            | R::SharesCardTypeWithTargetSlot(_)
            | R::NameDiffersFromOtherTargets
            | R::ManaValueDiffersFromOtherTargets
            | R::SameGraveyardAsTargetSlot(_)
            | R::InGraveyardOfTargetSlotController(_)
            | R::ControllerCombatDamagedByTargetSlot(_)
            | R::ControlledByOpponentOfTargetSlot(_) => true,
            R::SharesCreatureTypeWithCreatureYouControl => {
                let (wild, mine) = self.creature_types_now(card);
                (wild || !mine.is_empty())
                    && self.battlefield.iter().any(|c| {
                        c.controller == controller
                            && c.id != card.id
                            && self.computed_permanent(c.id).is_some_and(|cp| {
                                cp.card_types().contains(&crate::card::CardType::Creature)
                                    && (wild
                                        || cp.keywords().contains(&crate::card::Keyword::Changeling)
                                        || cp.subtypes().creature_types.iter().any(|t| mine.contains(t)))
                            })
                    })
            }
            R::SharesCreatureTypeWithCreatureCardInYourGraveyard => {
                let (wild, mine) = self.creature_types_now(card);
                (wild || !mine.is_empty())
                    && self.players.get(controller).is_some_and(|p| {
                        p.graveyard.iter().any(|c| {
                            c.id != card.id
                                && (c.definition.card_types.contains(&crate::card::CardType::Creature)
                                    || self.card_off_battlefield_gains_card_type(c, crate::card::CardType::Creature))
                                && (wild
                                    || self.card_off_battlefield_is_every_creature_type(c)
                                    || mine.iter().any(|t| self.card_off_battlefield_has_creature_type(c, *t)))
                        })
                    })
            }
            R::SharesColorWithYourPermanentMatching(inner) => {
                let colors = self.colors_here(card);
                !colors.is_empty()
                    && self.battlefield.iter().any(|c| {
                        c.controller == controller
                            && self.evaluate_requirement_static_on(inner, c, controller, None)
                            && self.card_colors_anywhere(c.id).iter().any(|x| colors.contains(x))
                    })
            }
            R::SharesColorWithPermanentYouControl => {
                let recolored = self.card_color_change_unscoped();
                let colors = self.colors_now(card, recolored);
                !colors.is_empty()
                    && self.battlefield.iter().any(|c| {
                        c.controller == controller && self.colors_now(c, recolored).iter().any(|x| colors.contains(x))
                    })
            }
            // Glissa Sunseeker — "if its mana value is equal to the amount of
            // unspent mana you have".
            R::ManaValueEqualsYourUnspentMana => {
                card.definition.cost.cmc() == self.players[controller].mana_pool.floating()
            }
            // CR — "with the lowest mana value" among nonland permanents; a tie
            // leaves every tied permanent legal (Culling Scales).
            R::LowestManaValueAmongNonland => {
                !card.definition.is_land()
                    && self
                        .battlefield
                        .iter()
                        .filter(|c| !self.is_land_now(c))
                        .all(|c| self.zone_mana_value(c) >= card.definition.cost.cmc())
            }
            R::ManaValueAtMostDevotion(color) => {
                card.definition.cost.cmc() <= self.devotion_to(controller, &[*color]).max(0) as u32
            }
            R::ManaValueAtMostDevotionTo(colors) => {
                card.definition.cost.cmc() <= self.devotion_to(controller, colors).max(0) as u32
            }
            // Same battlefield-aware walk as the static side — see the
            R::ManaValueAtMostCountersAmongYours => {
                card.definition.cost.cmc() <= self.counters_among_permanents_of(controller)
            }
            // note on its `ManaValueAtMostYourCount` arm.
            R::ManaValueAtMostYourCount(inner) => {
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                    .count() as u32;
                card.definition.cost.cmc() <= n
            }
            R::ToughnessAtMostGraveyardCount => {
                let n = self.players[controller].graveyard_card_count() as i32;
                self.computed_is_creature(card)
                    && self
                        .computed_permanent(card.id)
                        .map(|cp| cp.toughness)
                        .unwrap_or_else(|| card.toughness())
                        <= n
            }
            R::PowerLessThanYourGraveyardCount => {
                let n = self.players[controller].graveyard_card_count() as i32;
                self.computed_is_creature(card)
                    && self
                        .computed_permanent(card.id)
                        .map(|cp| cp.power)
                        .unwrap_or_else(|| card.power())
                        < n
            }
            R::ToughnessAtMostYourCount(inner) => {
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                    .count() as i32;
                self.computed_is_creature(card)
                    && self
                        .computed_permanent(card.id)
                        .map(|cp| cp.toughness)
                        .unwrap_or_else(|| card.toughness())
                        <= n
            }
            R::PowerAtMostItsControllersBuriedCreatures => self.power_at_most_buried_creatures(card),
            R::PowerAtMostYourCount(inner) => {
                let n = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == controller && self.evaluate_requirement_static_on(inner, c, controller, None))
                    .count() as i32;
                self.computed_is_creature(card)
                    && self
                        .computed_permanent(card.id)
                        .map(|cp| cp.power)
                        .unwrap_or_else(|| card.power())
                        <= n
            }
            R::ManaValueAtMostPermanentsInYourGraveyard => {
                let n = self.players[controller]
                    .graveyard
                    .iter()
                    .filter(|c| c.definition.is_permanent())
                    .count() as u32;
                card.definition.cost.cmc() <= n
            }
            // Unresolved X-relative filter (callers concretize via `resolve_x`).
            // `CastManaSpent` is source-relative; no source here, so vacuous.
            R::WithFewerCountersThanX(_) | R::ManaValueAtMostXFromCost | R::ManaValueExactlyXFromCost | R::PowerAtMostXFromCost | R::PowerExactlyXFromCost | R::PowerPlusToughnessExactlyXFromCost | R::ToughnessAtMostXFromCost | R::ManaValueAtMostConverged | R::ManaValueAtMostCastManaSpent | R::ManaValueAtMostSourcePower | R::ManaValueAtMostSourceBasePower | R::ManaValueLessThanSourcePower | R::ManaValueAtMostLifeGainedThisTurn | R::ManaValueAtMostLifeLostThisTurn => false,
            R::ManaValueAtLeast(n) => card.definition.cost.cmc() >= *n,
            R::ColoredManaSymbolsAtLeast(n) => card.definition.cost.colored_symbol_count() >= *n,
            R::ManaValueExactly(n) => card.definition.cost.cmc() == *n,
            R::ManaValueParity { odd } => (card.definition.cost.cmc() % 2 == 1) == *odd,
            // Unresolved source-counter MV gate (concretized at resolution
            // via `resolve_source_counters`).
            R::ManaValueEqualsSourceCounters(_) | R::ManaValueAtMostSourceCounters(_) => false,
            // Corrosion — the candidate's own counters, so it reads off a
            // `CardInstance` directly.
            R::ManaValueAtMostOwnCounters(kind) => {
                card.definition.cost.cmc() <= card.counter_count(*kind)
            }
            R::ManaValueAtMostDiscardedThisEffect => {
                card.definition.cost.cmc() <= self.last_discarded_mana_value.unwrap_or(0)
            }
            R::ManaValueEqualsDiscardedThisEffect => {
                self.last_discarded_mana_value
                    .is_some_and(|mv| card.definition.cost.cmc() == mv)
            }
            R::ManaValueEqualsSacrificedPlus(off) => {
                card.definition.cost.cmc() == self.sacrificed_mana_value.unwrap_or(0) + *off
            }
            R::ManaValueAtMostSacrificedPlus(off) => {
                card.definition.cost.cmc() <= self.sacrificed_mana_value.unwrap_or(0) + *off
            }
            R::ManaValueLessThanSacrificed => {
                card.definition.cost.cmc() < self.sacrificed_mana_value.unwrap_or(0)
            }
            R::ManaValueLessThanEventAmount => {
                card.definition.cost.cmc() < self.trigger_event_amount_scratch
            }
            R::HasCardType(ct) => {
                use crate::card::CardType as CT;
                // CR 716 / 702.183, as in the walker above.
                match (card.alt_spell_half(), ct) {
                    (Some(half), _) => half.card_types.contains(ct),
                    (None, CT::Creature) => self.evaluate_requirement_on_card_walk(&R::Creature, card, controller),
                    (None, CT::Instant | CT::Sorcery) => card.definition.card_types.contains(ct),
                    (None, _) => self.computed_has_card_type(card, ct.clone()),
                }
            }
            R::Multicolored => self.color_set_here(card).len() >= 2,
            R::ColorCount(n) => self.color_set_here(card).len() == u32::from(*n),
            R::IsTransformed => card.transformed,
            R::HasLevelUp => !card.definition.level_bands.is_empty(),
            R::PowerAtLeastYourLife => {
                self.computed_is_creature(card) && self.pt_here(card, true) >= self.effective_life(controller)
            }
            R::ToughnessLessThanSourcePower | R::HasGreatestManaValueAmong(_) => false,
            R::SharesLandTypeWithLandYouControl => self.shares_land_type_with_yours(card, controller),
            R::SameNameAsSpellCastThisTurn => self.name_cast_this_turn(card),
            R::SharesMostCommonColor => {
                let top = self.most_common_permanent_colors();
                self.colors_here(card).iter().any(|k| top.contains(k))
            }
            R::ManaValueEqualsChosenNumber => {
                card.definition.cost.cmc() == self.chosen_number_this_resolution
            }
            R::ManaValueEqualsOneAmong(f) => {
                let mv = card.definition.cost.cmc();
                self.mana_value_matches_one_among(f, controller, None, |o| mv == o)
            }
            R::ManaValueOneAboveOneAmong(f) => {
                let mv = card.definition.cost.cmc();
                self.mana_value_matches_one_among(f, controller, None, |o| mv == o + 1)
            }
            R::ManaValueLessThanOneAmong(f) => {
                let mv = card.definition.cost.cmc();
                self.mana_value_matches_one_among(f, controller, None, |o| mv < o)
            }
            R::HasNonManaActivatedAbility => has_nonmana_activated(&card.definition),
            R::SharesNameWithAnotherPermanent => self
                .battlefield
                .iter()
                .any(|c| c.id != card.id && c.definition.name == card.definition.name),
            R::SharesNameWithAnotherPermanentYouControl => self.battlefield.iter().any(|c| {
                c.id != card.id && c.controller == controller && c.definition.name == card.definition.name
            }),
            // CR 709.5 — a Room with no door unlocked has neither name.
            R::NameNotSharedWithYourPermanents => !self.battlefield.iter().any(|c| {
                c.controller == controller
                    && c.definition.name == card.definition.name
                    && !(c.definition.room.is_some() && c.unlocked_doors == 0)
            }),
            R::NameNotSharedWithYourTokens => !self.battlefield.iter().any(|c| {
                c.is_token && c.controller == controller && c.definition.name == card.definition.name
            }),
            // CR 702.114 — Devoid CDA: colorless despite colored pips.
            R::Colorless => self.color_set_here(card).is_empty(),
            R::Monocolored => self.color_set_here(card).is_monocolored(),
            R::HasXInCost => card.definition.cost.has_x(),
            R::HasNoManaCost => card.definition.no_mana_cost,
            // `applies_to`-pipeline-only (see the companion arm in
            // `evaluate_requirement_static`); a zone search's candidates
            // can't be the battlefield source anyway.
            R::OtherThanSource => true,
            // Source-relative: no source on this walker.
            R::ChosenPermanentOfSource => false,
            R::OtherThanTriggerSubject => self.scratch.trigger_subject != Some(card.id),
            R::ToughnessLessThanTriggerSubject => {
                self.trigger_subject_toughness().is_some_and(|s| self.card_toughness_anywhere(card) < s)
            }
            R::ManaValueEqualsTriggerSubject => {
                self.trigger_subject_mana_value().is_some_and(|s| card.definition.cost.cmc() == s)
            }
            R::SameNameAsTriggerSubject => self.trigger_subject_shares_name(card),
            R::SharesCardTypeWithTriggerSubject => self.trigger_subject_shares_type(card.id),
            R::ControlledByOtherThanTriggerSubjects => self.trigger_subject_controller_is(card.id, |a, b| a != b),
            R::ControlledByOpponentOfTriggerSubjects => self.trigger_subject_controller_is(card.id, |a, b| !self.same_team(a, b)),
            // Source-less path: no `chosen_permanent` slot to consult.
            R::NotSourcesChosenPermanent => true,
            // A card in another zone is never the battlefield source.
            R::IsSource => false,
            R::TurnedFaceUpThisTurn => self.turn.turned_face_up_this_turn.contains(&card.id),
            R::FoughtThisTurn => self.turn.fought_this_turn.contains(&card.id),
            R::HasSuspend => card.has_suspend(),
            R::HasAdventure => card.definition.adventure.is_some(),
            // A card off the battlefield is nobody's soulbond partner.
            R::PairedWithSource => false,
            // CR 406.3a — a card exiled face down.
            R::FaceDown => card.face_down,
            R::IsRingBearer => self.is_a_ring_bearer(card.id),
            R::PutOntoBattlefieldBySource => false,
            R::NotSacrificedThisResolution => {
                !self.scratch.cards_sacrificed_this_resolution.contains(&card.id)
            }
            R::SharesCardTypeWithFirstSacrificed => {
                self.shares_card_type_with_first_sacrificed(&card.definition.card_types)
            }
            R::InGraveyard => self
                .players
                .iter()
                .any(|p| p.graveyard.iter().any(|c| c.id == card.id)),
            R::InYourGraveyard => self
                .players
                .get(controller)
                .is_some_and(|p| p.graveyard.iter().any(|c| c.id == card.id)),
            R::InOpponentGraveyard => self
                .players
                .iter()
                .enumerate()
                .any(|(i, p)| !self.same_team(i, controller) && p.graveyard.iter().any(|c| c.id == card.id)),
            R::InExile => self.exile.iter().any(|c| c.id == card.id) || self.casting_hop == Some((card.id, crate::game::HopFrom::Exile)),
            R::InCommandZone => self.players.iter().any(|p| p.command.iter().any(|c| c.id == card.id)) || self.casting_hop == Some((card.id, crate::game::HopFrom::CommandZone)),
            R::OnTopOfLibrary => self.is_library_top(card.id),
            // This path evaluates a loose `CardInstance` (a library search
            // hit, a revealed card); nothing it is handed is on the
            // battlefield.
            R::OnBattlefield => false,
            // Source-relative; this card-only path has no source id.
            R::ExiledWithSource => card.exiled_with.is_some() || card.cold_any(|k| k.exiled_by.is_some()),
            // Battlefield-only ("greatest MV among controlled" walks the
            // battlefield in the static variant; library searches don't
            // surface this filter).
            R::HasGreatestManaValueAmongControlled(_) => false,
            R::HasGreatestPowerAmongControlled(_) => false,
            R::HasLeastPowerAmongControlled(_) => false,
            R::HasGreatestPowerAmongAllCreatures | R::HasGreaterPowerThanEachOtherCreature => false,
            R::HasGreatestPowerAmong(_) | R::HasLeastPowerAmong(_) | R::HasLeastToughnessAmong(_) => false,
            // Name match works in any zone — used by Grandeur
            // activations that walk a hand for a same-named card.
            R::HasName(name) => card.definition.has_name(name),
            R::NameContains(part) => card.definition.name.contains(part.as_str()),
            R::NameStartsWith(part) => card.definition.name.starts_with(part.as_str()),
            R::NameWordsAtLeast(n) => card.definition.name.split_whitespace().count() >= *n as usize,
            R::NameAlliterative => super::names::alliterative(card.definition.name),
            R::HasNonKeywordAbility => !card.definition.has_only_keyword_abilities(),
            R::NameHasPickedLetter => super::names::letters(card.definition.name, self.last_die_roll) > 0,
            R::NameStartsWithPickedLetter => super::names::starts_with(card.definition.name, self.last_die_roll),
            // Asked of what enters; off the board there is no source to read.
            R::NameWordsAreChosenNumber => false,
            R::NameLettersAtLeast(n) => card.definition.name.chars().filter(|c| c.is_alphabetic()).count() >= *n as usize,
            R::CreatesToken(name) => crate::color_identity::creates_token(&card.definition, name.as_deref()),
            R::IsPlaytest => crate::catalog::sets::all_factories::is_playtest(card.definition.name),
            R::OriginallyPrintedIn(set) => set.contains(card.definition.name),
            // Resolved to a concrete `HasName` by callers that have the
            // source in hand (RevealUntilFind); vacuously false otherwise.
            // No source context here; the per-resolution scratchpad is the
            // only readable stamp (Predict's milled-card check).
            R::NamedBySource => self
                .scratch.named_card_this_resolution
                .as_deref()
                .is_some_and(|n| n == card.definition.name),
            R::IsSourceChosenCardType => false,
            R::NameNotedForSource | R::NamedByEitherAgendaOfSource => false,
            R::PowerAtMostDraftNoteMax
            | R::HasDraftNotedColorOfSource
            | R::HasDraftNotedCreatureTypeOfSource => false,
            // Source-less: the type a resolving `ChooseCreatureTypeThen` just
            // published (Kindred Summons reveals library cards against it).
            R::IsSourceChosenCreatureType => self
                .chosen_creature_type_scratch
                .is_some_and(|ct| self.card_off_battlefield_has_creature_type(card, ct)),
            R::SameNameAsTarget | R::SharesCardTypeWithTarget | R::TargetsAPermanentYouControlMatching(_) => false,
            // Count walks the battlefield for the evaluating controller's
            // matching permanents; the candidate's own zone is irrelevant.
            R::ManaValueAtMostControllerHand => {
                card.definition.cost.cmc() as usize <= self.players[controller].hand.len()
            }
            R::ManaValueAtMostControlledCount(inner) => {
                let count = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        self.evaluate_requirement_static(
                            inner,
                            &Target::Permanent(c.id),
                            controller,
                            None,
                        )
                    })
                    .count() as u32;
                card.definition.cost.cmc() <= count
            }
            R::ControllerGraveyardAtLeast(n) => {
                self.players[card.controller].graveyard_card_count() as u32 >= *n
            }
            R::ManaValueAtMostControllerGraveyard => {
                let count = self.players[card.controller].graveyard_card_count() as u32;
                card.definition.cost.cmc() <= count
            }
            // Back-face / prepare-spell checks are static properties of
            // the card definition — same answer in any zone.
            R::HasBackFace => card.definition.back_face.is_some(),
            R::HasPrepareSpell => card.definition.prepare_spell.is_some(),
            R::HasNoCounters => !card.has_any_counter(),
            R::HasForetell => card.definition.foretell_cost.is_some(),
            R::ForetoldThisTurn => self.foretold_by_its_owner(card),
            R::BasePowerOrToughnessIs(n) => {
                let (p, t) = self.base_pt_of(card);
                self.computed_is_creature(card) && (p == *n || t == *n)
            }
            R::BasePowerOrToughnessAtMost(n) => {
                let (p, t) = self.base_pt_of(card);
                self.computed_is_creature(card) && (p <= *n || t <= *n)
            }
            R::BasePowerIs(n) => self.computed_is_creature(card) && self.base_pt_of(card).0 == *n,
            R::BasePowerToughnessIs(p, t) => self.computed_is_creature(card) && self.base_pt_of(card) == (*p, *t),
            R::ExiledInsteadOfDyingThisTurn => self.turn.dies_to_exile_eot.contains(&card.id)
                && self.exile.iter().any(|c| c.id == card.id),
            // "With different names" — excludes anything sharing a name with
            // a card already moved this resolution (Saheeli Rai -7).
            R::NameDiffersFromLastMoved => !self.scratch.last_moved_cards.iter().any(|id| {
                self.find_card_anywhere(*id)
                    .is_some_and(|c| c.definition.name == card.definition.name)
            }),
            // "Attached to something" — the source-precise intersection (the
            // permanent must be attached to *this* source) happens in the
            // sac-cost path, which knows the source id.
            R::AttachedToSource => card.attached_to.is_some(),
            R::AttachedToLand => {
                card.attached_to.and_then(|h| self.battlefield_find(h)).is_some_and(|h| self.is_land_now(h))
            }
            R::AttachedToCreature => card
                .attached_to
                .and_then(|h| self.battlefield_find(h))
                .is_some_and(|h| self.computed_is_creature(h)),
            R::AttachedToCreatureYouControl => card
                .attached_to
                .and_then(|h| self.battlefield_find(h))
                .is_some_and(|h| h.controller == controller && self.computed_is_creature(h)),
            R::HasConvoke => {
                card.definition.keywords.has_kw(&crate::card::Keyword::Convoke)
                    || self.convoke_granted_spells.contains(&card.id)
                    || self.spell_granted_convoke(card.controller, card)
            }
            R::LoyaltyActivatedThisTurn => card.loyalty_uses_this_turn > 0,
            R::AllColors => self.color_set_here(card).len() >= 5,
            R::IsHostOfSource => true,
            // A card off the battlefield is attached to nothing.
            R::AttachedToThisSource => false,
            // `self.attacking` keys by card id, so a card not on the battlefield
            // is never listed — this stays false there (Static Snare's affinity
            // "for each attacking creature" reads it from the affinity counter).
            R::IsAttacking => self.is_or_was_attacking(card.id),
            R::IsAttackingYou => self.creature_is_attacking_seat(card.id, controller),
            R::IsAttackingYouOrYourPlaneswalker => self.creature_is_attacking_seat_or_its_planeswalker(card.id, controller),
            R::IsAttackingAnOpponent => self.creature_is_attacking_an_opponent_of(card.id, controller),
            R::IsAttackingOpponentPlayer => self.creature_is_attacking_opponent_player(card.id, controller),
            R::IsAttackingBattle => self.creature_is_attacking_a_battle(card.id),
            R::IsAttackingChosenPlayerOfSource | R::IsAttackingSameAsSource | R::IsAttackingTriggerPlayer | R::ControlledByChosenPlayerOfSource => false,
            // A battlefield instance carries this flag directly (Rowdy Research's
            // "{1} less for each creature that attacked this turn" affinity).
            R::AttackedThisTurn => card.attacked_this_turn,
            R::AttackedYouThisTurn => 1u16.checked_shl(controller as u32).is_some_and(|b| card.attacked_players & b != 0),
            R::BlockedThisTurn => card.blocked_this_turn,
            &R::InCombatSinceYourLastUpkeep { attacked, blocked, was_blocked } => {
                self.in_combat_since_last_upkeep(card, controller, (attacked, blocked, was_blocked))
            }
            R::TargetChosenAtRandom => true,
            R::WasBlockedThisTurn => {
                self.blocks_declared_this_turn.iter().any(|(_, a)| *a == card.id)
            }
            R::BlockedOrWasBlockedByThisTurn(f) => self.blocks_declared_this_turn.iter().any(|&(blocker, attacker)| {
                let other = if blocker == card.id {
                    attacker
                } else if attacker == card.id {
                    blocker
                } else {
                    return false;
                };
                // The partner may have died in the combat: its death snapshot.
                self.battlefield_find(other)
                    .or_else(|| self.died_card_snapshots.get(&other))
                    .is_some_and(|o| self.evaluate_requirement_on_card_walk(f, o, o.controller))
            }),
            // CR 701.60 — the suspected flag lives on the instance.
            R::IsSuspected => card.suspected,
            R::IsRenowned => card.renowned,
            R::IsGoaded => self.is_goaded(card),
            R::HadToAttackThisCombat => self.had_to_attack.contains(&card.id),
            // Answerable off live state even for a card that has left the
            // battlefield: the Aura's `attached_to` still points at it during
            // the death replacement (Necromancer's Magemark).
            R::IsEnchanted | R::EnchantedByAnotherAura => self.permanent_is_enchanted(card.id) || self.left_enchanted(card),
            R::EnchantedByYourAura => self.enchanted_by_aura_of(card.id, controller),
            // CR 700.9 + 603.10a — off the battlefield, a death snapshot's
            // counters and what rode it as it left (`auras_at_death`): "a
            // modified creature died this turn" (Intermediate Chirography).
            R::IsModified => {
                card.has_any_counter() || self.left_modified_by_attachments(card)
            }
            R::IsCommander => {
                self.is_commander_instance(card) || self.scratch.unseated_commanders.contains(&card.id)
            }
            // CR 301.5 — same reasoning for "equipped" (Rakdos Riteknife's
            // tap-an-equipped-creature cost).
            R::IsEquipped => self.attached_equipment_count(card.id) > 0 || self.left_equipped(card),
            R::EquippedByMatching(filter) => self.equipped_by_matching(card.id, filter, controller),
            R::AttachedByMatching(filter) => self.attached_by_matching(card.id, filter, controller),
            R::AttachedToMatching(filter) => self.attached_to_matching(card, filter, controller),
            // Counters live on the instance, so they read in any zone (a
            // library/graveyard card simply has none) — Eluge's flood-counter
            // land scope resolves through this path.
            R::WithCounter(k) => card.counter_count(*k) > 0,
            R::WithCounterAtLeast(k, n) => card.counter_count(*k) >= *n,
            R::WithAnyCounter => card.has_any_counter(),
            R::YouPutPlusOneCounterOnThisTurn => {
                self.turn.p1p1_put_this_turn.iter().any(|&(id, p)| id == card.id && p as usize == controller)
            }
            R::YouPutCounterOnThisTurn => {
                self.turn.counter_put_this_turn.iter().any(|&(id, p)| id == card.id && p as usize == controller)
            }
            // CR 603.10 — a blocker that just left reads as blocking (Death
            // Tyrant's "a blocking creature an opponent controls dies").
            R::IsBlocking => self.left_while_blocking.contains(&card.id),
            // CR 506.5 / 603.10a — "if it was attacking or blocking alone"
            // (Thijarian Witness) reads the declared combat, departed included.
            R::IsAttackingAlone => {
                self.attacking.len() + self.left_while_attacking.len() == 1
                    && self.left_while_attacking.iter().any(|a| a.attacker == card.id)
            }
            R::IsBlockingAlone => {
                self.block_map.len() + self.left_while_blocking.len() == 1
                    && self.left_while_blocking.contains(&card.id)
            }
            // Battlefield-state predicates can't be evaluated for library cards.
            // Zevlor's "when you next cast" gate reads the cast card here.
            R::SpellTargetsOnlyOneOpponentOrTheirs => self.spell_targets_only_one_opponent_or_theirs(card.id, controller),
            // How a spell was cast, asked of the spell (Cryptic Pursuit's "from your hand").
            R::SpellNotCastFromHand => self.stack.iter().any(|si| matches!(si, StackItem::Spell { card: c, .. } if c.id == card.id && !c.cast_from_hand)),
            R::SpellNoManaSpent => self.stack.iter().any(|si| matches!(si, StackItem::Spell { card: c, mana_spent, .. } if c.id == card.id && *mana_spent == 0)),
            // What a cast spell targets, asked of the spell itself (Pearl-Ear's Auras).
            R::SpellTargetsMatching(_) | R::SpellTargetsCreature | R::SpellTargetsControllerOrControlled | R::SpellWithAnyTarget => {
                self.stack.iter().any(|si| matches!(si, StackItem::Spell { card: c, .. } if c.id == card.id))
                    && self.evaluate_requirement_static(req, &Target::Permanent(card.id), controller, None)
            }
            R::Tapped | R::TappedAsCastTarget | R::Untapped | R::Unattached | R::AttachedToYou
            | R::IsUnblocked | R::IsBlocked | R::InCombatWithSource
            | R::HasAbilityOnStack | R::HasTriggeredAbilityOnStack
            | R::IsSpellOnStack
            | R::AbilityTargetsMatching(_)
            | R::SpellWouldDestroyALandYouControl
            | R::CastSorceryThisTurn
            | R::SpellTargetsOnlySource
            | R::ActivatedAbilityTargetsOnlySource
            | R::ActivatedAbilityTargetsMatching(_)
            | R::SpellWithSingleTarget
            | R::SpellTargetsSinglePermanentOrPlayer
            | R::SpellTargetsOnlyOneCreature
            | R::DealtDamageToControllerThisTurn | R::CombatDamagedSourceControllerThisTurn | R::DamagedAPlayerThisTurn | R::CombatDamagedAPlayerThisTurn | R::DealtDamageThisTurnAsSource | R::CombatDamagedACreatureThisTurn | R::IsBestowed
            | R::EquippedByAtLeast(_) | R::DealtDamageThisTurn | R::DealtNoncombatDamageThisTurn
            | R::DamagedBySourceThisTurn | R::DealtDamageToSourceThisTurn
            | R::DamagedThisTurnByMatching(_)
            | R::CrewedThisTurnByMatching(_)
            | R::BlockingOrBlockedBySource
            | R::BlockingYourCreature
            | R::BlockingHostOfSource
            | R::BlockingOrBlockedByHostOfSource
            | R::BlockedBySourceThisTurn
            | R::BlockedBySourceNowOrAsItLeft
            | R::BlockedSourceThisCombat
            | R::PlayerDamagedBySourceThisGame | R::SecondSpellCastThisTurn
            | R::PlayerDamagedBySourceThisTurn
            | R::PlayerCombatDamagedBySourceThisTurn
            | R::ControllerCombatDamagedBySourceThisTurn
            | R::SaddledSourceThisTurn
            | R::CrewedSourceThisTurn => false,
        }
    }
}

impl GameState {
    /// The source's colours for "shares a color with this": computed on the
    /// battlefield, else its last-known printed colours (a planeswalker that
    /// died paying its −8 still has Kasmina's colour).
    pub(crate) fn source_colors_lki(&self, sid: CardId) -> Vec<crate::mana::Color> {
        if self.battlefield_find(sid).is_some() {
            return self.computed_permanent(sid).map(|cp| cp.colors.to_vec()).unwrap_or_default();
        }
        self.lki_snapshot(sid)
            .or_else(|| self.find_card_anywhere(sid))
            .map(|c| self.colors_here(c))
            .unwrap_or_default()
    }

    /// CR 604.3 — a card's power (`power`) or toughness off the battlefield:
    /// printed, unless a CDA defines it — `dynamic_pt` (Tarmogoyf in a
    /// graveyard) or `SelfBasePtFromValue` (Dodgy Jalopy's scavenge from exile).
    pub(crate) fn off_battlefield_pt(&self, cid: CardId, power: bool) -> Option<i32> {
        let c = self.find_card_anywhere(cid)?;
        let bonus = self.off_board_pt_bonus(c);
        if let Some((p, t)) = self.dynamic_pt_now(c) {
            return Some(if power { p } else { t } + bonus);
        }
        let cda = c.definition.static_abilities.iter().find_map(|sa| match &sa.effect {
            crate::effect::StaticEffect::SelfBasePtFromValue { power: p, toughness: t } => {
                Some(if power { p } else { t })
            }
            _ => None,
        });
        Some(match cda {
            Some(v) => self.evaluate_value(v, &EffectContext::for_ability(cid, c.owner, None)),
            None if power => c.definition.power,
            None => c.definition.toughness,
        } + bonus)
    }

    /// `card`'s power (`power`) or toughness where it sits off the battlefield
    /// — its CDA's (CR 604.3), else the instance's.
    pub(crate) fn pt_here(&self, card: &CardInstance, power: bool) -> i32 {
        self.zoned_cda_pt(card, power).unwrap_or_else(|| if power { card.power() } else { card.toughness() })
    }

    /// A nontoken permanent shares `card`'s name (Bazaar of Wonders).
    fn same_name_as_a_nontoken_permanent(&self, card: &CardInstance) -> bool {
        self.battlefield.iter().any(|p| !p.is_token && p.definition.name == card.definition.name)
    }

    /// A creature `seat` controls, other than `card`, shares its name.
    /// "another creature you control": the searching `source` never names itself.
    fn same_name_as_a_creature_of(&self, card: &CardInstance, seat: usize, source: Option<CardId>) -> bool {
        self.battlefield.iter().any(|p| {
            p.id != card.id && Some(p.id) != source && p.controller == seat && self.permanents_share_a_name(p, card) && self.permanent_is_creature(p.id)
        })
    }

    /// A card in any graveyard shares `card`'s name (Bazaar of Wonders).
    /// Another card in the hand holding `card` has its name.
    fn shares_name_with_another_hand_card(&self, card: &CardInstance) -> bool {
        self.players.iter().any(|pl| {
            pl.hand.iter().any(|c| c.id == card.id)
                && pl.hand.iter().any(|c| c.id != card.id && c.definition.name == card.definition.name)
        })
    }

    fn same_name_as_a_graveyard_card(&self, card: &CardInstance) -> bool {
        self.players.iter().any(|pl| pl.graveyard.iter().any(|c| c.definition.name == card.definition.name))
    }

    /// Do `types` share a card type with the first permanent sacrificed this
    /// resolution, as it last existed on the battlefield (CR 608.2h)?
    /// With nothing sacrificed yet this resolution it reads the permanent a
    /// spell's cost sacrificed (Fatal Grudge's "the sacrificed permanent").
    fn shares_card_type_with_first_sacrificed(&self, types: &[crate::card::CardType]) -> bool {
        // A permanent sacrificed as an ADDITIONAL CAST COST is the reference
        // for the whole resolution (Fatal Grudge): without this the first
        // opponent's own sacrifice becomes `first_sacrificed_types` and the
        // next opponents match against that instead, which only differs at
        // three or more seats.
        if let Some(first) = self.scratch.cost_sacrificed_batch.first()
            && let Some(c) = self
                .died_card_snapshots
                .get(first)
                .or_else(|| self.leaves_bf_lki.get(first))
                .or_else(|| self.find_card_anywhere(*first))
        {
            return types.iter().any(|t| c.definition.card_types.contains(t));
        }
        let theirs = &self.scratch.first_sacrificed_types;
        if theirs.is_empty() {
            return self
                .sacrificed_card
                .and_then(|id| self.died_card_snapshots.get(&id).or_else(|| self.find_card_anywhere(id)))
                .is_some_and(|c| types.iter().any(|t| c.definition.card_types.contains(t)));
        }
        types.iter().any(|t| theirs.contains(t))
    }
}

impl GameState {
    /// The stack spell `cid` targets exactly one thing, and it is an opponent
    /// of `seat` or a permanent one controls (Zevlor, Elturel Exile).
    pub(crate) fn spell_targets_only_one_opponent_or_theirs(&self, cid: CardId, seat: usize) -> bool {
        self.stack.iter().any(|si| match si {
            StackItem::Spell { card: c, target: Some(t), additional_targets, .. }
                if c.id == cid && additional_targets.is_empty() =>
            {
                match t {
                    Target::Player(p) => !self.same_team(*p, seat),
                    Target::Permanent(id) => self.battlefield_find(*id).is_some_and(|o| !self.same_team(o.controller, seat)),
                }
            }
            _ => false,
        })
    }
}

impl GameState {
    /// `Value::PermanentCountControlledByMatching`, counting no further than
    /// `cap` (a threshold test needs only that many).
    fn permanent_count_controlled_by_matching(
        &self,
        p: &crate::effect::PlayerRef,
        filter: &crate::card::SelectionRequirement,
        ctx: &EffectContext,
        cap: usize,
    ) -> i32 {
        let Some(seat) = self.resolve_player(p, ctx) else { return 0 };
        // `evaluate_requirement_static` (not `..._on_card`) so battlefield-state
        // filters like `Untapped` are live.
        self.battlefield
            .iter()
            .filter(|c| {
                c.controller == seat
                    && self.evaluate_requirement_static(filter, &crate::game::types::Target::Permanent(c.id), seat, ctx.source)
            })
            .take(cap)
            .count() as i32
    }
}

#[cfg(test)]
mod tests {
    use crate::card::Value;
    use crate::game::effects::EffectContext;

    /// Value arithmetic saturates instead of overflowing: a runaway board's
    /// counters summed past `i32` and aborted a `--a dflt` audit pod inside
    /// the bot's attack look-ahead (seed 16200250 game 3).
    #[test]
    fn value_arithmetic_saturates() {
        let g = crate::game::two_player_game();
        let ctx = EffectContext::for_spell(0, None, 0, 0);
        let big = || std::sync::Arc::new(Value::Const(i32::MAX));
        assert_eq!(g.evaluate_value(&Value::Sum(vec![Value::Const(i32::MAX), Value::Const(5)]), &ctx), i32::MAX);
        assert_eq!(g.evaluate_value(&Value::Times(big(), std::sync::Arc::new(Value::Const(3))), &ctx), i32::MAX);
        assert_eq!(g.evaluate_value(&Value::Diff(std::sync::Arc::new(Value::Const(i32::MIN)), big()), &ctx), i32::MIN);
    }

    /// Counter totals saturate too: two permanents near `u32::MAX` +1/+1
    /// counters summed by `TotalCountersOn` overflowed and aborted an
    /// eight-seat pod (sweep seed 922076, overflow-checked build).
    #[test]
    fn counter_totals_saturate() {
        use crate::card::{CounterType, SelectionRequirement as R};
        use crate::effect::Selector;
        let mut g = crate::game::two_player_game();
        for _ in 0..2 {
            let id = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.battlefield_find_mut(id).unwrap().counters.insert(CounterType::PlusOnePlusOne, u32::MAX - 1);
        }
        let ctx = EffectContext::for_spell(0, None, 0, 0);
        let total = Value::TotalCountersOn { what: std::sync::Arc::new(Selector::EachPermanent(R::Creature)) };
        assert_eq!(g.evaluate_value(&total, &ctx), i32::MAX);
        assert_eq!(g.counters_among_permanents_of(0), u32::MAX);
    }

    /// The cast gate prices the lands a spell puts onto the battlefield at the
    /// board's landfall fan-out: Worldsoul's Rage for X 4 under 300 Scute
    /// Swarms and an Ancient Greenwarden is 4 x 300 x 2 tokens (a six-seat
    /// audit pod stacked 4,320 Swarm triggers that way, seed 2811250).
    #[test]
    fn a_spell_that_puts_lands_onto_the_battlefield_prices_their_landfall() {
        let mut g = crate::game::multi_player_game(2);
        for _ in 0..6 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        for _ in 0..300 {
            g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        g.add_card_to_battlefield(0, crate::catalog::ancient_greenwarden());
        let rage = g.add_card_to_hand(0, crate::catalog::worldsouls_rage());
        assert_eq!(g.spell_token_estimate_cast(rage, 0, &[], 4), 4 * 300 * 2);
    }

    /// CR 702.69a — a gravestorm spell's copies mint too: Follow the Bodies
    /// at gravestorm 72 under two Adrix and Nev and Academy Manufactor made
    /// ~980 Clues, Foods, Treasures and Maps and board-capped a 7-seat audit
    /// pod (seed 3275828) — the gate priced one Investigate.
    #[test]
    fn cr_702_69a_the_cast_gate_prices_gravestorm_copies() {
        let mut g = crate::game::multi_player_game(3);
        let bodies = g.add_card_to_hand(0, crate::catalog::follow_the_bodies());
        let one = g.spell_token_estimate(bodies, 0);
        assert!(one > 0);
        g.permanents_to_graveyard_this_turn = 9;
        assert_eq!(g.spell_token_estimate(bodies, 0), 10 * one, "the original and nine copies");
    }

    /// CR 614.1a — Second Harvest over 250 Foods with Academy Manufactor and
    /// Chatterfang mints far more than 250: each Food copy is a Food mint
    /// (one of each), and Chatterfang adds that many Squirrels. Priced at 250,
    /// the bot cast it and the board cap ended a won pod (6 seats, 31955
    /// game 726); the cast is held at the board gate now.
    #[test]
    fn cr_614_1a_a_copy_of_each_token_reads_the_mint_replacements() {
        use crate::server::bot::Bot;
        let mut g = crate::game::multi_player_game(3);
        let cmd = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.players[1].commanders.push(cmd);
        let food = crabomination_base::tokens::token_card_arc(&crabomination_base::tokens::food_token());
        let mut ev = Vec::new();
        for _ in 0..250 {
            g.mint_token_onto_battlefield(food.clone(), 1, false, &mut ev);
        }
        let harvest = g.add_card_to_hand(1, crate::catalog::second_harvest());
        assert_eq!(g.spell_token_estimate(harvest, 1), 250, "plain copies");
        g.add_card_to_battlefield(1, crate::catalog::academy_manufactor());
        assert_eq!(g.spell_token_estimate(harvest, 1), 750, "one of each");
        g.add_card_to_battlefield(1, crate::catalog::chatterfang_squirrel_general());
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        assert_eq!(g.spell_token_estimate(harvest, 1), cap, "plus that many Squirrels, capped");
        for _ in 0..4 {
            let f = g.add_card_to_battlefield(1, crate::catalog::forest());
            g.clear_sickness(f);
        }
        g.active_player_idx = 2;
        g.step = crate::game::types::TurnStep::End;
        g.priority.player_with_priority = 1;
        let mut bot = crate::server::bot::HeuristicBot::with_weights(crate::server::bot::EvalWeights::baseline());
        let action = bot.next_action(&g, 1).expect("an action");
        assert!(action.cast_card_id() != Some(harvest), "{action:?}");
    }

    /// CR 702.116a — a myriad attacker that copies a creature-token tripler
    /// compounds: the first copy is tripled by one Ojer Taq, the second by
    /// four (Auton Soldier as Ojer Taq minted 243 + 729 in one attack, 8-seat
    /// pod 31958 game 7). The attack gate priced myriad at 0.
    #[test]
    fn cr_702_116a_a_myriad_copy_of_a_tripler_compounds() {
        use crate::effect::{Effect, EventKind, EventScope, EventSpec, TriggeredAbility};
        let mut g = crate::game::multi_player_game(4);
        let mut def = crate::catalog::ojer_taq_deepest_foundation();
        def.triggered_abilities
            .push(TriggeredAbility { event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource), effect: Effect::Myriad });
        let ojer = g.add_card_to_battlefield(0, def);
        let (n, _, _) = g.attack_token_estimate(ojer);
        assert!(n >= 3 + 81, "two copies, the second under four triplers: {n}");
    }

    /// CR 702.116a / 603.6a — each myriad copy enters and fires the source's
    /// own "when this enters" mint: five Aang and Katara with myriad made 15
    /// copies, ~47 Allies each, past the board cap (7 seats 32301 game 654).
    #[test]
    fn cr_702_116a_a_myriad_copy_fires_its_own_entry_mint() {
        use crate::effect::{Effect, EventKind, EventScope, EventSpec, TriggeredAbility};
        let mut g = crate::game::multi_player_game(4);
        let mut def = crate::catalog::aang_and_katara();
        def.triggered_abilities
            .push(TriggeredAbility { event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource), effect: Effect::Myriad });
        let aang = g.add_card_to_battlefield(0, def);
        for _ in 0..10 {
            let b = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.battlefield_find_mut(b).unwrap().tapped = true;
        }
        let (n, _, _) = g.attack_token_estimate(aang);
        assert_eq!(n, 10 + 2 + 2 * 10, "its own X, two copies, and each copy's X on entry");
    }

    /// The attack gate prices an attacker's own "deals combat damage to a
    /// player" mint: Cadira under Doubling Season swung into a Worship seat
    /// each turn and tripled the tokens to 772 Rabbits (6 seats 32077 game 303).
    #[test]
    fn the_attack_gate_prices_a_combat_damage_mint() {
        let mut g = crate::game::multi_player_game(4);
        let cadira = g.add_card_to_battlefield(0, crate::catalog::cadira_caller_of_the_small());
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        let food = crabomination_base::tokens::token_card_arc(&crabomination_base::tokens::food_token());
        let mut ev = Vec::new();
        for _ in 0..100 {
            g.mint_token_onto_battlefield(food.clone(), 0, false, &mut ev);
        }
        let (n, _, _) = g.attack_token_estimate(cadira);
        assert_eq!(n, 200, "a Rabbit per token, doubled");
    }

    /// CR 603.2 / 603.6a — a minted token's entry fan-out is priced: each
    /// Utvara Hellkite Dragon also fires every Ganax's Treasure, 190 attack
    /// triggers ~1,140 permanents (fuzzed 5 seats 32363 game 192). Bug fix.
    #[test]
    fn a_minted_tokens_entry_fan_out_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::utvara_hellkite());
        let dragon = g.add_card_to_battlefield(0, crate::catalog::utvara_hellkite());
        let treasure = crabomination_base::tokens::token_card_arc(&crabomination_base::tokens::treasure_token());
        let mut ev = Vec::new();
        for _ in 0..60 {
            g.mint_token_onto_battlefield(treasure.clone(), 0, false, &mut ev);
        }
        let (bare, _, _) = g.attack_token_estimate(dragon);
        assert_eq!(bare, 2, "a Dragon from each Utvara");
        for _ in 0..3 {
            g.add_card_to_battlefield(0, crate::catalog::ganax_astral_hunter());
        }
        let (n, _, _) = g.attack_token_estimate(dragon);
        assert_eq!(n, 2 * (1 + 3), "each Dragon also mints three Treasures");
    }

    /// CR 510.2 / 603.2 — an Equipment's granted "create that many" combat
    /// damage mint is priced on any board at the attacker's power, once per
    /// damage step: The Reaver Cleaver on a 108-power double striker went 47
    /// -> 263 -> the cap in one combat (7 seats 32364 game 1358). Bug fix.
    #[test]
    fn a_granted_damage_scaled_mint_is_priced_at_the_power() {
        let mut g = crate::game::multi_player_game(4);
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        assert_eq!(g.attack_token_estimate(bears).0, 0);
        let cleaver = g.add_card_to_battlefield(0, crate::catalog::the_reaver_cleaver());
        g.battlefield_find_mut(cleaver).unwrap().attached_to = Some(bears);
        assert_eq!(g.attack_token_estimate(bears).0, 3, "2/2 +1/+1: three Treasures, player or planeswalker");
        let ace = g.add_card_to_battlefield(0, crate::catalog::fencing_ace());
        g.battlefield_find_mut(cleaver).unwrap().attached_to = Some(ace);
        assert_eq!(g.attack_token_estimate(ace).0, 4, "a 2/2 double striker: two damage steps");
        let tool = g.add_card_to_battlefield(0, crate::catalog::adaptive_omnitool());
        g.battlefield_find_mut(tool).unwrap().attached_to = Some(ace);
        // 2/2 + Omnitool's two artifacts = 4: four Treasures, then 4 + 4.
        assert_eq!(g.attack_token_estimate(ace).0, 4 + 8, "the second step reads the first's Treasures");
    }

    /// "A token for each excess damage" is priced at the damage before it:
    /// Windswift Slice off a 2,203-power Priest of Titania under Doubling
    /// Season made 979 Elf Warriors (5 seats 32111 game 2347).
    #[test]
    fn an_excess_damage_mint_is_priced_at_the_damage() {
        let mut g = crate::game::multi_player_game(4);
        let big = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        let victim = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(big).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 498);
        let slice = g.add_card_to_hand(0, crate::catalog::windswift_slice());
        let targets = [crate::game::Target::Permanent(big), crate::game::Target::Permanent(victim)];
        assert_eq!(g.spell_token_estimate_cast(slice, 0, &targets, 0), 1_000, "500 damage, doubled");
    }

    /// CR 603.2d — a death-copy of a token multiplier compounds over a
    /// Drivnod's extra fires: Ratadrabik on a dying Ojer Taq under three
    /// Drivnods made 2, 18, then 987 Ojer Taqs (7 seats 32096 game 914). The
    /// second fire reads the first's copies.
    #[test]
    fn cr_603_2d_a_death_copy_of_a_tripler_compounds_over_drivnod() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::ratadrabik_of_urborg());
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        assert_eq!(g.sacrifice_token_estimate(0, ojer), 3, "another legendary creature's death is copied, tripled");
        g.add_card_to_battlefield(0, crate::catalog::drivnod_carnage_dominus());
        assert_eq!(g.sacrifice_token_estimate(0, ojer), crate::recommend::MAX_BATTLEFIELD as i64 + 1);
    }

    /// A minter whose own entry trigger blinks it re-prices its own entry:
    /// the estimate nests a bounded depth instead of overflowing the stack
    /// (7 seats 32755 game 374). Each nesting adds its one token.
    #[test]
    fn a_self_blinking_minter_prices_a_bounded_reentry() {
        use crate::effect::{Effect, PlayerRef, Selector};
        let mut g = crate::game::multi_player_game(4);
        let mut def = crate::catalog::grizzly_bears();
        def.triggered_abilities.push(crate::card::TriggeredAbility {
            event: crate::effect::EventSpec::new(
                crate::card::EventKind::EntersBattlefield,
                crate::card::EventScope::SelfSource,
            ),
            effect: Effect::Seq(vec![
                Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
                },
                Effect::ExileAndReturnToOwner { what: Selector::This },
            ]),
        });
        let id = g.add_card_to_battlefield(0, def);
        let card = g.battlefield_find(id).unwrap().clone();
        assert_eq!(g.entering_mint_estimate(&card, 0, 0), i64::from(super::ENTERING_MINT_MAX_NEST));
    }

    /// CR 701.36 — a recurring populate whose only picks are runaway
    /// doublers is board-bound at the cast: Growing Ranks over two Exalted
    /// Sunborn tokens grew them to 983 (6 seats 32111 game 1349).
    #[test]
    fn cr_701_36_a_recurring_populate_of_runaway_doublers_is_board_bound() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        let ranks = g.add_card_to_hand(0, crate::catalog::growing_ranks());
        let card = g.find_card_anywhere(ranks).unwrap().clone();
        assert_eq!(g.entering_mint_estimate(&card, 0, 0), 0, "no creature token to populate");
        let mut ev = Vec::new();
        for _ in 0..2 {
            g.mint_token_onto_battlefield(crate::catalog::exalted_sunborn(), 0, false, &mut ev);
        }
        assert_eq!(g.entering_mint_estimate(&card, 0, 0), crate::recommend::MAX_BATTLEFIELD as i64 + 1);
    }

    /// CR 603.6a — a mass return's ETB mints read each other: Raise the Past
    /// returned 29 Hare Apparents under Delney + Panharmonicon, 924 Rabbits
    /// (8 seats 32111 game 2793). Five Hares see four others each.
    #[test]
    fn cr_603_6a_a_mass_return_prices_its_etb_mints_together() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..5 {
            g.add_card_to_graveyard(0, crate::catalog::hare_apparent());
        }
        let raise = g.add_card_to_hand(0, crate::catalog::raise_the_past());
        assert_eq!(g.spell_token_estimate(raise, 0), 20);
    }

    /// CR 603.6a — Ascend from Avernus returns every creature card with mana
    /// value X or less at once, priced like Raise the Past: 28 Hare Apparents
    /// beside Delney board-capped a pod in one resolution (5 seats 32293 game
    /// 1007). X below the Hares' mana value returns none.
    #[test]
    fn cr_603_6a_ascend_from_avernus_prices_its_etb_mints_together() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..5 {
            g.add_card_to_graveyard(0, crate::catalog::hare_apparent());
        }
        let ascend = g.add_card_to_hand(0, crate::catalog::ascend_from_avernus());
        assert_eq!(g.spell_token_estimate_cast(ascend, 0, &[], 2), 20);
        assert_eq!(g.spell_token_estimate_cast(ascend, 0, &[], 1), 0);
    }

    /// CR 603.6a — a flicker's return fires each card's ETB mint: Eerie
    /// Interlude on Hare Apparents read 0 and capped a board (7 seats 32323
    /// game 1248). Each of five returning Hares counts the four others.
    #[test]
    fn cr_603_6a_a_flicker_prices_its_returning_etb_mints() {
        use crate::game::Target;
        let mut g = crate::game::multi_player_game(4);
        let hares: Vec<Target> = (0..5).map(|_| Target::Permanent(g.add_card_to_battlefield(0, crate::catalog::hare_apparent()))).collect();
        let token = g.add_card_to_battlefield(0, crate::catalog::hare_apparent());
        g.battlefield_find_mut(token).unwrap().is_token = true;
        let eerie = g.add_card_to_hand(0, crate::catalog::eerie_interlude());
        assert_eq!(g.spell_token_estimate_cast(eerie, 0, &hares, 0), 5 * 5);
        assert_eq!(g.spell_token_estimate_cast(eerie, 0, &[Target::Permanent(token)], 0), 0, "a token doesn't return");
        assert_eq!(g.spell_token_estimate_cast(eerie, 0, &[], 0), 0);
    }

    /// CR 707.10 — two Sixth Doctors copy a cast Adrix and Nev, three more
    /// doublings: past the ceiling the cast is held (7 seats 32120 game 632).
    #[test]
    fn a_doubler_cast_under_spell_copiers_is_priced_as_a_runaway() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..7 {
            g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        }
        let adrix = g.add_card_to_hand(0, crate::catalog::adrix_and_nev_twincasters());
        assert!(g.spell_token_estimate(adrix, 0) <= crate::recommend::MAX_BATTLEFIELD as i64, "no copier");
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
        }
        assert_eq!(g.cast_copy_estimate(0, g.find_card_anywhere(adrix).unwrap()), 2);
        assert!(g.spell_token_estimate(adrix, 0) > crate::recommend::MAX_BATTLEFIELD as i64);
    }

    /// CR 603.10a — removing an opponent's creature fires its controller's
    /// leave mints: a copied Noxious Gearhulk killed a ~470-counter Ouroboroid
    /// into The Ooze (8 seats 32150 game 457). Read only near the board gate.
    #[test]
    fn a_removal_into_an_opponents_leave_mint_runs_away_near_the_gate() {
        use crate::effect::{Effect, Selector};
        let mut g = crate::game::multi_player_game(4);
        let bear = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 400);
        g.add_card_to_battlefield(1, crate::catalog::the_ooze());
        let kill = Effect::Destroy { what: Selector::Target(0) };
        let t = crate::game::Target::Permanent(bear);
        assert!(!g.removal_mint_runs_away(&kill, &t), "400 Mutagens fit an empty board");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 300 {
            g.add_card_to_battlefield(2, crate::catalog::forest());
        }
        assert!(g.removal_mint_runs_away(&kill, &t));
        let pump = Effect::PumpPT { what: Selector::Target(0), power: crate::effect::Value::ONE, toughness: crate::effect::Value::ONE, duration: crate::effect::Duration::EndOfTurn };
        assert!(!g.removal_mint_runs_away(&pump, &t), "a pump removes nothing");
    }

    /// CR 603.2d — Isshin fires Rabble Rousing's "whenever you attack" again,
    /// and the attack gate prices both fires (a doubled Rabble Rousing copy
    /// put 8 fires priced as 6 past the board, 6 seats 32211 game 3946).
    #[test]
    fn a_doubled_you_attack_mint_is_priced_per_fire() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::rabble_rousing());
        assert_eq!(g.you_attack_token_estimate(0, 3), 3);
        g.add_card_to_battlefield(0, crate::catalog::isshin_two_heavens_as_one());
        assert_eq!(g.you_attack_token_estimate(0, 3), 6);
    }

    /// CR 603.10a — Nadier, Agent of the Duskenel's "when this leaves" mint
    /// counts its power, so its leave is priced and +1/+1 counters on it are
    /// held near the gate: Death's Presence and Reyhan fed it to ~480 power,
    /// 960 Elf Warriors under Doubling Season (6 seats 32183 game 587).
    #[test]
    fn counters_on_a_power_counting_leave_minter_run_away_near_the_gate() {
        use crate::effect::{Effect, Selector, Value};
        let mut g = crate::game::multi_player_game(4);
        let nadier = g.add_card_to_battlefield(0, crate::catalog::nadier_agent_of_the_duskenel());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.battlefield_find_mut(nadier).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 97);
        assert_eq!(g.sacrifice_token_estimate(0, nadier), 200, "100 power, doubled");
        let grow = Effect::AddCounter { what: Selector::Target(0), kind: crate::card::CounterType::PlusOnePlusOne, amount: Value::Const(100) };
        let ctx = EffectContext::for_trigger(bear, 0, None, 0);
        let (on_nadier, on_bear) = (crate::game::Target::Permanent(nadier), crate::game::Target::Permanent(bear));
        assert!(!g.counter_mint_runs_away(&grow, &ctx, &on_nadier), "600 Elves fit an empty board");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 500 {
            g.add_card_to_battlefield(2, crate::catalog::forest());
        }
        assert!(g.counter_mint_runs_away(&grow, &ctx, &on_nadier));
        assert!(!g.counter_mint_runs_away(&grow, &ctx, &on_bear), "a Bear mints nothing");
    }

    /// CR 603.10a — counters on any creature under The Ooze grow the Mutagens
    /// its leave makes: Mutagen sacrifices into Mutagen Man under Doubling
    /// Season + Primal Vigor, then an opponent's exile, 984 Mutagens (4 seats
    /// 32244 game 2603).
    #[test]
    fn counters_on_a_creature_under_the_ooze_run_away_near_the_gate() {
        use crate::effect::{Effect, Selector, Value};
        let mut g = crate::game::multi_player_game(4);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.battlefield_find_mut(bear).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 50);
        let grow = Effect::AddCounter { what: Selector::Target(0), kind: crate::card::CounterType::PlusOnePlusOne, amount: Value::Const(50) };
        let ctx = EffectContext::for_trigger(bear, 0, None, 0);
        let on_bear = crate::game::Target::Permanent(bear);
        assert!(!g.counter_mint_runs_away(&grow, &ctx, &on_bear), "no Ooze");
        g.add_card_to_battlefield(0, crate::catalog::the_ooze());
        assert!(!g.counter_mint_runs_away(&grow, &ctx, &on_bear), "300 Mutagens fit an empty board");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 200 {
            g.add_card_to_battlefield(2, crate::catalog::forest());
        }
        assert!(g.counter_mint_runs_away(&grow, &ctx, &on_bear));
    }

    /// CR 603.10a — a dying creature leaves the battlefield, so The Ooze's
    /// Mutagen per counter is its death mint (980 off one Ozolith-fed creature
    /// under Doubling Season, 8 seats 32136 game 1533).
    #[test]
    fn a_dying_creatures_leave_mint_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 10);
        assert_eq!(g.sacrifice_token_estimate(0, bear), 0);
        g.add_card_to_battlefield(0, crate::catalog::the_ooze());
        assert_eq!(g.sacrifice_token_estimate(0, bear), 10, "a Mutagen per counter");
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        assert_eq!(g.sacrifice_token_estimate(0, bear), 20);
    }

    /// Hornbeetle's end-step Insects are priced at each cast whose Defiler of
    /// Vigor trigger puts counters on every creature, Hardened Scales adding
    /// one each (6 seats 32121 game 1258: 948 Insects).
    #[test]
    fn a_cast_prices_the_end_step_mint_of_the_counters_it_puts() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::defiler_of_vigor());
        g.add_card_to_battlefield(0, crate::catalog::hardened_scales());
        for _ in 0..40 {
            g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        }
        assert_eq!(g.cast_counter_mint_estimate(0), 0, "no end-step minter");
        g.add_card_to_battlefield(0, crate::catalog::iridescent_hornbeetle());
        assert_eq!(g.cast_counter_mint_estimate(0), 42 * 2);
        let elf = g.add_card_to_hand(0, crate::catalog::llanowar_elves());
        assert!(g.spell_token_estimate(elf, 0) >= 84);
        // A counter doubler doubles the share (The Earth Crystal: 6 seats
        // 32151 game 228, 976 Insects under Innkeeper's Talent and Ozolith).
        g.add_card_to_battlefield(0, crate::catalog::the_earth_crystal());
        assert_eq!(g.cast_counter_mint_estimate(0), 42 * 4);
    }

    /// A permanent's own end-step mint is priced at the cast: Thalisse cast
    /// after a Rabble Rousing swing echoed that turn's tokens (7 seats 32111
    /// game 1061).
    #[test]
    fn a_permanents_end_step_mint_is_priced_at_the_cast() {
        let mut g = crate::game::multi_player_game(4);
        g.players[0].tokens_created_this_turn = 300;
        let thalisse = g.add_card_to_hand(0, crate::catalog::thalisse_reverent_medium());
        assert_eq!(g.spell_token_estimate(thalisse, 0), 300);
    }

    /// CR 702.116a — a granted myriad mints too: Legion Loyalty's on 963
    /// Soldiers under Anointed Procession was priced at 0 and the swing ran
    /// to the board cap (6 seats 32104 game 2741). Two other opponents, each
    /// copy doubled: 4 per attacker.
    #[test]
    fn cr_702_116a_a_granted_myriad_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::anointed_procession());
        let bears: Vec<_> = (0..60).map(|_| g.add_card_to_battlefield(0, crate::catalog::grizzly_bears())).collect();
        assert_eq!(g.attack_token_estimate(bears[0]).0, 0, "no myriad");
        g.add_card_to_battlefield(0, crate::catalog::legion_loyalty());
        assert_eq!(g.attack_token_estimate(bears[0]).0, 4);
    }

    /// A random graveyard copy that can hit a runaway multiplier is
    /// board-bound: Sin, Spira's Punishment drew Parallel Lives on attack and
    /// made 943 Arcane Signets (8 seats 32113 game 1217).
    #[test]
    fn a_random_graveyard_copy_of_a_multiplier_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        let sin = g.add_card_to_battlefield(0, crate::catalog::sin_spiras_punishment());
        g.add_card_to_graveyard(0, crate::catalog::forest());
        assert_eq!(g.attack_token_estimate(sin).0, 1, "one token");
        for _ in 0..4 {
            g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        }
        g.add_card_to_graveyard(0, crate::catalog::parallel_lives());
        assert_eq!(g.attack_token_estimate(sin).0, crate::recommend::MAX_BATTLEFIELD as i64 + 1);
    }

    /// CR 705.1 / 603.2d — Krark, the Thumbless's cast flip feeds Tavern
    /// Scoundrel's won-flip Treasures once a fire, and Harmonic Prodigy fires
    /// the Wizard's trigger again (4 seats 32355 game 1981: 949 Treasures).
    #[test]
    fn a_coin_flip_cast_trigger_prices_the_won_flip_mints() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::krark_the_thumbless());
        assert_eq!(g.you_cast_token_estimate(0), 0);
        g.add_card_to_battlefield(0, crate::catalog::tavern_scoundrel());
        assert_eq!(g.you_cast_token_estimate(0), 2);
        g.add_card_to_battlefield(0, crate::catalog::harmonic_prodigy());
        assert_eq!(g.you_cast_token_estimate(0), 4, "Krark fires twice");
    }

    /// CR 111.1 — Sin repeats on a land card, and each land copy fires the
    /// seat's landfall mints: under Doubling Season a Forest is two land
    /// tokens, each two Tireless Provisioner tokens (8 seats 32351 game 2277:
    /// 938 Foods in one attack).
    #[test]
    fn a_random_graveyard_land_copy_prices_its_landfall() {
        let mut g = crate::game::multi_player_game(4);
        let sin = g.add_card_to_battlefield(0, crate::catalog::sin_spiras_punishment());
        g.add_card_to_battlefield(0, crate::catalog::tireless_provisioner());
        g.add_card_to_graveyard(0, crate::catalog::forest());
        assert_eq!(g.attack_token_estimate(sin).0, 2, "a Forest and its Food");
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        assert_eq!(g.attack_token_estimate(sin).0, 6, "two Forests, two Foods each");
    }

    /// A free "sacrifice any number" run stops where the sacrifices' own
    /// mint triggers would pass the board gate: Campsite Cuisine gave up 232
    /// Foods under Nuka-Cola, Doubling Season and Peregrin Took (7 seats 31974
    /// game 147).
    /// CR 707.10f — a copied permanent spell's entering mint is priced per
    /// copy: The Sixth Doctor's copy of Vrestin, Menoptra Leader for X 10
    /// under six Elspeth, Storm Slayers read 640 of 1,280 Alien Insects
    /// (5 seats 32160 game 899, board cap). Bug fix.
    #[test]
    fn a_copied_permanent_spell_prices_each_copys_entering_mint() {
        let mut g = crate::game::multi_player_game(2);
        for _ in 0..6 {
            g.add_card_to_battlefield(0, crate::catalog::elspeth_storm_slayer());
        }
        let vrestin = g.add_card_to_hand(0, crate::catalog::vrestin_menoptra_leader());
        assert_eq!(g.spell_token_estimate_cast(vrestin, 0, &[], 10), 640);
        g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
        assert_eq!(g.spell_token_estimate_cast(vrestin, 0, &[], 10), 1280);
    }

    /// Bug fix (7 seats 32222 game 60), CR 715.3a: a token copy of a Saga is
    /// priced with the chapters it will read. Romana II on a City of Death
    /// token under two Adrix and Nev: 4 copies, each 4 Treasures + 5 x 4 copies.
    #[test]
    fn a_token_copy_of_a_saga_prices_its_chapters() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        }
        let city = g.add_card_to_battlefield(0, crate::catalog::city_of_death());
        g.battlefield_find_mut(city).unwrap().is_token = true;
        let romana = crate::catalog::romana_ii();
        let mut ctx = EffectContext::for_spell(0, None, 0, 0);
        ctx.targets = vec![crate::game::Target::Permanent(city)];
        assert_eq!(g.effect_token_estimate(&romana.activated_abilities[0].effect, &ctx), 4 + 4 * 24);
    }

    /// CR 614.13 — a copy of a creature tripler is a creature token, and every
    /// copy counts toward the ceiling: kicked Rite of Replication's five copies
    /// of Ojer Taq under Sakashima were fifteen triplers (5 seats 32167 game
    /// 1299, board cap). Bug fix.
    #[test]
    fn a_mass_copy_of_a_tripler_is_priced_past_the_ceiling() {
        let mut g = crate::game::multi_player_game(2);
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        let rite = crate::catalog::rite_of_replication();
        let crate::effect::Effect::If { then: kicked, else_: plain, .. } = &rite.effect else { panic!("{:?}", rite.effect) };
        let mut ctx = EffectContext::for_spell(0, None, 0, 0);
        ctx.targets = vec![crate::game::Target::Permanent(ojer)];
        assert_eq!(g.effect_token_estimate(plain, &ctx), 3, "one copy, tripled: 2 + 3 x 2 doublings fit");
        assert!(g.effect_token_estimate(kicked, &ctx) > crate::recommend::MAX_BATTLEFIELD as i64);
        // The cast gate walks the kicker split too (it priced an `If` at 0).
        let card = g.add_card_to_hand(0, rite.clone());
        let at_ojer = [crate::game::Target::Permanent(ojer)];
        assert!(g.spell_token_estimate_cast(card, 0, &at_ojer, 0) > crate::recommend::MAX_BATTLEFIELD as i64);
        // Under two Ojer Taqs one copy is nine triplers (it read as one).
        g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        assert!(g.token_copy_is_runaway_doubler(0, ojer));
    }

    /// CR 614.13 — Ocelot Pride copies the new Ojer Taq tokens at end step,
    /// so a copy that fits alone runs away beside a token copier (Irenicus's
    /// Vile Duplication under five Prides made 910 Ojer Taqs, 4 seats 32211
    /// game 2535).
    #[test]
    fn a_tripler_copy_beside_a_token_copier_is_a_runaway() {
        let mut g = crate::game::multi_player_game(2);
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        assert!(!g.token_copy_is_runaway_doubler(0, ojer), "2 + 3 x 2 doublings fit");
        g.add_card_to_battlefield(0, crate::catalog::ocelot_pride());
        assert!(g.token_copy_is_runaway_doubler(0, ojer));
    }

    /// CR 614.13 — a token another player creates is doubled by THEIR
    /// doublers: Rapid Hybridization on one of ten Exalted Sunborns was priced
    /// as one Frog Lizard under the caster's empty board and handed its
    /// controller 512+ (5 seats 32164 game 2712, board cap). Bug fix.
    #[test]
    fn a_token_for_another_player_is_priced_under_their_doublers() {
        let mut g = crate::game::multi_player_game(2);
        let sunborns: Vec<_> = (0..10).map(|_| g.add_card_to_battlefield(1, crate::catalog::exalted_sunborn())).collect();
        let spell = g.add_card_to_hand(0, crate::catalog::rapid_hybridization());
        let made = g.spell_token_estimate_cast(spell, 0, &[crate::game::Target::Permanent(sunborns[0])], 0);
        assert!(made >= 512, "{made}");
    }

    /// CR 603.2 — a token mint is priced with the end-step echo of "tokens you
    /// created this turn": Deploy to the Front's Soldiers under Thalisse,
    /// Reverent Medium came back as as many Spirits and the board passed its
    /// bound (8 seats 32774 game 1625).
    #[test]
    fn a_token_mint_counts_thalisses_end_step_echo() {
        let price = |thalisse: bool| {
            let mut g = crate::game::multi_player_game(2);
            for _ in 0..60 {
                g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            }
            if thalisse {
                g.add_card_to_battlefield(0, crate::catalog::thalisse_reverent_medium());
            }
            let deploy = g.add_card_to_hand(0, crate::catalog::deploy_to_the_front());
            g.spell_token_estimate(deploy, 0)
        };
        let (bare, echoed) = (price(false), price(true));
        assert!(bare >= 60, "{bare}");
        assert!(echoed >= 2 * bare, "{bare} -> {echoed}");
    }

    /// "Return all land cards from your graveyard to the battlefield" counts
    /// the lands it returns: Splendid Reclamation was priced at 0 entries,
    /// and 13 lands under 399 Scute Swarms and Ancient Greenwarden stacked
    /// 4,050 copies (7 seats, audit seed 3219772). Bug fix.
    #[test]
    fn a_mass_land_return_prices_its_landfall_fan_out() {
        let mut g = crate::game::multi_player_game(2);
        for _ in 0..7 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        for _ in 0..300 {
            g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        for _ in 0..5 {
            g.add_card_to_graveyard(0, crate::catalog::forest());
        }
        let reclamation = g.add_card_to_hand(0, crate::catalog::splendid_reclamation());
        assert!(g.spell_token_estimate(reclamation, 0) >= 5 * 300, "{}", g.spell_token_estimate(reclamation, 0));
    }

    /// CR 111.1 — land tokens enter as lands: Awaken the Woods for X 14 under
    /// 830 Scute Swarms stacked 4,096 copies, its Dryads priced as tokens only
    /// (6 seats 32194 game 1176). Bug fix.
    #[test]
    fn land_tokens_price_their_landfall_fan_out() {
        let mut g = crate::game::multi_player_game(2);
        for _ in 0..7 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        for _ in 0..300 {
            g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        let woods = g.add_card_to_hand(0, crate::catalog::awaken_the_woods());
        assert!(g.spell_token_estimate_cast(woods, 0, &[], 3) >= 3 * 300, "{}", g.spell_token_estimate_cast(woods, 0, &[], 3));
    }

    /// CR 707.2 / 111.1 — a token copy of a land enters as a land: Second
    /// Harvest copied twelve Forest Dryads under Parallel Lives beside 448
    /// Scute Swarms, 4,096 copies (6 seats 32250 game 713). Bug fix.
    #[test]
    fn token_copies_of_lands_price_their_landfall_fan_out() {
        let mut g = crate::game::multi_player_game(2);
        for _ in 0..7 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        for _ in 0..300 {
            g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        let harvest = g.add_card_to_hand(0, crate::catalog::second_harvest());
        let bare = g.spell_token_estimate_cast(harvest, 0, &[], 0);
        for _ in 0..3 {
            let dryad = g.add_card_to_battlefield(0, crate::catalog::dryad_arbor());
            g.battlefield_find_mut(dryad).unwrap().is_token = true;
        }
        let with = g.spell_token_estimate_cast(harvest, 0, &[], 0);
        assert!(with >= bare + 3 * 300, "{bare} -> {with}");
    }

    #[test]
    fn a_free_sacrifice_run_stops_at_the_board_gate() {
        use crate::card::{ArtifactSubtype, SelectionRequirement as R};
        use crate::effect::{Effect, PlayerRef};
        let mut g = crate::game::multi_player_game(2);
        let ctx = EffectContext::for_spell(0, None, 0, 0);
        let mut ev = Vec::new();
        let food = std::sync::Arc::new(crabomination_base::tokens::food_token());
        g.run_effect(&Effect::CreateToken { who: PlayerRef::You, count: Value::Const(500), definition: food }, &ctx, &mut ev)
            .expect("Foods");
        g.add_card_to_battlefield(0, crate::catalog::nuka_cola_vending_machine());
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.add_card_to_battlefield(0, crate::catalog::peregrin_took());
        let board = g.battlefield.len() as i64;
        let sac = Effect::SacrificeAnyNumber {
            who: PlayerRef::You,
            filter: R::HasArtifactSubtype(ArtifactSubtype::Food),
            per_each: Box::new(Effect::Noop),
        };
        // A prompting seat parks on the ask; its hint is the free run.
        g.players[0].wants_ui = true;
        g.run_effect(&sac, &ctx, &mut ev).expect("sacrifice");
        let free = match g.suspend_signal.as_ref().map(|s| &s.0) {
            Some(crate::decision::Decision::ChooseCards { value: crate::decision::PickValue::Free(n), .. }) => i64::from(*n),
            other => panic!("{other:?}"),
        };
        assert!(free > 0, "a free sacrifice still happens");
        // Each Food: a doubled Treasure and Peregrin's doubled Food.
        assert!(board + 4 * free <= crate::recommend::BOARD_GATE as i64, "{free} free");
    }

    /// The free run is priced per victim, not by the first: Nyssa of Traken's
    /// run led with Treasures (no mint) into Foods under Nuka-Cola and an
    /// Academy Manufactor (5 seats 32024 game 243: 1,010 permanents). An
    /// artifact creature's sacrifice is a death too (Nick Valentine).
    #[test]
    fn a_free_sacrifice_run_prices_every_victim_not_the_first() {
        use crate::card::SelectionRequirement as R;
        use crate::effect::{Effect, PlayerRef};
        let mut g = crate::game::multi_player_game(2);
        let ctx = EffectContext::for_spell(0, None, 0, 0);
        let mut ev = Vec::new();
        for def in [crabomination_base::tokens::treasure_token(), crabomination_base::tokens::food_token()] {
            let def = std::sync::Arc::new(def);
            g.run_effect(&Effect::CreateToken { who: PlayerRef::You, count: Value::Const(300), definition: def }, &ctx, &mut ev)
                .expect("tokens");
        }
        g.add_card_to_battlefield(0, crate::catalog::nuka_cola_vending_machine());
        g.add_card_to_battlefield(0, crate::catalog::academy_manufactor());
        let board = g.battlefield.len() as i64;
        let sac = Effect::SacrificeAnyNumber { who: PlayerRef::You, filter: R::Artifact, per_each: Box::new(Effect::Noop) };
        g.players[0].wants_ui = true;
        g.run_effect(&sac, &ctx, &mut ev).expect("sacrifice");
        let free = match g.suspend_signal.as_ref().map(|s| &s.0) {
            Some(crate::decision::Decision::ChooseCards { value: crate::decision::PickValue::Free(n), .. }) => i64::from(*n),
            other => panic!("{other:?}"),
        };
        assert!(free >= 300, "every Treasure is free: {free}");
        // Each Food: a Treasure that Manufactor makes one of each.
        assert!(board + 3 * (free - 300) <= crate::recommend::BOARD_GATE as i64, "{free} free");
        g.add_card_to_battlefield(0, crate::catalog::nick_valentine_private_eye());
        let thopter = g.add_card_to_battlefield(0, crate::catalog::ornithopter());
        assert!(g.sacrifice_token_estimate(0, thopter) > 0, "Nick Valentine investigates");
    }

    /// CR 707.10f — a copy of a permanent spell becomes a token, so "copy
    /// target spell" at a creature spell is a creature-token mint under the
    /// caster's multipliers; See Double copying Ojer Taq under Mondrak made
    /// 996 Ojers (audit 31959 5 seats seed 3199380) while the gate priced it 0.
    #[test]
    fn cr_707_10f_a_copy_of_a_permanent_spell_is_priced_as_a_token() {
        use crate::game::{GameAction, Target};
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let ojer = g.add_card_to_hand(0, crate::catalog::ojer_taq_deepest_foundation());
        g.players[0].mana_pool.add(crate::mana::Color::White, 7);
        g.perform_action(GameAction::CastSpell { card_id: ojer, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("Ojer Taq");
        let see = g.add_card_to_hand(0, crate::catalog::see_double());
        let on = [Target::Permanent(ojer)];
        assert_eq!(g.spell_token_estimate_cast(see, 0, &on, 0), 2, "one copy, doubled");
        g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        assert_eq!(g.spell_token_estimate_cast(see, 0, &on, 0), 6, "and tripled by the Ojer out");
    }

    /// CR 614.13 — a copy of a token multiplier that leaves ten doublings is a
    /// runaway: every later mint outgrows the board. Mirage Mockery copying
    /// a third Mondrak made eleven and Council of Reeds' next combat 2,048
    /// copies (3 seats 32092 game 890).
    #[test]
    fn cr_614_13_a_copy_that_leaves_ten_doublings_is_board_bound() {
        use crate::game::Target;
        let mut g = crate::game::multi_player_game(3);
        let mondrak = g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let fated = g.add_card_to_hand(0, crate::catalog::fated_infatuation());
        let on = [Target::Permanent(mondrak)];
        assert_eq!(g.spell_token_estimate_cast(fated, 0, &on, 0), 2, "one doubling to three");
        g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let cap = crate::recommend::MAX_BATTLEFIELD as i64 + 1;
        assert_eq!(g.spell_token_estimate_cast(fated, 0, &on, 0), cap, "three doublings to eleven");
    }

    /// A player-targeting ETB mint prices its largest pick: Ferrafor counts
    /// the counters among the creatures of the seat with the most (4 seats
    /// 32094 game 1364: 989 Saprolings under Ojer Taq).
    #[test]
    fn a_player_targeting_mint_is_priced_at_its_largest_pick() {
        let mut g = crate::game::multi_player_game(4);
        let bears = g.add_card_to_battlefield(2, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(bears).expect("bears").add_counters(crate::card::CounterType::PlusOnePlusOne, 40);
        let yew = g.add_card_to_hand(0, crate::catalog::ferrafor_young_yew());
        assert_eq!(g.spell_token_estimate(yew, 0), 40);
    }

    /// Inkshield prices a mint per point of power attacking its caster (8
    /// seats 32094 game 1889: 932 Inklings).
    #[test]
    fn inkshield_is_priced_at_the_power_attacking_its_caster() {
        use crate::game::types::{Attack, AttackTarget};
        let mut g = crate::game::multi_player_game(3);
        let shield = g.add_card_to_hand(0, crate::catalog::inkshield());
        assert_eq!(g.spell_token_estimate(shield, 0), 0, "nothing attacking");
        let bears = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let other = g.add_card_to_battlefield(2, crate::catalog::serra_angel());
        g.attacking = vec![
            Attack { attacker: bears, target: AttackTarget::Player(0) },
            Attack { attacker: other, target: AttackTarget::Player(1) },
        ];
        assert_eq!(g.spell_token_estimate(shield, 0), 2, "only the Bears swing at the caster");
    }

    /// CR 701.14a — a fight deals each fighter the other's power, so a Sekki /
    /// Hornet Nest fighter mints that many under its controller's doublers;
    /// Prizefight on Sekki vs a 113-power Mutagen Man made 904 Spirits (8 seats
    /// 32062 game 171, `--a dflt`) while the gate priced one Treasure.
    #[test]
    fn cr_701_14a_a_fight_is_priced_by_what_its_damage_mints() {
        use crate::game::Target;
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        let sekki = g.add_card_to_battlefield(0, crate::catalog::sekki_seasons_guide());
        let big = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(big).expect("bears").add_counters(crate::card::CounterType::PlusOnePlusOne, 10);
        let fight = g.add_card_to_hand(0, crate::catalog::prizefight());
        let on = [Target::Permanent(sekki), Target::Permanent(big)];
        // 12 Spirits and the Treasure, each doubled.
        assert_eq!(g.spell_token_estimate_cast(fight, 0, &on, 0), 26);
        let nest = g.add_card_to_battlefield(1, crate::catalog::hornet_nest());
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let on = [Target::Permanent(bears), Target::Permanent(nest)];
        // Two Insects for the Nest's controller (no doubler), the Treasure doubled.
        assert_eq!(g.spell_token_estimate_cast(fight, 0, &on, 0), 4);
    }
}

/// CR 602.1 / 605.1a — an activated ability that isn't a mana ability, a keyword's (cycling) included.
fn has_nonmana_activated(d: &crate::card::CardDefinition) -> bool {
    d.has_keyword_activated_ability()
        || !d.loyalty_abilities.is_empty()
        || d.activated_abilities.iter().any(|a| !crate::game::actions::is_mana_ability_public(&a.effect))
}
