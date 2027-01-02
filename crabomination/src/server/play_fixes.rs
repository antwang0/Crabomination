//! The play fixes of 2026-12-23: what reading 600 FRA sealed games of the
//! client's bot turned up (`corpora/fra-sealed-2026-12-22/findings`, cited
//! as "finding 07.1"). Each is a bit of [`EvalWeights::play_fixes`], so one
//! build plays with and without it; `scripts/corpus.py mistakes` counts most
//! of them in any set of recorded games. Ladder suffix `-pf` (all of them),
//! `-pf<mask>`; `+pf:<names>` for a profile without suffixes.

use super::*;
use crate::card::{CardInstance, CounterType, Keyword};
use crate::effect::{Duration, Selector, Value};

/// 07.1: the search's menu offers a loyalty ability once, and once per X only
/// when its cost is an X. 67 % of the activations carried a meaningless X,
/// and its copies filled the eight arms.
pub const LOYALTY_X: u32 = 1 << 0;
/// 01.1: the uniform bot that plays the rollouts aims by [`RF_AIM`] and
/// [`RF_POLARITY`]. It sent a held removal at its own creature, so every line
/// that played on read badly and the seat passed (99 games in that state).
pub const ROLLOUT_AIM: u32 = 1 << 1;
/// 06.1, 07.3: until-end-of-turn boosts wait for blocks, and are not bought
/// after combat or for a creature that stays home; a simulated combat is
/// scored with them worn off (06.2).
pub const PUMP_HOLD: u32 = 1 << 2;
/// 08.1: "return a card from your graveyard" takes the best card castable
/// soon in a duel too, not the cheapest (38 of 39).
pub const GRAVE_PICK: u32 = 1 << 3;
/// 05.1, 05.2: no helpful Aura, counter or keyword for an opposing creature,
/// in any slot, at any step.
pub const GIFT: u32 = 1 << 4;
/// 03.1: an attack isn't a fair trade when a small deathtouch creature takes
/// a big one with it (47 of 59 such attackers died).
pub const TRADE_VALUE: u32 = 1 << 5;
/// 03.4, 04.1: sums of damage that would kill a player count the trample
/// excess when attacking, and toughness damage (Ghalta) when blocking.
pub const LETHAL_SUMS: u32 = 1 << 6;
/// 09.2, 04.1, 04.3: the search always looks at the all-out attack, the best
/// attack on a planeswalker and a block that survives; on a wide board no
/// creature is left out of the list.
pub const MENU_SLOTS: u32 = 1 << 7;
/// 06.4: a trick's first strike and +1/+1 counter count when it is judged.
pub const FIRST_STRIKE: u32 = 1 << 8;
/// 08.4: haste is worth the attack it buys this turn.
pub const HASTE: u32 = 1 << 9;
/// 08.3: a creature token is worth its body when something is sacrificed,
/// and a "may sacrifice" is taken only when the board after it is no worse.
pub const TOKENS: u32 = 1 << 10;
/// 08.2: surveil and scry keep a land the hand is waiting for, not five.
pub const SURVEIL: u32 = 1 << 11;
/// 06.3: flash creatures wait for the opponent's turn in the search's menu
/// too, unless entering now does something.
pub const FLASH: u32 = 1 << 12;
/// 02.1: a search that passes the second main phase plays its land first.
pub const LAND_DROP: u32 = 1 << 13;
/// 02.3: auto-tap spares the last source of a colour only for cards the
/// remaining lands could cast, hybrid costs included ([`RF_TAP_CASTABLE`]).
pub const AUTOTAP: u32 = 1 << 14;
/// 06.5: no removal on an attacker once combat damage is dealt.
pub const LATE_REMOVAL: u32 = 1 << 15;
/// ML_NOTES x65: "+1/-1 until end of turn" on its own source is a boost too,
/// for [`PUMP_HOLD`]. Undulating Witness bought it 119 times in 600 games,
/// never after blocks, where `lethal_pump` spends the same mana better.
pub const BOOST_DRAWBACK: u32 = 1 << 16;
/// ML_NOTES x65: a boost spell held past blocks isn't spent after combat for
/// its rider: "untap it" on an untapped creature (10 of 13), or one +1/+1
/// counter (20 casts). It keeps for the next fight: the counter casts read
/// -3.2 +- 2.2 against holding (x67b, 116 played out).
pub const RIDER_WAITS: u32 = 1 << 17;
/// `docs/AI_IMPROVEMENTS.md` row 52: the search's menu doesn't landcycle a
/// card the lands pay for, now or with the land in hand, unless a colour is
/// missing. In 600 games it did 32 times, and the alternatives won +10 +- 6
/// points more.
pub const KEEP_CYCLER: u32 = 1 << 18;

/// ML_NOTES x67: after blocks, an instant that boosts our whole side is cast
/// when the combat played out reads better with it than without. The rule
/// for tricks knows only the ones with a target, so with [`PUMP_HOLD`] a team
/// boost waited for a moment that never came.
pub const TEAM_TRICK: u32 = 1 << 19;
/// `docs/AI_IMPROVEMENTS.md` row 55: the search doesn't equip a creature with
/// what it already wears (CR 701.3b: nothing happens) unless a trigger of ours
/// hears it ([`targeting_pays`]), and stops at [`MAX_EQUIPS`] equips a turn and
/// at the Commander seats' forty casts and forty activations. It put a free
/// Warrior's Blades back on its wearer more than 38,000 times in one turn
/// (x69b, seed 7402 deck 5). Ladder `-nr`; the client's and the lobby's duels
/// have it ([`MctsConfig::with_repeat_guard`](super::super::MctsConfig::with_repeat_guard)).
pub const REPEATS: u32 = 1 << 20;

pub const NAMES: &[(&str, u32)] = &[
    ("loyalty", LOYALTY_X),
    ("rollout", ROLLOUT_AIM),
    ("pump", PUMP_HOLD),
    ("grave", GRAVE_PICK),
    ("gift", GIFT),
    ("trade", TRADE_VALUE),
    ("lethal", LETHAL_SUMS),
    ("slots", MENU_SLOTS),
    ("strike", FIRST_STRIKE),
    ("haste", HASTE),
    ("tokens", TOKENS),
    ("surveil", SURVEIL),
    ("flash", FLASH),
    ("land", LAND_DROP),
    ("autotap", AUTOTAP),
    ("late", LATE_REMOVAL),
    ("drawback", BOOST_DRAWBACK),
    ("rider", RIDER_WAITS),
    ("cycler", KEEP_CYCLER),
    ("team", TEAM_TRICK),
    ("repeats", REPEATS),
];
pub const ALL: u32 = (1 << 21) - 1;
/// What the client and the lobby play (ladder `-pf`): the first sixteen by
/// ML_NOTES "x63 gate", the two boost leaks by "x67", the landcycler by
/// "x73b".
pub const ADOPTED: u32 = (1 << 19) - 1;

/// `"pump,gift"` (or `"all"`, `"adopted"`, `"none"`) -> the mask.
pub fn mask(names: &str) -> Option<u32> {
    match names {
        "all" => Some(ALL),
        "adopted" => Some(ADOPTED),
        "none" => Some(0),
        _ => names.split(',').try_fold(0, |m, n| NAMES.iter().find(|(k, _)| *k == n).map(|(_, b)| m | b)),
    }
}

impl EvalWeights {
    /// `self` with these play fixes on.
    pub const fn with_play_fixes(self, mask: u32) -> Self {
        let tap = if mask & AUTOTAP != 0 { RF_TAP_CASTABLE } else { 0 };
        Self { play_fixes: mask, rating_fixes: self.rating_fixes & !RF_TAP_CASTABLE | tap, ..self }
    }

    pub(in crate::server) const fn fixes(&self, bit: u32) -> bool {
        self.play_fixes & bit != 0
    }
}

impl HeuristicBot {
    /// The uniform bot that plays `w`'s rollouts ([`ROLLOUT_AIM`]), with the
    /// rating fixes `more` on top (the search's own rollout switches).
    pub(in crate::server) fn rollout_player(w: &EvalWeights, more: u64) -> Self {
        let aim = if w.fixes(ROLLOUT_AIM) { RF_AIM | RF_POLARITY } else { 0 };
        Self::unscored_with(aim | more)
    }
}

// ── Repeats ────────────────────────────────────────────────────────────

/// Equips in one turn past which [`REPEATS`] stops them. In 1,200 recorded FRA
/// games no turn had more than four, repeats included (2027-01-02).
pub(in crate::server) const MAX_EQUIPS: u32 = 6;

/// [`REPEATS`]: whether `a` changes nothing, or is one more of something this
/// turn has had enough of.
pub(in crate::server) fn repeats_itself(g: &GameState, seat: usize, a: &GameAction) -> bool {
    use super::super::activation_cap::{past_activation_cap, past_cast_cap};
    match a {
        GameAction::Equip { equipment, target } => {
            g.players[seat].equips_activated_this_turn >= MAX_EQUIPS
                || g.keyword_ability_pending(*equipment)
                || (g.battlefield_find(*equipment).is_some_and(|e| e.attached_to == Some(*target))
                    && !targeting_pays(g, seat, *equipment, *target))
        }
        _ => past_activation_cap(g, seat, a) || past_cast_cap(g, seat, a),
    }
}

/// Whether a permanent of `seat`'s triggers when `by`'s ability targets `id`:
/// valiant not yet spent this turn, Nadu, Cephalid Illusionist. What the
/// trigger is worth is the search's to say. Printed triggers only.
fn targeting_pays(g: &GameState, seat: usize, by: CardId, id: CardId) -> bool {
    use crate::card::EventKind;
    use crate::game::effects::{EffectContext, EntityRef, events::event_matches_spec};
    let ev = crate::game::types::GameEvent::BecameTarget { target: id, caster: seat, by: Some(by) };
    g.battlefield.iter().filter(|c| c.controller == seat).any(|c| {
        c.definition.triggered_abilities.iter().enumerate().any(|(i, t)| {
            t.event.kind == EventKind::BecameTarget
                && !(t.event.once_per_turn && g.triggered_once_per_turn_used.contains(&(c.id, i)))
                // An equip is an activated ability, and isn't on the stack yet.
                && event_matches_spec(g, &ev, &crate::effect::EventSpec { by_activated_ability: false, ..t.event.clone() }, c)
                && t.event.filter.as_ref().is_none_or(|f| {
                    let mut ctx = EffectContext::for_trigger(c.id, c.controller, None, 0);
                    ctx.trigger_source = Some(EntityRef::Permanent(id));
                    g.evaluate_predicate(f, &ctx)
                })
        })
    })
}

// ── Boosts ─────────────────────────────────────────────────────────────

/// A cast or activation that only boosts creatures of ours until end of turn.
struct Boost {
    /// Who gets it: the targets, the source itself, or our whole side.
    on: Vec<CardId>,
    /// It also does something that lasts: a counter, a card, a Jace.
    lasting: bool,
    /// A spell whose lasting part can wait for the next fight
    /// ([`RIDER_WAITS`]).
    waits: bool,
    evasive: bool,
    /// The fixed power it adds to each recipient.
    power: i32,
}

/// Every leaf of `e` as a boost: `Some((boosts, lasts))`, `None` when it does
/// anything else.
fn boost_leaves(e: &Effect, drawback: bool) -> Option<(bool, bool)> {
    let eot = |d: &Duration| matches!(d, Duration::EndOfTurn | Duration::EndOfCombat);
    match e {
        Effect::PumpPT { duration, .. } | Effect::GrantKeyword { duration, .. } | Effect::GrantKeywords { duration, .. }
            if eot(duration) =>
        {
            let own = matches!(e, Effect::PumpPT { what: Selector::This, power: Value::Const(p), .. } if *p > 0);
            (e.prefers_friendly_target() || (drawback && own)).then_some((true, false))
        }
        Effect::Seq(v) => v.iter().try_fold((false, false), |(b, l), x| boost_leaves(x, drawback).map(|(b2, l2)| (b | b2, l | l2))),
        _ => benign_trick_rider(e).then_some((false, true)),
    }
}

fn boost_of(state: &GameState, seat: usize, a: &GameAction, w: &EvalWeights) -> Option<Boost> {
    let drawback = w.fixes(BOOST_DRAWBACK);
    let (card, eff, target, extras) = match a {
        GameAction::CastSpell { card_id, target, additional_targets, mode, .. }
        | GameAction::CastFlashback { card_id, target, additional_targets, mode, .. } => {
            let c = state.find_card_anywhere(*card_id)?;
            // A sorcery has no later window this turn.
            if !c.definition.card_types.contains(&crate::card::CardType::Instant) {
                return None;
            }
            // The mode left open is asked on resolution: a boost if all are.
            let eff = match (&c.definition.effect, mode) {
                (Effect::ChooseMode(ms), None) if ms.iter().all(|m| boost_leaves(m, drawback).is_some_and(|(b, _)| b)) => ms.first()?,
                (e, m) => mode_branch(e, *m),
            };
            (c, eff, target, additional_targets.as_slice())
        }
        GameAction::ActivateAbility { card_id, ability_index, target, additional_targets, mode, .. } => {
            let c = state.battlefield_find(*card_id)?;
            let ab = c.definition.activated_abilities.get(*ability_index)?;
            if ab.sorcery_speed {
                return None;
            }
            (c, mode_branch(&ab.effect, *mode), target, additional_targets.as_slice())
        }
        _ => return None,
    };
    let (boosts, lasting) = boost_leaves(eff, drawback)?;
    if !boosts {
        return None;
    }
    let ours = |c: &CardInstance| state.same_team(c.controller, seat) && state.computed_is_creature(c);
    let mut on: Vec<CardId> = Vec::new();
    let mut power = 0;
    eff.any_nested(&|_| false);
    let mut leaf = |x: &Effect| {
        let (what, add) = match x {
            Effect::PumpPT { what, power: Value::Const(p), .. } => (what, *p),
            Effect::PumpPT { what, .. } | Effect::GrantKeyword { what, .. } | Effect::GrantKeywords { what, .. } => (what, 0),
            _ => return,
        };
        power += add;
        match what {
            Selector::This => on.push(card.id),
            Selector::Target(_) | Selector::TargetFiltered { .. } => {
                on.extend(target.iter().chain(extras).filter_map(|t| match t {
                    Target::Permanent(id) => Some(*id),
                    _ => None,
                }));
            }
            _ => on.extend(state.battlefield.iter().filter(|c| ours(c)).map(|c| c.id)),
        }
    };
    match eff {
        Effect::Seq(v) => v.iter().for_each(&mut leaf),
        e => leaf(e),
    }
    on.sort_unstable();
    on.dedup();
    let spell = matches!(a, GameAction::CastSpell { .. });
    let waits = spell && {
        let idle = |x: &Effect| match x {
            Effect::Untap { .. } => !on.iter().any(|&id| state.battlefield_find(id).is_some_and(|c| c.tapped)),
            Effect::AddCounter { .. } => true,
            _ => boost_leaves(x, drawback).is_some_and(|(_, lasts)| !lasts),
        };
        match eff {
            Effect::Seq(v) => v.iter().all(idle),
            e => idle(e),
        }
    };
    Some(Boost { on, lasting, waits, evasive: grants_evasion(eff), power })
}

/// [`PUMP_HOLD`]: a boost bought when it can't change a fight, or on our own
/// turn before blocks, when the defender still chooses with it in view. Kept
/// before blocks: evasion for a creature that can attack, and power that
/// takes the attack to lethal.
pub(super) fn boost_misses_its_moment(state: &GameState, seat: usize, a: &GameAction, w: &EvalWeights) -> bool {
    // With something to answer, a boost may be saving a creature.
    if !state.stack.is_empty() || state.players.len() != 2 {
        return false;
    }
    let after = matches!(
        state.step,
        TurnStep::CombatDamage | TurnStep::EndCombat | TurnStep::PostCombatMain | TurnStep::End | TurnStep::Cleanup
    );
    let early = state.on_active_team(seat) && matches!(state.step, TurnStep::PreCombatMain | TurnStep::BeginCombat);
    if !after && !early {
        return false;
    }
    let Some(b) = boost_of(state, seat, a, w) else { return false };
    if after {
        // A full hand discards the card anyway.
        return !b.lasting || (w.fixes(RIDER_WAITS) && b.waits && state.players[seat].hand.len() <= 7);
    }
    let swings = |id: CardId| {
        state.battlefield_find(id).is_some_and(|c| c.controller == seat && can_swing(state, c))
    };
    if !b.on.iter().any(|&id| swings(id)) {
        // Its creature stays home: worth waiting for their attack.
        return true;
    }
    if b.evasive {
        return false;
    }
    let (power, boosted) = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && can_swing(state, c))
        .fold((0i32, 0i32), |(p, n), c| (p.saturating_add(attacker_damage_value(state, c.id).max(0)), n + i32::from(b.on.contains(&c.id))));
    let life = state.effective_life(attack_target_player(state, seat, 0));
    !(power < life && power.saturating_add(b.power.max(0).saturating_mul(boosted)) >= life)
}

/// [`TEAM_TRICK`]: the boost of our whole side to cast now that blocks are in,
/// if the rest of this combat reads better with it (its card counted) than
/// played on without, and than with `other`, the trick with a target.
pub(super) fn pick_team_trick(state: &GameState, seat: usize, w: &EvalWeights, other: Option<&Picked>) -> Option<Picked> {
    use crate::card::CardType;
    let instants = || state.players[seat].hand.iter().filter(|c| c.definition.card_types.contains(&CardType::Instant));
    let ours = |e: &Effect| {
        let team = |x: &Effect| match x {
            Effect::PumpPT { what: Selector::EachPermanent(f), .. } => requirement_restricts_to_your_creatures(f),
            _ => false,
        };
        let one = match e {
            Effect::Seq(v) => v.iter().any(team),
            e => team(e),
        };
        one && boost_leaves(e, false).is_some_and(|(boosts, _)| boosts)
    };
    // (card, mode) of each such boost.
    let boosts: Vec<(CardId, Option<usize>)> = instants()
        .flat_map(|c| {
            let modes: Vec<Option<usize>> = match modal_mode_count(&c.definition.effect) {
                Some(n) => (0..n).map(Some).collect(),
                None => vec![None],
            };
            modes.into_iter().filter(|&m| ours(mode_branch(&c.definition.effect, m))).map(|m| (c.id, m)).collect::<Vec<_>>()
        })
        .collect();
    if boosts.is_empty() || state.attacking().is_empty() {
        return None;
    }
    let settle = |first: Option<&GameAction>| {
        let mut g = sim_start_state(state, seat, w, 0);
        if let Some(a) = first {
            dry_run(&mut g, a.clone()).ok()?;
        }
        run_combat_window(&mut g, seat, w)
    };
    let mut best = settle(None)?;
    if let Some(Picked::Probed(a, _) | Picked::Plain(a)) = other {
        best = best.max(settle(Some(a)).unwrap_or(i32::MIN));
    }
    let mut pick = None;
    for (card_id, mode) in boosts {
        let cast = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode, x_value: None };
        let Some(next) = state.accept(cast.clone()) else { continue };
        if let Some(v) = settle(Some(&cast)).filter(|v| *v > best) {
            best = v;
            pick = Some(Picked::Probed(cast, Box::new(next)));
        }
    }
    pick
}

/// `c` could be declared as an attacker this turn, by its own state.
fn can_swing(state: &GameState, c: &CardInstance) -> bool {
    !c.tapped
        && state.computed_permanent_on(c).is_some_and(|cp| {
            let k = cp.keywords();
            cp.card_types().contains(&crate::card::CardType::Creature)
                && (!c.summoning_sick || k.has_kw(&Keyword::Haste))
                && !k.has_kw(&Keyword::Defender)
                && !k.has_kw(&Keyword::CantAttack)
        })
}

/// [`FIRST_STRIKE`]: what a trick's riders add to the fight it is judged on:
/// fixed +1/+1 counters on its target, and whether it grants first strike.
pub(super) fn trick_riders_in_the_fight(eff: &Effect) -> (i32, bool) {
    let mut counters = 0;
    let mut strike = false;
    let mut leaf = |x: &Effect| match x {
        Effect::AddCounter { what: Selector::Target(_) | Selector::TargetFiltered { .. }, kind: CounterType::PlusOnePlusOne, amount: Value::Const(n) } => {
            counters += *n;
        }
        Effect::GrantKeyword { keyword: Keyword::FirstStrike | Keyword::DoubleStrike, .. } => strike = true,
        Effect::GrantKeywords { keywords, .. } => {
            strike |= keywords.iter().any(|k| matches!(k, Keyword::FirstStrike | Keyword::DoubleStrike));
        }
        _ => {}
    };
    match eff {
        Effect::Seq(v) => v.iter().for_each(&mut leaf),
        e => leaf(e),
    }
    (counters, strike)
}

/// [`HASTE`]: the attack a creature could now make this turn because it has
/// haste: its damage when no untapped blocker kills it, half of that
/// otherwise. In the material eval's units, or on the net leaf's
/// 0..10 000 (a win's share: all of the defender's life is 3 000). Zero past
/// our own first main phase.
pub(super) fn haste_term(state: &GameState, seat: usize, w: &EvalWeights) -> i32 {
    if !state.on_active_team(seat) || !matches!(state.step, TurnStep::PreCombatMain | TurnStep::BeginCombat) {
        return 0;
    }
    let blockers: Vec<&CardInstance> = state
        .battlefield
        .iter()
        .filter(|b| !state.same_team(b.controller, seat) && !b.tapped && state.computed_is_creature(b))
        .collect();
    let half_hits = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.summoning_sick && can_swing(state, c))
        .map(|c| {
            let hit = attacker_damage_value(state, c.id).max(0);
            if block_outcomes(state, c, &blockers).0 { hit } else { hit.saturating_mul(2) }
        })
        .fold(0, i32::saturating_add);
    if w.net_slot != 0 && w.net_blend_scale == 0 {
        let life = state.effective_life(attack_target_player(state, seat, 0)).max(1);
        return (1_500 * i64::from(half_hits) / i64::from(life)).min(3_000) as i32;
    }
    half_hits.saturating_mul(3 * w.unit) / 2
}

// ── Combat sums ────────────────────────────────────────────────────────

/// [`TRADE_VALUE`]: some blocker that can take `c` with it is worth far less:
/// power plus toughness under half of `c`'s, and `c` is at least a 4/4's
/// worth. A 1/1 deathtouch in the way of a 5/5.
pub(super) fn trades_down(state: &GameState, c: &CardInstance, blockers: &[&CardInstance]) -> bool {
    let size = |x: &CardInstance| super::super::heuristic_pt::power(state, x).max(0) + super::super::heuristic_pt::toughness(state, x).max(0);
    let mine = size(c);
    mine >= 8 && blockers.iter().any(|b| 2 * size(b) < mine && block_outcomes(state, c, &[*b]).0)
}

/// [`LETHAL_SUMS`]: the least damage these attackers deal the defending
/// player through the best blocks by `blockers`: each blocker cancels one
/// attacker, or soaks its toughness from a trampler.
pub(super) fn damage_through_blocks(state: &GameState, attackers: &[CardId], blockers: &[CardId]) -> i32 {
    let (mut whole, mut total): (Vec<i32>, i32) = (Vec::new(), 0);
    let mut tramples = false;
    for &id in attackers {
        let d = attacker_damage_value(state, id).max(0);
        if blockers.iter().all(|&b| !state.blocker_can_block_attacker(b, id)) {
            total = total.saturating_add(d);
            continue;
        }
        total = total.saturating_add(d);
        if state.computed_permanent(id).is_some_and(|cp| cp.keywords().has_kw(&Keyword::Trample)) {
            tramples = true;
        } else {
            whole.push(d);
        }
    }
    whole.sort_unstable_by(|a, b| b.cmp(a));
    let mut soak: Vec<i32> = blockers.iter().map(|&b| state.computed_permanent(b).map_or(0, |cp| cp.toughness.max(0))).collect();
    soak.sort_unstable_by(|a, b| b.cmp(a));
    let stopped = (0..=blockers.len().min(whole.len()))
        .map(|k| {
            let cancelled = whole[..k].iter().fold(0i32, |s, &d| s.saturating_add(d));
            let soaked = if tramples { soak[..blockers.len() - k].iter().fold(0i32, |s, &t| s.saturating_add(t)) } else { 0 };
            cancelled.saturating_add(soaked)
        })
        .max()
        .unwrap_or(0);
    (total - stopped).max(0)
}

/// [`MENU_SLOTS`]: does `seat` live through combat damage under this block
/// plan, by the numbers on the table?
pub(in crate::server) fn block_survives(state: &GameState, seat: usize, plan: &[(CardId, CardId)]) -> bool {
    damage_past_blocks(state, seat, plan) < state.effective_life(seat)
}

/// The combat damage `seat` takes under this block plan.
fn damage_past_blocks(state: &GameState, seat: usize, plan: &[(CardId, CardId)]) -> i32 {
    state
        .attacking()
        .iter()
        .filter(|a| matches!(a.target, crate::game::AttackTarget::Player(p) if p == seat))
        .fold(0i32, |s, a| {
            let Some(cp) = state.computed_permanent(a.attacker) else { return s };
            let dealt = crate::game::combat::combat_damage_value(&cp).max(0);
            let k = cp.keywords();
            let strikes = if k.has_kw(&Keyword::DoubleStrike) { 2 } else { 1 };
            let on: Vec<CardId> = plan.iter().filter(|(_, x)| *x == a.attacker).map(|(b, _)| *b).collect();
            let hit = if on.is_empty() {
                dealt * strikes
            } else if k.has_kw(&Keyword::Trample) {
                let touch = k.has_kw(&Keyword::Deathtouch);
                let soak: i32 = on
                    .iter()
                    .map(|&b| {
                        let left = state.computed_permanent(b).map_or(0, |c| c.toughness)
                            - state.battlefield_find(b).map_or(0, |c| c.damage as i32);
                        if touch { left.clamp(0, 1) } else { left.max(0) }
                    })
                    .sum();
                (dealt * strikes - soak).max(0)
            } else {
                0
            };
            s.saturating_add(hit)
        })
}

/// The search's declaration does, where the rule's doesn't, one of the two
/// things a small overrule margin got wrong in the blunder set (`-anm5`,
/// 2026-11-27): it sends a creature into an untapped deathtouch blocker, or
/// chumps while the rule's blocks leave ten life or more. Such a pick has to
/// clear the old margin ([`MctsConfig::menu_anchor_rules`]).
///
/// [`MctsConfig::menu_anchor_rules`]: crate::server::mcts::MctsConfig::menu_anchor_rules
pub(in crate::server) fn overrule_needs_more(state: &GameState, seat: usize, pick: &GameAction, rule: &GameAction) -> bool {
    match (pick, rule) {
        (GameAction::DeclareAttackers(p), GameAction::DeclareAttackers(r)) => {
            let touch: Vec<&CardInstance> = state
                .battlefield
                .iter()
                .filter(|b| !state.same_team(b.controller, seat) && b.can_block() && b.has_keyword(&Keyword::Deathtouch))
                .collect();
            p.iter()
                .filter(|a| !r.iter().any(|x| x.attacker == a.attacker))
                .filter_map(|a| state.battlefield_find(a.attacker))
                .any(|c| block_outcomes(state, c, &touch).0)
        }
        (GameAction::DeclareBlockers(p), GameAction::DeclareBlockers(r)) => {
            let chump = |&(b, a): &(CardId, CardId)| {
                let (Some(b), Some(a)) = (state.battlefield_find(b), state.battlefield_find(a)) else { return false };
                // From the attacker's side: does this blocker kill it, and
                // from the blocker's, does it die?
                !block_outcomes(state, a, &[b]).0 && block_outcomes(state, b, &[a]).0
            };
            p.iter().any(|x| !r.contains(x) && chump(x))
                && state.effective_life(seat).saturating_sub(damage_past_blocks(state, seat, r)) >= 10
        }
        _ => false,
    }
}

/// [`FLASH`]: a flash creature the search would cast in our own main phase
/// with nothing to answer. An enters effect that aims at an opposing
/// creature pays now, before combat (Divining Duelist taps a blocker).
pub(super) fn flash_creature_too_early(state: &GameState, seat: usize, a: &GameAction) -> bool {
    let GameAction::CastSpell { card_id, .. } = a else { return false };
    if state.players.len() != 2
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
        || !matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
        || !waits_for_their_turn(state, seat, a)
        || is_rider_instant_cast(state, seat, a)
    {
        return false;
    }
    let Some(c) = state.players[seat].hand.iter().find(|c| c.id == *card_id) else { return false };
    let enters = c.definition.triggered_abilities.iter().any(|t| {
        t.event.kind == crate::effect::EventKind::EntersBattlefield && t.effect.requires_target()
    });
    !(enters && state.step == TurnStep::PreCombatMain)
}

/// [`SURVEIL`]: the lands worth keeping one for: what the hand's priciest
/// spell needs, five at least and seven at most.
pub(super) fn lands_wanted(state: &GameState, seat: usize) -> usize {
    let spells = state.players[seat].hand.iter().filter(|c| !c.definition.is_land());
    spells.map(|c| c.definition.cost.cmc() as usize).max().unwrap_or(0).clamp(5, 7)
}

/// [`LAND_DROP`]: the land to play instead of passing our second main phase.
pub(in crate::server) fn land_before_passing(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if !w.fixes(LAND_DROP)
        || state.step != TurnStep::PostCombatMain
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
        || !land_drop_fits_board(state, seat)
    {
        return None;
    }
    let land = GameAction::PlayLand(pick_land_to_play(state, seat, w)?);
    state.would_accept(land.clone()).then_some(land)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::{Attack, AttackTarget, two_player_game};
    use crate::mana::Color;

    fn with(mask: u32) -> EvalWeights {
        EvalWeights::fra_fixes_on().with_play_fixes(mask)
    }

    /// Seat 0's own `step`, priority with it, `mine` able to attack.
    fn board(step: TurnStep, mine: &[crate::card::CardDefinition], theirs: &[crate::card::CardDefinition]) -> (GameState, Vec<CardId>, Vec<CardId>) {
        let mut g = two_player_game();
        let mut put = |seat: usize, cs: &[crate::card::CardDefinition]| -> Vec<CardId> {
            cs.iter()
                .map(|c| {
                    let id = g.add_card_to_battlefield(seat, c.clone());
                    g.clear_sickness(id);
                    id
                })
                .collect()
        };
        let (a, b) = (put(0, mine), put(1, theirs));
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = step;
        (g, a, b)
    }

    fn cast(card_id: CardId, target: Option<CardId>, mode: Option<usize>) -> GameAction {
        GameAction::CastSpell { card_id, target: target.map(Target::Permanent), additional_targets: vec![], mode, x_value: None }
    }

    #[test]
    fn the_names_cover_every_bit_once() {
        assert_eq!(NAMES.iter().fold(0, |m, (_, b)| m | b), ALL);
        assert_eq!(NAMES.len() as u32, ALL.count_ones());
        assert_eq!(mask("pump,gift"), Some(PUMP_HOLD | GIFT));
        assert_eq!((mask("all"), mask("none"), mask("pumps")), (Some(ALL), Some(0), None));
        assert_eq!(ADOPTED & !ALL, 0);
        let w = with(ALL);
        assert!(w.rating_fixes & RF_TAP_CASTABLE != 0);
        assert_eq!(w.with_play_fixes(0), EvalWeights::fra_fixes_on(), "off is off");
    }

    /// `TEAM_TRICK`: Charge the Sanctum's "creatures you control get +2/+0"
    /// after blocks, where it wins three fights, and not where nothing of
    /// ours fights. The mode with a target is kept when it does more.
    #[test]
    fn a_team_boost_is_cast_after_blocks_when_it_wins_the_fights() {
        let after_blocks = |pairs: usize, blocked: usize| {
            let bears = vec![catalog::grizzly_bears(); pairs];
            let (mut g, mine, theirs) = board(TurnStep::DeclareAttackers, &bears, &vec![catalog::centaur_courser(); pairs]);
            for _ in 0..3 {
                g.add_card_to_battlefield(0, catalog::plains());
            }
            let charge = g.add_card_to_hand(0, catalog::charge_the_sanctum());
            let swing = mine.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
            g.perform_action(GameAction::DeclareAttackers(swing)).expect("the attack");
            while g.step != TurnStep::DeclareBlockers {
                g.perform_action(GameAction::PassPriority).expect("to blocks");
            }
            g.priority.player_with_priority = 1;
            let blocks = theirs.iter().copied().zip(mine.iter().copied()).take(blocked).collect();
            g.perform_action(GameAction::DeclareBlockers(blocks)).expect("the blocks");
            g.priority.player_with_priority = 0;
            (g, charge)
        };
        let pick = |g: &GameState, mask: u32| {
            super::super::pick_combat_trick_any(g, 0, &with(mask)).map(|p| match p {
                Picked::Probed(a, _) | Picked::Plain(a) => a,
            })
        };
        let (g, charge) = after_blocks(3, 3);
        assert_eq!(pick(&g, ADOPTED | TEAM_TRICK), Some(cast(charge, None, Some(0))));
        assert_ne!(pick(&g, ADOPTED), Some(cast(charge, None, Some(0))), "off, only the one fight");
        let (g, _) = after_blocks(1, 1);
        assert_eq!(pick(&g, ADOPTED | TEAM_TRICK), pick(&g, ADOPTED), "one fight is the other mode's");
    }

    /// 07.1: Garruk's three abilities are three moves, not one per X.
    #[test]
    fn a_loyalty_ability_is_offered_once() {
        let (mut g, _, _) = board(TurnStep::PreCombatMain, &[], &[catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, catalog::garruk_veiled_butcher());
        let copies = |w: &EvalWeights| {
            let m = super::super::super::decision_menu::menu(&g, 0, w).unwrap();
            m.moves.iter().filter(|a| matches!(a, GameAction::ActivateLoyaltyAbility { x_value: Some(_), .. })).count()
        };
        assert!(copies(&with(0)) > 3);
        assert_eq!(copies(&with(LOYALTY_X)), 0);
    }

    /// `KEEP_CYCLER`: Vinelasher Adept ({4}{G}{G}, basic landcycling {2}) is
    /// no land once six lands pay for it, or five and the one in hand. It is
    /// still one while it can't be cast, or where a basic brings a colour.
    #[test]
    fn a_card_the_lands_pay_for_is_not_landcycled() {
        let offers = |mask: u32, lands: &[fn() -> crate::card::CardDefinition], hand: &[fn() -> crate::card::CardDefinition]| {
            let (mut g, _, _) = board(TurnStep::PreCombatMain, &[], &[]);
            g.players[0].color_fixing = true;
            for l in lands {
                g.add_card_to_battlefield(0, l());
            }
            for c in hand {
                g.add_card_to_hand(0, c());
            }
            g.add_card_to_hand(0, catalog::vinelasher_adept());
            g.add_card_to_library(0, catalog::island());
            let m = super::super::super::decision_menu::menu(&g, 0, &with(mask)).unwrap();
            m.moves.iter().any(|a| matches!(a, GameAction::Landcycle { .. }))
        };
        let forests = |n: usize| vec![catalog::forest as fn() -> _; n];
        assert!(offers(ADOPTED & !KEEP_CYCLER, &forests(6), &[]) && !offers(ADOPTED, &forests(6), &[]), "adopted (ML_NOTES x73b)");
        let on = |lands: &[fn() -> crate::card::CardDefinition], hand: &[fn() -> crate::card::CardDefinition]| offers(KEEP_CYCLER, lands, hand);
        assert!(!on(&forests(6), &[]) && !on(&forests(5), &[catalog::forest]), "castable now, or next turn");
        assert!(on(&forests(5), &[]) && on(&forests(4), &[catalog::forest]), "short of lands");
        assert!(on(&vec![catalog::plains as fn() -> _; 6], &[]), "no green for the Adept itself");
        assert!(on(&forests(6), &[catalog::divination]), "an Island casts the Divination");
        assert!(!on(&forests(6), &[catalog::grizzly_bears]), "no colour missing");
        // The two puzzles a landcycle solves still offer it.
        let solved_by_it: Vec<_> = crate::server::blunder::items().into_iter().filter(|b| b.id.starts_with("landcycle_")).collect();
        assert_eq!(solved_by_it.len(), 2);
        for b in solved_by_it {
            let m = super::super::super::decision_menu::menu(&(b.build)().state, 0, &with(ADOPTED)).unwrap();
            assert!(m.moves.iter().any(|a| matches!(a, GameAction::Landcycle { .. })), "{}", b.id);
        }
    }

    /// Row 55: with three counters on its wearer, Warrior's Blades equips for
    /// nothing, and the list had that move for ever. Another creature may
    /// still take it, until the turn has had its [`MAX_EQUIPS`]; nobody may
    /// while an equip waits on the stack.
    #[test]
    fn a_creature_is_not_equipped_with_what_it_wears() {
        use crate::card::CounterType;
        let (mut g, mine, _) = board(TurnStep::PreCombatMain, &[catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::hill_giant()], &[]);
        let blades = g.add_card_to_battlefield(0, catalog::warriors_blades());
        for &c in &mine {
            g.battlefield_find_mut(c).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
        }
        let on = |target| GameAction::Equip { equipment: blades, target };
        let equips = |g: &GameState, mask: u32| {
            let m = super::super::super::decision_menu::menu(g, 0, &with(mask)).unwrap();
            m.moves.into_iter().filter(|a| matches!(a, GameAction::Equip { .. })).collect::<Vec<_>>()
        };
        let settled = |g: &GameState, mask: u32, a: &GameAction| super::super::settle_search_action(g, 0, a, &with(mask)).is_some();
        g.perform_action(on(mine[0])).expect("free with three counters");
        assert!(settled(&g, ADOPTED, &on(mine[1])) && !settled(&g, REPEATS, &on(mine[1])), "one is on its way");
        while !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).expect("it resolves");
        }
        assert_eq!(g.battlefield_find(blades).unwrap().attached_to, Some(mine[0]));
        // Two Bears make one line of the list, and it must not be the wearer's.
        assert_eq!(equips(&g, ADOPTED), [on(mine[0]), on(mine[2])], "the bug: the wearer's line");
        assert_eq!(equips(&g, REPEATS), [on(mine[1]), on(mine[2])]);
        assert!(settled(&g, ADOPTED, &on(mine[0])) && !settled(&g, REPEATS, &on(mine[0])));
        // Passed back and forth, it stops too.
        let mut moved = 1;
        while let Some(a) = equips(&g, REPEATS).first().cloned() {
            g.perform_action(a).expect("offered");
            while !g.stack.is_empty() {
                g.perform_action(GameAction::PassPriority).expect("it resolves");
            }
            moved += 1;
            assert!(moved <= MAX_EQUIPS, "a free Equipment passed around for ever");
        }
        assert_eq!(moved, MAX_EQUIPS);
        assert!(settled(&g, ADOPTED, &on(mine[2])) && !settled(&g, REPEATS, &on(mine[2])), "nor from the rule bot");
    }

    /// Row 55, for cards outside FRA: an equip onto the wearer stays when a
    /// trigger of ours hears it, until that is spent or the turn has had its
    /// [`MAX_EQUIPS`]. Goldspan Dragon hears spells only.
    #[test]
    fn a_wearer_is_equipped_again_when_its_trigger_hears_it() {
        for (wearer, helper, times) in [
            (catalog::heartfire_hero(), None, 0),
            (catalog::cephalid_illusionist(), None, MAX_EQUIPS - 1),
            (catalog::grizzly_bears(), Some(catalog::nadu_winged_wisdom()), MAX_EQUIPS - 1),
            (catalog::goldspan_dragon(), None, 0),
            (catalog::grizzly_bears(), None, 0),
        ] {
            let name = wearer.name;
            let (mut g, mine, _) = board(TurnStep::PreCombatMain, &[wearer], &[]);
            for seat in 0..2 {
                for _ in 0..30 {
                    g.add_card_to_library(seat, catalog::forest());
                }
            }
            helper.into_iter().for_each(|h| _ = g.add_card_to_battlefield(0, h));
            let shuko = g.add_card_to_battlefield(0, catalog::shuko());
            let on = GameAction::Equip { equipment: shuko, target: mine[0] };
            let offered = |g: &GameState| {
                let m = super::super::super::decision_menu::menu(g, 0, &with(REPEATS)).unwrap();
                let listed = m.moves.contains(&on);
                assert_eq!(listed, super::super::settle_search_action(g, 0, &on, &with(REPEATS)).is_some(), "{name}");
                listed
            };
            let equip = |g: &mut GameState| {
                g.perform_action(on.clone()).expect("free");
                while !g.stack.is_empty() {
                    g.perform_action(GameAction::PassPriority).expect("it resolves");
                }
            };
            equip(&mut g);
            let mut again = 0;
            while offered(&g) {
                equip(&mut g);
                again += 1;
                assert!(again < MAX_EQUIPS, "{name}: for ever");
            }
            assert_eq!(again, times, "{name}");
            if name == "Heartfire Hero" {
                // Valiant was spent on the first equip; next turn it isn't.
                g.triggered_once_per_turn_used.clear();
                assert!(offered(&g), "{name}");
            }
        }
    }

    /// Row 55: the Commander seats' limits on casts and activations hold for
    /// a duel's search too. Mana stays free, and so does everything without
    /// the fix.
    #[test]
    fn a_turn_has_had_enough_of_a_move_in_a_duel_too() {
        use super::super::super::activation_cap::{MAX_VOLUNTARY_ACTIVATIONS_PER_TURN as ACTIVATIONS, MAX_VOLUNTARY_CASTS_PER_TURN as CASTS};
        let (mut g, mine, _) = board(TurnStep::PreCombatMain, &[catalog::llanowar_elves(), catalog::shivan_dragon()], &[]);
        let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
        let act = |card_id| GameAction::ActivateAbility {
            card_id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        let (mana, breath, spell) = (act(mine[0]), act(mine[1]), cast(bears, None, None));
        let stopped = |g: &GameState, a: &GameAction| repeats_itself(g, 0, a);
        g.players[0].nonmana_activations_this_turn = ACTIVATIONS - 1;
        g.players[0].spells_cast_this_turn = CASTS - 1;
        assert!(![&mana, &breath, &spell].into_iter().any(|a| stopped(&g, a)));
        g.players[0].nonmana_activations_this_turn = ACTIVATIONS;
        g.players[0].spells_cast_this_turn = CASTS;
        assert!(!stopped(&g, &mana) && stopped(&g, &breath) && stopped(&g, &spell) && !stopped(&g, &GameAction::PassPriority));
        let settled = |mask: u32| super::super::settle_search_action(&g, 0, &spell, &with(mask)).is_some();
        assert!(settled(ADOPTED) && !settled(REPEATS));
    }

    #[test]
    fn the_rollout_player_aims_only_with_the_fix() {
        assert_eq!(HeuristicBot::rollout_player(&with(0), 0).weights.rating_fixes, 0);
        assert_eq!(HeuristicBot::rollout_player(&with(ROLLOUT_AIM), 0).weights.rating_fixes, RF_AIM | RF_POLARITY);
    }

    /// 06.1, 07.3: Giant Growth waits for blocks, unless it wins the race
    /// now; Academic Ascent's flying is for before them; nothing after
    /// combat.
    #[test]
    fn a_boost_waits_for_blocks() {
        let missed = |step, life: i32, sick: bool, card: crate::card::CardDefinition| {
            let (mut g, mine, _) = board(step, &[catalog::grizzly_bears()], &[catalog::grizzly_bears()]);
            g.players[1].life = life;
            if sick {
                g.battlefield_find_mut(mine[0]).unwrap().summoning_sick = true;
            }
            let c = g.add_card_to_hand(0, card);
            boost_misses_its_moment(&g, 0, &cast(c, Some(mine[0]), None), &with(ADOPTED))
        };
        use TurnStep::*;
        assert!(missed(PreCombatMain, 20, false, catalog::giant_growth()), "the defender hasn't chosen yet");
        assert!(!missed(PreCombatMain, 5, false, catalog::giant_growth()), "2 + 3 is lethal");
        assert!(!missed(DeclareBlockers, 20, false, catalog::giant_growth()), "after blocks is its moment");
        assert!(missed(PostCombatMain, 20, false, catalog::giant_growth()), "worn off before the next fight");
        assert!(missed(PreCombatMain, 5, true, catalog::giant_growth()), "it can't attack");
        assert!(!missed(PreCombatMain, 20, false, catalog::academic_ascent()), "flying before blocks");
        assert!(!missed(PostCombatMain, 20, false, catalog::academic_ascent()), "the Jace stays");
        assert!(!missed(PreCombatMain, 20, false, catalog::lightning_bolt()), "not a boost");
    }

    /// ML_NOTES x65: "{2}: +1/-1" is a boost, kept for after blocks
    /// (`lethal_pump` spends it there) unless it wins the race now.
    #[test]
    fn a_boost_with_a_drawback_waits_too() {
        let missed = |step, life: i32, w: &EvalWeights| {
            let (mut g, mine, _) = board(step, &[catalog::undulating_witness()], &[]);
            g.players[1].life = life;
            let pump = GameAction::ActivateAbility {
                card_id: mine[0],
                ability_index: 0,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            };
            boost_misses_its_moment(&g, 0, &pump, w)
        };
        use TurnStep::*;
        let (old, new) = (with(ADOPTED & !(BOOST_DRAWBACK | RIDER_WAITS)), with(ADOPTED));
        for step in [PreCombatMain, PostCombatMain] {
            assert!(!missed(step, 20, &old), "the control doesn't see it");
            assert!(missed(step, 20, &new), "{step:?}");
        }
        assert!(!missed(DeclareBlockers, 20, &new));
        assert!(!missed(PreCombatMain, 4, &new), "3 + 1 is lethal");
    }

    /// ML_NOTES x65: after combat, neither "untap it" on an untapped
    /// creature nor a counter is worth the trick; untapping one that
    /// attacked gives a blocker.
    #[test]
    fn a_trick_is_not_spent_on_its_rider() {
        let missed = |card: crate::card::CardDefinition, mode, tapped, w: &EvalWeights| {
            let (mut g, mine, _) = board(TurnStep::PostCombatMain, &[catalog::grizzly_bears()], &[]);
            g.battlefield_find_mut(mine[0]).unwrap().tapped = tapped;
            let c = g.add_card_to_hand(0, card);
            boost_misses_its_moment(&g, 0, &cast(c, Some(mine[0]), mode), w)
        };
        let (old, new) = (with(ADOPTED & !(BOOST_DRAWBACK | RIDER_WAITS)), with(ADOPTED));
        assert!(!missed(catalog::tethermages_advantage(), None, false, &old));
        assert!(missed(catalog::tethermages_advantage(), None, false, &new));
        assert!(!missed(catalog::tethermages_advantage(), None, true, &new), "it can block again");
        assert!(!missed(catalog::charge_the_sanctum(), Some(1), false, &old));
        assert!(missed(catalog::charge_the_sanctum(), Some(1), false, &new));
        assert!(!missed(catalog::academic_ascent(), None, false, &new), "the Jace stays");
    }

    /// 08.1: Raise Dead asked for its card takes the angel, not the lion.
    #[test]
    fn a_return_takes_the_best_card() {
        let (mut g, _, _) = board(TurnStep::PreCombatMain, &[], &[]);
        for _ in 0..5 {
            g.add_card_to_battlefield(0, catalog::plains());
        }
        let lion = g.add_card_to_graveyard(0, catalog::savannah_lions());
        let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
        let c = g.add_card_to_hand(0, catalog::raise_dead());
        g.players[0].mana_pool.add(Color::Black, 1);
        g.players[0].wants_ui = true;
        g.perform_action(cast(c, None, None)).unwrap();
        let ask = g.pending_decision.clone().expect("it asks which").decision;
        let pick = |w: &EvalWeights| decide_pending_policy(&g, 0, w, &ask, true);
        let names = |a: &crate::decision::DecisionAnswer, id: CardId| format!("{a:?}").contains(&format!("{id:?}"));
        assert!(names(&pick(&with(0)), lion), "{:?}", pick(&with(0)));
        assert!(names(&pick(&with(GRAVE_PICK)), angel), "{:?}", pick(&with(GRAVE_PICK)));
    }

    /// 05.1: Ferocity of the Hunt is for our creature, at any step.
    #[test]
    fn a_helpful_aura_is_not_given_away() {
        for step in [TurnStep::PreCombatMain, TurnStep::PostCombatMain] {
            let (mut g, mine, theirs) = board(step, &[catalog::grizzly_bears()], &[catalog::grizzly_bears()]);
            let c = g.add_card_to_hand(0, catalog::ferocity_of_the_hunt());
            assert!(!polarity_misaimed(&g, 0, &cast(c, Some(theirs[0]), None), false), "unfixed");
            assert!(polarity_misaimed(&g, 0, &cast(c, Some(theirs[0]), None), true));
            assert!(!polarity_misaimed(&g, 0, &cast(c, Some(mine[0]), None), true));
        }
    }

    /// 03.1: a 6/4 doesn't walk into an untapped 1/1 deathtouch as a "fair
    /// trade"; a 2/2 may.
    #[test]
    fn a_big_creature_does_not_trade_with_a_rat() {
        for (def, poor) in [(catalog::craw_wurm(), true), (catalog::grizzly_bears(), false)] {
            let (g, mine, theirs) = board(TurnStep::DeclareAttackers, &[def], &[catalog::typhoid_rats()]);
            let c = |id| g.battlefield_find(id).unwrap();
            assert_eq!(trades_down(&g, c(mine[0]), &[c(theirs[0])]), poor);
            let sent = |w: &EvalWeights| !pick_attacks_w(&g, 0, w).is_empty();
            assert!(!sent(&with(TRADE_VALUE)) || !poor);
        }
        let (g, mine, theirs) = board(TurnStep::DeclareAttackers, &[catalog::craw_wurm()], &[catalog::craw_wurm()]);
        let c = |id| g.battlefield_find(id).unwrap();
        assert!(!trades_down(&g, c(mine[0]), &[c(theirs[0])]), "like for like");
    }

    /// 03.4: a blocker soaks its toughness from a trampler, all of anybody
    /// else, and there are only so many blockers.
    #[test]
    fn trample_counts_toward_lethal() {
        let (g, mine, theirs) =
            board(TurnStep::DeclareAttackers, &[catalog::colossal_dreadmaw(), catalog::craw_wurm()], &[catalog::pillarfield_ox()]);
        assert_eq!(damage_through_blocks(&g, &mine[..1], &theirs), 2, "6 trample over a 2/4");
        assert_eq!(damage_through_blocks(&g, &mine[1..], &theirs), 0, "a 6/4 is stopped");
        assert_eq!(damage_through_blocks(&g, &mine, &theirs), 6, "the one blocker takes the Wurm");
        assert_eq!(damage_through_blocks(&g, &mine, &[]), 12);
    }

    /// 04.1: which plans survive, trample and deathtouch included.
    #[test]
    fn a_block_plan_survives_or_not() {
        let (mut g, atk, blk) = board(
            TurnStep::DeclareBlockers,
            &[catalog::colossal_dreadmaw(), catalog::craw_wurm()],
            &[catalog::pillarfield_ox(), catalog::grizzly_bears()],
        );
        g.set_attacking(atk.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(1) }).collect());
        g.players[1].life = 8;
        let (maw, wurm, ox, bear) = (atk[0], atk[1], blk[0], blk[1]);
        assert!(!block_survives(&g, 1, &[]), "12 at 8 life");
        assert!(block_survives(&g, 1, &[(bear, wurm)]), "6 of 8");
        assert!(!block_survives(&g, 1, &[(ox, maw)]), "2 + 6");
        assert!(block_survives(&g, 1, &[(ox, maw), (bear, wurm)]));
    }

    /// Item 12: a small margin is not for walking into a deathtouch, or for
    /// a chump at a safe life total.
    #[test]
    fn some_overrules_need_the_old_margin() {
        let send = |v: &[CardId]| {
            GameAction::DeclareAttackers(v.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(1) }).collect())
        };
        let (g, mine, _) = board(TurnStep::DeclareAttackers, &[catalog::craw_wurm()], &[catalog::typhoid_rats()]);
        assert!(overrule_needs_more(&g, 0, &send(&mine), &send(&[])));
        assert!(!overrule_needs_more(&g, 0, &send(&[]), &send(&mine)), "staying home risks nothing");
        let (g, mine, _) = board(TurnStep::DeclareAttackers, &[catalog::craw_wurm()], &[catalog::grizzly_bears()]);
        assert!(!overrule_needs_more(&g, 0, &send(&mine), &send(&[])));

        let (mut g, atk, blk) = board(TurnStep::DeclareBlockers, &[catalog::craw_wurm()], &[catalog::grizzly_bears()]);
        g.set_attacking(vec![Attack { attacker: atk[0], target: AttackTarget::Player(1) }]);
        let chump = GameAction::DeclareBlockers(vec![(blk[0], atk[0])]);
        let none = GameAction::DeclareBlockers(vec![]);
        assert!(overrule_needs_more(&g, 1, &chump, &none), "14 life after the hit");
        g.players[1].life = 9;
        assert!(!overrule_needs_more(&g, 1, &chump, &none), "3 life after it");
    }

    /// 06.4: Charge the Sanctum's second mode is a counter and first strike
    /// besides its +2/+0.
    #[test]
    fn a_tricks_riders_count_in_the_fight() {
        let Effect::ChooseMode(modes) = catalog::charge_the_sanctum().effect else { panic!("modal") };
        assert_eq!(trick_riders_in_the_fight(&modes[0]), (0, false));
        assert_eq!(trick_riders_in_the_fight(&modes[1]), (1, true));
        // A 2/2 blocked by a 2/2 trades; with first strike it lives.
        let (mut g, mine, theirs) = board(TurnStep::DeclareBlockers, &[catalog::grizzly_bears()], &[catalog::grizzly_bears()]);
        g.set_attacking(vec![Attack { attacker: mine[0], target: AttackTarget::Player(1) }]);
        g.block_map.insert(theirs[0], smallvec::smallvec![mine[0]]);
        g.blockers_declared = true;
        g.add_card_to_hand(0, catalog::charge_the_sanctum());
        g.players[0].mana_pool.add(Color::White, 3);
        assert!(pick_combat_trick(&g, 0, &with(0)).is_none(), "a bare +2/+0 saves nothing");
        let Some(GameAction::CastSpell { target, mode, .. }) = pick_combat_trick(&g, 0, &with(FIRST_STRIKE)).map(Picked::action) else { panic!("the trick") };
        assert_eq!((target, mode), (Some(Target::Permanent(mine[0])), Some(1)));
    }

    /// 08.4: haste is worth this turn's attack, before combat only.
    #[test]
    fn haste_is_worth_the_attack() {
        let (mut g, mine, _) = board(TurnStep::PreCombatMain, &[catalog::raging_goblin()], &[]);
        let w = with(HASTE);
        assert_eq!(haste_term(&g, 0, &w), 0, "it could attack anyway");
        g.battlefield_find_mut(mine[0]).unwrap().summoning_sick = true;
        assert!(haste_term(&g, 0, &w) > 0);
        assert_eq!(haste_term(&g, 0, &EvalWeights { net_slot: 1, net_blend_scale: 0, ..w }), 150, "1 of 20 life");
        g.step = TurnStep::PostCombatMain;
        assert_eq!(haste_term(&g, 0, &w), 0);
    }

    /// 08.3: a 4/4 token is kept over a 1/1 card.
    #[test]
    fn a_token_is_worth_its_body() {
        let (mut g, mine, _) = board(TurnStep::PreCombatMain, &[catalog::craw_wurm(), catalog::suntail_hawk()], &[]);
        g.battlefield_find_mut(mine[0]).unwrap().is_token = true;
        let keep = |id, w: &EvalWeights| sacrifice_keep_value(&g, id, w);
        assert!(keep(mine[0], &with(0)) < keep(mine[1], &with(0)));
        assert!(keep(mine[0], &with(TOKENS)) > keep(mine[1], &with(TOKENS)));
    }

    /// 08.2: five lands and a six-drop in hand: the sixth land stays on top.
    #[test]
    fn surveil_keeps_the_land_the_hand_waits_for() {
        let (mut g, _, _) = board(TurnStep::PreCombatMain, &[], &[]);
        for _ in 0..5 {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        g.add_card_to_hand(0, catalog::craw_wurm());
        let top = g.add_card_to_library(0, catalog::forest());
        let ask = crate::decision::Decision::Scry {
            player: 0,
            cards: vec![(top, "Forest".into())],
            mode: crate::decision::ScryMode::Surveil,
        };
        let binned = |w: &EvalWeights| match decide_pending_policy(&g, 0, w, &ask, true) {
            crate::decision::DecisionAnswer::ScryOrder { bottom, .. } => bottom.contains(&top),
            a => panic!("{a:?}"),
        };
        assert!(binned(&with(0)));
        assert!(!binned(&with(SURVEIL)));
    }

    /// 06.3: a flash creature waits for their turn; one that taps a blocker
    /// on entering may come before combat.
    #[test]
    fn a_flash_creature_waits() {
        let early = |step, card: crate::card::CardDefinition| {
            let (mut g, _, _) = board(step, &[], &[catalog::grizzly_bears()]);
            let c = g.add_card_to_hand(0, card);
            flash_creature_too_early(&g, 0, &cast(c, None, None))
        };
        assert!(early(TurnStep::PreCombatMain, catalog::denzilore_fatehold()));
        assert!(early(TurnStep::PostCombatMain, catalog::divining_duelist()));
        assert!(!early(TurnStep::PreCombatMain, catalog::divining_duelist()), "it taps a blocker");
        assert!(!early(TurnStep::PostCombatMain, catalog::grizzly_bears()));
    }

    /// 02.1: the land goes down before the second main phase is passed.
    #[test]
    fn a_land_is_played_before_passing() {
        let (mut g, _, _) = board(TurnStep::PostCombatMain, &[], &[]);
        let land = g.add_card_to_hand(0, catalog::plains());
        g.add_card_to_hand(0, catalog::serra_angel());
        assert_eq!(land_before_passing(&g, 0, &with(0)), None);
        assert_eq!(land_before_passing(&g, 0, &with(LAND_DROP)), Some(GameAction::PlayLand(land)));
        g.step = TurnStep::PreCombatMain;
        assert_eq!(land_before_passing(&g, 0, &with(LAND_DROP)), None, "there is time yet");
    }

    /// 02.3: White Knight's {W}{W} aside, a {1}{W} paid from Forest, Plains,
    /// Plains leaves the Forest for Giant Growth: the Serra Angel that
    /// "needs" the last Plains can't be cast this turn anyway.
    #[test]
    fn auto_tap_spares_the_colour_of_a_castable_card() {
        let left = |w: &EvalWeights| {
            let (mut g, _, _) = board(TurnStep::PreCombatMain, &[], &[]);
            let forest = g.add_card_to_battlefield(0, catalog::forest());
            g.add_card_to_battlefield(0, catalog::plains());
            g.add_card_to_battlefield(0, catalog::plains());
            g.add_card_to_hand(0, catalog::giant_growth());
            g.add_card_to_hand(0, catalog::serra_angel());
            let c = g.add_card_to_hand(0, catalog::ajanis_pridemate());
            HeuristicBot::with_weights(*w).push_seat_flags(&mut g.players[0]);
            g.perform_action(cast(c, None, None)).unwrap();
            !g.battlefield_find(forest).unwrap().tapped
        };
        assert!(!left(&with(0)), "the last Plains and the last Forest tied");
        assert!(left(&with(AUTOTAP)));
    }

    /// 06.5: an attacker is not worth removing once it has dealt its damage.
    #[test]
    fn no_removal_after_combat_damage() {
        let (mut g, _, theirs) = board(TurnStep::EndCombat, &[], &[catalog::craw_wurm()]);
        g.active_player_idx = 1;
        g.set_attacking(vec![Attack { attacker: theirs[0], target: AttackTarget::Player(0) }]);
        g.add_card_to_hand(0, catalog::swords_to_plowshares());
        g.players[0].mana_pool.add(Color::White, 1);
        assert!(pick_defensive_removal_any(&g, 0, &with(LATE_REMOVAL)).is_none());
        g.step = TurnStep::DeclareAttackers;
        assert!(pick_defensive_removal_any(&g, 0, &with(LATE_REMOVAL)).is_some(), "in time");
    }
}
