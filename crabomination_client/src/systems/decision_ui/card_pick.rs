//! One picker for every decision that asks for cards: a library search, the
//! cards to put on the bottom after a mulligan, a discard, and the engine's
//! generic "choose cards" (a sacrifice, an exile-from-graveyard cost, a
//! reveal that takes some of what it shows). Each was its own modal with its
//! own selection state, click handler and count rule; a [`CardPick`] now
//! describes any of them — the candidates, which may be picked, how many —
//! and one set of systems runs it.
//!
//! **Where you pick follows where the cards are.** Cards in your own hand are
//! picked in the 3-D hand, under a banner — bottoming after a mulligan, a
//! discard, a "discard a card" cost — as the mulligan itself is decided over
//! the hand on the table. Cards anywhere else (your library, an opponent's
//! hand, a graveyard) are picked in a grid of tiles. A discard used to show
//! your own hand a second time, in a grid, while the cards put back after a
//! mulligan were clicked in the 3-D hand: the same act, two ways.

use super::*;
use crate::systems::modal_keys::{ModalFocus, StartHere};
use crate::ui_kit::{FieldEntered, FieldFocus, TextField, show, text_field, with_node};
use crabomination::decklist::fold_name;
use crabomination::net::{ClientView, HandCardView};

/// A pick-cards decision, whatever asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct CardPick {
    /// What the banner or grid says above the cards.
    pub prompt: String,
    pub candidates: Vec<(CardId, String)>,
    /// `Some`: only these may be picked; the rest still show, dimmed (a
    /// reveal that takes only some of what it shows).
    pub eligible: Option<Vec<CardId>>,
    pub min: usize,
    pub max: usize,
    /// Every candidate is a card in the viewer's own hand, so it is picked
    /// there, in the 3-D hand.
    pub in_hand: bool,
    /// What Confirm says with cards picked.
    pub verb: &'static str,
    /// What it says with none picked, where none is an answer.
    pub none: &'static str,
}

fn cards(n: usize) -> String {
    if n == 1 { "1 card".to_string() } else { format!("{n} cards") }
}

impl CardPick {
    /// Whether `id` may be picked.
    pub fn can_pick(&self, id: CardId) -> bool {
        self.candidates.iter().any(|(c, _)| *c == id) && self.eligible.as_ref().is_none_or(|e| e.contains(&id))
    }

    /// The candidates as the grid shows them: those that may be picked first,
    /// each kind in the order it came.
    pub fn shown(&self) -> Vec<&(CardId, String)> {
        let (can, cannot): (Vec<_>, Vec<_>) = self.candidates.iter().partition(|(id, _)| self.can_pick(*id));
        can.into_iter().chain(cannot).collect()
    }

    /// Whether `picked` cards answer it.
    pub fn ready(&self, picked: usize) -> bool {
        (self.min..=self.max).contains(&picked)
    }

    /// The running count under the prompt.
    pub fn count_line(&self, picked: usize) -> String {
        match (self.min, self.max) {
            (min, max) if min == max => format!("{picked} / {max} chosen"),
            (0, max) => format!("{picked} chosen (up to {max})"),
            (min, max) => format!("{picked} chosen ({min} to {max})"),
        }
    }

    /// The Confirm button's label with `picked` cards picked.
    pub fn confirm_label(&self, picked: usize) -> &'static str {
        if picked == 0 && self.min == 0 { self.none } else { self.verb }
    }

    /// The Confirm button's colour with `picked` cards picked: neutral while
    /// it would answer with nothing ("Find nothing", "Choose none"), green
    /// once it takes a card. A search opened on a green "Find nothing" — the
    /// colour every other modal gives the answer you came for — so the
    /// obvious button failed to find.
    pub fn confirm_bg(&self, picked: usize) -> Color {
        if picked == 0 && self.min == 0 && self.max > 0 { theme::BUTTON_NEUTRAL_BG } else { theme::BUTTON_PRIMARY_BG }
    }
}

/// Where a pick's cards are when they aren't a library's, for its prompt.
/// Empty when that isn't in view.
fn from_where(cv: &ClientView, hand: &[CardId], candidates: &[(CardId, String)]) -> &'static str {
    let in_graveyard = |id: &CardId| cv.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == *id));
    let in_hand = candidates.iter().filter(|(id, _)| hand.contains(id)).count();
    let buried = candidates.iter().filter(|(id, _)| in_graveyard(id)).count();
    match (in_hand, buried) {
        (0, n) if n > 0 && n == candidates.len() => " from the graveyard",
        (h, n) if n > 0 && h + n == candidates.len() => " from your hand or graveyard",
        _ => "",
    }
}

/// The card pick `wire` asks for, or `None` when it asks for something else.
pub fn card_pick(cv: &ClientView, wire: &DecisionWire) -> Option<CardPick> {
    let hand: Vec<CardId> = cv
        .players
        .iter()
        .find(|p| p.seat == cv.your_seat)
        .map(|p| p.hand.iter().filter(|h| matches!(h, HandCardView::Known(_))).map(HandCardView::id).collect())
        .unwrap_or_default();
    let in_hand = |cards: &[(CardId, String)]| !cards.is_empty() && cards.iter().all(|(id, _)| hand.contains(id));
    Some(match wire {
        DecisionWire::SearchLibrary { candidates, eligible, library_of, from_top, .. } => {
            let whose = match library_of {
                Some(p) if *p != cv.your_seat => {
                    let name = cv.players.iter().find(|q| q.seat == *p).map_or("that player", |q| q.name.as_str());
                    format!("{name}'s")
                }
                _ => "your".to_string(),
            };
            let shown = cards(candidates.len());
            let own = in_hand(candidates);
            // The same decision asks for a card out of a hand or a graveyard,
            // and for one of the few on top: only a search can find nothing.
            let prompt = match library_of {
                _ if own => "Choose a card from your hand".to_string(),
                None => format!("Choose a card{} ({shown})", from_where(cv, &hand, candidates)),
                Some(_) if *from_top => format!("The top of {whose} library: choose a card ({shown})"),
                Some(_) => format!("Search {whose} library: choose a card ({shown})"),
            };
            CardPick {
                prompt,
                candidates: candidates.clone(),
                eligible: eligible.clone(),
                min: 0,
                max: 1,
                in_hand: own,
                verb: "Take",
                none: if library_of.is_some() && !from_top { "Find nothing" } else { "Take nothing" },
            }
        }
        DecisionWire::PutOnLibrary { count, hand, bottom, .. } => {
            let (end, verb) = if *bottom { ("the bottom", "Put on bottom") } else { ("top", "Put on top") };
            // Picked in the order they are drawn again.
            let order = if *count > 1 && !bottom { ", the first one on top" } else { "" };
            CardPick {
                prompt: format!("Put {} from your hand on {end} of your library{order}", cards(*count)),
                candidates: hand.clone(),
                eligible: None,
                min: *count,
                max: *count,
                in_hand: in_hand(hand),
                verb,
                none: verb,
            }
        }
        DecisionWire::Discard { count, hand, .. } => {
            // A hand smaller than the count discards what it has.
            let n = (*count as usize).min(hand.len());
            let own = in_hand(hand);
            CardPick {
                prompt: if own { format!("Discard {}", cards(n)) } else { format!("Choose {} to discard", cards(n)) },
                candidates: hand.clone(),
                eligible: None,
                min: n,
                max: n,
                in_hand: own,
                verb: "Discard",
                none: "Discard",
            }
        }
        DecisionWire::ChooseCards { prompt, candidates, eligible, min, max, .. } => CardPick {
            prompt: prompt.clone(),
            candidates: candidates.clone(),
            eligible: eligible.clone(),
            min: *min as usize,
            max: *max as usize,
            in_hand: in_hand(candidates),
            verb: "Choose",
            none: "Choose none",
        },
        _ => return None,
    })
}

/// The answer `picked` gives the card pick `wire` asks for.
pub fn pick_answer(wire: &DecisionWire, picked: &[CardId]) -> Option<DecisionAnswer> {
    Some(match wire {
        DecisionWire::SearchLibrary { .. } => DecisionAnswer::Search(picked.first().copied()),
        DecisionWire::PutOnLibrary { .. } => DecisionAnswer::PutOnLibrary(picked.to_vec()),
        DecisionWire::Discard { .. } => DecisionAnswer::Discard(picked.to_vec()),
        DecisionWire::ChooseCards { .. } => DecisionAnswer::Cards(picked.to_vec()),
        _ => return None,
    })
}

/// A click on `id`: unpick it if picked; else pick it — in place of the one
/// picked when only one may be, or while there's room under `max`.
pub fn toggle(picked: &mut Vec<CardId>, id: CardId, max: usize) {
    if let Some(at) = picked.iter().position(|p| *p == id) {
        picked.remove(at);
    } else if max == 1 {
        *picked = vec![id];
    } else if picked.len() < max {
        picked.push(id);
    }
}

/// The viewer's pending card pick, with the decision that asked for it.
fn pending_pick(cv: &ClientView) -> Option<(CardPick, &DecisionWire)> {
    let pd = cv.pending_decision.as_ref().filter(|pd| pd.acting_player == cv.your_seat)?;
    let wire = pd.decision.as_ref()?;
    Some((card_pick(cv, wire)?, wire))
}

/// A card tile in the pick grid.
#[derive(Component)]
pub struct CardPickTile {
    pub card_id: CardId,
}

/// What the grid's search looks through for a tile: the card's name and types.
#[derive(Component)]
pub struct CardPickWords(String);

impl CardPickWords {
    fn of(name: &str) -> Self {
        let mut words = name.to_string();
        match crate::card::oracle::printed(name) {
            Some(faces) => faces.iter().for_each(|f| words.extend([" ", f.name, " ", f.type_line])),
            None => {
                let types = crabomination::catalog::lookup_by_name(name).map(|d| d.card_types).unwrap_or_default();
                types.iter().for_each(|t| words.push_str(&format!(" {t:?}")));
            }
        }
        Self(fold_name(&words))
    }

    /// Whether each of `asked`'s words is in it.
    fn has(&self, asked: &str) -> bool {
        asked.split_whitespace().all(|word| self.0.contains(word))
    }
}

/// The grid's search field, and the line for when nothing is left.
#[derive(Component)]
pub struct CardPickSearch;

#[derive(Component)]
pub struct CardPickNoMatch;

/// The running "N / M chosen" line.
#[derive(Component)]
pub struct CardPickCount;

/// The Confirm button's label, which says what confirming does.
#[derive(Component)]
pub struct CardPickConfirmLabel;

/// The border drawn around a picked card in the 3-D hand: its two meshes,
/// kept apart from the hover highlight's `CardBorderHighlight`.
#[derive(Component)]
pub struct PickHighlight {
    back: Entity,
    front: Entity,
}

/// Put up `pick`'s surface: a banner over the 3-D hand, or a grid of tiles.
pub(super) fn spawn_card_pick(
    commands: &mut Commands,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    pick: &CardPick,
    cancellable: bool,
) {
    if pick.in_hand {
        spawn_hand_banner(commands, ui_fonts, pick, cancellable);
    } else {
        spawn_grid(commands, asset_server, ui_fonts, pick, cancellable);
    }
}

/// The count and the Confirm / Cancel row under a pick.
fn spawn_footer(panel: &mut ChildSpawnerCommands, ui_fonts: &UiFonts, pick: &CardPick, cancellable: bool) {
    panel.spawn((Text::new(pick.count_line(0)), ui_fonts.tf(14.0), TextColor(theme::ACCENT_GOLD), CardPickCount));
    panel
        .spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() })
        .with_children(|row| {
            row.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(pick.confirm_bg(0)),
                HoverTint::new(pick.confirm_bg(0)),
                DecisionConfirmButton,
            ))
            .with_children(|b| {
                let ready = pick.ready(0);
                b.spawn((
                    Text::new(pick.confirm_label(0)),
                    ui_fonts.tf(16.0),
                    TextColor(if ready { theme::TEXT_PRIMARY } else { theme::text_muted() }),
                    Pickable::IGNORE,
                    CardPickConfirmLabel,
                ));
            });
            if cancellable {
                spawn_cancel_button(row, ui_fonts);
            }
        });
}

/// The banner over the 3-D hand: the cards are clicked where they are.
fn spawn_hand_banner(commands: &mut Commands, ui_fonts: &UiFonts, pick: &CardPick, cancellable: bool) {
    // Pass-through: the hand stays clickable around the panel.
    let panel = spawn_modal_panel(commands, 320.0);
    commands.entity(panel).with_children(|p| {
        p.spawn((Text::new(pick.prompt.clone()), ui_fonts.tf(16.0), TextColor(theme::TEXT_PRIMARY)));
        p.spawn((Text::new("Click the cards in your hand, or move to one with the arrows and press Enter."), ui_fonts.tf(13.0), TextColor(theme::text_secondary())));
        spawn_footer(p, ui_fonts, pick, cancellable);
    });
}

/// More candidates than this, and the tiles shrink so a library's worth
/// fits, with a field to search them; the grid scrolls past that.
const COMPACT_PAST: usize = 10;
const COMPACT_W: f32 = 110.0;

/// The grid of tiles for cards outside the viewer's hand.
fn spawn_grid(commands: &mut Commands, asset_server: &AssetServer, ui_fonts: &UiFonts, pick: &CardPick, cancellable: bool) {
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            Button,
            DecisionModal,
            GlobalZIndex(theme::layer::MODAL),
        ))
        .id();
    let panel = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(20.0)),
                row_gap: Val::Px(12.0),
                align_items: AlignItems::Center,
                max_width: Val::Percent(90.0),
                max_height: Val::Percent(90.0),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..default()
            },
            BackgroundColor(theme::panel_bg()),
            // A hovered card's preview sits beside the panel, not over the
            // next card in the row.
            crate::systems::ui_card_hover::PreviewAnchor,
        ))
        .id();
    commands.entity(root).add_child(panel);

    let (tile_w, text) = if pick.candidates.len() > COMPACT_PAST { (COMPACT_W, 10.0) } else { (CARD_W, 12.0) };
    commands.entity(panel).with_children(|panel| {
        panel.spawn((Text::new(pick.prompt.clone()), ui_fonts.tf(16.0), TextColor(theme::TEXT_PRIMARY)));
        if pick.candidates.len() > COMPACT_PAST {
            panel.spawn(Node { width: Val::Px(320.0), max_width: Val::Percent(100.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
                let field = TextField { text: String::new(), hint: "Search: a name or a type", max: 40, accepts: |c| !c.is_control() };
                with_node(text_field(row, ui_fonts, field, CardPickSearch), |mut n| n.padding = UiRect::axes(Val::Px(8.0), Val::Px(5.0)));
            });
        }
        // Scrollable: a bounded height, `Overflow::scroll_y` and the
        // `ScrollArea` marker that drives `ScrollPosition`. Without
        // `min_height: 0` flexbox's default `min-height: auto` outranks
        // `max_height` and the grid grows to fit anyway.
        panel
            .spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(10.0),
                    justify_content: JustifyContent::Center,
                    align_content: AlignContent::FlexStart,
                    max_height: Val::Vh(70.0),
                    min_height: Val::Px(0.0),
                    overflow: Overflow::scroll_y(),
                    // Room inside the clip for a tile's focus ring.
                    padding: UiRect::all(Val::Px(3.0)),
                    ..default()
                },
                Pickable::default(),
                bevy::ui_widgets::ScrollArea,
            ))
            .with_children(|grid| {
                for (i, (card_id, name)) in pick.shown().into_iter().enumerate() {
                    let legal = pick.can_pick(*card_id);
                    let texture: Handle<Image> = asset_server.load(scryfall::card_asset_path(name));
                    // Every tile previews (an unpickable one shows why it
                    // isn't); only a pickable one carries the tile marker, so
                    // a click on another does nothing at all.
                    let mut tile = grid.spawn((
                        Button,
                        crate::systems::ui_card_hover::UiCardHover::card(name, Some(*card_id)),
                        Node {
                            flex_direction: FlexDirection::Column,
                            width: Val::Px(tile_w),
                            padding: UiRect::all(Val::Px(5.0)),
                            row_gap: Val::Px(3.0),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(if legal { MODAL_TILE_BG } else { theme::PANEL_BG_SUNKEN }),
                    ));
                    if legal {
                        tile.insert(CardPickTile { card_id: *card_id });
                    }
                    if pick.candidates.len() > COMPACT_PAST {
                        tile.insert(CardPickWords::of(name));
                    }
                    if i == 0 {
                        tile.insert(StartHere);
                    }
                    tile.with_children(|t| {
                        t.spawn((
                            ImageNode {
                                image: texture,
                                color: if legal { Color::WHITE } else { Color::srgba(0.45, 0.45, 0.5, 0.55) },
                                ..default()
                            },
                            Node {
                                width: Val::Px(tile_w - 10.0),
                                height: Val::Px((tile_w - 10.0) * CARD_ASPECT_RATIO),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                        t.spawn((
                            Text::new(if legal { name.clone() } else { format!("{name}  (can't choose)") }),
                            ui_fonts.tf(text),
                            TextColor(if legal { theme::TEXT_PRIMARY } else { theme::text_muted() }),
                            Pickable::IGNORE,
                        ));
                    });
                }
                grid.spawn((
                    Text::new("No card like that"),
                    ui_fonts.tf(14.0),
                    TextColor(theme::text_muted()),
                    Node { display: Display::None, ..default() },
                    CardPickNoMatch,
                ));
            });
        spawn_footer(panel, ui_fonts, pick, cancellable);
    });
}

/// A click on a grid tile picks or unpicks its card.
pub fn handle_card_pick_tiles(
    view: Res<CurrentView>,
    mut state: ResMut<DecisionUiState>,
    tiles: Query<(&Interaction, &CardPickTile), Changed<Interaction>>,
) {
    let Some(cv) = &view.0 else { return };
    let Some((pick, _)) = pending_pick(cv) else { return };
    for (interaction, tile) in &tiles {
        if *interaction == Interaction::Pressed && pick.can_pick(tile.card_id) {
            toggle(&mut state.picked, tile.card_id, pick.max);
        }
    }
}

/// The grid's search: only the cards with what is typed in their name or
/// types stay. Enter or Down goes to the first of them that may be picked. The
/// field is a stop on the keyboard's way round the modal, and pressing it
/// there types in it, as a click does. Up, Down and Esc are read here as well,
/// because a pad's are keys but nothing typed, and it could not leave.
#[allow(clippy::type_complexity)]
pub fn search_card_pick(
    fields: Query<(Entity, Ref<TextField>, Ref<Interaction>), With<CardPickSearch>>,
    mut entered: MessageReader<FieldEntered>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut typing: ResMut<FieldFocus>,
    mut ring: ResMut<ModalFocus>,
    mut tiles: Query<(Entity, &CardPickWords, &mut Node, Has<CardPickTile>), Without<CardPickNoMatch>>,
    grid: Query<&Children>,
    mut none: Query<(&ChildOf, &mut Node), With<CardPickNoMatch>>,
) {
    let entered: Vec<Entity> = entered.read().map(|e| e.0).collect();
    let Ok((entity, field, interaction)) = fields.single() else { return };
    let mut done = entered.contains(&entity);
    if typing.0 == Some(entity) {
        let down = keyboard.just_pressed(KeyCode::ArrowDown);
        if down || keyboard.any_just_pressed([KeyCode::ArrowUp, KeyCode::Escape]) {
            typing.0 = None;
            done |= down;
        }
    } else if interaction.is_changed() && *interaction == Interaction::Pressed {
        typing.0 = Some(entity);
    }
    if field.is_changed() {
        let asked = fold_name(&field.text);
        let mut left = 0;
        for (_, words, mut node, _) in &mut tiles {
            let stays = words.has(&asked);
            left += stays as usize;
            show(&mut node, stays);
        }
        for (_, mut node) in &mut none {
            show(&mut node, left == 0);
        }
    }
    if done
        && let Some((parent, _)) = none.iter().next()
        && let Ok(shown) = grid.get(parent.parent())
        && let Some(first) = shown
            .iter()
            .find(|e| tiles.get(*e).is_ok_and(|(_, _, node, can)| can && node.display != Display::None))
    {
        ring.send_to(first);
    }
}

/// The cards the pick that is up takes out of the viewer's own hand, in hand
/// order; empty when there is none.
pub fn hand_picks(cv: &ClientView) -> Vec<CardId> {
    let Some((pick, _)) = pending_pick(cv).filter(|(pick, _)| pick.in_hand) else { return Vec::new() };
    let hand = cv.players.iter().filter(|p| p.seat == cv.your_seat).flat_map(|p| &p.hand);
    hand.filter_map(|c| match c {
        HandCardView::Known(k) => Some(k.id),
        _ => None,
    })
    .filter(|id| pick.can_pick(*id))
    .collect()
}

/// A click on a card in the 3-D hand, or Enter on the one the keyboard is on
/// (`modal_keys`), picks or unpicks it, while a pick of the viewer's own hand
/// cards is up. (`handle_game_input` stands aside while any decision is
/// pending, so neither plays the card.)
pub fn handle_card_pick_hand_click(
    view: Res<CurrentView>,
    mut state: ResMut<DecisionUiState>,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    text_input: crate::systems::input_guard::TextInputGuard,
    reactions: Res<crate::systems::reactions::ReactionMenu>,
    cursor: Res<crate::systems::kb_cursor::KeyboardCursor>,
    hovered_hand: Query<&crate::card::GameCardId, (With<crate::card::CardHovered>, With<crate::card::HandCard>)>,
) {
    let clicked = mouse.just_pressed(MouseButton::Left);
    let entered = !text_input.typing()
        && !reactions.has_keys()
        && keyboard.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]);
    let id = match cursor.selection {
        _ if clicked => hovered_hand.iter().next().map(|g| g.0),
        Some(crate::systems::kb_cursor::KbSelection::Hand(id)) if entered => Some(id),
        _ => None,
    };
    let (Some(id), Some(cv)) = (id, &view.0) else { return };
    let Some((pick, _)) = pending_pick(cv).filter(|(pick, _)| pick.in_hand) else { return };
    if pick.can_pick(id) {
        toggle(&mut state.picked, id, pick.max);
    }
}

/// Keep the pick's readout with the picks: each tile's colour, the count,
/// and the Confirm label (greyed until the pick is a full answer).
#[allow(clippy::type_complexity)]
pub fn update_card_pick_readout(
    view: Res<CurrentView>,
    state: Res<DecisionUiState>,
    mut tiles: Query<(&CardPickTile, &mut BackgroundColor)>,
    mut count: Query<&mut Text, (With<CardPickCount>, Without<CardPickConfirmLabel>)>,
    mut confirm: Query<(&mut Text, &mut TextColor), With<CardPickConfirmLabel>>,
    mut confirm_button: Query<(&mut BackgroundColor, &mut HoverTint), (With<DecisionConfirmButton>, Without<CardPickTile>)>,
) {
    if !state.is_changed() && !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    let Some((pick, _)) = pending_pick(cv) else { return };
    let n = state.picked.len();
    for (tile, mut bg) in &mut tiles {
        let want = if state.picked.contains(&tile.card_id) { theme::button_selected_bg() } else { MODAL_TILE_BG };
        if bg.0 != want {
            bg.0 = want;
        }
    }
    for mut text in &mut count {
        text.0 = pick.count_line(n);
    }
    for (mut text, mut color) in &mut confirm {
        text.0 = pick.confirm_label(n).to_string();
        color.0 = if pick.ready(n) { theme::TEXT_PRIMARY } else { theme::text_muted() };
    }
    let want = pick.confirm_bg(n);
    for (mut bg, mut tint) in &mut confirm_button {
        if tint.idle != want {
            *tint = HoverTint::new(want);
            bg.0 = want;
        }
    }
}

/// Ring each picked card in the 3-D hand with the gold border, while a pick
/// of the viewer's own hand cards is up; take the rings off after.
#[allow(clippy::type_complexity)]
pub fn update_card_pick_highlights(
    mut commands: Commands,
    state: Res<DecisionUiState>,
    view: Res<CurrentView>,
    highlight_assets: Option<Res<crate::card::CardHighlightAssets>>,
    hand_cards: Query<(Entity, &crate::card::GameCardId, Option<&PickHighlight>), With<crate::card::HandCard>>,
) {
    let Some(assets) = highlight_assets else { return };
    let in_hand = view.0.as_ref().and_then(pending_pick).is_some_and(|(pick, _)| pick.in_hand);
    for (entity, gid, marker) in &hand_cards {
        match (in_hand && state.picked.contains(&gid.0), marker) {
            (true, None) => {
                let offset = crate::card::CARD_THICKNESS / 2.0 + 0.0015;
                let ring = |commands: &mut Commands, z: f32| {
                    commands
                        .spawn((
                            Mesh3d(assets.border_mesh.clone()),
                            MeshMaterial3d(assets.border_material.clone()),
                            Transform::from_xyz(0.0, 0.0, z),
                            Pickable::IGNORE,
                        ))
                        .id()
                };
                let (back, front) = (ring(&mut commands, -offset), ring(&mut commands, offset));
                commands.entity(entity).insert(PickHighlight { back, front }).add_children(&[back, front]);
            }
            (false, Some(ring)) => {
                commands.entity(ring.back).despawn();
                commands.entity(ring.front).despawn();
                commands.entity(entity).remove::<PickHighlight>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;

    fn named(ids: &[CardId]) -> Vec<(CardId, String)> {
        ids.iter().map(|id| (*id, format!("Card {}", id.0))).collect()
    }

    /// A view with three cards in the viewer's hand and two in seat 1's.
    fn table() -> (ClientView, Vec<CardId>, Vec<CardId>) {
        let mut g = crabomination::game::two_player_game();
        let mine: Vec<CardId> = (0..3).map(|_| g.add_card_to_hand(0, catalog::grizzly_bears())).collect();
        let theirs: Vec<CardId> = (0..2).map(|_| g.add_card_to_hand(1, catalog::grizzly_bears())).collect();
        (crabomination::server::view::project(&g, 0), mine, theirs)
    }

    /// Your own hand is picked in the 3-D hand, an opponent's in a grid —
    /// the same Discard decision either way.
    #[test]
    fn a_discard_is_picked_where_the_cards_are() {
        let (cv, mine, theirs) = table();
        let own = card_pick(&cv, &DecisionWire::Discard { player: 0, count: 2, hand: named(&mine) }).unwrap();
        assert!(own.in_hand);
        assert_eq!((own.prompt.as_str(), own.min, own.max), ("Discard 2 cards", 2, 2));
        let other = card_pick(&cv, &DecisionWire::Discard { player: 1, count: 1, hand: named(&theirs) }).unwrap();
        assert!(!other.in_hand);
        assert_eq!(other.prompt, "Choose 1 card to discard");
        // Cards from anywhere but the hand — a graveyard — are a grid too.
        let gy = DecisionWire::ChooseCards {
            source: mine[0],
            prompt: "Exile a card".into(),
            candidates: named(&[CardId(900)]),
            eligible: None,
            min: 1,
            max: 1,
        };
        assert!(!card_pick(&cv, &gy).unwrap().in_hand);
        // A hand smaller than the count discards what it has.
        let short = card_pick(&cv, &DecisionWire::Discard { player: 0, count: 5, hand: named(&mine) }).unwrap();
        assert_eq!((short.min, short.max), (3, 3));
    }

    /// A search may find nothing, and Confirm says so until a card is picked;
    /// an ineligible candidate can't be picked.
    #[test]
    fn a_search_may_find_nothing() {
        let (cv, ..) = table();
        let ids = [CardId(901), CardId(902)];
        let search = DecisionWire::SearchLibrary { player: 0, candidates: named(&ids), eligible: Some(vec![ids[1]]), library_of: Some(0), from_top: false };
        let pick = card_pick(&cv, &search).unwrap();
        assert!(pick.ready(0) && pick.ready(1) && !pick.ready(2));
        assert_eq!((pick.confirm_label(0), pick.confirm_label(1)), ("Find nothing", "Take"));
        assert_eq!((pick.confirm_bg(0), pick.confirm_bg(1)), (theme::BUTTON_NEUTRAL_BG, theme::BUTTON_PRIMARY_BG));
        assert_eq!(pick.count_line(0), "0 chosen (up to 1)");
        assert!(!pick.can_pick(ids[0]) && pick.can_pick(ids[1]));
        assert_eq!(pick_answer(&search, &[]), Some(DecisionAnswer::Search(None)));
        assert_eq!(pick_answer(&search, &[ids[1]]), Some(DecisionAnswer::Search(Some(ids[1]))));
    }

    /// The cards that may be picked come first, each kind as it came.
    #[test]
    fn choosable_cards_come_first() {
        let (cv, ..) = table();
        let ids = [1, 2, 3, 4].map(|n| CardId(900 + n));
        let search = |eligible| {
            let wire = DecisionWire::SearchLibrary { player: 0, candidates: named(&ids), eligible, library_of: Some(0), from_top: false };
            card_pick(&cv, &wire).unwrap().shown().iter().map(|(id, _)| *id).collect::<Vec<_>>()
        };
        assert_eq!(search(Some(vec![ids[3], ids[1]])), [ids[1], ids[3], ids[0], ids[2]]);
        assert_eq!(search(None), ids);
    }

    /// What is typed in the search leaves the cards with those words in their
    /// name or types, and Enter goes to the first that may be picked.
    #[test]
    fn the_search_looks_in_names_and_types() {
        let mut app = App::new();
        app.init_resource::<FieldFocus>()
            .init_resource::<ModalFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<FieldEntered>()
            .add_systems(Update, search_card_pick);
        let world = app.world_mut();
        let names = ["Forest", "Llanowar Elves", "Goblin Guide", "Elvish Mystic", "Lim-Dûl's Vault"];
        let tiles = names.map(|name| world.spawn((Node::default(), CardPickWords::of(name))).id());
        // The first elf is one the search may not take.
        for tile in [tiles[0], tiles[2], tiles[3], tiles[4]] {
            world.entity_mut(tile).insert(CardPickTile { card_id: CardId(1) });
        }
        let none = world.spawn((Node::default(), CardPickNoMatch)).id();
        world.spawn_empty().add_children(&tiles).add_child(none);
        let field = TextField { text: String::new(), hint: "", max: 40, accepts: |_| true };
        let field = world.spawn((field, Interaction::default(), CardPickSearch)).id();
        let left = |app: &mut App, typed: &str| {
            app.world_mut().get_mut::<TextField>(field).unwrap().text = typed.into();
            app.update();
            let shown = |e: Entity| app.world().get::<Node>(e).unwrap().display != Display::None;
            let kept: Vec<&str> = names.into_iter().zip(tiles).filter(|(_, e)| shown(*e)).map(|(n, _)| n).collect();
            assert_eq!(shown(none), kept.is_empty(), "{typed}");
            kept
        };
        assert_eq!(left(&mut app, "basic land"), ["Forest"]);
        assert_eq!(left(&mut app, "lim-dul"), ["Lim-Dûl's Vault"]);
        assert_eq!(left(&mut app, "ELF druid"), ["Llanowar Elves", "Elvish Mystic"]);
        assert_eq!(left(&mut app, "dragon"), [""; 0]);
        assert_eq!(left(&mut app, ""), names);

        left(&mut app, "elf");
        app.world_mut().write_message(FieldEntered(field));
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().sent(), Some(tiles[3]));
        // A pad has no keyboard to leave the field with.
        app.world_mut().resource_mut::<FieldFocus>().0 = Some(field);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.update();
        assert_eq!(app.world().resource::<FieldFocus>().0, None);
    }

    /// The prompt says where the cards are, and where they go.
    #[test]
    fn a_prompt_names_the_right_pile() {
        let (cv, mine, _) = table();
        let ask = |ids: &[CardId], library_of, from_top| {
            let wire = DecisionWire::SearchLibrary { player: 0, candidates: named(ids), eligible: None, library_of, from_top };
            card_pick(&cv, &wire).unwrap()
        };
        let far = [CardId(901), CardId(902)];
        let bob = &cv.players[1].name;
        assert_eq!(ask(&far, Some(0), false).prompt, "Search your library: choose a card (2 cards)");
        assert_eq!(ask(&far, Some(1), false).prompt, format!("Search {bob}'s library: choose a card (2 cards)"));
        let top = ask(&far, Some(0), true);
        assert_eq!((top.prompt.as_str(), top.none), ("The top of your library: choose a card (2 cards)", "Take nothing"));
        assert_eq!(ask(&far, None, false).prompt, "Choose a card (2 cards)");
        let hand = ask(&mine, None, false);
        assert!(hand.in_hand && hand.prompt == "Choose a card from your hand");
        let mut g = crabomination::game::two_player_game();
        let held = g.add_card_to_hand(0, catalog::grizzly_bears());
        let buried = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let table = crabomination::server::view::project(&g, 0);
        let ask = |ids: &[CardId]| {
            let candidates = named(ids);
            card_pick(&table, &DecisionWire::SearchLibrary { player: 0, candidates, eligible: None, library_of: None, from_top: false }).unwrap().prompt
        };
        assert_eq!(ask(&[buried]), "Choose a card from the graveyard (1 card)");
        assert_eq!(ask(&[held, buried]), "Choose a card from your hand or graveyard (2 cards)");
        for (bottom, prompt) in [
            (true, ("Put 2 cards from your hand on the bottom of your library", "Put on bottom")),
            (false, ("Put 2 cards from your hand on top of your library, the first one on top", "Put on top")),
        ] {
            let wire = DecisionWire::PutOnLibrary { player: 0, count: 2, hand: named(&mine), bottom };
            let pick = card_pick(&cv, &wire).unwrap();
            assert_eq!((pick.prompt.as_str(), pick.confirm_label(2)), prompt);
        }
    }

    /// Picking only one swaps the pick; picking several stops at the cap;
    /// a second click unpicks.
    #[test]
    fn toggling_picks() {
        let (a, b, c) = (CardId(1), CardId(2), CardId(3));
        let mut one = vec![];
        toggle(&mut one, a, 1);
        toggle(&mut one, b, 1);
        assert_eq!(one, [b]);
        let mut two = vec![];
        for id in [a, b, c] {
            toggle(&mut two, id, 2);
        }
        assert_eq!(two, [a, b]);
        toggle(&mut two, a, 2);
        assert_eq!(two, [b]);
    }

    /// Each decision gets its own answer from the same picks.
    #[test]
    fn the_answer_follows_the_decision() {
        let picks = [CardId(1), CardId(2)];
        let hand = named(&picks);
        let put = DecisionWire::PutOnLibrary { player: 0, count: 2, hand: hand.clone(), bottom: true };
        assert_eq!(pick_answer(&put, &picks), Some(DecisionAnswer::PutOnLibrary(picks.to_vec())));
        let discard = DecisionWire::Discard { player: 0, count: 2, hand };
        assert_eq!(pick_answer(&discard, &picks), Some(DecisionAnswer::Discard(picks.to_vec())));
        assert_eq!(pick_answer(&DecisionWire::CoinFlip { player: 0 }, &picks), None);
    }
}
