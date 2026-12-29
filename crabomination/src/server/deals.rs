//! Deals between two players of a game with others ([`Deal`]): "don't attack me
//! until my next turn, and I won't attack you on it".
//!
//! Nothing in the rules holds a player to one, and neither does the server. It
//! passes the offer on, tells the table what was agreed, and says so when
//! someone breaks it. A bot answers at once ([`bot_agrees`]) and keeps its word
//! ([`Deals::keep`]).
//!
//! A deal lasts until the next turn of whoever offered it: what they asked for
//! until it begins, what they promised until it is over, so that each of the two
//! has one turn on which it counts. They are kept beside the game and not in it:
//! a take-back leaves them as they are, except that what it undid broke nothing.

use std::time::{Duration, Instant};

use crate::card::CardId;
use crate::game::types::{Attack, AttackTarget, StackItem};
use crate::game::{GameAction, GameState, Target};
use crate::net::{Deal, DealStands, DealView, Promise};

/// How long an offer stands without an answer.
const OFFER_FOR: Duration = Duration::from_secs(60);

struct Entry {
    view: DealView,
    offered: Instant,
    /// The turn it was agreed on, or offered.
    turn: u32,
    /// The turn of `by` it is over with, once that has begun.
    last: Option<u32>,
    /// Creatures that were attacking when it was agreed, and how much was on the
    /// stack: what was done before it breaks nothing.
    attacking: Vec<CardId>,
    stack: usize,
    /// Whether [`Promise::Attack`] has been kept, for what was asked and what was
    /// given.
    attacked: [bool; 2],
    /// The undo point it was broken after.
    broken_at: u64,
}

/// The deals of one match.
#[derive(Default)]
pub(super) struct Deals {
    list: Vec<Entry>,
    last_id: u64,
    /// Something the table has yet to see.
    news: bool,
}

/// `text` for the log, about these two.
pub(super) type News = Vec<String>;

/// Whether more than two sides are left, so that there is someone else to
/// make a deal about.
fn others_left(state: &GameState) -> bool {
    let alive = (0..state.players.len()).filter(|&s| state.players[s].is_alive());
    let mut sides: Vec<usize> = alive.map(|s| state.team_of(s).0).collect();
    sides.sort_unstable();
    sides.dedup();
    sides.len() > 2
}

/// Everything `controller`'s stack item aims at.
fn aims(item: &StackItem) -> (usize, impl Iterator<Item = &Target>) {
    let (who, first, more) = match item {
        StackItem::Spell { caster, target, additional_targets, .. } => (*caster, target, additional_targets),
        StackItem::Trigger { controller, target, additional_targets, .. } => (*controller, target, additional_targets),
    };
    (who, first.iter().chain(more))
}

/// The power `seat` has to attack with.
fn power(state: &GameState, seat: usize) -> i64 {
    let power = |id| state.computed_permanent(id).map_or(0, |c| i64::from(c.power.max(0)));
    let creatures = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_creature());
    creatures.map(|c| power(c.id)).sum::<i64>()
}

/// The attack declaration in `action`.
fn attacks_mut(action: &mut GameAction) -> Option<&mut Vec<Attack>> {
    match action {
        GameAction::DeclareAttackers(attacks)
        | GameAction::DeclareAttackersBanded { attacks, .. }
        | GameAction::DeclareAttackersExerting { attacks, .. } => Some(attacks),
        _ => None,
    }
}

impl Entry {
    /// What `seat` has promised to whom, while that lasts.
    fn promise(&self, seat: usize) -> Option<(Promise, usize)> {
        let DealView { by, to, deal, stands, .. } = self.view;
        match stands {
            DealStands::Agreed if seat == to && self.last.is_none() => Some((deal.ask, by)),
            DealStands::Agreed if seat == by => Some((deal.give, to)),
            _ => None,
        }
    }
}

impl Deals {
    /// `by` offers `to` a deal. An error is for `by` alone.
    pub fn offer(&mut self, state: &GameState, by: usize, to: usize, deal: Deal) -> Result<u64, &'static str> {
        let alive = |seat: usize| state.players.get(seat).is_some_and(|p| p.is_alive());
        if !others_left(state) {
            return Err("deals are for games with more than two sides left");
        }
        if !alive(by) || !alive(to) || state.same_team(by, to) {
            return Err("you can only make a deal with an opponent who is still in the game");
        }
        let about = |promise: Promise, from: usize| match promise {
            Promise::Attack(seat) => alive(seat) && seat != by && seat != to && !state.same_team(seat, from),
            _ => true,
        };
        if deal.ask == Promise::Nothing || !about(deal.ask, to) || !about(deal.give, by) {
            return Err("that deal makes no sense here");
        }
        let between = |e: &Entry| [e.view.by, e.view.to].contains(&by) && [e.view.by, e.view.to].contains(&to);
        if self.list.iter().any(|e| e.view.stands == DealStands::Agreed && between(e)) {
            return Err("you two have a deal already");
        }
        self.list.retain(|e| !(e.view.by == by && e.view.stands == DealStands::Offered));
        self.last_id += 1;
        self.news = true;
        self.list.push(Entry {
            view: DealView { id: self.last_id, by, to, deal, stands: DealStands::Offered },
            offered: Instant::now(),
            turn: state.turn_number,
            last: None,
            attacking: Vec::new(),
            stack: 0,
            attacked: [false; 2],
            broken_at: 0,
        });
        Ok(self.last_id)
    }

    /// `seat` answers the offer `id`; what the table hears of it.
    pub fn answer(&mut self, state: &GameState, seat: usize, id: u64, accept: bool) -> Option<String> {
        let at = self.list.iter().position(|e| e.view.id == id && e.view.stands == DealStands::Offered)?;
        let DealView { by, to, deal, .. } = self.list[at].view;
        let name = |seat: usize| crate::net::without_deck(&state.players[seat].name).to_string();
        if seat == to && accept {
            let entry = &mut self.list[at];
            entry.view.stands = DealStands::Agreed;
            entry.turn = state.turn_number;
            entry.attacking = state.attacking().iter().map(|a| a.attacker).collect();
            entry.stack = state.stack.len();
            self.news = true;
            return Some(format!("{} and {} have a deal: {}", name(by), name(to), deal.words(by, to, None, name)));
        }
        if !accept && [by, to].contains(&seat) {
            self.list.remove(at);
            self.news = true;
            return (seat == to).then(|| format!("{} turned down {}'s deal", name(to), name(by)));
        }
        None
    }

    /// See what the game has come to, after everything that is done in it:
    /// promises broken, and deals that are over. `point` is the latest undo
    /// point.
    pub fn look(&mut self, state: &GameState, point: u64) -> News {
        let mut news = News::new();
        if self.list.is_empty() {
            return news;
        }
        let name = |seat: usize| crate::net::without_deck(&state.players[seat].name).to_string();
        let before = self.list.len();
        self.list.retain_mut(|e| {
            let DealView { by, to, deal, stands, .. } = e.view;
            if !state.players[by].is_alive() || !state.players[to].is_alive() || state.is_game_over() {
                return false;
            }
            if state.turn_number > e.turn && e.last.is_none() && state.on_active_team(by) {
                e.last = Some(state.turn_number);
            }
            let asked_for = e.last.is_none();
            if stands == DealStands::Agreed {
                if e.turn != state.turn_number {
                    e.attacking.clear();
                }
                e.stack = e.stack.min(state.stack.len());
                let bound = [(to, by, deal.ask, asked_for), (by, to, deal.give, true)];
                for (i, (who, whom, promise, holds)) in bound.into_iter().enumerate() {
                    if !holds {
                        continue;
                    }
                    let mut attacks = state
                        .attacking()
                        .iter()
                        .filter(|a| !e.attacking.contains(&a.attacker))
                        .filter(|a| state.battlefield_find(a.attacker).is_some_and(|c| c.controller == who))
                        .filter_map(|a| state.defender_for(a.target));
                    let broken = match promise {
                        Promise::Nothing => false,
                        Promise::Attack(at) => {
                            e.attacked[i] |= attacks.any(|seat| seat == at);
                            false
                        }
                        Promise::NoAttack => attacks.any(|seat| seat == whom),
                        Promise::LeaveAlone => {
                            attacks.any(|seat| seat == whom)
                                || state.stack[e.stack..].iter().any(|item| {
                                    let (by, mut at) = aims(item);
                                    by == who
                                        && at.any(|t| match t {
                                            Target::Player(seat) => *seat == whom,
                                            Target::Permanent(id) => {
                                                state.battlefield_find(*id).is_some_and(|c| c.controller == whom)
                                            }
                                        })
                                })
                        }
                    };
                    if broken {
                        e.view.stands = DealStands::Broken { by: who };
                        e.broken_at = point;
                        self.news = true;
                        news.push(format!("{} broke the deal with {}", name(who), name(whom)));
                        break;
                    }
                }
            }
            let over = match e.last {
                None => false,
                Some(_) if stands == DealStands::Offered || deal.give == Promise::Nothing => true,
                Some(turn) => state.turn_number > turn,
            };
            // Someone who was to attack and didn't: told once their time is up.
            if e.view.stands == DealStands::Agreed {
                for (i, who, whom, promise, up) in [(0, to, by, deal.ask, !asked_for), (1, by, to, deal.give, over)] {
                    if let Promise::Attack(at) = promise
                        && up
                        && !std::mem::replace(&mut e.attacked[i], true)
                    {
                        news.push(format!("{} didn't attack {}, as they had promised {}", name(who), name(at), name(whom)));
                    }
                }
            }
            !over
        });
        self.news |= self.list.len() != before;
        news
    }

    /// Offers nobody has answered in time go.
    pub fn time_up(&mut self, now: Instant) {
        let before = self.list.len();
        self.list.retain(|e| e.view.stands != DealStands::Offered || now < e.offered + OFFER_FOR);
        self.news |= self.list.len() != before;
    }

    /// When there is next an offer to let go.
    pub fn wake_at(&self) -> Option<Instant> {
        self.list.iter().filter(|e| e.view.stands == DealStands::Offered).map(|e| e.offered + OFFER_FOR).min()
    }

    /// The game went back to undo point `to`: a deal broken after it isn't.
    pub fn rewound(&mut self, state: &GameState, to: u64) {
        for e in &mut self.list {
            if matches!(e.view.stands, DealStands::Broken { .. }) && e.broken_at >= to {
                e.view.stands = DealStands::Agreed;
                self.news = true;
            }
            if e.last.is_some_and(|turn| state.turn_number < turn) {
                e.last = None;
            }
            e.turn = e.turn.min(state.turn_number);
            e.stack = state.stack.len();
        }
    }

    /// The deals as the table should see them, if that is news.
    pub fn news(&mut self) -> Option<Vec<DealView>> {
        std::mem::take(&mut self.news).then(|| self.views())
    }

    pub fn views(&self) -> Vec<DealView> {
        self.list.iter().map(|e| e.view).collect()
    }

    /// The offer that waits for `seat`'s answer.
    pub fn offered_to(&self, seat: usize) -> Option<DealView> {
        self.list.iter().map(|e| e.view).find(|v| v.to == seat && v.stands == DealStands::Offered)
    }

    /// `action`, which a bot in `seat` would do, as someone who keeps their word
    /// does it: no attack on whom they have promised none, and one on whom they
    /// have promised to attack.
    pub fn keep(&self, state: &GameState, seat: usize, action: GameAction) -> GameAction {
        let mut kept = action.clone();
        let Some(attacks) = attacks_mut(&mut kept) else { return action };
        for e in &self.list {
            match e.promise(seat) {
                Some((Promise::NoAttack | Promise::LeaveAlone, whom)) => {
                    attacks.retain(|a| state.defender_for(a.target) != Some(whom));
                }
                Some((Promise::Attack(at), _)) if !attacks.iter().any(|a| state.defender_for(a.target) == Some(at)) => {
                    let power = |a: &Attack| state.computed_permanent(a.attacker).map_or(0, |c| c.power);
                    if let Some(best) = attacks.iter_mut().max_by_key(|a| power(a)) {
                        best.target = AttackTarget::Player(at);
                    }
                }
                _ => {}
            }
        }
        if kept == action {
            return action;
        }
        // An attack it has to make (goad) comes before its word.
        if state.would_accept(kept.clone()) { kept } else { action }
    }
}

/// Whether the bot in `seat` takes the offer. It gives up an attack for one it
/// is spared, or if there wasn't much in it; not one that would win it the game,
/// nor on whoever is far ahead of the rest.
pub(super) fn bot_agrees(state: &GameState, offer: &DealView) -> bool {
    let (me, them) = (offer.to, offer.by);
    let (mine, theirs) = (power(state, me), power(state, them));
    let life = |seat: usize| i64::from(state.effective_life(seat));
    match offer.deal.ask {
        Promise::NoAttack => {
            if mine >= life(them) {
                return false;
            }
            let ahead = |seat: usize| power(state, seat) * 2 + life(seat);
            let opponents = (0..state.players.len())
                .filter(|&s| s != them && state.players[s].is_alive() && !state.same_team(s, me));
            let next = opponents.map(ahead).max().unwrap_or(0);
            let leads = ahead(them) * 2 > next * 3;
            match offer.deal.give {
                Promise::NoAttack | Promise::LeaveAlone => !leads || theirs * 2 >= life(me),
                Promise::Attack(at) => at != me && !leads,
                Promise::Nothing => !leads && mine * 4 < life(them),
            }
        }
        // It plays its own cards as it sees fit, and picks its own fights.
        Promise::LeaveAlone | Promise::Attack(_) | Promise::Nothing => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::{TurnStep, multi_player_game};

    const TRUCE: Deal = Deal { ask: Promise::NoAttack, give: Promise::NoAttack };

    /// A game for four with a bear each that can attack.
    fn table() -> (GameState, Vec<CardId>) {
        let mut state = multi_player_game(4);
        crate::game::stock_libraries(&mut state, 20);
        let bears: Vec<CardId> = (0..4).map(|seat| state.add_card_to_battlefield(seat, catalog::grizzly_bears())).collect();
        for bear in &bears {
            state.clear_sickness(*bear);
        }
        (state, bears)
    }

    /// `seat`'s turn number `turn`, with its bear attacking `at`.
    fn attack(state: &mut GameState, bears: &[CardId], turn: u32, seat: usize, at: usize) {
        turn_of(state, turn, seat);
        state.step = TurnStep::DeclareAttackers;
        let attack = Attack { attacker: bears[seat], target: AttackTarget::Player(at) };
        state.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
    }

    fn turn_of(state: &mut GameState, turn: u32, seat: usize) {
        state.set_attacking(Vec::new());
        state.turn_number = turn;
        state.active_player_idx = seat;
        state.priority.player_with_priority = seat;
        for c in state.battlefield.iter_mut() {
            c.tapped = false;
        }
        state.step = TurnStep::Upkeep;
    }

    fn agreed(state: &GameState, deal: Deal) -> Deals {
        let mut deals = Deals::default();
        let id = deals.offer(state, 0, 2, deal).unwrap();
        assert!(deals.answer(state, 1, id, true).is_none(), "it isn't theirs to take");
        assert_eq!(deals.offered_to(2).map(|v| v.id), Some(id));
        let text = deals.answer(state, 2, id, true).unwrap();
        assert!(text.starts_with("P0 and P2 have a deal: P2 w"), "{text}");
        assert_eq!(deals.news().unwrap()[0].stands, DealStands::Agreed);
        assert!(deals.news().is_none(), "once");
        deals
    }

    /// The log would be three lines of commanders otherwise.
    #[test]
    fn a_bot_is_heard_of_without_its_deck() {
        let (mut state, _) = table();
        state.players[2].name = "Bot 2: Kamahl, Heart of Krosa and Toggo, Goblin Weaponsmith (RG)".into();
        let mut deals = Deals::default();
        let id = deals.offer(&state, 0, 2, TRUCE).unwrap();
        let text = deals.answer(&state, 2, id, true).unwrap();
        assert!(text.starts_with("P0 and Bot 2 have a deal: Bot 2 won't attack P0"), "{text}");
    }

    #[test]
    fn a_deal_in_words() {
        let name = |seat: usize| ["Ann", "Bob", "Cid"][seat].to_string();
        let words = |ask, give| Deal { ask, give }.words(0, 1, None, name);
        assert_eq!(
            words(Promise::NoAttack, Promise::NoAttack),
            "Bob won't attack Ann until Ann's next turn, and Ann won't attack Bob until that turn is over"
        );
        assert_eq!(words(Promise::LeaveAlone, Promise::Nothing), "Bob will leave Ann alone until Ann's next turn");
        assert_eq!(
            words(Promise::Attack(2), Promise::Attack(2)),
            "Bob will attack Cid before Ann's next turn, and Ann will attack Cid on that turn"
        );
        let to_ann = TRUCE.words(0, 1, Some(0), name);
        assert_eq!(to_ann, "Bob won't attack you until your next turn, and you won't attack Bob until that turn is over");
    }

    #[test]
    fn a_truce_lasts_a_turn_for_each_of_the_two() {
        let (mut state, bears) = table();
        let mut deals = agreed(&state, TRUCE);
        attack(&mut state, &bears, 3, 2, 1);
        assert!(deals.look(&state, 0).is_empty(), "attacking someone else is fine");
        turn_of(&mut state, 5, 0);
        assert!(deals.look(&state, 0).is_empty());
        assert_eq!(deals.views().len(), 1, "their own promise is for this turn");
        turn_of(&mut state, 6, 1);
        deals.look(&state, 0);
        assert_eq!(deals.news(), Some(vec![]), "over");

        // Broken by the one who was asked, on their turn.
        let (mut state, bears) = table();
        let mut deals = agreed(&state, TRUCE);
        attack(&mut state, &bears, 3, 2, 0);
        assert_eq!(deals.look(&state, 7), ["P2 broke the deal with P0"]);
        assert!(deals.look(&state, 7).is_empty(), "said once");
        assert_eq!(deals.news().unwrap()[0].stands, DealStands::Broken { by: 2 });
        // Which leaves the other free to.
        attack(&mut state, &bears, 5, 0, 2);
        assert!(deals.look(&state, 7).is_empty());

        // Or by the one who offered it; and taken back again.
        let (mut state, bears) = table();
        let mut deals = agreed(&state, TRUCE);
        turn_of(&mut state, 5, 0);
        deals.look(&state, 3);
        let before = state.clone();
        attack(&mut state, &bears, 5, 0, 2);
        assert_eq!(deals.look(&state, 4), ["P0 broke the deal with P2"]);
        deals.rewound(&before, 4);
        assert_eq!(deals.views()[0].stands, DealStands::Agreed);
    }

    /// What was under way when they agreed doesn't count, and with nothing
    /// promised in return it is over as the turn begins.
    #[test]
    fn an_attack_from_before_the_deal_is_no_breach() {
        let (mut state, bears) = table();
        attack(&mut state, &bears, 3, 2, 0);
        let mut deals = agreed(&state, Deal { ask: Promise::LeaveAlone, give: Promise::Nothing });
        assert!(deals.look(&state, 0).is_empty());
        turn_of(&mut state, 5, 0);
        deals.look(&state, 0);
        assert!(deals.views().is_empty());
    }

    #[test]
    fn leaving_someone_alone_is_more_than_not_attacking_them() {
        let (mut state, bears) = table();
        let mut deals = agreed(&state, Deal { ask: Promise::LeaveAlone, give: Promise::NoAttack });
        let bolt = |state: &mut GameState, at: Target| {
            turn_of(state, 3, 2);
            state.step = TurnStep::PreCombatMain;
            let bolt = state.add_card_to_hand(2, catalog::lightning_bolt());
            state.players[2].mana_pool.add(crate::mana::Color::Red, 1);
            let cast = GameAction::CastSpell { card_id: bolt, target: Some(at), additional_targets: vec![], mode: None, x_value: None };
            state.perform_action(cast).unwrap();
        };
        bolt(&mut state, Target::Permanent(bears[1]));
        assert!(deals.look(&state, 0).is_empty());
        bolt(&mut state, Target::Permanent(bears[0]));
        assert_eq!(deals.look(&state, 0), ["P2 broke the deal with P0"]);
    }

    #[test]
    fn a_promised_attack_is_missed_when_it_doesnt_come() {
        let deal = Deal { ask: Promise::Attack(3), give: Promise::NoAttack };
        for (at, missed) in [(3, false), (1, true)] {
            let (mut state, bears) = table();
            let mut deals = agreed(&state, deal);
            attack(&mut state, &bears, 3, 2, at);
            assert!(deals.look(&state, 0).is_empty());
            turn_of(&mut state, 5, 0);
            let news = deals.look(&state, 0);
            assert_eq!(news.first().map(String::as_str), missed.then_some("P2 didn't attack P3, as they had promised P0"));
            assert!(deals.look(&state, 0).is_empty(), "once");
        }
    }

    #[test]
    fn who_can_make_which_deal() {
        let (mut state, _) = table();
        let mut deals = Deals::default();
        assert!(deals.offer(&state, 0, 0, TRUCE).is_err());
        assert!(deals.offer(&state, 0, 9, TRUCE).is_err());
        assert!(deals.offer(&state, 0, 2, Deal { ask: Promise::Attack(0), give: Promise::NoAttack }).is_err());
        assert!(deals.offer(&state, 0, 2, Deal { ask: Promise::Nothing, give: Promise::NoAttack }).is_err());
        let first = deals.offer(&state, 0, 2, TRUCE).unwrap();
        let second = deals.offer(&state, 0, 1, TRUCE).unwrap();
        assert_eq!(deals.views().iter().map(|v| v.id).collect::<Vec<_>>(), [second], "one offer at a time");
        assert_eq!(deals.answer(&state, 2, first, true), None);
        assert_eq!(deals.answer(&state, 0, second, false), None, "taken back without a word");
        assert!(deals.views().is_empty());
        let third = deals.offer(&state, 0, 1, TRUCE).unwrap();
        assert_eq!(deals.answer(&state, 1, third, false).as_deref(), Some("P1 turned down P0's deal"));
        let id = deals.offer(&state, 0, 1, TRUCE).unwrap();
        deals.time_up(deals.wake_at().unwrap());
        assert_eq!(deals.answer(&state, 1, id, true), None, "too late");
        // Not between two, however many began.
        state.players[2].life = 0;
        state.players[3].life = 0;
        state.check_state_based_actions();
        assert!(deals.offer(&state, 0, 1, TRUCE).is_err());
        // Nor within a team, or against the only other one.
        let (mut state, _) = table();
        state.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
        assert!(deals.offer(&state, 0, 1, TRUCE).is_err() && deals.offer(&state, 0, 2, TRUCE).is_err());
    }

    /// A bot takes a fair offer, unless it is about to win or the other one is,
    /// and then keeps to it.
    #[test]
    fn a_bot_keeps_its_word() {
        let (mut state, bears) = table();
        let offer = |deal| DealView { id: 1, by: 0, to: 2, deal, stands: DealStands::Offered };
        assert!(bot_agrees(&state, &offer(TRUCE)));
        assert!(!bot_agrees(&state, &offer(Deal { ask: Promise::LeaveAlone, ..TRUCE })));
        state.players[0].life = 2;
        assert!(!bot_agrees(&state, &offer(TRUCE)), "that is the game");
        state.players[0].life = 90;
        assert!(!bot_agrees(&state, &offer(TRUCE)), "far ahead");
        state.players[0].life = 20;

        let deals = agreed(&state, TRUCE);
        turn_of(&mut state, 3, 2);
        state.step = TurnStep::DeclareAttackers;
        let at = |seat| GameAction::DeclareAttackers(vec![Attack { attacker: bears[2], target: AttackTarget::Player(seat) }]);
        assert_eq!(deals.keep(&state, 2, at(0)), GameAction::DeclareAttackers(vec![]));
        assert_eq!(deals.keep(&state, 2, at(1)), at(1));
        assert_eq!(deals.keep(&state, 2, GameAction::PassPriority), GameAction::PassPriority);
        let deals = agreed(&state, Deal { ask: Promise::Attack(3), give: Promise::Nothing });
        assert_eq!(deals.keep(&state, 2, at(1)), at(3));
    }
}
