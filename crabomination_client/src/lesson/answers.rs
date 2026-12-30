//! Answers: what an instant is for. The mana stays up for the Bot's turn, a
//! creature spell is countered, a creature is saved from a spell, and a card is
//! drawn with what is left over.

use crabomination::card::Keyword;
use crabomination::game::TurnStep;
use crabomination::net::{DecisionWire, KnownCard};

use super::coach::{self, advice, spell, Advice, Ask, Spell, Table};

/// The instants of this lesson.
const ANSWERS: [Spell; 3] = [Spell::Counter, Spell::Save, Spell::Draw];

pub(super) fn advise(t: &Table) -> Option<Advice> {
    let (cv, me) = (t.cv, t.me());
    let my_turn = cv.active_player == me;
    if let Some(asked) = &cv.pending_decision {
        let looking = matches!(asked.decision, Some(DecisionWire::Scry { .. }));
        return (asked.acting_player == me && looking).then(|| {
            let text = "Opt shows you the top card of your library before you draw. Keep it on top if you want it, or put \
                        it at the bottom for the one below.";
            advice("scry", "A look ahead", text, Ask::Answer)
        });
    }
    if let Some(card) = t.hands.aiming.and_then(|id| t.in_hand(id)) {
        return Some(aim(t, card));
    }
    if cv.priority != me {
        return None;
    }
    let pass = t.pass();
    if let Some(theirs) = t.their_spell() {
        return answer(t, theirs.name.as_str());
    }
    if let (Some(crabomination::net::StackItemView::Known(mine)), true) = (cv.stack.last(), cv.stack.len() > 1) {
        let name = &mine.name;
        let text = if t.new_to("last-first") {
            format!(
                "What was cast last happens first. So {name} comes before the spell it answers.\n\n\
                 Press {pass}."
            )
        } else {
            format!("{name} happens first. Press {pass}.")
        };
        return Some(advice("last-first", "Last in, first out", text, Ask::Pass));
    }
    if !cv.stack.is_empty() {
        return None;
    }
    if !my_turn && cv.step == TurnStep::End {
        let card = t.have(Spell::Draw)?;
        let name = &card.name;
        let text = if t.new_to("last-moment") {
            format!(
                "The Bot is done, and you have mana left that would go to waste: your lands turn upright again on your \
                 own turn, which comes next.\n\nSo this is the moment for {name}, which draws you a card. Click it."
            )
        } else {
            format!("Nothing left to answer, so spend what is left over: click {name}.")
        };
        return Some(advice("last-moment", "The last moment", text, Ask::Card(card.id)));
    }
    let main = matches!(cv.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain);
    if !my_turn || !main || t.hands.passing {
        return None;
    }
    if t.new_to("answers") {
        let text = format!(
            "So far everything happened on your own turn. Instants don't wait for that: you can cast one on the Bot's \
             turn, or in answer to a spell it has just cast.\n\nThis game is under way. The Bot has {} life left, and \
             your {} flies over anything it has.",
            t.bots_life(),
            t.creatures(me).next().map_or("creature", |c| c.name.as_str()),
        );
        return Some(advice("answers", "Answers", text, Ask::Next));
    }
    // A land and the attack come first, as ever.
    if t.playable().any(|c| c.card_types.contains(&crabomination::card::CardType::Land))
        || (cv.step == TurnStep::PreCombatMain && !t.attackers().is_empty())
    {
        return None;
    }
    Some(spend(t))
}

/// What this mana is for: a creature, as long as the cheapest answer in hand can
/// still be paid for after it.
fn spend(t: &Table) -> Advice {
    let mana = t.mana();
    // Also those that have nothing to answer yet.
    let answers = t.hand().filter(|c| spell(&c.name).is_some_and(|s| ANSWERS.contains(&s)) && c.cost.cmc() as usize <= mana);
    let answers: Vec<&KnownCard> = answers.collect();
    let keep = answers.iter().filter(|c| spell(&c.name) != Some(Spell::Draw)).map(|c| c.cost.cmc() as usize).min();
    let fits = |c: &KnownCard| c.cost.cmc() as usize + keep.unwrap_or(0) <= mana;
    if let Some(creature) = coach::best_creature(t, fits) {
        let Some(keep) = keep else { return coach::cast(t, creature) };
        let name = &creature.name;
        let left = mana - creature.cost.cmc() as usize;
        let held = answers.iter().find(|c| c.cost.cmc() as usize == keep).map_or("", |c| c.name.as_str());
        let text = if t.new_to("both") {
            format!(
                "You can pay for {name} and still have {left} mana for {held} on the Bot's turn.\n\nClick {name}."
            )
        } else {
            format!("{name} still leaves you the mana for {held}. Click {name}.")
        };
        return advice("both", "Both at once", text, Ask::Card(creature.id));
    }
    if answers.is_empty() {
        return coach::end_turn(t);
    }
    let names: Vec<_> = answers.iter().map(|c| c.name.as_str()).collect();
    let (names, button) = (crate::ui_kit::all_of(&names), t.end_turn());
    let text = if t.new_to("hold") {
        format!(
            "{names}: these are instants, and there is nothing to use them on yet. They need your lands on the Bot's \
             turn, so leave those upright.\n\nPress {button}. The game stops when the Bot casts something."
        )
    } else {
        format!("Keep your lands upright for {names}. Press {button}.")
    };
    advice("hold", "Wait for it", text, Ask::EndTurn)
}

/// The Bot has cast `theirs`, and it hasn't happened yet.
fn answer(t: &Table, theirs: &str) -> Option<Advice> {
    let spell = t.their_spell()?;
    let title = format!("The Bot casts {theirs}");
    let pass = t.pass();
    if let Some(mine) = t.mine_under(spell) {
        let ours = &mine.name;
        if mine.keywords.contains(&Keyword::Hexproof) {
            let text = format!(
                "The Bot can't aim at your {ours} any more, so {theirs} has nothing left to do. Press {pass} and see \
                 it go."
            );
            return Some(advice("in-vain", "Too late", text, Ask::Pass));
        }
        let card = t.have(Spell::Save)?;
        let name = &card.name;
        let text = if t.new_to("save") {
            format!(
                "{theirs} would kill your {ours}. But it hasn't happened yet, and you have an answer: {name} makes \
                 {ours} harder to kill, and for this turn the Bot can't aim at it at all.\n\nClick {name}, and then \
                 your {ours}."
            )
        } else {
            format!("{name} saves your {ours}. Click {name}.")
        };
        return Some(advice("save", title, text, Ask::Card(card.id)));
    }
    let card = t.have(Spell::Counter).filter(|_| is_a_creature(theirs))?;
    let name = &card.name;
    let text = if t.new_to("counter") {
        format!(
            "{theirs} waits on the stack, and until you pass it hasn't happened. {name} counters a creature spell: it \
             never gets to the table.\n\nClick {name}, and then {theirs}."
        )
    } else {
        format!("Another one for {name}. Click it, and then {theirs}.")
    };
    Some(advice("counter", title, text, Ask::Card(card.id)))
}

fn is_a_creature(name: &str) -> bool {
    crabomination::catalog::lookup_by_name(name).is_some_and(|def| def.is_creature())
}

fn aim(t: &Table, card: &KnownCard) -> Advice {
    let theirs = t.their_spell();
    let at = match spell(&card.name) {
        Some(Spell::Counter) => theirs.filter(|k| is_a_creature(&k.name)).map(|k| (k.name.as_str(), k.source)),
        Some(Spell::Save) => theirs.and_then(|k| t.mine_under(k)).map(|c| (c.name.as_str(), c.id)),
        _ => None,
    };
    match at {
        Some((name, id)) => coach::aim_at(&card.name, name, id),
        None => coach::keep_it(card),
    }
}
