//! CR 123 — stickers (Unfinity): name (123.6), art (123.9), ability (123.7)
//! and power/toughness (123.8) stickers.
//!
//! The data half lives in the base crate because `CardInstance`'s `Deserialize`
//! must rebuild a stickered card. The per-game half — which three sheets each
//! player drew (CR 123.2a/c), the ticket costs — is `game/stickers.rs` in the
//! engine, drawn lazily on a player's first sticker prompt, so a game without
//! sticker cards pays nothing.
//!
//! The sheets are Unfinity's 48 printed inserts (Scryfall set `sunf`), each
//! named for its three name stickers and carrying three unnamed art stickers.
//! Every seat brings all 48 (CR 123.2a's "at least ten, each unique") and
//! draws three at random. What an ability sticker says is `sticker_abilities`.

use crate::card::CardDefinition;
use std::sync::Arc;

/// One sticker sheet: its name, the name stickers on it, its ability stickers
/// as `(ticket cost, text)`, its P/T stickers as `(ticket cost, P, T)`.
#[derive(Debug, Clone, Copy)]
pub struct StickerSheet {
    pub name: &'static str,
    pub name_stickers: [&'static str; 3],
    pub abilities: [(u8, &'static str); 2],
    pub pts: [(u8, i32, i32); 2],
}

/// Stickers per Unfinity sheet: three name, three art, two ability, two P/T.
pub const STICKERS_PER_SHEET: usize = 10;

/// CR 123.2c — a player has access to the stickers on this many sheets.
pub const SHEETS_PER_PLAYER: usize = 3;

/// CR 123.1 — a set of the four kinds of stickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct StickerKinds(pub u8);

impl StickerKinds {
    pub const NAME: Self = Self(1);
    pub const ART: Self = Self(2);
    pub const ABILITY: Self = Self(4);
    pub const PT: Self = Self(8);
    pub const ANY: Self = Self(15);

    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// The sticker-sheet collection every player brings: the Unfinity inserts,
/// in collector-number order. Index = sheet id.
pub const DEFAULT_STICKER_SHEETS: &[StickerSheet] = &[
    StickerSheet {
        name: "Eldrazi Guacamole Tightrope",
        name_stickers: ["Eldrazi", "Guacamole", "Tightrope"],
        abilities: [(2, "Haste"), (5, "You may cast this card from your graveyard by paying 2 life in addition to paying its other costs.")],
        pts: [(2, 1, 4), (3, 5, 3)],
    },
    StickerSheet {
        name: "Trendy Circus Pirate",
        name_stickers: ["Trendy", "Circus", "Pirate"],
        abilities: [(2, "Deathtouch"), (5, "Whenever this creature deals combat damage to a player, create that many 1/1 green Squirrel creature tokens.")],
        pts: [(2, 5, 1), (3, 3, 6)],
    },
    StickerSheet {
        name: "Night Brushwagg Ringmaster",
        name_stickers: ["Night", "Brushwagg", "Ringmaster"],
        abilities: [(2, "Menace"), (3, "Persist")],
        pts: [(2, 2, 3), (6, 10, 10)],
    },
    StickerSheet {
        name: "Urza's Dark Cannonball",
        name_stickers: ["Urza's", "Dark", "Cannonball"],
        abilities: [(2, "Exalted, exalted"), (3, "Shadow")],
        pts: [(2, 1, 5), (4, 7, 4)],
    },
    StickerSheet {
        name: "Misunderstood Trapeze Elf",
        name_stickers: ["Misunderstood", "Trapeze", "Elf"],
        abilities: [(2, "Whenever you cast a spell, this creature gets +X/+X until end of turn, where X is the amount of generic mana in that spell's mana cost."), (3, "Hexproof")],
        pts: [(2, 4, 2), (4, 6, 6)],
    },
    StickerSheet {
        name: "Zombie Cheese Magician",
        name_stickers: ["Zombie", "Cheese", "Magician"],
        abilities: [(2, "First strike"), (4, "Whenever this creature deals combat damage to a player, draw that many cards.")],
        pts: [(2, 3, 3), (3, 6, 2)],
    },
    StickerSheet {
        name: "Carnival Elephant Meteor",
        name_stickers: ["Carnival", "Elephant", "Meteor"],
        abilities: [(2, "Sacrifice this permanent: Draw two cards."), (3, "Whenever this creature attacks, proliferate.")],
        pts: [(2, 4, 1), (5, 8, 7)],
    },
    StickerSheet {
        name: "Happy Dead Squirrel",
        name_stickers: ["Happy", "Dead", "Squirrel"],
        abilities: [(2, "{T}: Add {C}{C}. Spend this mana only to cast noncreature spells."), (3, "Infect")],
        pts: [(2, 3, 2), (4, 4, 7)],
    },
    StickerSheet {
        name: "Slimy Burrito Illusion",
        name_stickers: ["Slimy", "Burrito", "Illusion"],
        abilities: [(2, "Bushido 2"), (3, "Double strike")],
        pts: [(2, 2, 4), (4, 5, 6)],
    },
    StickerSheet {
        name: "Spooky Clown Mox",
        name_stickers: ["Spooky", "Clown", "Mox"],
        abilities: [(2, "Vigilance"), (4, "{1}, {T}: Tap target creature.")],
        pts: [(2, 1, 5), (3, 5, 4)],
    },
    StickerSheet {
        name: "Mystic Doom Sandwich",
        name_stickers: ["Mystic", "Doom", "Sandwich"],
        abilities: [(2, "Lifelink"), (3, "This creature must be blocked if able. Whenever this creature becomes blocked, it gets +1/+1 until end of turn for each creature blocking it.")],
        pts: [(2, 1, 4), (5, 6, 8)],
    },
    StickerSheet {
        name: "Narrow-Minded Baloney Fireworks",
        name_stickers: ["Narrow-Minded", "Baloney", "Fireworks"],
        abilities: [(2, "Whenever this creature attacks, you gain 2 life."), (3, "Vigilance, reach")],
        pts: [(2, 2, 4), (5, 7, 7)],
    },
    StickerSheet {
        name: "Unsanctioned Ancient Juggler",
        name_stickers: ["Unsanctioned", "Ancient", "Juggler"],
        abilities: [(2, "Whenever this creature attacks, bolster 1."), (4, "Indestructible")],
        pts: [(2, 3, 2), (3, 5, 4)],
    },
    StickerSheet {
        name: "Deep-Fried Plague Myr",
        name_stickers: ["Deep-Fried", "Plague", "Myr"],
        abilities: [(2, "Whenever this creature attacks, scry 1."), (3, "Whenever this permanent leaves the battlefield, you may destroy target artifact or enchantment.")],
        pts: [(3, 4, 5), (4, 8, 4)],
    },
    StickerSheet {
        name: "Contortionist Otter Storm",
        name_stickers: ["Contortionist", "Otter", "Storm"],
        abilities: [(2, "{T}: Target creature gains haste until end of turn."), (4, "Deathtouch, lifelink")],
        pts: [(2, 5, 1), (3, 3, 5)],
    },
    StickerSheet {
        name: "Sticky Kavu Daredevil",
        name_stickers: ["Sticky", "Kavu", "Daredevil"],
        abilities: [(2, "Whenever this permanent dies, you may return target creature to its owner's hand."), (4, "Whenever this creature attacks, creatures you control get +1/+1 until end of turn.")],
        pts: [(2, 3, 3), (3, 2, 6)],
    },
    StickerSheet {
        name: "Goblin Coward Parade",
        name_stickers: ["Goblin", "Coward", "Parade"],
        abilities: [(2, "Mentor"), (3, "When this permanent leaves the battlefield, you may destroy target creature with power 4 or greater.")],
        pts: [(2, 2, 3), (4, 8, 4)],
    },
    StickerSheet {
        name: "Phyrexian Midway Bamboozle",
        name_stickers: ["Phyrexian", "Midway", "Bamboozle"],
        abilities: [(2, "Whenever this creature attacks, you get {TK}."), (3, "Undying")],
        pts: [(2, 4, 2), (5, 6, 9)],
    },
    StickerSheet {
        name: "Eternal Acrobat Toast",
        name_stickers: ["Eternal", "Acrobat", "Toast"],
        abilities: [(2, "Whenever this creature deals combat damage to a player, exile target creature you control, then return it to the battlefield under its owner's control."), (3, "{T}: Untap another target permanent.")],
        pts: [(3, 4, 4), (5, 7, 8)],
    },
    StickerSheet {
        name: "Jetpack Death Seltzer",
        name_stickers: ["Jetpack", "Death", "Seltzer"],
        abilities: [(2, "Trample"), (3, "{3}: Monstrosity 3.")],
        pts: [(3, 2, 7), (4, 6, 5)],
    },
    StickerSheet {
        name: "Demonic Tourist Laser",
        name_stickers: ["Demonic", "Tourist", "Laser"],
        abilities: [(2, "Outlast {1}"), (3, "When this permanent dies, you get seven {TK}.")],
        pts: [(2, 1, 4), (5, 9, 6)],
    },
    StickerSheet {
        name: "Cursed Firebreathing Yogurt",
        name_stickers: ["Cursed", "Firebreathing", "Yogurt"],
        abilities: [(2, "Prowess, prowess"), (5, "{2}, {T}: This permanent deals 2 damage to any target.")],
        pts: [(2, 4, 2), (4, 4, 8)],
    },
    StickerSheet {
        name: "Ancestral Hot Dog Minotaur",
        name_stickers: ["Ancestral", "Hot Dog", "Minotaur"],
        abilities: [(2, "Afflict 2"), (3, "Flying")],
        pts: [(2, 1, 4), (5, 8, 6)],
    },
    StickerSheet {
        name: "Familiar Beeble Mascot",
        name_stickers: ["Familiar", "Beeble", "Mascot"],
        abilities: [(2, "Whenever this creature attacks, untap target permanent."), (4, "Whenever a creature enters under your control, creatures you control get +1/+1 until end of turn.")],
        pts: [(2, 2, 3), (3, 5, 3)],
    },
    StickerSheet {
        name: "Giant Mana Cake",
        name_stickers: ["Giant", "Mana", "Cake"],
        abilities: [(2, "When this permanent leaves the battlefield, create two Food tokens."), (4, "When this permanent dies, destroy target nonland permanent.")],
        pts: [(2, 3, 3), (3, 6, 2)],
    },
    StickerSheet {
        name: "Snazzy Aether Homunculus",
        name_stickers: ["Snazzy", "Aether", "Homunculus"],
        abilities: [(2, "{1}: Target creature gains all creature types until end of turn."), (3, "Magecraft — Whenever you cast or copy an instant or sorcery spell, draw a card.")],
        pts: [(2, 2, 4), (5, 8, 7)],
    },
    StickerSheet {
        name: "Squid Fire Knight",
        name_stickers: ["Squid", "Fire", "Knight"],
        abilities: [(2, "{T}: The next time target player would roll one or more dice this turn, instead they roll that many dice plus one, then you choose one of those rolls to ignore."), (3, "Protection from odd mana values")],
        pts: [(2, 4, 1), (4, 6, 6)],
    },
    StickerSheet {
        name: "Cool Fluffy Loxodon",
        name_stickers: ["Cool", "Fluffy", "Loxodon"],
        abilities: [(2, "When this permanent leaves the battlefield, draw a card."), (5, "Whenever a creature enters under your control, this permanent becomes a 13/13 Eldrazi creature in addition to its other types until end of turn.")],
        pts: [(2, 4, 2), (4, 5, 6)],
    },
    StickerSheet {
        name: "Space Fungus Snickerdoodle",
        name_stickers: ["Space", "Fungus", "Snickerdoodle"],
        abilities: [(2, "Skulk"), (3, "Battle cry")],
        pts: [(2, 3, 2), (5, 6, 8)],
    },
    StickerSheet {
        name: "Playable Delusionary Hydra",
        name_stickers: ["Playable", "Delusionary", "Hydra"],
        abilities: [(2, "{T}: Draw a card, then discard a card."), (4, "Whenever this creature attacks, you gain 3 life and draw a card.")],
        pts: [(2, 1, 5), (3, 4, 4)],
    },
    StickerSheet {
        name: "Wrinkly Monkey Shenanigans",
        name_stickers: ["Wrinkly", "Monkey", "Shenanigans"],
        abilities: [(2, "{1}: Target creature can't block this creature this turn."), (4, "Morbid — At the beginning of each end step, if a creature died this turn and this permanent is a creature, put a -1/-1 counter on this permanent and draw a card.")],
        pts: [(2, 2, 4), (3, 7, 2)],
    },
    StickerSheet {
        name: "Geek Lotus Warrior",
        name_stickers: ["Geek", "Lotus", "Warrior"],
        abilities: [(2, "{2}: This creature gets +2/+0 until end of turn."), (4, "Whenever a creature enters under your control, this permanent deals 2 damage to target player.")],
        pts: [(2, 4, 1), (3, 3, 6)],
    },
    StickerSheet {
        name: "Primal Elder Kitty",
        name_stickers: ["Primal", "Elder", "Kitty"],
        abilities: [(2, "{1}: This creature gets +1/-1 until end of turn."), (3, "When this creature dies, you may put X +1/+1 counters on target creature, where X is this creature's power.")],
        pts: [(2, 5, 1), (4, 4, 7)],
    },
    StickerSheet {
        name: "Sassy Gremlin Blood",
        name_stickers: ["Sassy", "Gremlin", "Blood"],
        abilities: [(2, "Whenever this creature attacks, create a Treasure token."), (5, "{3}: Target creature gains flying until end of turn.")],
        pts: [(2, 3, 2), (6, 10, 10)],
    },
    StickerSheet {
        name: "Yawgmoth Merfolk Soul",
        name_stickers: ["Yawgmoth", "Merfolk", "Soul"],
        abilities: [(2, "When this permanent leaves the battlefield, target player discards a card."), (5, "When this permanent leaves the battlefield, create five 1/1 white Clown Robot artifact creature tokens.")],
        pts: [(2, 3, 3), (4, 6, 5)],
    },
    StickerSheet {
        name: "Unassuming Gelatinous Serpent",
        name_stickers: ["Unassuming", "Gelatinous", "Serpent"],
        abilities: [(2, "When this permanent dies, return target noncreature, nonland card from your graveyard to your hand."), (4, "Whenever this creature deals combat damage to a player, that player mills twice that many cards.")],
        pts: [(2, 2, 3), (3, 7, 2)],
    },
    StickerSheet {
        name: "Squishy Sphinx Ninja",
        name_stickers: ["Squishy", "Sphinx", "Ninja"],
        abilities: [(2, "Ward {2}"), (4, "Provoke")],
        pts: [(3, 5, 3), (5, 7, 7)],
    },
    StickerSheet {
        name: "Unique Charmed Pants",
        name_stickers: ["Unique", "Charmed", "Pants"],
        abilities: [(2, "{T}: Add one mana of any color."), (3, "Whenever this creature attacks, if it's not a Brushwagg, it gets +X/+0 until end of turn, where X is the number of supertypes, card types, and subtypes it has.")],
        pts: [(2, 5, 1), (4, 4, 8)],
    },
    StickerSheet {
        name: "Unhinged Beast Hunt",
        name_stickers: ["Unhinged", "Beast", "Hunt"],
        abilities: [(2, "{T}: You gain 1 life."), (4, "Whenever this creature attacks, tap each creature an opponent controls with the same power and/or same toughness as this creature.")],
        pts: [(2, 4, 1), (3, 2, 6)],
    },
    StickerSheet {
        name: "Wild Ogre Bupkis",
        name_stickers: ["Wild", "Ogre", "Bupkis"],
        abilities: [(2, "Whenever this creature attacks, put a +1/+1 counter on it."), (3, "Metalcraft — This permanent has protection from noncreature permanents as long as you control three or more artifacts.")],
        pts: [(2, 5, 1), (4, 7, 4)],
    },
    StickerSheet {
        name: "Notorious Sliver War",
        name_stickers: ["Notorious", "Sliver", "War"],
        abilities: [(2, "{5}: Creatures you control get +1/+1 until end of turn."), (3, "Protection from creatures with two or more creature types")],
        pts: [(2, 3, 3), (5, 9, 6)],
    },
    StickerSheet {
        name: "Weird Angel Flame",
        name_stickers: ["Weird", "Angel", "Flame"],
        abilities: [(2, "Heroic — Whenever you cast a spell that targets this permanent, put two +1/+1 counters on it."), (3, "Protection from even mana values")],
        pts: [(2, 2, 3), (5, 7, 8)],
    },
    StickerSheet {
        name: "Vampire Champion Fury",
        name_stickers: ["Vampire", "Champion", "Fury"],
        abilities: [(2, "Hellbent — This creature gets +3/+3 as long as you have no cards in hand."), (4, "{2}, Sacrifice this creature: It deals X damage divided as you choose among any number of target creatures, where X is its power.")],
        pts: [(2, 1, 5), (3, 6, 3)],
    },
    StickerSheet {
        name: "Trained Blessed Mind",
        name_stickers: ["Trained", "Blessed", "Mind"],
        abilities: [(2, "{T}: Exile target card from a graveyard."), (3, "Threshold — As long as seven or more cards are in your graveyard, this creature gets +4/+0 and has trample.")],
        pts: [(2, 4, 2), (5, 6, 9)],
    },
    StickerSheet {
        name: "Unglued Pea-Brained Dinosaur",
        name_stickers: ["Unglued", "Pea-Brained", "Dinosaur"],
        abilities: [(2, "{T}: Add {2}. Spend this mana only to cast creature spells."), (4, "At the beginning of combat on your turn, target noncreature artifact you control becomes a 4/4 artifact creature with flying until end of turn.")],
        pts: [(2, 2, 4), (5, 8, 6)],
    },
    StickerSheet {
        name: "Elemental Time Flamingo",
        name_stickers: ["Elemental", "Time", "Flamingo"],
        abilities: [(2, "Exile this permanent: You may cast target nonland card from your graveyard this turn."), (4, "Whenever a creature you control dies, each opponent loses 1 life and you gain 1 life.")],
        pts: [(2, 1, 5), (3, 5, 4)],
    },
    StickerSheet {
        name: "Unstable Robot Dragon",
        name_stickers: ["Unstable", "Robot", "Dragon"],
        abilities: [(2, "{1}: Switch this creature's power and toughness until end of turn."), (4, "Whenever this creature attacks, it gets +5/+5 until end of turn.")],
        pts: [(2, 3, 2), (3, 2, 7)],
    },
    StickerSheet {
        name: "Werewolf Lightning Mage",
        name_stickers: ["Werewolf", "Lightning", "Mage"],
        abilities: [(2, "Landfall — Whenever a land enters under your control, put a +1/+1 counter on this permanent."), (4, "Whenever a creature blocks this creature, that creature gets -4/-4 until end of turn.")],
        pts: [(2, 4, 1), (3, 3, 5)],
    },
];

/// A sticker's identity: `sheet * STICKERS_PER_SHEET + slot`, slots 0-2 name,
/// 3-5 art, 6-7 ability, 8-9 P/T. CR 123.3a — two stickers are never the same
/// sticker even with the same text; the id is the sticker.
pub type StickerId = u16;

fn sheet_and_slot(id: StickerId) -> (Option<&'static StickerSheet>, usize) {
    (DEFAULT_STICKER_SHEETS.get(id as usize / STICKERS_PER_SHEET), id as usize % STICKERS_PER_SHEET)
}

/// The ids of the stickers of `kinds` on `sheet`.
pub fn stickers_on_sheet(sheet: u8, kinds: StickerKinds) -> impl Iterator<Item = StickerId> {
    let base = sheet as usize * STICKERS_PER_SHEET;
    (base..base + STICKERS_PER_SHEET).map(|i| i as StickerId).filter(move |id| kinds.meets(sticker_kind(*id)))
}

/// CR 123.1 — which of the four kinds sticker `id` is.
pub fn sticker_kind(id: StickerId) -> StickerKinds {
    match id as usize % STICKERS_PER_SHEET {
        0..=2 => StickerKinds::NAME,
        3..=5 => StickerKinds::ART,
        6 | 7 => StickerKinds::ABILITY,
        _ => StickerKinds::PT,
    }
}

/// The word printed on name sticker `id` (`""` for any other sticker).
pub fn name_sticker_text(id: StickerId) -> &'static str {
    match sheet_and_slot(id) {
        (Some(s), slot @ 0..=2) => s.name_stickers[slot],
        _ => "",
    }
}

/// CR 123.8 — the numbers on P/T sticker `id`.
pub fn sticker_pt(id: StickerId) -> Option<(i32, i32)> {
    match sheet_and_slot(id) {
        (Some(s), slot @ 8..=9) => Some((s.pts[slot - 8].1, s.pts[slot - 8].2)),
        _ => None,
    }
}

/// CR 123.3c — what sticker `id` costs in tickets (name and art: nothing).
pub fn ticket_cost(id: StickerId) -> u32 {
    match sheet_and_slot(id) {
        (Some(s), slot @ 6..=7) => s.abilities[slot - 6].0 as u32,
        (Some(s), slot @ 8..=9) => s.pts[slot - 8].0 as u32,
        _ => 0,
    }
}

/// How sticker `id` reads on a ballot.
pub fn sticker_label(id: StickerId) -> String {
    let (Some(s), slot) = sheet_and_slot(id) else { return String::new() };
    match slot {
        0..=2 => s.name_stickers[slot].to_string(),
        3..=5 => format!("Art sticker ({} #{})", s.name, slot - 2),
        6 | 7 => format!("{{{}TK}} {}", s.abilities[slot - 6].0, s.abilities[slot - 6].1),
        _ => format!("{{{}TK}} {}/{}", s.pts[slot - 8].0, s.pts[slot - 8].1, s.pts[slot - 8].2),
    }
}

/// CR 123.6-123.8 — `base`, an object's copiable values, under the stickers on
/// it (`(sticker, name position)`, timestamp order) and the ability stickers
/// it borrows (Pin Collection). [`CardDefinition::copiable`] gives `base` back.
pub fn stickered(
    base: Arc<CardDefinition>,
    stickers: &[(StickerId, u8)],
    borrowed: &[StickerId],
) -> Arc<CardDefinition> {
    let mut def = (*base).clone();
    let names: Vec<(StickerId, u8)> =
        stickers.iter().copied().filter(|(id, _)| sticker_kind(*id) == StickerKinds::NAME).collect();
    if !names.is_empty() {
        def.name = crate::static_str_serde::intern(stickered_name(base.name, &names));
    }
    for id in stickers.iter().map(|(id, _)| *id).chain(borrowed.iter().copied()) {
        print_sticker(&mut def, id);
    }
    def.unstickered = Some((base, (stickers.len() + borrowed.len()) as u8));
    Arc::new(def)
}

/// Write what an ability or P/T sticker does to its host into `def`. The name
/// needs every name sticker at once ([`stickered`]).
pub fn print_sticker(def: &mut CardDefinition, id: StickerId) {
    if let Some((p, t)) = sticker_pt(id) {
        // CR 123.8 — on a creature, or a creature or Vehicle card. CR 604.3 —
        // it overrides a characteristic-defining ability (layer 7b over 7a).
        if def.is_creature() || def.is_vehicle() {
            (def.power, def.toughness) = (p, t);
            def.dynamic_pt = None;
        }
    } else if sticker_kind(id) == StickerKinds::ABILITY {
        crate::sticker_abilities::print_ability(def, id);
    }
}

/// CR 123.6e — the number of different vowels (A, E, I, O, U, Y; case-
/// insensitive) on a name sticker's text.
pub fn unique_vowels(text: &str) -> u32 {
    let mut seen = 0u8;
    for ch in text.chars() {
        let bit = match ch.to_ascii_lowercase() {
            'a' => 1,
            'e' => 2,
            'i' => 4,
            'o' => 8,
            'u' => 16,
            'y' => 32,
            _ => 0,
        };
        seen |= bit;
    }
    seen.count_ones()
}

/// CR 123.6a — a blank line ("_____") is not a word.
fn is_blank(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c == '_')
}

/// CR 123.6b — the position the engine picks for a new name sticker on an
/// object named `name`: where its first blank line sits (the spot a
/// "_____" card prints for the sticker), else the end of the name. Counted
/// in words (CR 123.6a), so blanks don't count.
pub fn default_name_sticker_position(name: &str) -> u8 {
    let mut words = 0u8;
    for w in name.split_whitespace() {
        if is_blank(w) {
            return words;
        }
        words = words.saturating_add(1);
    }
    words
}

/// CR 123.6b/c — `printed` with each `(sticker, position)` added in
/// timestamp order. A sticker goes after `position` words (blanks don't
/// count), or at the end if the name has fewer words; one that lands on a
/// blank line fills it. Other words are never modified or removed.
pub fn stickered_name(printed: &str, stickers: &[(StickerId, u8)]) -> String {
    let mut words: Vec<&str> = printed.split_whitespace().collect();
    for &(id, pos) in stickers {
        let text = name_sticker_text(id);
        // Index in `words` just after `pos` real words.
        let mut real = 0usize;
        let mut at = words.len();
        for (i, w) in words.iter().enumerate() {
            if real == pos as usize {
                at = i;
                break;
            }
            if !is_blank(w) {
                real += 1;
            }
        }
        // CR 123.6a — a multi-word sticker ("Hot Dog") adds that many words.
        if words.get(at).is_some_and(|w| is_blank(w)) {
            words.remove(at);
        }
        for (k, w) in text.split_whitespace().enumerate() {
            words.insert(at + k, w);
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_vowels_counts_each_vowel_once_including_y() {
        assert_eq!(unique_vowels("Audacious"), 4); // a u i o
        assert_eq!(unique_vowels("Mysterious"), 5); // y e i o u
        assert_eq!(unique_vowels("Spry"), 1);
        assert_eq!(unique_vowels("EERIE"), 2);
    }

    #[test]
    fn a_sticker_fills_the_blank_else_goes_where_placed() {
        // "Eldrazi" is sticker 0, "Tightrope" is sticker 2.
        let pos = default_name_sticker_position("_____ Goblin");
        assert_eq!(pos, 0);
        assert_eq!(stickered_name("_____ Goblin", &[(0, pos)]), "Eldrazi Goblin");
        assert_eq!(default_name_sticker_position("Bear Cub"), 2);
        assert_eq!(stickered_name("Bear Cub", &[(2, 2)]), "Bear Cub Tightrope");
        assert_eq!(stickered_name("Bear Cub", &[(2, 1)]), "Bear Tightrope Cub");
        assert_eq!(stickered_name("Bear Cub", &[(2, 9)]), "Bear Cub Tightrope");
    }

    /// CR 123.6a — "Hot Dog" is two words: it fills a blank as two, and a
    /// later sticker placed after one word lands between them.
    #[test]
    fn a_two_word_sticker_counts_as_two_words() {
        let hot_dog = 22 * STICKERS_PER_SHEET as StickerId + 1;
        assert_eq!(name_sticker_text(hot_dog), "Hot Dog");
        assert_eq!(stickered_name("_____ Goblin", &[(hot_dog, 0)]), "Hot Dog Goblin");
        assert_eq!(stickered_name("_____ Goblin", &[(hot_dog, 0), (0, 1)]), "Hot Eldrazi Dog Goblin");
    }
}
