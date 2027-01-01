//! Two players at one computer, who take turns at the screen.
//!
//! Each has a seat of their own at the match ([`ClientChannel`]), and the client
//! is at one of them at a time. The other one's line is listened to here
//! ([`listen`]): what needs nobody is answered for them, as it would be if they sat there
//! (`auto_advance_p0`), and once something does, a cover goes over the table until they
//! say that it is they who look at it ([`press`]). Then the client takes their seat, with
//! their hand. Partners may see each other's hands (CR 805.3): between them nothing is
//! covered, and the seat is taken as soon as it was said whose it is.

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;
use crabomination::TurnStep;
use crabomination::card::Keyword;
use crabomination::game::GameAction;
use crabomination::net::{ClientMsg, ClientView, HandCardView, SPECTATOR_SEAT, ServerMsg, StackItemView, UndoPointView};
use crabomination::server::ClientChannel;

use crate::config::GameplayConfig;
use crate::game::CardNames;
use crate::menu::AppState;
use crate::net_plugin::{CurrentView, NetInbox, NetOutbox, OurSeat};
use crate::systems::game_ui::{FastForward, has_play, opponent_window_worth_a_stop};
use crate::systems::recap::Recap;
use crate::systems::takeback::{Heard, Takeback};
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, body, button_with, column, heading, set_text};

/// How long the player at the screen still sees what they did.
const LINGER: f64 = 1.0;
/// And partners, who go on seeing the table.
const LINGER_PARTNERS: f64 = 0.4;
/// How long partners are told whose hand comes next.
const GLANCE: f64 = 1.2;

#[derive(Resource)]
pub(crate) struct SharedScreen {
    sides: [Side; 2],
    /// Whose hand is on the screen.
    shown: usize,
    /// The client's own line, which is at that seat.
    to_client: mpsc::Sender<ServerMsg>,
    from_client: Mutex<mpsc::Receiver<ClientMsg>>,
    /// Since when the other one has something to do.
    since: Option<f64>,
    /// The table is covered until this one says that they are there, for that.
    cover: Option<(usize, String)>,
    /// It hides nothing, since they are partners, and goes by itself: when it came.
    told: Option<f64>,
}

struct Side {
    seat: usize,
    line: Mutex<ClientChannel>,
    /// What there is to see from there, while nobody is.
    view: Option<ClientView>,
    undo: Vec<UndoPointView>,
    /// This view has been answered for them.
    answered: bool,
    /// They have declared their blocks.
    blocked: bool,
    /// The turn they ended, or the steps they wanted to skip, before the other one sat down.
    skips: FastForward,
    /// What the others have done since their last turn.
    recap: Recap,
}

/// What a player has to do at a view.
#[derive(Debug, PartialEq)]
enum Need {
    Nothing,
    /// Nothing that they would want to be asked.
    Pass,
    /// Why they are to come.
    Them(String),
}

impl Side {
    fn new(seat: usize, line: ClientChannel) -> Side {
        Side { seat, line: Mutex::new(line), view: None, undo: Vec::new(), answered: false, blocked: false, skips: FastForward::default(), recap: Recap::default() }
    }

    fn say(&self, msg: ClientMsg) {
        let line = self.line.lock().unwrap_or_else(|p| p.into_inner());
        let _ = line.tx.send(msg);
    }

    fn heard(&self) -> Vec<ServerMsg> {
        let line = self.line.lock().unwrap_or_else(|p| p.into_inner());
        line.rx.try_iter().collect()
    }

    fn see(&mut self, view: ClientView) {
        self.blocked &= view.step == TurnStep::DeclareBlockers;
        self.answered = false;
        if view.you_act() {
            self.skips.arrives(&view);
        }
        self.view = Some(view);
    }
}

/// What whoever sits at `cv` has to do there. `blocked`: their blocks are in. `skips`: what
/// they said not to be asked about.
fn need(cv: &ClientView, blocked: bool, skips: &FastForward) -> Need {
    let me = cv.your_seat;
    if cv.game_over.is_some() {
        return Need::Nothing;
    }
    if let Some(asked) = &cv.pending_decision {
        return if asked.acting_player == me { Need::Them("has a choice to make".into()) } else { Need::Nothing };
    }
    if !cv.you_act() {
        return Need::Nothing;
    }
    let main = matches!(cv.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain);
    if cv.has_turn(me) {
        // Partners take their turn together, and each has every step of it.
        return match skips.armed() || cv.shared_team_turns && !main && !has_play(cv) {
            true => Need::Pass,
            false => Need::Them("has the turn".into()),
        };
    }
    let attacked = cv.battlefield.iter().any(|c| c.attacking);
    if cv.step == TurnStep::DeclareBlockers && cv.declares_blocks(me) && !blocked {
        let can_block = cv.battlefield.iter().any(|c| {
            cv.may_declare_blocker(me, c.controller) && c.is_creature() && !c.tapped && !c.keywords.contains(&Keyword::Defender)
        });
        if attacked && can_block {
            return Need::Them("can block".into());
        }
    }
    // End Turn lets them answer a spell, Next Turn and the steps of the chart don't.
    let answers = skips.next_turn.is_none() && skips.pass_until.is_none() && !cv.stack.is_empty();
    if skips.armed() && !answers {
        return Need::Pass;
    }
    if !has_play(cv) || !opponent_window_worth_a_stop(cv.step, attacked, cv.stack.is_empty()) {
        return Need::Pass;
    }
    Need::Them(match cv.stack.last() {
        Some(StackItemView::Known(item)) if item.controller != me => format!("can answer {}", item.name),
        Some(_) => "can act before the stack resolves".into(),
        None if attacked => "can act in combat".into(),
        None => "can act before the turn ends".into(),
    })
}

/// Seat two players at the match these lines go to, the client at the first. Its own
/// line is what is given back.
pub(crate) fn sit(world: &mut World, lines: [(usize, ClientChannel); 2]) -> ClientChannel {
    let (tx, from_client) = mpsc::channel();
    let (to_client, rx) = mpsc::channel();
    world.insert_resource(SharedScreen {
        sides: lines.map(|(seat, line)| Side::new(seat, line)),
        shown: 0,
        to_client,
        from_client: Mutex::new(from_client),
        since: None,
        cover: None,
        told: None,
    });
    ClientChannel { tx, rx }
}

/// Before the client hears anything: pass on what is for it, and see to the other one.
pub(crate) fn listen(
    shared: Option<ResMut<SharedScreen>>,
    here: Res<CurrentView>,
    (names, gameplay): (Res<CardNames>, Res<GameplayConfig>),
    time: Res<Time<Real>>,
) {
    let Some(mut shared) = shared else { return };
    // Only who is to come shows on the screen.
    let shared = shared.bypass_change_detection();
    let said: Vec<ClientMsg> = shared.from_client.lock().unwrap_or_else(|p| p.into_inner()).try_iter().collect();
    let shown = shared.shown;
    // Under the cover nobody is at the table.
    if shared.cover.is_none() {
        for msg in said {
            if let ClientMsg::SubmitAction(GameAction::DeclareBlockers(_)) = &msg {
                shared.sides[shown].blocked = true;
            }
            shared.sides[shown].say(msg);
        }
    }
    for msg in shared.sides[shown].heard() {
        if let ServerMsg::UndoPoints(points) = &msg {
            shared.sides[shown].undo.clone_from(points);
        }
        let _ = shared.to_client.send(msg);
    }
    let (one, two) = (shared.sides[0].seat, shared.sides[1].seat);
    let other = &mut shared.sides[1 - shown];
    for msg in other.heard() {
        match msg {
            ServerMsg::View(view) => other.see(*view),
            ServerMsg::Update { view, events } => {
                other.recap.follow(&events, &names, &view, gameplay.turn_recap);
                other.see(*view);
            }
            ServerMsg::UndoPoints(points) => other.undo = points,
            ServerMsg::Rewound { .. } => (other.skips, other.recap) = Default::default(),
            // They sit side by side.
            ServerMsg::UndoRequested { .. } => other.say(ClientMsg::RespondUndo { accept: true }),
            _ => {}
        }
    }
    let partners = other.view.as_ref().is_some_and(|cv| cv.same_team(one, two));
    let linger = if partners { LINGER_PARTNERS } else { LINGER };
    let theirs = match &other.view {
        Some(view) if !other.answered => need(view, other.blocked, &other.skips),
        _ => Need::Nothing,
    };
    let now = time.elapsed_secs_f64();
    match theirs {
        Need::Nothing => shared.since = None,
        Need::Pass => {
            other.answered = true;
            other.say(ClientMsg::SubmitAction(GameAction::PassPriority));
        }
        Need::Them(why) if shared.cover.is_none() => {
            // At the start nobody has seen a hand yet.
            let since = *shared.since.get_or_insert(if here.0.is_none() { now - linger } else { now });
            if now - since >= linger {
                shared.cover = Some((1 - shown, why));
                shared.told = partners.then_some(now);
            }
        }
        Need::Them(_) => {}
    }
}

/// What the log says while both read it: nothing of the hand that is on the screen,
/// and "you" is neither of them.
pub(crate) fn for_both(names: &CardNames, cv: &ClientView) -> (CardNames, ClientView) {
    let mut open = CardNames { by_id: names.by_id.clone() };
    for card in cv.players.iter().flat_map(|player| &player.hand) {
        if let HandCardView::Known(card) = card {
            open.by_id.remove(&card.id);
        }
    }
    (open, ClientView { your_seat: SPECTATOR_SEAT, ..cv.clone() })
}

/// Over everything, while the computer changes hands.
#[derive(Component)]
pub(crate) struct Cover;
#[derive(Component)]
pub(crate) struct ThatsMe;
#[derive(Component)]
pub(crate) struct Label;

fn name(shared: &SharedScreen, here: &CurrentView, side: usize) -> String {
    let seat = shared.sides[side].seat;
    let views = [here.0.as_ref(), shared.sides[0].view.as_ref(), shared.sides[1].view.as_ref()];
    let player = views.into_iter().flatten().flat_map(|cv| &cv.players).find(|p| p.seat == seat);
    player.map_or_else(|| format!("Player {}", side + 1), |p| p.name.clone())
}

fn draw(
    shared: Option<Res<SharedScreen>>,
    here: Res<CurrentView>,
    f: Res<UiFonts>,
    covers: Query<Entity, With<Cover>>,
    mut commands: Commands,
) {
    let cover = shared.as_ref().and_then(|shared| Some((shared, shared.cover.as_ref()?)));
    let Some((shared, (side, why))) = cover else {
        covers.iter().for_each(|cover| commands.entity(cover).despawn());
        return;
    };
    if !covers.is_empty() {
        return;
    }
    let (name, f) = (name(shared, &here, *side), &*f);
    let node = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..column(18.0)
    };
    if shared.told.is_some() {
        let panel = Node { align_items: AlignItems::Center, padding: UiRect::axes(Val::Px(34.0), Val::Px(16.0)), ..column(6.0) };
        commands.spawn((node, GlobalZIndex(theme::layer::ESCAPE_MENU - 1), Button, Cover)).with_children(|p| {
            p.spawn((panel, BackgroundColor(theme::panel_bg()), Pickable::IGNORE)).with_children(|p| {
                p.spawn(heading(f, name.clone(), 28.0));
                p.spawn(body(f, format!("{name} {why}.")));
            });
        });
        return;
    }
    // It hides a hand: nothing of the table is to be seen through it.
    let look = (BackgroundColor(theme::PANEL_BG_RAISED.with_alpha(1.0)), GlobalZIndex(theme::layer::ESCAPE_MENU - 1));
    commands.spawn((node, look, Button, Cover)).with_children(|p| {
        p.spawn(heading(f, format!("Pass the computer to {name}"), 34.0));
        p.spawn(body(f, format!("{name} {why}.")));
        button_with(p, f, "", Look::Main, ThatsMe, Label);
    });
}

fn label(shared: Option<Res<SharedScreen>>, here: Res<CurrentView>, mut labels: Query<&mut Text, With<Label>>) {
    let Some(shared) = shared else { return };
    if let Some((side, _)) = &shared.cover {
        let name = name(&shared, &here, *side);
        labels.iter_mut().for_each(|mut text| set_text(&mut text, format!("I'm {name}")));
    }
}

/// The one it is for is there: the client takes their seat.
fn press(
    buttons: Query<&Interaction, (Changed<Interaction>, With<ThatsMe>)>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (shared, time): (Option<ResMut<SharedScreen>>, Res<Time<Real>>),
    (mut ff, mut recap): (ResMut<FastForward>, ResMut<Recap>),
    mut here: ResMut<CurrentView>,
    mut seat: ResMut<OurSeat>,
    mut takeback: ResMut<Takeback>,
) {
    let Some(mut shared) = shared.filter(|shared| shared.cover.is_some()) else { return };
    let go = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space];
    let said = go.into_iter().any(|key| keys.just_pressed(key))
        || buttons.iter().any(|i| *i == Interaction::Pressed)
        || shared.told.is_some_and(|since| time.elapsed_secs_f64() - since >= GLANCE);
    // Nothing that is typed is for the table.
    keys.clear();
    if !said {
        return;
    }
    let Some((side, _)) = shared.cover.take() else { return };
    (shared.since, shared.told) = (None, None);
    let was = shared.shown;
    if side == was {
        return;
    }
    let now = shared.sides[side].view.take();
    shared.sides[was].view = here.0.take();
    // They have nothing to do there, or it would still be theirs.
    shared.sides[was].answered = true;
    shared.shown = side;
    (here.0, seat.0) = (now, shared.sides[side].seat);
    // Each skips what they wanted to skip. Holding priority is for the whole table.
    let skips = FastForward { manual_priority: ff.manual_priority, ..std::mem::take(&mut shared.sides[side].skips) };
    shared.sides[was].skips = std::mem::replace(&mut *ff, skips);
    let told = std::mem::take(&mut shared.sides[side].recap);
    shared.sides[was].recap = std::mem::replace(&mut *recap, told);
    takeback.points.clone_from(&shared.sides[side].undo);
    takeback.asked = None;
    // The table is laid out again, from the other side.
    takeback.heard.push(Heard::Turned);
}

/// The match is over, or left.
fn stop(mut commands: Commands, covers: Query<Entity, With<Cover>>) {
    commands.remove_resource::<SharedScreen>();
    covers.iter().for_each(|cover| commands.entity(cover).despawn());
}

pub(crate) struct SharedScreenPlugin;

impl Plugin for SharedScreenPlugin {
    fn build(&self, app: &mut App) {
        let playing = in_state(AppState::InGame);
        app.add_systems(PreUpdate, listen.before(crate::net_plugin::poll_net).run_if(playing.clone()))
            .add_systems(
                PreUpdate,
                press
                    .after(crate::net_plugin::poll_net)
                    .after(bevy::input::InputSystems)
                    .before(crate::systems::takeback::apply_rewinds)
                    .run_if(playing.clone()),
            )
            .add_systems(Update, (draw, label).chain().run_if(playing))
            .add_systems(OnExit(AppState::InGame), stop);
    }
}

/// So that the inbox and the outbox go along with it.
pub(crate) fn plug_in(world: &mut World, line: ClientChannel) {
    world.insert_resource(NetOutbox::new(line.tx));
    world.insert_resource(NetInbox(Mutex::new(line.rx)));
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use crabomination::catalog;
    use crabomination::game::types::{Attack, AttackTarget};
    use crabomination::game::{GameState, two_player_game};
    use crabomination::net::GameEventWire;
    use crabomination::server::view::project;

    use super::*;

    /// In this step of player 0's turn, it is up to `whose`.
    fn game(step: TurnStep, whose: usize) -> GameState {
        let mut g = two_player_game();
        g.step = step;
        g.priority.player_with_priority = whose;
        g
    }

    #[test]
    fn whoever_has_nothing_to_do_is_left_alone() {
        let them = |why: &str| Need::Them(why.into());
        let none = FastForward::default();
        let asked = |g: &GameState, blocked: bool| need(&project(g, 1), blocked, &none);
        let turn = game(TurnStep::PreCombatMain, 0);
        assert_eq!((need(&project(&turn, 0), false, &none), asked(&turn, false)), (them("has the turn"), Need::Nothing));

        // Something to cast, for the times when anyone would.
        let mut ready = game(TurnStep::Upkeep, 1);
        ready.add_card_to_battlefield(1, catalog::mountain());
        ready.add_card_to_hand(1, catalog::lightning_bolt());
        assert_eq!(asked(&ready, false), Need::Pass);
        ready.step = TurnStep::End;
        assert_eq!(asked(&ready, false), them("can act before the turn ends"));
        assert_eq!(asked(&game(TurnStep::End, 1), false), Need::Pass);
        // They skip that too, until it is their turn.
        let next = FastForward { next_turn: Some((1, TurnStep::PostCombatMain)), ..default() };
        assert_eq!(need(&project(&ready, 1), false, &next), Need::Pass);

        let mut fight = game(TurnStep::DeclareBlockers, 1);
        let attacker = fight.add_card_to_battlefield(0, catalog::grizzly_bears());
        fight.attacking.push(Attack { attacker, target: AttackTarget::Player(1) });
        assert_eq!(asked(&fight, false), Need::Pass, "nobody to block with");
        fight.add_card_to_battlefield(1, catalog::grizzly_bears());
        assert_eq!(asked(&fight, false), them("can block"));
        assert_eq!(need(&project(&fight, 1), false, &next), them("can block"), "the one thing nobody skips");
        assert_eq!(asked(&fight, true), Need::Pass, "it has");
    }

    /// The match's end of the two lines, and the client's.
    struct Table {
        world: World,
        lines: [(mpsc::Sender<ServerMsg>, mpsc::Receiver<ClientMsg>); 2],
        client: ClientChannel,
    }

    impl Table {
        fn new() -> Table {
            let mut world = World::new();
            world.init_resource::<CurrentView>();
            world.init_resource::<Time<Real>>();
            world.init_resource::<Takeback>();
            world.init_resource::<ButtonInput<KeyCode>>();
            world.init_resource::<FastForward>();
            world.init_resource::<Recap>();
            world.init_resource::<CardNames>();
            world.init_resource::<GameplayConfig>();
            world.insert_resource(OurSeat(0));
            let ends = [0, 1].map(|seat| {
                let ((to_client, rx), (tx, from_client)) = (mpsc::channel(), mpsc::channel());
                ((to_client, from_client), (seat, ClientChannel { tx, rx }))
            });
            let [(a, one), (b, two)] = ends;
            let client = sit(&mut world, [one, two]);
            Table { world, lines: [a, b], client }
        }

        /// The match is at `g`, for both, and `seconds` go by.
        fn at(&mut self, g: &GameState, seconds: u64) {
            for (seat, (to_client, _)) in self.lines.iter().enumerate() {
                to_client.send(ServerMsg::View(Box::new(project(g, seat)))).unwrap();
            }
            self.wait(seconds);
        }

        fn wait(&mut self, seconds: u64) {
            for _ in 0..=seconds {
                self.world.run_system_once(listen).unwrap();
                for msg in self.client.rx.try_iter() {
                    if let ServerMsg::View(view) = msg {
                        self.world.resource_mut::<CurrentView>().0 = Some(*view);
                    }
                }
                self.world.resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs(1));
            }
        }

        fn press(&mut self, key: KeyCode) {
            self.world.resource_mut::<ButtonInput<KeyCode>>().press(key);
            self.world.run_system_once(press).unwrap();
            self.world.resource_mut::<ButtonInput<KeyCode>>().release_all();
        }

        fn passes(&self, seat: usize) -> usize {
            let passes = |msg: &ClientMsg| matches!(msg, ClientMsg::SubmitAction(GameAction::PassPriority));
            self.lines[seat].1.try_iter().filter(passes).count()
        }

        fn look(&mut self) {
            self.world.run_system_once(press).unwrap();
        }

        fn cover(&self) -> Option<(usize, String)> {
            self.world.resource::<SharedScreen>().cover.clone()
        }

        fn seen(&self) -> usize {
            self.world.resource::<CurrentView>().0.as_ref().unwrap().your_seat
        }
    }

    #[test]
    fn the_screen_changes_hands_when_the_other_one_has_the_turn() {
        let mut table = Table::new();
        let pass = || ClientMsg::SubmitAction(GameAction::PassPriority);
        table.at(&game(TurnStep::PreCombatMain, 0), 3);
        assert_eq!((table.seen(), table.cover()), (0, None));
        table.client.tx.send(pass()).unwrap();
        table.wait(0);
        assert_eq!((table.passes(0), table.passes(1)), (1, 0));
        // Nothing the other one could do: it is passed for them, once.
        table.at(&game(TurnStep::PreCombatMain, 1), 3);
        assert_eq!((table.passes(0), table.passes(1), table.cover()), (0, 1, None));

        let mut theirs = game(TurnStep::PreCombatMain, 1);
        theirs.active_player_idx = 1;
        table.at(&theirs, 0);
        assert_eq!(table.cover(), None, "what was done is still to be seen");
        table.wait(2);
        assert_eq!(table.cover(), Some((1, "has the turn".into())));
        // Whoever is there now isn't at the table.
        table.client.tx.send(pass()).unwrap();
        table.press(KeyCode::KeyN);
        table.wait(1);
        assert_eq!((table.passes(0), table.passes(1), table.seen()), (0, 0, 0));
        table.press(KeyCode::Enter);
        assert_eq!((table.seen(), table.cover()), (1, None));
        assert_eq!(table.world.resource::<OurSeat>().0, 1);
        assert!(matches!(table.world.resource::<Takeback>().heard[..], [Heard::Turned]));
        // From there on the client speaks for them, and the first one is listened to.
        table.client.tx.send(pass()).unwrap();
        table.wait(3);
        assert_eq!((table.passes(0), table.passes(1), table.cover()), (0, 1, None));
    }

    /// What was done while the computer was with the other one.
    #[test]
    fn whoever_comes_is_told_of_the_others_turn() {
        let mut table = Table::new();
        let mut g = game(TurnStep::PreCombatMain, 0);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        table.world.resource_mut::<CardNames>().by_id.insert(bear, "Grizzly Bears".into());
        table.at(&g, 1);
        (g.active_player_idx, g.priority.player_with_priority) = (1, 1);
        let events = vec![
            GameEventWire::SpellCast { player: 0, card_id: bear, face: Default::default() },
            GameEventWire::TurnStarted { player: 1, turn: 2 },
        ];
        table.lines[1].0.send(ServerMsg::Update { events, view: Box::new(project(&g, 1)) }).unwrap();
        table.wait(3);
        assert!(table.world.resource::<Recap>().said().is_empty());
        table.press(KeyCode::Enter);
        assert_eq!(table.world.resource::<Recap>().said(), ["cast Grizzly Bears"]);
    }

    /// They see each other's cards anyway: nobody has to press anything.
    #[test]
    fn partners_change_seats_by_themselves() {
        let mut g = crabomination::game::multi_player_game(3);
        g.assign_teams(vec![vec![0, 1], vec![2]]).unwrap();
        (g.step, g.active_player_idx, g.priority.player_with_priority) = (TurnStep::PreCombatMain, 0, 0);
        let mut table = Table::new();
        table.at(&g, 1);
        table.look();
        assert_eq!((table.seen(), table.cover()), (0, None));
        (g.active_player_idx, g.priority.player_with_priority) = (1, 1);
        table.at(&g, 1);
        assert_eq!(table.cover(), Some((1, "has the turn".into())));
        table.look();
        assert_eq!(table.seen(), 0, "it is said first");
        // The first one is through with this turn.
        *table.world.resource_mut::<FastForward>() = FastForward { next_turn: Some((1, TurnStep::PreCombatMain)), manual_priority: true, ..default() };
        table.wait(1);
        table.look();
        assert_eq!((table.seen(), table.cover()), (1, None));
        let ff = table.world.resource::<FastForward>();
        assert!(!ff.armed() && ff.manual_priority, "the second one isn't");
        table.passes(0);
        (g.step, g.active_player_idx, g.priority.player_with_priority) = (TurnStep::PostCombatMain, 0, 0);
        table.at(&g, 3);
        assert_eq!((table.seen(), table.passes(0), table.cover()), (1, 1, None));
        // Until their next one has come.
        (g.step, g.turn_number) = (TurnStep::PreCombatMain, 3);
        table.at(&g, 3);
        assert_eq!((table.passes(0), table.cover()), (0, Some((0, "has the turn".into()))));
    }

    #[test]
    fn the_log_says_nothing_of_the_hand_on_the_screen() {
        let mut g = game(TurnStep::PreCombatMain, 0);
        let (held, laid) = (g.add_card_to_hand(0, catalog::lightning_bolt()), g.add_card_to_battlefield(0, catalog::forest()));
        let names = CardNames { by_id: [(held, "Lightning Bolt".into()), (laid, "Forest".into())].into_iter().collect() };
        let (names, cv) = for_both(&names, &project(&g, 0));
        assert_eq!((names.by_id.get(&held), names.by_id.contains_key(&laid)), (None, true));
        assert_eq!(cv.your_seat, SPECTATOR_SEAT);
    }
}
