//! Commander, among four: the commander is cast from the command zone, dies,
//! goes back there and costs more the next time; 21 damage from it beats a
//! player whatever their life; and a creature can be sent at any of the three.

use crabomination::card::CardId;
use crabomination::game::{AttackTarget, TurnStep};
use crabomination::net::{ClientView, DecisionWire, KnownCard, PermanentView, StackItemView};

use super::coach::{self, advice, left, spell, Advice, Ask, Spell, Table};

/// As much from one commander is a loss (CR 903.10a).
const LETHAL: i32 = 21;

/// "Yargle", of "Yargle, Glutton of Urborg".
fn short(name: &str) -> &str {
    name.split(',').next().unwrap_or(name)
}

fn upper(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

/// How much more damage of my commander's beats `foe`.
fn commander_damage_left(cv: &ClientView, foe: usize) -> i32 {
    let mine = |by: &&crabomination::net::CommanderDamageEntry| by.source_seat == cv.your_seat;
    LETHAL - cv.players[foe].commander_damage_taken.iter().find(mine).map_or(0, |by| by.amount as i32)
}

fn is_commander(cv: &ClientView, id: CardId) -> bool {
    cv.players[cv.your_seat].commanders.contains(&id)
}

/// What one more attack by `c`, with nobody in the way, would leave of `foe`.
fn beats(cv: &ClientView, c: &PermanentView, foe: usize) -> bool {
    c.power >= cv.players[foe].life || (is_commander(cv, c.id) && c.power >= commander_damage_left(cv, foe))
}

/// Who could block an attack on `foe`.
fn guards<'a>(t: &Table<'a>, foe: usize) -> Vec<&'a PermanentView> {
    t.creatures(foe).filter(|c| !c.tapped).collect()
}

/// Who attacks, and whom: a player it beats, or else the one it does most to, of
/// those with nobody in the way.
fn plan<'a>(t: &Table<'a>) -> Vec<(&'a PermanentView, usize)> {
    plan_without(t, None)
}

/// The same if the creature `gone` were.
fn plan_without<'a>(t: &Table<'a>, gone: Option<CardId>) -> Vec<(&'a PermanentView, usize)> {
    let cv = t.cv;
    let mut ready: Vec<_> =
        t.creatures(t.me()).filter(|c| !c.tapped && !c.attacking && !c.summoning_sick && c.power > 0).collect();
    ready.sort_by_key(|c| std::cmp::Reverse(c.power));
    let mut beaten = Vec::new();
    let mut plan = Vec::new();
    for c in ready {
        let open = t.foes().filter(|foe| {
            !beaten.contains(foe) && guards(t, *foe).iter().all(|guard| Some(guard.id) == gone)
        });
        let worth = |foe: &usize| {
            let near = if is_commander(cv, c.id) { -commander_damage_left(cv, *foe) } else { -cv.players[*foe].life };
            // The bigger one for the player with more life left.
            if beats(cv, c, *foe) { (true, cv.players[*foe].life) } else { (false, near) }
        };
        let Some(foe) = open.max_by_key(worth) else { continue };
        if beats(cv, c, foe) {
            beaten.push(foe);
        }
        plan.push((c, foe));
    }
    plan
}

/// How many players an attack beats.
fn beaten(t: &Table, plan: &[(&PermanentView, usize)]) -> usize {
    plan.iter().filter(|(c, foe)| beats(t.cv, c, *foe)).count()
}

/// The only creature that keeps one of ours from beating somebody, besides those we
/// beat as it is.
fn in_the_way<'a>(t: &Table<'a>) -> Option<(&'a PermanentView, usize)> {
    let now = beaten(t, &plan(t));
    t.foes().find_map(|foe| {
        let guards = guards(t, foe);
        let one = guards.first().filter(|_| guards.len() == 1)?;
        (beaten(t, &plan_without(t, Some(one.id))) > now).then_some((*one, foe))
    })
}

pub(super) fn advise(t: &Table) -> Option<Advice> {
    let (cv, me) = (t.cv, t.me());
    let my_turn = cv.active_player == me;
    let pass = t.pass();
    if let Some(asked) = &cv.pending_decision {
        if asked.acting_player != me {
            return Some(waiting(t));
        }
        let Some(DecisionWire::CommanderRedirect { .. }) = asked.decision else { return None };
        let text = "Your commander died, and would go to your graveyard like any other creature. You may put it back in \
                    the command zone instead, to cast it again.\n\nThat is nearly always right: answer Yes.";
        return Some(advice("back", "It isn't gone", text, Ask::Answer));
    }
    if let Some(card) = t.hands.aiming.and_then(|id| t.in_hand(id)) {
        return Some(match in_the_way(t).filter(|_| spell(&card.name) == Some(Spell::Kill)) {
            Some((guard, _)) => coach::aim_at(&card.name, &guard.name, guard.id),
            None => coach::keep_it(card),
        });
    }
    if cv.priority != me {
        return Some(waiting(t));
    }
    if let Some(item) = cv.stack.last() {
        return Some(on_the_stack(t, item));
    }
    let main = matches!(cv.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain);
    match cv.step {
        _ if my_turn && main && !t.hands.passing => Some(main_phase(t)),
        TurnStep::DeclareAttackers if my_turn && !t.hands.passing => Some(attack(t)),
        TurnStep::DeclareBlockers if my_turn => {
            let text = format!("Press {pass} to deal the damage.");
            Some(advice("damage", "Damage", text, Ask::Pass))
        }
        TurnStep::DeclareAttackers | TurnStep::DeclareBlockers if !my_turn => Some(attacked(t)),
        _ if my_turn && t.hands.passing => Some(waiting(t)),
        _ => Some(coach::nothing_to_do(t)),
    }
}

fn waiting(t: &Table) -> Advice {
    if t.cv.active_player == t.me() {
        return advice("others-answer", "One moment", "Each of the others may answer.", Ask::Wait);
    }
    let whose = upper(&t.the(t.cv.active_player));
    let n = t.foes().count();
    let text = if n > 1 && t.new_to("others-turns") {
        format!("Everyone takes a turn before it is yours again. With {n} others, that is {n} turns to see coming.")
    } else {
        "See what it plays.".to_string()
    };
    advice("others-turns", format!("{whose}'s turn"), text, Ask::Wait)
}

fn on_the_stack(t: &Table, item: &StackItemView) -> Advice {
    let pass = t.pass();
    let StackItemView::Known(k) = item else { return coach::nothing_to_do(t) };
    let name = &k.name;
    if k.controller == t.me() {
        return advice("my-spells", name, format!("Press {pass} to let it happen."), Ask::Pass);
    }
    let title = format!("{} casts {name}", upper(&t.the(k.controller)));
    let text = match t.mine_under(k) {
        Some(mine) => {
            let killed = coach::damage_of(name).is_some_and(|damage| damage >= left(mine));
            let what = if killed { "Enough to kill" } else { "At" };
            format!(
                "{what} your {}. With three others at the table, somebody always has something.\n\nPress {pass}.",
                short(&mine.name)
            )
        }
        None => format!("Press {pass} to let it happen."),
    };
    advice("theirs", title, text, Ask::Pass)
}

fn main_phase(t: &Table) -> Advice {
    let (cv, me) = (t.cv, t.me());
    let you = &cv.players[me];
    let first = cv.step == TurnStep::PreCombatMain;
    let commander = you.command.iter().find_map(|h| match h {
        crabomination::net::HandCardView::Known(k) if you.commanders.contains(&k.id) => Some(k),
        _ => None,
    });
    if t.new_to("four") {
        let foes: Vec<_> = t.foes().map(|foe| format!("{} at {}", t.the(foe), cv.players[foe].life)).collect();
        let foes: Vec<_> = foes.iter().map(String::as_str).collect();
        let text = format!(
            "In Commander everyone begins at 40 life, usually four of you, each against all the others. Whoever is \
             left at the end wins.\n\nThis game has been going for a while. You are at {} life, {}.",
            you.life,
            crate::ui_kit::all_of(&foes),
        );
        return advice("four", "Four at a table", text, Ask::Next);
    }
    if let Some(card) = commander.filter(|_| t.new_to("commander")) {
        let text = format!(
            "{} is your commander. It isn't in your deck. It waits in the command zone, at the right of your part of the \
             table, and you can cast it from there as if it were in your hand.\n\nThe other 99 cards of a deck are all different, and in the \
             commander's colors.",
            card.name
        );
        return advice("commander", "Your commander", text, Ask::Next);
    }
    if let Some(land) = coach::play_a_land(t) {
        return land;
    }
    if let Some(card) = commander.filter(|card| cv.castable_command.contains(&card.id)) {
        return cast_commander(t, card);
    }
    if first
        && let Some((guard, foe)) = in_the_way(t)
        && let Some(card) = t.have(Spell::Kill)
    {
        let (name, theirs, whose) = (&card.name, &guard.name, t.the(foe));
        let text = format!(
            "{} has {} life left, and only {theirs} to stand in the way. {name} destroys any creature.\n\n\
             Click {name}, and then {theirs}.",
            upper(&whose),
            cv.players[foe].life
        );
        return advice("clear", "Clear the way", text, Ask::Card(card.id));
    }
    let plan = plan(t);
    if first && let Some((leader, foe)) = plan.first().copied() {
        return go_to_combat(t, &plan, leader, foe);
    }
    match coach::best_creature(t, |_| true) {
        Some(creature) => {
            let name = &creature.name;
            let text = if t.new_to("a-second") {
                format!(
                    "Your commander has everyone's attention. A second creature gives them something else to worry \
                     about.\n\nClick {name}."
                )
            } else {
                format!("You can pay for {name}. Click it.")
            };
            advice("a-second", "Cast a creature", text, Ask::Card(creature.id))
        }
        None => {
            let button = t.end_turn();
            let text = if t.new_to("end-pod") {
                format!("That is all for now. The others play before it is your turn again. Press {button}.")
            } else {
                format!("That is all for this turn. Press {button}.")
            };
            advice("end-pod", "End your turn", text, Ask::EndTurn)
        }
    }
}

fn cast_commander(t: &Table, card: &KnownCard) -> Advice {
    let casts = t.cv.players[t.me()].commander_casts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let (name, cost) = (short(&card.name), card.cost.cmc());
    let now = cost + 2 * casts;
    let ask = Ask::Card(card.id);
    if t.new_to("cast-commander") {
        let before = match casts {
            0 => String::new(),
            1 => format!(" That has happened once in this game, so now it costs {now}."),
            n => format!(" That has happened {n} times in this game, so now it costs {now}."),
        };
        let text = format!(
            "{name} costs {cost}, and 2 more for each time you have cast it from the command zone before.{before}\n\n\
             Click it: it lies at the right of your part of the table."
        );
        return advice("cast-commander", "Cast your commander", text, ask);
    }
    let text = format!(
        "There it is again, for 2 more than the last time: {now}. Your lands can pay for that. Click {name} in the \
         command zone."
    );
    advice("again", "Once more", text, ask)
}

fn go_to_combat(t: &Table, plan: &[(&PermanentView, usize)], leader: &PermanentView, foe: usize) -> Advice {
    let cv = t.cv;
    let pass = t.pass();
    let name = short(&leader.name);
    let whose = t.the(foe);
    let taken = LETHAL - commander_damage_left(cv, foe);
    if plan.len() > 1 && beaten(t, plan) == t.foes().count() {
        let text = format!(
            "Nobody has a creature in the way any more. Each of yours can attack a different player, and that is \
             enough for all who are left.\n\nPress {pass} to go to combat."
        );
        return advice("split", "All at once", text, Ask::Pass);
    }
    if is_commander(cv, leader.id) && beats(cv, leader, foe) && cv.players[foe].life > leader.power && t.new_to("21") {
        let text = format!(
            "{} has {} life left. But 21 damage from the same commander beats a player whatever their life, and \
             {name} has dealt them {taken}. {} more, and they are out.\n\nPress {pass} to go to combat.",
            upper(&whose),
            cv.players[foe].life,
            LETHAL - taken,
        );
        return advice("21", "Commander damage", text, Ask::Pass);
    }
    let text = format!("{} has nobody to block. Press {pass} to go to combat.", upper(&whose));
    advice("to-combat-pod", "Attack", text, Ask::Pass)
}

/// Picking who attacks whom, and sending them.
fn attack(t: &Table) -> Advice {
    let cv = t.cv;
    let pass = t.pass();
    if t.creatures(t.me()).any(|c| c.attacking) {
        let text = format!("Your attack is on its way. Press {pass}.");
        return advice("attack-sent", "Attack", text, Ask::Pass);
    }
    let mut send = plan(t);
    send.retain(|(c, _)| cv.legal_attackers.contains(&c.id));
    let picked = &t.hands.attackers;
    let key = &t.keys.attack;
    if send.is_empty() && picked.is_empty() {
        let why = if t.creatures(t.me()).any(|c| !c.summoning_sick) {
            "Whoever you attacked could block and win"
        } else {
            "You have nobody to attack with yet"
        };
        let text = format!("{why}. Press {pass}.");
        return advice("no-attack", "Stay home", text, Ask::Pass);
    }
    // One that has no business in it.
    if let Some((id, _)) = picked.iter().find(|(id, _)| !send.iter().any(|(c, _)| c.id == *id)) {
        let name = t.creatures(t.me()).find(|c| c.id == *id).map_or("it", |c| short(&c.name));
        let text = format!("{name} is better off at home this time. Click it once more to keep it there.");
        return advice("not-that-one", "Choose who attacks", text, Ask::Card(*id));
    }
    for (c, foe) in &send {
        let name = short(&c.name);
        let whom = t.the(*foe);
        match picked.iter().find(|(id, _)| *id == c.id) {
            None => {
                let text = if t.new_to("pick-pod") {
                    format!("Click {name}. An arrow shows whom it would attack.")
                } else {
                    format!("Click {name}, for {whom}.")
                };
                return advice("pick-pod", "Choose who attacks", text, Ask::Card(c.id));
            }
            Some((_, at)) if *at == Some(*foe) => {}
            Some((_, at)) if t.hands.sending == Some(c.id) => {
                let now = at.map_or("someone else".into(), |seat| t.the(seat));
                let text = if t.new_to("send") {
                    format!(
                        "{name} would attack {now}. To send it somewhere else, click that player: {whom}, on the \
                         right."
                    )
                } else {
                    format!("Now click {whom}.")
                };
                return advice("send", "Choose whom", text, Ask::Player(*foe));
            }
            Some(_) => {
                let text = format!("{name} is to go for {whom}. Click {name} to start over with it.");
                return advice("resend", "Choose whom", text, Ask::Card(c.id));
            }
        }
    }
    let text = if t.new_to("attack-pod") {
        format!(
            "Attacking taps a creature, and three others play before it can block again. You can afford that here.\n\n\
             Press Confirm Attack ({key})."
        )
    } else {
        format!("Press Confirm Attack ({key}).")
    };
    advice("attack-pod", "Send them", text, Ask::Attack)
}

/// One of the others attacks, maybe not you.
fn attacked(t: &Table) -> Advice {
    let cv = t.cv;
    let pass = t.pass();
    let attackers = cv.battlefield.iter().filter(|c| c.attacking);
    let at_me = attackers.filter(|c| c.attack_target == Some(AttackTarget::Player(t.me())));
    let hits: i32 = at_me.map(|c| c.power).sum();
    let whose = upper(&t.the(cv.active_player));
    if hits == 0 {
        let text = format!("It goes for somebody else. Press {pass}.");
        return advice("not-you", format!("{whose} attacks"), text, Ask::Pass);
    }
    if cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(t.me()) && !t.hands.blocks_in {
        return coach::block(t);
    }
    let text = format!("At you, for {hits} damage. Press {pass} to go on.");
    advice("at-you", format!("{whose} attacks"), text, Ask::Pass)
}
