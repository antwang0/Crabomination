//! The drafting screen: the pack, as large as it fits, and beside it what has
//! been picked, with its colors and its curve.

use bevy::ui::{BackgroundGradient, ColorStop, LinearGradient};

use super::*;
use crate::deck_tile::CardArt;
use crate::mana_text::{ManaText, mana_text};
use crate::systems::ui::HOVER_PREVIEW_WIDTH;
use crate::systems::ui_card_hover::{LargeAlready, PreviewAnchor};
use crate::ui_kit::{column, count, note, row, text};

/// A card never gets narrower than one can still tell, nor so wide that the
/// last one fills the screen.
const CARD_W_MIN: f32 = 104.0;
const CARD_W_MAX: f32 = 320.0;
/// Between the cards of the pack.
pub(super) const GAP: f32 = 10.0;
/// Around the pack. The left has room for the scroll bar, if it needs one.
const PAD: f32 = 12.0;
/// As high as it is: the header.
const HEADER_H: f32 = 46.0;
/// The header's height and the pack's margins.
const CHROME_H: f32 = HEADER_H + 2.0 * PAD;
/// The width of the picks beside the pack.
pub(crate) const SIDE_W: f32 = 286.0;
/// In a window as wide as this, the header at a table with friends has room for
/// whom it waits for. Narrower, that is above the picks.
pub(super) const ROOMY: f32 = 1480.0;

/// The widest that `n` cards can be, all of them in sight in `room`: in as many
/// columns as make them widest.
pub(crate) fn card_width(room: Vec2, n: usize) -> f32 {
    let fit = |across: usize| {
        let (across, down) = (across as f32, n.div_ceil(across) as f32);
        let wide = (room.x - (across - 1.0) * GAP) / across;
        let high = (room.y - (down - 1.0) * GAP) / down;
        wide.min(high / CARD_ASPECT_H_OVER_W).floor()
    };
    (1..=n).map(fit).fold(CARD_W_MIN, f32::max).min(CARD_W_MAX)
}

/// The room for the pack in a window of this size, in UI pixels.
pub(super) fn pack_room(window: Vec2) -> Vec2 {
    window - Vec2::new(SIDE_W + 2.0 * PAD, CHROME_H)
}

pub(super) fn spawn_drafting_screen(
    commands: &mut Commands,
    assets: &AssetServer,
    f: &UiFonts,
    session: &DraftSession,
    window: Vec2,
    scrolled: Vec2,
) {
    let root = spawn_root(commands);
    let roomy = session.table.is_none() || window.x >= ROOMY;
    commands.entity(root).with_children(|root| {
        header(root, f, session, roomy);
        spawn_draft_matters_bar(root, f, session);
        root.spawn(Node { flex_grow: 1.0, min_height: Val::ZERO, width: Val::Percent(100.0), ..default() }).with_children(|body| {
            // It can be pressed: the wheel gets to a `ScrollArea` by that.
            body.spawn((
                Node { flex_grow: 1.0, min_width: Val::ZERO, overflow: Overflow::scroll_y(), ..default() },
                bevy::ui_widgets::ScrollArea,
            ))
            .with_children(|body| spawn_pack_grid(body, assets, f, session, window));
            picks_panel(body, f, session, roomy, scrolled);
        });
    });
}

/// What to do next, or whom we wait for.
pub(super) fn next(p: &mut ChildSpawnerCommands, f: &UiFonts, session: &DraftSession, layout: TextLayout) {
    let taking = session.table.and_then(|table| table.taking);
    let hint = match taking {
        _ if session.also_pending.is_some() => "Click one of them again to take both",
        _ if session.at_once() == 2 && session.pending_pick.is_some() => "And another one: you take two at a time",
        _ if session.pending_pick.is_some() => "Click it again to pick it",
        Some(_) if session.at_once() == 2 => "Until everyone has picked, you can still take two others",
        Some(_) => "Until everyone has picked, you can still take another card",
        None => "",
    };
    if !hint.is_empty() {
        p.spawn((text(f, hint, 13.0, theme::ACCENT_YELLOW), layout));
    }
    if session.table.is_some() {
        p.spawn((text(f, "", 13.0, theme::TEXT_PRIMARY), layout, TableLine));
    }
}

/// Where the draft is at and, if it is `roomy`, whom it waits for; how the pack
/// is shown; the way out.
pub(super) fn header(root: &mut ChildSpawnerCommands, f: &UiFonts, session: &DraftSession, roomy: bool) {
    let node = Node {
        width: Val::Percent(100.0),
        height: Val::Px(HEADER_H),
        flex_shrink: 0.0,
        padding: UiRect::axes(Val::Px(14.0), Val::ZERO),
        justify_content: JustifyContent::SpaceBetween,
        ..row(16.0)
    };
    root.spawn((node, BackgroundColor(theme::PANEL_BG_RAISED), Pickable::IGNORE)).with_children(|h| {
        h.spawn((Node { min_width: Val::ZERO, overflow: Overflow::clip(), ..row(16.0) }, Pickable::IGNORE)).with_children(|r| {
            let title = if session.turns.is_some() || session.user_pack().is_empty() {
                session.plan.title()
            } else {
                format!("Pack {}/{PACKS_PER_SEAT}, {}", session.pod.pack_round, session.pick_label())
            };
            let title = (Text::new(title), f.title(20.0), TextColor(theme::ACCENT_GOLD), TextLayout::no_wrap(), Pickable::IGNORE);
            r.spawn(title);
            if roomy {
                next(r, f, session, TextLayout::no_wrap());
            }
        });
        h.spawn((Node { flex_shrink: 0.0, ..row(4.0) }, Pickable::IGNORE)).with_children(|r| {
            if session.turns.as_ref().is_some_and(|turns| !super::turns::takes_cards(turns.style())) {
                crate::systems::lobby_ui::chat_button(r, f);
                crate::systems::lobby_ui::put_aside_button(r, f);
                spawn_leave_button(r, f, session);
                return;
            }
            r.spawn((note(f, "Sort"), Node { margin: UiRect::right(Val::Px(4.0)), ..default() }));
            for sort in PackSort::ALL {
                spawn_sort_button(r, f, sort, session.pack_sort);
            }
            r.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    margin: UiRect::horizontal(Val::Px(10.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(if session.pick_help { theme::BUTTON_WARN_BG } else { theme::FIELD_BG }),
                PickHelpButton,
                children![text(f, if session.pick_help { "Pick help: On" } else { "Pick help: Off" }, 12.0, theme::TEXT_PRIMARY)],
            ));
            crate::systems::lobby_ui::chat_button(r, f);
            crate::systems::lobby_ui::put_aside_button(r, f);
            spawn_leave_button(r, f, session);
        });
    });
}

fn spawn_pack_grid(
    body: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    f: &UiFonts,
    session: &DraftSession,
    window: Vec2,
) {
    let pack = session.user_pack();
    let room = pack_room(window);
    let card_w = card_width(room, pack.len());
    // By their places in the pack, which is what a pick names.
    let order = sorted_pack_indices(pack, session.pack_sort);
    let ranks = if session.pick_help { session.ranks() } else { Vec::new() };
    let grid = Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(GAP),
        row_gap: Val::Px(GAP),
        padding: UiRect::all(Val::Px(PAD)),
        justify_content: JustifyContent::Center,
        align_content: AlignContent::Center,
        width: Val::Percent(100.0),
        min_height: Val::Px(room.y + 2.0 * PAD),
        // As tall as its cards, so that what doesn't fit scrolls: a grid
        // stretched to the window ran over the top of it.
        align_self: AlignSelf::FlexStart,
        ..default()
    };
    body.spawn((grid, Pickable::IGNORE)).with_children(|grid| {
        for &i in &order {
            let name = pack[i]().name;
            let chip = match ranks.get(i) {
                _ if session.has_taken(i) => Some(("Your pick".to_string(), theme::chip_resource())),
                Some(rank) if *rank < session.at_once() => Some(("Bot pick".to_string(), theme::chip_status())),
                Some(rank) => Some((format!("#{}", rank + 1), theme::hud_bg())),
                None => None,
            };
            let selected = match session.pending_pick {
                Some(_) => session.has_marked(i),
                None => session.has_taken(i),
            };
            spawn_pack_card_tile(grid, assets, f, name, i, card_w, selected, chip);
        }
    });
}

// ── The picks ────────────────────────────────────────────────────────────────

/// The picks' list, which scrolls.
#[derive(Component)]
pub(super) struct PickList;

const STRIP_H: f32 = 24.0;
const BAR_H: f32 = 40.0;

pub(super) fn picks_panel(body: &mut ChildSpawnerCommands, f: &UiFonts, session: &DraftSession, roomy: bool, scrolled: Vec2) {
    let picks = session.user_picks();
    let node = Node {
        width: Val::Px(SIDE_W),
        flex_shrink: 0.0,
        padding: UiRect::all(Val::Px(10.0)),
        ..column(8.0)
    };
    body.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN), PreviewAnchor)).with_children(|p| {
        if !roomy {
            next(p, f, session, TextLayout::default());
        }
        let stats = compute_pick_stats(picks);
        // The colors go below, if there are many cards of each.
        let header = Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(5.0), ..row(8.0) };
        p.spawn(header).with_children(|r| {
            r.spawn((text(f, format!("Your picks ({})", picks.len()), 15.0, theme::ACCENT_GOLD), TextLayout::no_wrap()));
            let has = |(_, n): &(&str, u32)| *n > 0;
            let colors: Vec<String> =
                ["W", "U", "B", "R", "G"].into_iter().zip(stats.colors).filter(has).map(|(c, n)| format!("{{{c}}}{n}")).collect();
            r.spawn(mana_text(colors.join("  "), 12.0, theme::text_body()));
        });
        curve(p, f, &stats);
        if picks.is_empty() {
            let by_the_pile = session.turns.as_ref().is_some_and(|turns| !super::turns::takes_cards(turns.style()));
            p.spawn(note(f, match by_the_pile {
                true => "What you take is listed here.",
                _ if session.at_once() == 2 => {
                    "What you pick is listed here. Click two cards of the pack, and then one of them again to take both. \
                     You need a legendary creature to lead your deck."
                }
                false => "What you pick is listed here. Click a card of the pack, and then again to pick it.",
            }));
            return;
        }
        p.spawn((
            Node { flex_grow: 1.0, min_height: Val::ZERO, overflow: Overflow::scroll_y(), ..column(2.0) },
            bevy::ui_widgets::ScrollArea,
            ScrollPosition(scrolled),
            PickList,
        ))
        .with_children(|list| {
            let last = picks.len() - 1;
            for (heading, of_kind) in by_kind(picks) {
                list.spawn((
                    note(f, format!("{heading} ({})", of_kind.len())),
                    Node { margin: UiRect::top(Val::Px(4.0)), flex_shrink: 0.0, ..default() },
                ));
                for i in of_kind {
                    strip(list, f, &picks[i](), i == last);
                }
            }
        });
    });
}

/// The picks by what they are, each kind by mana value: their places.
fn by_kind(picks: &[CardFactory]) -> Vec<(&'static str, Vec<usize>)> {
    let kind = |i: &usize| {
        let def = picks[*i]();
        if def.is_land() { 2 } else if def.is_creature() { 0 } else { 1 }
    };
    let mut order: Vec<usize> = (0..picks.len()).collect();
    order.sort_by_cached_key(|&i| {
        let def = picks[i]();
        (def.cost.cmc(), def.name)
    });
    let of = |wanted: usize| order.iter().copied().filter(|i| kind(i) == wanted).collect::<Vec<_>>();
    ["Creatures", "Other spells", "Lands"].into_iter().zip([of(0), of(1), of(2)]).filter(|(_, cards)| !cards.is_empty()).collect()
}

/// A pick: its name over its art, and its cost. The newest has a gold edge.
fn strip(p: &mut ChildSpawnerCommands, f: &UiFonts, def: &crabomination::card::CardDefinition, newest: bool) {
    let node = Node {
        height: Val::Px(STRIP_H),
        flex_shrink: 0.0,
        padding: UiRect::left(Val::Px(7.0)),
        border: UiRect::left(Val::Px(3.0)),
        border_radius: BorderRadius::all(Val::Px(3.0)),
        overflow: Overflow::clip(),
        justify_content: JustifyContent::SpaceBetween,
        ..row(6.0)
    };
    let edge = if newest { theme::ACCENT_GOLD } else { theme::FIELD_BG };
    p.spawn((Button, node, BackgroundColor(theme::FIELD_BG), BorderColor::all(edge), UiCardHover::card(def.name, None))).with_children(|s| {
        let right = Node {
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::ZERO,
            width: Val::Percent(62.0),
            height: Val::Percent(100.0),
            ..default()
        };
        s.spawn((right.clone(), CardArt::of(def.name), Pickable::IGNORE));
        // The art comes out of the row's own color.
        let fade = vec![ColorStop::percent(theme::FIELD_BG, 0.0), ColorStop::percent(theme::FIELD_BG.with_alpha(0.15), 70.0)];
        let fade = BackgroundGradient::from(LinearGradient::to_right(fade));
        s.spawn((Node { width: Val::Percent(63.0), ..right }, fade, Pickable::IGNORE));
        s.spawn((
            text(f, def.name, 12.5, theme::TEXT_PRIMARY),
            TextLayout::no_wrap(),
            TextShadow { offset: Vec2::ONE, color: Color::BLACK },
        ));
        let cost = def.cost.summary();
        if !cost.is_empty() && !def.is_land() {
            let chip = Node { padding: UiRect::axes(Val::Px(5.0), Val::Px(2.0)), flex_shrink: 0.0, height: Val::Percent(100.0), ..row(0.0) };
            s.spawn((chip, BackgroundColor(Color::BLACK.with_alpha(0.7)), Pickable::IGNORE))
                .with_child((Node::default(), ManaText::new(cost, 12.0, theme::text_body()), Pickable::IGNORE));
        }
    });
}

/// How many spells there are of each mana value, and of what kinds they are.
fn curve(p: &mut ChildSpawnerCommands, f: &UiFonts, stats: &PickStats) {
    let most = stats.curve.iter().copied().max().unwrap_or(0).max(4) as f32;
    let bars = Node { height: Val::Px(BAR_H + 34.0), flex_shrink: 0.0, align_items: AlignItems::FlexEnd, ..default() };
    p.spawn((bars, Pickable::IGNORE)).with_children(|bars| {
        for (value, n) in stats.curve.iter().enumerate() {
            let slot = Node { flex_grow: 1.0, flex_basis: Val::ZERO, align_items: AlignItems::Center, ..column(2.0) };
            bars.spawn((slot, Pickable::IGNORE)).with_children(|slot| {
                slot.spawn(text(f, if *n > 0 { n.to_string() } else { String::new() }, 12.0, theme::text_body()));
                slot.spawn((
                    Node {
                        width: Val::Px(24.0),
                        height: Val::Px((BAR_H * *n as f32 / most).max(1.0)),
                        border_radius: BorderRadius::top(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(theme::ACCENT_BLUE),
                    Pickable::IGNORE,
                ));
                let label = if value == stats.curve.len() - 1 { format!("{value}+") } else { value.to_string() };
                slot.spawn(note(f, label));
            });
        }
    });
    p.spawn((
        note(f, format!("{}, {}, {}", count(stats.creatures as usize, "creature"), count((stats.spells + stats.other) as usize, "other spell"), count(stats.lands as usize, "land"))),
        Node { flex_shrink: 0.0, ..default() },
    ));
}

/// The shape of the picks. `colors` is a [W,U,B,R,G]
/// histogram of colored pip counts (so a `{W}{U}` card contributes 1
/// to W and 1 to U); `curve[i]` is the count of cards with CMC `i`,
/// or `≥6` in slot 6.
pub(super) struct PickStats {
    pub(super) colors: [u32; 5],
    curve: [u32; 7],
    creatures: u32,
    spells: u32,
    lands: u32,
    other: u32,
}

pub(super) fn compute_pick_stats(picks: &[CardFactory]) -> PickStats {
    use crabomination::card::CardType;
    use crabomination::mana::ManaSymbol;
    let mut s = PickStats {
        colors: [0; 5],
        curve: [0; 7],
        creatures: 0,
        spells: 0,
        lands: 0,
        other: 0,
    };
    let color_idx = |c: ManaColor| match c {
        ManaColor::White => 0,
        ManaColor::Blue => 1,
        ManaColor::Black => 2,
        ManaColor::Red => 3,
        ManaColor::Green => 4,
    };
    for f in picks {
        let def = f();
        // Colored pips (hybrids count for both halves; Phyrexian
        // counts its colored side; generic / X / colorless skipped).
        for sym in &def.cost.symbols {
            match sym {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    s.colors[color_idx(*c)] += 1;
                }
                ManaSymbol::MonoHybrid(_, c) => {
                    s.colors[color_idx(*c)] += 1;
                }
                ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                    s.colors[color_idx(*a)] += 1;
                    s.colors[color_idx(*b)] += 1;
                }
                _ => {}
            }
        }
        // Curve — lands skipped; otherwise CMC bucketed 0..=5 then 6+.
        if !def.card_types.contains(&CardType::Land) {
            let cmc = def.cost.cmc().min(6) as usize;
            s.curve[cmc] += 1;
        }
        // Card type — multi-typed cards count as creature first
        // (creatures dominate gameplay decisions), then spell, land,
        // other.
        if def.card_types.contains(&CardType::Creature) {
            s.creatures += 1;
        } else if def.card_types.contains(&CardType::Instant)
            || def.card_types.contains(&CardType::Sorcery)
        {
            s.spells += 1;
        } else if def.card_types.contains(&CardType::Land) {
            s.lands += 1;
        } else {
            s.other += 1;
        }
    }
    s
}

// ── The pack's order, and its cards ─

/// Return the display order for `pack` under the given sort. Each
/// returned `usize` is an index into `pack` (so the caller can carry
/// the original `pack_index` onto the spawned tile for pick handling).
pub(super) fn sorted_pack_indices(pack: &[CardFactory], sort: PackSort) -> Vec<usize> {
    let mut order: Vec<usize> = (0..pack.len()).collect();
    match sort {
        PackSort::PackOrder => {}
        PackSort::Color => {
            order.sort_by_key(|&i| color_sort_key(&pack[i]()));
        }
        PackSort::ManaValue => {
            order.sort_by_key(|&i| {
                let d = pack[i]();
                (d.cost.cmc(), d.name.to_string())
            });
        }
        PackSort::CardType => {
            order.sort_by_key(|&i| card_type_sort_key(&pack[i]()));
        }
        PackSort::Name => {
            order.sort_by_key(|&i| pack[i]().name.to_string());
        }
    }
    order
}

/// Sort key for `PackSort::Color`. Tuple shape ensures monocolor cards
/// in WUBRG order come first, followed by multicolor, then colorless,
/// then lands (which the player treats separately during deck-building).
/// Ties broken by mana value then name for stable presentation.
pub(super) fn color_sort_key(def: &crabomination::card::CardDefinition) -> (u8, u8, u32, String) {
    use crabomination::card::CardType;
    use crabomination::mana::ManaSymbol;
    // Bucket 0..6: W, U, B, R, G, multicolor, colorless. Lands → 7.
    let is_land = def.card_types.contains(&CardType::Land);
    let mut colors = [false; 5];
    let color_idx = |c: ManaColor| match c {
        ManaColor::White => 0usize,
        ManaColor::Blue => 1,
        ManaColor::Black => 2,
        ManaColor::Red => 3,
        ManaColor::Green => 4,
    };
    for sym in &def.cost.symbols {
        match sym {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => colors[color_idx(*c)] = true,
            ManaSymbol::MonoHybrid(_, c) => colors[color_idx(*c)] = true,
            ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                colors[color_idx(*a)] = true;
                colors[color_idx(*b)] = true;
            }
            _ => {}
        }
    }
    let n_colors = colors.iter().filter(|&&b| b).count();
    let primary_bucket: u8 = if is_land {
        7
    } else if n_colors == 0 {
        6
    } else if n_colors >= 2 {
        5
    } else {
        // monocolor — bucket by which color is set.
        colors.iter().position(|&b| b).unwrap() as u8
    };
    // Secondary bucket: within "monocolor" or "multicolor" buckets,
    // creatures come before noncreature spells (a useful drafter view).
    let secondary: u8 = if def.card_types.contains(&CardType::Creature) {
        0
    } else if def.card_types.contains(&CardType::Instant)
        || def.card_types.contains(&CardType::Sorcery)
    {
        1
    } else {
        2
    };
    (primary_bucket, secondary, def.cost.cmc(), def.name.to_string())
}

/// Sort key for `PackSort::CardType`: Creature → IS spell → other
/// noncreature → Land. Ties broken by mana value then name.
pub(super) fn card_type_sort_key(def: &crabomination::card::CardDefinition) -> (u8, u32, String) {
    use crabomination::card::CardType;
    let bucket: u8 = if def.card_types.contains(&CardType::Creature) {
        0
    } else if def.card_types.contains(&CardType::Instant)
        || def.card_types.contains(&CardType::Sorcery)
    {
        1
    } else if def.card_types.contains(&CardType::Land) {
        3
    } else {
        2
    };
    (bucket, def.cost.cmc(), def.name.to_string())
}

pub(super) fn spawn_sort_button(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    sort: PackSort,
    current: PackSort,
) {
    let on = sort == current;
    parent
        .spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(if on { theme::BUTTON_WARN_BG } else { theme::FIELD_BG }),
            PackSortButton(sort),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(sort.label()),
                ui_fonts.tf(12.0),
                TextColor(if on {
                    theme::TEXT_PRIMARY
                } else {
                    theme::text_body()
                }),
                Pickable::IGNORE,
            ));
        });
}

/// CR 905.2 draft-matters controls: one row of toggles/buttons for the
/// draft-time cards the user has already drafted, plus the status line
/// reporting what the last one did. Nothing is spawned when the pool has
/// no such card and no booster is on offer.
fn spawn_draft_matters_bar(
    root: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    session: &DraftSession,
) {
    let mut actions: Vec<(DraftMatters, String, bool)> = Vec::new();
    for name in session.pod.special_actions(session.user_seat) {
        match name {
            crabomination::draft::AGENT_OF_ACQUISITIONS => actions.push((
                DraftMatters::TakePack,
                "Agent: take whole pack".into(),
                false,
            )),
            crabomination::draft::COGWORK_LIBRARIAN => actions.push((
                DraftMatters::Librarian,
                "Librarian: pick two".into(),
                session.pick_mode == PickMode::Librarian,
            )),
            crabomination::draft::COGWORK_GRINDER => actions.push((
                DraftMatters::Grind,
                "Grinder: remove from draft".into(),
                session.pick_mode == PickMode::Grind,
            )),
            crabomination::draft::ANIMUS_OF_PREDATION => actions.push((
                DraftMatters::Grind,
                "Animus: remove from draft".into(),
                session.pick_mode == PickMode::Grind,
            )),
            crabomination::draft::PALIANO_VANGUARD => actions.push((
                DraftMatters::Reveal,
                "Vanguard: reveal and note types".into(),
                session.pick_mode == PickMode::Reveal,
            )),
            crabomination::draft::WHISPERGEAR_SNEAK => {
                actions.push((DraftMatters::Peek, "Sneak: peek next pack".into(), false))
            }
            _ => {}
        }
    }
    // Grinder and Animus arm the same remove-from-draft mode; one button.
    actions.dedup_by_key(|(a, ..)| *a);
    if session.boosters_offered > 0 {
        actions.push((DraftMatters::AddBooster, "Lore Seeker: add a booster".into(), false));
    }
    if actions.is_empty() && session.draft_status.is_none() {
        return;
    }
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::axes(Val::Px(20.0), Val::Px(6.0)),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        },
        BackgroundColor(theme::panel_bg()),
        Pickable::IGNORE,
    ))
    .with_children(|bar| {
        for (action, label, on) in actions {
            bar.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(if on { theme::BUTTON_WARN_BG } else { theme::FIELD_BG }),
                DraftMattersButton(action),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new(label),
                    ui_fonts.tf(12.0),
                    TextColor(if on { theme::TEXT_PRIMARY } else { theme::text_body() }),
                    Pickable::IGNORE,
                ));
            });
        }
        if let Some(status) = &session.draft_status {
            bar.spawn((
                Text::new(status.clone()),
                ui_fonts.tf(12.0),
                TextColor(theme::ACCENT_GOLD),
                Pickable::IGNORE,
            ));
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_pack_card_tile(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    card_name: &str,
    pack_index: usize,
    card_w: f32,
    selected: bool,
    chip: Option<(String, Color)>,
) {
    let path = scryfall::card_asset_path(card_name);
    let texture: Handle<Image> = asset_server.load(&path);
    let card_h = card_w * CARD_ASPECT_H_OVER_W;
    // First click of the two-step pick: gold border marks the armed card.
    let border = if selected { Val::Px(3.0) } else { Val::Px(0.0) };
    let mut tile = parent.spawn((
            Button,
            Node {
                width: Val::Px(card_w),
                height: Val::Px(card_h),
                border: UiRect::all(border),
                border_radius: BorderRadius::all(Val::Percent(5.6)),
                ..default()
            },
            BorderColor::all(theme::ACCENT_GOLD),
            BackgroundColor(theme::FIELD_BG),
            theme::HoverTint::new(theme::FIELD_BG),
            PackCardButton { pack_index },
            UiCardHover::card(card_name, None),
        ));
    if card_w >= HOVER_PREVIEW_WIDTH && !crate::card::oracle::reads_sideways(card_name) {
        tile.insert(LargeAlready);
    }
    tile.with_children(|tile| {
            // What it is, until its picture is over it.
            let name = Node { padding: UiRect::all(Val::Px(10.0)), width: Val::Percent(100.0), ..default() };
            tile.spawn((name, Pickable::IGNORE)).with_child(text(ui_fonts, card_name, 13.0, theme::text_body()));
            tile.spawn((
                ImageNode { image: texture, ..default() },
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            // Pick help: the draft bots' order over this pack. Or that it is
            // the card we take.
            if let Some((label, bg)) = chip {
                // Bottom centre, over the collector line: the corners hold
                // the mana cost and the P/T.
                tile.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: Val::Px(3.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(bg),
                        Pickable::IGNORE,
                    ))
                    .with_children(|b| {
                        b.spawn((Text::new(label), ui_fonts.tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                    });
                });
            }
        });
}

/// Each pack card's place in the draft bots' order (0 = the card
/// `draft::bot_pick` takes), by taking the bot's pick out and asking again.
/// Indexed like `pack`.
pub(crate) fn pick_ranks(pack: &[CardFactory], picks: &[CardFactory]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..pack.len()).collect();
    let mut ranks = vec![0; pack.len()];
    let mut rank = 0;
    while !left.is_empty() {
        let remaining: Vec<CardFactory> = left.iter().map(|&i| pack[i]).collect();
        let at = crabomination::draft::bot_pick(&remaining, picks).unwrap_or(0).min(left.len() - 1);
        ranks[left.remove(at)] = rank;
        rank += 1;
    }
    ranks
}

/// The same in a Commander draft, where the first two are what a bot takes.
pub(crate) fn ranks_for_two(pack: &[CardFactory], picks: &[CardFactory]) -> Vec<usize> {
    let wants = crabomination::command_draft::wants(pack, picks);
    let mut order: Vec<usize> = (0..pack.len()).collect();
    order.sort_by(|a, b| wants[*b].total_cmp(&wants[*a]));
    let mut ranks = vec![0; pack.len()];
    for (rank, at) in order.into_iter().enumerate() {
        ranks[at] = rank;
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pick help ranks every card once, and its first is the bots' pick.
    #[test]
    fn pick_ranks_follow_the_bot() {
        let pool = crabomination::draft::draft_pool();
        let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(3);
        let pack = crabomination::draft::generate_pack(&pool, &mut rng);
        let ranks = pick_ranks(&pack, &[]);
        let mut sorted = ranks.clone();
        sorted.sort();
        assert_eq!(sorted, (0..pack.len()).collect::<Vec<_>>());
        assert_eq!(ranks[crabomination::draft::bot_pick(&pack, &[]).unwrap()], 0);
    }

    /// Cards get wider as the pack empties and with the window, and all of
    /// them fit beside the picks.
    #[test]
    fn the_pack_fills_its_room() {
        for window in [Vec2::new(1024.0, 640.0), Vec2::new(1280.0, 720.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
            let room = pack_room(window);
            let widths: Vec<f32> = (1..=15).map(|n| card_width(room, n)).collect();
            assert!(widths.is_sorted_by(|a, b| a >= b), "{window}: {widths:?}");
            assert!(widths[0] <= CARD_W_MAX && widths[14] >= CARD_W_MIN);
            let across = ((room.x + GAP) / (widths[14] + GAP)).floor();
            let high = (15.0 / across).ceil() * (widths[14] * CARD_ASPECT_H_OVER_W + GAP) - GAP;
            assert!(high <= room.y, "{window}: {high} in {}", room.y);
        }
        let wide = |x, y| card_width(pack_room(Vec2::new(x, y)), 15);
        assert!(wide(2560.0, 1440.0) > wide(1280.0, 720.0));
    }

    #[test]
    fn picks_are_listed_by_kind_and_cost() {
        use crabomination::catalog;
        let picks: Vec<CardFactory> = vec![catalog::forest, catalog::serra_angel, catalog::lightning_bolt, catalog::grizzly_bears];
        assert_eq!(by_kind(&picks), [("Creatures", vec![3, 1]), ("Other spells", vec![2]), ("Lands", vec![0])]);
        assert!(by_kind(&[]).is_empty());
    }
}
