//! The lessons: real matches on a table set up for each ([`table`]), with a
//! coach that says what to do next and why ([`coach`]), in a panel that points
//! at the card or button it means ([`panel`]).
//!
//! Main menu → **Learn to Play** lists them ([`list`]). The first, a whole short
//! game, is offered outright to someone who hasn't played here before; the
//! others are about answering spells ([`answers`]), fights ([`combat`]) and
//! Commander ([`commander`]). They need a match on this machine, so the browser
//! build doesn't have them.

mod answers;
mod coach;
mod combat;
mod commander;
pub mod list;
pub mod panel;
pub mod table;

use std::collections::HashSet;

use bevy::prelude::*;
use crabomination::game::{AttackTarget, TurnStep};

use crate::game::{AttackingState, BlockingState, TargetingState};
use crate::keybinds::{Action, Keybinds};
use crate::menu::AppState;
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::FastForward;
use crate::systems::phase_bar::StopMode;
use coach::{Advice, Ask, Hands, Keys, Topic};

/// The lessons, in the order they are meant to be taken.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    First,
    Answers,
    Combat,
    Commander,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::First, Kind::Answers, Kind::Combat, Kind::Commander];

    pub fn title(self) -> &'static str {
        match self {
            Kind::First => "Your First Game",
            Kind::Answers => "Answering Spells",
            Kind::Combat => "Fights in Combat",
            Kind::Commander => "Commander",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Kind::First => "Lands, creatures, spells, attacking and blocking: a whole short game from the first card.",
            Kind::Answers => "Instants on the other player's turn: counter a creature, save your own, waste no mana.",
            Kind::Combat => "Flying, first strike, two blockers for one attacker, and when to cast a trick.",
            Kind::Commander => "Four players, a commander that comes back, and 21 damage from it that beats anyone.",
        }
    }

    /// The one after it.
    pub fn next(self) -> Option<Kind> {
        Kind::ALL.into_iter().skip_while(|kind| *kind != self).nth(1)
    }

    /// `--lesson NAME`, for the harness.
    pub fn by_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| format!("{kind:?}").eq_ignore_ascii_case(name))
    }

    /// What someone who takes it knows already, as [`Advice::key`]s: it is said
    /// briefly.
    fn known(self) -> HashSet<&'static str> {
        const FIRST: [&str; 27] = [
            "welcome", "hand", "land", "new-turn", "cast", "cast-after", "end-arrived", "end-first", "my-spell",
            "bots-spell", "after-block", "bots-turn", "burn", "to-combat", "attack-pick", "attack-confirm", "trick",
            "attacked", "block", "block-whom", "block-confirm", "attack-sent", "damage", "attack-more", "aim",
            "no-block", "attacked-open",
        ];
        match self {
            Kind::First => HashSet::new(),
            // Where the trick is what it is about.
            Kind::Combat => FIRST.into_iter().filter(|key| *key != "trick").collect(),
            Kind::Answers | Kind::Commander => FIRST.into_iter().collect(),
        }
    }
}

pub struct LessonPlugin;

impl Plugin for LessonPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(list::plugin).init_resource::<Lesson>().add_systems(
            Update,
            (
                panel::press_panel,
                give_advice,
                finish,
                panel::sync_panel,
                panel::point_at_it,
            )
                .chain()
                .after(crate::systems::game_ui::sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        );
    }
}

/// The lesson, while it is the match on the table.
#[derive(Resource, Default)]
pub struct Lesson(Option<Run>);

struct Run {
    kind: Kind,
    /// The player still wants telling.
    tips: bool,
    now: Option<Advice>,
    /// [`Advice::key`]s the player has been through.
    done: HashSet<&'static str>,
    learned: HashSet<Topic>,
    /// Since when there has been nothing for the player to do.
    idle_since: Option<f32>,
}

/// How long there is nothing to do before the panel says so. The Bot answers
/// in a moment, and most steps pass by themselves (`auto_advance_p0`): the
/// advice would blink.
const IDLE_SECS: f32 = 0.6;

impl Lesson {
    pub fn begin(kind: Kind) -> Self {
        Lesson(Some(Run {
            kind,
            tips: true,
            now: None,
            done: kind.known(),
            learned: HashSet::new(),
            idle_since: None,
        }))
    }

    /// Whether this is a lesson, tips or no tips.
    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    pub fn kind(&self) -> Option<Kind> {
        self.0.as_ref().map(|run| run.kind)
    }

    /// Whether the coach is speaking.
    pub fn is_coaching(&self) -> bool {
        self.0.as_ref().is_some_and(|run| run.tips)
    }

    fn advice(&self) -> Option<&Advice> {
        self.0.as_ref().filter(|run| run.tips)?.now.as_ref()
    }

    /// Whether the panel is waiting for its Next: it has the keys then, or
    /// Space would pass the turn's first phase.
    pub fn has_keys(&self) -> bool {
        self.advice().is_some_and(|a| a.ask == Ask::Next)
    }

    /// Where the game stops for the player: where the lesson has something to
    /// say, whatever stops they have set for themselves. An instant in hand
    /// would stop it in each step of the turn.
    pub fn stop_mode(&self, step: TurnStep, my_turn: bool) -> Option<StopMode> {
        self.is_coaching().then_some(match step {
            // A card to draw with what is left over.
            TurnStep::End if !my_turn && self.kind() == Some(Kind::Answers) => StopMode::Auto,
            TurnStep::PreCombatMain
            | TurnStep::DeclareAttackers
            | TurnStep::DeclareBlockers
            | TurnStep::PostCombatMain => StopMode::Auto,
            _ => StopMode::Skip,
        })
    }
}

impl Run {
    /// Say `next`. What was being said before it is done with.
    fn say(&mut self, next: Advice, now: f32) {
        if next.ask == Ask::Wait || next.key == coach::NOTHING_TO_DO {
            let since = *self.idle_since.get_or_insert(now);
            if now - since < IDLE_SECS && self.now.is_some() {
                return;
            }
        } else {
            self.idle_since = None;
        }
        match &self.now {
            Some(said) if said.key == next.key => {
                // The words for it stay as they were first put, unless what
                // to do has changed.
                if said.ask != next.ask || said.title != next.title {
                    self.now = Some(next);
                }
            }
            said => {
                self.done.extend(said.as_ref().map(|said| said.key));
                self.now = Some(next);
            }
        }
    }
}

fn give_advice(
    time: Res<Time>,
    view: Res<CurrentView>,
    targeting: Res<TargetingState>,
    attacking: Res<AttackingState>,
    blocking: Res<BlockingState>,
    ff: Res<FastForward>,
    binds: Res<Keybinds>,
    mut lesson: ResMut<Lesson>,
) {
    let Some(cv) = view.0.as_ref().filter(|cv| !cv.read_only) else { return };
    // Read without writing: the panel is redrawn when the lesson changes.
    let Some(run) = lesson.bypass_change_detection().0.as_mut().filter(|run| run.tips) else { return };
    let hands = Hands {
        aiming: targeting.pending_card_id.filter(|_| targeting.active),
        attackers: attacking.plan.iter().map(|(id, at)| (*id, seat_of(at))).collect(),
        sending: attacking.last_added,
        blocker: blocking.selected_blocker,
        blocks: blocking.assignments.clone(),
        blocks_in: blocking.declared,
        passing: ff.armed(),
    };
    let keys = Keys {
        pass: binds.tag(Action::Pass),
        attack: binds.tag(Action::Attack),
        end_turn: binds.tag(Action::EndTurn),
    };
    let mut next = coach::advise(run.kind, cv, &hands, &keys, &run.done);
    next.text = binds.on_this(next.text);
    if let coach::Ask::Card(id) = next.ask
        && binds.fingers()
        && cv.players.iter().any(|p| p.seat == cv.your_seat && p.hand.iter().any(|c| c.id() == id))
    {
        next.text.push_str(" The first tap lifts a card, the second plays it.");
    }
    let before = (run.now.clone(), run.learned.len());
    run.learned.extend(Topic::of(run.kind).iter().filter(|topic| topic.shown_by(cv)));
    run.say(next, time.elapsed_secs());
    if before != (run.now.clone(), run.learned.len()) {
        lesson.set_changed();
    }
}

/// The player an attacker goes for.
fn seat_of(at: &AttackTarget) -> Option<usize> {
    if let AttackTarget::Player(seat) = at { Some(*seat) } else { None }
}

/// Played to its end, the first lesson has said what the first game's welcome
/// would, and isn't offered again. One that was won is ticked off in the list.
fn finish(
    view: Res<CurrentView>,
    lesson: Res<Lesson>,
    mut taken: ResMut<list::Taken>,
    mut store: ResMut<crate::config::ConfigStore>,
) {
    let Some((cv, kind)) = view.0.as_ref().zip(lesson.kind()) else { return };
    let Some(winner) = cv.game_over else { return };
    if !store.0.gameplay.seen_intro {
        crate::config::update_store(&mut store, |config| config.gameplay.seen_intro = true);
    }
    if winner == Some(cv.your_seat) && !taken.has(kind) {
        taken.add(kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;
    use crabomination::game::{Attack, AttackTarget, GameAction, GameState, Target};
    use crabomination::net::{ClientView, HandCardView};
    use crabomination::server::bot::Bot;
    use crabomination::server::view::project;

    fn keys() -> Keys {
        Keys { pass: " (Space)".into(), attack: " (A)".into(), end_turn: " (E)".into() }
    }

    fn name_of(cv: &ClientView, id: CardId) -> String {
        let hand = cv.players[0].hand.iter().find_map(|h| match h {
            HandCardView::Known(k) if k.id == id => Some(k.name.clone()),
            _ => None,
        });
        hand.or_else(|| cv.battlefield.iter().find(|c| c.id == id).map(|c| c.name.clone())).expect("a card in sight")
    }

    /// Someone who does as they are told, by the clicks the client has for it
    /// (`game_ui::input`).
    struct Pupil {
        state: GameState,
        bots: Vec<table::PracticeBot>,
        hands: Hands,
        lesson: Run,
        /// What was said, and to do what.
        heard: Vec<(&'static str, String)>,
        clock: f32,
    }

    impl Pupil {
        fn new(kind: Kind) -> Self {
            let mut state = table::deal(kind, "Ann");
            // As the match seats a person at a client.
            state.players[0].manual_mana = true;
            let bot = |_| table::PracticeBot::new(kind, std::time::Duration::ZERO);
            Pupil {
                bots: (1..state.players.len()).map(bot).collect(),
                state,
                hands: Hands::default(),
                lesson: Lesson::begin(kind).0.expect("a run"),
                heard: Vec::new(),
                clock: 0.0,
            }
        }

        fn view(&self) -> ClientView {
            project(&self.state, 0)
        }

        fn listen(&mut self) -> Advice {
            let cv = self.view();
            self.clock += 1.0;
            let next = coach::advise(self.lesson.kind, &cv, &self.hands, &keys(), &self.lesson.done);
            self.lesson.say(next, self.clock);
            let said = self.lesson.now.clone().expect("something to say");
            if self.heard.last().is_none_or(|(key, text)| *key != said.key || *text != said.text) {
                self.heard.push((said.key, said.text.clone()));
            }
            said
        }

        fn act(&mut self, action: GameAction) {
            let what = format!("{action:?}");
            if let Err(e) = self.state.perform_action(action) {
                let heard = self.heard.last();
                panic!("{what} on turn {}, {:?}: {e:?}, after {heard:?}", self.state.turn_number, self.state.step);
            }
        }

        /// The Bots play until it is the pupil's move.
        fn bot_moves(&mut self) {
            while !self.state.is_game_over()
                && let Some(action) =
                    self.bots.iter_mut().zip(1..).find_map(|(bot, seat)| bot.next_action(&self.state, seat))
            {
                self.act(action);
            }
        }

        fn click(&mut self, id: CardId) {
            let cv = self.view();
            if let Some(card_id) = self.hands.aiming.take() {
                return self.cast(card_id, coach::target_of(Ask::Card(id)));
            }
            let known = |h: &HandCardView| match h {
                HandCardView::Known(k) if k.id == id => Some(k.clone()),
                _ => None,
            };
            if cv.players[0].command.iter().find_map(known).is_some() {
                return self.act(GameAction::CastFromCommandZone {
                    card_id: id,
                    target: None,
                    additional_targets: vec![],
                    mode: None,
                    x_value: None,
                    alternative: false,
                    pitch_card: None,
                });
            }
            match cv.players[0].hand.iter().find_map(known) {
                Some(k) if k.card_types.contains(&crabomination::card::CardType::Land) => {
                    self.act(GameAction::PlayLand(id));
                }
                Some(k) if k.needs_target => self.hands.aiming = Some(id),
                Some(_) => self.cast(id, None),
                None if cv.step == TurnStep::DeclareAttackers => {
                    if self.hands.attackers.iter().any(|(a, _)| *a == id) {
                        self.hands.attackers.retain(|(a, _)| *a != id);
                    } else {
                        let at = crate::systems::game_ui::default_attack_target_seat(&cv);
                        self.hands.attackers.push((id, Some(at)));
                        self.hands.sending = Some(id);
                    }
                }
                // One's own is picked to block with, and then what it blocks.
                None if cv.battlefield.iter().any(|c| c.id == id && c.controller == 0) => {
                    assert!(!self.hands.blocks.iter().any(|(b, _)| *b == id), "it blocks already");
                    self.hands.blocker = Some(id);
                }
                None => {
                    let blocker = self.hands.blocker.take().expect("one to block with");
                    self.hands.blocks.push((blocker, id));
                }
            }
        }

        fn cast(&mut self, card_id: CardId, target: Option<Target>) {
            self.act(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None });
        }

        /// Do the thing asked, or `instead` of it.
        fn follow(&mut self, ask: Ask) {
            let cv = self.view();
            let blocks_due = cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(0) && !self.hands.blocks_in;
            match ask {
                Ask::Next => {
                    let said = self.lesson.now.take().expect("something was said");
                    self.lesson.done.insert(said.key);
                }
                Ask::Card(id) => self.click(id),
                Ask::Player(seat) => match self.hands.aiming.take() {
                    Some(card_id) => self.cast(card_id, coach::target_of(ask)),
                    None => {
                        let sending = self.hands.sending.take().expect("a creature to send there");
                        let one = self.hands.attackers.iter_mut().find(|(a, _)| *a == sending);
                        one.expect("it was picked").1 = Some(seat);
                    }
                },
                Ask::Pass if blocks_due => {
                    self.hands.blocks_in = true;
                    let blocks = std::mem::take(&mut self.hands.blocks);
                    self.act(GameAction::DeclareBlockers(blocks));
                }
                Ask::Pass => self.act(GameAction::PassPriority),
                Ask::Attack => {
                    self.hands.sending = None;
                    let picked = std::mem::take(&mut self.hands.attackers);
                    let foe = self.view().players.iter().position(|p| p.seat != 0 && !p.eliminated);
                    let all = cv.legal_attackers.iter().map(|id| (*id, foe)).collect();
                    let attack = |(attacker, at): (CardId, Option<usize>)| Attack {
                        attacker,
                        target: AttackTarget::Player(at.expect("a player")),
                    };
                    let who = if picked.is_empty() { all } else { picked };
                    self.act(GameAction::DeclareAttackers(who.into_iter().map(attack).collect()));
                }
                Ask::EndTurn => {
                    let turn = self.state.turn_number;
                    while self.state.turn_number == turn && !self.state.is_game_over() {
                        self.act(GameAction::PassPriority);
                        self.bot_moves();
                    }
                }
                Ask::Answer => self.answer(),
                Ask::Wait | Ask::Over => panic!("nothing to do on turn {}: {:?}", cv.turn, self.heard.last()),
            }
        }

        fn answer(&mut self) {
            let mut someone = crabomination::server::bot::HeuristicBot::new();
            let answer = someone.next_action(&self.state, 0).expect("an answer");
            self.act(answer);
        }

        /// One thing said and done, unless the client passes this window by
        /// itself ([`Lesson::stop_mode`], and `auto_advance_p0`).
        fn step(&mut self) {
            self.bot_moves();
            if self.state.is_game_over() {
                return;
            }
            if self.state.step != TurnStep::DeclareBlockers {
                self.hands.blocks_in = false;
            }
            let cv = self.view();
            let kind = self.lesson.kind;
            self.lesson.learned.extend(Topic::of(kind).iter().filter(|t| t.shown_by(&cv)));
            let my_turn = cv.active_player == 0;
            let theirs = match cv.step {
                TurnStep::DeclareAttackers => !cv.battlefield.iter().any(|c| c.attacking),
                TurnStep::DeclareBlockers => !cv.declares_blocks(0) || self.hands.blocks_in,
                _ => true,
            };
            let mode = Lesson::begin(kind).stop_mode(cv.step, my_turn);
            // At the end of a turn, and once the blocks are in, it stops for an instant
            // to cast.
            let window = (cv.step == TurnStep::End && mode == Some(StopMode::Auto))
                || (cv.step == TurnStep::DeclareBlockers && self.hands.blocks_in);
            let instant = window && !cv.castable_hand.is_empty();
            let quiet = (theirs && !my_turn && !instant) || mode == Some(StopMode::Skip);
            if quiet && self.state.stack.is_empty() && self.state.pending_decision.is_none() {
                return self.act(GameAction::PassPriority);
            }
            let said = self.listen();
            self.follow(said.ask);
        }

        /// Do as told until it is over.
        fn play(&mut self) {
            for _ in 0..400 {
                if self.state.is_game_over() {
                    break;
                }
                self.step();
            }
            for (key, text) in &self.heard {
                println!("[{key}] {}", text.replace("\n\n", " / "));
            }
            let heard = &self.heard;
            assert_eq!(self.view().game_over, Some(Some(0)), "won: {heard:#?}");
            let all = Topic::of(self.lesson.kind).iter();
            let missed: Vec<_> = all.filter(|t| !self.lesson.learned.contains(t)).collect();
            assert!(missed.is_empty(), "never came up: {missed:?}");
        }

        /// These were said, and nothing left the pupil with nothing to do.
        fn has_heard(&self, said: &[&str]) {
            let keys: Vec<_> = self.heard.iter().map(|(key, _)| *key).collect();
            for key in said {
                assert!(keys.contains(key), "never said: {key} in {keys:?}");
            }
            assert!(!keys.contains(&"pass"), "nowhere to stop with nothing to do: {keys:?}");
        }
    }

    /// Doing what the coach says, and nothing else, wins on the fifth turn of
    /// one's own, and brings up everything there is to learn.
    #[test]
    fn doing_as_told_wins_the_game() {
        let mut pupil = Pupil::new(Kind::First);
        pupil.play();
        assert_eq!(pupil.state.turn_number, 9);
        pupil.has_heard(&[
            "welcome", "hand", "land", "end-first", "bots-spell", "new-turn", "cast", "my-spell", "end-arrived",
            "attacked", "block", "block-whom", "block-confirm", "after-block", "burn", "aim", "to-combat",
            "attack-pick", "attack-confirm", "cast-after", "trick", "to-win",
        ]);
        assert!(pupil.state.players[0].life >= 19, "{}", pupil.state.players[0].life);
    }

    /// The same for the others: each is about what it says it is.
    #[test]
    fn doing_as_told_wins_the_other_lessons() {
        let lessons: [(Kind, &[&str]); 3] = [
            (Kind::Answers, &["answers", "hold", "counter", "aim", "last-first", "last-moment", "scry", "save", "in-vain"]),
            (
                Kind::Combat,
                &["combat", "flying", "stay-home", "two-on-one", "two-more", "keep-trick", "bait", "trick", "the-win", "over"],
            ),
            (
                Kind::Commander,
                &[
                    "four", "commander", "cast-commander", "theirs", "back", "again", "21", "pick-pod", "a-second",
                    "clear", "split", "send",
                ],
            ),
        ];
        for (kind, said) in lessons {
            println!("── {kind:?}");
            let mut pupil = Pupil::new(kind);
            pupil.play();
            pupil.has_heard(said);
        }
    }

    /// A pupil with ideas of their own. Whatever they do, the coach has
    /// something to say, and it can be done.
    #[test]
    fn the_coach_keeps_up_with_someone_who_wanders() {
        use rand::{RngExt, SeedableRng};
        // A game for four is many times as long.
        let seeds = |kind| if kind == Kind::Commander { 0..4 } else { 0..12 };
        for (kind, seed) in Kind::ALL.into_iter().flat_map(|kind| seeds(kind).map(move |seed| (kind, seed))) {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
            let mut pupil = Pupil::new(kind);
            let mut wanders = crabomination::server::bot::HeuristicBot::new();
            for _ in 0..1500 {
                if pupil.state.is_game_over() || pupil.state.players[0].eliminated {
                    break;
                }
                pupil.bot_moves();
                if pupil.state.is_game_over() {
                    break;
                }
                let own_idea = rng.random_range(0..3) == 0
                    && pupil.hands.aiming.is_none()
                    && pupil.hands.attackers.is_empty()
                    && pupil.hands.blocker.is_none()
                    && pupil.hands.blocks.is_empty();
                if pupil.state.pending_decision.is_some() {
                    assert_eq!(pupil.listen().ask, Ask::Answer);
                    pupil.answer();
                } else if own_idea {
                    // Pass, out of turn or in it; or what a bot would do.
                    let blocks_due = pupil.state.step == TurnStep::DeclareBlockers && pupil.view().declares_blocks(0);
                    if blocks_due && !pupil.hands.blocks_in {
                        pupil.hands.blocks_in = true;
                        pupil.act(GameAction::DeclareBlockers(vec![]));
                    } else if rng.random_range(0..2) == 0 {
                        pupil.act(GameAction::PassPriority);
                    } else if pupil.state.step == TurnStep::PreCombatMain
                        && let Some(action) = wanders.next_action(&pupil.state, 0)
                    {
                        pupil.act(action);
                    }
                } else {
                    pupil.step();
                }
            }
            let over = pupil.state.is_game_over() || pupil.state.players[0].eliminated;
            assert!(over, "{kind:?}, seed {seed}: still going on turn {}", pupil.state.turn_number);
        }
    }

    /// Left alone, the Bots don't get stuck, and do win in the end.
    #[test]
    fn the_practice_bots_beat_someone_who_does_nothing() {
        for kind in Kind::ALL {
            let mut pupil = Pupil::new(kind);
            while !pupil.state.is_game_over() && !pupil.state.players[0].eliminated {
                pupil.bot_moves();
                if pupil.state.is_game_over() {
                    break;
                }
                if pupil.state.pending_decision.is_some() {
                    pupil.answer();
                } else {
                    pupil.act(GameAction::PassPriority);
                }
                assert!(pupil.state.turn_number < 200, "{kind:?}");
            }
            assert_ne!(pupil.view().game_over, Some(Some(0)));
        }
    }

    /// A step that passes by itself doesn't put its advice up for a blink;
    /// one that stays does.
    #[test]
    fn nothing_to_do_is_said_only_when_it_lasts() {
        let advice = |key, ask| Advice { key, title: key.into(), text: String::new(), ask };
        let mut run = Lesson::begin(Kind::First).0.expect("a run");
        let said = |run: &Run| run.now.as_ref().map(|said| said.key);
        run.say(advice("end", Ask::EndTurn), 1.0);
        for idle in [advice(coach::NOTHING_TO_DO, Ask::Pass), advice("bots-turn", Ask::Wait)] {
            run.say(idle, 1.1);
            assert_eq!(said(&run), Some("end"));
        }
        run.say(advice("bots-turn", Ask::Wait), 1.0 + 2.0 * IDLE_SECS);
        assert_eq!(said(&run), Some("bots-turn"));
        run.say(advice("next-land", Ask::Pass), 3.0);
        run.say(advice("bots-turn", Ask::Wait), 3.1);
        assert_eq!(said(&run), Some("next-land"));
    }

    /// The advice names a card as the player sees it, and what it asks for by
    /// the key that does it.
    #[test]
    fn the_first_thing_to_do_is_a_land() {
        let mut pupil = Pupil::new(Kind::First);
        for _ in 0..2 {
            let said = pupil.listen();
            assert_eq!(said.ask, Ask::Next);
            pupil.follow(said.ask);
        }
        let said = pupil.listen();
        let Ask::Card(id) = said.ask else { panic!("{said:?}") };
        assert_eq!(name_of(&pupil.view(), id), "Mountain");
        pupil.follow(said.ask);
        let said = pupil.listen();
        assert_eq!(said.ask, Ask::EndTurn);
        assert!(said.text.contains("End Turn (E)"), "{}", said.text);
    }
}
