//! Combat: what a creature's keywords do in a fight, two blockers for one
//! attacker, and the two moments for a trick: once the blocks are in, to win a
//! fight, and before they are, to get past them.

use crabomination::card::{CardId, Keyword};
use crabomination::game::TurnStep;
use crabomination::net::{KnownCard, PermanentView};

use super::coach::{self, advice, left, names, size, spell, stands_in_the_way, survives, Advice, Ask, Spell, Table};

fn has(c: &PermanentView, keyword: &Keyword) -> bool {
    c.keywords.contains(keyword)
}

pub(super) fn advise(t: &Table) -> Option<Advice> {
    let (cv, me) = (t.cv, t.me());
    let my_turn = cv.active_player == me;
    if cv.pending_decision.is_some() {
        return None;
    }
    if let Some(card) = t.hands.aiming.and_then(|id| t.in_hand(id)) {
        return Some(match trick_for(t, card) {
            Some(ours) => coach::aim_at(&card.name, &ours.name, ours.id),
            None => coach::keep_it(card),
        });
    }
    if cv.priority != me || !cv.stack.is_empty() {
        return None;
    }
    match cv.step {
        TurnStep::PreCombatMain if my_turn && !t.hands.passing => before_combat(t),
        TurnStep::PostCombatMain if my_turn && !t.hands.passing => after_combat(t),
        TurnStep::DeclareAttackers if my_turn && t.creatures(me).any(|c| c.attacking) => sent(t),
        TurnStep::DeclareAttackers if my_turn && !t.hands.passing => {
            // Whoever wins it over the blockers, and those that nothing can stop.
            let ready = ready(t);
            let (_, (more, _)) = a_trick(t)?;
            let best = over_the_top(t, &ready, more)?;
            let go = |c: &&PermanentView| c.id == best.id || unstoppable(t, &[*c]) > 0;
            Some(coach::attack_with(t, ready.into_iter().filter(go).collect()))
        }
        TurnStep::DeclareBlockers if !my_turn && cv.declares_blocks(me) => {
            if t.hands.blocks_in { win_the_fight(t) } else { block(t) }
        }
        TurnStep::DeclareBlockers if my_turn => win_the_fight(t),
        _ => None,
    }
}

// ── Your turn ────────────────────────────────────────────────────────────────

/// Our creatures that could attack now or in this turn's combat.
fn ready<'a>(t: &Table<'a>) -> Vec<&'a PermanentView> {
    t.creatures(t.me()).filter(|c| (!c.tapped || c.attacking) && !c.summoning_sick).collect()
}

/// The damage that nothing of the Bot's can stop, if all of `who` attack.
fn unstoppable(t: &Table, who: &[&PermanentView]) -> i32 {
    let free = |c: &&&PermanentView| !t.creatures(t.bot()).any(|b| stands_in_the_way(b, c));
    who.iter().filter(free).map(|c| c.power).sum()
}

/// The creature that wins the game once it flies, `more` stronger, over the
/// Bot's blockers.
fn over_the_top<'a>(t: &Table<'a>, among: &[&'a PermanentView], more: i32) -> Option<&'a PermanentView> {
    let sure = unstoppable(t, among);
    let walks = among.iter().filter(|c| t.creatures(t.bot()).any(|b| stands_in_the_way(b, c)));
    let best = walks.max_by_key(|c| c.power)?;
    let high = t.creatures(t.bot()).any(|b| !b.tapped && (has(b, &Keyword::Flying) || has(b, &Keyword::Reach)));
    (!high && sure < t.bots_life() && sure + best.power + more >= t.bots_life()).then_some(best)
}

fn pump(card: &KnownCard) -> Option<(i32, i32)> {
    if let Some(Spell::Pump(power, toughness)) = spell(&card.name) { Some((power, toughness)) } else { None }
}

/// The trick in hand, if the lands can pay for it: while attackers and blocks are
/// picked nothing can be cast, but right after that it can.
fn a_trick<'a>(t: &Table<'a>) -> Option<(&'a KnownCard, (i32, i32))> {
    let mana = t.mana();
    t.hand().filter(|c| c.cost.cmc() as usize <= mana).find_map(|c| Some((c, pump(c)?)))
}

fn before_combat(t: &Table) -> Option<Advice> {
    if t.new_to("combat") {
        let text = format!(
            "A creature is more than its two numbers. Some fly, some strike first, and an instant can change a fight \
             that has already begun.\n\nThis game is under way. The Bot has {} life left. Point at your creatures to \
             read what they can do.",
            t.bots_life(),
        );
        return Some(advice("combat", "Fights", text, Ask::Next));
    }
    if let Some(land) = coach::play_a_land(t) {
        return Some(land);
    }
    let pass = t.pass();
    if let Some((card, (more, _))) = a_trick(t)
        && let Some(ours) = over_the_top(t, &ready(t), more)
    {
        let (name, mine) = (&card.name, &ours.name);
        let text = format!(
            "The Bot has {life} life. Its blockers could stop your {mine}, but not if it flies: {name} gives it flying, \
             and {power} power.\n\nAttack first. Press {pass} to go to combat.",
            life = t.bots_life(),
            power = ours.power + more,
        );
        return Some(advice("the-win", "There is a way", text, Ask::Pass));
    }
    let attackers = t.attackers();
    let flyer = attackers.iter().find(|c| has(c, &Keyword::Flying));
    if let Some(flyer) = flyer.filter(|_| t.new_to("flying")) {
        let first = attackers.iter().find(|c| has(c, &Keyword::FirstStrike));
        let blocker = t.creatures(t.bot()).find(|c| !c.tapped).map_or("no creature", |c| c.name.as_str());
        let more = first.map_or(String::new(), |first| {
            format!(
                "\n\nYour {} strikes first: it deals its damage before the other one does. If {blocker} blocks it, \
                 {blocker} dies without hitting back.",
                first.name
            )
        });
        let text = format!(
            "Your {} flies, and only something that flies can block it. The Bot has nothing like that.{more}\n\n\
             Press {pass} to go to combat.",
            flyer.name
        );
        return Some(advice("flying", "Attack", text, Ask::Pass));
    }
    // The ones that stay, and why.
    let stays = ready(t).into_iter().find(|c| !attackers.iter().any(|a| a.id == c.id));
    let danger = t.creatures(t.bot()).filter(|c| !c.tapped).max_by_key(|c| c.power);
    if !attackers.is_empty()
        && let (Some(stays), Some(danger)) = (stays, danger)
        && t.new_to("stay-home")
    {
        let text = format!(
            "{who} can go again. The others had better stay: the Bot's {theirs} ({size}) would beat your {mine}, and \
             whoever attacks can't block on the Bot's next turn.\n\nPress {pass} to go to combat.",
            who = names(&attackers),
            theirs = danger.name,
            size = size(danger),
            mine = stays.name,
        );
        return Some(advice("stay-home", "Who goes, and who stays", text, Ask::Pass));
    }
    None
}

fn after_combat(t: &Table) -> Option<Advice> {
    if coach::play_a_land(t).is_some() || coach::best_creature(t, |_| true).is_some() {
        return None;
    }
    let (card, _) = a_trick(t)?;
    let (name, button) = (&card.name, t.end_turn());
    let text = if t.new_to("keep-trick") {
        format!(
            "{name} is worth most in a fight, and the Bot's next attack may bring one. Keep the mana for it.\n\n\
             Press {button}."
        )
    } else {
        format!("Keep {name} for a fight. Press {button}.")
    };
    Some(advice("keep-trick", "Keep the trick", text, Ask::EndTurn))
}

/// The attack is on its way, and the Bot hasn't blocked yet.
fn sent(t: &Table) -> Option<Advice> {
    let attacking: Vec<_> = t.creatures(t.me()).filter(|c| c.attacking).collect();
    let (card, (more, _)) = a_trick(t)?;
    let ours = over_the_top(t, &attacking, more)?;
    let (name, mine) = (&card.name, &ours.name);
    let text = format!(
        "Now, before the Bot picks its blocks. Once a creature is blocked, making it fly is too late.\n\n\
         Click {name}, and then {mine}."
    );
    Some(advice("over", "Before the blocks", text, Ask::Card(card.id)))
}

/// What a trick in hand is best cast on now.
fn trick_for<'a>(t: &Table<'a>, card: &KnownCard) -> Option<&'a PermanentView> {
    let (power, toughness) = pump(card)?;
    if t.cv.step == TurnStep::DeclareAttackers {
        let attacking: Vec<_> = t.creatures(t.me()).filter(|c| c.attacking).collect();
        return over_the_top(t, &attacking, power);
    }
    fight(t, power, toughness).map(|(ours, _)| ours)
}

/// A fight that goes on now, one against one, and is won with that much more.
fn fight<'a>(t: &Table<'a>, power: i32, toughness: i32) -> Option<(&'a PermanentView, &'a PermanentView)> {
    let of = |id: CardId| t.creatures(t.me()).chain(t.creatures(t.bot())).find(|c| c.id == id);
    let mut pairs = t.creatures(t.me()).chain(t.creatures(t.bot())).filter_map(|blocker| {
        let attacker = of(*blocker.blocking_attackers.first()?)?;
        Some(if blocker.controller == t.me() { (blocker, attacker) } else { (attacker, blocker) })
    });
    let count = |id: CardId| t.creatures(t.me()).filter(|c| c.blocking_attackers.contains(&id)).count();
    pairs.find(|(ours, theirs)| {
        let beats = |p: i32, t: i32| ours.power + p >= left(theirs) && left(ours) + t > theirs.power;
        count(theirs.id) < 2 && !beats(0, 0) && beats(power, toughness)
    })
}

fn win_the_fight(t: &Table) -> Option<Advice> {
    let (card, (power, toughness)) = a_trick(t)?;
    let (ours, theirs) = fight(t, power, toughness)?;
    let (name, mine, other) = (&card.name, &ours.name, &theirs.name);
    let becomes = format!("{}/{}", ours.power + power, ours.toughness + toughness);
    let text = if t.new_to("trick") {
        format!(
            "The Bot can't change its mind any more: your {mine} fights its {other}. As it stands you would lose.\n\n\
             Now {name} makes your {mine} {becomes}, against {}. Click {name}, and then {mine}.",
            size(theirs)
        )
    } else {
        format!("{name} makes your {mine} {becomes}, which beats {other}. Click {name}.")
    };
    Some(advice("trick", "After the blocks", text, Ask::Card(card.id)))
}

// ── The Bot's turn ───────────────────────────────────────────────────────────

/// The blocks to make: each of ours, and what it blocks. One that wins alone,
/// one that wins with the trick in hand, or as many as it takes.
fn blocks<'a>(t: &Table<'a>) -> Option<(Vec<&'a PermanentView>, &'a PermanentView)> {
    let theirs = t.creatures(t.bot()).filter(|c| c.attacking).max_by_key(|c| c.power)?;
    let mut ours: Vec<_> =
        t.creatures(t.me()).filter(|c| !c.tapped && t.cv.block_is_legal(c.id, theirs.id)).collect();
    // The one that is missed least goes first.
    ours.sort_by_key(|c| (has(c, &Keyword::Flying), has(c, &Keyword::FirstStrike), c.power + c.toughness));
    if let Some(alone) = ours.iter().find(|c| survives(c, theirs)) {
        return Some((vec![alone], theirs));
    }
    if let Some((_, (power, toughness))) = a_trick(t)
        && let Some(with) = ours.iter().find(|c| c.power + power >= left(theirs) && left(c) + toughness > theirs.power)
    {
        return Some((vec![with], theirs));
    }
    let mut hits = 0;
    let enough = ours.iter().position(|c| {
        hits += c.power;
        hits >= left(theirs)
    })?;
    ours.truncate(enough + 1);
    Some((ours, theirs))
}

fn block(t: &Table) -> Option<Advice> {
    let (ours, theirs) = blocks(t)?;
    let made = |c: &PermanentView| t.hands.blocks.iter().any(|(b, a)| *b == c.id && *a == theirs.id);
    let other = &theirs.name;
    if t.hands.blocker.is_some_and(|id| ours.iter().any(|c| c.id == id)) {
        return Some(advice("block-whom", "Block", format!("Now click {other}."), Ask::Card(theirs.id)));
    }
    if t.hands.blocker.is_some() {
        return None;
    }
    let Some(next) = ours.iter().find(|c| !made(c)) else {
        let text = format!("Press {} to confirm the block.", t.pass());
        return Some(advice("block-confirm", "Block", text, Ask::Pass));
    };
    let mine = &next.name;
    let ask = Ask::Card(next.id);
    if ours.len() > 1 {
        if t.hands.blocks.iter().any(|(_, a)| *a == theirs.id) {
            let text = format!("And another one on the same attacker: click {mine}, and then {other} again.");
            return Some(advice("two-more", "Two on one", text, ask));
        }
        let hits: i32 = ours.iter().map(|c| c.power).sum();
        let text = format!(
            "None of yours beats {other} ({size}) alone. But any number of creatures may block the same attacker, and \
             {n} of yours deal {hits} together. That kills it, and it can hardly kill them all.\n\n\
             Click {mine}, and then {other}.",
            size = size(theirs),
            n = if ours.len() == 2 { "two".to_string() } else { ours.len().to_string() },
        );
        return Some(advice("two-on-one", "Two on one", text, ask));
    }
    if survives(next, theirs) {
        return None;
    }
    let (card, _) = a_trick(t)?;
    let text = format!(
        "{other} ({theirs}) would win a fight with your {mine} ({ours}), and the Bot counts on that. It doesn't know \
         that you hold {name}.\n\nBlock with {mine}: click it, and then {other}.",
        theirs = size(theirs),
        ours = size(next),
        name = card.name,
    );
    Some(advice("bait", "Set a trap", text, ask))
}
