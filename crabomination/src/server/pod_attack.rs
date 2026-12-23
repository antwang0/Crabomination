//! Which player each of the bot's face attackers goes at, at N > 2 seats.
//!
//! Its own module rather than more of `bot.rs`: the duel answer is "the one
//! opponent", and everything here is what a table of opponents adds.

use crate::card::CardId;
use crate::game::GameState;
use crate::game::types::{Attack, AttackTarget};

/// CR 506.1 / 508.1b — split the face attackers among the table. They all go
/// at `first` (the bot's chosen defender) until that seat is dead with a
/// blocker's margin — its effective life, after its untapped creatures each
/// stop one of the biggest attackers — and the surplus spills to the next
/// opponent by [`GameState::hostile_opponent_score`], the same way, then the
/// next. A defender the surplus can't finish gets none of it: what is left
/// stays on `first`, as every attacker did before (a Krenko board killed one
/// seat a turn with 292 Goblins while the table sat on 40 life). When `first`
/// can't be finished at all, the attack still finishes any seat it can and
/// the rest stays on `first`.
///
/// A duel has one defender, so the answer there is unchanged. Goaded
/// attackers stay on `first` (CR 701.15b is the planner's business).
pub(crate) fn spread_face_attacks(
    state: &GameState,
    seat: usize,
    first: usize,
    attackers: Vec<CardId>,
    out: &mut Vec<Attack>,
) {
    let at = |id: CardId, p: usize| Attack { attacker: id, target: AttackTarget::Player(p) };
    // A duel (the simulator's hot path) never allocates the defender list.
    if state.players.len() <= 2 || attackers.len() < 2 {
        out.extend(attackers.into_iter().map(|id| at(id, first)));
        return;
    }
    let defenders = state.attackable_players_for(seat);
    if defenders.len() < 2 || !defenders.contains(&first) {
        out.extend(attackers.into_iter().map(|id| at(id, first)));
        return;
    }
    // Computed power (CR 613.4): anthems and equipment count.
    let power = |id: CardId| {
        state.battlefield.find_by_id(id).map_or(0, |c| {
            state.computed_permanent_on(c).map_or_else(|| c.power(), |cp| cp.power).max(0)
        })
    };
    let (pinned, mut free): (Vec<CardId>, Vec<CardId>) = attackers.into_iter().partition(|&id| {
        state.battlefield.find_by_id(id).is_some_and(|c| state.is_goaded(c))
    });
    free.sort_by_key(|&id| (std::cmp::Reverse(power(id)), id));
    let mut others: Vec<usize> =
        defenders.into_iter().filter(|&d| d != first && !cant_be_spilled_at(state, seat, d)).collect();
    others.sort_by_key(|&d| (std::cmp::Reverse(state.hostile_opponent_score(seat, d)), d));

    let finished = |d: usize, powers: &mut Vec<i32>| {
        let blockers = state
            .battlefield
            .iter()
            .filter(|c| c.controller == d && !c.tapped && c.definition.is_creature())
            .count();
        powers.sort_unstable_by(|a, b| b.cmp(a));
        powers.iter().skip(blockers).fold(0i32, |a, &p| a.saturating_add(p)) >= state.effective_life(d).max(1)
    };
    let mut next = 0;
    let mut first_powers: Vec<i32> = pinned.iter().map(|&id| power(id)).collect();
    while !finished(first, &mut first_powers) && next < free.len() {
        first_powers.push(power(free[next]));
        next += 1;
    }
    if !finished(first, &mut first_powers) {
        // CR 104.3a / 508.1b — the attack can't finish `first`: spend the
        // free attackers on seats it does finish (it used to keep every one
        // on `first`), the rest stay on `first`.
        next = 0;
    }
    out.extend(pinned.into_iter().chain(free[..next].iter().copied()).map(|id| at(id, first)));
    for d in others {
        let start = next;
        let mut powers = Vec::new();
        while !finished(d, &mut powers) && next < free.len() {
            powers.push(power(free[next]));
            next += 1;
        }
        if !finished(d, &mut powers) {
            next = start;
            continue;
        }
        out.extend(free[start..next].iter().map(|&id| at(id, d)));
    }
    out.extend(free[next..].iter().map(|&id| at(id, first)));
}

/// CR 510.1 / 603.2 — the most a blocker the attacked seat could put in front
/// of `a` mints for being dealt the attacker's power ("whenever this is dealt
/// damage, create that many": Hornet Nest). A stolen 10,000-power Jumbo
/// Cactuar swung into one, 960 Insects (6 seats 32373 game 239). Commander
/// games only; 0 elsewhere.
pub(crate) fn blocker_damage_mint(state: &GameState, a: &Attack) -> i64 {
    if !state.commander_game() {
        return 0;
    }
    let defender = match a.target {
        AttackTarget::Player(p) => Some(p),
        AttackTarget::Planeswalker(pw) => state.battlefield_find(pw).map(|c| c.controller),
        _ => None,
    };
    let (Some(d), Some(atk)) = (defender, state.battlefield_find(a.attacker)) else { return 0 };
    let power = super::heuristic_pt::power(state, atk).saturating_add(self_attack_pump(atk));
    if power <= 0 {
        return 0;
    }
    state
        .battlefield
        .iter()
        .filter(|b| b.controller == d && !b.tapped && state.computed_is_creature(b))
        .filter(|b| state.blocker_can_block_attacker(b.id, a.attacker))
        .map(|b| state.damage_mint_estimate(b, power))
        .max()
        .unwrap_or(0)
}

/// The power an attacker's own "whenever this attacks, it gets +N/+0" adds
/// before blocks (Jumbo Cactuar's +9,999 — 1 power at the declaration).
pub(crate) fn self_attack_pump(c: &crate::card::CardInstance) -> i32 {
    use crate::card::{EventKind, EventScope};
    use crate::effect::{Effect, Selector, Value};
    let total = std::cell::Cell::new(0i32);
    for t in &c.definition.triggered_abilities {
        if t.event.kind == EventKind::Attacks && t.event.scope == EventScope::SelfSource {
            t.effect.any_nested(&|e| {
                if let Effect::PumpPT { what: Selector::This, power: Value::Const(n), .. } = e {
                    total.set(total.get().saturating_add(*n));
                }
                false
            });
        }
    }
    total.get()
}

/// CR 508.1a — `pick` if `seat` may attack it, else the most hostile seat it
/// may attack. Mystic Barrier bars all but one opponent: aimed at a barred
/// seat, every creature failed the declaration gate and a 947-creature board
/// never attacked (eight-seat pod, seed 23081 game 50). A duel keeps `pick`.
pub(crate) fn attackable_or(state: &GameState, seat: usize, pick: usize) -> usize {
    if state.players.len() <= 2 {
        return pick;
    }
    let open = state.attackable_players_for(seat);
    if open.is_empty() || open.contains(&pick) {
        return pick;
    }
    open.into_iter()
        .min_by_key(|&d| (std::cmp::Reverse(state.hostile_opponent_score(seat, d)), d))
        .unwrap_or(pick)
}

/// CR 508.1g — re-aim each attacker whose declared player (or planeswalker)
/// costs a tax at the cheapest defender it may legally attack instead. A
/// goader comes after
/// every other *free* seat but before a taxed one: CR 508.1d never obliges
/// the tax, so a goaded creature whose non-goaders are all taxed attacks its
/// goader (CR 701.15b) — the taxed pick left it to be dropped and the empty
/// batch rejected (5-seat pod, seed 777042). Returns whether any attack
/// moved. A duel has one defender and never moves.
pub(crate) fn retarget_taxed_attacks(
    state: &GameState,
    seat: usize,
    statics: u32,
    keyword_tax: &impl Fn(CardId) -> u32,
    attacks: &mut [Attack],
) -> bool {
    if state.players.len() <= 2 {
        return false;
    }
    let defenders = state.attackable_players_for(seat);
    let tax = |a: &Attack| state.attack_tax_for(std::slice::from_ref(a), statics, keyword_tax);
    let mut moved = false;
    for a in attacks.iter_mut() {
        // A walker attack re-aims too (Ghostly Prison taxes its controller's
        // planeswalkers): a forced Toski aimed at a taxed walker with a free
        // seat open was trimmed and the batch rejected (3-seat pod, seed
        // 785089). A lured walker (CR 508.1d) keeps its attacker.
        match a.target {
            AttackTarget::Player(_) => {}
            AttackTarget::Planeswalker(pw)
                if state.attack_lure_of(seat) != Some(pw) && state.creature_lure_of(seat, a.attacker) != Some(pw) => {}
            _ => continue,
        }
        let now = tax(a);
        if now == 0 {
            continue;
        }
        let Some(c) = state.battlefield.find_by_id(a.attacker) else { continue };
        let kws = state.computed_permanent(a.attacker).map(|cp| cp.keywords().to_vec()).unwrap_or_default();
        let best = defenders
            .iter()
            .copied()
            // CR 508.1 — never onto a seat a defender-reading prohibition bars
            // (Storm, Windrider's "creatures with flying can't attack you"):
            // a flyer moved off a Propaganda seat there sank the batch (4-seat
            // pod, seed 804070, fourteen refused declarations).
            .filter(|&d| {
                state.attacker_target_block(seat, a.attacker, &kws, Some(d)).is_none()
                    && state
                        .attack_target_prohibited(&Attack { attacker: a.attacker, target: AttackTarget::Player(d) }, statics)
                        .is_none()
            })
            .map(|d| {
                let cost = tax(&Attack { attacker: a.attacker, target: AttackTarget::Player(d) });
                (cost > 0, state.goaded_by_player(c, d), cost, d)
            })
            .min();
        if let Some((_, _, cost, d)) = best
            && cost < now
        {
            a.target = AttackTarget::Player(d);
            moved = true;
        }
    }
    moved
}

/// CR 508.1g — how much of a pre-combat "you may pay {X}" (`max` X at most)
/// `seat` leaves unpaid so the attack it plans can still pay its tax. Numa,
/// Joraga Chieftain's beginning-of-combat {X}{X} tapped its seat out under
/// Ghostly Prison every turn and its 4,000-power Elf never attacked again:
/// 1,459 frozen turns, `--pod-decks 605,3041,5751,5998 --seed 15255`.
/// 0 off `seat`'s turn, from declare attackers on, and on an untaxed board.
pub(crate) fn x_held_for_attack_tax(state: &GameState, seat: usize, max: u32) -> u32 {
    use crate::game::types::TurnStep;
    if max == 0 || !state.on_active_team(seat) || state.step > TurnStep::BeginCombat {
        return 0;
    }
    let statics = crate::game::combat::attack_static_scan(state);
    if !state.attack_tax_possible(statics) {
        return 0;
    }
    let attacks = super::bot::pick_attacks(state, seat);
    let keyword_tax = |id: CardId| {
        state.computed_permanent(id).map(|cp| state.attack_block_keyword_tax(id, cp.keywords(), true)).unwrap_or(0)
    };
    let tax = state.attack_tax_for(&attacks, statics, keyword_tax);
    if tax == 0 {
        return 0;
    }
    // Mana an X costs, as the ask's `max` implies it ({X}{X} is two).
    let per_x = (super::bot::mana_upper_bound(state, seat) / max).max(1);
    tax.div_ceil(per_x).min(max)
}

/// CR 508.1g / 119.4 — a declaration under a life tax (Sivitri) that would
/// cost `seat` its life, or more life than it has, loses taxed attackers from
/// the back until it costs less than its life total. Without a life tax up anywhere
/// the declaration is returned untouched.
pub(crate) fn trim_life_taxed_attacks(state: &GameState, seat: usize, mut attacks: Vec<Attack>) -> Vec<Attack> {
    let life = state.players[seat].life;
    while state.attack_life_tax_for(&attacks) as i32 >= life {
        let Some(i) = attacks.iter().rposition(|a| state.attack_life_tax_for(std::slice::from_ref(a)) > 0) else { break };
        attacks.remove(i);
    }
    attacks
}

/// CR 615.1 / 702.16 — a face attack at a player no damage from `seat` reaches
/// (Solitary Confinement, Glacial Chasm; Noble Heritage's protection from
/// that player, CR 702.16j) deals nothing, so
/// the attacker stays home rather than tap to be blocked. Kept: an attacker
/// the rules oblige (CR 508.1d), one with its own "whenever this attacks"
/// trigger, and one attacker for a seat-wide "whenever you attack". 925
/// Goblins swung into Noble Heritage's protection for 150 turns (6-seat pod,
/// seed 31095 game 222, 365 s). Kept whole if the engine refuses the trimmed set.
pub(crate) fn drop_shielded_face_attacks(
    state: &GameState,
    seat: usize,
    mut attacks: Vec<Attack>,
) -> Vec<Attack> {
    use crate::effect::{EventKind, EventScope};
    let shielded = |a: &Attack| matches!(a.target, AttackTarget::Player(d) if state.no_damage_reaches(d, seat));
    if !attacks.iter().any(shielded) {
        return attacks;
    }
    let own_trigger = |id: CardId| {
        state.battlefield_find(id).is_some_and(|c| {
            c.definition
                .triggered_abilities
                .iter()
                .any(|t| t.event.kind == EventKind::Attacks && t.event.scope == EventScope::SelfSource)
        })
    };
    let forced = super::bot::forced_attacks(state);
    let before = attacks.clone();
    attacks.retain(|a| !shielded(a) || forced.iter().any(|f| f.attacker == a.attacker) || own_trigger(a.attacker));
    if attacks.is_empty()
        && state.battlefield.iter().any(|c| {
            c.controller == seat
                && c.definition.triggered_abilities.iter().any(|t| t.event.kind == EventKind::YouAttack)
        })
    {
        attacks.push(before[0]);
    }
    if attacks.len() == before.len() {
        return attacks;
    }
    if !attacks.is_empty() && !state.would_accept(crate::game::GameAction::DeclareAttackers(attacks.clone())) {
        return before;
    }
    attacks
}

/// A defender whose board prohibits *some* attackers ("creatures with power
/// 2 or less can't attack you") — the spill would have to ask which, so it
/// leaves that seat alone.
fn cant_be_spilled_at(state: &GameState, seat: usize, d: usize) -> bool {
    use crate::effect::StaticEffect;
    // Island Sanctuary's shield is the same shape: only some attackers may go.
    state.players[d].attackable_only_by_until_next_turn.is_some()
        || state.no_damage_reaches(d, seat)
        || state.battlefield.iter().any(|c| {
        c.controller == d
            && state.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect.ungated(), StaticEffect::CreaturesCantAttackController { .. }))
    })
}

/// CR 508.1 — an attack a defender-reading prohibition bars (Island
/// Sanctuary's shield, a filtered "can't attack you") re-aims at another
/// player the attacker may attack, or the attacker stays home. A barred
/// attack used to sink the whole declaration, so the seat attacked with
/// nothing — two Sanctuary seats passed for 3,000 turns (8-seat pod, seed
/// 31664). Commander games only — except Angelic Arbiter's bar, which closes
/// every defender in any format; a declaration nothing bars is untouched.
pub(crate) fn reaim_prohibited_attacks(state: &GameState, seat: usize, mut attacks: Vec<Attack>) -> Vec<Attack> {
    // CR 508.1 — under an opponent's Angelic Arbiter a seat that cast a spell
    // can't attack with creatures at all, so a duel declaration was refused.
    if !attacks.is_empty() && state.cast_bars_attacks(seat) {
        return Vec::new();
    }
    if state.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
        return attacks;
    }
    let statics = crate::game::combat::attack_static_scan(state);
    let defenders = state.attackable_players_for(seat);
    // A seat no creature may attack (The Second Doctor's "can't attack you or
    // permanents you control during their next turn", CR 508.1): the
    // planner's fallback defender can be one (6-seat pod, seed 778020).
    // So can an attacker's own per-defender bar (Chaos Dragon's "can't attack
    // those players", CR 508.1a; seed 779101, thirteen rejected declarations).
    let barred = |a: &Attack| {
        let defender = match a.target {
            AttackTarget::Player(d) => Some(d),
            AttackTarget::Planeswalker(pw) => state.battlefield_find(pw).map(|c| c.controller),
            AttackTarget::Battle(_) => None,
        };
        let own_bar = |d: usize| {
            let kws = state.computed_permanent(a.attacker).map(|cp| cp.keywords().to_vec()).unwrap_or_default();
            state.attacker_target_block(seat, a.attacker, &kws, Some(d)).is_some()
        };
        defender.is_some_and(|d| !defenders.contains(&d) || own_bar(d))
            || state.attack_target_prohibited(a, statics).is_some()
    };
    // CR 508.1d / 701.15b — an attack obeys as many defender-naming
    // requirements as any other it could make: a goaded creature at its goader
    // while another seat is open sank the batch (6-seat pod, seed 779124).
    let requirements = state.any_goad_present() || !state.attack_player_requirements.is_empty();
    let obeys = |a: &Attack| !requirements || state.attack_target_obeys_most(seat, a.attacker, a.target);
    if !attacks.iter().any(|a| barred(a) || !obeys(a)) {
        return attacks;
    }
    attacks.retain_mut(|a| {
        if !barred(a) && obeys(a) {
            return true;
        }
        let kws = state.computed_permanent(a.attacker).map(|cp| cp.keywords().to_vec()).unwrap_or_default();
        let open = defenders
            .iter()
            .map(|&d| Attack { attacker: a.attacker, target: AttackTarget::Player(d) })
            .find(|c| {
                let AttackTarget::Player(d) = c.target else { return false };
                state.attacker_target_block(seat, a.attacker, &kws, Some(d)).is_none()
                    && state.attack_target_prohibited(c, statics).is_none()
                    && obeys(c)
            });
        match open {
            Some(c) => {
                *a = c;
                true
            }
            // No open seat obeys more: an attack only short of the most stays.
            None => !barred(a),
        }
    });
    attacks
}

/// CR 506.2 — a per-defender attacker cap (Crawlspace's "no more than two
/// creatures can attack you", Tomik's "no more than one creature can attack
/// this planeswalker") rejects the whole declaration when exceeded, so an
/// attack past a full defender re-aims at a player with room, or stays home
/// (8-seat pod, seed 2941252: three declarations at Tomik's walkers sunk).
/// Commander games only; with no cap on the board nothing is touched.
pub(crate) fn fit_attacker_caps(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    fit_attacker_caps_with(state, seat, attacks, true)
}

/// [`fit_attacker_caps`]; `reaim: false` only sends the excess home — the
/// final pass after the settle's re-aims, which can refill a capped seat.
fn fit_attacker_caps_with(state: &GameState, seat: usize, mut attacks: Vec<Attack>, reaim: bool) -> Vec<Attack> {
    use crate::game::combat::attack_static;
    if state.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
        return attacks;
    }
    let statics = crate::game::combat::attack_static_scan(state);
    if statics & attack_static::ATTACKER_CAP == 0 {
        return attacks;
    }
    let cap_of = |t: AttackTarget| match t {
        AttackTarget::Player(d) => state.attacker_cap_against(d),
        AttackTarget::Planeswalker(pw) => {
            state.attacker_cap_at_planeswalker(pw)
        }
        AttackTarget::Battle(_) => None,
    };
    // The cap keeps the strongest: a 1/1 Spirit took Crawlspace's second slot
    // over an army of anthem-pumped creatures, 113 turns into a 677-life seat
    // (8 seats 32762 g2189). Only an over-cap defender's attacks reorder.
    let over = |t: AttackTarget| cap_of(t).is_some_and(|cap| attacks.iter().filter(|a| a.target == t).count() > cap);
    let slots: Vec<usize> = (0..attacks.len()).filter(|&i| over(attacks[i].target)).collect();
    if !slots.is_empty() {
        let power = |a: &Attack| state.battlefield_find(a.attacker).map_or(0, |c| super::heuristic_pt::power(state, c));
        let mut capped: Vec<Attack> = slots.iter().map(|&i| attacks[i]).collect();
        capped.sort_by_key(|a| std::cmp::Reverse(power(a)));
        for (&i, a) in slots.iter().zip(capped) {
            attacks[i] = a;
        }
    }
    let defenders = state.attackable_players_for(seat);
    let mut taken: Vec<(AttackTarget, usize)> = Vec::new();
    let room = |taken: &[(AttackTarget, usize)], t: AttackTarget| {
        let n = taken.iter().find(|(k, _)| *k == t).map_or(0, |&(_, n)| n);
        cap_of(t).is_none_or(|cap| n < cap)
    };
    attacks.retain_mut(|a| {
        if !room(&taken, a.target) {
            if !reaim {
                return false;
            }
            let kws = state.computed_permanent(a.attacker).map(|cp| cp.keywords().to_vec()).unwrap_or_default();
            let open = defenders.iter().map(|&d| AttackTarget::Player(d)).find(|&t| {
                let AttackTarget::Player(d) = t else { return false };
                room(&taken, t)
                    && state.attacker_target_block(seat, a.attacker, &kws, Some(d)).is_none()
                    && state.attack_target_prohibited(&Attack { attacker: a.attacker, target: t }, statics).is_none()
            });
            match open {
                Some(t) => a.target = t,
                None => return false,
            }
        }
        match taken.iter_mut().find(|(k, _)| *k == a.target) {
            Some((_, n)) => *n += 1,
            None => taken.push((a.target, 1)),
        }
        true
    });
    attacks
}

/// The last pass over a Commander seat's declaration: the stages after the
/// greedy pick (re-aims, free attackers, pressure trades, caps) can aim an
/// attacker at a taxed seat or leave a lone attacker that can't attack
/// alone, and either sinks the whole declaration. CR 508.1g — the tax is
/// trimmed once more on the final aims (7-seat pod, seed 792037); CR 508.1c —
/// a lone "can't attack alone" attacker stays home (8-seat pod, seed 794095).
pub(crate) fn settle_declaration(state: &GameState, seat: usize, mut attacks: Vec<Attack>) -> Vec<Attack> {
    use crate::card::{Keyword, KeywordSlice};
    if attacks.is_empty() || state.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
        return attacks;
    }
    // CR 506.2 / 508.1b — a walker aim the engine refuses (Gideon, the
    // Oathsworn's seat, 6-seat pod 809022) goes at a live player instead, and
    // CR 508.1 — an attacker added after the re-aim (free attackers, pressure
    // trades) gets it too (a barred Lightning Rager, 6-seat pod 809141).
    let restriction = state.attack_restriction();
    for a in attacks.iter_mut() {
        if let AttackTarget::Planeswalker(pw) = a.target
            && !state.planeswalker_attackable(seat, pw, a.attacker, restriction)
        {
            let owner = state.battlefield_find(pw).map_or(seat, |c| c.controller);
            a.target = AttackTarget::Player(attackable_or(state, seat, owner));
        }
    }
    let mut attacks = reaim_prohibited_attacks(state, seat, attacks);
    let statics = crate::game::combat::attack_static_scan(state);
    super::bot::trim_attacks_to_payable_tax(state, seat, statics, &mut attacks);
    // CR 506.2 — the re-aims above can refill a seat the cap pass emptied
    // (Crawlspace-style cap, 6-seat pod, seed 4505111): the excess stays home.
    let mut attacks = fit_attacker_caps_with(state, seat, attacks, false);
    if let [only] = attacks.as_slice()
        && state.computed_permanent(only.attacker).is_some_and(|cp| {
            cp.keywords().has_kw(&Keyword::CantAttackAlone) || cp.keywords().has_kw(&Keyword::CantAttackOrBlockAlone)
        })
    {
        attacks.clear();
    }
    drop_unpartnered(state, &mut attacks);
    attacks
}

/// CR 508.1c — an attacker short of the others it must attack beside (Orcish
/// Conscripts) stays home, until the declaration stands.
pub(crate) fn drop_unpartnered(state: &GameState, attacks: &mut Vec<Attack>) {
    while let Some(i) = attacks.iter().position(|a| {
        state
            .computed_permanent(a.attacker)
            .is_some_and(|cp| crate::game::combat::attack_partners(cp.keywords()) >= attacks.len())
    }) {
        attacks.remove(i);
    }
}

/// The error the engine would refuse `action` with, tried on a copy.
fn refusal(state: &GameState, action: crate::game::GameAction) -> Option<crate::game::GameError> {
    state.clone().perform_action_inner(action).err()
}

/// CR 508.1 — `attacks` less every attacker the engine names as unable: an
/// attack cost nobody can pay (Floodtide Serpent, Hollow Warrior, Leviathan) or
/// a restriction the picker didn't read. A refused declaration is refused
/// whole, so one such creature cost its seat the combat. Commander games.
pub(crate) fn accepted_attacks(state: &GameState, attacks: Vec<Attack>) -> Vec<Attack> {
    use crate::game::{GameAction, GameError};
    if attacks.is_empty() || !state.commander_game() {
        return attacks;
    }
    let mut kept = attacks.clone();
    while !kept.is_empty() {
        match refusal(state, GameAction::DeclareAttackers(kept.clone())) {
            None => return kept,
            Some(GameError::CannotAttack(id)) if kept.iter().any(|a| a.attacker == id) => {
                kept.retain(|a| a.attacker != id);
            }
            Some(_) => return attacks,
        }
    }
    kept
}

/// [`accepted_attacks`] for blocks (CR 509.1): Okk without a bigger blocker
/// beside it, Hollow Warrior with nothing to tap.
pub(crate) fn drop_refused_blocks(state: &GameState, blocks: &mut Vec<(CardId, CardId)>) {
    use crate::game::{GameAction, GameError};
    if !state.commander_game() {
        return;
    }
    let mut kept = blocks.clone();
    while !kept.is_empty() {
        match refusal(state, GameAction::DeclareBlockers(kept.clone())) {
            None => break,
            Some(GameError::CannotBlock(id)) if kept.iter().any(|b| b.0 == id) => kept.retain(|b| b.0 != id),
            Some(_) => return,
        }
    }
    *blocks = kept;
}

/// CR 704.5b / 121.4 — an attacker whose own "whenever this attacks" trigger
/// would empty `seat`'s library stays home (a stolen Grizzlegom read 33 Islands
/// over 33 cards, two Overlord attack triggers added Everywhere lands first,
/// and it decked its new controller: 6-seat pod, seed 31128 game 848). The
/// count is read now, per extra fire; a Laboratory Maniac keeps it.
/// Kept whole if the engine refuses the trimmed set (a forced attacker).
pub(crate) fn drop_decking_attacks(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    use crate::card::{EventKind, EventScope};
    use crate::effect::{Effect, PlayerRef as P, Selector};
    let Some(lib) = state.players.get(seat).map(|p| p.library.len() as i64) else { return attacks };
    if attacks.is_empty() || super::bot::wins_on_empty_draw(state, seat) {
        return attacks;
    }
    let draws_of = |id: CardId| -> i64 {
        let Some(c) = state.battlefield_find(id) else { return 0 };
        let mut ctx = crate::game::effects::EffectContext::for_spell(seat, None, 0, 0);
        ctx.source = Some(id);
        let n = std::cell::Cell::new(0i64);
        for t in c.definition.triggered_abilities.iter().filter(|t| t.event.kind == EventKind::Attacks && t.event.scope == EventScope::SelfSource) {
            t.effect.any_nested(&|e| {
                if let Effect::Draw { who: Selector::You | Selector::Player(P::You | P::EachPlayer), amount } = e {
                    n.set(n.get() + state.evaluate_value(amount, &ctx).max(0) as i64);
                }
                false
            });
        }
        if n.get() == 0 {
            return 0;
        }
        let fires = 1 + crate::game::actions::ally_trigger_extra_fires(state, seat, id) + state.attack_trigger_extra_fires(seat);
        n.get() * fires as i64
    };
    let mut drawn = 0i64;
    let kept: Vec<Attack> = attacks
        .iter()
        .copied()
        .filter(|a| {
            let n = draws_of(a.attacker);
            (n == 0 || drawn + n < lib) && {
                drawn += n;
                true
            }
        })
        .collect();
    if kept.len() == attacks.len() || !state.would_accept(crate::game::GameAction::DeclareAttackers(kept.clone())) {
        return attacks;
    }
    kept
}

/// CR 104.4a / 614.1 — under an opponent's Tainted Remedy (`seat`'s life gain
/// becomes loss) lifelink attackers whose combat damage (strikes and `seat`'s
/// damage multipliers counted) would take `seat`'s life stay home, the biggest
/// first: a 4-life seat swung 13 lifelink power alongside its lethal infect and
/// drew the table (8 seats 32755 game 28). Kept whole if the engine refuses.
pub(crate) fn drop_self_draining_lifelinkers(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    use crate::card::{Keyword, KeywordSlice};
    if attacks.is_empty() || !state.commander_game() || !state.life_gain_becomes_loss_now(seat) {
        return attacks;
    }
    let factor = super::x_self_harm::damage_factor(state, seat);
    let drain = |id: CardId| -> i32 {
        let Some(cp) = state.computed_permanent(id) else { return 0 };
        let kw = cp.keywords();
        if !kw.has_kw(&Keyword::Lifelink) {
            return 0;
        }
        let strikes = if kw.has_kw(&Keyword::DoubleStrike) { 2 } else { 1 };
        cp.power.max(0).saturating_mul(strikes).saturating_mul(factor)
    };
    let life = state.effective_life(seat);
    let mut total: i32 = attacks.iter().map(|a| drain(a.attacker)).fold(0, i32::saturating_add);
    if total < life {
        return attacks;
    }
    let mut kept = attacks.clone();
    while total >= life {
        let Some((i, d)) = kept.iter().enumerate().map(|(i, a)| (i, drain(a.attacker))).filter(|&(_, d)| d > 0).max_by_key(|&(i, d)| (d, std::cmp::Reverse(i)))
        else {
            break;
        };
        kept.remove(i);
        total -= d;
    }
    if !state.would_accept(crate::game::GameAction::DeclareAttackers(kept.clone())) {
        return attacks;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::multi_player_game;
    use crate::game::types::TurnStep;

    /// CR 104.4a — at 4 life under an opponent's Tainted Remedy, a 4-power
    /// lifelinker stays home and a vanilla bear still swings; a 3-power one
    /// (3 < 4) goes too (8 seats 32755 game 28).
    #[test]
    fn a_lifelinker_that_drains_its_controller_under_tainted_remedy_stays_home() {
        let (mut g, bears) = table([4, 20, 20, 20]);
        let cmdr = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        g.add_card_to_battlefield(1, crate::catalog::tainted_remedy());
        let link = g.add_card_to_battlefield(0, crate::catalog::vampire_nighthawk());
        for &id in bears.iter().chain([&link]) {
            g.clear_sickness(id);
        }
        g.battlefield_find_mut(link).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 2);
        let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
        assert_eq!(drop_self_draining_lifelinkers(&g, 0, vec![at(bears[0]), at(link)]), vec![at(bears[0])], "4 at 4 life");
        let _ = g.battlefield_find_mut(link).unwrap().remove_counters(crate::card::CounterType::PlusOnePlusOne, 1);
        assert_eq!(drop_self_draining_lifelinkers(&g, 0, vec![at(bears[0]), at(link)]).len(), 2, "3 at 4 life");
    }

    fn table(lives: [i32; 4]) -> (GameState, Vec<CardId>) {
        let mut g = multi_player_game(4);
        for (p, life) in lives.into_iter().enumerate() {
            g.players[p].life = life;
        }
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        let bears = (0..6).map(|_| g.add_card_to_battlefield(0, crate::catalog::grizzly_bears())).collect();
        (g, bears)
    }

    fn aimed(out: &[Attack]) -> [usize; 4] {
        let mut n = [0; 4];
        for a in out {
            if let AttackTarget::Player(p) = a.target {
                n[p] += 1;
            }
        }
        n
    }

    /// CR 508.1 / 509.1 — a creature whose attack or block cost can't be paid
    /// stays home and the rest still go (pod seeds 33200-33221: Floodtide
    /// Serpent, Hollow Warrior and Okk sank whole declarations).
    #[test]
    fn a_refused_attacker_or_blocker_leaves_the_rest_standing() {
        let (mut g, bears) = table([20; 4]);
        let cmdr = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        let serpent = g.add_card_to_battlefield(0, crate::catalog::floodtide_serpent());
        for &c in bears.iter().chain([&serpent]) {
            g.clear_sickness(c);
        }
        let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
        g.priority.player_with_priority = 0;
        let kept = accepted_attacks(&g, vec![at(serpent), at(bears[0]), at(bears[1])]);
        assert_eq!(kept, vec![at(bears[0]), at(bears[1])]);
        g.add_card_to_battlefield(0, crate::catalog::glorious_anthem());
        assert_eq!(accepted_attacks(&g, vec![at(serpent), at(bears[0])]).len(), 2, "an enchantment to return");
        // Okk (4/4) blocks only beside something bigger.
        let okk = g.add_card_to_battlefield(1, crate::catalog::okk());
        let elf = g.add_card_to_battlefield(1, crate::catalog::llanowar_elves());
        g.perform_action(crate::game::GameAction::DeclareAttackers(kept)).unwrap();
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        let mut blocks = vec![(okk, bears[0]), (elf, bears[1])];
        drop_refused_blocks(&g, &mut blocks);
        assert_eq!(blocks, vec![(elf, bears[1])]);
    }

    /// CR 704.5b / 121.4 — bug fix (6-seat pod, seed 31128 game 848): a
    /// Grizzlegom over five Islands draws five on attack, so with five cards
    /// in library it stays home (other attack triggers can add Islands first —
    /// 848's did); with six it attacks. Its draw is a `Value` the cast-time
    /// decking guard never read.
    #[test]
    fn cr_704_5b_an_attack_trigger_that_decks_us_stays_home() {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        let griz = g.add_card_to_battlefield(0, crate::catalog::lookup_by_name("Grizzlegom, Hurloon Hero").expect("Grizzlegom"));
        g.clear_sickness(griz);
        g.players[0].commanders.push(griz);
        for _ in 0..5 {
            g.add_card_to_battlefield(0, crate::catalog::island());
        }
        g.players[0].library.clear();
        for _ in 0..5 {
            g.add_card_to_library(0, crate::catalog::island());
        }
        let attack = vec![Attack { attacker: griz, target: AttackTarget::Player(1) }];
        assert!(drop_decking_attacks(&g, 0, attack.clone()).is_empty(), "five draws empty five cards");
        g.add_card_to_library(0, crate::catalog::island());
        assert_eq!(drop_decking_attacks(&g, 0, attack.clone()), attack, "a card to spare");
    }

    /// CR 615.1 — bug fix (6-seat pod, seed 31095 game 222): a seat behind
    /// Solitary Confinement takes no damage, so the bears go at the seats that
    /// do, though it is on 4 life.
    #[test]
    fn cr_615_1_attacks_skip_a_seat_that_prevents_all_damage() {
        let (mut g, bears) = table([40, 4, 40, 40]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        g.add_card_to_battlefield(1, crate::catalog::solitary_confinement());
        g.priority.player_with_priority = 0;
        let out = crate::server::bot::pick_attacks(&g, 0);
        assert!(!out.is_empty(), "the bears attack");
        assert_eq!(aimed(&out)[1], 0, "{out:?}");
        // CR 702.16j — protection from seat 0 (Noble Heritage) is the same wall.
        let (mut g, bears) = table([40, 40, 4, 40]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        g.players[2].protected_from_seats_until_next_turn = 1;
        g.priority.player_with_priority = 0;
        let out = crate::server::bot::pick_attacks(&g, 0);
        assert!(!out.is_empty(), "the bears attack");
        assert_eq!(aimed(&out)[2], 0, "{out:?}");
    }

    /// CR 615.1 / 508.1d — in a duel against Solitary Confinement only the
    /// must-attacker (Juggernaut) still swings; the bears stay home.
    #[test]
    fn cr_615_1_a_fully_shielded_duel_opponent_is_attacked_only_by_force() {
        let mut g = multi_player_game(2);
        g.add_card_to_battlefield(1, crate::catalog::solitary_confinement());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let jugg = g.add_card_to_battlefield(0, crate::catalog::juggernaut());
        g.clear_sickness(bear);
        g.clear_sickness(jugg);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
        assert_eq!(drop_shielded_face_attacks(&g, 0, vec![at(bear), at(jugg)]), vec![at(jugg)]);
        assert!(drop_shielded_face_attacks(&g, 0, vec![at(bear)]).is_empty());
    }

    /// CR 508.1a — under Mystic Barrier (right) seat 0 may attack only seat 3,
    /// so the bot swings there even though seat 1 is the softer target.
    #[test]
    fn cr_508_1a_a_barrier_aims_the_attack_at_the_one_open_seat() {
        let (mut g, bears) = table([40, 4, 40, 40]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        let barrier = g.add_card_to_battlefield(1, crate::catalog::mystic_barrier());
        g.battlefield_find_mut(barrier).unwrap().modes_chosen = vec![1];
        g.priority.player_with_priority = 0;
        assert_eq!(g.attackable_players_for(0), vec![3]);
        let out = crate::server::bot::pick_attacks(&g, 0);
        assert!(!out.is_empty(), "the bears attack");
        assert_eq!(aimed(&out), [0, 0, 0, out.len()]);
    }

    /// CR 508.1b — each attacker picks its own defender: two 2/2s finish a
    /// seat on 4, so the surplus goes at the next seat on 4 rather than
    /// piling on; the 40-life seat can't be finished and gets none of it.
    #[test]
    fn cr_508_1b_overkill_spills_to_the_next_opponent() {
        let (g, bears) = table([40, 4, 4, 40]);
        let mut out = Vec::new();
        spread_face_attacks(&g, 0, 1, bears, &mut out);
        assert_eq!(aimed(&out), [0, 4, 2, 0]);
    }

    /// An untapped creature is one blocker's margin: seat 2 now needs three.
    #[test]
    fn cr_508_1b_spill_leaves_a_blockers_margin() {
        let (mut g, bears) = table([40, 4, 4, 40]);
        g.add_card_to_battlefield(2, crate::catalog::grizzly_bears());
        let mut out = Vec::new();
        spread_face_attacks(&g, 0, 1, bears, &mut out);
        assert_eq!(aimed(&out), [0, 3, 3, 0]);
    }

    /// Not lethal on the chosen defender or anyone else → everything stays
    /// on it.
    #[test]
    fn no_kill_no_spill() {
        let (g, bears) = table([40, 40, 40, 40]);
        let mut out = Vec::new();
        spread_face_attacks(&g, 0, 1, bears, &mut out);
        assert_eq!(aimed(&out), [0, 6, 0, 0]);
    }

    /// CR 104.3a / 508.1b — the chosen defender can't be finished, so the
    /// attack finishes the two seats on 4 and the rest stays on it (everything
    /// used to stay on it).
    #[test]
    fn cr_508_1b_an_unfinishable_defender_still_lets_the_others_be_finished() {
        let (g, bears) = table([40, 40, 4, 4]);
        let mut out = Vec::new();
        spread_face_attacks(&g, 0, 1, bears, &mut out);
        assert_eq!(aimed(&out), [0, 2, 2, 2]);
    }

    /// CR 613.4 / 506.2 — bug fix (7 seats 32364 game 1358): the walker
    /// redirect ranked attackers by printed power, so the Colossus-Hammered
    /// Bear (12) went at a 2-loyalty Jace beside a plain Bear. In a Commander
    /// game the plain Bear takes the walker and the 12 goes face.
    #[test]
    fn cr_613_4_the_walker_redirect_reads_computed_power() {
        let mut g = multi_player_game(3);
        let big = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let small = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let hammer = g.add_card_to_battlefield(0, crate::catalog::colossus_hammer());
        g.battlefield_find_mut(hammer).unwrap().attached_to = Some(big);
        let jace = g.add_card_to_battlefield(1, crate::catalog::jace_beleren());
        g.battlefield_find_mut(jace).unwrap().counters.insert(crate::card::CounterType::Loyalty, 2);
        g.players[0].commanders.push(small);
        for id in [big, small] {
            g.clear_sickness(id);
        }
        g.players[1].life = 12;
        g.monarch = Some(1);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let attacks = crate::server::bot::pick_attacks(&g, 0);
        let aim = |id| attacks.iter().find(|a| a.attacker == id).map(|a| a.target);
        assert_eq!(aim(small), Some(AttackTarget::Planeswalker(jace)), "{attacks:?}");
        assert_eq!(aim(big), Some(AttackTarget::Player(1)), "{attacks:?}");
    }

    /// CR 508.1d / 508.1g — a Juggernaut must attack if able, and it is able:
    /// Ghostly Prison taxes only attacks on *its* controller. With no mana the
    /// planner used to aim it at the Prison, drop it for the tax, and have the
    /// empty declaration rejected — the bot's whole combat, twice in 40
    /// eighteen-seat games.
    #[test]
    fn a_must_attacker_goes_around_a_tax_it_cannot_pay() {
        let mut g = multi_player_game(3);
        g.add_card_to_battlefield(1, crate::catalog::ghostly_prison());
        let jugg = g.add_card_to_battlefield(0, crate::catalog::juggernaut());
        g.clear_sickness(jugg);
        g.monarch = Some(1); // the planner's defender is the Prison's controller
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let attacks = crate::server::bot::pick_attacks(&g, 0);
        assert_eq!(
            attacks.iter().find(|a| a.attacker == jugg).map(|a| a.target),
            Some(AttackTarget::Player(2)),
            "{attacks:?}"
        );
        let mut g2 = g.clone();
        g2.declare_attackers(attacks).expect("a legal declaration");
    }

    /// CR 508.1d / 701.15b — bug fix (seed 777042): a Bear goaded by seat 1
    /// with seat 2 behind Ghostly Prison and no mana attacks its goader, which
    /// costs nothing, instead of being dropped for the tax and sinking the
    /// declaration.
    #[test]
    fn cr_701_15b_a_goaded_attacker_falls_back_to_its_free_goader() {
        let (mut g, bears) = table([40; 4]);
        g.players[3].eliminated = true;
        g.clear_sickness(bears[0]);
        g.add_card_to_battlefield(2, crate::catalog::ghostly_prison());
        let ctx = crate::game::effects::EffectContext::for_ability(CardId(0), 1, None);
        g.resolve_effect(&crate::effect::Effect::Goad { what: crate::effect::Selector::ExactObjects(vec![bears[0]]) }, &ctx)
            .unwrap();
        let statics = crate::game::combat::attack_static_scan(&g);
        let mut attacks = vec![Attack { attacker: bears[0], target: AttackTarget::Player(2) }];
        assert!(retarget_taxed_attacks(&g, 0, statics, &|_| 0, &mut attacks));
        assert_eq!(attacks[0].target, AttackTarget::Player(1));
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(attacks)));
    }

    /// CR 508.1g / 508.1d — bug fix (3-seat pod, seed 785089): a must-attacker
    /// aimed at a planeswalker its controller taxes (Onakke Oathkeeper) re-aims
    /// at the free seat instead of being trimmed for the tax it can't pay.
    #[test]
    fn a_taxed_walker_attack_re_aims_at_a_free_seat() {
        let mut g = multi_player_game(3);
        g.add_card_to_battlefield(2, crate::catalog::onakke_oathkeeper());
        let jace = g.add_card_to_battlefield(2, crate::catalog::jace_beleren());
        let jugg = g.add_card_to_battlefield(0, crate::catalog::juggernaut());
        g.clear_sickness(jugg);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let statics = crate::game::combat::attack_static_scan(&g);
        let mut attacks = vec![Attack { attacker: jugg, target: AttackTarget::Planeswalker(jace) }];
        assert!(retarget_taxed_attacks(&g, 0, statics, &|_| 0, &mut attacks));
        assert_eq!(attacks[0].target, AttackTarget::Player(1));
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(attacks)));
    }

    /// CR 506.2 — bug fix (6-seat pod, seed 4505111): the settle pass's
    /// re-aims run after the cap pass, so the settle itself leaves a capped
    /// seat at its cap.
    #[test]
    fn settle_holds_a_seat_to_its_attacker_cap() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        g.add_card_to_battlefield(1, crate::catalog::crawlspace());
        g.priority.player_with_priority = 0;
        let over: Vec<Attack> = bears[..3].iter().map(|&b| Attack { attacker: b, target: AttackTarget::Player(1) }).collect();
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(over.clone())));
        let out = settle_declaration(&g, 0, over);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 506.2 / 301.5 — bug fix (6-seat pod, seed 808174): a Gideon wearing
    /// Luxior "isn't a planeswalker", so no attack aims at it as one.
    #[test]
    fn a_walker_luxior_unmade_is_no_attack_target() {
        let (mut g, bears) = table([40; 4]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        let gideon = g.add_card_to_battlefield(1, crate::catalog::gideon_martial_paragon());
        g.priority.player_with_priority = 0;
        let aimed_at_gideon =
            |g: &GameState| super::super::bot::pick_attacks(g, 0).iter().any(|a| a.target == AttackTarget::Planeswalker(gideon));
        assert!(aimed_at_gideon(&g), "a bare walker draws attackers");
        let luxior = g.add_card_to_battlefield(1, crate::catalog::luxior_giadas_gift());
        g.battlefield_find_mut(luxior).unwrap().attached_to = Some(gideon);
        assert!(!aimed_at_gideon(&g));
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(super::super::bot::pick_attacks(&g, 0))));
    }

    /// CR 508.1 / 508.1g — bug fix (4-seat pod, seed 804070): a taxed flyer
    /// does not re-aim at a cheaper seat whose Storm, Windrider bars flyers.
    #[test]
    fn a_taxed_attack_never_re_aims_at_a_barred_seat() {
        let mut g = multi_player_game(3);
        g.add_card_to_battlefield(1, crate::catalog::ghostly_prison());
        g.add_card_to_battlefield(1, crate::catalog::propaganda());
        g.add_card_to_battlefield(2, crate::catalog::ghostly_prison());
        g.add_card_to_battlefield(2, crate::catalog::storm_windrider());
        let drake = g.add_card_to_battlefield(0, crate::catalog::wind_drake());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(drake);
        g.clear_sickness(bear);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let statics = crate::game::combat::attack_static_scan(&g);
        let mut attacks = vec![
            Attack { attacker: drake, target: AttackTarget::Player(1) },
            Attack { attacker: bear, target: AttackTarget::Player(1) },
        ];
        assert!(retarget_taxed_attacks(&g, 0, statics, &|_| 0, &mut attacks));
        assert_eq!(attacks[0].target, AttackTarget::Player(1), "the flyer can't go to Storm's seat");
        assert_eq!(attacks[1].target, AttackTarget::Player(2), "the bear takes the cheaper seat");
    }

    /// CR 508.1 — bug fix (7-seat pod, seed 788005): under an opponent's
    /// Angelic Arbiter, a seat that cast a spell this turn attacks with
    /// nothing rather than having the whole declaration refused.
    #[test]
    fn angelic_arbiter_after_a_cast_leaves_every_attacker_home() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.clear_sickness(bears[0]);
        g.add_card_to_battlefield(2, crate::catalog::angelic_arbiter());
        g.players[0].spells_cast_this_game_turn = 1;
        let out = reaim_prohibited_attacks(&g, 0, vec![Attack { attacker: bears[0], target: AttackTarget::Player(1) }]);
        assert!(out.is_empty(), "{out:?}");
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1 — bug fix: the Arbiter bar holds in a duel too (no commander
    /// seated), where the re-aim used to pass the refused declaration through.
    #[test]
    fn angelic_arbiter_bars_a_duel_attack_after_a_cast() {
        let mut g = multi_player_game(2);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.add_card_to_battlefield(1, crate::catalog::angelic_arbiter());
        let swing = vec![Attack { attacker: bear, target: AttackTarget::Player(1) }];
        assert_eq!(reaim_prohibited_attacks(&g, 0, swing.clone()), swing, "no cast, no bar");
        g.players[0].spells_cast_this_game_turn = 1;
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(swing.clone())));
        let out = reaim_prohibited_attacks(&g, 0, swing);
        assert!(out.is_empty(), "{out:?}");
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1c — bug fix (8-seat pod, seed 794095): a lone attacker that
    /// can't attack alone, left alone by the stages after the pick, stays home.
    #[test]
    fn settle_keeps_a_lone_cant_attack_alone_creature_home() {
        let (mut g, _) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let kronch = g.add_card_to_battlefield(0, crate::catalog::raging_kronch());
        g.clear_sickness(kronch);
        let lone = vec![Attack { attacker: kronch, target: AttackTarget::Player(1) }];
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(lone.clone())));
        let out = settle_declaration(&g, 0, lone);
        assert!(out.is_empty(), "{out:?}");
    }

    /// CR 506.2 / 508.1b — bug fix (6-seat pod, seed 809022): a walker aim
    /// the engine refuses goes at the permanent's controller instead.
    #[test]
    fn settle_re_aims_a_walker_attack_the_engine_refuses() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.clear_sickness(bears[0]);
        let not_a_walker = g.add_card_to_battlefield(2, crate::catalog::grizzly_bears());
        let aim = vec![Attack { attacker: bears[0], target: AttackTarget::Planeswalker(not_a_walker) }];
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(aim.clone())));
        let out = settle_declaration(&g, 0, aim);
        assert_eq!(out, vec![Attack { attacker: bears[0], target: AttackTarget::Player(2) }]);
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1 — bug fix: a Bear aimed at a player behind Island Sanctuary's
    /// shield re-aims at an open opponent instead of sinking the declaration.
    #[test]
    fn a_shielded_player_s_attackers_re_aim() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        g.players[1].attackable_only_by_until_next_turn =
            Some(std::sync::Arc::new(crate::card::SelectionRequirement::HasKeyword(crate::card::Keyword::Flying)));
        let attacks = vec![
            Attack { attacker: bears[0], target: AttackTarget::Player(1) },
            Attack { attacker: bears[1], target: AttackTarget::Player(2) },
        ];
        let out = reaim_prohibited_attacks(&g, 0, attacks);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|a| a.target != AttackTarget::Player(1)));
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 506.2 — bug fix (seed 2941252): two Bears at a Tomik seat's
    /// planeswalker and three at a Crawlspace seat were one rejected
    /// declaration; the surplus now re-aims at a seat with room or stays home.
    #[test]
    fn cr_506_2_attacks_past_a_defender_s_cap_re_aim() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        for &b in &bears {
            g.clear_sickness(b);
        }
        g.add_card_to_battlefield(1, crate::catalog::tomik_orzhov_lawmage());
        let walker = g.add_card_to_battlefield(1, crate::catalog::jace_beleren());
        g.add_card_to_battlefield(2, crate::catalog::crawlspace());
        g.add_card_to_battlefield(3, crate::catalog::crawlspace());
        let at = |i: usize, target| Attack { attacker: bears[i], target };
        let attacks = vec![
            at(0, AttackTarget::Planeswalker(walker)),
            at(1, AttackTarget::Planeswalker(walker)),
            at(2, AttackTarget::Player(2)),
            at(3, AttackTarget::Player(2)),
            at(4, AttackTarget::Player(2)),
            at(5, AttackTarget::Player(3)),
        ];
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(attacks.clone())));
        let out = fit_attacker_caps(&g, 0, attacks);
        assert_eq!(out.iter().filter(|a| a.target == AttackTarget::Planeswalker(walker)).count(), 1);
        assert_eq!(aimed(&out), [0, 2, 2, 1], "{out:?}");
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 506.2 — bug fix (8 seats 32762 g2189): Crawlspace's two slots go to
    /// the strongest attackers, not the first declared; the rest re-aim.
    #[test]
    fn cr_506_2_a_capped_defender_takes_the_strongest_attackers() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let wurm = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        for &c in bears.iter().chain([&wurm]) {
            g.clear_sickness(c);
        }
        g.add_card_to_battlefield(1, crate::catalog::crawlspace());
        let attacks: Vec<Attack> = [bears[0], bears[1], bears[2], wurm]
            .into_iter()
            .map(|attacker| Attack { attacker, target: AttackTarget::Player(1) })
            .collect();
        let out = fit_attacker_caps(&g, 0, attacks);
        assert!(out.contains(&Attack { attacker: wurm, target: AttackTarget::Player(1) }), "{out:?}");
        assert_eq!(aimed(&out)[1], 2);
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1 — bug fix (seed 778020): The Second Doctor's controller can't
    /// be attacked by a seat that drew off "How Civil of You", and the
    /// planner's fallback aimed there anyway; with seat 2 also banned the
    /// attacker re-aims at seat 3, and with every seat banned it stays home.
    #[test]
    fn cr_508_1_an_attack_on_a_banned_seat_re_aims_or_stays_home() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.clear_sickness(bears[0]);
        g.turn_number = 5;
        g.players[0].next_turn_attack_bans = vec![(1, 4), (2, 4)];
        let at = vec![Attack { attacker: bears[0], target: AttackTarget::Player(1) }];
        let out = reaim_prohibited_attacks(&g, 0, at.clone());
        assert_eq!(out, vec![Attack { attacker: bears[0], target: AttackTarget::Player(3) }]);
        g.players[0].next_turn_attack_bans.push((3, 4));
        assert!(reaim_prohibited_attacks(&g, 0, at).is_empty());
    }

    /// CR 508.1a — bug fix (seed 779101): Chaos Dragon "can't attack those
    /// players" after its roll; the planner aimed it at the barred seat and
    /// the whole declaration was rejected. It re-aims at an open seat.
    #[test]
    fn cr_508_1a_an_attacker_s_own_seat_bar_re_aims() {
        let (mut g, _) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let dragon = g.add_card_to_battlefield(0, crate::catalog::chaos_dragon());
        g.clear_sickness(dragon);
        let grant = crate::effect::Effect::GrantKeyword {
            what: crate::effect::Selector::ExactObjects(vec![dragon]),
            keyword: crate::card::Keyword::CantAttackPlayer(1),
            duration: crate::effect::Duration::EndOfCombat,
        };
        g.resolve_effect(&grant, &crate::game::effects::EffectContext::for_ability(dragon, 0, None)).unwrap();
        let out = reaim_prohibited_attacks(&g, 0, vec![Attack { attacker: dragon, target: AttackTarget::Player(1) }]);
        assert_eq!(out.len(), 1);
        assert_ne!(out[0].target, AttackTarget::Player(1));
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1d / 701.15b — bug fix (seed 779124): a Bear goaded by seat 1
    /// and aimed at seat 1 while seats 2 and 3 are open re-aims at a
    /// non-goader.
    #[test]
    fn cr_701_15b_a_goaded_attack_at_its_goader_re_aims() {
        let (mut g, bears) = table([40; 4]);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.clear_sickness(bears[0]);
        let ctx = crate::game::effects::EffectContext::for_ability(CardId(0), 1, None);
        g.resolve_effect(&crate::effect::Effect::Goad { what: crate::effect::Selector::ExactObjects(vec![bears[0]]) }, &ctx)
            .unwrap();
        let at = vec![Attack { attacker: bears[0], target: AttackTarget::Player(1) }];
        assert!(!g.would_accept(crate::game::GameAction::DeclareAttackers(at.clone())));
        let out = reaim_prohibited_attacks(&g, 0, at);
        assert!(matches!(out[..], [Attack { target: AttackTarget::Player(2 | 3), .. }]), "{out:?}");
        assert!(g.would_accept(crate::game::GameAction::DeclareAttackers(out)));
    }

    /// CR 508.1g — bug fix (seed 15255's 1,459-turn stalemate): before
    /// combat, a pre-combat {X}{X} leaves Ghostly Prison's {2} unpaid, so the
    /// big creature still attacks; off its turn, or untaxed, nothing is held.
    #[test]
    fn cr_508_1g_a_pre_combat_x_leaves_the_attack_tax_unpaid() {
        let mut g = multi_player_game(2);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let giant = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        g.clear_sickness(giant);
        for _ in 0..6 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        g.active_player_idx = 0;
        g.step = TurnStep::BeginCombat;
        g.priority.player_with_priority = 0;
        assert_eq!(x_held_for_attack_tax(&g, 0, 3), 0, "untaxed");
        g.add_card_to_battlefield(1, crate::catalog::ghostly_prison());
        assert_eq!(x_held_for_attack_tax(&g, 0, 3), 1, "one X unit of {{X}}{{X}} covers the {{2}}");
        g.step = TurnStep::DeclareBlockers;
        assert_eq!(x_held_for_attack_tax(&g, 0, 3), 0, "attackers already declared");
        g.step = TurnStep::BeginCombat;
        g.active_player_idx = 1;
        assert_eq!(x_held_for_attack_tax(&g, 0, 3), 0, "not our combat");
    }

    /// CR 702.15b / 104.4a — at 4 life under the defender's Tainted Remedy a
    /// pod seat keeps its lifelinker home; at 40 it swings.
    #[test]
    fn a_lifelink_hit_that_would_kill_its_controller_stays_home_beside_its_commander() {
        let mut g = crate::game::multi_player_game(3);
        let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        g.add_card_to_battlefield(1, crate::catalog::tainted_remedy());
        let mut def = crate::catalog::grizzly_bears();
        def.keywords.push(crate::card::Keyword::Lifelink);
        def.power = 5;
        let lifelinker = g.add_card_to_battlefield(0, def);
        g.clear_sickness(cmdr);
        g.clear_sickness(lifelinker);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let attacks = vec![
            Attack { attacker: lifelinker, target: AttackTarget::Player(1) },
            Attack { attacker: cmdr, target: AttackTarget::Player(1) },
        ];
        g.players[0].life = 4;
        let kept = super::drop_self_draining_lifelinkers(&g, 0, attacks.clone());
        assert_eq!(kept.iter().map(|a| a.attacker).collect::<Vec<_>>(), vec![cmdr]);
        g.players[0].life = 40;
        assert_eq!(super::drop_self_draining_lifelinkers(&g, 0, attacks).len(), 2);
    }
}
