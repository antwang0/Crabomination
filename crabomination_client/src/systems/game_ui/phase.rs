//! The strip of the turn's steps under the turn line (with the rail under
//! them that fills as the turn goes on; the stop settings are
//! `systems::phase_bar`'s) and the banner that names each new step.

use super::*;

/// The turn's steps in order, and what each is called.
pub(crate) const PHASE_CHART_STEPS: &[(TurnStep, &str)] = &[
    (TurnStep::Untap, "Untap"),
    (TurnStep::Upkeep, "Upkeep"),
    (TurnStep::Draw, "Draw"),
    (TurnStep::PreCombatMain, "Main 1"),
    (TurnStep::BeginCombat, "Begin Combat"),
    (TurnStep::DeclareAttackers, "Attackers"),
    (TurnStep::DeclareBlockers, "Blockers"),
    (TurnStep::CombatDamage, "Damage"),
    (TurnStep::EndCombat, "End Combat"),
    (TurnStep::PostCombatMain, "Main 2"),
    (TurnStep::End, "End"),
    (TurnStep::Cleanup, "Cleanup"),
];

/// The step as the turn line names it: its label, or its own name for
/// first-strike damage, which the strip has no place for.
pub(crate) fn step_name(step: TurnStep) -> &'static str {
    match step {
        TurnStep::FirstStrikeDamage => "First-Strike Damage",
        step => step_short_label(step),
    }
}

pub(super) fn step_short_label(step: TurnStep) -> &'static str {
    PHASE_CHART_STEPS
        .iter()
        .find(|(s, _)| *s == step)
        .map(|(_, l)| *l)
        .unwrap_or("")
}

/// The strip: the steps a player can do something in, by phase, in words
/// short enough to stand side by side. In untap and cleanup nobody gets to,
/// and they are over at once.
const STRIP: [&[(TurnStep, &str)]; 5] = [
    &[(TurnStep::Upkeep, "Upkeep"), (TurnStep::Draw, "Draw")],
    &[(TurnStep::PreCombatMain, "Main 1")],
    &[
        (TurnStep::BeginCombat, "Begin"),
        (TurnStep::DeclareAttackers, "Attack"),
        (TurnStep::DeclareBlockers, "Block"),
        (TurnStep::CombatDamage, "Damage"),
        (TurnStep::EndCombat, "End"),
    ],
    &[(TurnStep::PostCombatMain, "Main 2")],
    &[(TurnStep::End, "End")],
];

/// Lay out the strip. Each step is a button (`phase_bar`), with a mark over
/// its word for a stop and its piece of the rail under it.
pub(super) fn spawn_step_strip(p: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    let bar = |height: f32| Node {
        height: Val::Px(height),
        align_self: AlignSelf::Stretch,
        border_radius: BorderRadius::all(Val::Px(height / 2.0)),
        ..default()
    };
    p.spawn(Node { column_gap: Val::Px(7.0), ..default() }).with_children(|strip| {
        for phase in STRIP {
            strip.spawn(Node { column_gap: Val::Px(2.0), ..default() }).with_children(|group| {
                for &(step, word) in phase {
                    group
                        .spawn((
                            crate::ui_button::Button,
                            Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                padding: UiRect::new(Val::Px(4.0), Val::Px(4.0), Val::Px(1.0), Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            PhaseStepLabel(step),
                            crate::systems::hover_tip::HoverTip::new(""),
                        ))
                        .with_children(|b| {
                            b.spawn((bar(2.0), BackgroundColor(Color::NONE), PhaseBar::Stop, Pickable::IGNORE));
                            b.spawn((
                                Text::new(word),
                                TextLayout::no_wrap(),
                                fonts.tf(12.0),
                                TextColor(theme::text_muted()),
                                Pickable::IGNORE,
                            ));
                            b.spawn((bar(3.0), BackgroundColor(PHASE_RAIL_AHEAD), PhaseBar::Rail, Pickable::IGNORE));
                        });
                }
            });
        }
    });
}

/// The two bars of a step in the strip.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum PhaseBar {
    /// Over the word: the game stops here, or is passing until here.
    Stop,
    /// Under it: how far the turn has come.
    Rail,
}

/// The rail's colour for a step the turn has yet to reach.
pub(super) const PHASE_RAIL_AHEAD: Color = Color::srgba(1.0, 1.0, 1.0, 0.10);

/// Where a step stands in the turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StepProgress {
    Done,
    Current,
    Ahead,
}

/// Where `row` stands when the turn is at `current`. First-strike damage
/// has no place of its own: the turn is at damage.
fn step_progress(row: TurnStep, current: TurnStep) -> StepProgress {
    let at = |step: TurnStep| {
        let step = if step == TurnStep::FirstStrikeDamage { TurnStep::CombatDamage } else { step };
        PHASE_CHART_STEPS.iter().position(|(s, _)| *s == step)
    };
    match (at(row), at(current)) {
        (Some(r), Some(c)) if r < c => StepProgress::Done,
        (Some(r), Some(c)) if r == c => StepProgress::Current,
        _ => StepProgress::Ahead,
    }
}

#[allow(clippy::type_complexity)]
pub fn update_phase_chart(
    view: Res<CurrentView>,
    stops: Option<Res<crate::systems::phase_bar::StopConfig>>,
    ff: Option<Res<FastForward>>,
    binds: Res<crate::keybinds::Keybinds>,
    mut steps: Query<
        (&PhaseStepLabel, &Children, &mut BackgroundColor, &mut crate::systems::hover_tip::HoverTip),
        Without<PhaseBar>,
    >,
    mut bars: Query<(&PhaseBar, &mut BackgroundColor)>,
    mut words: Query<&mut TextColor>,
) {
    use crate::systems::phase_bar::StopMode;
    let Some(cv) = &view.0 else { return };
    let my_turn = cv.has_turn(cv.your_seat);
    // Someone watching has no priority to stop with, whatever is configured.
    let watching = crate::systems::watching::is_watching(cv);
    let stops = stops.filter(|_| !watching);
    let pass_target = ff.as_ref().and_then(|f| f.pass_until);
    // The turn's progress runs along the rail in the colour of the seat whose
    // turn it is — the viewer's own on their turn, an opponent's on theirs —
    // and the current step is lit in it.
    let turn_colour = table_awareness::seat_color(cv.active_player);
    for (step, children, mut bg, mut tip) in &mut steps {
        let progress = step_progress(step.0, cv.step);
        let mode = stops.as_ref().map(|s| s.mode(my_turn, step.0)).unwrap_or_default();
        let target = pass_target == Some(step.0);
        // Every write in this system is compared first: it runs every frame.
        bg.set_if_neq(BackgroundColor(match progress {
            StepProgress::Current => turn_colour.with_alpha(0.38),
            _ => Color::NONE,
        }));
        let says = if watching { step_short_label(step.0).to_string() } else { binds.on_this(step_tip(step.0, my_turn, mode, target)) };
        if tip.0 != says {
            tip.0 = says;
        }
        for child in children.iter() {
            if let Ok((bar, mut color)) = bars.get_mut(child) {
                color.set_if_neq(BackgroundColor(match (bar, progress) {
                    (PhaseBar::Stop, _) if target => theme::ACCENT_BLUE,
                    (PhaseBar::Stop, _) if mode == StopMode::Always => theme::ACCENT_ORANGE,
                    (PhaseBar::Stop, _) => Color::NONE,
                    (PhaseBar::Rail, StepProgress::Done) => turn_colour.with_alpha(0.55),
                    (PhaseBar::Rail, StepProgress::Current) => turn_colour.lighter(0.15),
                    (PhaseBar::Rail, StepProgress::Ahead) => PHASE_RAIL_AHEAD,
                }));
            }
            if let Ok(mut color) = words.get_mut(child) {
                color.set_if_neq(TextColor(match (progress, mode) {
                    (StepProgress::Current, _) => theme::ACCENT_YELLOW,
                    (_, StopMode::Always) => theme::ACCENT_ORANGE,
                    (_, StopMode::Skip) => theme::text_muted().with_alpha(0.35),
                    // Steps the turn has passed recede.
                    (StepProgress::Done, _) => theme::text_muted().with_alpha(0.65),
                    (StepProgress::Ahead, _) => theme::text_secondary(),
                }));
            }
        }
    }
}

/// What a step's tip says: its name, whether the game stops there, and what
/// the clicks do.
fn step_tip(step: TurnStep, my_turn: bool, mode: crate::systems::phase_bar::StopMode, target: bool) -> String {
    use crate::systems::phase_bar::StopMode;
    let whose = if my_turn { "your turns" } else { "opponents' turns" };
    let (now, click) = match mode {
        StopMode::Auto => ("stops when you can do something", "always stop"),
        StopMode::Always => ("always stops", "never stop"),
        StopMode::Skip => ("never stops", "stop when you can do something"),
    };
    let until = if target { "Passing until here; right-click to call it off." } else { "Right-click: pass until here." };
    format!("{} on {whose}: {now}. Click: {click}. {until}", step_short_label(step))
}

// ── Phase banner ──────────────────────────────────────────────────────────────

/// Remembers the last turn/step the banner system reacted to, so it only
/// flashes a banner on a genuine transition (not every view refresh).
#[derive(Resource, Default)]
pub struct PhaseBannerTracker {
    last_turn: u32,
    last_step: Option<TurnStep>,
    /// `false` until the first view is observed — priming the tracker on
    /// that first view avoids flashing a banner for whatever state the
    /// client happens to connect into (e.g. mid-mulligan).
    primed: bool,
}

/// A transient, fading center-screen banner ("Your Turn", "Combat", …).
/// `animate_phase_banner` counts `remaining` down and fades the text,
/// despawning at zero.
#[derive(Component)]
pub struct PhaseBanner {
    remaining: f32,
    total: f32,
}

const PHASE_BANNER_SECS: f32 = 1.5;

/// Peak opacity of the dark chip behind a phase banner. Faded in step with the
/// text by `animate_phase_banner`, so the chip never lingers after the text.
const PHASE_BANNER_BG_ALPHA: f32 = 0.66;

/// Flash a banner on milestone transitions: the start of a turn ("Your
/// Turn" / "<name>'s Turn") and entry into combat ("Combat"). Deliberately
/// not every step — a banner per step would be noise.
pub fn trigger_phase_banner(
    mut commands: Commands,
    view: Res<CurrentView>,
    mut tracker: ResMut<PhaseBannerTracker>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<PhaseBanner>>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    if cv.game_over.is_some() {
        return;
    }

    let prev_step = tracker.last_step;
    let prev_turn = tracker.last_turn;
    let was_primed = tracker.primed;
    tracker.last_turn = cv.turn;
    tracker.last_step = Some(cv.step);
    tracker.primed = true;
    if !was_primed {
        return;
    }

    let banner: Option<(String, Color)> = if cv.turn != prev_turn {
        Some(if cv.has_turn(cv.your_seat) {
            ("Your Turn".to_string(), theme::ACCENT_GOLD)
        } else {
            // Red is for an opponent's; to someone watching each turn is just
            // that seat's.
            let watching = crate::systems::watching::is_watching(cv);
            let color = if watching { table_awareness::seat_color(cv.active_player) } else { theme::text_danger() };
            (format!("{}'s Turn", player_name(cv, cv.active_player)), color)
        })
    } else if prev_step != Some(cv.step) && cv.step == TurnStep::DeclareAttackers {
        Some(("Combat".to_string(), theme::ACCENT_ORANGE))
    } else {
        None
    };

    let Some((text, color)) = banner else { return };
    // Replace any in-flight banner so rapid transitions don't stack.
    for e in &existing {
        commands.entity(e).despawn();
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            InGameRoot,
            PhaseBanner { remaining: PHASE_BANNER_SECS, total: PHASE_BANNER_SECS },
            crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Step, rest: 150.0 },
        ))
        .with_children(|p| {
            p.spawn((
                // Padded, semi-transparent chip behind the text so the big
                // coloured banner reads against the busy 3-D board. Its alpha
                // is faded in step with the text by `animate_phase_banner`.
                Node {
                    padding: UiRect::axes(Val::Px(24.0), Val::Px(10.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.04, 0.07, PHASE_BANNER_BG_ALPHA)),
                Text::new(text),
                ui_fonts.title(46.0),
                TextColor(color),
                Pickable::IGNORE,
            ));
        });
}

/// Count the banner down and fade its text (and chip background) out over the
/// last ~40% of its life; despawn when elapsed.
pub fn animate_phase_banner(
    mut commands: Commands,
    time: Res<Time>,
    mut banners: Query<(Entity, &mut PhaseBanner, &Children)>,
    mut texts: Query<&mut TextColor>,
    mut backgrounds: Query<&mut BackgroundColor>,
) {
    for (entity, mut banner, children) in &mut banners {
        banner.remaining -= crate::systems::animate::anim_dt(&time);
        if banner.remaining <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let frac = (banner.remaining / banner.total).clamp(0.0, 1.0);
        // Hold full opacity, then ease out over the final 40%.
        let alpha = (frac / 0.4).min(1.0);
        for child in children.iter() {
            if let Ok(mut tc) = texts.get_mut(child) {
                let c = tc.0.to_srgba();
                tc.0 = Color::srgba(c.red, c.green, c.blue, alpha);
            }
            // The chip background and text live on the same child entity;
            // scale its alpha off the same curve (from the fixed peak so the
            // per-frame rewrite stays idempotent).
            if let Ok(mut bg) = backgrounds.get_mut(child) {
                let c = bg.0.to_srgba();
                bg.0 = Color::srgba(c.red, c.green, c.blue, PHASE_BANNER_BG_ALPHA * alpha);
            }
        }
    }
}

#[cfg(test)]
mod phase_chart_tests {
    use super::*;

    #[test]
    fn the_rail_fills_through_the_turn() {
        use StepProgress::*;
        let at_blocks: Vec<_> = PHASE_CHART_STEPS.iter().map(|(s, _)| step_progress(*s, TurnStep::DeclareBlockers)).collect();
        assert_eq!(&at_blocks[..7], &[Done, Done, Done, Done, Done, Done, Current]);
        assert!(at_blocks[7..].iter().all(|p| *p == Ahead));
        // First-strike damage lights the damage row, the blockers done.
        assert_eq!(step_progress(TurnStep::CombatDamage, TurnStep::FirstStrikeDamage), Current);
        assert_eq!(step_progress(TurnStep::DeclareBlockers, TurnStep::FirstStrikeDamage), Done);
    }
}
