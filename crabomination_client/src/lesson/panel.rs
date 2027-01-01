//! The coach on screen: the panel that says what to do, in the game log's
//! place, and a frame that closes in on the card or button it means.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use super::coach::{Ask, Topic};
use super::{Kind, Lesson};
use crate::card::{BattlefieldCard, CARD_HEIGHT, CARD_WIDTH, CommandZoneCard, GameCardId, HandCard, StackCard};
use crate::keybinds::{Action, Keybinds};
use crate::systems::animate::ReducedMotion;
use crate::systems::game_ui::{
    AttackAllButton, EndTurnButton, InGameRoot, PassPriorityButton, PlayerHudPanel,
};
use crate::systems::modal_keys::StartHere;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self as ui, body, button, column, text, Look};

/// The coach's panel, under the opponents' (`position_log_below_opponents`).
#[derive(Component)]
pub struct LessonPanel;

/// On the panel while it waits for its Next: Space and Enter press that
/// (`modal_keys`).
#[derive(Component)]
pub struct WaitsForNext;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum LessonButton {
    Next,
    /// Play on alone.
    NoTips,
}

pub fn press_panel(
    buttons: Query<(&Interaction, &LessonButton), Changed<Interaction>>,
    mut lesson: ResMut<Lesson>,
) {
    let Some((_, pressed)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    let Some(run) = lesson.0.as_mut() else { return };
    match pressed {
        LessonButton::Next => run.done.extend(run.now.take().map(|said| said.key)),
        LessonButton::NoTips => run.tips = false,
    }
}

pub fn sync_panel(
    mut commands: Commands,
    lesson: Res<Lesson>,
    fonts: Res<UiFonts>,
    binds: Res<Keybinds>,
    panel: Query<Entity, With<LessonPanel>>,
) {
    if !lesson.is_changed() {
        return;
    }
    let Some(said) = lesson.advice().filter(|said| said.ask != Ask::Over) else {
        for e in &panel {
            commands.entity(e).despawn();
        }
        return;
    };
    let root = panel.iter().next().unwrap_or_else(|| {
        let look = (
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(120.0),
                right: Val::Px(10.0),
                width: Val::Px(280.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..column(8.0)
            },
            BackgroundColor(theme::panel_bg()),
            BorderColor::all(theme::ACCENT_GOLD.with_alpha(0.6)),
        );
        commands.spawn((look, LessonPanel, InGameRoot)).id()
    });
    let f = &*fonts;
    let kind = lesson.kind().unwrap_or_default();
    let learned = |topic: &Topic| lesson.0.as_ref().is_some_and(|run| run.learned.contains(topic));
    let mut root = commands.entity(root);
    root.despawn_related::<Children>();
    if said.ask == Ask::Next {
        root.insert(WaitsForNext);
    } else {
        root.remove::<WaitsForNext>();
    }
    root.with_children(|p| {
        p.spawn(Node { column_gap: Val::Px(4.0), ..default() }).with_children(|bar| {
            for topic in Topic::of(kind) {
                let color = if learned(topic) { theme::ACCENT_GOLD } else { theme::BUTTON_NEUTRAL_BG };
                bar.spawn((
                    Node {
                        height: Val::Px(4.0),
                        flex_grow: 1.0,
                        border_radius: BorderRadius::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(color),
                ));
            }
        });
        let title_color = if said.ask == Ask::Wait { theme::text_secondary() } else { theme::ACCENT_GOLD };
        p.spawn((Text::new(said.title.as_str()), f.title(17.0), TextColor(title_color), Pickable::IGNORE));
        for part in said.text.split("\n\n") {
            p.spawn(body(f, part));
        }
        let row = Node {
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(4.0),
            margin: UiRect::top(Val::Px(4.0)),
            ..ui::row(8.0)
        };
        p.spawn(row).with_children(|r| {
            if said.ask == Ask::Next {
                let label = format!("Next{}", binds.tag(Action::Pass));
                button(r, f, label, Look::Primary, (LessonButton::Next, StartHere));
            }
            ui::with_node(button(r, f, "Play on without tips", Look::Faint, LessonButton::NoTips), |mut n| {
                // Its words start where the others do.
                n.margin.left = Val::Px(-10.0);
            });
        });
    });
}

// ── Pointing ─────────────────────────────────────────────────────────────────

/// The frame around what the coach means.
#[derive(Component)]
pub struct Pointer;

/// What the frame is around, and since when.
#[derive(Default)]
pub struct Pointing {
    at: Option<Ask>,
    since: f32,
}

/// The frame closes in on its place, and does it again now and then for
/// someone who has looked elsewhere. It holds still in between: a frame that
/// always moved would keep the table drawing at full rate (`frame_pacing`).
const CLOSE_SECS: f32 = 0.45;
const AGAIN_SECS: f32 = 6.0;
const CLOSE_FROM: f32 = 40.0;
const GAP: f32 = 5.0;

/// Where on screen a card, a button or a player is.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Places<'w, 's> {
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<crate::MainCamera>>,
    scale: Res<'w, UiScale>,
    cards: Query<
        'w,
        's,
        (&'static GameCardId, &'static GlobalTransform),
        Or<(With<HandCard>, With<BattlefieldCard>, With<StackCard>, With<CommandZoneCard>)>,
    >,
    pass: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<PassPriorityButton>>,
    attack: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<AttackAllButton>>,
    end_turn: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<EndTurnButton>>,
    players: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform, &'static PlayerHudPanel)>,
}

impl Places<'_, '_> {
    fn of(&self, ask: Ask) -> Option<Rect> {
        let node = match ask {
            Ask::Card(id) => {
                let (camera, seen_from) = self.camera.single().ok()?;
                let (_, card) = self.cards.iter().find(|(card, _)| card.0 == id)?;
                let (w, h) = (CARD_WIDTH * 0.5, CARD_HEIGHT * 0.5);
                let mut around: Option<Rect> = None;
                for (x, y) in [(-w, -h), (w, -h), (w, h), (-w, h)] {
                    let corner = card.transform_point(Vec3::new(x, y, 0.0));
                    let at = theme::project_to_ui(camera, seen_from, &self.scale, corner)?;
                    around = Some(around.map_or(Rect::from_corners(at, at), |r| r.union_point(at)));
                }
                return around;
            }
            Ask::Player(seat) => {
                let (node, at, _) = self.players.iter().find(|(.., panel)| panel.seat == seat)?;
                Ok((node, at))
            }
            Ask::Pass => self.pass.single(),
            Ask::Attack => self.attack.single(),
            Ask::EndTurn => self.end_turn.single(),
            Ask::Next | Ask::Answer | Ask::Wait | Ask::Over => return None,
        };
        let (node, at) = node.ok()?;
        let to_ui = node.inverse_scale_factor();
        (!node.is_empty()).then(|| Rect::from_center_size(at.translation * to_ui, node.size() * to_ui))
    }
}

pub fn point_at_it(
    mut commands: Commands,
    time: Res<Time>,
    lesson: Res<Lesson>,
    places: Places,
    still: Res<ReducedMotion>,
    mut pointing: Local<Pointing>,
    mut frame: Query<(&mut Node, &mut BorderColor), With<Pointer>>,
) {
    let ask = lesson.advice().map(|said| said.ask);
    if pointing.at != ask {
        *pointing = Pointing { at: ask, since: time.elapsed_secs() };
    }
    let around = ask.and_then(|ask| places.of(ask));
    let Ok((mut node, mut color)) = frame.single_mut() else {
        if around.is_some() {
            commands.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    display: Display::None,
                    border: UiRect::all(Val::Px(4.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BorderColor::all(theme::ACCENT_GOLD),
                Outline::new(Val::Px(3.0), Val::ZERO, theme::ACCENT_GOLD.with_alpha(0.3)),
                GlobalZIndex(theme::layer::HUD + 1),
                Pickable::IGNORE,
                Pointer,
                InGameRoot,
            ));
        }
        return;
    };
    let Some(around) = around else { return theme::place_overlay(&mut node, None) };
    let into = ((time.elapsed_secs() - pointing.since) % AGAIN_SECS / CLOSE_SECS).min(1.0);
    let into = if still.0 { 1.0 } else { 1.0 - (1.0 - into).powi(3) };
    let around = around.inflate(GAP + CLOSE_FROM * (1.0 - into));
    // Whole pixels: a card breathing by less doesn't lay the frame out again.
    let (min, size) = (around.min.round(), around.size().round());
    let (width, height) = (Val::Px(size.x), Val::Px(size.y));
    if node.width != width || node.height != height {
        (node.width, node.height) = (width, height);
    }
    theme::place_overlay(&mut node, Some(min));
    let now = BorderColor::all(theme::ACCENT_GOLD.with_alpha(0.25 + 0.75 * into));
    if *color != now {
        *color = now;
    }
}

// ── The end ──────────────────────────────────────────────────────────────────

/// What the end screen says after a lesson.
pub fn afterword(p: &mut ChildSpawnerCommands, f: &UiFonts, binds: &Keybinds, kind: Kind, won: bool) {
    let key = |action| binds.label(action);
    let opening = match kind {
        _ if !won => "It happens to everyone. Rematch deals the same cards again.",
        Kind::First => "That is the whole game: lands, creatures, spells, and an attack at the right time.",
        Kind::Answers => "Mana you keep is a question the other player has to live with, even when you hold nothing.",
        Kind::Combat => "Most fights are won by whoever thought about the blocks before they attacked.",
        Kind::Commander => "All three beaten: a good commander, a little patience, and nobody left to block.",
    };
    let more: Vec<(&str, String)> = match kind {
        Kind::First => vec![
            ("Stuck?", format!("Hint{} shows what the computer would do in your place.", binds.tag(Action::Hint))),
            ("Wrong click?", format!("Undo{} takes back your last move.", binds.tag(Action::TakeBack))),
            (if binds.fingers() { "All it can do" } else { "All the keys" }, binds.on_this(format!("{} lists them. Right-click a card for its other uses.", key(Action::ToggleHelp)))),
            (
                "Other games",
                "They begin by asking if you keep your seven cards. Three lands among them, give or take one, is good."
                    .into(),
            ),
        ],
        Kind::Answers => vec![
            ("The stack", "What was cast last happens first. Nothing happens until everybody has passed.".into()),
            ("Stops", "In other games the game stops for you whenever you could answer something.".into()),
            ("Bluff", "Lands left upright say that you may have an answer, whether you do or not.".into()),
        ],
        Kind::Combat => vec![
            ("Before blocks", "To get past the blockers: flying, or taking one out of the way.".into()),
            ("After blocks", "To win a fight, once nobody can change who fights whom.".into()),
            ("Two on one", "The attacker's player chooses how its damage is dealt out among the blockers.".into()),
        ],
        Kind::Commander => vec![
            ("Decks", "100 cards with the commander, all different but for basic lands, and in its colors.".into()),
            ("Its price", "2 more for each time it was cast from the command zone.".into()),
            ("21", "That much damage in combat from one commander beats a player, whatever their life.".into()),
            ("Table talk", "With three others, who is ahead matters. The strongest makes everyone's list.".into()),
        ],
    };
    p.spawn(Node { width: Val::Px(560.0), ..column(10.0) }).with_children(|list| {
        list.spawn(body(f, opening));
        for (what, line) in more {
            list.spawn(Node { column_gap: Val::Px(12.0), ..default() }).with_children(|r| {
                r.spawn((text(f, what, 14.0, theme::ACCENT_BLUE), Node { width: Val::Px(110.0), flex_shrink: 0.0, ..default() }));
                r.spawn((body(f, line), Node { flex_basis: Val::Px(0.0), flex_grow: 1.0, ..default() }));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lesson::coach::Advice;
    use crate::systems::modal_keys::ModalRoots;
    use bevy::ecs::schedule::SingleThreadedExecutor;

    fn app() -> App {
        let mut app = App::new();
        app.edit_schedule(Update, |s| {
            s.set_executor(SingleThreadedExecutor::new());
        });
        app.insert_resource(Lesson::begin(Kind::First))
            .insert_resource(UiFonts::default())
            .init_resource::<Keybinds>()
            .add_systems(Update, (press_panel, sync_panel).chain());
        app
    }

    fn say(app: &mut App, ask: Ask) {
        let said = Advice { key: "key", title: "Title".into(), text: "One.\n\nTwo.".into(), ask };
        app.world_mut().resource_mut::<Lesson>().0.as_mut().expect("a run").now = Some(said);
        app.update();
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
    }

    fn press(app: &mut App, which: LessonButton) {
        let mut buttons = app.world_mut().query::<(Entity, &LessonButton)>();
        let (button, _) = buttons.iter(app.world()).find(|(_, b)| **b == which).expect("the button");
        app.world_mut().entity_mut(button).insert(Interaction::Pressed);
        app.update();
    }

    /// One panel at a time, with a Next, and the keys for it, only where
    /// there is nothing else to do; and none once it is over or unwanted.
    #[test]
    fn the_panel_follows_the_coach() {
        let mut app = app();
        say(&mut app, Ask::Next);
        let shown = texts(&mut app);
        for line in ["Title", "One.", "Two.", "Next (Space)", "Play on without tips"] {
            assert!(shown.iter().any(|t| t == line), "{line} in {shown:?}");
        }
        assert_eq!(app.world_mut().query_filtered::<(), ModalRoots>().iter(app.world()).count(), 1);
        press(&mut app, LessonButton::Next);
        assert!(app.world().resource::<Lesson>().0.as_ref().expect("a run").done.contains("key"));

        say(&mut app, Ask::Pass);
        assert_eq!(app.world_mut().query::<&LessonPanel>().iter(app.world()).count(), 1);
        assert!(!texts(&mut app).iter().any(|t| t.starts_with("Next")));
        assert_eq!(app.world_mut().query_filtered::<(), ModalRoots>().iter(app.world()).count(), 0);

        say(&mut app, Ask::Over);
        assert!(texts(&mut app).is_empty());
        say(&mut app, Ask::Pass);
        press(&mut app, LessonButton::NoTips);
        assert!(texts(&mut app).is_empty());
        let lesson = app.world().resource::<Lesson>();
        assert!(lesson.is_on() && !lesson.is_coaching());
    }

    /// The last words name the keys as they are bound.
    #[test]
    fn the_afterword_names_the_keys() {
        let mut app = app();
        app.world_mut().resource_mut::<Keybinds>().set(Action::Hint, KeyCode::KeyZ);
        app.world_mut().resource_scope(|world, fonts: Mut<UiFonts>| {
            world.resource_scope(|world, binds: Mut<Keybinds>| {
                world.commands().spawn(Node::default()).with_children(|p| afterword(p, &fonts, &binds, Kind::First, true));
            });
        });
        app.world_mut().flush();
        assert!(texts(&mut app).iter().any(|t| t.starts_with("Hint (Z)")), "{:?}", texts(&mut app));
    }
}
