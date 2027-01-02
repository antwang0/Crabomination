//! Jumpstart: nobody builds a deck. Everyone picks two packs of twenty cards, each
//! about one thing and with its own lands, shuffles them together and plays.

use std::sync::{Arc, OnceLock};

use rand::Rng;
use rand::seq::{IteratorRandom, SliceRandom};

use crate::card::CardDefinition;
use crate::catalog;
use crate::cube::{CardFactory, card_arc, card_def};
use crate::game::GameState;
use crate::mana::Color;

/// A pack to choose from.
pub struct Theme {
    pub name: &'static str,
    pub color: Color,
    /// What it has besides its lands. The first is the one on the wrapper.
    pub cards: [&'static str; 12],
}

/// How many basic lands come with them, next to the one that fits both packs.
const BASICS: usize = 7;
/// How many cards a pack has.
pub const PACK: usize = 12 + BASICS + 1;

use Color::{Black, Blue, Green, Red, White};

pub static THEMES: [Theme; 30] = [
    Theme { name: "Angels", color: White, cards: [
        "Serra Angel", "Healer's Hawk", "Youthful Valkyrie", "Segovian Angel", "Inspiring Overseer", "Angel of Vitality",
        "Emancipation Angel", "Seraph of Dawn", "Angel of Mercy", "Archangel of Thune", "Pacifism", "Banishing Light",
    ] },
    Theme { name: "Cats", color: White, cards: [
        "Leonin Warleader", "Savannah Lions", "Sacred Cat", "Leonin Vanguard", "Leonin Skyhunter", "Ajani's Pridemate",
        "Felidar Cub", "Prideful Parent", "Regal Caracal", "Leonin Scimitar", "Raise the Alarm", "Oblivion Ring",
    ] },
    Theme { name: "Knights", color: White, cards: [
        "Knight Exemplar", "Knight of the White Orchid", "Knight of Meadowgrain", "Attended Knight", "Mirran Crusader",
        "Benalish Marshal", "Silverblade Paladin", "Valiant Knight", "Kinsbaile Cavalier", "History of Benalia", "Bonesplitter",
        "Banisher Priest",
    ] },
    Theme { name: "Soldiers", color: White, cards: [
        "Captain of the Watch", "Ballyrush Banneret", "Precinct Captain", "Daring Skyjek", "Attended Knight",
        "Veteran Swordsmith", "Field Marshal", "Preeminent Captain", "Raise the Alarm", "Honor of the Pure", "Path to Exile",
        "Banisher Priest",
    ] },
    Theme { name: "Healers", color: White, cards: [
        "Felidar Sovereign", "Soul Warden", "Soulmender", "Healer's Hawk", "Serra Ascendant", "Ajani's Pridemate",
        "Daxos, Blessed by the Sun", "Impassioned Orator", "Lone Rider", "Angel of Vitality", "Ajani's Welcome", "Pacifism",
    ] },
    Theme { name: "Spirits", color: White, cards: [
        "Selfless Spirit", "Topplegeist", "Doomed Traveler", "Remorseful Cleric", "Kami of Ancient Law", "Chapel Geist",
        "Guardian Seraph", "Emancipation Angel", "Battle Screech", "Triplicate Spirits", "Pacifism", "Oblivion Ring",
    ] },
    Theme { name: "Faeries", color: Blue, cards: [
        "Scion of Oona", "Faerie Miscreant", "Faerie Seer", "Spellstutter Sprite", "Faerie Vandal", "Pestermite",
        "Vendilion Clique", "Mistbind Clique", "Unsummon", "Essence Scatter", "Into the Roil", "Divination",
    ] },
    Theme { name: "Merfolk", color: Blue, cards: [
        "Lord of Atlantis", "Merfolk Looter", "Coral Merfolk", "Silvergill Adept", "Master of the Pearl Trident",
        "Merfolk Trickster", "Kopala, Warden of Waves", "Merrow Reejerey", "Merfolk Sovereign", "Master of Waves",
        "Claustrophobia", "Into the Roil",
    ] },
    Theme { name: "Pirates", color: Blue, cards: [
        "Corsair Captain", "Siren Stormtamer", "Spectral Sailor", "Skyship Plunderer", "Warkite Marauder", "Brineborn Cutthroat",
        "Exclusion Mage", "Riftwing Cloudskate", "Air Elemental", "Opt", "Claustrophobia", "Unsummon",
    ] },
    Theme { name: "Phantoms", color: Blue, cards: [
        "Phantasmal Dragon", "Mausoleum Wanderer", "Phantasmal Bear", "Supreme Phantom", "Rattlechains", "Phantom Warrior",
        "Nebelgast Herald", "Phantom Monster", "Mahamoti Djinn", "Claustrophobia", "Divination", "Unsummon",
    ] },
    Theme { name: "Wizards", color: Blue, cards: [
        "Talrand, Sky Summoner", "Merfolk Looter", "Man-o'-War", "Aether Adept", "Exclusion Mage", "Cloudkin Seer",
        "Murmuring Mystic", "Opt", "Ponder", "Divination", "Counterspell", "Essence Scatter",
    ] },
    Theme { name: "Under the Sea", color: Blue, cards: [
        "Stormtide Leviathan", "Kraken Hatchling", "Wall of Frost", "Windrider Eel", "Serpent of the Endless Sea",
        "Deep-Sea Kraken", "Spawning Kraken", "Slinn Voda, the Rising Deep", "Quest for Ula's Temple",
        "Kiora Bests the Sea God", "Claustrophobia", "Into the Roil",
    ] },
    Theme { name: "Vampires", color: Black, cards: [
        "Vampire Nocturnus", "Vampire of the Dire Moon", "Knight of the Ebon Legion", "Vampire Interloper", "Gifted Aetherborn",
        "Vampire Aristocrat", "Vampire Nighthawk", "Cordial Vampire", "Champion of Dusk", "Sengir Vampire", "Doom Blade",
        "Feast of Blood",
    ] },
    Theme { name: "Zombies", color: Black, cards: [
        "Undead Warchief", "Gravecrawler", "Carrion Feeder", "Infectious Horror", "Lord of the Accursed", "Cemetery Reaper",
        "Fleshbag Marauder", "Nested Ghoul", "Gray Merchant of Asphodel", "Moan of the Unhallowed", "Murder", "Night's Whisper",
    ] },
    Theme { name: "Rats", color: Black, cards: [
        "Marrow-Gnawer", "Typhoid Rats", "Burglar Rat", "Ravenous Rats", "Chittering Rats", "Crypt Rats", "Pack Rat",
        "Rotting Rats", "Ogre Slumlord", "Ink-Eyes, Servant of Oni", "Go for the Throat", "Sign in Blood",
    ] },
    Theme { name: "Demons", color: Black, cards: [
        "Doom Whisperer", "Typhoid Rats", "Reassembling Skeleton", "Demon's Disciple", "Desecration Demon",
        "Demon of Catastrophes", "Priest of the Blood Rite", "Bloodgift Demon", "Indulgent Tormentor", "Rune-Scarred Demon",
        "Bone Splinters", "Murder",
    ] },
    Theme { name: "Sacrifice", color: Black, cards: [
        "Skeletal Vampire", "Viscera Seer", "Blood Artist", "Zulaport Cutthroat", "Mortician Beetle", "Reassembling Skeleton",
        "Bloodthrone Vampire", "Fleshbag Marauder", "Gravedigger", "Bone Splinters", "Go for the Throat", "Sign in Blood",
    ] },
    Theme { name: "Nightmares", color: Black, cards: [
        "Hypnotic Specter", "Typhoid Rats", "Burglar Rat", "Ravenous Rats", "Liliana's Specter", "Chittering Rats",
        "Abyssal Specter", "Gray Merchant of Asphodel", "Specter's Shroud", "Mind Rot", "Doom Blade", "Sign in Blood",
    ] },
    Theme { name: "Goblins", color: Red, cards: [
        "Goblin Chieftain", "Raging Goblin", "Skirk Prospector", "Goblin Instigator", "Mogg War Marshal", "Goblin Rabblemaster",
        "Goblin Gang Leader", "Beetleback Chief", "Siege-Gang Commander", "Goblin Oriflamme", "Dragon Fodder", "Lightning Bolt",
    ] },
    Theme { name: "Dragons", color: Red, cards: [
        "Shivan Dragon", "Dragon Hatchling", "Dragonlord's Servant", "Dragon Egg", "Dragon Whelp", "Furnace Whelp",
        "Verix Bladewing", "Hoarding Dragon", "Lathliss, Dragon Queen", "Dragon's Hoard", "Spit Flame", "Shock",
    ] },
    Theme { name: "Fire", color: Red, cards: [
        "Chandra's Phoenix", "Ash Zealot", "Stormblood Berserker", "Thermo-Alchemist", "Chandra's Spitfire", "Flametongue Kavu",
        "Fanatic of Mogis", "Fire Elemental", "Lightning Bolt", "Volcanic Hammer", "Searing Spear", "Fireball",
    ] },
    Theme { name: "Spells", color: Red, cards: [
        "Guttersnipe", "Monastery Swiftspear", "Kiln Fiend", "Young Pyromancer", "Thermo-Alchemist", "Chandra's Spitfire",
        "Volcanic Dragon", "Shock", "Crash Through", "Krenko's Command", "Magma Jet", "Lightning Strike",
    ] },
    Theme { name: "Charge", color: Red, cards: [
        "Hellrider", "Goblin Guide", "Zurgo Bellstriker", "Monastery Swiftspear", "Bloodrage Brawler", "Ash Zealot",
        "Viashino Pyromancer", "Hellspark Elemental", "Chandra's Phoenix", "Lightning Elemental", "Fling", "Searing Spear",
    ] },
    Theme { name: "Inventors", color: Red, cards: [
        "Pia and Kiran Nalaar", "Signal Pest", "Steel Overseer", "Chief of the Foundry", "Thopter Engineer", "Pilgrim's Eye",
        "Palladium Myr", "Juggernaut", "Chrome Steed", "Myr Battlesphere", "Galvanic Blast", "Shrapnel Blast",
    ] },
    Theme { name: "Elves", color: Green, cards: [
        "Elvish Archdruid", "Llanowar Elves", "Elvish Mystic", "Elvish Visionary", "Wellwisher", "Imperious Perfect",
        "Timberwatch Elf", "Lys Alana Huntmaster", "Dwynen, Gilt-Leaf Daen", "Ezuri, Renegade Leader", "Elven Ambush",
        "Rabid Bite",
    ] },
    Theme { name: "Dinosaurs", color: Green, cards: [
        "Ghalta, Primal Hunger", "Drover of the Mighty", "Orazca Frillback", "Thrashing Brontodon", "Ranging Raptors",
        "Wayward Swordtooth", "Ripjaw Raptor", "Grazing Whiptail", "Thundering Spineback", "Colossal Dreadmaw", "Rampant Growth",
        "Savage Stomp",
    ] },
    Theme { name: "Beasts", color: Green, cards: [
        "Garruk's Packleader", "Garruk's Companion", "Kalonian Tusker", "Steel Leaf Champion", "Leatherback Baloth",
        "Ravenous Baloth", "Gigantosaurus", "Vorstclaw", "Enormous Baloth", "Rampant Growth", "Rancor", "Prey Upon",
    ] },
    Theme { name: "Wolves", color: Green, cards: [
        "Master of the Wild Hunt", "Young Wolf", "Strangleroot Geist", "Duskwatch Recruiter", "Silverfur Partisan",
        "Briarpack Alpha", "Pack Guardian", "Nightpack Ambusher", "Howlgeist", "Wolfir Silverheart", "Wolfkin Bond",
        "Moonlight Hunt",
    ] },
    Theme { name: "Saprolings", color: Green, cards: [
        "Mycoloth", "Tukatongue Thallid", "Sporecrown Thallid", "Elvish Farmer", "Yavimaya Sapherd", "Sporemound",
        "Verdant Force", "Saproling Migration", "Spore Swarm", "Fungal Plots", "Overrun", "Rabid Bite",
    ] },
    Theme { name: "Lands", color: Green, cards: [
        "Avenger of Zendikar", "Lotus Cobra", "Grazing Gladehart", "Scute Swarm", "Territorial Baloth", "Baloth Woodcrasher",
        "Rampaging Baloths", "Explore", "Khalni Heart Expedition", "Harrow", "Cultivate", "Prey Upon",
    ] },
];

/// The basic land of a color, and the land that comes along to go with whatever the
/// other pack is.
fn lands(color: Color) -> (CardFactory, CardFactory) {
    match color {
        White => (catalog::plains, catalog::thriving_heath),
        Blue => (catalog::island, catalog::thriving_isle),
        Black => (catalog::swamp, catalog::thriving_moor),
        Red => (catalog::mountain, catalog::thriving_bluff),
        Green => (catalog::forest, catalog::thriving_grove),
    }
}

/// The cards of every pack, its lands last.
fn packs() -> &'static [Vec<CardFactory>] {
    static PACKS: OnceLock<Vec<Vec<CardFactory>>> = OnceLock::new();
    PACKS.get_or_init(|| {
        let of = |theme: &Theme| {
            let card = |name: &&str| crate::card_registry::factory_by_name(name).expect("a pack's cards are in the catalog");
            let (basic, thriving) = lands(theme.color);
            theme.cards.iter().map(card).chain([thriving]).chain(std::iter::repeat_n(basic, BASICS)).collect()
        };
        THEMES.iter().map(of).collect()
    })
}

/// What two packs, by their place in [`THEMES`], make together.
pub fn deck([a, b]: [usize; 2]) -> Vec<CardFactory> {
    packs()[a].iter().chain(&packs()[b]).copied().collect()
}

/// What a deck of these packs is called.
pub fn name(packs: [usize; 2]) -> String {
    let [a, b] = packs.map(|i| THEMES[i].name);
    if a == b { format!("{a} and more {a}") } else { format!("{a} and {b}") }
}

/// The packs that [`name`] calls this.
pub fn by_name(called: &str) -> Option<[usize; 2]> {
    let all = |a| (0..THEMES.len()).map(move |b| [a, b]);
    (0..THEMES.len()).flat_map(all).find(|packs| name(*packs) == called)
}

/// Which packs `cards` are, if they are two of them.
pub fn packs_of(cards: &[CardFactory]) -> Option<[usize; 2]> {
    let names = |cards: &mut dyn Iterator<Item = &CardFactory>| {
        let mut names: Vec<&str> = cards.map(|f| card_def(*f).name).collect();
        names.sort_unstable();
        names
    };
    if cards.len() != 2 * PACK {
        return None;
    }
    let wanted = names(&mut cards.iter());
    // Only a few have the first card, so few pairs are put together.
    let holds: Vec<usize> = (0..THEMES.len())
        .filter(|i| packs()[*i][..12].iter().all(|f| wanted.binary_search(&card_def(*f).name).is_ok()))
        .collect();
    let pairs = holds.iter().flat_map(|a| holds.iter().filter(move |b| *b >= a).map(move |b| [*a, *b]));
    pairs.into_iter().find(|pair| names(&mut deck(*pair).iter()) == wanted)
}

/// The same as a decklist.
pub fn list(packs: [usize; 2]) -> String {
    let cards: Vec<_> = deck(packs).into_iter().map(card_arc).collect();
    crate::series::Deck { main: cards, ..Default::default() }.list()
}

/// Two different packs, whichever.
pub fn any(rng: &mut impl Rng) -> [usize; 2] {
    let mut two = (0..THEMES.len()).sample(rng, 2);
    two.shuffle(rng);
    [two[0], two[1]]
}

/// A game between these decks. There is nothing else to choose from.
pub fn deal(decks: &[Vec<CardFactory>]) -> GameState {
    let decks: Vec<Vec<Arc<CardDefinition>>> =
        decks.iter().map(|deck| deck.iter().map(|card| card_arc(*card)).collect()).collect();
    let mut game = crate::draft::deal_limited(decks.iter().map(Vec::as_slice));
    game.players.iter_mut().for_each(|player| player.sideboard.clear());
    game
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn every_pack_is_of_one_color_and_can_be_played() {
        let mut names: Vec<_> = THEMES.iter().map(|t| t.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), THEMES.len());
        let mut wrong = Vec::new();
        for (theme, pack) in THEMES.iter().zip(packs()) {
            assert_eq!(pack.len(), PACK, "{}", theme.name);
            let mut seen = std::collections::HashSet::new();
            for card in pack[..12].iter().map(|f| card_def(*f)) {
                if crate::color_identity::color_identity(&card).iter().any(|color| color != theme.color) || !seen.insert(card.name) {
                    wrong.push(format!("{} in {}", card.name, theme.name));
                }
            }
            let cheap = pack[..12].iter().filter(|f| card_def(**f).cost.cmc() <= 3).count();
            if cheap < 5 {
                wrong.push(format!("{} has {cheap} cards for three mana or less", theme.name));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        for color in [White, Blue, Black, Red, Green] {
            assert_eq!(THEMES.iter().filter(|t| t.color == color).count(), 6);
        }
    }

    #[test]
    fn a_deck_knows_its_packs() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(3);
        for _ in 0..40 {
            let two = any(&mut rng);
            assert_ne!(two[0], two[1]);
            let mut cards = deck(two);
            cards.shuffle(&mut rng);
            let mut sorted = two;
            sorted.sort_unstable();
            assert_eq!(packs_of(&cards), Some(sorted));
            assert_eq!(packs_of(&crate::decklist::parse_decklist(&list(two)).main), Some(sorted));
            cards[0] = catalog::black_lotus;
            assert_eq!(packs_of(&cards), None);
        }
        assert_eq!(packs_of(&deck([4, 4])), Some([4, 4]));
        assert_eq!([name([4, 4]), name([7, 2])].map(|called| by_name(&called)), [Some([4, 4]), Some([7, 2])]);
        let game = deal(&[[0, 1], [2, 3], [4, 5]].map(deck));
        assert!(game.players.iter().all(|p| p.library.len() == 40 && p.sideboard.is_empty()));
    }
}
