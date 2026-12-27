//! CR 601.2c / 603.3d — "target creature of an opponent's choice" is a target:
//! the opponent picks it as the spell or ability goes on the stack, ward and
//! "becomes the target" hear it, and it is checked again on resolution (CR
//! 608.2b). The picks are the item's last targets (`opponent_picks` of them),
//! made once the action that pushed it is over, before anyone gets priority.
//! An item resolving without them (no legal pick, a chooser nobody knows)
//! still asks as it resolves.

use super::GameState;
use super::effects::EffectContext;
use super::types::{GameEvent, PendingDecision, ResumeContext, StackItem, Target};
use crate::card::{CardId, CounterType, SelectionRequirement};
use crate::decision::{Decision, DecisionAnswer, DeciderKind};
use crate::effect::{Effect, PlayerRef};

/// One "of an opponent's choice" target.
struct Pick<'a> {
    filter: &'a SelectionRequirement,
    chooser: Option<&'a PlayerRef>,
    /// The chooser's own permanents only.
    theirs: bool,
    /// Players too ("any target").
    any_target: bool,
    /// What it brings is good for the permanent (Erithizon's counter).
    gift: bool,
}

/// The `n`th such target of `effect`, in resolution order.
fn nth_pick(effect: &Effect, n: usize) -> Option<Pick<'_>> {
    fn walk<'a>(effect: &'a Effect, left: &mut usize) -> Option<Pick<'a>> {
        let pick = match effect {
            Effect::Seq(steps) => return steps.iter().find_map(|e| walk(e, left)),
            Effect::FlipCoin { on_heads, on_tails, .. } => return walk(on_heads, left).or_else(|| walk(on_tails, left)),
            Effect::OpponentChoosesPermanentThen { filter, body, chooser, theirs, untargeted: false } => Pick {
                filter,
                chooser: chooser.as_ref(),
                theirs: *theirs,
                any_target: false,
                gift: matches!(**body, Effect::AddCounter { kind: CounterType::PlusOnePlusOne, .. }),
            },
            Effect::OpponentChoosesTargetForDamage { .. } => {
                Pick { filter: &SelectionRequirement::Any, chooser: None, theirs: false, any_target: true, gift: false }
            }
            _ => return None,
        };
        if *left == 0 {
            return Some(pick);
        }
        *left -= 1;
        None
    }
    walk(effect, &mut { n })
}

/// The effect and the picks already made of a stack item.
fn parts(item: &StackItem) -> (&Effect, u8) {
    match item {
        StackItem::Spell { card, .. } => (&card.definition.effect, card.cast_opponent_picks),
        StackItem::Trigger { effect, opponent_picks, .. } => (effect, *opponent_picks),
    }
}

impl GameState {
    pub(super) fn hold_opponent_picks_on_push(&mut self, item: &StackItem) {
        let (effect, made) = parts(item);
        if !self.scratch.opponent_picks_held && nth_pick(effect, made.into()).is_some() {
            self.scratch.opponent_picks_held = true;
        }
    }

    /// What `me`'s `pick` from `source` may name: legal for `me` to target.
    fn opponent_pick_candidates(&self, pick: &Pick, me: usize, chooser: Option<usize>, source: CardId) -> Vec<Target> {
        let mut legal = self.legal_targets_for_filter(pick.filter, pick.any_target, me, Some(source));
        if pick.theirs {
            let whose = |c: usize| chooser.map_or_else(|| !self.same_team(me, c), |q| q == c);
            legal.retain(|t| matches!(t, Target::Permanent(id) if self.battlefield_find(*id).is_some_and(|c| whose(c.controller))));
        }
        legal
    }

    /// CR 601.2c — nothing an opponent could pick, so `effect` can't be cast or activated.
    pub(super) fn opponent_pick_impossible(&self, effect: &Effect, me: usize, source: CardId) -> bool {
        (0..).map_while(|n| nth_pick(effect, n)).any(|p| {
            p.chooser.is_none() && self.opponent_pick_candidates(&p, me, None, source).is_empty()
        })
    }

    /// Make every pick owed on the stack, lowest item first; a prompting seat
    /// is asked, and the rest waits for its answer.
    pub(super) fn choose_held_opponent_picks(&mut self) {
        while self.scratch.opponent_picks_held
            && self.pending_decision.is_none()
            && self.suspend_signal.is_none()
            && !self.triggers_held()
            && self.resolution_depth == 0
            && !self.is_game_over()
        {
            let owed = (0..self.stack.len()).find(|&i| {
                let (effect, made) = parts(&self.stack[i]);
                nth_pick(effect, made.into()).is_some() && self.next_opponent_pick(i, None)
            });
            if owed.is_none() {
                self.scratch.opponent_picks_held = false;
            }
        }
    }

    /// Ask for (or make) the next pick of the item at `index`, `chooser` being
    /// the opponent its controller named. False when there is none to make.
    fn next_opponent_pick(&mut self, index: usize, chooser: Option<usize>) -> bool {
        let item = self.stack[index].clone();
        let (effect, made) = parts(&item);
        let Some(pick) = nth_pick(effect, made.into()) else { return false };
        if let StackItem::Trigger { trigger_source, .. } = &item {
            self.stamp_trigger_subject(Some(pick.filter), *trigger_source);
        }
        let (me, source, ctx, player) = match &item {
            StackItem::Spell { card, caster, target, .. } => {
                (*caster, card.id, EffectContext::for_ability(card.id, *caster, target.clone()), None)
            }
            StackItem::Trigger { source, controller, target, trigger_source, trigger_player, .. } => {
                let mut ctx = EffectContext::for_trigger(*source, *controller, target.clone(), 0);
                ctx.trigger_source = trigger_source.or(ctx.trigger_source);
                (*controller, *source, ctx, *trigger_player)
            }
        };
        let asked = |g: &Self, seat: usize| g.seat_prompts(seat) || !matches!(g.decider.kind(), DeciderKind::Auto);
        let chooser = match (chooser, pick.chooser) {
            (Some(q), _) => q,
            (None, Some(who)) => {
                let before = std::mem::replace(&mut self.trigger_event_player_scratch, player);
                let who = self.resolve_player(who, &ctx);
                self.trigger_event_player_scratch = before;
                match who {
                    Some(q) => q,
                    None => return false,
                }
            }
            (None, None) => {
                // The controller names the opponent, among those with a legal pick.
                let hostile = self.default_hostile_opponent(me);
                let mut opps: Vec<usize> = hostile.into_iter().collect();
                opps.extend(self.opponents_of(me).into_iter().filter(|&q| self.players[q].is_alive() && Some(q) != hostile));
                opps.retain(|&q| !self.opponent_pick_candidates(&pick, me, Some(q), source).is_empty());
                match opps[..] {
                    [] => return false,
                    [q] => q,
                    [q, ..] if !asked(self, me) => q,
                    _ => {
                        let legal = opps.into_iter().map(Target::Player).collect();
                        return self.ask_opponent_pick(me, index, None, source, "Choose an opponent to choose", legal);
                    }
                }
            }
        };
        let mut legal = self.opponent_pick_candidates(&pick, me, Some(chooser), source);
        if legal.is_empty() {
            return false;
        }
        // The chooser's own first choice leads: someone else's priciest, else
        // its own cheapest; a gift goes to its own priciest. A player before a permanent.
        legal.sort_by_cached_key(|t| {
            std::cmp::Reverse(match t {
                Target::Player(p) => (if *p == me { 2 } else { i64::from(*p != chooser) - 1 }, 0, 0),
                // A card of yours in a graveyard: the least of them (Mausoleum Turnkey).
                Target::Permanent(id) if self.battlefield_find(*id).is_none() => {
                    let mv = self.find_card_anywhere(*id).map_or(0, |c| i64::from(c.definition.cost.cmc()));
                    (0, -mv, i64::from(id.0))
                }
                Target::Permanent(id) => {
                    let c = self.battlefield_find(*id);
                    let mv = c.map_or(0, |c| i64::from(c.definition.cost.cmc()));
                    match (c.is_some_and(|c| c.controller != chooser), pick.gift) {
                        (true, false) | (false, true) => (1, mv, i64::from(id.0)),
                        _ => (0, -mv, i64::from(id.0)),
                    }
                }
            })
        });
        self.ask_opponent_pick(chooser, index, Some(chooser), source, "Choose a target for your opponent's spell or ability", legal)
    }

    /// Put the question to `seat`, or answer it here for a headless one.
    fn ask_opponent_pick(
        &mut self,
        seat: usize,
        index: usize,
        chooser: Option<usize>,
        source: CardId,
        prompt: &str,
        legal: Vec<Target>,
    ) -> bool {
        let first = legal[0].clone();
        let decision = Decision::ChooseTarget {
            source,
            legal: legal.clone(),
            source_name: self.find_card_anywhere(source).map_or(String::new(), |c| c.definition.name.to_string()),
            description: prompt.into(),
            optional: false,
            extra_cast_slot: false,
        };
        if self.seat_prompts(seat) {
            let resume = ResumeContext::OpponentPick { player: seat, index, chooser };
            self.pending_decision = Some(Box::new(PendingDecision { decision, resume }));
            return true;
        }
        let t = match self.decider.kind() {
            DeciderKind::Auto => first,
            _ => match self.decider.decide(&decision) {
                DecisionAnswer::Target(t) if legal.contains(&t) => t,
                _ => first,
            },
        };
        self.apply_opponent_pick(index, chooser, t);
        true
    }

    /// The answer to an [`Self::ask_opponent_pick`]: the opponent who is to
    /// choose while `chooser` is unset, else the target.
    pub(super) fn apply_opponent_pick(&mut self, index: usize, chooser: Option<usize>, t: Target) {
        if index >= self.stack.len() {
            return;
        }
        if chooser.is_none() {
            if let Target::Player(q) = t {
                self.next_opponent_pick(index, Some(q));
            }
            return;
        }
        let (slot0, rest, made) = match &mut self.stack[index] {
            StackItem::Spell { card, target, additional_targets, .. } => {
                card.cast_opponent_picks += 1;
                (target, additional_targets, card.cast_opponent_picks)
            }
            StackItem::Trigger { target, additional_targets, opponent_picks, .. } => {
                *opponent_picks += 1;
                (target, additional_targets, *opponent_picks)
            }
        };
        debug_assert!(made > 0);
        let before: Vec<Target> = slot0.iter().chain(rest.iter()).cloned().collect();
        match slot0 {
            None if rest.is_empty() => *slot0 = Some(t),
            _ => rest.push(t),
        }
        self.remark_stack_targets(index);
        let mut events: Vec<GameEvent> = Vec::new();
        self.announce_new_targets(index, &before, &mut events);
        self.dispatch_triggers_for_events(&events);
    }

    /// The resolving item's picks: the last `n` of its targets.
    pub(super) fn note_resolving_opponent_picks(&mut self, n: u8, target: Option<&Target>, rest: &[Target]) {
        if n == 0 && self.scratch.resolving_opponent_picks.is_empty() {
            return;
        }
        let all: Vec<Target> = target.into_iter().chain(rest).cloned().collect();
        self.scratch.resolving_opponent_picks = all[all.len().saturating_sub(n.into())..].to_vec();
        self.scratch.opponent_picks_read = 0;
    }

    /// The next announced pick, and how many of `ctx`'s targets are its
    /// controller's own; `None` when nothing was announced. The inner `None`
    /// is a pick that is no longer legal (CR 608.2b).
    pub(crate) fn read_opponent_pick(
        &mut self,
        filter: &SelectionRequirement,
        theirs: bool,
        any_target: bool,
        ctx: &EffectContext,
    ) -> Option<(Option<Target>, usize)> {
        self.stamp_trigger_subject(Some(filter), ctx.trigger_source);
        let picks = &self.scratch.resolving_opponent_picks;
        let n = usize::from(self.scratch.opponent_picks_read);
        let t = picks.get(n)?.clone();
        let own = ctx.targets.len().saturating_sub(picks.len());
        self.scratch.opponent_picks_read += 1;
        let source = ctx.source.unwrap_or(CardId(0));
        let pick = Pick { filter, chooser: None, theirs, any_target, gift: false };
        let legal = self.opponent_pick_candidates(&pick, ctx.controller, None, source).contains(&t);
        Some((legal.then_some(t), own))
    }
}
