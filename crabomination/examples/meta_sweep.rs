//! Metamorphic sweeps over the whole catalog: no oracle needed, each card is
//! its own.
//!
//!   meta_sweep lki      a trigger or activated ability resolves the same though
//!                       its source left in response (CR 113.7a / 608.2h)
//!   meta_sweep subject  ... or though the permanent that entered did
//!   meta_sweep fizzle   an object whose every target left does nothing (CR 608.2b)
//!   meta_sweep stolen   seat 0's trigger, ability or permanent does the same
//!                       though seat 1 owns the source (CR 109.5)
//!   meta_sweep clone   a creature that became a copy of it does the same (CR 707.2)
//!   meta_sweep twin    an instant or sorcery copied on the stack does what casting
//!                       it twice at the same targets does (CR 707.10)
//!   meta_sweep left    four seats, one of which conceded, play as three (CR 800.4)
//!   meta_sweep rot      a pod plays the same from another chair
//!   meta_sweep asked    seats that are asked, and answer as the engine would for
//!                       them, play as seats that aren't (CR 608.2d)
//!   meta_sweep zone     cast from exile for its cost, a spell does what it does
//!                       from the hand (CR 601.3e)
//!   meta_sweep command  ... or a commander from the command zone (CR 903.8)
//!   meta_sweep flashback, free  ... or from the graveyard with flashback, or
//!                       without paying its mana cost as an effect resolves
//!   meta_sweep escaped, plotted  ... or by an escape, or plotted
//!                       (`WATCHED=1`, for any of these: among permanents that
//!                       hear, tax and discount what is cast and aimed;
//!                       `landed`, `minted`: what enters)
//!   meta_sweep blink    a source that left and came back in response is a new
//!                       object: the same as one back afterwards (CR 400.7)
//!   meta_sweep blinksubj  ... so is the permanent that entered
//!   meta_sweep blinktgt  ... and every permanent it targets (CR 608.2b)
//!   meta_sweep reborn   a permanent that did it once and then blinked does it
//!                       again as another card of its name would (CR 400.7)
//!   meta_sweep shed     ... and what an ability did to its targets is gone from
//!                       them once they blink, this turn and the next
//!   meta_sweep swiped   seat 0's ability stays theirs though seat 1 takes the
//!                       source in response (CR 113.8)
//!   meta_sweep blank    ... or though the source loses its abilities (CR 113.7a)
//!   meta_sweep phased   a source that phased out is as one that left (CR 702.26d)
//!   meta_sweep veiled   a face-down permanent is any other face-down permanent
//!                       (CR 708.2a)
//!   meta_sweep unveiled  ... and turned back up it is what it was (CR 708.8)
//!   meta_sweep textless  one that lost all abilities is one with none printed
//!                       (CR 613.1f)
//!   meta_sweep landed   cast (X = 0) or played, a permanent enters as one put onto
//!                       the battlefield does; "if you cast it" differs rightly
//!   meta_sweep doubled  a keyword printed twice, printed and given, or given
//!                       twice, is two instances (CR 113.2c; one row an event)
//!   meta_sweep second   what a static changes that a second copy doesn't change
//!                       again: leads, where the first found wins
//!   meta_sweep guised   beside a bestowed, an impending and a reconfigured
//!                       creature, a card plays as beside three printed so
//!   meta_sweep unbotted  castable from the hand, and no play of a pod's bot
//!   meta_sweep shunned   a way of playing it that is offered to a person and never weighed by one
//!   meta_sweep spurned   a zone a permission opens that a bot with nothing else to do plays nothing from
//!   meta_sweep hoarded   the one card in hand, castable, that its bot has not cast two rounds of the table later
//!   meta_sweep sided     whose things a pod's bot aims its casts at
//!   meta_sweep burnt, shrunk, given  a creature dead of damage, of no toughness, or
//!                       sacrificed leaves what a destroyed one does
//!   meta_sweep raised, flickered  ... or from the graveyard, or exiled and back
//!   meta_sweep minted   a token copy enters and lives as the card does (CR 707.2)
//!   meta_sweep mimicked  ... and so does a Clone that enters as a copy of it, cast or put there (CR 707.5)
//!   meta_sweep homecoming  a card returned transformed is one printed as its back that enters (CR 712.14)
//!   meta_sweep faced     a back, Adventure, Omen or right half cast as itself is a card printed as it alone (CR 712.8b)
//!   meta_sweep doorway   a permanent treats an arrival alike however it came: put there, cast, a token copy (CR 603.6a, 614.12)
//!   meta_sweep struck    damage is damage, in combat or by an effect, but for a card that says "combat" (CR 120.2)
//!   meta_sweep conferred, baked, armed  abilities another permanent gives, or an effect gave, or an Equipment, do what printed ones do (CR 113.1a)
//!   meta_sweep emblemed, spelled  an emblem's trigger, or one set up for the turn, does what an enchantment's does (CR 114.4, 603.7a)
//!   meta_sweep recopied  ... and a copy of a copy as a copy of the card does
//!   meta_sweep touched   ... and nothing done to the original shows on it
//!   meta_sweep theirs   seat 0's permanent changes nothing for seat 1's own
//!                       board, turn, mana and combat: only a card that says
//!                       "each", "opponent", "players" .. may (CR 109.5)
//!   meta_sweep own      ... or for seat 0's own: only one that says "you" may
//!   meta_sweep muted    a permanent that lost all abilities changes neither turn
//!                       and hears no event: every row is a bug (CR 613.1f)
//!   meta_sweep masked   ... nor does one turned face down (CR 708.2a)
//!   meta_sweep gone     ... nor one that was there and left, its triggers aside
//!   meta_sweep quit     a seat that concedes with it on the stack leaves the
//!                       table as if it had never had the card (CR 800.4a / d)
//!   meta_sweep parted   ... and once it resolved, as if the card had left first
//!   meta_sweep returned  a permanent a departed seat had taken is as it was
//!   meta_sweep willed   seat 0's ability outlives the owner of its source
//!   meta_sweep thinned  a seat gone in response counts as one gone before
//!   meta_sweep vain     an object whose every target left with its seat does
//!                       nothing (CR 608.2b)
//!   meta_sweep aimed    a headless seat's one target is on the side it should be:
//!                       no legal target of the other side leaves it better off
//!   meta_sweep idle     ... and the ones that show nothing yet, by the side they took
//!   meta_sweep faded    ... and what it did "this turn" ends though they left
//!                       (CR 800.4k)
//!   meta_sweep midway   a seat that leaves in the middle of a combat leaves the
//!                       rest of it alone (CR 506.4)
//!   meta_sweep crowned  a commander does what the card does, unless its text
//!                       speaks of one or it leaves (CR 903.3)
//!   meta_sweep agree    the targets offered are the targets taken (CR 601.2c)
//!   meta_sweep nextslot  ... and so are those a person is asked for after the first
//!   meta_sweep paid     what a person gives up to pay a cost, with something else
//!                       that would have done, they were asked for (CR 601.2h)
//!   meta_sweep priced   the printed cost, to the pip, is enough, and one mana less
//!                       isn't (CR 601.2f)
//!   meta_sweep lapsed   a turn after a spell or ability what is still in play is
//!                       what it was, if the text speaks of a turn (CR 514.2)
//!   meta_sweep singled  with everyone asked and two of everything, what befalls
//!                       one twin and not the other was a target or a choice
//!                       (CR 608.2d)
//!   meta_sweep heard    ... and one never offered to a trigger does nothing as it
//!                       resolves (CR 608.2b)
//!   meta_sweep astray   nothing aims at a graveyard or exile unless its text
//!                       names the zone (CR 109.2)
//!   meta_sweep tinted, typed, arted, sworn, swamped  a board where every card is
//!                       red (Painter's Servant), a Goblin, an artifact, legendary
//!                       or a Swamp by an effect plays as one where it is printed
//!                       (CR 613.1)
//!   meta_sweep keyed, abled  ... and so does one whose creatures were given eight
//!                       keywords, or an activated and a triggered ability
//!   meta_sweep shifted  to a card that names a creature type, a changeling is one (CR 702.73a)
//!   meta_sweep animated  an artifact that became a creature is one, as if printed so (CR 205.1b); in a graveyard it isn't
//!   meta_sweep deeds     what each event changes, a listing for `scripts/audit_same_text.py`
//!   meta_sweep stilled   ... and one that stopped being a creature is none
//!   meta_sweep sized, grown, hueless, grounded  ... every creature 5/5, or 4 bigger, or without flying; everything colorless
//!   meta_sweep turned   a permanent that transformed is one printed as its back (CR 712.8d)
//!   meta_sweep anew, nextday  what was used or triggered on an earlier turn is there again on this one (CR 602.5b)
//!   meta_sweep shut     no ability of it can be activated past a Null Rod, a Pithing Needle, split second .. (CR 602.5a)
//!   meta_sweep fees     what makes activated abilities dearer, or cheaper, is asked of equip, crew and cycling too (CR 118.7)
//!   meta_sweep barred   whichever way it is cast, a rule about casting is asked: a name forbidden, one spell a turn, {1} more, three at least
//!   meta_sweep labelled  ... and the price it is offered at is the price it takes (CR 601.2f)
//!   meta_sweep tagged   ... and so is the price of a permanent's ability (CR 602.2b)
//!   meta_sweep offered  ... and what the engine takes from a seat is offered to a person (CR 601.2)
//!   meta_sweep permits  ... the other cards it lets a seat play among them, in any zone (CR 601.3e)
//!   meta_sweep ways     what is done as a cost, by a state-based action or out of another zone is heard all the same (CR 118.12)
//!   meta_sweep minus    power below 0 counts as 0 (CR 107.1b)
//!   meta_sweep snuffed  a triggered ability that was countered did nothing (CR 701.6a)
//!   meta_sweep nogain, nolife, nocounter, nodraw, onedraw, nograve, caged, uncast,
//!     alltapped, nosearch, onespell, myturn, nodamage, nosac, lasting, nodiscard,
//!     notheft, nountap, noland, fromhand, attime, hushed,
//!     endless, taxed, humbled, angels, factory, agent, hexed,
//!     barren, ghosts  a rule of the
//!                       table no card gets round (Leyline of Punishment, Platinum
//!                       Emperion, Solemnity, ...: CR 101.2); `scripts/lock_rows.py`
//!                       leaves out the rows the card's text explains
//!   meta_sweep twotokens, twocounters, twodamage, twolife  ... and one that doubles
//!                       what happens doubles all of it (CR 614.1)
//!   meta_sweep whole    with permanents under other players' control, every card is in
//!                       one place, a zone of its owner's (CR 400.3)
//!   meta_sweep settled  ... and the state-based actions find nothing more to do
//!   meta_sweep leak     no seat's view names a card hidden from it
//!   meta_sweep ally     two against two, a card that speaks of opponents alone does
//!                       nothing to its controller's teammate (CR 102.3)
//!   meta_sweep reloaded  a game saved and loaded, with the ability on the stack and
//!                       again after it, plays on as it would have
//!   meta_sweep interrupted  ... and with everyone asked, before each answer
//!   meta_sweep lent     a permanent taken and given back is what it was
//!   meta_sweep rephased  ... and so is one that phased out and in (CR 702.26d)
//!   meta_sweep oneless  two of it, one of them gone, are one of it
//!   meta_sweep ordered  a creature there before it and one after are alike (CR 611.3a)
//!   meta_sweep echoed   a copy of its ability is the ability once more (CR 707.10)
//!   meta_sweep annulled  a countered spell did nothing (CR 701.6a)
//!   meta_sweep traded   a card of seat 1's that set off seat 0's trigger, and is seat 0's before it
//!                       resolves: "that player" is seat 1 all the same (CR 608.2h)
//!   meta_sweep cremated, risen  a creature's own "when this dies" though its card was exiled, or raised by
//!                       seat 1, in response (CR 113.7a)
//!   meta_sweep unspelled  a trigger off a cast though the spell was countered in response (CR 608.2h)
//!   meta_sweep vanished  ... or in exile by then
//!   meta_sweep onloan   a spell of seat 1's that seat 0 casts does what seat 0's own would (CR 109.5)
//!   meta_sweep siege    an attack on a planeswalker is an attack (CR 508.1)
//!   meta_sweep denied   `LOCK=nodamage`: what is left of a card where a lock (above) stops a part of it; to be read
//!   meta_sweep strangers  cards another permanent exiled are nothing to this one (CR 607.2a)
//!   meta_sweep buried   with everything exiled that would be put into a graveyard, "destroyed", "milled"
//!                       and "discarded this way" count the same (CR 614.6)
//!   meta_sweep batched  two die, enter, are discarded .. by one effect as by two in a row, but for "one or more" (CR 603.2c)
//!   meta_sweep paired   ... or the source and another, whichever is named first (CR 603.6a, 603.10a)
//!   meta_sweep tokened  what dies is a token: only "nontoken", "token" and "card" care
//!   meta_sweep orphaned, resold  what it did goes on though the source is exiled, or sold, afterwards (CR 603.7c)
//!   meta_sweep offturn  an instant or ability on the next seat's turn does what it does on its controller's
//!   meta_sweep infected  printed with infect, what it damages gets poison or -1/-1 counters: a row lost the source
//!   meta_sweep warded   creatures with protection from everything take no damage, and are no matter to what doesn't target
//!   meta_sweep interposed  another's ability resolving above it changes nothing "this way", "that much" or "the exiled card" mean
//!   meta_sweep rested   a source destroyed in response stays in the graveyard (CR 400.7)
//!   meta_sweep owed     what an activated ability costs, beside its text (`scripts/owed_rows.py`; CR 602.2b)
//!   meta_sweep swept    two killed by one check of state-based actions are two destroyed at once (CR 704.3)
//!   meta_sweep lastbreath  what killed it was heard first: a sorcery that hurts everyone (CR 603.2)
//!   meta_sweep fallen   ... and combat damage dealt with the damage that killed it (CR 510.2)
//!   meta_sweep twice    a trigger off an entry, a death, an attack or a land goes on the stack twice under its doubler (CR 603.2d)
//!   meta_sweep enslaved  its controller's turn is another player's to play, and they are "you" all the same (CR 724)
//!   meta_sweep merged, beneath  a blank creature mutated under it, or over it, and the pile does what it does (CR 730.2a)
//!   meta_sweep coined   a permanent spell and its copy do what two casts do, but for "if you cast it" (CR 707.10f)
//!   meta_sweep flashed  under a Vedalken Orrery, cast on the next seat's turn as on its controller's
//!   meta_sweep legion   how often it triggers off one attacker, hit or block, and off two at once (`scripts/pair_rows.py`; CR 603.2c)
//!   meta_sweep apnap    one event's triggers go on the stack in turn order, the active player's first (CR 603.3b)
//!   meta_sweep wild     whatever legal answers a person gives, the engine takes them, no card is lost, and the questions end
//!   meta_sweep midcast  kicked, bought back, entwined .. as an effect resolves, a spell does what it does so from the hand (CR 118.8)
//!   meta_sweep halved   an object one of whose targets left does to the others what it would have (CR 608.2b)
//!   meta_sweep carried  a play the client offers can be made, whichever targets are named as it asks (CR 601.2; `EV=die`: from the graveyard; `EV=upkeep`: abilities)
//!   meta_sweep stacked  an ability activated twice, the first still on the stack, is the ability once and once more
//!   meta_sweep refused  an action the engine refuses changes no field (CR 733.1)
//!   meta_sweep lit      what the engine would take, the client offers, and the reverse
//!   meta_sweep worded   every question reads as one: words, not code, and a choice to make
//!   meta_sweep told     what the card did, in words: `scripts/told_rows.py` reads it beside the text
//!                       (`RICH=1`: on a full board, in a turn where much has happened; `EV=worn`: an
//!                       Aura or Equipment, before and after it is on a 2/2)
//!   meta_sweep nought   drawing no cards, dealing 0 damage, tapping what is tapped .. is no event (CR 119.8, 120.8, 701.26a)
//!   meta_sweep yesterday  what was done earlier this turn matters no more than what was done on the last one, but for a card that speaks of the turn
//!   meta_sweep renamed  by another name a card does the same (CR 201.5)
//!   meta_sweep richer   everyone 13 life richer: only a card that speaks of life totals cares
//!   meta_sweep spent    a tapped permanent hears what an untapped one does
//!   meta_sweep secondcombat  an attack, and anything else, in the turn's second combat phase as in its first (CR 506.1)
//!   meta_sweep pinned   a counter nobody names on every permanent: only what counts counters cares
//!   meta_sweep unmoved  every permanent pumped by +0/+0: nothing cares (CR 613.4c)
//!   meta_sweep declined  what a trigger does though every offer it makes is declined, against never having triggered: to be read
//!   meta_sweep broke    "if you do" to one who says yes and has nothing to do it with, against never having triggered: to be read
//!   meta_sweep regenerating  what dies through a regeneration shield (CR 701.19)
//!   meta_sweep reprinted, restarted  whatever was done to it, a card in its owner's hand, or in a new game, is what is printed (CR 400.7, 728.2)
//!   meta_sweep fresh, reentered, remanded  ... and nothing it was, was given or did is written on it any more, in a hand, back in play, or as a spell back in hand (CR 400.7)
//!   meta_sweep newday   every field of the game called ".._this_turn", ".._eot" is empty as the next turn begins (CR 514.2)
//!   meta_sweep rearranged, renumbered  hands held the other way round, and ids further on, change nothing (CR 402.3)
//!   meta_sweep designated  it is day, and another seat is the monarch with the initiative: only a card that speaks of them cares
//!   meta_sweep quickened  a noncreature permanent brought to life does what it did (CR 205.1b)
//!   meta_sweep overtime  what is in play a turn later, that turn an extra one or after everyone else's ("until your next turn")
//!   meta_sweep overheard  the same of cards discarded, exiled, milled, taken out of a graveyard and phased out
//!   meta_sweep witnessed  how many batches a "one or more" watcher hears of what died, left and came, where more than one: to be read (CR 608.2c)
//!   meta_sweep huge     life and sizes in the billions overflow nothing
//!   meta_sweep person   ... and as people, who are asked during actions too
//!
//! `[PART=1/4] [EV=end,o-attack] [ASK=1] [TEXTS=1] [FACES=1] meta_sweep MODE ["Name|Name"]`, one row per difference (`-` the first run,
//! `+` the second); `DBG=1` prints the stack. A row is a lead, not a bug: a
//! source that counts itself, sacrifices itself or puts a counter on itself
//! differs rightly. `ASK=1` seats a person, whose triggers wait for their
//! targets, where both runs would else be a headless seat's. `TEXTS=1`: only the cards a Commander game words otherwise; `FACES=1`: backs, Adventures and right halves. A minute or two in a debug build.

// `every_simulating_binary_sets_mimalloc` keeps the list whole.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination::card::{CardId, CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer, PickValue};
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, StackItem, Target, TriggerPush, TurnStep};
use crabomination::game::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[path = "meta_sweep_parts/twice.rs"]
mod twice;
#[path = "meta_sweep_parts/leave.rs"]
mod leave;
#[path = "meta_sweep_parts/aim.rs"]
mod aim;
#[path = "meta_sweep_parts/printed.rs"]
mod printed;
#[path = "meta_sweep_parts/price.rs"]
mod price;
#[path = "meta_sweep_parts/locks.rs"]
mod locks;
#[path = "meta_sweep_parts/whole.rs"]
mod whole;
#[path = "meta_sweep_parts/reload.rs"]
mod reload;
#[path = "meta_sweep_parts/undo.rs"]
mod undo;
#[path = "meta_sweep_parts/told.rs"]
mod told;
#[path = "meta_sweep_parts/subject.rs"]
mod subject;
#[path = "meta_sweep_parts/together.rs"]
mod together;
#[path = "meta_sweep_parts/wild.rs"]
mod wild;
#[path = "meta_sweep_parts/other_ways.rs"]
mod other_ways;
#[path = "meta_sweep_parts/partly.rs"]
mod partly;
#[path = "meta_sweep_parts/carried.rs"]
mod carried;
#[path = "meta_sweep_parts/states.rs"]
mod states;
#[path = "meta_sweep_parts/ways.rs"]
mod ways;
#[path = "meta_sweep_parts/copies.rs"]
mod copies;
#[path = "meta_sweep_parts/nought.rs"]
mod nought;
#[path = "meta_sweep_parts/bench_types.rs"]
mod bench_types;
#[path = "meta_sweep_parts/earlier.rs"]
mod earlier;
#[path = "meta_sweep_parts/arrangements.rs"]
mod arrangements;
#[path = "meta_sweep_parts/refusals.rs"]
mod refusals;

#[derive(Clone)]
struct Yes;
impl Decider for Yes {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        match d {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            _ => AutoDecider.decide(d),
        }
    }
}

const N: usize = 4;
type Card = fn() -> CardDefinition;

struct Board { g: GameState, me: usize, src: CardId, seat: [usize; N] }

fn board(def: &CardDefinition, rot: usize, on_bf: bool) -> Board { board_of(N, def, rot, on_bf) }

/// `board` with `n` seats; `seat` names the first `n` only.
fn board_of(n: usize, def: &CardDefinition, rot: usize, on_bf: bool) -> Board {
    let seat: [usize; N] = std::array::from_fn(|i| (i + rot) % N);
    let mut g = multi_player_game(n);
    g.decider = Box::new(Yes);
    for (l, &s) in seat.iter().enumerate().take(n) {
        g.seat_commanders(s, vec![[catalog::sigarda_host_of_herons, catalog::krenko_mob_boss, catalog::talrand_sky_summoner, catalog::grizzly_bears][l]()]);
        g.players[s].life = 40 - 3 * l as i32;
        for k in 0..24 {
            let d = match k % 4 { 0 => catalog::forest(), 1 => catalog::grizzly_bears(), 2 => catalog::island(), _ => catalog::lightning_bolt() };
            g.add_card_to_library(s, d);
        }
    }
    for (l, &s) in seat.iter().enumerate().take(n) {
        for d in [catalog::grizzly_bears, catalog::sol_ring, catalog::glorious_anthem, catalog::serra_angel, catalog::forest, catalog::island, catalog::swamp, catalog::mountain, catalog::plains] as [Card; 9] {
            let id = g.add_card_to_battlefield(s, d());
            g.clear_sickness(id);
        }
        for d in [catalog::hill_giant, catalog::swamp, catalog::lightning_bolt] as [Card; 3] { g.add_card_to_hand(s, d()); }
        for _ in 0..l { g.add_card_to_hand(s, catalog::ornithopter()); }
        for d in [catalog::llanowar_elves, catalog::mountain, catalog::giant_growth, catalog::sol_ring] as [Card; 4] { g.add_card_to_graveyard(s, d()); }
    }
    let me = seat[0];
    let src = if on_bf { let id = g.add_card_to_battlefield(me, def.clone()); g.clear_sickness(id); id } else { g.add_card_to_hand(me, def.clone()) };
    g.active_player_idx = me;
    g.priority.player_with_priority = me;
    g.step = TurnStep::PreCombatMain;
    Board { g, me, src, seat }
}

thread_local! {
    /// `interrupted`: the game is saved and loaded before each answer.
    static RELOAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The targets the headless run of `asked` chose, taken as they are asked for.
    static AIMS: std::cell::RefCell<Vec<Target>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Is `OFFERED` kept? (Printing every question is slow.)
    static SINGLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Every object a question offered (`aim::singled`).
    static OFFERED: std::cell::RefCell<Vec<CardId>> = const { std::cell::RefCell::new(Vec::new()) };
    /// An answer the engine refused, or a question without end.
    static REFUSED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Answers every open question as the headless seat would.
fn answer(g: &mut GameState) -> Option<()> {
    for _ in 0..100 {
        if g.pending_decision.is_none() { return Some(()); }
        one_answer(g)?;
    }
    REFUSED.set(Some(format!("asks without end: {:?}", g.pending_decision.as_ref().map(|p| &p.decision))));
    None
}

fn one_answer(g: &mut GameState) -> Option<()> {
    {
        if g.pending_decision.is_some() && RELOAD.get() { reload::put_away(g)?; }
        let Some(pd) = &g.pending_decision else { return Some(()) };
        let d = pd.decision.clone();
        if undo::READING.get() { undo::read(&d); }
        // Whatever shape the question takes, its objects print as `CardId(n)`.
        if SINGLED.get() {
            let asked = format!("{d:?}");
            let ids = asked.split("CardId(").skip(1).filter_map(|t| t.split(')').next()?.parse().ok().map(CardId));
            OFFERED.with_borrow_mut(|o| o.extend(ids));
        }
        let aimed = |id: &CardId| AIMS.with_borrow(|a| a.contains(&Target::Permanent(*id)));
        let a = match &d {
            d if wild::answering() => wild::answer_of(d),
            Decision::ChooseTarget { legal, .. } => {
                match AIMS.with_borrow_mut(|a| a.iter().position(|t| legal.contains(t)).map(|i| a.remove(i))) {
                    Some(t) => DecisionAnswer::Target(t),
                    None => Yes.decide(&d),
                }
            }
            Decision::ChooseCards { candidates, .. } if candidates.iter().any(|(id, _)| aimed(id)) => {
                DecisionAnswer::Cards(candidates.iter().map(|c| c.0).filter(aimed).take(1).collect())
            }
            // A yes to "pay {N}?" pays it.
            Decision::ChooseCards { candidates, prompt, .. } if prompt.contains("mana sources to tap") => {
                DecisionAnswer::Cards(candidates.iter().map(|c| c.0).collect())
            }
            // A gain is taken whole, a cost only as forced, the arm's own pick as offered.
            Decision::ChooseCards { candidates, eligible, min, max, value, .. } => {
                let n = match value {
                    PickValue::Gain => *max,
                    PickValue::Cost => *min,
                    PickValue::Free(n) => (*n).clamp(*min, *max),
                };
                let ok = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
                DecisionAnswer::Cards(candidates.iter().map(|c| c.0).filter(ok).take(n as usize).collect())
            }
            _ => Yes.decide(&d),
        };
        if std::env::var_os("DBG").is_some() { eprintln!("ASK {d:?}\n -> {a:?}"); }
        if let Err(e) = g.submit_decision(a.clone()) {
            REFUSED.set(Some(format!("refused {a:?} to {d:?}: {e:?}")));
            return None;
        }
    }
    Some(())
}

/// One priority pass, and the answers around it.
fn pass(g: &mut GameState) -> Option<()> {
    answer(g)?;
    if let Err(e) = g.perform_action(GameAction::PassPriority) {
        REFUSED.set(Some(format!("pass refused: {e:?}")));
        return None;
    }
    answer(g)
}

fn drain(g: &mut GameState) -> bool {
    for _ in 0..200 {
        if answer(g).is_none() { return false; }
        if g.stack.is_empty() || g.is_game_over() { return true; }
        if pass(g).is_none() { return false; }
    }
    false
}

fn digest(g: &GameState, seat: &[usize], skip: &[CardId]) -> Vec<String> {
    let log = |s: usize| seat.iter().position(|&x| x == s).unwrap_or(9);
    let mut out = vec![];
    for (l, &s) in seat.iter().enumerate() {
        let p = &g.players[s];
        let n = |v: Vec<(CardId, &'static str)>| { let mut v: Vec<_> = v.into_iter().filter(|(i, _)| !skip.contains(i)).map(|x| x.1).collect(); v.sort(); v.join(",") };
        out.push(format!("p{l} life {} poison {} mana {}", p.life, p.poison_counters, p.mana_pool.total()));
        out.push(format!("p{l} hand {}", n(p.hand.iter().map(|c| (c.id, c.definition.name)).collect())));
        out.push(format!("p{l} lib {}", p.library.iter().filter(|c| !skip.contains(&c.id)).count()));
        out.push(format!("p{l} gy {}", n(p.graveyard.iter().map(|c| (c.id, c.definition.name)).collect())));
    }
    let mut b: Vec<String> = g.battlefield.iter().filter(|c| !skip.contains(&c.id)).map(|c| {
        let cp = g.computed_permanent(c.id);
        let (pw, t) = cp.map(|c| (c.power, c.toughness)).unwrap_or((0, 0));
        let ctr: Vec<String> = [CounterType::PlusOnePlusOne, CounterType::MinusOneMinusOne, CounterType::Charge].iter().map(|k| c.counter_count(*k).to_string()).collect();
        format!("bf p{} {} {}/{} [{}] t{} d{}", log(c.controller), c.definition.name, pw, t, ctr.join(" "), c.tapped as u8, c.damage)
    }).collect();
    b.sort();
    out.extend(b);
    let mut e: Vec<String> = g.exile.iter().filter(|c| !skip.contains(&c.id)).map(|c| format!("ex p{} {}", log(c.owner), c.definition.name)).collect();
    e.sort();
    out.extend(e);
    out
}

fn bounce(g: &mut GameState, id: CardId) {
    let to = g.battlefield_find(id).map(|c| c.owner).unwrap_or(0);
    let _ = g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &EffectContext::for_spell(to, Some(Target::Permanent(id)), 0, 0));
}

/// Puts the card `id` onto the battlefield, its triggers onto the stack.
fn arrive(g: &mut GameState, me: usize, id: CardId) -> Option<()> {
    put(g, me, id)?;
    // A Commander game holds an arrival's own trigger until the check after it.
    g.check_state_based_actions();
    g.battlefield_find(id).map(|_| ())
}

/// `arrive`, the check after it still to come.
fn put(g: &mut GameState, me: usize, id: CardId) -> Option<()> {
    let to = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
    let ctx = EffectContext::for_spell(me, Some(Target::Permanent(id)), 0, 0);
    let events = g.resolve_effect(&Effect::Move { what: Selector::Target(0), to }, &ctx).ok()?;
    g.dispatch_triggers_for_events(&events);
    g.battlefield_find(id).map(|_| ())
}

fn events() -> Vec<&'static str> { vec!["etb", "act0", "act1", "act2", "upkeep", "combat", "attack", "end", "blocked", "damage", "enter", "land", "die", "cast", "self", "o-upkeep", "o-combat", "o-attack", "o-blocks", "o-end", "o-land", "o-enter", "o-die", "o-cast"] }

/// Runs `ev`, leaving the triggers on the stack; the subject card, if one.
fn fire(b: &mut Board, ev: &str) -> Option<Option<CardId>> {
    // `o-…`: the next seat's turn, the card still seat 0's.
    let (me, ev) = match ev.strip_prefix("o-") {
        Some(ev) => (b.seat[1], ev),
        None => (b.me, ev),
    };
    let foe = if me == b.me { b.seat[1] } else { b.me };
    let g = &mut b.g;
    if me != b.me {
        g.active_player_idx = me;
        g.priority.player_with_priority = me;
    }
    match ev {
        "upkeep" => { g.step = TurnStep::Untap; for _ in 0..12 { if g.step == TurnStep::Upkeep { break; } pass(g)?; } Some(None) }
        "combat" => { for _ in 0..12 { if g.step == TurnStep::BeginCombat { break; } pass(g)?; } Some(None) }
        "end" => { g.step = TurnStep::PostCombatMain; for _ in 0..12 { if g.step == TurnStep::End { break; } pass(g)?; } Some(None) }
        "etb" => {
            arrive(g, me, b.src)?;
            g.battlefield_find(b.src)?;
            Some(None)
        }
        "act0" | "act1" | "act2" => {
            let idx = ev.as_bytes()[3] as usize - b'0' as usize;
            for c in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(c, 8); }
            let eff = g.battlefield_find(b.src)?.definition.activated_abilities.get(idx)?.effect.clone();
            let (target, additional_targets) = g.auto_targets_for_effect_all_slots(&eff, me, None);
            g.perform_action(GameAction::ActivateAbility { card_id: b.src, ability_index: idx, target, additional_targets, x_value: Some(2), mode: None }).ok()?;
            g.battlefield_find(b.src)?;
            Some(None)
        }
        "attack" | "damage" => {
            let body = if me != b.me {
                g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Serra Angel")?.id
            } else if g.battlefield_find(b.src)?.definition.is_creature() { b.src } else { g.battlefield_find(b.src)?.attached_to? };
            g.step = TurnStep::DeclareAttackers;
            let mut all = vec![body];
            if told::rich() { all.extend(g.battlefield.iter().filter(|c| c.controller == me && c.id != body && !c.tapped && matches!(c.definition.name, "Avian Changeling" | "Universal Automaton")).map(|c| c.id)); }
            g.perform_action(GameAction::DeclareAttackers(all.into_iter().map(|attacker| Attack { attacker, target: AttackTarget::Player(foe) }).collect())).ok()?;
            if ev == "damage" {
                if !drain(g) { return None; }
                for _ in 0..40 { if g.step == TurnStep::CombatDamage || g.step == TurnStep::PostCombatMain { break; } pass(g)?; }
            }
            Some(None)
        }
        // The source is blocked by the next seat's Angel, or (`o-blocks`) blocks
        // that seat's Bears; the last declaration's triggers wait.
        "blocked" | "blocks" => {
            let mine = if g.battlefield_find(b.src)?.definition.is_creature() { b.src } else { g.battlefield_find(b.src)?.attached_to? };
            let named = |g: &GameState, s: usize, n: &str| g.battlefield.iter().find(|c| c.controller == s && c.definition.name == n).map(|c| c.id);
            let (attacker, blocker, def) = if ev == "blocked" { (mine, named(g, foe, "Serra Angel")?, foe) } else { (named(g, me, "Grizzly Bears")?, mine, b.me) };
            g.step = TurnStep::DeclareAttackers;
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(def) }])).ok()?;
            for _ in 0..40 {
                if g.step == TurnStep::DeclareBlockers && g.block_declaration_due(def) { break; }
                pass(g)?;
            }
            g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).ok()?;
            Some(None)
        }
        "enter" | "land" => {
            let c = g.add_card_to_hand(me, if ev == "land" { catalog::mountain() } else { catalog::craw_wurm() });
            if ev == "land" { g.perform_action(GameAction::PlayLand(c)).ok()?; }
            else { arrive(g, me, c)?; }
            Some(Some(c))
        }
        "die" => {
            let c = g.add_card_to_battlefield(me, catalog::craw_wurm());
            let e = g.resolve_effect(&Effect::Destroy { what: Selector::Target(0) }, &EffectContext::for_spell(foe, Some(Target::Permanent(c)), 0, 0)).ok()?;
            g.dispatch_triggers_for_events(&e);
            Some(None)
        }
        "cast" => {
            let c = g.add_card_to_hand(me, catalog::lightning_bolt());
            g.players[me].mana_pool.add(crabomination::mana::Color::Red, 1);
            g.perform_action(GameAction::CastSpell { card_id: c, target: Some(Target::Player(foe)), additional_targets: vec![], mode: None, x_value: None }).ok()?;
            Some(None)
        }
        _ => None,
    }
}

fn base() -> &'static Board {
    static B: std::sync::OnceLock<Board> = std::sync::OnceLock::new();
    B.get_or_init(|| board(&catalog::grizzly_bears(), 0, false))
}

/// The shared board plus `def`.
fn with(def: &CardDefinition, ev: &str) -> Board { place(base(), def, ev) }

/// `b` plus `def` on seat 0's battlefield.
fn place(b: &Board, def: &CardDefinition, ev: &str) -> Board {
    let mut g = b.g.clone();
    // `ASK=1`: a person sits in seat 0, and is asked.
    static ASK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ASK.get_or_init(|| std::env::var_os("ASK").is_some()) { g.players[b.me].wants_ui = true; }
    // `ASK=2`: one who pays by hand too, as at the client.
    if std::env::var("ASK").is_ok_and(|a| a == "2") { g.players[b.me].manual_mana = true; }
    g.decider = Box::new(Yes);
    if ev == "etb" {
        let src = g.add_card_to_hand(b.me, def.clone());
        return Board { g, me: b.me, src, seat: b.seat };
    }
    let src = g.add_card_to_battlefield(b.me, def.clone());
    g.clear_sickness(src);
    if def.is_creature() {
        let gear = g.add_card_to_battlefield(b.me, catalog::bonesplitter());
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(src);
    } else if def.subtypes.artifact_subtypes.iter().any(|t| format!("{t:?}") == "Equipment") || def.is_aura() {
        let host = g.battlefield.iter().find(|c| c.controller == b.me && c.definition.is_creature()).map(|c| c.id);
        g.battlefield_find_mut(src).unwrap().attached_to = host;
    }
    Board { g, me: b.me, src, seat: b.seat }
}

fn lki(def: &CardDefinition, ev: &str, subject: bool) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    if let Some(c) = b.g.battlefield_find_mut(b.src) { c.add_counters(CounterType::PlusOnePlusOne, 3); }
    let subj = fire(&mut b, ev)?;
    let gone = if subject { subj? } else { b.src };
    let src = b.src;
    if std::env::var_os("DBG").is_some() {
        for it in b.g.stack.iter() { eprintln!("{it:?}"); }
        for c in b.g.battlefield.iter() { eprintln!("{:?} {} p{}", c.id, c.definition.name, c.controller); }
    }
    let mut hit = false;
    for it in b.g.stack.iter() {
        if let StackItem::Trigger { source, target, .. } = it && *source == src {
            hit = true;
            if *target == Some(Target::Permanent(gone)) { return None; }
        }
    }
    if !hit { return None; }
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    let mut c = b.g;
    if !drain(&mut a) { return None; }
    bounce(&mut a, gone);
    bounce(&mut c, gone);
    if !drain(&mut a) || !drain(&mut c) { return None; }
    let (da, dc) = (digest(&a, &b.seat, &[gone]), digest(&c, &b.seat, &[gone]));
    diff(da, dc)
}

/// Does `effect` to the permanent `id`, on the quiet.
fn upon(g: &mut GameState, seat: usize, id: CardId, effect: Effect) {
    let _ = g.resolve_effect(&effect, &EffectContext::for_spell(seat, Some(Target::Permanent(id)), 0, 0));
}

/// The exiled `id` comes back under its owner, or with `fresh` another card
/// printed the same does. Its triggers go on the stack.
fn back(g: &mut GameState, id: CardId, fresh: bool) {
    let Some(card) = g.exile.iter().find(|c| c.id == id).cloned() else { return };
    let id = if fresh {
        let new = g.add_card_to_hand(card.owner, CardDefinition::clone(&card.definition));
        upon(g, card.owner, new, Effect::Exile { what: Selector::Target(0) });
        new
    } else { id };
    let _ = arrive(g, card.owner, id);
}

/// Seat 0's trigger, ability or (`self`) spell on the stack, then `who` changes
/// as `how` says: before it resolves in one copy, after in the other. A blink
/// is held against another card of its name taking its place (`+` the blink).
fn changed(def: &CardDefinition, ev: &str, who: &str, how: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if ev != "etb" && ev != "self" && let Some(c) = b.g.battlefield_find_mut(b.src) { c.add_counters(CounterType::PlusOnePlusOne, 3); }
    let subj = if ev == "self" { cast_me(&mut b)?; None } else { fire(&mut b, ev)? };
    let src = b.src;
    let mut ids = vec![];
    let mut hit = false;
    for it in b.g.stack.iter() {
        let (from, target, more) = match it {
            StackItem::Trigger { source, target, additional_targets, .. } => (*source, target, additional_targets),
            StackItem::Spell { card, target, additional_targets, .. } => (card.id, target, additional_targets),
        };
        if from != src { continue; }
        hit = true;
        for t in target.iter().chain(more) {
            if let Target::Permanent(id) = t && b.g.battlefield_find(*id).is_some() && !ids.contains(id) { ids.push(*id); }
        }
    }
    if !hit { return None; }
    match who {
        "source" => ids = vec![src],
        "subject" => { if ids.contains(&subj?) { return None; } ids = vec![subj?]; }
        _ => {}
    }
    if ids.is_empty() || ids.iter().any(|i| b.g.battlefield_find(*i).is_none()) { return None; }
    if std::env::var_os("DBG").is_some() { for it in b.g.stack.iter() { eprintln!("{it:?}"); } }
    let (me, foe) = (b.me, b.seat[1]);
    let change = |g: &mut GameState| for &i in &ids { match how {
        "swiped" => upon(g, foe, i, Effect::GainControl { what: Selector::Target(0), to: None, duration: crabomination::effect::Duration::Permanent }),
        "blank" => upon(g, me, i, Effect::LoseAllAbilities { what: Selector::Target(0), duration: crabomination::effect::Duration::Permanent }),
        "phased" => upon(g, me, i, Effect::PhaseOut { what: Selector::Target(0), until_source_leaves: false }),
        _ => {}
    } };
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    let mut c = b.g;
    let mut skip = vec![];
    match how {
        "blink" => {
            for &i in &ids { bounce(&mut a, i); bounce(&mut c, i); }
            a.check_state_based_actions();
            c.check_state_based_actions();
            for &i in &ids { back(&mut a, i, true); back(&mut c, i, false); }
            skip.clone_from(&ids);
        }
        "phased" => {
            for &i in &ids { bounce(&mut a, i); }
            change(&mut c);
            skip.clone_from(&ids);
        }
        _ => change(&mut c),
    }
    if !drain(&mut a) || !drain(&mut c) { return None; }
    if matches!(how, "swiped" | "blank") { change(&mut a); if !drain(&mut a) { return None; } }
    let keep: &[CardId] = if how == "blink" { &[] } else { &skip };
    // The exiled originals are the one difference a blink may show.
    let mut da = digest(&a, &b.seat, &skip);
    if how != "blink" { return diff(da, digest(&c, &b.seat, keep)); }
    let left: Vec<CardId> = skip.iter().copied().filter(|i| !a.exile.iter().any(|c| c.id == *i)).collect();
    if !left.is_empty() { da.push(format!("{} taken from exile", left.len())); }
    diff(da, digest(&c, &b.seat, keep))
}

/// `ev`, then the source blinks (or another card takes its place), then `ev`.
fn reborn(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |fresh: bool| {
        let mut b = with(def, ev);
        let src = b.src;
        fire(&mut b, ev)?;
        if !drain(&mut b.g) { return None; }
        b.g.battlefield_find(src)?;
        bounce(&mut b.g, src);
        b.g.check_state_based_actions();
        let known: Vec<CardId> = b.g.battlefield.iter().map(|c| c.id).collect();
        back(&mut b.g, src, fresh);
        if fresh { b.src = b.g.battlefield.iter().find(|c| !known.contains(&c.id) && c.definition.name == def.name)?.id; }
        if !drain(&mut b.g) { return None; }
        b.g.clear_sickness(b.src);
        b.g.step = TurnStep::PreCombatMain;
        b.g.active_player_idx = b.me;
        b.g.priority.player_with_priority = b.me;
        let again = fire(&mut b, ev).is_some();
        if again && !drain(&mut b.g) { return None; }
        let mut d = digest(&b.g, &b.seat, if fresh { std::slice::from_ref(&src) } else { &[] });
        d.push(format!("again {again}"));
        Some(d)
    };
    diff(run(true)?, run(false)?)
}

/// `ev` done, its targets blink (or other cards take their places), then attack,
/// are shot at, and see the turn out.
fn shed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |fresh: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        let mut ids: Vec<CardId> = vec![];
        for it in b.g.stack.iter() {
            let (StackItem::Trigger { target, additional_targets, .. } | StackItem::Spell { target, additional_targets, .. }) = it;
            for t in target.iter().chain(additional_targets) {
                if let Target::Permanent(id) = t && *id != b.src && !ids.contains(id) { ids.push(*id); }
            }
        }
        if !drain(&mut b.g) { return None; }
        ids.retain(|i| b.g.battlefield_find(*i).is_some_and(|c| !c.is_token && c.owner == c.controller));
        if ids.is_empty() { return None; }
        let mut now = vec![];
        for &i in &ids {
            bounce(&mut b.g, i);
            b.g.check_state_based_actions();
            let known: Vec<CardId> = b.g.battlefield.iter().map(|c| c.id).collect();
            back(&mut b.g, i, fresh);
            now.extend(b.g.battlefield.iter().map(|c| c.id).find(|c| !known.contains(c)));
            if !drain(&mut b.g) { return None; }
        }
        let g = &mut b.g;
        let mut out = vec![];
        for &i in &now {
            let Some(c) = g.battlefield_find(i) else { continue };
            let seat = c.controller;
            g.clear_sickness(i);
            g.active_player_idx = seat;
            g.priority.player_with_priority = seat;
            g.step = TurnStep::DeclareAttackers;
            let foe = (seat + 1) % N;
            let went = g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: i, target: AttackTarget::Player(foe) }])).is_ok();
            out.push(format!("attacks {went}"));
            if !drain(g) { return None; }
            for _ in 0..40 { if g.step == TurnStep::PostCombatMain { break; } pass(g)?; }
            let _ = g.resolve_effect(&Effect::DealDamage { to: Selector::Target(0), amount: crabomination::effect::Value::ONE }, &EffectContext::for_spell(foe, Some(Target::Permanent(i)), 0, 0));
            out.push(format!("then {:?}", g.battlefield_find(i).map(|c| (c.damage, c.tapped))));
            if !drain(g) { return None; }
        }
        for _ in 0..60 { if g.step == TurnStep::Upkeep { break; } pass(g)?; }
        let mut d = digest(g, &b.seat, if fresh { &ids } else { &[] });
        d.extend(out);
        Some(d)
    };
    diff(run(true)?, run(false)?)
}

/// `def` cast, or its trigger / ability put on the stack; every permanent it
/// targets leaves. It resolves in one copy and is taken off the stack in the other.
fn fizzle(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    let mut named: Vec<CardId> = vec![];
    let mut mine = vec![];
    for (i, it) in b.g.stack.iter().enumerate() {
        let (src, target, more) = match it {
            StackItem::Trigger { source, target, additional_targets, .. } => (*source, target, additional_targets),
            StackItem::Spell { card, target, additional_targets, .. } => (card.id, target, additional_targets),
        };
        if src != b.src { continue; }
        for t in target.iter().chain(more) {
            match t { Target::Permanent(id) if *id != b.src => named.push(*id), _ => return None }
        }
        mine.push(i);
    }
    if named.is_empty() || mine.len() != 1 { return None; }
    if named.iter().any(|t| b.g.battlefield_find(*t).is_none()) { return None; }
    for t in &named { bounce(&mut b.g, *t); }
    let skip: Vec<CardId> = std::iter::once(b.src).chain(named).collect();
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    let mut c = b.g;
    if mine[0] >= c.stack.len() { return None; }
    c.stack.remove(mine[0]);
    if !drain(&mut a) || !drain(&mut c) { return None; }
    diff(digest(&a, &b.seat, &skip), digest(&c, &b.seat, &skip))
}

fn stolen(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |owner: usize| {
        let mut b = with(def, ev);
        b.g.battlefield_find_mut(b.src)?.owner = owner;
        fire(&mut b, ev)?;
        if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)) { return None; }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[b.src]))
    };
    diff(run(0)?, run(1)?)
}

fn twin(def: &CardDefinition) -> Option<Vec<String>> {
    if !(def.is_instant() || def.is_sorcery()) { return None; }
    let aim = |g: &GameState| match g.stack.first() {
        Some(StackItem::Spell { target, additional_targets, mode, x_value, .. }) => Some((target.clone(), additional_targets.clone(), *mode, *x_value)),
        _ => None,
    };
    let mut a = with(def, "etb");
    cast_me(&mut a)?;
    let (target, additional_targets, mode, x) = aim(&a.g)?;
    let copy = Effect::CopySpell { what: Selector::Target(0), count: crabomination::effect::Value::ONE };
    a.g.resolve_effect(&copy, &EffectContext::for_spell(a.me, Some(Target::Permanent(a.src)), 0, 0)).ok()?;
    if a.g.stack.len() != 2 || !drain(&mut a.g) { return None; }
    let mut b = with(def, "etb");
    let again = b.g.add_card_to_hand(b.me, def.clone());
    // The copy is of a card already gone from hand; this one waits in exile.
    let spare = b.g.players[b.me].hand.iter().position(|c| c.id == again)?;
    let spare = b.g.players[b.me].hand.remove(spare);
    cast_me(&mut b)?;
    if !drain(&mut b.g) { return None; }
    b.g.players[b.me].hand.push(spare);
    for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
    let cast = GameAction::CastSpell { card_id: again, target, additional_targets, mode, x_value: Some(x) };
    if b.g.is_game_over() || a.g.is_game_over() || b.g.perform_action(cast).is_err() || !drain(&mut b.g) { return None; }
    let strip = |v: Vec<String>| -> Vec<String> { v.into_iter().map(|l| l.split(" mana ").next().unwrap().to_string()).collect() };
    diff(strip(digest(&a.g, &a.seat, &[a.src])), strip(digest(&b.g, &b.seat, &[b.src, again])))
}

fn left(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    static B: [std::sync::OnceLock<Board>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let run = |conceded: bool| {
        let base = B[conceded as usize].get_or_init(|| {
            let mut b = board_of(3 + conceded as usize, &catalog::grizzly_bears(), 0, false);
            if conceded { b.g.concede(3); }
            b
        });
        let mut g = base.g.clone();
        g.decider = Box::new(Yes);
        let src = if ev == "self" { g.add_card_to_hand(base.me, def.clone()) } else { let id = g.add_card_to_battlefield(base.me, def.clone()); g.clear_sickness(id); id };
        let mut b = Board { g, me: base.me, src, seat: base.seat };
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat[..3], &[]))
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "three" } else { "four" })]),
    }
}

/// The card against a Grizzly Bears made a copy of it.
fn clone(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let bear = catalog::grizzly_bears();
    let run = |copied: bool| {
        let mut b = with(if copied { &bear } else { def }, ev);
        // A bear stands in for the model, so "a permanent left" is true of both.
        let model = b.g.add_card_to_battlefield(b.me, if copied { def.clone() } else { bear.clone() });
        if copied {
            let become_it = Effect::BecomeCopyOfFor {
                what: Selector::This,
                source: Selector::ExactObjects(vec![model]),
                duration: crabomination::effect::Duration::Permanent,
                non_legendary: false,
            };
            b.g.resolve_effect(&become_it, &EffectContext::for_trigger(b.src, b.me, None, 0)).ok()?;
        }
        b.g.remove_from_battlefield_to_exile(model);
        b.g.exile.retain(|c| c.id != model);
        while !b.g.stack.is_empty() { b.g.stack.remove(0); }
        fire(&mut b, ev)?;
        if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)) { return Some(vec!["no trigger".into()]); }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[b.src]))
    };
    diff(run(false)?, run(true)?)
}

/// What `src` is now: its characteristics, or gone.
fn portrait(g: &GameState, src: CardId) -> String {
    let Some(c) = g.battlefield_find(src) else { return "src gone".into() };
    let Some(cp) = g.computed_permanent(src) else { return "src out of play".into() };
    let mut kw: Vec<String> = cp.keywords().iter().map(|k| format!("{k:?}")).collect();
    kw.sort();
    let mut ctr: Vec<String> = c.counters.iter().map(|k| format!("{k:?}")).collect();
    ctr.sort();
    format!("src p{} {}/{} {:?} {:?} {kw:?} {ctr:?} t{} d{}", c.controller, cp.power, cp.toughness, cp.card_types(), cp.colors, c.tapped as u8, c.damage)
}

/// The card printed without a word of text.
fn blank_of(def: &CardDefinition) -> CardDefinition {
    CardDefinition {
        name: def.name,
        cost: def.cost.clone(),
        supertypes: def.supertypes.clone(),
        card_types: def.card_types.clone(),
        subtypes: def.subtypes.clone(),
        color_indicator: def.color_indicator.clone(),
        power: def.power,
        toughness: def.toughness,
        base_loyalty: def.base_loyalty,
        defense: def.defense,
        ..Default::default()
    }
}

/// `def` against its stand-in, each made what `how` says, through `ev`.
fn stands_for(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    let bear = catalog::grizzly_bears();
    let blank = blank_of(def);
    let run = |real: bool| {
        let d = match how { "veiled" if !real => &bear, "textless" if !real => &blank, _ => def };
        let mut b = with(d, ev);
        let src = b.src;
        match how {
            "veiled" | "unveiled" => {
                b.g.battlefield_find_mut(src)?.attached_to = None;
                let gear = b.g.battlefield.iter().find(|c| c.definition.name == "Bonesplitter").map(|c| c.id);
                if let Some(gear) = gear { b.g.remove_from_battlefield_to_exile(gear); b.g.exile.retain(|c| c.id != gear); }
                if how == "veiled" || real { b.g.battlefield_find_mut(src)?.turn_face_down(); }
                if how == "unveiled" && real { b.g.battlefield_find_mut(src)?.turn_face_up(); }
            }
            _ => upon(&mut b.g, b.me, src, Effect::LoseAllAbilities { what: Selector::Target(0), duration: crabomination::effect::Duration::Permanent }),
        }
        while !b.g.stack.is_empty() { b.g.stack.remove(0); }
        b.g.battlefield_find_mut(src)?.add_counters(CounterType::PlusOnePlusOne, 1);
        let done = after(&mut b, ev);
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = digest(&b.g, &b.seat, &[src]);
        out.push(portrait(&b.g, src));
        out.push(format!("done {}", done.is_some()));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// `fire`, or something done to the source itself.
fn after(b: &mut Board, ev: &str) -> Option<()> {
    let (src, foe) = (b.src, b.seat[1]);
    let effect = match ev {
        "gone" => Effect::Destroy { what: Selector::Target(0) },
        "left" => Effect::Exile { what: Selector::Target(0) },
        "shot" => Effect::DealDamage { to: Selector::Target(0), amount: crabomination::effect::Value::ONE },
        "tapped" => Effect::Tap { what: Selector::Target(0) },
        _ => return fire(b, ev).map(|_| ()),
    };
    let e = b.g.resolve_effect(&effect, &EffectContext::for_spell(foe, Some(Target::Permanent(src)), 0, 0)).ok()?;
    b.g.dispatch_triggers_for_events(&e);
    Some(())
}

/// Permanents that hear, double, tax and grow what enters.
fn watch_entries(g: &mut GameState, seat: [usize; N]) {
    use catalog as c;
    let mine: [Card; 9] = [
        c::impact_tremors, c::hardened_scales, c::panharmonicon, c::soul_warden, c::tireless_tracker, c::lotus_cobra,
        c::setessan_champion, c::corpse_knight, c::good_fortune_unicorn,
    ];
    let theirs: [Card; 3] = [c::authority_of_the_consuls, c::suture_priest, c::blind_obedience];
    for (seat, cards) in [(seat[0], &mine[..]), (seat[1], &theirs[..])] {
        for card in cards {
            let id = g.add_card_to_battlefield(seat, card());
            g.clear_sickness(id);
        }
    }
}

/// The card resolves (or is played), or an effect puts it there.
fn landed(def: &CardDefinition) -> Option<Vec<String>> {
    let run = |cast: bool| {
        let mut b = with(def, "etb");
        if std::env::var_os("WATCHED").is_some() { watch_entries(&mut b.g, b.seat); }
        for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
        if cast {
            let play = if def.is_land() { GameAction::PlayLand(b.src) } else {
                GameAction::CastSpell { card_id: b.src, target: None, additional_targets: vec![], mode: None, x_value: Some(0) }
            };
            b.g.perform_action(play).ok()?;
        } else {
            arrive(&mut b.g, b.me, b.src);
        }
        if !drain(&mut b.g) { return None; }
        for p in &mut b.g.players { p.mana_pool = Default::default(); }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("tapped {} lands {}", b.g.battlefield.iter().filter(|c| c.tapped).count(), b.g.battlefield.iter().filter(|c| c.definition.is_land()).count()));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Permanents that hear a death, and what the creature had on it.
fn watch_deaths(g: &mut GameState, seat: [usize; N]) {
    use catalog as c;
    let mine: [Card; 7] = [c::blood_artist, c::zulaport_cutthroat, c::grim_haruspex, c::syr_konrad_the_grim, c::pitiless_plunderer, c::the_ozolith, c::fecundity];
    let theirs: [Card; 2] = [c::blood_artist, c::yahenni_undying_partisan];
    for (seat, cards) in [(seat[0], &mine[..]), (seat[1], &theirs[..])] {
        for card in cards {
            let id = g.add_card_to_battlefield(seat, card());
            g.clear_sickness(id);
        }
    }
}

/// Destroyed, or dead of damage, of having no toughness left, or sacrificed.
fn perished(def: &CardDefinition, how: &str) -> Option<Vec<String>> {
    use crabomination::effect::{Duration, Value};
    if !def.is_creature() { return None; }
    let run = |other: bool| {
        let mut b = with(def, "die");
        watch_deaths(&mut b.g, b.seat);
        b.g.battlefield_find_mut(b.src)?.add_counters(CounterType::PlusOnePlusOne, 2);
        b.g.computed_permanent(b.src)?;
        let what = || Selector::Target(0);
        let effect = match how {
            _ if !other => Effect::Destroy { what: what() },
            "burnt" => Effect::DealDamage { to: what(), amount: Value::Const(99) },
            "shrunk" => Effect::PumpPT { what: what(), power: Value::ZERO, toughness: Value::Const(-99), duration: Duration::EndOfTurn },
            _ => Effect::SacrificeSelected { what: what() },
        };
        let e = b.g.resolve_effect(&effect, &EffectContext::for_spell(b.me, Some(Target::Permanent(b.src)), 0, 0)).ok()?;
        b.g.dispatch_triggers_for_events(&e);
        let e = b.g.check_state_based_actions();
        b.g.dispatch_triggers_for_events(&e);
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[]);
        out.push(portrait(&b.g, b.src));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Put onto the battlefield from the hand, or raised from the graveyard, or exiled and returned.
fn raised(def: &CardDefinition, how: &str) -> Option<Vec<String>> {
    let run = |other: bool| {
        let mut b = with(def, "etb");
        if std::env::var_os("WATCHED").is_some() { watch_entries(&mut b.g, b.seat); }
        let ctx = EffectContext::for_spell(b.me, Some(Target::Permanent(b.src)), 0, 0);
        let this = || Selector::Target(0);
        if !other {
            arrive(&mut b.g, b.me, b.src)?;
        } else {
            let (i, me) = (b.g.players[b.me].hand.iter().position(|c| c.id == b.src)?, b.me);
            let card = b.g.players[me].hand.remove(i);
            let effect = if how == "raised" {
                b.g.players[me].graveyard.push(card);
                let to = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
                Effect::Move { what: this(), to }
            } else {
                b.src = b.g.add_card_to_battlefield(me, def.clone());
                Effect::ExileAndReturnUnderYourControl { what: this() }
            };
            let ctx = EffectContext { targets: vec![Target::Permanent(b.src)], ..ctx };
            let e = b.g.resolve_effect(&effect, &ctx).ok()?;
            b.g.dispatch_triggers_for_events(&e);
            b.g.check_state_based_actions();
        }
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// The card enters, or a token copy of it does; then `ev`.
fn minted(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |token: bool| {
        let b = base();
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        if std::env::var_os("WATCHED").is_some() { watch_entries(&mut g, b.seat); }
        let model = g.add_card_to_battlefield(b.me, def.clone());
        let known: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
        let src = if token {
            let mint = crabomination::effect::shortcut::token_copy_of(crabomination::effect::PlayerRef::You, crabomination::effect::Value::ONE, Selector::ExactObjects(vec![model]));
            let e = g.resolve_effect(&mint, &EffectContext::for_spell(b.me, None, 0, 0)).ok()?;
            g.dispatch_triggers_for_events(&e);
            g.battlefield.iter().find(|c| !known.contains(&c.id) && c.is_token && c.definition.name == def.name)?.id
        } else {
            let c = g.add_card_to_hand(b.me, def.clone());
            put(&mut g, b.me, c)?;
            c
        };
        g.remove_from_battlefield_to_exile(model);
        g.exile.retain(|c| c.id != model);
        g.check_state_based_actions();
        while let Some(i) = g.stack.iter().position(|i| matches!(i, StackItem::Trigger { source, .. } if *source == model)) { g.stack.remove(i); }
        let mut b = Board { g, me: b.me, src, seat: b.seat };
        if !drain(&mut b.g) { return None; }
        if ev != "etb" {
            b.g.battlefield_find(src)?;
            b.g.clear_sickness(src);
            let _ = after(&mut b, ev);
            if !drain(&mut b.g) { return None; }
        }
        let mut out = digest(&b.g, &b.seat, &[src]);
        out.push(portrait(&b.g, src));
        Some(out)
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "card" } else { "token" })]),
    }
}

/// A token copy of the card, against one of a token copy of it ("recopied"), or
/// of the card after effects have changed all they can about it ("touched").
fn copied_twice(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    use crabomination::card::{CreatureType, Keyword};
    use crabomination::effect::{Duration, PlayerRef, Value, shortcut::token_copy_of};
    let run = |second: bool| {
        let b = base();
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        let mut model = g.add_card_to_battlefield(b.me, def.clone());
        let clear = |g: &mut GameState, model: CardId| {
            g.remove_from_battlefield_to_exile(model);
            g.exile.retain(|c| c.id != model);
            g.stack.clear();
        };
        let copy = |g: &mut GameState, model: CardId| {
            let known: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
            let mint = token_copy_of(PlayerRef::You, Value::ONE, Selector::ExactObjects(vec![model]));
            let e = g.resolve_effect(&mint, &EffectContext::for_spell(b.me, None, 0, 0)).ok()?;
            Some((g.battlefield.iter().find(|c| !known.contains(&c.id) && c.is_token && c.definition.name == def.name)?.id, e))
        };
        if second && how == "recopied" {
            let (first, _) = copy(&mut g, model)?;
            clear(&mut g, model);
            model = first;
        }
        if second && how == "touched" {
            let what = || Selector::Target(0);
            let rest = Duration::Permanent;
            for e in [
                Effect::AddCounter { what: what(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
                Effect::GrantKeyword { what: what(), keyword: Keyword::Shadow, duration: rest },
                Effect::GainActivatedAbility { what: what(), ability: Box::default(), duration: rest },
                Effect::GrantTriggeredAbility { what: what(), trigger: Box::new(crabomination::effect::shortcut::etb(Effect::GainLife { who: Selector::You, amount: Value::ONE })), duration: rest },
                Effect::BecomeColor { what: what(), colors: vec![crabomination::mana::Color::White], duration: rest, additive: false },
                Effect::BecomeCreatureType { what: what(), creature_types: vec![CreatureType::Homarid], duration: rest },
                Effect::SetBasePT { what: what(), power: Value::Const(7), toughness: Value::Const(7), duration: rest },
            ] {
                // (Not its abilities: what the original does to its copy would go too.)
                let at = EffectContext::for_spell(b.me, Some(Target::Permanent(model)), 0, 0);
                let _ = g.resolve_effect(&e, &at);
            }
        }
        g.stack.clear();
        let (src, e) = copy(&mut g, model)?;
        g.dispatch_triggers_for_events(&e);
        while let Some(i) = g.stack.iter().position(|i| matches!(i, StackItem::Trigger { source, .. } if *source == model)) { g.stack.remove(i); }
        g.remove_from_battlefield_to_exile(model);
        g.exile.retain(|c| c.id != model);
        while let Some(i) = g.stack.iter().position(|i| matches!(i, StackItem::Trigger { source, .. } if *source == model)) { g.stack.remove(i); }
        let mut b = Board { g, me: b.me, src, seat: b.seat };
        if !drain(&mut b.g) { return None; }
        if ev != "etb" {
            b.g.battlefield_find(src)?;
            b.g.clear_sickness(src);
            let _ = after(&mut b, ev);
            if !drain(&mut b.g) { return None; }
        }
        let mut out = digest(&b.g, &b.seat, &[src]);
        out.push(portrait(&b.g, src));
        Some(out)
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "once" } else { "twice" })]),
    }
}

/// `cast` at the targets a headless seat picks, or at none where the spell names none and the guess is refused.
fn aimed_or_not(b: &Board, def: &CardDefinition, cast: impl Fn(Option<Target>, Vec<Target>) -> GameAction) -> GameAction {
    let (target, more) = b.g.auto_targets_for_effect_all_slots(&def.effect, b.me, None);
    let mut probe = b.g.clone();
    if target.is_none() || probe.perform_action(cast(target.clone(), more.clone())).is_ok() { cast(target, more) } else { cast(None, vec![]) }
}

/// Permanents that hear, tax, and discount what is cast and what it aims at.
fn watch(b: &mut Board) {
    use catalog as c;
    let mine: [Card; 6] = [c::archmage_emeritus, c::gisa_the_hellraiser, c::up_the_beanstalk, c::guttersnipe, c::battlefield_thaumaturge, c::killian_ink_duelist];
    let theirs: [Card; 5] = [c::terror_of_the_peaks, c::hinata_dawn_crowned, c::thalia_guardian_of_thraben, c::eidolon_of_the_great_revel, c::kopala_warden_of_waves];
    for (seat, cards) in [(b.seat[0], &mine[..]), (b.seat[1], &theirs[..])] {
        for card in cards {
            let id = b.g.add_card_to_battlefield(seat, card());
            b.g.clear_sickness(id);
        }
    }
}

/// The spell cast from the hand, and from exile by "you may cast that card".
fn zone(def: &CardDefinition, how: &str) -> Option<Vec<String>> {
    if def.is_land() { return None; }
    // Modes named as it is cast: the plain hand cast names one, an engine's cast what it should.
    if ["Spree", "Tiered", "ChooseMode", "Escalate"].iter().any(|m| format!("{:?}", def.effect).starts_with(m)) { return None; }
    // An X is 0 without paying, and a permanent has no flashback.
    if matches!(how, "free" | "plotted") && def.cost.has_x() || how == "flashback" && def.is_permanent() { return None; }
    let legend = def.supertypes.contains(&crabomination::card::Supertype::Legendary) && def.is_creature();
    if how == "command" && !legend { return None; }
    let run = |exiled: bool| {
        let mut b = with(def, "etb");
        if std::env::var_os("WATCHED").is_some() { watch(&mut b); }
        if how == "escaped" { b.g.add_card_to_battlefield(b.me, catalog::underworld_breach()); }
        // What the escape exiles, there for it alone.
        let fuel: Vec<CardId> = if exiled && how == "escaped" { (0..3).map(|_| b.g.add_card_to_graveyard(b.me, catalog::ornithopter())).collect() } else { vec![] };
        if how == "command" {
            // Its owner's commander either way: "if you control your commander".
            b.g.players[b.me].commanders.push(b.src);
        }
        if exiled && how == "command" {
            let i = b.g.players[b.me].hand.iter().position(|c| c.id == b.src)?;
            let card = b.g.players[b.me].hand.remove(i);
            b.g.players[b.me].command.push(card);
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let cast = |target, additional_targets| GameAction::CastFromCommandZone { card_id: b.src, target, additional_targets, mode: None, x_value: Some(2), alternative: false, pitch_card: None };
            let cast = aimed_or_not(&b, def, cast);
            if let Err(e) = b.g.perform_action(cast) { return Some(vec![format!("refused {e:?}")]); }
        } else if exiled && how == "flashback" {
            let ctx = EffectContext::for_spell(b.me, None, 0, 0);
            let what = || Selector::ExactObjects(vec![b.src]);
            let to = crabomination::effect::ZoneDest::Graveyard;
            b.g.resolve_effect(&Effect::Move { what: what(), to }, &ctx).ok()?;
            b.g.resolve_effect(&Effect::GrantFlashbackThisTurn { what: what() }, &ctx).ok()?;
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let cast = |target, additional_targets| GameAction::CastFlashback { card_id: b.src, target, additional_targets, mode: None, x_value: Some(2) };
            let cast = aimed_or_not(&b, def, cast);
            if let Err(e) = b.g.perform_action(cast) { return Some(vec![format!("refused {e:?}")]); }
        } else if exiled && matches!(how, "escaped" | "plotted") {
            let ctx = EffectContext::for_spell(b.me, None, 0, 0);
            let what = || Selector::ExactObjects(vec![b.src]);
            let to = if how == "plotted" { crabomination::effect::ZoneDest::Exile } else { crabomination::effect::ZoneDest::Graveyard };
            b.g.resolve_effect(&Effect::Move { what: what(), to }, &ctx).ok()?;
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let (card_id, mode, x_value) = (b.src, None, Some(2));
            let cast = |target, additional_targets| match how {
                "plotted" => GameAction::CastPlotted { card_id, target, additional_targets, mode, x_value },
                _ => GameAction::CastEscape { card_id, exile_cards: fuel.clone(), target, additional_targets, mode, x_value },
            };
            if how == "plotted" { b.g.plotted_cards.insert(b.src); }
            let cast = aimed_or_not(&b, def, cast);
            if let Err(e) = b.g.perform_action(cast) { return Some(vec![format!("refused {e:?}")]); }
        } else if exiled && how == "free" {
            let ctx = EffectContext::for_spell(b.me, None, 0, 0);
            let what = || Selector::ExactObjects(vec![b.src]);
            let to = crabomination::effect::ZoneDest::Exile;
            b.g.resolve_effect(&Effect::Move { what: what(), to }, &ctx).ok()?;
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let cast = Effect::CastWithoutPayingImmediate {
                what: what(),
                source_zone: crabomination::card::Zone::Exile,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            };
            let e = b.g.resolve_effect(&cast, &ctx).ok()?;
            b.g.dispatch_triggers_for_events(&e);
        } else if exiled {
            let ctx = EffectContext::for_spell(b.me, None, 0, 0);
            let what = || Selector::ExactObjects(vec![b.src]);
            let to = crabomination::effect::ZoneDest::Exile;
            b.g.resolve_effect(&Effect::Move { what: what(), to }, &ctx).ok()?;
            let may = Effect::GrantMayPlay {
                what: what(),
                duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            };
            b.g.resolve_effect(&may, &ctx).ok()?;
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let cast = |target, additional_targets| GameAction::CastFromZoneWithoutPaying { card_id: b.src, target, additional_targets, mode: None, x_value: Some(2) };
            let cast = aimed_or_not(&b, def, cast);
            if let Err(e) = b.g.perform_action(cast) { return Some(vec![format!("refused {e:?}")]); }
        } else {
            cast_me(&mut b)?;
        }
        if !drain(&mut b.g) { return None; }
        // The spell itself goes to exile after a flashback, and mana stays.
        let skip = match how { "flashback" => vec![b.src], "escaped" => fuel, _ => vec![] };
        if matches!(how, "free" | "plotted") { for p in &mut b.g.players { p.mana_pool = Default::default(); } }
        Some(digest(&b.g, &b.seat, &skip))
    };
    let (hand, there) = (run(false)?, run(true)?);
    // An effect's cast is aimed by another picker: only the totals compare.
    if how == "free" && totals(&hand) == totals(&there) { return None; }
    diff(hand, there)
}

/// What a digest adds up to whoever and whatever it names: the cards in each
/// zone, life, counters, tapped permanents.
fn totals(d: &[String]) -> Vec<i64> {
    let mut t = vec![0i64; 8];
    for l in d {
        let f: Vec<&str> = l.split_whitespace().collect();
        let cards = |at: &str| l.split_once(at).map_or(0, |(_, v)| v.split(',').filter(|c| !c.is_empty()).count() as i64);
        match f[..] {
            ["bf", ..] => {
                t[0] += 1;
                t[1] += i64::from(l.contains(" t1 "));
                let (a, b) = (l.find('[').unwrap_or(0) + 1, l.find(']').unwrap_or(1));
                t[2] += l[a..b].split(' ').filter_map(|n| n.parse::<i64>().ok()).sum::<i64>();
            }
            ["ex", ..] => t[3] += 1,
            [_, "life", n, ..] => t[4] += n.parse::<i64>().unwrap_or(0),
            [_, "hand", ..] => t[5] += cards(" hand "),
            [_, "gy", ..] => t[6] += cards(" gy "),
            [_, "lib", n] => t[7] += n.parse::<i64>().unwrap_or(0),
            _ => {}
        }
    }
    t
}

/// The card at a table of seats that are asked, against one of seats that aren't.
fn asked(def: &CardDefinition, ev: &str, person: bool) -> Option<Vec<String>> {
    AIMS.with_borrow_mut(Vec::clear);
    let run = |ask: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        for p in &mut b.g.players {
            p.wants_ui = ask;
            p.manual_mana = ask && person;
        }
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !ask {
            for it in b.g.stack.iter() {
                let (StackItem::Trigger { target, additional_targets, .. } | StackItem::Spell { target, additional_targets, .. }) = it;
                AIMS.with_borrow_mut(|a| a.extend(target.iter().chain(additional_targets).cloned()));
            }
        }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    REFUSED.set(None);
    let (still, posed) = (run(false), run(true));
    // Refused either way is no lead.
    if let Some(why) = REFUSED.take() { return still.map(|_| vec![why]); }
    match (still, posed) {
        // Another pick is no lead: the totals are.
        (Some(a), Some(b)) => (totals(&a) != totals(&b)).then(|| diff(a, b)).flatten(),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "unasked" } else { "asked" })]),
    }
}

/// Seat `who`'s own turn and what it does to itself and to seat 2, under seat
/// 0's `def` or without it: untap, draw, three spells, a land, mana, a sweep of
/// one-line effects, an attack, the end of the turn.
fn turn_under(def: Option<&CardDefinition>, who: usize, how: &str) -> Option<Vec<String>> {
    use crabomination::effect::{Duration, PlayerRef, Value};
    let mut b = match def {
        Some(def) => with(def, "combat"),
        None => { let b = base(); Board { g: b.g.clone(), me: b.me, src: b.src, seat: b.seat } }
    };
    // What `with` brought along is no difference.
    let bare = &base().g;
    let extra: Vec<CardId> = b.g.battlefield.iter().map(|c| c.id).filter(|&i| bare.battlefield_find(i).is_none()).collect();
    let (me, foe) = (b.seat[who], b.seat[2]);
    silence(&mut b, how);
    let g = &mut b.g;
    g.decider = Box::new(Yes);
    let mut out = vec![];
    let look = |g: &GameState, at: &str, out: &mut Vec<String>| {
        let mine = digest(g, &[me], &extra);
        out.extend(mine.into_iter().filter(|l| l.starts_with("p0 ") || l.starts_with("bf p0 ")).map(|l| format!("{at}: {l}")));
        out.push(format!("{at}: foe {}", g.players[foe].life));
        let mut kinds: Vec<String> = g.battlefield.iter().filter(|c| c.controller == me && !extra.contains(&c.id)).filter_map(|c| {
            let cp = g.computed_permanent(c.id)?;
            let mut lands = format!("{:?}", cp.subtypes().land_types);
            lands.retain(|c| c != ' ');
            Some(format!("{at}: is {} {:?} {:?} {lands} {} kw", c.definition.name, cp.card_types(), cp.colors.to_vec(), cp.keywords().to_vec().len()))
        }).collect();
        kinds.sort();
        out.extend(kinds);
    };
    let ids: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == me).map(|c| c.id).collect();
    for &i in &ids { g.battlefield_find_mut(i)?.tapped = true; }
    g.active_player_idx = me;
    g.priority.player_with_priority = me;
    g.step = TurnStep::Untap;
    for _ in 0..40 { if g.step == TurnStep::PreCombatMain && g.active_player_idx == me { break; } pass(g)?; }
    look(g, "turn", &mut out);
    for (def, target) in [(catalog::craw_wurm as Card, None), (catalog::lightning_bolt, Some(Target::Player(foe))), (catalog::glorious_anthem, None)] {
        g.players[me].mana_pool.empty();
        for c in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(c, 8); }
        let c = g.add_card_to_hand(me, def());
        let cast = g.perform_action(GameAction::CastSpell { card_id: c, target, additional_targets: vec![], mode: None, x_value: None }).is_ok();
        out.push(format!("cast {} {cast} left {}", def().name, g.players[me].mana_pool.total()));
        if !drain(g) { return None; }
    }
    let land = g.add_card_to_hand(me, catalog::mountain());
    out.push(format!("land {}", g.perform_action(GameAction::PlayLand(land)).is_ok()));
    if !drain(g) { return None; }
    g.players[me].mana_pool.empty();
    out.push(format!("tap {}", g.perform_action(GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok()));
    look(g, "main", &mut out);
    let bear = g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Grizzly Bears")?.id;
    let (you, this, two) = (|| Selector::Player(PlayerRef::You), || Selector::Target(0), || Value::Const(2));
    let acts = [
        ("gain", Effect::GainLife { who: you(), amount: two() }),
        ("lose", Effect::LoseLife { who: you(), amount: two() }),
        ("draw", Effect::Draw { who: you(), amount: two() }),
        ("discard", Effect::Discard { who: you(), amount: Value::ONE, random: false }),
        ("mill", Effect::Mill { who: you(), amount: two() }),
        ("scry", Effect::Scry { who: PlayerRef::You, amount: two() }),
        ("counter", Effect::AddCounter { what: this(), kind: CounterType::PlusOnePlusOne, amount: two() }),
        ("token", crabomination::effect::shortcut::mint_treasures(1)),
        ("ping", Effect::DealDamageFrom { source: this(), to: Selector::Player(PlayerRef::Seat(foe)), amount: two() }),
        ("hurt", Effect::DealDamageFrom { source: this(), to: you(), amount: two() }),
        ("pump", Effect::PumpPT { what: this(), power: two(), toughness: two(), duration: Duration::EndOfTurn }),
        ("sacrifice", Effect::SacrificeSelected { what: this() }),
    ];
    for (at, effect) in acts {
        let ctx = EffectContext::for_spell(me, Some(Target::Permanent(bear)), 0, 0);
        if let Ok(ev) = g.resolve_effect(&effect, &ctx) { g.dispatch_triggers_for_events(&ev); }
        if !drain(g) { return None; }
        look(g, at, &mut out);
    }
    let angel = g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Serra Angel").map(|c| c.id);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = me;
    if let Some(attacker) = angel {
        out.push(format!("attack {}", g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(foe) }])).is_ok()));
    }
    for _ in 0..60 { if g.active_player_idx != me || g.is_game_over() { break; } pass(g)?; }
    look(g, "over", &mut out);
    Some(out)
}

/// Seat `who`'s turn with and without seat 0's `def`, first difference first.
fn beside(def: &CardDefinition, who: usize, how: &str) -> Option<Vec<String>> {
    static BARE: [std::sync::OnceLock<Option<Vec<String>>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let bare = BARE[who].get_or_init(|| turn_under(None, who, "")).clone()?;
    let mut d = diff(bare, turn_under(Some(def), who, how)?)?;
    d.truncate(6);
    Some(d)
}

/// Shuts the permanent under test up as `how` says, once the board has seen it.
fn silence(b: &mut Board, how: &str) {
    use crabomination::effect::Duration;
    let (me, src) = (b.me, b.src);
    let effect = match how {
        "muted" => Effect::LoseAllAbilities { what: Selector::Target(0), duration: Duration::Permanent },
        "masked" => Effect::TurnFaceDown { what: Selector::Target(0) },
        "gone" => Effect::Exile { what: Selector::Target(0) },
        _ => return,
    };
    // A check of state-based actions bakes what statics lend.
    upon(&mut b.g, me, src, Effect::Noop);
    let _ = b.g.check_state_based_actions();
    upon(&mut b.g, me, src, effect);
    let _ = b.g.check_state_based_actions();
}

/// `ev` with a silenced `def` in play and with nothing there.
fn deaf(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    if ev.starts_with("act") { return None; }
    if ev.contains("attack") || ev == "damage" { return if how == "muted" { toothless(def, ev) } else { None }; }
    let bare = base();
    let mut a = Board { g: bare.g.clone(), me: bare.me, src: bare.src, seat: bare.seat };
    a.g.decider = Box::new(Yes);
    let mut b = with(def, ev);
    let extra: Vec<CardId> = b.g.battlefield.iter().map(|c| c.id).filter(|&i| bare.g.battlefield_find(i).is_none()).collect();
    silence(&mut b, how);
    fire(&mut a, ev)?;
    if fire(&mut b, ev).is_none() { return Some(vec!["refused".into()]); }
    if !drain(&mut a.g) || !drain(&mut b.g) { return None; }
    diff(digest(&a.g, &a.seat, &[]), digest(&b.g, &b.seat, &extra))
}

/// A muted `def`, or its bearer, attacks as a card printed blank would.
fn toothless(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.dynamic_pt.is_some() { return None; }
    let mut blank = def.clone();
    blank.triggered_abilities.clear();
    blank.activated_abilities.clear();
    blank.static_abilities.clear();
    blank.keywords.clear();
    blank.equipped_bonus = None;
    blank.soulbond_bonus = None;
    let mut a = with(&blank, ev);
    let mut b = with(def, ev);
    silence(&mut b, "muted");
    match (fire(&mut a, ev), fire(&mut b, ev)) {
        (Some(_), Some(_)) => {}
        (None, None) => return None,
        (a, _) => return Some(vec![if a.is_some() { "refused" } else { "only muted" }.into()]),
    }
    if !drain(&mut a.g) || !drain(&mut b.g) { return None; }
    diff(digest(&a.g, &a.seat, &[]), digest(&b.g, &b.seat, &[]))
}

fn diff(a: Vec<String>, b: Vec<String>) -> Option<Vec<String>> {
    if a == b { return None; }
    let mut bb = b.clone();
    let mut out = vec![];
    for x in &a { if let Some(i) = bb.iter().position(|y| y == x) { bb.remove(i); } else { out.push(format!("-{x}")); } }
    out.extend(bb.into_iter().map(|x| format!("+{x}")));
    (!out.is_empty()).then_some(out)
}

fn cast_me(b: &mut Board) -> Option<()> {
    let me = b.me;
    let g = &mut b.g;
    for c in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(c, 8); }
    let def = g.players[me].hand.iter().find(|c| c.id == b.src)?.definition.clone();
    if def.is_land() { g.perform_action(GameAction::PlayLand(b.src)).ok()?; return Some(()); }
    let ts = g.auto_targets_for_effect_all_slots(&def.effect, me, None);
    let (first, rest) = ts;
    if std::env::var_os("DBG").is_some() { eprintln!("aim {first:?} {rest:?} hostile {:?}", g.default_hostile_opponent(me)); }
    let cast = |target, additional_targets| GameAction::CastSpell { card_id: b.src, target, additional_targets, mode: None, x_value: Some(2) };
    // The aim is a guess for a spell that names no target, and refused; tried on
    // a seat that isn't asked, whose cast fails before a question can hide it.
    let mut probe = g.clone();
    for p in &mut probe.players { p.wants_ui = false; p.manual_mana = false; }
    let aimed = first.is_none() || probe.perform_action(cast(first.clone(), rest.clone())).is_ok();
    let r = g.perform_action(if aimed { cast(first, rest) } else { cast(None, vec![]) });
    if let (Err(e), true) = (&r, std::env::var_os("DBG").is_some()) { eprintln!("cast refused: {e:?}"); }
    r.ok()?;
    Some(())
}

fn rotated(def: &CardDefinition, ev: &str, rot: usize) -> Option<Vec<String>> {
    static B: [std::sync::OnceLock<Board>; N] = [const { std::sync::OnceLock::new() }; N];
    let base = B[rot].get_or_init(|| board(&catalog::grizzly_bears(), rot, false));
    let mut g = base.g.clone();
    g.decider = Box::new(Yes);
    let src = if ev != "self" { let id = g.add_card_to_battlefield(base.me, def.clone()); g.clear_sickness(id); id } else { g.add_card_to_hand(base.me, def.clone()) };
    let mut b = Board { g, me: base.me, src, seat: base.seat };
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    if !drain(&mut b.g) { return None; }
    Some(digest(&b.g, &b.seat, &[]))
}

thread_local! {
    /// Where the last panic was.
    static PANICKED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static EV: Vec<&'static str> = std::env::var("EV").map_or(vec![], |v| v.leak().split(',').collect());
}

/// The back, flipped, Adventure, Omen, prepared and right halves of `def`, each as a card of its own.
fn other_faces(def: &CardDefinition) -> Vec<CardDefinition> {
    let half = |name: &'static str, cost: &crabomination::mana::ManaCost, types: &[crabomination::card::CardType], effect: &Effect| CardDefinition {
        name,
        cost: cost.clone(),
        card_types: types.to_vec(),
        effect: effect.clone(),
        ..Default::default()
    };
    let mut out: Vec<CardDefinition> = [def.back_face.as_deref(), def.flip_face.as_deref(), def.prepare_spell.as_deref()].into_iter().flatten().cloned().collect();
    out.extend([&def.adventure, &def.omen].into_iter().flatten().map(|a| half(a.name, &a.cost, &a.card_types, &a.effect)));
    out.extend(def.split.iter().map(|s| half(def.name, &s.right.cost, &s.right.card_types, &s.right.effect)));
    out
}

/// The relations a card without an ability can break too. (One a line: two sessions add to it at once.)
const EVERY_CARD: &[&str] = &[
    "doubled",
    "unbotted",
    "sided",
    "shunned",
    "hoarded",
    "guised",
    "second",
    "abled",
    "agree",
    "aimed",
    "ally",
    "anew",
    "animated",
    "deeds",
    "stilled",
    "annulled",
    "arted",
    "asked",
    "astray",
    "barred",
    "labelled",
    "tagged",
    "offered",
    "permits",
    "spurned",
    "blinktgt",
    "buried",
    "carried",
    "coined",
    "command",
    "crowned",
    "denied",
    "enslaved",
    "faded",
    "fizzle",
    "fees",
    "escaped",
    "flashback",
    "flashed",
    "free",
    "flickered",
    "plotted",
    "raised",
    "burnt",
    "shrunk",
    "given",
    "grounded",
    "grown",
    "halved",
    "hueless",
    "huge",
    "idle",
    "infected",
    "interposed",
    "interrupted",
    "keyed",
    "landed",
    "lapsed",
    "leak",
    "left",
    "lit",
    "midcast",
    "mimicked",
    "homecoming",
    "fresh",
    "reentered",
    "remanded",
    "faced",
    "minted",
    "minus",
    "nextday",
    "newday",
    "rearranged",
    "renumbered",
    "designated",
    "quickened",
    "overtime",
    "overheard",
    "witnessed",
    "nextslot",
    "offturn",
    "onloan",
    "orphaned",
    "owed",
    "paid",
    "person",
    "pinned",
    "priced",
    "recopied",
    "refused",
    "regenerating",
    "reloaded",
    "reprinted",
    "restarted",
    "resold",
    "renamed",
    "rested",
    "returned",
    "richer",
    "rot",
    "settled",
    "shed",
    "shifted",
    "shut",
    "singled",
    "sized",
    "snuffed",
    "stacked",
    "strangers",
    "swamped",
    "sworn",
    "textless",
    "thinned",
    "tinted",
    "told",
    "touched",
    "turned",
    "twin",
    "typed",
    "unveiled",
    "vain",
    "veiled",
    "warded",
    "whole",
    "wild",
    "ways",
    "worded",
    "yesterday",
    "zone",
];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a[1].clone();
    let only = a.get(2).cloned().filter(|s| !s.is_empty());
    std::panic::set_hook(Box::new(|p| PANICKED.set(p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line())))));
    let defs: Vec<_> = crabomination::catalog::sets::all_factories::all_catalog_card_factories().collect();
    // `costs`: each activated ability's row as the client shows it (`scripts/cost_rows.py`).
    if mode == "costs" {
        for def in defs.iter().map(|f| f()) {
            for (face, d) in std::iter::once(&def).chain(def.back_face.as_deref()).enumerate() {
                for (i, a) in d.activated_abilities.iter().enumerate() {
                    let [cost, gate, effect] = crabomination::server::view::ability_words(a, d);
                    println!("{}\t{face}.{i}\t{cost}\t{gate}\t{}\t{effect}", def.name, a.condition.as_ref().map_or(String::new(), |c| format!("{c:?}")));
                }
                for (i, t) in d.triggered_abilities.iter().enumerate() {
                    println!("{}\t{face}.t{i}\t{}\t\t{:?}\t", def.name, crabomination::server::view::trigger_text(t), t.event.filter);
                }
            }
        }
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let runs = std::sync::atomic::AtomicUsize::new(0);
    // `PART=1/4`: every fourth card, from the second.
    let (part, parts) = std::env::var("PART").ok()
        .and_then(|p| p.split_once('/').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((0usize, 1usize));
    // `TRACE=1`: what runs, before it runs: the last name is the one that never came back.
    let trace = std::env::var_os("TRACE").is_some();
    // `TEXTS=1`: only the cards a Commander game words otherwise (`decks/commander_texts.rs`).
    let texts = std::env::var_os("TEXTS").is_some();
    // `FACES=1`: what else is printed on a card (its back, its Adventure, its right half ..), each as a card of its own.
    let faces = std::env::var_os("FACES").is_some();
    std::thread::scope(|s| { for _ in 0..if trace { 1 } else { 4 } {
        std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(f) = defs.get(i) else { break };
            if i % parts != part { continue; }
            let def = f();
            if only.as_ref().is_some_and(|o| !o.split('|').any(|o| o == def.name)) { continue; }
            // The boards are Commander games, and so is the card's text.
            let def = match catalog::commander_text(&def) {
                Some(text) => text,
                None if texts => continue,
                None => def,
            };
            for def in if faces { other_faces(&def) } else { vec![def] } {
            // The stand-ins differ at once or not at all: few events, one row a card.
            let once = matches!(mode.as_str(), "veiled" | "unveiled" | "textless" | "minted" | "recopied" | "touched");
            let evs = match mode.as_str() {
                "minted" | "recopied" | "touched" => vec!["etb", "gone", "upkeep"],
                "conferred" | "baked" | "armed" => events().into_iter().chain(["gone", "left", "shot", "tapped"]).collect(),
                "mimicked" => vec!["etb", "self", "gone", "upkeep", "attack", "act0", "die", "cast"],
                "traded" | "vanished" => subject::DOINGS.to_vec(),
                "cremated" | "risen" => vec!["die"],
                "swept" => together::SWEEPS.to_vec(),
                "lastbreath" => vec!["die"],
                "batched" => [together::AT_ONCE, together::TWO_OF].concat(),
                "legion" => vec!["attack", "o-attack", "hit", "o-hit", "blocked", "o-blocked"],
                "paired" | "tokened" => together::AT_ONCE.to_vec(),
                "strangers" => events().into_iter().chain(["dying"]).collect(),
                "ways" => ways::events(),
                "barred" | "labelled" => carried::ZONES.to_vec(),
                "tagged" => vec!["upkeep"],
                "permits" | "spurned" => vec!["upkeep", "etb", "damage", "act0", "act1", "act2"],
                "shut" | "fees" | "offered" => vec!["upkeep", "etb", "die"],
                "unspelled" => vec!["x spell", "creature", "artifact"],
                "fresh" | "reentered" | "remanded" | "reprinted" | "restarted" | "newday" => vec!["etb", "self", "act0", "act1", "attack", "upkeep"],
                _ if once => vec!["gone", "shot", "tapped", "upkeep", "attack", "enter", "die", "cast", "act0"],
                _ => events(),
            };
            // `EV=o-attack,end`: these events instead.
            let evs = EV.with(|e| if e.is_empty() { evs } else { e.clone() });
            for ev in evs {
                let perm = def.is_permanent();
                if (ev != "self") && !perm { continue; }
                if mode != "legion" && matches!(ev, "attack" | "damage" | "blocked" | "o-blocks") && !def.is_creature() && !def.is_aura() && !def.subtypes.artifact_subtypes.iter().any(|t| format!("{t:?}") == "Equipment") { continue; }
                if mode == "rot" && ev == "etb" { continue; }
                // An Aura put there outside a resolution asks for its host unheard.
                if matches!(mode.as_str(), "asked" | "person") && ev == "etb" && def.is_aura() { continue; }
                if ev.starts_with("act") && def.activated_abilities.is_empty() { continue; }
                if mode == "subject" && !matches!(ev, "enter" | "land") { continue; }
                if !EVERY_CARD.contains(&mode.as_str()) && !locks::MODES.contains(&mode.as_str()) && def.triggered_abilities.is_empty() && def.activated_abilities.is_empty() && def.keywords.is_empty() && def.static_abilities.is_empty() { continue; }
                if trace { eprintln!("{} {ev}", def.name); }
                let r = catch_unwind(AssertUnwindSafe(|| match mode.as_str() {
                    "lki" => lki(&def, ev, false),
                    "subject" => lki(&def, ev, true),
                    "fizzle" => fizzle(&def, ev),
                    "clone" => if ev == "etb" || ev == "self" || !def.is_creature() { None } else { clone(&def, ev) },
                    "twin" => if ev == "self" { twin(&def) } else { None },
                    "left" => if ev == "etb" { None } else { left(&def, ev) },
                    "blink" => if ev == "self" { None } else { changed(&def, ev, "source", "blink") },
                    "blinksubj" => if matches!(ev, "enter" | "land" | "o-enter" | "o-land") { changed(&def, ev, "subject", "blink") } else { None },
                    "reborn" => if matches!(ev, "etb" | "self") { None } else { reborn(&def, ev) },
                    "shed" => shed(&def, ev),
                    "blinktgt" => changed(&def, ev, "targets", "blink"),
                    "swiped" | "blank" | "phased" => if ev == "self" { None } else { changed(&def, ev, "source", &mode) },
                    "zone" | "command" | "flashback" | "free" | "escaped" | "plotted" => if ev == "self" { zone(&def, &mode) } else { None },
                    "theirs" | "own" => if ev == "etb" { beside(&def, usize::from(mode == "theirs"), "") } else { None },
                    "muted" | "masked" | "gone" => match ev {
                        "etb" => beside(&def, 0, &mode),
                        "self" => beside(&def, 1, &mode),
                        _ => deaf(&def, ev, &mode),
                    },
                    "burnt" | "shrunk" | "given" => if ev == "etb" { perished(&def, &mode) } else { None },
                    "raised" | "flickered" => if ev == "etb" { raised(&def, &mode) } else { None },
                    "doubled" => twice::doubled(&def, ev),
                    "hoarded" => if ev == if perm { "etb" } else { "self" } { ways::hoarded(&def) } else { None },
                    "shunned" => if ev == if perm { "etb" } else { "self" } { ways::shunned(&def) } else { None },
                    "sided" => if ev == if perm { "etb" } else { "self" } { ways::sided(&def) } else { None },
                    "unbotted" => if ev == if perm { "etb" } else { "self" } { ways::unbotted(&def) } else { None },
                    "guised" => states::guised(&def, ev),
                    "second" => if ev == "etb" { twice::second(&def) } else { None },
                    "quit" => leave::quit(&def, ev),
                    "parted" => leave::parted(&def, ev),
                    "returned" => if matches!(ev, "etb" | "self") { None } else { leave::returned(&def, ev) },
                    "willed" => if matches!(ev, "etb" | "self") { None } else { leave::willed(&def, ev) },
                    "thinned" => leave::thinned(&def, ev),
                    "faded" => leave::faded(&def, ev),
                    "crowned" => leave::crowned(&def, ev),
                    "midway" => if matches!(ev, "attack" | "o-attack") { leave::midway(&def, ev) } else { None },
                    "agree" => aim::agree(&def, ev),
                    "aimed" => aim::aimed(&def, ev),
                    "idle" => aim::idle(&def, ev),
                    "nextslot" => aim::next_slot(&def, ev),
                    "paid" => aim::paid(&def, ev),
                    "priced" => price::priced(&def, ev),
                    "lapsed" => price::lapsed(&def, ev),
                    "singled" => aim::singled(&def, ev),
                    "heard" => if ev == "self" { None } else { aim::heard(&def, ev) },
                    "astray" => leave::astray(&def, ev),
                    "vain" => leave::vain(&def, ev),
                    "shifted" => bench_types::shifted(&def, ev),
                    "animated" => bench_types::animated(&def, ev, true),
                    "deeds" => bench_types::deeds(&def, ev),
                    "stilled" => bench_types::animated(&def, ev, false),
                    "tinted" | "typed" | "arted" | "sworn" | "swamped" | "keyed" | "abled" | "sized" | "grown" | "hueless" | "grounded" => printed::given(&def, ev, &mode),
                    "turned" => if ev == "self" { None } else { states::turned(&def, ev) },
                    "anew" | "nextday" => if matches!(ev, "etb" | "self") { None } else { states::anew(&def, ev, &mode) },
                    "shut" => states::shut(&def, ev),
                    "fees" => states::fees(&def, ev),
                    "ways" => ways::ways(&def, ev),
                    "minus" => states::minus(&def, ev),
                    "snuffed" => states::snuffed(&def, ev),
                    "whole" => whole::whole(&def, ev),
                    "settled" => whole::settled(&def, ev),
                    "leak" => whole::leak(&def, ev),
                    "ally" => whole::ally(&def, ev),
                    "reloaded" => reload::reloaded(&def, ev),
                    "interrupted" => reload::interrupted(&def, ev),
                    "lent" => if matches!(ev, "etb" | "self") { None } else { undo::lent(&def, ev) },
                    "rephased" => if matches!(ev, "etb" | "self") { None } else { undo::rephased(&def, ev) },
                    "oneless" => if matches!(ev, "etb" | "self") { None } else { undo::oneless(&def, ev) },
                    "ordered" => if matches!(ev, "etb" | "self") { None } else { undo::ordered(&def, ev) },
                    "echoed" => if ev == "self" { None } else { undo::echoed(&def, ev) },
                    "traded" | "vanished" => subject::traded(&def, ev, &mode),
                    "onloan" => if ev == "self" { subject::onloan(&def) } else { None },
                    "siege" => if matches!(ev, "attack" | "o-attack") { subject::siege(&def, ev) } else { None },
                    "cremated" | "risen" => subject::after_death(&def, &mode),
                    "unspelled" => subject::unspelled(&def, ev),
                    "denied" => locks::denied(&def, ev),
                    "strangers" => subject::strangers(&def, ev),
                    "batched" => together::batched(&def, ev),
                    "paired" => together::paired(&def, ev),
                    "tokened" => together::tokened(&def, ev),
                    "orphaned" | "resold" => together::orphaned(&def, ev, &mode),
                    "offturn" => together::offturn(&def, ev),
                    "infected" => together::infected(&def, ev),
                    "enslaved" => other_ways::enslaved(&def, ev),
                    "merged" | "beneath" => other_ways::merged(&def, ev, mode == "beneath"),
                    "coined" => if ev == "etb" { other_ways::coined(&def) } else { None },
                    "flashed" => if ev == "etb" { other_ways::flashed(&def) } else { None },
                    "wild" => wild::wild(&def, ev),
                    "legion" => together::legion(&def, ev),
                    "twice" => together::twice(&def, ev),
                    "fallen" => together::fallen(&def, ev),
                    "swept" => together::swept(&def, ev),
                    "lastbreath" => together::last_breath(&def, ev),
                    "apnap" => together::apnap(&def, ev),
                    "owed" => together::owed(&def, ev),
                    "rested" => together::rested(&def, ev),
                    "interposed" => together::interposed(&def, ev),
                    "warded" => together::warded(&def, ev),
                    "midcast" => if ev == "self" { partly::midcast(&def) } else { None },
                    "carried" => carried::carried(&def, ev),
                    "barred" => carried::barred(&def, ev),
                    "labelled" => carried::labelled(&def, ev),
                    "tagged" => states::tagged(&def, ev),
                    "offered" => states::offered(&def, ev),
                    "permits" => states::permits(&def, ev),
                    "spurned" => states::spurned(&def, ev),
                    "halved" => partly::halved(&def, ev),
                    "stacked" => partly::stacked(&def, ev),
                    "buried" => subject::buried(&def, ev),
                    "annulled" => if ev == "self" { undo::annulled(&def) } else { None },
                    "refused" => undo::refused(&def, ev),
                    "huge" => undo::huge(&def, ev),
                    "lit" => undo::lit(&def, ev),
                    "worded" => undo::worded(&def, ev),
                    "told" => told::told(&def, ev),
                    m if locks::MODES.contains(&m) => locks::locked(&def, ev, m),
                    "asked" | "person" => asked(&def, ev, mode == "person"),
                    "veiled" | "unveiled" => if matches!(ev, "etb" | "self") || def.keywords.iter().any(|k| matches!(k, crabomination::card::Keyword::Disguise(_))) { None } else { stands_for(&def, ev, &mode) },
                    "textless" => if matches!(ev, "etb" | "self") { None } else { stands_for(&def, ev, &mode) },
                    "landed" => if ev == "etb" && !def.is_aura() { landed(&def) } else { None },
                    "recopied" | "touched" => if ev == "self" || def.is_aura() { None } else { copied_twice(&def, ev, &mode) },
                    "nought" => if ev == "upkeep" { nought::nought(&def) } else { None },
                    "homecoming" => if ev == "etb" { copies::homecoming(&def) } else { None },
                    "doorway" => if ev == "upkeep" { copies::doorway(&def) } else { None },
                    "struck" => if ev == "damage" || ev == "attack" && def.is_creature() { copies::struck(&def, ev) } else { None },
                    "emblemed" | "spelled" => if matches!(ev, "etb" | "self") || ev.starts_with("act") || matches!(ev, "attack" | "damage" | "blocked" | "o-blocks") { None } else { copies::emblemed(&def, ev, &mode) },
                    "conferred" | "baked" | "armed" => if ev == "self" || ev == "etb" && mode != "conferred" { None } else { copies::conferred(&def, ev, &mode) },
                    "faced" => if ev == "self" { copies::faced(&def) } else { None },
                    "mimicked" => copies::mimicked(&def, ev),
                    "declined" => refusals::declined(&def, ev),
                    "broke" => refusals::broke(&def, ev),
                    "regenerating" => refusals::regenerating(&def, ev),
                    "reprinted" | "restarted" => refusals::reprinted(&def, ev, &mode),
                    "fresh" | "reentered" | "remanded" => refusals::fresh(&def, ev, &mode),
                    "newday" => refusals::newday(&def, ev),
                    "rearranged" => arrangements::rearranged(&def, ev),
                    "renumbered" => arrangements::renumbered(&def, ev),
                    "designated" => arrangements::designated(&def, ev),
                    "quickened" => arrangements::quickened(&def, ev),
                    "overtime" => arrangements::overtime(&def, ev),
                    "overheard" => arrangements::overheard(&def, ev),
                    "witnessed" => arrangements::witnessed(&def, ev),
                    "yesterday" => earlier::yesterday(&def, ev),
                    "renamed" => earlier::renamed(&def, ev),
                    "richer" => earlier::richer(&def, ev),
                    "spent" => earlier::spent(&def, ev),
                    "secondcombat" => earlier::second_combat(&def, ev),
                    "pinned" => earlier::pinned(&def, ev),
                    "unmoved" => earlier::unmoved(&def, ev),
                    "minted" => if ev == "self" || def.is_aura() { None } else { minted(&def, ev) },
                    "stolen" => if ev == "etb" || ev == "self" { None } else { stolen(&def, ev) },
                    _ => { let a = rotated(&def, ev, 0); runs.fetch_add(a.is_some() as usize, std::sync::atomic::Ordering::Relaxed); let b = rotated(&def, ev, 2);
                        match (a, b) { (Some(a), Some(b)) => diff(a, b), (None, None) => None, (a, _) => Some(vec![format!("only {}", if a.is_some() { "0" } else { "2" })]) } }
                }));
                match r {
                    Ok(None) => {}
                    Ok(Some(d)) => {
                        println!("{}\t{ev}\t{}", def.name, d.join(" ; "));
                        if once { break; }
                    }
                    Err(e) => println!("{}\t{ev}\tPANIC at {}: {}", def.name, PANICKED.take(), e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
                }
            }
            }
        }).unwrap();
    } });
    eprintln!("runs {runs:?}");
}
