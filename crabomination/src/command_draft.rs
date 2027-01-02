//! A Commander draft, as Commander Legends had it: eight players open three packs of twenty
//! cards each, take two at a time and pass the rest on. Everyone builds a deck of sixty
//! or more around a legend they drafted, with as many copies of a card as they
//! have. Then they play at tables of four, each with 40 life.
//!
//! Any two legends of one color each may lead a deck together
//! ([`CommanderKind::may_pair`]), and everyone has [`SPARE`] besides, so that there
//! always is a deck to build.

use std::sync::LazyLock;

use rand::rngs::StdRng;
use rand::{Rng, RngExt, SeedableRng};

use crate::boosters::{self, SetCode};
use crate::command_decks;
use crate::cube::{CardFactory, card_brief, card_def};
use crate::decklist::CommanderList;
use crate::draft::{DraftPod, DraftPool, POD_SIZE, PickAction};
use crate::format::CommanderKind;
use crate::mana::{Color, ColorSet};

/// How many cards a pack has, and how many of them one takes before it goes on.
pub const PACK: usize = 20;
pub const AT_ONCE: usize = 2;

/// How many cards of a deck are lands.
const LANDS: usize = 24;
/// At a table there are so many.
pub const TABLE: usize = 4;

/// Of no color and of one that its player chooses, and it goes with others like it.
pub const SPARE: &str = "The Prismatic Piper";

/// The sets that were made for it, the newest first.
const SETS: [&str; 3] = ["cmm", "clb", "cmr"];

/// Out of twenty legends, so many are uncommon, rare and mythic rare.
const LEGEND_ODDS: [u32; 3] = [13, 5, 2];

/// A set's cards by where they are in a pack.
struct Sheets {
    code: SetCode,
    /// Uncommon, rare and mythic rare.
    legends: [Vec<CardFactory>; 3],
    /// What goes beside a legend that chooses one.
    backgrounds: Vec<CardFactory>,
    common: Vec<CardFactory>,
    uncommon: Vec<CardFactory>,
    /// Rare and mythic rare.
    rare: [Vec<CardFactory>; 2],
}

static SHEETS: LazyLock<Vec<Sheets>> = LazyLock::new(|| {
    sets().filter_map(boosters::of).map(sheets).collect()
});

fn sheets(set: &'static boosters::Boosters) -> Sheets {
    let leads = |card: &CardFactory| CommanderKind::Draft.leads(card_def(*card));
    let split = |sheet: &[CardFactory]| sheet.iter().copied().partition::<Vec<_>, _>(leads);
    let [(mut commons, common), (mut uncommons, uncommon), (rares, rare), (mythics, mythic)] =
        [&set.common, &set.uncommon, &set.rare, &set.mythic].map(|sheet| split(sheet));
    uncommons.append(&mut commons);
    let mut backgrounds = Vec::new();
    let legends = [uncommons, rares, mythics].map(|mut sheet| {
        backgrounds.extend(sheet.extract_if(.., |card| !card_def(*card).is_creature() && card_def(*card).is_enchantment()));
        sheet
    });
    Sheets { code: set.code(), legends, backgrounds, common, uncommon, rare: [rare, mythic] }
}

/// The sets to draft it with, the newest first.
pub fn sets() -> impl Iterator<Item = SetCode> {
    SETS.iter().filter_map(|code| SetCode::new(code)).filter(|code| boosters::of(*code).is_some())
}

/// The newest of them.
pub fn newest() -> SetCode {
    sets().next().expect("the game has their cards")
}

/// The one of them that is meant by `code`, or the newest.
pub fn set(code: SetCode) -> SetCode {
    sets().find(|one| *one == code).unwrap_or_else(newest)
}

/// The one of them that most of these cards are from.
pub fn set_of(cards: &[CardFactory]) -> SetCode {
    let here = |code: SetCode| {
        let Some(set) = boosters::of(code) else { return 0 };
        let sheets = [&set.common, &set.uncommon, &set.rare, &set.mythic];
        cards.iter().filter(|card| sheets.iter().any(|sheet| sheet.contains(card))).count()
    };
    sets().map(|code| (here(code), code)).reduce(|best, next| if next.0 > best.0 { next } else { best }).map_or_else(newest, |(_, code)| code)
}

/// One pack: a rare card, two legends, or one and a Background where the set has them, three
/// uncommons, commons, and last one of any kind.
pub fn roll<R: Rng>(code: SetCode, rng: &mut R) -> Vec<CardFactory> {
    let Some(one) = SHEETS.iter().find(|one| one.code == code) else { return Vec::new() };
    let mut pack: Vec<CardFactory> = Vec::with_capacity(PACK);
    let mut draw = |sheet: &[CardFactory], rng: &mut R| {
        let left: Vec<CardFactory> = sheet.iter().copied().filter(|card| !pack.contains(card)).collect();
        if !left.is_empty() {
            pack.push(left[rng.random_range(0..left.len())]);
        }
    };
    let legend = |rng: &mut R| {
        let mut at = rng.random_range(0..LEGEND_ODDS.iter().sum());
        let sheet = LEGEND_ODDS.iter().position(|odds| {
            let here = at < *odds;
            at = at.saturating_sub(*odds);
            here
        });
        &one.legends[sheet.unwrap_or(0)]
    };
    let rare = |rng: &mut R| &one.rare[usize::from(rng.random_range(0..8) == 0)];
    draw(rare(rng), rng);
    draw(legend(rng), rng);
    draw(if one.backgrounds.is_empty() { legend(rng) } else { &one.backgrounds }, rng);
    (0..3).for_each(|_| draw(&one.uncommon, rng));
    (0..13).for_each(|_| draw(&one.common, rng));
    let last = match rng.random_range(0..10) {
        0 => rare(rng),
        1..=3 => &one.uncommon,
        4 => legend(rng),
        _ => &one.common,
    };
    draw(last, rng);
    pack
}

/// The draft of that set's packs.
pub fn pod(code: SetCode) -> DraftPod {
    DraftPod::new(DraftPool::Command(set(code)))
}

/// All that someone with these picks may build with, basic lands aside.
pub fn pool(picks: &[CardFactory]) -> Vec<CardFactory> {
    let spare = crate::card_registry::factory_by_name(SPARE).expect("the catalog has it");
    picks.iter().copied().chain([spare]).collect()
}

/// What a card adds to a deck, above nothing at all.
fn worth(card: CardFactory) -> f32 {
    let brief = card_brief(card);
    (1.0 + crate::deck_odds::card_worth(false, card_def(card)) + 0.03 * (brief.base_score + brief.quality) as f32).max(0.0)
}

/// Who could lead a deck, and the colors that it may have then.
struct Lead {
    who: Vec<CardFactory>,
    colors: ColorSet,
}

fn leads(pool: &[CardFactory]) -> Vec<Lead> {
    let kind = CommanderKind::Draft;
    let mut legends: Vec<CardFactory> = pool.iter().copied().filter(|card| kind.leads(card_def(*card))).collect();
    legends.sort_by_key(|card| card_def(*card).name);
    legends.dedup_by_key(|card| card_def(*card).name);
    let mut all = Vec::new();
    for (at, one) in legends.iter().enumerate() {
        let a = card_def(*one);
        let pairs = legends[at + 1..].iter().filter(|other| kind.may_pair(a, card_def(**other)));
        // A Background leads nothing by itself.
        let alone = crate::format::is_legal_commander(a).then(|| vec![*one]);
        for who in alone.into_iter().chain(pairs.map(|other| vec![*one, *other])) {
            let defs: Vec<_> = who.iter().map(|card| card_def(*card)).collect();
            let colors = who.iter().fold(ColorSet::empty(), |all, card| all.union(card_brief(*card).identity()));
            if defs.iter().any(|def| def.name == SPARE) {
                // It is of any color that the others aren't.
                let more = Color::ALL.into_iter().filter(|color| !colors.contains(*color));
                all.extend(more.map(|color| Lead { who: who.clone(), colors: colors.union([color].into_iter().collect()) }));
            } else {
                all.push(Lead { who, colors });
            }
        }
    }
    all
}

/// The best there is to lead a deck of these cards: with the most, and the best, that it
/// can have. `who`: if they are to do it, in the best colors for them.
fn best_lead(pool: &[CardFactory], who: &[CardFactory]) -> Option<Lead> {
    let mut cards: Vec<(f32, ColorSet)> = pool
        .iter()
        .filter(|card| !card_def(**card).is_land())
        .map(|card| (worth(*card), card_brief(*card).identity()))
        .collect();
    cards.sort_by(|a, b| b.0.total_cmp(&a.0));
    let value = |lead: &Lead| {
        let fits = cards.iter().filter(|(_, colors)| colors.is_subset_of(lead.colors));
        // The spare one does nothing, for whoever has nobody else.
        let own = |card: &CardFactory| if card_def(*card).name == SPARE { -1.0 } else { worth(*card) };
        let own: f32 = lead.who.iter().map(own).sum::<f32>() / lead.who.len() as f32;
        // With three colors or more its lands are worse.
        let many = lead.colors.len().saturating_sub(2) as f32;
        fits.take(60 - LANDS).map(|(worth, _)| worth).sum::<f32>() + 2.0 * own - 2.5 * many
    };
    let named = |cards: &[CardFactory]| {
        let mut names: Vec<_> = cards.iter().map(|card| card_def(*card).name).collect();
        names.sort_unstable();
        names
    };
    let asked = named(who);
    let all = leads(pool).into_iter().filter(|lead| who.is_empty() || named(&lead.who) == asked);
    let all = all.map(|lead| (value(&lead), lead));
    all.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, lead)| lead)
}

/// The deck that a bot builds of `pool`, which always is the same one.
pub fn build(pool: &[CardFactory]) -> CommanderList {
    build_for(pool, &[])
}

/// The same with `who` to lead it, if that is anyone. Of those who can't, it is empty.
pub fn build_for(pool: &[CardFactory], who: &[CardFactory]) -> CommanderList {
    finish(pool, who, &[])
}

/// And with as many of the cards that it `has` already as there is room for.
pub fn finish(pool: &[CardFactory], who: &[CardFactory], has: &[CardFactory]) -> CommanderList {
    let seed = pool.iter().flat_map(|card| card_def(*card).name.bytes()).fold(7u64, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
    let Some(Lead { who, colors }) = best_lead(pool, who) else { return CommanderList { commanders: Vec::new(), main: Vec::new() } };
    // The spare one is there to lead, and no good for more.
    let rest: Vec<CardFactory> = pool.iter().copied().filter(|card| card_def(*card).name != SPARE).collect();
    command_decks::out_of(&rest, who, colors, has, (60, LANDS), &mut StdRng::seed_from_u64(seed))
}

/// How much a bot with these `picks` wants each card of `pack`.
pub fn wants(pack: &[CardFactory], picks: &[CardFactory]) -> Vec<f32> {
    let legends = picks.iter().filter(|card| crate::format::is_legal_commander(card_def(**card))).count();
    // By the second pack a deck should be one.
    let sure = (picks.len() as f32 / 20.0).min(1.0);
    let plan = best_lead(picks, &[]).filter(|_| picks.len() >= 4);
    let want = |card: &CardFactory| {
        let def = card_def(*card);
        let colors = card_brief(*card).identity();
        let leads = crate::format::is_legal_commander(def);
        let fit = match &plan {
            Some(plan) if colors.is_subset_of(plan.colors) => 0.9 * sure,
            Some(_) => -0.3 * sure,
            None => 0.0,
        };
        let of_many = 0.15 * colors.len().saturating_sub(1) as f32;
        let legend = if leads { 2.4 / (2.0 + legends as f32) } else { 0.0 };
        let land = if def.is_land() { 0.4 } else { 0.0 };
        worth(*card) + fit + legend - of_many - land
    };
    pack.iter().map(want).collect()
}

/// What a bot takes from `pack`.
pub(crate) fn bot_picks(pack: &[CardFactory], picks: &[CardFactory]) -> Option<PickAction> {
    let wants = wants(pack, picks);
    let mut order: Vec<usize> = (0..pack.len()).collect();
    order.sort_by(|a, b| wants[*b].total_cmp(&wants[*a]));
    match order[..] {
        [] => None,
        [only] => Some(PickAction::Take(only)),
        [first, second, ..] => Some(PickAction::TakeTwo(first, second)),
    }
}

/// The decks of eight bots that have drafted that set.
pub fn bots(code: SetCode) -> Vec<CommanderList> {
    let mut pod = pod(code);
    while pod.advance_all([]) {}
    (0..POD_SIZE).map(|seat| build(&pool(&pod.picks[seat]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_identity::color_identity;
    use crate::draft::PACKS_PER_SEAT;
    use crate::format::{Deck, validate_command_deck};

    fn names(cards: &[CardFactory]) -> Vec<&'static str> {
        cards.iter().map(|card| card_def(*card).name).collect()
    }

    #[test]
    fn a_pack_has_legends_to_lead_a_deck() {
        let codes: Vec<String> = sets().map(|code| code.as_str().to_string()).collect();
        assert_eq!(codes, SETS);
        let mut rng = StdRng::seed_from_u64(1);
        for code in sets() {
            for _ in 0..20 {
                let pack = roll(code, &mut rng);
                let mut once = names(&pack);
                once.sort_unstable();
                once.dedup();
                assert_eq!((pack.len(), once.len()), (PACK, PACK), "{}", code.title());
                let legends = pack.iter().filter(|card| CommanderKind::Draft.leads(card_def(**card))).count();
                assert!((2..=4).contains(&legends), "{legends} in {}", code.title());
            }
        }
        assert_eq!(set(SetCode::new("zen").unwrap()), sets().next().unwrap());
    }

    /// Two cards at a time, until there are sixty; and everyone has a legal deck of them.
    #[test]
    fn everyone_drafts_a_deck_with_a_commander() {
        for code in sets() {
            let mut pod = DraftPod::seeded(DraftPool::Command(code), 1);
            let mut steps = 1;
            assert_eq!(pod.pack(0).len(), PACK);
            // Of the last ones in a pack, two that are there.
            while pod.advance(0, PickAction::TakeTwo(3, if steps % 2 == 0 { 3 } else { 1 })) {
                steps += 1;
                let of_this_pack = pod.pick_in_round as usize - 1;
                assert_eq!(pod.pack(0).len(), PACK - AT_ONCE * of_this_pack);
            }
            assert_eq!((steps, pod.picks[0].len()), (30, PACKS_PER_SEAT as usize * PACK));
            let (mut colors, mut spare) = (0, 0);
            for (seat, picks) in pod.picks.iter().enumerate() {
                let pool = pool(picks);
                let CommanderList { commanders, main } = build(&pool);
                let defs = |cards: &[CardFactory]| cards.iter().map(|card| card_def(*card).clone()).collect::<Vec<_>>();
                let deck = Deck { main: defs(&main), commanders: defs(&commanders), sideboard: defs(&pool) };
                assert_eq!(validate_command_deck(&deck, CommanderKind::Draft), Ok(()), "{:?}", names(&commanders));
                assert_eq!(main.len() + commanders.len(), 60);
                let lands = main.iter().filter(|card| card_def(**card).is_land()).count();
                // Whoever takes just anything may be short of spells in any two colors.
                let most = if seat == 0 { 40 } else { 32 };
                assert!((24..=most).contains(&lands), "{lands} lands for {:?}", names(&commanders));
                // Nothing that wasn't drafted.
                let mut left = names(&pool);
                for name in names(&commanders).into_iter().chain(names(&main)).filter(|name| !crate::draft::is_free_land(name)) {
                    left.swap_remove(left.iter().position(|one| *one == name).unwrap_or_else(|| panic!("{name} twice")));
                }
                spare += u32::from(names(&commanders).contains(&SPARE));
                assert!(!names(&main).contains(&SPARE));
                colors += deck.commanders.iter().fold(ColorSet::empty(), |all, card| all.union(color_identity(card))).len();
            }
            assert!(colors + spare >= 14, "{colors} colors in eight decks");
            assert!(spare <= 4, "{spare} are led by nobody in particular");
        }
    }

    /// Two of one color each lead together, two of more don't, and whoever has no legend
    /// has one all the same.
    #[test]
    fn nobody_is_without_a_commander() {
        let card = |name| crate::card_registry::factory_by_name(name).unwrap();
        let kind = CommanderKind::Draft;
        let pair = |kind: CommanderKind, a, b| kind.may_pair(card_def(card(a)), card_def(card(b)));
        assert!(pair(kind, "Krenko, Mob Boss", "Talrand, Sky Summoner"));
        assert!(!pair(CommanderKind::Commander, "Krenko, Mob Boss", "Talrand, Sky Summoner"));
        assert!(!pair(kind, "Krenko, Mob Boss", "Niv-Mizzet, Parun") && !pair(kind, "Krenko, Mob Boss", "Krenko, Mob Boss"));
        assert!(pair(kind, SPARE, "Krenko, Mob Boss"));
        let picks = vec![card("Grizzly Bears"); 40];
        let deck = build(&pool(&picks));
        assert_eq!(names(&deck.commanders), [SPARE]);
        assert!(names(&deck.main).iter().all(|name| ["Grizzly Bears", "Forest"].contains(name)));
    }

    /// Whoever it is told to, if they can.
    #[test]
    fn a_deck_is_built_for_who_is_chosen() {
        let card = |name| crate::card_registry::factory_by_name(name).unwrap();
        let (krenko, talrand, bears) = (card("Krenko, Mob Boss"), card("Talrand, Sky Summoner"), card("Grizzly Bears"));
        let all = [vec![krenko, talrand], vec![bears; 30], vec![card("Shock"); 20], vec![card("Opt"); 20]].concat();
        for who in [vec![krenko], vec![talrand], vec![krenko, talrand], vec![talrand, krenko]] {
            let deck = build_for(&all, &who);
            let mut led = names(&deck.commanders);
            let mut asked = names(&who);
            led.sort_unstable();
            asked.sort_unstable();
            assert_eq!(led, asked);
            assert_eq!(names(&deck.main).contains(&"Shock"), asked.contains(&"Krenko, Mob Boss"));
            assert!(!names(&deck.main).contains(&"Grizzly Bears"));
        }
        assert!(build_for(&all, &[bears]).commanders.is_empty());

        // What it has stays, as far as its colors allow.
        let has = vec![card("Shock"); 3];
        let many = |deck: &CommanderList, name| names(&deck.main).iter().filter(|one| **one == name).count();
        let of_two = [all.clone(), vec![card("Lava Spike"); 40]].concat();
        let [without, with] = [&[][..], &has].map(|has| many(&finish(&of_two, &[krenko], has), "Shock"));
        assert!(with >= 3 && without <= with, "{without} and {with}");
        assert_eq!(many(&finish(&of_two, &[talrand], &has), "Shock"), 0);
    }

    /// `cargo test -p crabomination --lib command_draft -- --ignored --nocapture`: what
    /// bots draft, and how their games go.
    #[test]
    #[ignore = "a minute of games, for a look"]
    fn how_bots_do() {
        use crate::pod::SeatDeck;
        use crate::recommend::Pilot;
        use crate::server::EvalWeights;
        std::thread::scope(|scope| {
            for code in sets() {
                let work = move || {
                    let decks = bots(code);
                    for deck in &decks {
                        println!("{}: {} led by {:?}", code.title(), deck.main.len(), names(&deck.commanders));
                        println!("   {}", names(&deck.main).join(", "));
                    }
                    for (at, four) in decks.chunks(TABLE).enumerate() {
                        let seats: Vec<SeatDeck<'_>> = four.iter().map(|d| SeatDeck { commanders: &d.commanders, main: &d.main }).collect();
                        let game = crate::demo::build_commander_pod_seeded(&seats, CommanderKind::Draft, at as u64);
                        assert!(game.players.iter().all(|player| player.life == 40));
                        let pilots = vec![Pilot::Scored(EvalWeights::commander()); TABLE];
                        let end = crate::pod::play_pod_game_observed(&game, &pilots, 20_000, 3, None, None, None);
                        println!("{}, table {at}: {:?} won in {} turns, {} actions", code.title(), end.winner, end.turns, end.actions);
                    }
                };
                std::thread::Builder::new().stack_size(crate::server::ENGINE_STACK_BYTES).spawn_scoped(scope, work).unwrap();
            }
        });
    }
}
