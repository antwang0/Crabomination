//! Floating power/toughness overlay for modified or damaged battlefield
//! creatures, a loyalty badge for planeswalkers, and a defense badge for
//! Battles.
//!
//! A creature on the table has a dark strip where its card prints power and
//! toughness (`card::table_face`), and a small `P/T` text badge says them
//! there as they are now, sized with the card on screen. With whole cards on
//! the table (`GameplayConfig::whole_cards`) it is over the printed box, and
//! only where the *computed* power/toughness (after counters, auras, and
//! other layer effects) differs from that, or there is damage. Each stat is
//! coloured on its own: green above the printed value, red below, so a pump
//! reads apart from a debuff, and a +2/−1 says which half went which way.
//! Marked damage comes off the toughness shown, in red, as MTG Arena shows
//! it: a damaged 4/4 reads "4/2", the damage it can still take.
//! Planeswalkers always carry a `◆N` badge in the same corner:
//! their loyalty has no other on-card readout.
//!
//! Mechanism mirrors `game_ui::crest`'s floating life numeral: a
//! screen-space UI text node is reprojected from the card's world
//! position every frame. The badge is rendered *beneath* other UI (a
//! negative `GlobalZIndex`) so peek popups, tooltips, and modals always
//! draw on top of it. Labels are reconciled against the engine view —
//! spawned for newly-modified creatures, despawned when a creature
//! returns to base stats or leaves the battlefield.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use crabomination::card::CardId;

use crate::MainCamera;
use crate::card::{BattlefieldCard, CARD_HEIGHT, CARD_WIDTH, GameCardId};
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::InGameRoot;
use crate::colors::Tone;
use crate::systems::overlay_fit::{Fit, Rank};
use crate::theme::UiFonts;

/// Renders below default-z (0) UI so popups / tooltips / modals win.
const PT_Z: i32 = crate::theme::layer::CARD_OVERLAY;
/// Card-local centre of the printed P/T box, which the badge sits over.
/// (It hung a fixed number of pixels in from the corner, so a card seen up
/// close — the Ctrl zoom — had its badge off the box and out past the edge.)
pub(crate) const PT_BOX: Vec3 = Vec3::new(CARD_WIDTH * 0.385, -CARD_HEIGHT * 0.43, 0.0);

/// The badge's font size on a card `card_width` UI px across: about the
/// printed box's size, never smaller than a glance can read.
pub(crate) fn badge_font_size(card_width: f32) -> f32 {
    (card_width * 0.15).round().clamp(16.0, 40.0)
}

/// Screen-space P/T badge tied to a battlefield card's `CardId`.
#[derive(Component)]
pub struct PtLabel(pub CardId);

const NEUTRAL: Color = Color::srgb(0.97, 0.96, 0.91);

/// A stat's colour against its printed value: green above, red below (as
/// standard: `colors::Tone`), ivory as printed.
fn stat_tone(base: i32, now: i32) -> Color {
    match now.cmp(&base) {
        std::cmp::Ordering::Greater => Tone::Raised.color(),
        std::cmp::Ordering::Less => Tone::Lowered.color(),
        std::cmp::Ordering::Equal => NEUTRAL,
    }
}

/// A badge's text in three runs, each with its colour: power, the slash,
/// toughness. A loyalty or defense badge is all lead.
type BadgeRuns = [(String, Color); 3];

/// The P/T badge for a creature, or `None` when its card's `printed` box
/// already says it all. Damage comes off the toughness shown, in red.
fn pt_runs(
    base_power: i32,
    base_toughness: i32,
    power: i32,
    toughness: i32,
    damage: u32,
    printed: bool,
) -> Option<BadgeRuns> {
    if printed && power == base_power && toughness == base_toughness && damage == 0 {
        return None;
    }
    let left = toughness - damage as i32;
    let toughness_tone = if damage > 0 { Tone::Lowered.color() } else { stat_tone(base_toughness, toughness) };
    Some([
        (power.to_string(), stat_tone(base_power, power)),
        ("/".to_string(), NEUTRAL),
        (left.to_string(), toughness_tone),
    ])
}

/// Append a forecast without hiding the current stats. A skull is
/// authoritative even when deathtouch leaves positive toughness.
fn forecast(power: i32, left: i32, damage: i32, dies: bool, current: Option<BadgeRuns>) -> Option<BadgeRuns> {
    if !dies && damage <= 0 { return current; }
    let mut runs = current.unwrap_or_else(|| [
        (power.to_string(), NEUTRAL), ("/".into(), NEUTRAL), (left.to_string(), NEUTRAL),
    ]);
    runs[2].0.push_str(&if dies {
        " →☠".into()
    } else {
        format!(" →{}", left.saturating_sub(damage).max(0))
    });
    runs[2].1 = if dies { Tone::Lowered.color() } else { Color::srgb(1.0, 0.83, 0.40) };
    Some(runs)
}

fn lead_only(text: String) -> BadgeRuns {
    [(text, NEUTRAL), (String::new(), NEUTRAL), (String::new(), NEUTRAL)]
}

/// Reconcile P/T badges with the engine view. Runs every frame in
/// `AppState::InGame`.
#[allow(clippy::type_complexity)]
pub fn sync_pt_labels(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    cards: Query<(Entity, &GameCardId, &GlobalTransform), With<BattlefieldCard>>,
    cover_cards: crate::card::cover::CoverQuery,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    (ui_scale, gameplay): (Res<UiScale>, Res<crate::config::GameplayConfig>),
    mut labels: Query<(Entity, &PtLabel, &mut Node, &mut Text, &mut TextColor, &mut TextFont, &Children)>,
    mut spans: Query<(&mut TextSpan, &mut TextColor, &mut TextFont), Without<PtLabel>>,
) {
    // No view (e.g. between matches): clear every badge and bail.
    let Some(cv) = &view.0 else {
        for (e, ..) in &mut labels {
            commands.entity(e).despawn();
        }
        return;
    };
    let Ok((camera, cam_xform)) = camera_q.single() else { return };

    // card_id → where the card's printed P/T box is on screen and the font
    // the badge takes there. Projecting card-local points through the
    // card's `GlobalTransform` keeps it right under the flat battlefield
    // rotation and any perspective. A card with another over its box
    // (`card::cover`) is left out: its badge hides.
    let cover = crate::card::cover::CardCover::new(cam_xform, &cover_cards);
    let mut card_box: HashMap<CardId, (Vec2, f32)> = HashMap::new();
    let mut on_board: HashSet<CardId> = HashSet::new();
    for (e, gid, gtf) in &cards {
        on_board.insert(gid.0);
        if cover.hides_local(e, gtf, PT_BOX) {
            continue;
        }
        let project = |local: Vec3| {
            crate::theme::project_to_ui(camera, cam_xform, &ui_scale, gtf.transform_point(local))
        };
        let edge = |x: f32| project(Vec3::new(x, PT_BOX.y, 0.0));
        if let (Some(centre), Some(left), Some(right)) =
            (project(PT_BOX), edge(-CARD_WIDTH / 2.0), edge(CARD_WIDTH / 2.0))
        {
            card_box.insert(gid.0, (centre, badge_font_size(left.distance(right))));
        }
    }

    // Desired badges: creatures whose computed P/T differs from base or
    // that have damage marked (showing "P/T"), plus every planeswalker
    // (showing "◆loyalty"). A creature-planeswalker (Grist) prefers the
    // combat-relevant P/T.
    let mut desired: HashMap<CardId, BadgeRuns> = HashMap::new();
    for p in &cv.battlefield {
        if !on_board.contains(&p.id) {
            continue;
        }
        if p.is_creature() {
            // A face-down card is its back, which says nothing either.
            let printed = gameplay.whole_cards && !p.face_down;
            let mut runs = pt_runs(p.base_power, p.base_toughness, p.power, p.toughness, p.damage, printed);
            if let Some(cp) = &cv.combat_preview {
                let incoming = cp.damage_to_creatures.iter().find(|(id, _)| *id == p.id).map_or(0, |(_, n)| *n);
                runs = forecast(p.power, p.toughness - p.damage as i32, incoming, cp.dying_creatures.contains(&p.id), runs);
            }
            if let Some(runs) = runs {
                desired.insert(p.id, runs);
            }
            continue;
        }
        if p.card_types.contains(&crabomination::card::CardType::Planeswalker) {
            let loyalty = p
                .counters
                .iter()
                .find(|(k, _)| *k == crabomination::card::CounterType::Loyalty)
                .map(|(_, n)| *n)
                .unwrap_or(0);
            desired.insert(p.id, lead_only(format!("\u{25c6}{loyalty}")));
            continue;
        }
        // Battle cards (Sieges) carry a defense count with no other on-card
        // readout — surface it as a `\u{25c7}N` badge in the same corner,
        // the white-diamond sibling of the loyalty badge.
        if p.card_types.contains(&crabomination::card::CardType::Battle) {
            let defense = p
                .counters
                .iter()
                .find(|(k, _)| *k == crabomination::card::CounterType::Defense)
                .map(|(_, n)| *n)
                .unwrap_or(0);
            desired.insert(p.id, lead_only(format!("\u{25c7}{defense}")));
        }
    }

    // Update existing badges; despawn any whose creature is no longer
    // modified (or has left the battlefield). Text is only written when it
    // changed — a write re-shapes it.
    let mut seen: HashSet<CardId> = HashSet::new();
    for (e, label, mut node, mut text, mut color, mut font, children) in &mut labels {
        let Some(runs) = desired.get(&label.0) else {
            commands.entity(e).despawn();
            continue;
        };
        seen.insert(label.0);
        let Some(&(centre, size)) = card_box.get(&label.0) else {
            crate::theme::place_overlay(&mut node, None);
            continue;
        };
        crate::theme::place_overlay(&mut node, Some(centre));
        let size = FontSize::Px(size);
        if font.font_size != size {
            font.font_size = size;
        }
        // A badge swells when its numbers change (`theme::OverlayPulse`).
        let mut changed = false;
        if text.0 != runs[0].0 {
            text.0 = runs[0].0.clone();
            changed = true;
        }
        if color.0 != runs[0].1 {
            color.0 = runs[0].1;
        }
        for (child, (body, tone)) in children.iter().zip(&runs[1..]) {
            if let Ok((mut span, mut color, mut font)) = spans.get_mut(child) {
                if font.font_size != size {
                    font.font_size = size;
                }
                if span.0 != *body {
                    span.0 = body.clone();
                    changed = true;
                }
                if color.0 != *tone {
                    color.0 = *tone;
                }
            }
        }
        if changed {
            commands.entity(e).try_insert(crate::theme::OverlayPulse::default());
        }
    }

    // Spawn badges for newly-modified creatures / new planeswalkers.
    for (id, [lead, slash, tail]) in desired {
        if seen.contains(&id) {
            continue;
        }
        // Parked off-screen until the next frame places it.
        commands
            .spawn((
                PtLabel(id),
                crate::systems::focus::CardOverlay(id),
                Text::new(lead.0),
                ui_fonts.number(16.0),
                TextLayout::no_wrap(),
                // Each run in its stat's tone, on a dark box.
                TextColor(lead.1),
                BackgroundColor(Color::srgb(0.038, 0.055, 0.09)),
                BorderColor::all(Color::srgb(0.46, 0.50, 0.58)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(-1000.0),
                    top: Val::Px(-1000.0),
                    border: UiRect::all(Val::Px(1.0)),
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                // Centred on the printed box: left/top are its centre.
                Fit::centred(Rank::Stats),
                Pickable::IGNORE,
                GlobalZIndex(PT_Z),
                InGameRoot,
                crate::theme::OverlayPulse::default(),
            ))
            .with_children(|badge| {
                for (body, tone) in [slash, tail] {
                    badge.spawn((TextSpan::new(body), ui_fonts.number(16.0), TextColor(tone)));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(runs: &BadgeRuns) -> (Color, Color) {
        (runs[0].1, runs[2].1)
    }

    #[test]
    fn each_stat_is_toned_against_its_printed_value() {
        let text = |r: &BadgeRuns| r.iter().map(|(s, _)| s.as_str()).collect::<String>();
        let pumped = pt_runs(2, 2, 3, 3, 0, true).unwrap();
        assert_eq!((text(&pumped).as_str(), tones(&pumped)), ("3/3", (Tone::Raised.color(), Tone::Raised.color())));
        let shrunk = pt_runs(2, 2, 1, 1, 0, true).unwrap();
        assert_eq!(tones(&shrunk), (Tone::Lowered.color(), Tone::Lowered.color()));
        // A swap says which half went which way.
        assert_eq!(tones(&pt_runs(2, 2, 3, 1, 0, true).unwrap()), (Tone::Raised.color(), Tone::Lowered.color()));
        assert_eq!(tones(&pt_runs(2, 2, 4, 2, 0, true).unwrap()), (Tone::Raised.color(), NEUTRAL));
        // As printed and unhurt: the card's own box says it.
        assert!(pt_runs(2, 2, 2, 2, 0, true).is_none());
        // A card shown by its art has none.
        let plain = pt_runs(2, 2, 2, 2, 0, false).unwrap();
        assert_eq!((text(&plain).as_str(), tones(&plain)), ("2/2", (NEUTRAL, NEUTRAL)));
    }

    #[test]
    fn forecast_distinguishes_survival_and_deathtouch() {
        assert!(forecast(3, 3, 0, false, None).is_none());
        assert_eq!(forecast(3, 3, 2, false, None).unwrap()[2].0, "3 →1");
        assert_eq!(forecast(3, 3, 1, true, None).unwrap()[2].0, "3 →☠");
    }

    #[test]
    fn damage_comes_off_the_toughness_shown_in_red() {
        let hurt = pt_runs(4, 4, 4, 4, 2, true).unwrap();
        assert_eq!(format!("{}{}{}", hurt[0].0, hurt[1].0, hurt[2].0), "4/2");
        assert_eq!(tones(&hurt), (NEUTRAL, Tone::Lowered.color()));
        // Pumped and hurt: the power still reads the pump.
        let both = pt_runs(3, 3, 5, 5, 1, true).unwrap();
        assert_eq!(both[2].0, "4");
        assert_eq!(tones(&both), (Tone::Raised.color(), Tone::Lowered.color()));
    }
}
