//! The combos of the deck on the bench (`crabomination::combos`): those it has, the cards
//! that would give it another, and how each of them works, which Commander Spellbook is
//! asked for when a player wants to know.

use std::sync::Arc;

use bevy::prelude::*;
use crabomination::combos::{Combo, Found, Missing};

use super::cards::Cards;
use super::deck::Part;
use super::screen::{OPAQUE, spacer};
use super::{Act, Bench, Over, Supply};
use crate::menu::MatchFormat;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{Look, body, button, card, column, count, note, panel, pick, row, text, with_node};

/// How wide a card is in the list, and where a combo is explained.
const CARD_W: f32 = 62.0;
const SHOWN_W: f32 = 148.0;
/// How many of the cards to add are listed at first, and come with each "Show More"; and
/// how many combos with one of them.
const LISTED: usize = 12;
const WITH_IT: usize = 3;

/// What is shown of a deck's combos.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Combos {
    pub(super) found: Arc<Found>,
    /// How many of the cards to add are listed.
    listed: usize,
    /// The one that is explained.
    pub(super) about: Option<&'static Combo>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    Show,
    More,
    /// Tell how one works.
    About(&'static Combo),
    Back,
    /// Open its page.
    Page(&'static Combo),
}

/// Those of the deck on the bench, and of the cards that it could have as well.
pub(super) fn find(bench: &Bench, format: MatchFormat, cards: &Cards) -> Arc<Found> {
    let commanders: Vec<&str> = match format.is_commander() {
        true => bench.deck.pile(Part::Commander).iter().map(|(name, _)| *name).collect(),
        false => Vec::new(),
    };
    let identity = bench.deck.identity(cards).filter(|_| format.is_commander());
    let supply = bench.supply(format);
    let pool = (supply != Supply::Any).then(|| bench.deck.pool(true));
    let rules = crate::deck_import::rules(format);
    let fits = |name: &'static str| match &pool {
        Some(pool) => pool.binary_search(&name).is_ok(),
        None => {
            let fits = |card: &super::Card| identity.is_none_or(|identity| card.identity.is_subset_of(identity));
            cards.get(name).is_some_and(fits) && rules.legality(name).is_allowed()
        }
    };
    Arc::new(Found::of(bench.deck.names(), &commanders, fits))
}

/// What there is to say of them beside the deck.
pub(super) fn summary(found: &Found) -> String {
    match (found.whole.len(), found.missing.iter().map(|m| m.combos.len()).sum::<usize>()) {
        (0, near) => format!("none yet, one card away from {near}"),
        (n, _) => format!("{n} in the deck"),
    }
}

pub(super) fn act(step: Step, bench: &mut Bench) {
    if step == Step::Show {
        bench.over = Some(Over::Combos(Combos { found: bench.combos.clone(), listed: LISTED, about: None }));
        return;
    }
    let Some(Over::Combos(shown)) = &mut bench.over else { return };
    match step {
        Step::Show => {}
        Step::More => shown.listed += LISTED,
        Step::About(combo) => shown.about = Some(combo),
        Step::Back => shown.about = None,
        Step::Page(combo) => {
            let page = combo.page();
            if !crate::install::open_page(&page) {
                bench.said = format!("Your browser doesn't open. The page is {page}");
            }
        }
    }
}

/// "Infinite damage, infinite lifegain".
fn results(combo: &Combo) -> String {
    let lower = |s: &str| {
        let mut chars = s.chars();
        chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
    };
    let mut all = combo.results.iter();
    let first = all.next().map_or_else(String::new, |first| first.to_string());
    all.fold(first, |said, next| format!("{said}, {}", lower(next)))
}

/// The part that scrolls.
#[derive(Component)]
pub(super) struct List;

/// Where the steps of a combo go, once they are known.
#[derive(Component)]
pub(super) struct Steps(#[cfg_attr(target_arch = "wasm32", allow(dead_code))] &'static Combo);

pub(super) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, shown: &Combos, scrolled: Vec2) {
    let found = &*shown.found;
    let title = shown.about.map_or_else(|| "Combos".to_string(), results);
    let mut window = panel(p, f, &title, |p| match shown.about {
        Some(combo) => {
            let missing = found.missing.iter().find(|m| m.combos.contains(&combo)).map(|m| m.card);
            explain(p, f, assets, combo, missing);
        }
        None => {
            let list = Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_height: Val::ZERO, overflow: Overflow::scroll_y(), ..column(8.0) };
            p.spawn((list, bevy::ui_widgets::ScrollArea, ScrollPosition(scrolled), List)).with_children(|list| {
                let head = |list: &mut ChildSpawnerCommands, head: String| _ = list.spawn(text(f, head, 15.0, theme::ACCENT_GOLD));
                head(list, format!("In the deck ({})", found.whole.len()));
                for combo in &found.whole {
                    whole(list, f, assets, combo);
                }
                if found.whole.is_empty() {
                    list.spawn(body(f, "None yet."));
                }
                if found.missing.is_empty() {
                    return;
                }
                list.spawn(Node { height: Val::Px(4.0), flex_shrink: 0.0, ..default() });
                head(list, "One card away".into());
                let n = count(found.missing.len(), "card");
                list.spawn(note(f, format!("{n} would make another with what the deck has. What is played the most comes first.")));
                for missing in found.missing.iter().take(shown.listed) {
                    one_away(list, f, assets, missing);
                }
                if found.missing.len() > shown.listed {
                    list.spawn(row(0.0)).with_children(|r| _ = button(r, f, "Show More", Look::Plain, Act::Combos(Step::More)));
                }
            });
            p.spawn(Node { flex_shrink: 0.0, margin: UiRect::top(Val::Px(6.0)), ..row(12.0) }).with_children(|r| {
                button(r, f, "Close", Look::Primary, Act::CloseOver);
                r.spawn(note(f, "From Commander Spellbook, where players collect them."));
            });
        }
    });
    window.insert(OPAQUE);
    with_node(window, |mut n| (n.width, n.height, n.max_height) = (Val::Px(860.0), Val::Px(660.0), Val::Percent(100.0)));
}

/// The cards of a combo. Some have a comma in their names.
fn together(cards: &[&str]) -> String {
    cards.join(" + ")
}

/// One that the deck has all of.
fn whole(list: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, combo: &'static Combo) {
    list.spawn(Node { flex_shrink: 0.0, ..row(12.0) }).with_children(|r| {
        r.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|r| {
            for name in &combo.cards {
                card(r, f, assets, name, CARD_W);
            }
        });
        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_width: Val::ZERO, ..column(3.0) }).with_children(|c| {
            c.spawn(text(f, results(combo), 15.0, theme::TEXT_PRIMARY));
            c.spawn(note(f, together(&combo.cards)));
        });
        button(r, f, "How It Works", Look::Plain, Act::Combos(Step::About(combo)));
    });
}

/// A card that would make others.
fn one_away(list: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, missing: &Missing) {
    list.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::FlexStart, ..row(12.0) }).with_children(|r| {
        card(r, f, assets, missing.card, CARD_W);
        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_width: Val::ZERO, ..column(4.0) }).with_children(|c| {
            c.spawn(row(10.0)).with_children(|r| {
                r.spawn(text(f, missing.card, 15.0, theme::TEXT_PRIMARY));
                let more = missing.combos.len().saturating_sub(WITH_IT);
                if more > 0 {
                    r.spawn(note(f, format!("{} combos, such as", missing.combos.len())));
                }
                spacer(r);
                button(r, f, "Add", Look::Plain, Act::More(Part::Main, missing.card));
            });
            for combo in missing.combos.iter().take(WITH_IT) {
                let others: Vec<_> = combo.cards.iter().copied().filter(|name| *name != missing.card).collect();
                let with = format!("With {}", together(&others));
                let line = pick(c, f, &with, Some(&results(combo)), Act::Combos(Step::About(combo)));
                with_node(line, |mut n| (n.padding, n.flex_shrink) = (UiRect::axes(Val::Px(10.0), Val::Px(5.0)), 0.0));
            }
        });
    });
}

fn explain(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, combo: &'static Combo, missing: Option<&'static str>) {
    p.spawn(Node { flex_shrink: 0.0, ..row(10.0) }).with_children(|r| {
        for name in &combo.cards {
            card(r, f, assets, name, SHOWN_W);
        }
    });
    if let Some(missing) = missing {
        p.spawn(note(f, format!("The deck doesn't have {missing}.")));
    }
    let steps = Node {
        flex_grow: 1.0,
        flex_basis: Val::ZERO,
        min_height: Val::ZERO,
        margin: UiRect::top(Val::Px(4.0)),
        overflow: Overflow::scroll_y(),
        ..column(6.0)
    };
    p.spawn((steps, bevy::ui_widgets::ScrollArea, Steps(combo))).with_children(|p| {
        if cfg!(target_arch = "wasm32") {
            p.spawn(body(f, "How it works, step by step, is on its page."));
        }
    });
    p.spawn(Node { flex_shrink: 0.0, margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
        button(r, f, "Back", Look::Primary, Act::Combos(Step::Back));
        if let Some(missing) = missing {
            button(r, f, format!("Add {missing}"), Look::Plain, Act::More(Part::Main, missing));
        }
        button(r, f, "Its Page on Commander Spellbook", Look::Quiet, Act::Combos(Step::Page(combo)));
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use asked::{Asked, tell};

/// How a combo works, from Commander Spellbook.
#[cfg(not(target_arch = "wasm32"))]
mod asked {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use serde::Deserialize;

    use super::*;
    use crate::mana_text::spawn_text;
    use crate::site;

    /// The most an answer takes. One of five cards is about a hundredth of it.
    const MAX_BYTES: u64 = 2 << 20;

    #[derive(PartialEq, Debug)]
    pub(super) struct How {
        /// What there has to be for it.
        pub(super) needs: Vec<String>,
        pub(super) steps: Vec<String>,
    }

    type Answer = Result<How, String>;

    /// What has been asked about, and what has come back: nothing yet, if it is being
    /// looked up.
    #[derive(Resource, Default)]
    pub(in super::super) struct Asked {
        of: HashMap<&'static str, Option<Answer>>,
        back: Arc<Mutex<Vec<(&'static str, Answer)>>>,
    }

    impl Asked {
        fn ask(&mut self, combo: &'static Combo) {
            // Another try, after one that failed.
            if matches!(self.of.get(combo.id()), Some(None | Some(Ok(_)))) {
                return;
            }
            self.of.insert(combo.id(), None);
            let back = self.back.clone();
            std::thread::spawn(move || {
                let answer = site::ask(&combo.about(), MAX_BYTES).map_err(|e| site::why_not("Commander Spellbook", e));
                let unread = || "Commander Spellbook's answer isn't one this version of the game can read.".to_string();
                let answer = answer.and_then(|json| read(&json).ok_or_else(unread));
                if let Ok(mut back) = back.lock() {
                    back.push((combo.id(), answer));
                }
            });
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        uses: Vec<Use>,
        mana_needed: Option<String>,
        easy_prerequisites: Option<String>,
        notable_prerequisites: Option<String>,
        description: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Use {
        card: Named,
        zone_locations: Vec<String>,
        must_be_commander: Option<bool>,
    }

    #[derive(Deserialize)]
    struct Named {
        name: String,
    }

    /// Where a card is to be: "on the battlefield or in your hand".
    fn places(zones: &[String]) -> String {
        let place = |zone: &String| match zone.as_str() {
            "B" => "on the battlefield",
            "H" => "in your hand",
            "G" => "in your graveyard",
            "E" => "in exile",
            "L" => "in your library",
            _ => "in the command zone",
        };
        match zones {
            _ if zones.len() > 4 => "anywhere".into(),
            [] => "at hand".into(),
            [one] => place(one).into(),
            [rest @ .., last] => format!("{} or {}", rest.iter().map(place).collect::<Vec<_>>().join(", "), place(last)),
        }
    }

    pub(super) fn read(json: &[u8]) -> Option<How> {
        let page: Page = serde_json::from_slice(json).ok()?;
        let lines = |text: &str| -> Vec<String> {
            text.lines().map(str::trim).filter(|line| !line.is_empty()).map(String::from).collect()
        };
        let mut whereabouts: Vec<(String, Vec<&str>)> = Vec::new();
        for piece in &page.uses {
            let mut place = places(&piece.zone_locations);
            if piece.must_be_commander == Some(true) {
                place += ", as your commander";
            }
            match whereabouts.iter_mut().find(|(other, _)| *other == place) {
                Some((_, names)) => names.push(&piece.card.name),
                None => whereabouts.push((place, vec![&piece.card.name])),
            }
        }
        let mut needs: Vec<String> = whereabouts.iter().map(|(place, names)| format!("{} {place}.", crate::ui_kit::all_of(names))).collect();
        for more in [&page.easy_prerequisites, &page.notable_prerequisites].into_iter().flatten() {
            needs.extend(lines(more));
        }
        if let Some(mana) = page.mana_needed.filter(|mana| !mana.trim().is_empty()) {
            needs.push(format!("Mana: {}", mana.trim()));
        }
        let steps = lines(&page.description);
        (!steps.is_empty()).then_some(How { needs, steps })
    }

    /// Ask about the combo that is being explained, and write down what comes back.
    pub(in super::super) fn tell(
        mut commands: Commands,
        fonts: Res<UiFonts>,
        mut asked: ResMut<Asked>,
        explained: Query<(Entity, Ref<Steps>)>,
    ) {
        let back = asked.back.lock().map(|mut back| std::mem::take(&mut *back)).unwrap_or_default();
        let news = !back.is_empty();
        for (id, answer) in back {
            asked.of.insert(id, Some(answer));
        }
        for (place, steps) in &explained {
            if steps.is_added() {
                asked.ask(steps.0);
            } else if !news {
                continue;
            }
            let f = &*fonts;
            commands.entity(place).despawn_related::<Children>().with_children(|p| {
                let line = |p: &mut ChildSpawnerCommands, mark: String, line: &str| {
                    p.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::FlexStart, ..row(8.0) }).with_children(|r| {
                        r.spawn((
                            Node { width: Val::Px(20.0), justify_content: JustifyContent::FlexEnd, flex_shrink: 0.0, ..default() },
                            children![text(f, mark, 14.0, theme::ACCENT_GOLD)],
                        ));
                        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::ZERO, min_width: Val::ZERO, ..default() })
                            .with_children(|r| _ = spawn_text(r, f, line, 14.0, theme::text_body()));
                    });
                };
                match asked.of.get(steps.0.id()).and_then(Option::as_ref) {
                    None => _ = p.spawn(body(f, "Looking up how it works…")),
                    Some(Err(why)) => _ = p.spawn(text(f, why.clone(), 14.0, theme::text_danger())),
                    Some(Ok(how)) => {
                        p.spawn(text(f, "What it takes", 15.0, theme::ACCENT_GOLD));
                        how.needs.iter().for_each(|need| line(p, "·".into(), need));
                        p.spawn(text(f, "How it goes", 15.0, theme::ACCENT_GOLD));
                        how.steps.iter().enumerate().for_each(|(i, step)| line(p, format!("{}.", i + 1), step));
                    }
                }
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_steps_of_a_combo_are_read() {
            let json = br#"{"id":"1-2","status":"OK","uses":[
                {"card":{"id":1,"name":"Krenko, Mob Boss"},"zoneLocations":["B"],"mustBeCommander":false},
                {"card":{"id":2,"name":"Thornbite Staff"},"zoneLocations":["B"],"mustBeCommander":false},
                {"card":{"id":3,"name":"Unearth"},"zoneLocations":["H","G"],"mustBeCommander":false}],
                "manaNeeded":"{1}{R}","easyPrerequisites":"","notablePrerequisites":"Krenko does not have summoning sickness.\n",
                "description":"Activate Krenko by tapping it.\n\nRepeat. "}"#;
            let how = read(json).unwrap();
            let needs = [
                "Krenko, Mob Boss and Thornbite Staff on the battlefield.",
                "Unearth in your hand or in your graveyard.",
                "Krenko does not have summoning sickness.",
                "Mana: {1}{R}",
            ];
            assert_eq!((how.needs, how.steps), (needs.map(String::from).to_vec(), vec!["Activate Krenko by tapping it.".into(), "Repeat.".into()]));
            assert_eq!(read(b"{\"detail\":\"Not found.\"}"), None);
        }
    }
}
