use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use crate::effect::{
    ActivatedAbility, Effect, EventKind, EventScope, EventSpec, LoyaltyAbility, OpeningHandEffect,
    Predicate, Selector, StateTriggeredAbility, StaticAbility, StaticEffect, TriggeredAbility,
    Value,
};
use crate::mana::{Color, ManaCost};

/// Unique runtime ID for a card instance within a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CardId(pub u32);

/// A single card type. Cards may have multiple types (e.g. Enchantment + Creature).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardType {
    Land,
    Creature,
    Artifact,
    Enchantment,
    Planeswalker,
    Battle,
    Instant,
    Sorcery,
    Kindred,
    /// CR 314 — a Scheme. Never a permanent and never castable: it lives in
    /// the command zone, face down in the scheme deck or face up after being
    /// set in motion (CR 904.9).
    Scheme,
    /// CR 313 — a Vanguard avatar. Never a permanent: it starts in the command
    /// zone and its abilities function from there (CR 902.5).
    Vanguard,
    /// CR 315 — a Conspiracy. Never a permanent and never castable: it starts
    /// in the command zone and stays there, its static and triggered
    /// abilities functioning from there while it is face up (CR 315.5).
    Conspiracy,
    /// CR 311 — a Plane. Never a permanent and never castable: it lives in the
    /// command zone, in the planar deck or face up as the current plane
    /// (CR 901.4). Its abilities function from there (CR 901.7).
    Plane,
    /// CR 312 — a Phenomenon. Like a Plane, but its "when you encounter this"
    /// trigger leaving the stack makes its controller planeswalk (CR 704.6f).
    Phenomenon,
    /// The Hero's Path — a Hero card: a permanent its player starts a game
    /// against a challenge deck with (`game/challenge.rs`).
    Hero,
}

/// A set of [`CardType`]s as a bitmask (one `u16`), so a struct carrying a
/// card's types can be `Copy`: `CastProfile` used to keep a `Vec<CardType>` in
/// the hot player group, allocating per cast and cloning on every unshare. PERF
/// `(-150)`.
///
/// ⚠ The wire shape is a sequence of `CardType`, not a number: the hand-written
/// `Serialize`/`Deserialize` keep snapshots from the old `Vec` readable.
/// Iteration is in declaration order (the order a definition's `card_types`
/// already had).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardTypeSet(u16);

impl CardTypeSet {
    /// Every variant, in declaration order. The index into this table **is**
    /// the bit, so appending a `CardType` means appending here too — and
    /// nothing else.
    const ALL: [CardType; 15] = [
        CardType::Land,
        CardType::Creature,
        CardType::Artifact,
        CardType::Enchantment,
        CardType::Planeswalker,
        CardType::Battle,
        CardType::Instant,
        CardType::Sorcery,
        CardType::Kindred,
        CardType::Scheme,
        CardType::Vanguard,
        CardType::Conspiracy,
        CardType::Plane,
        CardType::Phenomenon,
        CardType::Hero,
    ];

    /// The bit for one variant. ⚠ Must agree with [`Self::ALL`]'s order —
    /// that order is the serialized order and the two are checked against
    /// each other by `card_type_set_bits_match_the_table`.
    #[inline]
    fn bit(t: &CardType) -> u16 {
        1 << match t {
            CardType::Land => 0,
            CardType::Creature => 1,
            CardType::Artifact => 2,
            CardType::Enchantment => 3,
            CardType::Planeswalker => 4,
            CardType::Battle => 5,
            CardType::Instant => 6,
            CardType::Sorcery => 7,
            CardType::Kindred => 8,
            CardType::Scheme => 9,
            CardType::Vanguard => 10,
            CardType::Conspiracy => 11,
            CardType::Plane => 12,
            CardType::Phenomenon => 13,
            CardType::Hero => 14,
        }
    }

    pub const fn empty() -> Self {
        Self(0)
    }

    pub fn insert(&mut self, t: &CardType) {
        self.0 |= Self::bit(t);
    }

    pub fn contains(&self, t: &CardType) -> bool {
        self.0 & Self::bit(t) != 0
    }

    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    pub fn from_slice(types: &[CardType]) -> Self {
        let mut out = Self::empty();
        for t in types {
            out.insert(t);
        }
        out
    }

    /// The members, in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = CardType> + '_ {
        Self::ALL
            .iter()
            .enumerate()
            .filter(move |(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, t)| t.clone())
    }
}

impl Serialize for CardTypeSet {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(None)?;
        for t in self.iter() {
            seq.serialize_element(&t)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for CardTypeSet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<CardType>::deserialize(d)?;
        Ok(Self::from_slice(&v))
    }
}

/// Supertypes that modify a card's identity and rules interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Supertype {
    Basic,
    Legendary,
    Snow,
    World,
    /// CR 904.11 — an Ongoing scheme stays face up in the command zone until
    /// something abandons it, rather than being swept by the CR 904.10 SBA.
    Ongoing,
    /// Unstable — a creature a card with augment can be combined with.
    Host,
    /// Face the Hydra — the greater Heads.
    Elite,
}

/// Creature subtypes (race/class).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CreatureType {
    Human, Elf, Goblin, Merfolk, Moonfolk, Zombie, Vampire, Angel, Demon, Dragon,
    Knight, Soldier, Wizard, Cleric, Rogue, Warrior, Beast, Bird, Soltari, Dauthi,
    Elemental, Djinn, Efreet, Horror, Specter, Cat, Insect, Spider, Wurm, Worm, Alien,
    Armadillo, Nautilus,
    Bear, Ape, Rat, Fungus, Snail, Treefolk, Giant, Ogre, Orgg, Shaman, Druid,
    Monk, Archer, Berserker, Barbarian, Artificer, Pirate, Scout, Mongoose, Clown, Dalek, Nomad,
    Balloon, Gith,
    Mystic,
    Doctor, TimeLord,
    Advisor, Assassin, Faerie, Skeleton, Spirit, Wall, Illusion,
    Hydra, Sphinx, Phoenix, Minotaur, Centaur, Cyclops, Satyr, Nymph, Demigod,
    Kithkin, Viashino, Eldrazi, Sliver, Shapeshifter, Troll,
    Imp, Nightmare, Shade, Minion, Thrull, Carrier, Devil, Wraith, Lamia, Nightstalker,
    Drake, Griffin, Hippogriff, Pegasus, Unicorn, Horse, Hound, Wolf, Werewolf, Fox, Dog,
    Ferret,
    Jackal, Hyena,
    Serpent, Fish, Octopus, Squid, Jellyfish, Starfish, Crab, Turtle, Frog, Crocodile, Homarid, Lobster,
    Dinosaur, Lizard, Snake, Scorpion, Bat, Squirrel, Ox, Boar, Goat, Llama, Shark, Harpy, Porcupine,
    Sheep, Trilobite, Beaver, Beeble, Sponge, Oyster,
    Basilisk, Cockatrice,
    Elephant, Rhino, Hippo, Mammoth, Whale, Leviathan, Kraken, Elk, Egg, Weasel,
    Lion, Kavu, Lhurgoyf, Atog, Noggle, Vedalken, Kor, Ally, Kobold, Surrakar, Licid, Thalakos,
    Avatar, Phyrexian, Praetor, Incarnation, Mercenary, Rebel, Monger, Archon, Aetherborn,
    Construct, Triskelavite, Golem, Myr, Robot, Hellion, Scarecrow, Dreadnought, Sable,
    Ooze, Plant, Saproling,
    // Strixhaven-era subtypes. (Book is Codie, Vociferous Codex's
    // 2023-oracle creature type.)
    Inkling, Pest, Fractal, Book,
    // Phyrexia: All Will Be One.
    Mite,
    Orc, Warlock, Bard, Sorcerer, Pilot,
    // Misc. subtypes used by SOS body-only cards.
    Dwarf, Badger, Salamander, Giraffe, Antelope, Pangolin, Hag,
    // SOS Witherbloom Dryad subtype (Essenceknit Scholar).
    Dryad,
    // Modern supplement: Kari Zev's Ragavan token.
    Monkey,
    // Modern supplement: Brazen Scourge.
    Gremlin,
    Walrus,
    // Strixhaven Elder Dragon legendary creatures (Lorehold, Prismari,
    // Quandrix, Silverquill, Witherbloom, the Balancer).
    Elder,
    // Lorehold Sloth subtype (Pestbrood Sloth, Startled Relic Sloth).
    Sloth,
    // Multicolor creature subtypes added with the modern_decks cube
    // expansion (Lord Xander, Korvold, etc.).
    Noble, Fae,
    // modern_decks batch 103 cube expansion (Lonis Genetics Expert,
    // Loot the Pathfinder).
    Otter, Detective,
    // The Last Airbender hybrid beasts.
    Platypus, Bison,
    // Cube expansion (Collector Ouphe).
    Ouphe,
    // MKM / LCI expansion (Spyglass Siren, Inside Source, Slimy Dualleech).
    Siren, Citizen, Leech,
    // SPM expansion (Marvel's Spider-Man — Mary Jane Watson, Agent Venom).
    Performer, Symbiote,
    // BLB / VOW expansion (Prosperous Innkeeper).
    Halfling,
    // THB expansion (Venomous Hierophant, Pharika's Spawn).
    Gorgon,
    // Bloomburrow / MKM (Voracious Varmint).
    Varmint,
    // Bloomburrow Survival creatures (Cautious Survivor, Defiant Survivor).
    Survivor,
    // Enchantment creature subtype (Enduring Innocence).
    Glimmer,
    // Ninjutsu creature subtype (Fallen Shinobi, etc.).
    Ninja,
    // Kamigawa Samurai subtype (Bushido — Kitsune Blademaster).
    Samurai,
    // Edge of Eternities (2025) subtypes.
    Drix, Scientist,
    // Star Trek (Xenobotanist).
    Vulcan,
    // Outlaws of Thunder Junction Mount subtype (Saddle, CR 702.171).
    Mount,
    // Eldraine Peasant subtype (Curious Pair, Giant Killer).
    Peasant,
    // Bloomburrow (2024) animal-folk subtypes.
    Rabbit, Raccoon, Mouse, Wolverine, Mole, Possum, Skunk, Hamster,
    // Invasion block Metathran (Living Airship, Metathran Zombie) and
    // Apocalypse Flagbearers (Standard Bearer, Coalition Honor Guard).
    Metathran, Flagbearer, Volver, Phelddagrif,
    // The Last Airbender (2026).
    Lemur, Kangaroo, Seal,
    // The Lost Caverns of Ixalan (2023).
    Capybara,
    // Modern Horizons 2 (Steel Dromedary).
    Camel,
    // +1/+1-counter "Spike" cycle (Spike Feeder).
    Spike,
    // Ravnica Weird (Turn // Burn's 0/1).
    Weird,
    // Amonkhet (Heart-Piercer Manticore).
    Manticore,
    // ONE (Argentum Masticore).
    Masticore,
    // MKM (Absolving Lammasu).
    Lammasu,
    // Artifact-creature token subtypes (Hangarback Walker's Thopters,
    // Kaladesh Fabricate Servos).
    Thopter,
    Servo,
    // Theros devotion gods (Nylea, Thassa, Erebos, ...).
    God,
    // Artifact creature subtype (Juggernaut).
    Juggernaut,
    // Ravnica Simic graft creature subtype (Cytoplast Root-Kin).
    Mutant,
    Spy,
    // Mirrodin Slith creature subtype (Arcbound Slith).
    Slith,
    // War of the Spark Amass Army token subtype (CR 701.43).
    Army,
    // Edge-of-Eternities Drone artifact-creature token (Pinnacle Emissary).
    Drone,
    // Battle for Zendikar Eldrazi Scion token subtype.
    Scion,
    // Battle for Zendikar / OGW Eldrazi Processor (process-matters).
    Processor,
    // Yeti (Mountain Yeti, Zhalfirin Yeti).
    Yeti,
    // Ranger (Murasa Ranger).
    Ranger,
    // Artifact creature subtype (Bottle Gnomes).
    Gnome,
    // Artifact creature subtype (Court Homunculus, Fblthp).
    Homunculus,
    // Return to Ravnica (Catacomb Slug).
    Slug,
    // Amonkhet Naga (Ramunap Excavator).
    Naga,
    // Strixhaven artifact-creature subtype (Biblioplex Assistant).
    Gargoyle,
    // Ravnica four-color rares (the Nephilim cycle) + their Sand tokens.
    Nephilim,
    Sand,
    // Innistrad Eye Horror (Concealing Curtains // Revealing Eye).
    Eye,
    // Manland animate-into bodies (Mishra's Factory, Inkmoth / Blinkmoth Nexus).
    AssemblyWorker, Blinkmoth,
    // Playtest cards (Terry Pin, Turboturtle).
    Athlete,
    // Strixhaven (Eccentric Apprentice).
    Tiefling,
    // Theros Chimera (Daybreak Chimera, Loathsome Chimera).
    Chimera,
    // Kamigawa Zubera (the five Zubera with scaling death triggers).
    Zubera,
    // THB Nadir Kraken's Tentacle token.
    Tentacle,
    // THB Alirios, Enraptured's Reflection token.
    Reflection,
    // Ikoria Brushwagg (Almighty Brushwagg).
    Brushwagg,
    // New Coopenna's tokens.
    Pigeon,
    // Warhammer 40,000 Tyranids (Ravenous — CR 702.156).
    Tyranid,
    // Final Fantasy Job Select Hero token (CR 702.182).
    Hero,
    // Final Fantasy Moogle tribe.
    Moogle,
    // Final Fantasy Qu tribe (Quina).
    Qu,
    // TLA — Ember Island Production's 2/2 Coward token.
    Coward,
    // Tarkir: Dragonstorm (Cunning Coyote).
    Coyote,
    // Tarkir: Dragonstorm (Sunpearl Kirin).
    Kirin,
    // "Spellshaper" — discard-cost spellcaster creatures (Seismic Mage).
    Spellshaper,
    // Streets of New Capenna "Villain" (Kingpin's Enforcers).
    Villain,
    // Duskmourn "Toy" artifact-creature subtype (Splitskin Doll, Patched Plaything).
    Toy,
    // Modern Horizons 3 (Cursed Wombat).
    Wombat,
    // Fifth Dawn (the Bringer cycle, Summoning Station's Pincher token).
    Bringer, Pincher,
    // Coldsnap (the Aurochs herd).
    Aurochs,
    // Legends (Elder Spawn) and the Eldrazi Spawn tokens.
    Spawn,
    // Unfinity (Quick Fixer).
    Azra, Employee,
    // Unfinity (_____ Goblin).
    Guest,
    // Commander 2019 (Doomed Artisan's tokens).
    Sculpture,
    // Commander Legends: Battle for Baldur's Gate (Death Kiss).
    Beholder,
    // Commander 2013 (Sek'Kuar, Deathkeeper's tokens).
    Graveborn,
    // Fallout (Shaun, Father of Synths; Synth Infiltrator).
    Synth,
    // Marvel Super Heroes Commander (Black Bolt, Crystal, Lockjaw, Medusa).
    Inhuman,
    // Warhammer 40,000 Commander (Forces of the Imperium).
    Astartes, Custodes, Inquisitor,
    // Warhammer 40,000 Commander (Necron Dynasties): "C'tan" is `Ctan`.
    Necron, Ctan,
    // Marvel Super Heroes Commander (Captain Mar-Vell; Professor Hulk, She-Hulk).
    Kree,
    Gamma,
    // Warhammer 40,000 Commander (Magnus the Red, Mortarion).
    Primarch,
    // Doctor Who (Masters of Evil) — and the face-down 2/2 artifact creature
    // body of `facedown_cyberman_definition`.
    Cyberman,
    // Teenage Mutant Ninja Turtles Commander (Krang, the All-Powerful).
    Utrom,
    // Sonic the Hedgehog (COMMANDER_BACKLOG §1).
    Hedgehog,
    Echidna,
    // Marvel (Super-Skrull).
    Skrull,
    // Forgotten Realms (Gnoll War Band).
    Gnoll,
    // Star Trek (Captain James T. Kirk's Officer token).
    Officer,
    // Star Trek (Sickbay Orderly).
    Caitian,
    Cardassian,
    Bolian,
    // Marvel (Thanos, Death's Consort).
    Eternal,
    // Star Trek (Pelia, Immortal Innovator).
    Lanthanite,
    Talosian,
    // Star Trek (General Chang; Bio-Asset Allocator).
    Klingon,
    Borg,
    // Star Trek (Dominion Supervisor).
    Vorta,
    // Homelands (Homarid Spawning Bed's tokens).
    Camarid,
    // Unfinity (Wee Champion).
    Child,
    // Marvel (Shi'ar Soldier).
    Shiar,
    // Unfinity (The Most Dangerous Gamer — "Human Gamer Guest").
    Gamer,
    // Star Trek Commander (the Federation Fleet precon).
    Trill,
    ElAurian,
    Ocampa,
    Bajoran,
    Ferengi,
    Betazoid,
    Android,
    // Star Trek Commander (Koloth, Tribble Hunter's tokens).
    Tribble,
    // Star Trek (Dathon, D'Vana Tendi, Hemmer).
    Tamarian,
    // The un-sets' own.
    Brainiac,
    Cow,
    Chicken,
    Orion,
    Aenar,
    Excalbian,
    Romulan,
    // Star Trek (Hologram Stalker).
    Hirogen,
    // Star Trek (Gwyndala, the Progeny).
    VauNAkat,
    // Star Trek (Q, Stacking the Deck).
    Q,
    // Star Trek (Lt. Arex, Ever-Adapting).
    Edosian,
    // Star Trek (Rok-Tahk, Budding Scientist).
    Brikar,
    // Star Trek (Neelix, Moral Support).
    Talaxian,
    // Star Trek (Zero, Incorporeal Sensate).
    Medusan,
    // Star Trek (Cleveland Booker, Empath; Xindi Surveyors).
    Kwejian,
    Xindi,
    // Star Trek (Melkotian Adjudicator; Una Chin-Riley; Phlox).
    Melkotian,
    Illyrian,
    Denobulan,
    // Star Trek (Saru, Unthreatened; Giant Space Amoeba).
    Kelpien,
    Germ,
    // Star Trek (TRK / TRC commons).
    Gorn,
    Tellarite,
    Andorian,
    Tholian,
    JemHadar,
    Nakuhl,
    Tosk,
    // Fifth Dawn (Moriok Rigger).
    Rigger,
    // CR 205.3m types only a token ever has.
    Caribou,
    Deserter,
    Orb,
    Pentavite,
    Prism,
    Serf,
    Splinter,
    Tetravite,
    // Marvel (Rise from the Nether's tokens).
    MindlessOne,
    // Unknown Event playtest cards.
    Koala, Judge, Hawk, Chef, Artist, Critter,
    // Unstable (the four Killbots).
    Killbot,
    // Unglued (Clambassadors).
    Clamfolk,
    // Maître Tree.
    Tree,
    // Unstable (its Riggers and Knights).
    Cyborg,
    // Unfinity and Unsanctioned tokens; Gorilla Tactics.
    Teddy, Gorilla,
    // Curse of the Fire Penguin.
    Penguin,
    // The Theros challenge decks.
    Head, Reveler,
    // Heroes of the Realm (Optimus Prime, Inspiring Leader).
    Autobot,
}

impl CreatureType {
    /// The type as cards print it ("Time Lord").
    pub fn label(self) -> String {
        match self {
            CreatureType::TimeLord => "Time Lord".into(),
            CreatureType::AssemblyWorker => "Assembly-Worker".into(),
            CreatureType::ElAurian => "El-Aurian".into(),
            CreatureType::VauNAkat => "Vau N'Akat".into(),
            CreatureType::MindlessOne => "Mindless-One".into(),
            other => format!("{other:?}"),
        }
    }
}

/// Land subtypes (basic land types + others).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LandType {
    Plains, Island, Swamp, Mountain, Forest,
    Desert, Gate, Locus, Mine, Tower, PowerPlant, Urza,
    // Tarkir: Dragonstorm planeswalking dual lands.
    Omenpath,
    // Edge of Eternities — "Land — Planet" (Station-bearing utility lands).
    Planet,
    // Lost Caverns of Ixalan — "Land — Cave" (Caves-matter payoffs).
    Cave,
    // Invasion block — "Land — Lair" (the bounce-a-land tri-lands).
    Lair,
    // Final Fantasy — "Land — Town" (Towns-matter: Affinity for Towns, etc.).
    Town,
    // Phyrexia: All Will Be One — "Land — Sphere" (the enters-tapped cycle +
    // Mirrex/Monument utility lands).
    Sphere,
}

impl LandType {
    /// CR 205.3i — the five basic land types, in WUBRG order.
    pub const BASICS: [LandType; 5] =
        [Self::Plains, Self::Island, Self::Swamp, Self::Mountain, Self::Forest];

    /// Every nonbasic land type the engine knows (CR 205.3i), for "every land
    /// type" (Omo's everything counter) and "choose a nonbasic land type"
    /// (March from Velis Vel).
    pub const NONBASIC: [LandType; 13] = [
        Self::Desert, Self::Gate, Self::Locus, Self::Mine, Self::Tower, Self::PowerPlant, Self::Urza,
        Self::Omenpath, Self::Planet, Self::Cave, Self::Lair, Self::Town, Self::Sphere,
    ];

    /// CR 205.3i — one of the five basic land types (the only ones that carry an
    /// intrinsic mana ability and can be rewritten by a CR 612 text change).
    pub fn is_basic_type(self) -> bool {
        matches!(
            self,
            Self::Plains | Self::Island | Self::Swamp | Self::Mountain | Self::Forest
        )
    }
}

/// Artifact subtypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArtifactSubtype {
    Equipment, Vehicle, Food, Treasure, Clue, Blood, Fortification, Contraption,
    // Lost Caverns of Ixalan explore token (CR 111.10s).
    Map,
    // The Brothers' War mana token (CR 111.10q).
    Powerstone,
    // Edge of Eternities: station card (CR 722) and its Lander token.
    Spacecraft, Lander,
    // Final Fantasy: Book (grimoire equipment).
    Book,
    // Unfinity: Attraction (CR 718) — lives in the Attraction deck, not the deck.
    Attraction,
    // The Junk token: sacrifice to impulse-draw at sorcery speed.
    Junk,
    // Fallout: the Bobblehead cycle.
    Bobblehead,
    // Marvel: the Vibranium token (CR 111.10w).
    Vibranium,
    // Marvel: the Infinity Stones (CR 205.3g; their ∞ abilities, CR 702.186).
    Infinity, Stone,
    // Star Trek: Starfleet Communicator.
    Communicator,
    // Unknown Event (The Countess of Counterspells).
    Nail,
}

/// Enchantment subtypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EnchantmentSubtype {
    Aura, Saga, Shrine, Cartouche, Curse, Room, Class, Case, Background, Role,
    // Marvel: the Plan enchantments (Glorious Purpose's plan counters).
    Plan,
    // Dominaria United: the Rune Auras (Rune of Flight).
    Rune,
}

/// Spell subtypes (for instants/sorceries).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpellSubtype {
    Adventure, Lesson, Trap, Arcane, Chorus,
}

/// Battle subtypes (CR 310.4). Siege is the only one the rules know; a playtest Control Point goes to whoever defeats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BattleSubtype {
    Siege,
    ControlPoint,
}

/// Declares [`PlaneswalkerSubtype`] and its [`PlaneswalkerSubtype::ALL`] list
/// from one variant list, so the two can't drift.
macro_rules! planeswalker_subtypes {
    ($($v:ident),* $(,)?) => {
        /// Planeswalker subtypes.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum PlaneswalkerSubtype {
            $($v),*
        }

        impl PlaneswalkerSubtype {
            /// Every planeswalker type, in declaration order — "choose a
            /// planeswalker type" (Deification) may name any of them.
            pub const ALL: &'static [PlaneswalkerSubtype] = &[$(PlaneswalkerSubtype::$v),*];
        }
    };
}

planeswalker_subtypes! {
    Chandra, Jace, Liliana, Ajani, Garruk, Elspeth, Gideon, Nissa, Sorin,
    Teferi, Karn, Ugin, Bolas, Ashiok, Nahiri, Vraska, Domri, Ral, Vivien,
    Tezzeret, Oko, Quintorius,
    // SOS Witherbloom Dellian planeswalker subtype (Professor Dellian Fel).
    Dellian,
    // Modern_decks cube expansion (Saheeli Rai, Tamiyo Collector of Tales,
    // Geyadrone Dihada, Urza Chief Artificer).
    Saheeli, Tamiyo, Dihada, Urza,
    // CNS (Dack Fayden) / CN2 (Daretti, Ingenious Iconoclast).
    Dack, Daretti,
    // THB walker.
    Calix,
    // THS walker.
    Xenagos,
    // modern_decks: Narset, Parter of Veils.
    Narset,
    // STX: Kasmina, Enigma Sage.
    Kasmina,
    // STX Dean/Strixhaven planeswalker MDFCs.
    Rowan, Will, Lukka,
    // MH2 (Grist, the Hunger Tide).
    Grist,
    // Cube expansion: Wrenn (Wrenn and Six).
    Wrenn,
    // modern_decks (Dakkon, Shadow Slayer) / AFR (Ellywick Tumblestrum).
    Dakkon, Ellywick,
    // ONE planeswalkers.
    Koth, Kaya, Tyvar, Kaito,
    // WAR planeswalkers.
    Tibalt, Teyo, Wanderer, Nixilis, Jaya, Angrath, Huatli, Kiora, Samut, Dovin,
    Davriel, Arlinn, Sarkhan, Yanggu,
    // C14 planeswalker commander (CR 903.3a).
    Freyalise,
    // C18 planeswalker commander (Lord Windgrace).
    Windgrace,
    // CMM (Planeswalker Party): Commodore Guff, Vronos, Masked Inquisitor.
    Guff, Vronos,
    // C18 (Subjective Reality): Aminatou, the Fateshifter.
    Aminatou,
    // C18 planeswalker commander (Adaptive Enchantment).
    Estrid,
    // DMC planeswalker commander (Painbow).
    Jared,
    // Commander Legends planeswalker commanders (Partner).
    Jeska, Szat,
    // Commander Legends: Battle for Baldur's Gate planeswalker commanders.
    Sivitri, Elminster, Tasha,
    // Venser, the Sojourner (Brago's EDHREC deck).
    Venser,
    // Niko Aris (Niko, Light of Hope's EDHREC deck).
    Niko,
    // Lolth, Spider Queen (Shelob's EDHREC deck).
    Lolth,
    // Comet, Stellar Pup (Mr. House's EDHREC deck).
    Comet,
    // Serra the Benevolent (the one-card gaps of EDHREC's top 600).
    Serra,
    // Mordenkainen (Minn, Wily Illusionist's EDHREC deck).
    Mordenkainen,
    // Basri Ket (Lae'zel's EDHREC deck).
    Basri,
    // Zariel, Archduke of Avernus (Raphael's and Mishra's EDHREC decks).
    Zariel,
    // Mu Yanling, Sky Dancer (Mu Yanling, Wind Rider's EDHREC deck).
    Yanling,
    // Dyfed, the Guiding Hand (its own EDHREC deck).
    Dyfed,
    // Sifa Grent (its own EDHREC deck).
    Sifa,
    // Thomil, the Destroyer (its own EDHREC deck).
    Thomil,
    // Worzel, the Protector (Basri, Tomorrow's Champion's deck).
    Worzel,
    // Feroz, Ulgrotha's Warden (its own EDHREC deck).
    Feroz,
    // Arzakon (its own EDHREC deck; Tam, the Possibility counts it).
    Arzakon,
    // Grand Master of Flowers (Rashida Scalebane's deck).
    Bahamut,
    // Minsc & Boo, Timeless Heroes.
    Minsc, Duck,
}

/// All subtype categories collected into one struct for CardDefinition.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subtypes {
    pub creature_types: Vec<CreatureType>,
    pub land_types: Vec<LandType>,
    pub artifact_subtypes: Vec<ArtifactSubtype>,
    pub enchantment_subtypes: Vec<EnchantmentSubtype>,
    pub spell_subtypes: Vec<SpellSubtype>,
    pub planeswalker_subtypes: Vec<PlaneswalkerSubtype>,
    #[serde(default)]
    pub battle_subtypes: Vec<BattleSubtype>,
}

/// CR 702.158b — a permanent's sector designation. Not a copiable value; it
/// is cleared once no player controls a space-sculptor permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sector {
    Alpha,
    Beta,
    Gamma,
}

impl Sector {
    pub const ALL: [Sector; 3] = [Sector::Alpha, Sector::Beta, Sector::Gamma];

    pub fn label(self) -> &'static str {
        match self {
            Sector::Alpha => "alpha",
            Sector::Beta => "beta",
            Sector::Gamma => "gamma",
        }
    }
}

impl CounterType {
    /// A counter nobody wants on their own permanent (-1/-1, -0/-1, stun).
    pub fn is_harmful(self) -> bool {
        matches!(self, CounterType::MinusOneMinusOne | CounterType::MinusZeroMinusOne | CounterType::Stun)
    }

    /// Not a counter: a designation the counter map stores (prepared, CR
    /// 723). Generic "counters" effects and counts skip it — Mabel, Bitter
    /// Recluse's "remove up to three counters" removed it (bug fix,
    /// 2026-12-02); only the effects that name it (`CastPrepareSpell`, the
    /// prepare grants) read or change it.
    pub fn is_designation(self) -> bool {
        matches!(self, CounterType::Prepared)
    }

    /// "a +1/+1 counter", "3 charge counters", "an oil counter".
    pub fn counted(self, n: u32) -> String {
        let label = self.label().to_lowercase();
        match n {
            1 if label.starts_with(['a', 'e', 'i', 'o', 'u']) || label == "hour" => format!("an {label} counter"),
            1 => format!("a {label} counter"),
            n => format!("{n} {label} counters"),
        }
    }

    /// The counter's name as a card prints it: "+1/+1", "Charge".
    pub const fn label(self) -> &'static str {
        match self {
            CounterType::MinusTwoMinusTwo => "-2/-2",
            CounterType::Cube => "Cube",
            CounterType::Despair => "Despair",
            CounterType::Exalted => "Exalted",
            CounterType::Flame => "Flame",
            CounterType::Healing => "Healing",
            CounterType::Invasion => "Invasion",
            CounterType::Mannequin => "Mannequin",
            CounterType::Mire => "Mire",
            CounterType::Paralyzation => "Paralyzation",
            CounterType::Reprieve => "Reprieve",
            CounterType::Sleight => "Sleight",
            CounterType::Stroopwafel => "Stroopwafel",
            CounterType::AcquiredTaste => "Acquired Taste",
            CounterType::Art => "Art",
            CounterType::Day => "Day",
            CounterType::Gravy => "Gravy",
            CounterType::Rebuilding => "Rebuilding",
            CounterType::Milk => "Milk",
            CounterType::Arm => "Arm",
            CounterType::Leg => "Leg",
            CounterType::Globe => "Globe",
            CounterType::Primeval => "Primeval",
            CounterType::Eyestalk => "Eyestalk",
            CounterType::Manabond => "Manabond",
            CounterType::Loot => "Loot",
            CounterType::Recording => "Recording",
            CounterType::Mining => "Mining",
            CounterType::Tower => "Tower",
            CounterType::Javelin => "Javelin",
            CounterType::Treasure => "Treasure",
            CounterType::Husk => "Husk",
            CounterType::Foreshadow => "Foreshadow",
            CounterType::Crystal => "Crystal",
            CounterType::Isolation => "Isolation",
            CounterType::Arrowhead => "Arrowhead",
            CounterType::Traffic => "Traffic",
            CounterType::Wreck => "Wreck",
            CounterType::Velocity => "Velocity",
            CounterType::Vitality => "Vitality",
            CounterType::Vortex => "Vortex",
            CounterType::Wage => "Wage",
            CounterType::PlusOnePlusOne => "+1/+1",
            CounterType::MinusOneMinusOne => "-1/-1",
            CounterType::MinusZeroMinusOne => "-0/-1",
            CounterType::MinusOneMinusZero => "-1/-0",
            CounterType::PlusOnePlusZero => "+1/+0",
            CounterType::PlusZeroPlusOne => "+0/+1",
            CounterType::PlusTwoPlusZero => "+2/+0",
            CounterType::PlusZeroPlusTwo => "+0/+2",
            CounterType::PlusTwoPlusTwo => "+2/+2",
            CounterType::PlusOnePlusTwo => "+1/+2",
            CounterType::MinusTwoMinusOne => "-2/-1",
            CounterType::Currency => "Currency",
            CounterType::MinusZeroMinusTwo => "-0/-2",
            CounterType::Glyph => "Glyph",
            CounterType::Sleep => "Sleep",
            CounterType::Matrix => "Matrix",
            CounterType::Hatchling => "Hatchling",
            CounterType::Intervention => "Intervention",
            CounterType::Scream => "Scream",
            CounterType::Doom => "Doom",
            CounterType::Task => "Task",
            CounterType::Pupa => "Pupa",
            CounterType::Dream => "Dream",
            CounterType::Pin => "Pin",
            CounterType::Loyalty => "Loyalty",
            CounterType::Charge => "Charge",
            CounterType::Manifestation => "Manifestation",
            CounterType::Mine => "Mine",
            CounterType::Delay => "Delay",
            CounterType::Shred => "Shred",
            CounterType::Carrion => "Carrion",
            CounterType::Stun => "Stun",
            CounterType::Time => "Time",
            CounterType::Poison => "Poison",
            CounterType::Lore => "Lore",
            CounterType::Fade => "Fade",
            CounterType::Blood => "Blood",
            CounterType::Plague => "Plague",
            CounterType::Fuse => "Fuse",
            CounterType::Funk => "Funk",
            CounterType::Omen => "Omen",
            CounterType::Age => "Age",
            CounterType::Level => "Level",
            CounterType::Energy => "Energy",
            CounterType::Experience => "Experience",
            CounterType::Verse => "Verse",
            CounterType::Impostor => "Impostor",
            CounterType::Bloodstain => "Bloodstain",
            CounterType::Shield => "Shield",
            CounterType::Wish => "Wish",
            CounterType::Petrification => "Petrification",
            CounterType::Dread => "Dread",
            CounterType::Skewer => "Skewer",
            CounterType::Odor => "Odor",
            CounterType::Shy => "Shy",
            CounterType::Glass => "Glass",
            CounterType::Music => "Music",
            CounterType::Collection => "Collection",
            CounterType::Intel => "Intel",
            CounterType::Hatching => "Hatching",
            CounterType::Ember => "Ember",
            CounterType::Rope => "Rope",
            CounterType::Invitation => "Invitation",
            CounterType::Page => "Page",
            CounterType::Plot => "Plot",
            CounterType::Growth => "Growth",
            CounterType::Prepared => "Prepared",
            CounterType::Finality => "Finality",
            CounterType::Indestructible => "Indestructible",
            CounterType::Silver => "Silver",
            CounterType::Luck => "Luck",
            CounterType::Quest => "Quest",
            CounterType::Study => "Study",
            CounterType::Book => "Book",
            CounterType::Gem => "Gem",
            CounterType::Net => "Net",
            CounterType::Echo => "Echo",
            CounterType::Midway => "Midway",
            CounterType::Promotion => "Promotion",
            CounterType::Peace => "Peace",
            CounterType::Point => "Point",
            CounterType::Influence => "Influence",
            CounterType::Hone => "Hone",
            CounterType::Burden => "Burden",
            CounterType::Fate => "Fate",
            CounterType::Scroll => "Scroll",
            CounterType::Exposure => "Exposure",
            CounterType::Eruption => "Eruption",
            CounterType::Ice => "Ice",
            CounterType::Soot => "Soot",
            CounterType::Void => "Void",
            CounterType::Ki => "Ki",
            CounterType::Coin => "Coin",
            CounterType::Fetch => "Fetch",
            CounterType::Chorus => "Chorus",
            CounterType::Spore => "Spore",
            CounterType::Bore => "Bore",
            CounterType::Tide => "Tide",
            CounterType::Flood => "Flood",
            CounterType::Bounty => "Bounty",
            CounterType::Oil => "Oil",
            CounterType::Blight => "Blight",
            CounterType::Valor => "Valor",
            CounterType::Defense => "Defense",
            CounterType::Possession => "Possession",
            CounterType::Nest => "Nest",
            CounterType::Fire => "Fire",
            CounterType::Conqueror => "Conqueror",
            CounterType::Muster => "Muster",
            CounterType::Acorn => "Acorn",
            CounterType::Incubation => "Incubation",
            CounterType::Revival => "Revival",
            CounterType::Stash => "Stash",
            CounterType::Croak => "Croak",
            CounterType::Credit => "Credit",
            CounterType::Rev => "Rev",
            CounterType::Divinity => "Divinity",
            CounterType::Devotion => "Devotion",
            CounterType::Aim => "Aim",
            CounterType::Theft => "Theft",
            CounterType::Training => "Training",
            CounterType::Fellowship => "Fellowship",
            CounterType::Bait => "Bait",
            CounterType::Supply => "Supply",
            CounterType::Unlock => "Unlock",
            CounterType::Palliation => "Palliation",
            CounterType::Eon => "Eon",
            CounterType::Blaze => "Blaze",
            CounterType::Phylactery => "Phylactery",
            CounterType::Filibuster => "Filibuster",
            CounterType::Petal => "Petal",
            CounterType::Arrow => "Arrow",
            CounterType::Infection => "Infection",
            CounterType::Fungus => "Fungus",
            CounterType::Storage => "Storage",
            CounterType::Depletion => "Depletion",
            CounterType::Shell => "Shell",
            CounterType::Hourglass => "Hourglass",
            CounterType::Feather => "Feather",
            CounterType::Gold => "Gold",
            CounterType::Trap => "Trap",
            CounterType::Polyp => "Polyp",
            CounterType::Ore => "Ore",
            CounterType::Death => "Death",
            CounterType::Rust => "Rust",
            CounterType::Corruption => "Corruption",
            CounterType::Bloodline => "Bloodline",
            CounterType::Slime => "Slime",
            CounterType::Descent => "Descent",
            CounterType::Corpse => "Corpse",
            CounterType::Rally => "Rally",
            CounterType::Enlightened => "Enlightened",
            CounterType::Spite => "Spite",
            CounterType::Strife => "Strife",
            CounterType::Fury => "Fury",
            CounterType::Night => "Night",
            CounterType::Bribery => "Bribery",
            CounterType::Hoofprint => "Hoofprint",
            CounterType::Soul => "Soul",
            CounterType::Voyage => "Voyage",
            CounterType::Ritual => "Ritual",
            CounterType::Hour => "Hour",
            CounterType::Cage => "Cage",
            CounterType::Blessing => "Blessing",
            CounterType::Component => "Component",
            CounterType::Ingredient => "Ingredient",
            CounterType::Landmark => "Landmark",
            CounterType::Plan => "Plan",
            CounterType::Takeover => "Takeover",
            CounterType::Necrodermis => "Necrodermis",
            CounterType::Vow => "Vow",
            CounterType::Duty => "Duty",
            CounterType::Memory => "Memory",
            CounterType::Ingenuity => "Ingenuity",
            CounterType::Discovery => "Discovery",
            CounterType::Prey => "Prey",
            CounterType::Incarnation => "Incarnation",
            CounterType::Film => "Film",
            CounterType::Knowledge => "Knowledge",
            CounterType::Kick => "Kick",
            CounterType::Rejection => "Rejection",
            CounterType::Ghostform => "Ghostform",
            CounterType::Awakening => "Awakening",
            CounterType::Hope => "Hope",
            CounterType::Feeding => "Feeding",
            CounterType::Harmony => "Harmony",
            CounterType::Saurian => "Saurian",
            CounterType::Sin => "Sin",
            CounterType::Slumber => "Slumber",
            CounterType::Story => "Story",
            CounterType::Winch => "Winch",
            CounterType::Wind => "Wind",
            CounterType::Pressure => "Pressure",
            CounterType::Hunger => "Hunger",
            CounterType::Elixir => "Elixir",
            CounterType::Pain => "Pain",
            CounterType::Magnet => "Magnet",
            CounterType::Suspect => "Suspect",
            CounterType::Hit => "Hit",
            CounterType::Everything => "Everything",
            CounterType::Contested => "Contested",
            CounterType::Eyeball => "Eyeball",
            CounterType::Brick => "Brick",
            CounterType::Cell => "Cell",
            CounterType::Unity => "Unity",
            CounterType::Ribbon => "Ribbon",
            CounterType::Brain => "Brain",
            CounterType::Aegis => "Aegis",
            CounterType::Egg => "Egg",
            CounterType::Judgment => "Judgment",
            CounterType::Phyresis => "Phyresis",
        }
    }
}

/// Counter types that can be placed on permanents or players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterType {
    PlusOnePlusOne,
    MinusOneMinusOne,
    /// -0/-1 counter (Shield Sphere-adjacent block-cost counters).
    MinusZeroMinusOne,
    /// -1/-0 counter.
    MinusOneMinusZero,
    /// +1/+0 counter (Clockwork Avian's wind-up charge).
    PlusOnePlusZero,
    /// +0/+1 counter (Living Armor, Necropolis).
    PlusZeroPlusOne,
    /// +2/+0 counter (Frankenstein's Monster).
    PlusTwoPlusZero,
    /// +0/+2 counter (Frankenstein's Monster).
    PlusZeroPlusTwo,
    /// +2/+2 counter (Baron Sengir).
    PlusTwoPlusTwo,
    /// +1/+2 counter (Armor Thrull).
    PlusOnePlusTwo,
    /// -2/-1 counter (Contagion).
    MinusTwoMinusOne,
    /// Ebon Praetor.
    MinusTwoMinusTwo,
    /// Currency counter (Trade Caravan) — pure bookkeeping, no P/T effect.
    Currency,
    /// -0/-2 counter (Spirit Shackle).
    MinusZeroMinusTwo,
    /// Glyph counter (Glyph of Delusion) — the bearer doesn't untap while it
    /// carries one, and sheds one each upkeep.
    Glyph,
    /// Sleep counter (Venarian Gold) — same lock, its own kind.
    Sleep,
    /// Matrix counter (Life Matrix) — spend one to regenerate.
    Matrix,
    /// Hatchling counter (Triassic Egg).
    Hatchling,
    /// Intervention counter (Divine Intervention).
    Intervention,
    /// Pupa counter (Cocoon) — the enchanted creature is locked down while it
    /// carries one, and sheds one each upkeep.
    Pupa,
    /// Dream counter (Rasputin Dreamweaver) — spent for mana or prevention.
    Dream,
    /// Pin counter (Voodoo Doll) — one per upkeep, spent as damage.
    Pin,
    Loyalty,
    Charge,
    /// CR 122 — the manifestation counter Arbiter of the Ideal puts on the
    /// permanent it cheats in. A pure marker.
    Manifestation,
    /// Blood counter — Font of Agonies banks one per point of life paid;
    /// remove four to destroy a creature. Not the Blood artifact token.
    Blood,
    /// Plague counter — Plague Boiler's upkeep tally; at three it sacrifices
    /// itself and destroys every nonland permanent.
    Plague,
    /// Fuse counter — Goblin Bomb's upkeep coin-flip tally; remove five to
    /// deal 20. Distinct from `Charge` so the two don't share a pool.
    Fuse,
    /// Funk counter — Temp of the Damned.
    Funk,
    /// Wind counter — Cyclone's escalating upkeep tally.
    Wind,
    /// Cube counter — Delif's Cube banks one per unblocked attack; spend one to regenerate.
    Cube,
    /// Pressure counter — Magma Mine's charge-then-blow tally. Distinct from
    /// `Charge` so a Charge-matters payoff doesn't read it.
    Pressure,
    /// Hunger counter — Fasting's upkeep tally; at five the enchantment is
    /// destroyed.
    Hunger,
    /// Mine counter — Mine Layer's land trap; a mined land that taps is
    /// destroyed.
    Mine,
    /// Shred counter — Cephalid Vandal's self-milling upkeep tally.
    Shred,
    /// Carrion counter — Osai Vultures' end-step tally of dead creatures;
    /// remove two to pump.
    Carrion,
    /// Magnet counter — Magnetic Web's lure/compulsion pair.
    Magnet,
    /// Delay counter — Delaying Shield banks damage dealt to its controller
    /// here and cashes it in at upkeep.
    Delay,
    Time,
    Poison,
    Lore,
    Fade,
    Age,
    Level,
    Energy,
    Experience,
    Stun,
    Verse,
    /// Impostor counter — Illicit Masquerade marks the creatures it exiles.
    Impostor,
    /// Bloodstain counter — Blood Spatter Analysis's five-death fuse.
    Bloodstain,
    /// Omen counter — Celestial Convergence's seven-turn fuse.
    Omen,
    /// Azor's Elocutors — a slow win condition (5 filibuster counters).
    Filibuster,
    Shield,
    Wish,
    /// Invitation counter — Wedding Announcement's end-step tally.
    Invitation,
    /// Petal counter — Lotus Blossom's upkeep tally; cash them in for that
    /// many mana of one colour.
    Petal,
    /// CN2 Deadly Designs — the shared "plot" counter anyone can add.
    Plot,
    /// Page counter — Strixhaven Book artifacts (Diary of Dreams). Builds up on
    /// instant/sorcery cast and discounts the host's activated ability one for
    /// one. The counter-scaled cost reduction itself is not yet wired (see
    /// TODO.md), but counters tick up correctly.
    Page,
    /// Winch counter — Mercadian Lift's crank; remove X to deploy a creature
    /// with mana value X from hand.
    Winch,
    /// Scream counter — All Hallow's Eve's exile fuse; one comes off each of
    /// the owner's upkeeps and the card cashes in when the last is removed.
    Scream,
    /// Essence Bottle's stored life (TMP).
    Elixir,
    /// Torture Chamber's accumulating damage (TMP).
    Pain,
    /// Doom counter — Armageddon Clock's upkeep tally; it burns everyone for
    /// that much each draw step.
    Doom,
    /// Growth counter — used on enchantments that count tutoring or
    /// life-gain progress (Comforting Counsel, "as long as N or more
    /// growth counters …"). Distinct from `Charge` so the static-toggle
    /// variants don't collide.
    Growth,
    /// Prepared counter — the SOS "prepared" designation (count-1 flag). While
    /// a creature with a `prepare_spell` carries it, its controller may cast a
    /// copy of that spell from exile via `GameAction::CastPrepareSpell`, which
    /// removes the counter. "Only creatures with prepare spells can become
    /// prepared" is enforced at the target via
    /// `SelectionRequirement::HasPrepareSpell`. See `.claude/prepared.md`.
    Prepared,
    /// Finality counter — CR 122.1h. One or more finality counters on a
    /// permanent create a replacement effect: "If this permanent would
    /// be put into a graveyard from the battlefield, exile it instead."
    /// Implemented in `resolve_zone_change` by redirecting Battlefield
    /// → Graveyard to Battlefield → Exile when the moving card has at
    /// least one finality counter.
    Finality,
    /// Indestructible counter (CR 122.1 / 702.12): with one or more on it, a
    /// permanent can't be destroyed, exactly like the keyword (Zopandrel,
    /// Hunger Dominus).
    Indestructible,
    /// Silver counter — a pure bookkeeping marker placed on cards in exile
    /// (Karn, Scion of Urza). His +1 exiles a card with a silver counter;
    /// his −1 returns a card you own with a silver counter from exile to
    /// hand.
    Silver,
    /// Luck counter — pure bookkeeping marker. Chance Encounter accrues one
    /// per won coin flip and wins the game at ten (CR 705.1 payoff).
    Luck,
    /// Quest counter — accrues on quest enchantments (Beastmaster Ascension:
    /// one per creature you control that attacks; at 7+ counters its team
    /// anthem switches on via a `StaticEffect::PumpTeamIf` threshold).
    Quest,
    /// Fire counter — TLA artifacts/Vehicles that grow or animate as they
    /// accumulate them (War Balloon: 3+ fire → artifact creature).
    Fire,
    /// Conqueror counter — TLA "as long as this has a conqueror counter"
    /// threshold marker (Zhao, the Moon Slayer: at 1+ conqueror counters,
    /// nonbasic lands become Mountains via `LandTypeChangerWhileCounters`).
    Conqueror,
    /// Study counter — Strixhaven bookkeeping marker on cards in exile
    /// (Kianne // Imbraham). Cards exiled with study counters are tallied by
    /// `Value::DistinctManaValuesInExileWithCounter` (Kianne's Fractal) and
    /// returned via `Effect::ReturnFromExileWithCounter` (Imbraham).
    Study,
    /// Book counters (Spell Satchel's magecraft stockpile).
    Book,
    /// Gem counters (Briber's Purse).
    Gem,
    /// Point counter — Strixhaven Stadium's combat-damage score. Ten or
    /// more on the Stadium ends the game for the damaged opponent.
    Point,
    /// Influence counter — Palantír of Orthanc's end-step tally.
    Influence,
    /// Hone counter — Strixhaven cast-from-exile timer (Uvilda, Dean of
    /// Perfection). An instant/sorcery exiled with hone counters ticks one off
    /// each of the owner's upkeeps; when the last is removed it becomes
    /// castable from exile for {4} less (`game/exiled_ticks.rs`).
    Hone,
    /// Burden counter — The One Ring's draw/life tally.
    Burden,
    /// Ice counter — Thing in the Ice ticks one off per instant/sorcery you
    /// cast; when the last is removed it transforms (CR 712).
    Ice,
    /// Fate counter — Oblivion Stone's bookkeeping marker; permanents with
    /// one survive its destroy-everything activation.
    Fate,
    /// Scroll counter — Aretopolis.
    Scroll,
    /// Exposure counter — Aplan Mortarium.
    Exposure,
    /// Eruption counter — Pompeii.
    Eruption,
    /// Soot counter — Smokestack's per-upkeep sacrifice tally.
    Soot,
    /// Void counter — Dauthi Voidwalker's stamp on opponents' cards its
    /// replacement exiles; its sacrifice ability frees one for a free play.
    Void,
    /// Ki counter — Kamigawa flip cards (Cunning Bandit, Faithful Squire,
    /// Hired Muscle, …) accrue these on Spirit/Arcane casts and flip at two or
    /// more; the bottom faces spend them for their activated abilities.
    Ki,
    /// Coin counter — Athreos, Shroud-Veiled marks creatures with these; when
    /// a coin-countered creature dies, its card returns under Athreos's
    /// controller's control.
    Coin,
    /// Tide counter — Homarid, Tidal Influence.
    Tide,
    /// CR 122 — a flood counter (Quicksilver Fountain: a land with one is an
    /// Island).
    Flood,
    /// Cyclopean Tomb: a land with a mire counter on it is a Swamp.
    Mire,
    /// Bounty counter — Chevill, Bane of Monsters marks an opponent's
    /// creature/planeswalker; when a bounty-countered creature dies, Chevill's
    /// controller draws and gains a life.
    Bounty,
    /// Oil counter — a generic resource counter on Phyrexian permanents,
    /// spent by activated abilities (Glistener Seer, Migloz).
    Oil,
    /// Blight counter (Ultima, Origin of Oblivion; Rottenmouth Viper).
    Blight,
    /// Valor counter — the MID/VOW Adversary cycle's "pay-any-number-of-times"
    /// counter, scaling a `PumpPTPerCounterOnSource` team anthem (Intrepid
    /// Adversary).
    Valor,
    /// Defense counter — CR 310.7. A battle enters with a number of defense
    /// counters equal to its printed defense; combat/noncombat damage removes
    /// that many, and when the last is removed the battle is defeated
    /// (`EventKind::BattleDefeated`).
    Defense,
    /// Possession counter — DSK Unwilling Vessel accrues one per Eerie
    /// trigger; on death it mints an X/X Spirit where X is the count.
    Possession,
    /// Nest counter — DSK Twitching Doll accrues one each time its mana
    /// ability is used; sacrificing it makes a Spider per counter on it.
    Nest,
    /// Muster counter — Assemble the Legion tallies one each upkeep and mints a
    /// Soldier token per counter on it.
    Muster,
    /// Acorn counter — Chitterspitter accrues one per sacrificed token and
    /// scales its Squirrel anthem by the count.
    Acorn,
    /// Incubation counter — Drake Hatcher tallies combat damage dealt; remove
    /// three to mint a 2/2 flying Drake.
    Incubation,
    /// Revival counter — Nine-Lives Familiar enters with eight; on death it
    /// returns with one fewer at the next end step while any remain.
    Revival,
    /// Stash counter — Tinybones, Bauble Burglar stamps exiled discarded cards;
    /// their owner isn't you, but you may play them from exile.
    Stash,
    /// Croak counter — Grolnok, the Omnivore exiles milled permanent cards
    /// with one; you may play them while Grolnok remains.
    Croak,
    /// Credit counter — Icatian Moneychanger's bank, cashed in for life.
    Credit,
    /// Rev counter — Chainsaw gains one whenever creatures die and pumps the
    /// equipped creature by that many.
    Rev,
    /// Divinity counter — the Myojin cycle enters with one if cast from hand;
    /// it grants indestructibility and fuels a one-shot activated ability.
    Divinity,
    /// Devotion counter — Pious Kitsune's upkeep tally / Bloodthirsty Ogre's
    /// -X/-X fuel (CHK).
    Devotion,
    /// Aim counter — Hankyu banks one per activation and spends the lot as
    /// damage (CHK).
    Aim,
    /// Theft counter — Night Dealings banks one per point of damage its
    /// controller's sources deal; remove X to tutor a mana-value-X card.
    Theft,
    /// Training counter — Sensei Golden-Tail's sorcery-speed bushido grant.
    Training,
    /// Fellowship counter — Banner of Kinship enters with one per chosen-type
    /// creature; the chosen type gets +1/+1 per counter.
    Fellowship,
    /// Bait counter — Fishing Pole accrues one per activation; removing one on
    /// the equipped creature's untap mints a 1/1 Fish.
    Bait,
    /// Supply counter — Stocking the Pantry accrues one whenever you put +1/+1
    /// counters on a creature you control; remove one to draw.
    Supply,
    /// Unlock counter — MKM's Cryptex tallies one per collect-evidence
    /// activation; its sacrifice ability is gated on five or more.
    Unlock,
    /// Palliation counter — Palliation Accord accrues one whenever an opponent's
    /// creature becomes tapped; remove one to prevent 1 damage to you.
    Palliation,
    /// Eon counter — Magosi, the Waterveil banks one when you skip a turn and
    /// cashes it in for an extra turn.
    Eon,
    /// Blaze counter — Obsidian Fireheart sets a land on fire; the land keeps
    /// burning its controller for 1 each upkeep, source or no source.
    Blaze,
    /// Phylactery counter — Phylactery Lich anchors its indestructibility to
    /// an artifact; losing every phylactery-countered permanent kills it.
    Phylactery,
    /// Arrow counter — Archery Training accrues one each upkeep and fuels the
    /// enchanted creature's "deals X damage" tap ability (UDS).
    Arrow,
    /// Infection counter — Festering Wound accrues one each of your upkeeps and
    /// bites the enchanted creature's controller for the count (UDS).
    Infection,
    /// Sporogenesis — a fungus counter; a creature carrying them mints one
    /// Saproling per counter when it dies.
    Fungus,
    /// Storage counter — the MMQ storage lands bank one per tap and cash any
    /// number in for that much colored mana.
    Storage,
    /// Depletion counter — the MMQ depletion lands enter with two and are
    /// sacrificed once the last one is spent.
    Depletion,
    /// Invasion's Temporal Distortion — a tap-tracking counter that blocks
    /// the next untap.
    Hourglass,
    /// Kangee, Aerie Keeper's kicked-X counters, which pump other Birds.
    Feather,
    /// Aurification's gold counters (CR 122.1 — a marker counter).
    Gold,
    /// Roc Hatchling's shell counters — it enters with four and sheds one per
    /// upkeep, growing up once the last comes off.
    Shell,
    /// Trap Digger's trap counters — a marker on a land, spent by sacrificing it.
    Trap,
    /// Coral Reef's polyp counters — spent to grow other creatures.
    Polyp,
    /// Orcish Mine's ore counters — the Aura's countdown to destroying its host.
    Ore,
    /// Bogardan Phoenix — set once its recursion has been used.
    Death,
    /// Corrosion — an artifact dies once its mana value is at most its rust count.
    Rust,
    /// Geyadrone Dihada — marks what her protection ignores and her -7 takes.
    Corruption,
    /// Edgar Markov's Coffin — its upkeep tally; three transform it back.
    Bloodline,
    /// Slime counters — Sludge Monster strips the abilities of non-Horrors
    /// carrying one; Toxrill, the Corrosive shrinks each opponent's creature
    /// by -1/-1 per counter.
    Slime,
    /// Descent into Avernus's descent counters — two a turn, and the tally is
    /// both the Treasure each player makes and the damage each player takes.
    /// Its own kind rather than `Charge`: the printed word is what a "remove a
    /// charge counter" cost or a charge-counter payoff would look for.
    Descent,
    /// Corpse counter — From the Catacombs marks what it reanimated; a
    /// "creature with a corpse counter" payoff would read it (CLB).
    Corpse,
    /// Rally counter — Aligned Heart's flurry tally (TDC).
    Rally,
    /// Enlightened counter — The Book of Exalted Deeds' memory aid (CR 122.1;
    /// the granted ability isn't tied to it).
    Enlightened,
    /// Story counter — Staff of the Storyteller's token tally (ONC).
    Story,
    /// Exalted counter — an instance of exalted for each (CR 122.1b, 702.83;
    /// Emissary of Soulfire): `add_counters` / `remove_counters` keep the
    /// triggers in step.
    Exalted,
    /// Spite counter — Curse of Vengeance's tally of the cursed player's spells.
    Spite,
    /// Strife counter — Crescendo of War adds one each upkeep and pumps
    /// attackers (and your blockers) per counter.
    Strife,
    /// Night counter — Replicating Ring gains one each upkeep; at eight they
    /// all come off and eight Replicated Rings are made.
    Night,
    /// Fury counter — Charging Cinderhorn gains one at each end step in which
    /// no creature attacked, and burns that player for the count.
    Fury,
    /// Bribery counter — Gwafa Hazid, Profiteer's mark: a creature carrying
    /// one can't attack or block while Gwafa's static says so.
    Bribery,
    /// Hoofprint counter — Hoofprints of the Stag's tally of cards drawn.
    Hoofprint,
    /// Soul counter — Séance Board's morbid tally, the mana it taps for.
    Soul,
    /// Cage counter — Mairsil, the Pretender has the activated abilities of
    /// the cards its controller owns in exile with one on them.
    Cage,
    /// Blessing counter — Boon of the Spirit Realm's constellation tally, the
    /// team pump it grants.
    Blessing,
    /// Ingredient counter — Communal Brewing's tally, the extra +1/+1
    /// counters each creature spell you cast enters with.
    Ingredient,
    /// Treasure Map's landmark counters (three transform it).
    Landmark,
    /// Plan counters — Glorious Purpose's tally (the sixth sacrifices it and
    /// casts from the top four).
    Plan,
    /// The Master, Formed Anew — marks the exiled creature it may copy.
    Takeover,
    /// Necrodermis counters — The War in Heaven's mark on what it returns.
    Necrodermis,
    /// Vow counter — Promise of Loyalty's mark: a creature carrying one can't
    /// attack the vow's caster or their planeswalkers.
    Vow,
    /// Duty counter — Immortal Obligation's mark: goaded, and can't attack or
    /// block against the obligation's caster, while it's there.
    Duty,
    /// Slumber counter — Arixmethes, Slumbering Isle is a land, not a
    /// creature, while it has one.
    Slumber,
    /// Component counter — Component Pouch's store: its d20 ability adds them,
    /// its mana ability removes one for two mana.
    Component,
    /// Suspect counter — Investigator's Journal's draw fuel.
    Suspect,
    /// Hit counter — Mari, the Killing Quill's mark on an opponent's creature
    /// card it exiles; an outlaw's combat damage cashes one in.
    Hit,
    /// Everything counter — Omo, Queen of Vesuva's mark: a land with one is
    /// every land type, a nonland creature with one every creature type.
    Everything,
    /// Contested counter — Turf War's mark: a creature dealing combat damage
    /// to a player takes one of their lands carrying one.
    Contested,
    /// Eyeball counter — Jar of Eyeballs' tally of your creatures dying.
    Eyeball,
    /// Brick counter — Oracle's Vault's tally toward its free play.
    Brick,
    /// Cell counter — Sephiroth, Fallen Hero's Jenova Cells.
    Cell,
    /// Call for Unity's anthem counter.
    Unity,
    /// Prize Pig's lifegain tally.
    Ribbon,
    /// Rex, Cyber-Hound's mark on an exiled creature card.
    Brain,
    /// Cosima, God of the Voyage's tally while it is exiled on its voyage.
    Voyage,
    /// Heirloom Mirror's tally toward transforming.
    Ritual,
    /// Midnight Clock's hour counters — its twelfth wheels your hand.
    Hour,
    /// Pako, Arcane Retriever's mark on the cards it exiles (Haldan plays them).
    Fetch,
    /// Malcolm, Alluring Scoundrel's tally of its combat hits; four or more
    /// lets the looted card be cast free.
    Chorus,
    /// The Thallids' spore counters (three buy a Saproling).
    Spore,
    /// Brass's Tunnel-Grinder's bore counters (three transform it).
    Bore,
    /// Memory counter — The Animus and Altaïr Ibn-La'Ahad's mark on the
    /// legendary creature cards they exile.
    Memory,
    /// Lady Octopus, Inspired Inventor's ingenuity counters (her free
    /// artifact cast reads them).
    Ingenuity,
    /// Lara Croft, Tomb Raider's mark on the cards she exiles.
    Discovery,
    /// Tetzimoc, Primal Death's mark (its entry destroys the marked).
    Prey,
    /// Nine Lives' tally of prevented damage events (nine exiles it).
    Incarnation,
    /// Peter Parker's Camera's film (each copies an ability).
    Film,
    /// Zethi, Arcane Blademaster's kick counters on the instants it exiles.
    Kick,
    /// Tolarian Contempt's rejection counters.
    Rejection,
    /// The Magic Mirror's knowledge counters.
    Knowledge,
    /// Kaya the Inexorable's ghostform counter (a reminder; the granted
    /// trigger works without it).
    Ghostform,
    /// Liege of the Tangle's awakening counters (each marked land is an 8/8
    /// Elemental creature while it has one).
    Awakening,
    /// Dawn of a New Age's hope counters (one per creature as it enters).
    Hope,
    /// Nazar, the Velvet Fang's feeding counters (one per life gain).
    Feeding,
    /// Instrument of the Bards' harmony counters (the tutored mana value).
    Harmony,
    /// Sauron, Dino Devotee's saurian counters (a green 5/5 Dinosaur while
    /// it has one).
    Saurian,
    /// The Darkhold's sin counters (one per draw activation).
    Sin,
    /// Livio, Oathsworn Sentinel's aegis counters (on the cards it exiles,
    /// which its second ability returns).
    Aegis,
    /// Xira, the Golden Sting's egg counters (its death watch reads them).
    Egg,
    /// Faithbound Judge // Sinner's Judgment's judgment counters.
    Judgment,
    /// Weatherlight Compleated's phyresis counters.
    Phyresis,
    /// Xathrid Gorgon's marker; it carries no rule of its own.
    Petrification,
    /// Grasping Shadows // Shadows' Lair's dread counters.
    Dread,
    /// Rotisserie Elemental's skewer counters.
    Skewer,
    /// Olinda the Oblivious's odor counters.
    Odor,
    /// Shy Town's shy counters.
    Shy,
    /// Sky Deck's glass counters.
    Glass,
    /// Musician's music counters (the granted upkeep toll reads them).
    Music,
    /// Evelyn, the Covetous's collection counters, on the cards she exiles.
    Collection,
    /// Flamewar, Streetwise Operative's intel counters, on its face-down exiles.
    Intel,
    /// The Dragon-Kami Reborn's hatching counters on its face-down exiles
    /// (Dragon-Kami's Egg casts creature spells from among them).
    Hatching,
    /// Smoldering Egg's ember counters (seven transform it).
    Ember,
    /// Fraying Line's rope counters (a creature without one is exiled).
    Rope,
    /// Braided Net's net counters.
    Net,
    /// Descent into Madness's despair counters.
    Despair,
    /// Dread Wight's paralyzation counters.
    Paralyzation,
    /// Soul Echo's echo counters.
    Echo,
    /// CR 718 — a midway counter on an Attraction (Myra the Magnificent).
    Midway,
    /// Beckett Mariner, Impetuous Ensign's promotion counters.
    Promotion,
    /// Peace in Our Time's tally of skipped attacks.
    Peace,
    /// Heliod's Punishment's task counters (its four-upkeep timer).
    Task,
    /// Alien Invasion's invasion counters.
    Invasion,
    /// Embodiment of Flame's flame counters.
    Flame,
    /// Fylgja's and Ursine Fylgja's healing counters.
    Healing,
    /// Tornado's and Daredevil Dragster's velocity counters.
    Velocity,
    /// Living Artifact's vitality counters.
    Vitality,
    /// Makeshift Mannequin.
    Mannequin,
    /// Magnanimous Magistrate.
    Reprieve,
    /// Energy Vortex.
    Vortex,
    /// Rogue Skycaptain.
    Wage,
    /// Chromatic Armor.
    Sleight,
    /// Spectacle of Destruction.
    Wreck,
    /// Bag of Stroopwafels.
    Stroopwafel,
    /// Moth Herb Elixir.
    AcquiredTaste,
    /// Famous Museum.
    Art,
    /// The Knight of Weeks.
    Day,
    /// The Radioactive Gravymaker.
    Gravy,
    /// Slobad, Actually Just Fine.
    Rebuilding,
    /// Dairy Cow.
    Milk,
    /// The Fallen Apart.
    Arm,
    Leg,
    /// Snow Mercy.
    Globe,
    /// Muraganda Eldrazi.
    Primeval,
    /// Underdark Beholder.
    Eyestalk,
    /// Wrath of Sod.
    Manabond,
    /// Bandit's Haul.
    Loot,
    /// Critter, Behind the Camera.
    Recording,
    /// Gemstone Mine.
    Mining,
    /// Helix Pinnacle.
    Tower,
    /// Icatian Javelineers.
    Javelin,
    /// Legacy's Allure.
    Treasure,
    /// Necropolis of Azar.
    Husk,
    /// Ominous Seas.
    Foreshadow,
    /// Prism Array.
    Crystal,
    /// Quarantine Field.
    Isolation,
    /// Serrated Arrows.
    Arrowhead,
    /// Spaghetti Junction.
    Traffic,
}

/// Every zone a card can occupy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Exile,
    Stack,
    Command,
    /// CR 407 — the ante zone. Only exists while playing for ante; the winner
    /// takes everything in it (CR 407.2).
    Ante,
}

/// The "unless [...]" payment menu for `Keyword::Ward`: what the controller of
/// the targeting spell/ability may pay to avoid the counter. `Mana` carries a
/// full `ManaCost` so coloured Ward ("Ward—{U}") works; `WardCost::generic(n)`
/// builds the common `{N}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WardCost {
    Mana(crate::mana::ManaCost),
    /// Generic mana equal to the resolution's declared `{X}` — "unless its
    /// controller pays {X}" (Excise).
    GenericXFromCost,
    /// Generic mana equal to the number of `CounterType` counters on the
    /// ability's source (Primordial Ooze's escalating upkeep).
    GenericCountersOnSource(CounterType),
    /// "… pay {N} for each [counter] on it" (Rogue Skycaptain).
    GenericPerCounterOnSource(CounterType, u32),
    /// Generic mana equal to the experience counters the source's controller
    /// has — "ward {X}, where X is the number of experience counters you
    /// have" (Minthara, Merciless Soul).
    GenericControllerExperience,
    Life(u32),
    /// Compound "Ward—{cost}, Pay N life" (Ovika, Enigma Goliath; Gisa, the
    /// Hellraiser). Both halves must be paid or the spell/ability is countered.
    ManaAndLife(crate::mana::ManaCost, u32),
    Discard(u32),
    /// "…unless you discard `0` cards at random" (Balduvian Horde).
    DiscardRandom(u32),
    /// "…unless you discard a [filter] card" — the filtered sibling of
    /// `Discard` (Body Snatcher). Unpayable when the hand holds too few
    /// matching cards.
    DiscardMatching(std::sync::Arc<SelectionRequirement>, u32),
    /// "Reveal a [filter] card in your hand" (Ruthless Ripper's morph cost,
    /// CR 702.37 / 701.20): payable while the hand holds a match; the card
    /// stays in hand.
    RevealMatching(std::sync::Arc<SelectionRequirement>),
    /// "...unless its controller discards their hand." (Perplex.) Payable
    /// even from an empty hand — discarding zero cards is a legal payment.
    DiscardHand,
    /// "Ward—Blight N." (CR 701.68 — Auntie Ool, Cursewretch.) The warding
    /// player must put N -1/-1 counters on a creature they control.
    Blight(u32),
    /// "Ward—Get N poison counters." (The Serpent Society.) Always payable:
    /// the warding player gets the counters (CR 122.1f).
    Poison(u32),
    /// "Ward—Collect evidence N." (CR 701.59 — Axebane Ferox.) The warding
    /// player must exile cards with total mana value ≥ N from their graveyard.
    CollectEvidence(u32),
    /// "…unless you exile N cards from your graveyard" (Rotting Giant).
    /// Unpayable when the graveyard holds fewer than N cards; auto-pay takes
    /// the cheapest.
    ExileFromGraveyard(u32),
    /// "…unless you put N cards from your graveyard on the bottom of your
    /// library" (Anurid Scavenger). Unpayable when the graveyard is too small;
    /// auto-pay bottoms the cheapest.
    BottomFromGraveyard(u32),
    /// "…unless you exile the top [filter] card of your graveyard" (Barrow
    /// Ghoul, Circling Vultures). The graveyard is ordered, so "the top one"
    /// is the last matching card — no choice to make.
    ExileTopFromGraveyardMatching(std::sync::Arc<SelectionRequirement>),
    /// "…unless you return a [filter] card from your graveyard to your hand"
    /// (Harvest Wurm). Auto-pay returns the cheapest match.
    ReturnMatchingFromGraveyardToHand(std::sync::Arc<SelectionRequirement>),
    /// "…unless [player] has [this source] deal N damage to them" — the
    /// Odyssey pay-in-damage menu (Blazing Salvo, Lava Blister, Molten
    /// Influence). Always payable; the damage comes from the effect's source.
    DamageFromSource(u32),
    /// `DamageFromSource` for damage equal to the source's computed power at
    /// payment time (Combustion Man).
    DamageSourcePower,
    SacrificeCreature,
    /// "…unless you sacrifice a [filter]" — the filtered sibling of
    /// `SacrificeCreature` (Endless Wurm's enchantment, Contamination's
    /// creature). Unpayable when nothing matches.
    SacrificeMatching(std::sync::Arc<SelectionRequirement>),
    /// "Ward—Sacrifice N permanents." (Ulamog, the Defiler.)
    SacrificePermanents(u32),
    /// "…unless you sacrifice N [filter]" — the counted sibling of
    /// `SacrificeMatching` ("Morph—Sacrifice two Mountains", Skirk Volcanist).
    /// Unpayable when fewer than N match.
    SacrificeMatchingN(std::sync::Arc<SelectionRequirement>, u32),
    /// "…unless you return N [filter] you control to their owner's hand"
    /// ("Morph—Return a Bird you control to its owner's hand", Raven Guild
    /// Initiate; Ovinomancer's three basics). Unpayable when fewer than N match.
    ReturnMatchingToHand(std::sync::Arc<SelectionRequirement>, u32),
    /// "{X}, where X is this creature's power" — a dynamic generic cost read
    /// off the source's computed power at payment time (Esper Sentinel's
    /// rhystic tax).
    GenericSourcePower,
    /// "{X}, where X is that creature's mana value" — generic mana equal to
    /// the effect's first target's mana value at payment (Arcum's Whistle).
    GenericTargetManaValue,
    /// "Pay life equal to this creature's power" — a dynamic life cost read
    /// off the source's computed power at payment time (Phyrexian Fleshgorger).
    LifeSourcePower,
    /// "...unless you remove a counter from a permanent you control" (Chisei,
    /// Heart of Oceans). Unpayable when no controlled permanent has a counter.
    RemoveCounterFromPermanent,
    /// "…unless you pay its mana cost" — the printed cost of the permanent the
    /// source is attached to (Essence Leak).
    ManaCostOfAttached,
    /// "…unless that player pays {cost} or N life" — a two-way menu (Erosion).
    /// Auto-payment prefers the mana half and falls back to the life half.
    ManaOrLife(crate::mana::ManaCost, u32),
    /// "…unless that spell's controller pays {B} or {3}" — two mana menus,
    /// the payer's choice (Thrull Wizard). Auto-payment takes the first it
    /// can afford.
    ManaOrMana(crate::mana::ManaCost, crate::mana::ManaCost),
    /// "Ward—Discard N cards or pay {cost}" (Titania, Rugged Rumbler).
    /// Auto-payment takes the mana when it can and discards otherwise.
    ManaOrDiscard(crate::mana::ManaCost, u32),
    /// "…unless they sacrifice that [permanent]" — the permanent the source
    /// Aura is attached to, specifically (Curse Artifact). Unpayable once the
    /// Aura has come unattached.
    SacrificeAttachedHost,
    /// "Ward—Waterbend {N}" (The Unagi of Kyoshi Island, CR 701.67): {N} where
    /// each artifact or creature the payer taps pays {1}.
    Waterbend(u32),
}

impl WardCost {
    /// `Ward {N}` — pay {N} generic mana. The common printed shape.
    pub fn generic(n: u32) -> Self {
        Self::Mana(crate::mana::ManaCost::new(vec![
            crate::mana::ManaSymbol::Generic(n),
        ]))
    }

    /// The printed cost, for display: `"Ward—pay 3 life"`. Used by the
    /// permanent view's `ward_label` and by the CR 702.21b "pay it?" prompt,
    /// which has to name the price it is asking about.
    pub fn label(&self) -> String {
        use WardCost as W;
        match self {
            W::Mana(c) => format!("Ward—{}", c.summary()),
            W::ManaAndLife(c, n) => format!("Ward—{{{}}}, pay {n} life", c.cmc()),
            W::Life(n) => format!("Ward—pay {n} life"),
            W::Discard(n) => format!("Ward—discard {n}"),
            W::DiscardRandom(n) => format!("Ward—discard {n} at random"),
            W::DiscardMatching(_, n) => format!("Ward—discard {n} matching card(s)"),
            W::RevealMatching(_) => "Reveal a matching card from your hand".to_string(),
            W::DiscardHand => "Ward—discard your hand".to_string(),
            W::Blight(n) => format!("Ward—Blight {n}"),
            W::Poison(n) => format!("Ward—get {n} poison counters"),
            W::CollectEvidence(n) => format!("Ward—Collect evidence {n}"),
            W::ExileFromGraveyard(n) => format!("Ward—exile {n} card(s) from your graveyard"),
            W::BottomFromGraveyard(n) => {
                format!("Ward—bottom {n} card(s) from your graveyard")
            }
            W::ExileTopFromGraveyardMatching(_) => {
                "Ward—exile the top matching card of your graveyard".to_string()
            }
            W::ReturnMatchingFromGraveyardToHand(_) => {
                "Ward—return a matching card from your graveyard".to_string()
            }
            W::DamageFromSource(n) => format!("Ward—take {n} damage"),
            W::SacrificeCreature => "Ward—sacrifice a creature".to_string(),
            W::SacrificeMatching(_) => "Ward—sacrifice a matching permanent".to_string(),
            W::SacrificePermanents(n) => format!("Ward—sacrifice {n} permanents"),
            W::SacrificeMatchingN(_, n) => format!("Ward—sacrifice {n} matching permanents"),
            W::ReturnMatchingToHand(_, n) => format!("Ward—return {n} matching permanent(s)"),
            W::GenericSourcePower => "Ward—{X} (this creature's power)".to_string(),
            W::GenericTargetManaValue => "{X} (that creature's mana value)".to_string(),
            W::GenericXFromCost => "Ward—{X}".to_string(),
            W::GenericCountersOnSource(kind) => {
                format!("Ward—{{X}} (this permanent's {kind:?} counters)")
            }
            W::GenericPerCounterOnSource(kind, n) => format!("{{{n}}} for each {kind:?} counter on it"),
            W::GenericControllerExperience => "Ward—{X} (your experience counters)".to_string(),
            W::LifeSourcePower => "Ward—pay life equal to this creature's power".to_string(),
            W::DamageSourcePower => "take damage equal to this creature's power".to_string(),
            W::RemoveCounterFromPermanent => {
                "Ward—remove a counter from a permanent".to_string()
            }
            W::ManaCostOfAttached => "Ward—pay the enchanted permanent's mana cost".to_string(),
            W::ManaOrLife(c, n) => format!("Ward—{{{}}} or {n} life", c.cmc()),
            W::ManaOrMana(a, b) => format!("Ward—{} or {}", a.summary(), b.summary()),
            W::ManaOrDiscard(c, n) => format!("Ward—discard {n} or {}", c.summary()),
            W::SacrificeAttachedHost => "Ward—sacrifice the enchanted permanent".to_string(),
            W::Waterbend(n) => format!("Ward—Waterbend {{{n}}}"),
        }
    }
}

/// How long a "you may play/cast that card without paying its mana cost"
/// permission stays valid after the granting effect resolves. The window
/// closes during the controller's cleanup at the named boundary; once
/// expired the `CardInstance.may_play_until` slot clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MayPlayDuration {
    /// "...until end of turn" — clears at the end of the granting turn.
    EndOfThisTurn,
    /// "...until the end of your next turn" — clears at the end of the
    /// controller's next turn (i.e. one full untap-to-cleanup cycle later).
    EndOfControllersNextTurn,
    /// "...for as long as it remains exiled" — never sweeps; the
    /// permission dies with the card's zone change (Hostage Taker, Gonti).
    WhileExiled,
    /// [`Self::WhileExiled`], and colorless mana spends as any color on it (Abstruse Appropriation, CR 609.4b).
    WhileExiledColorlessAsAny,
    /// CR 702.185a — "then you may cast it from exile on a later turn" (warp).
    WhileExiledFromALaterTurn,
    /// CR 702.94 — the Miracle window: cast it now or lose the chance.
    /// Cleared at the next step/phase transition (`advance_step`), so the
    /// reveal-on-draw offer can't be banked for a later phase with more
    /// information. Also swept at turn end like `EndOfThisTurn`.
    EndOfThisStep,
    /// "...until your next end step" (Riveteers Charm, Haste Magic, Opera
    /// Love Song, Unlucky Witness) — cleared as the holder's next end step
    /// begins, by the step-transition sweep (`clear_step_bounded_may_play`),
    /// so it is gated by the same `step_bounded_may_play` flag.
    UntilYourNextEndStep,
    /// "Until end of combat on your next turn" (Brazen Cannonade's raid card):
    /// cleared as the holder's next turn leaves its end-of-combat step, or as
    /// that turn ends if it had no combat. Step-bounded, like
    /// `UntilYourNextEndStep`.
    UntilEndOfCombatOnYourNextTurn,
    /// "Until **your** next end step" over a card another player holds —
    /// Rocco, Street Chef's "each player may play the card they exiled": ends
    /// as `seat`'s next end step begins, whoever holds it. Printed with seat
    /// 0; `GrantMayPlay` binds the granting source's controller.
    UntilSeatsNextEndStep { seat: usize },
    /// "Until **your** next turn" over a card another player holds (Memory
    /// Vessel): ends as `seat`'s next turn begins, by the turn-change sweep.
    /// Printed with seat 0; `GrantMayPlay` binds the source's controller.
    UntilSeatsNextTurn { seat: usize },
    /// "During any turn you attacked with a token, you may play that card"
    /// (Neyali, Suns' Vanguard). Never expires; the turn sweep parks the
    /// permission's `player` at [`MAY_PLAY_DORMANT`] and declaring a token
    /// attacker re-arms it for `holder` (CR 508.1 — "attacked with" is a
    /// declared attacker, not one put onto the battlefield attacking).
    TurnsHolderAttacksWithAToken { holder: usize },
    /// "During any turn you attacked with a commander, you may play those
    /// cards" (Neriv, Crackling Vanguard). `TurnsHolderAttacksWithAToken`'s
    /// sibling: dormant between turns, re-armed when `holder` declares a
    /// commander (any player's, CR 903.3) as an attacker.
    TurnsHolderAttacksWithACommander { holder: usize },
    /// "During any turn you attacked with a [type], you may cast that card"
    /// (Robber of the Rich's Rogue): `TurnsHolderAttacksWithAToken`'s sibling —
    /// live on the granting turn, dormant between turns, re-armed as `holder`
    /// declares an attacker of `creature_type` (CR 508.1).
    TurnsHolderAttacksWithType { holder: usize, creature_type: CreatureType },
    /// [`Self::TurnsHolderAttacksWithType`] for either type (Rahilda).
    TurnsHolderAttacksWithEither { holder: usize, types: [CreatureType; 2] },
    /// "You may play cards exiled with this as long as you attacked this
    /// turn" (Pick Up the Pace): dormant between turns, re-armed as `holder`
    /// declares any attacker, ended as `source` leaves (CR 611.3a). Printed
    /// with holder 0 and `CardId(0)`.
    TurnsHolderAttacks { holder: usize, source: CardId },
    /// "During any turn you attacked with this creature, you may play that
    /// card" (Goblin Researcher): dormant until `source` attacks for `holder`,
    /// and again after that turn. It outlives the creature.
    TurnsSourceAttacks { holder: usize, source: CardId },
    /// "During any turn you attacked with three or more creatures, you may
    /// play that card" (Boros Strike-Captain's battalion): re-armed as
    /// `holder` declares three or more attackers at once.
    TurnsHolderAttacksWithThreeOrMore { holder: usize },
    /// "During your turn, if an opponent lost life this turn, you may play
    /// cards exiled with this" (Theater of Horrors). Parked at
    /// [`MAY_PLAY_DORMANT`] by the turn sweep, re-armed for `holder` when an
    /// opponent of theirs loses life during their turn, and ended as `source`
    /// leaves (CR 611.3a). Printed with holder 0 and `CardId(0)`.
    HolderTurnsAfterOpponentLostLife { holder: usize, source: CardId },
    /// "You may play that card until you exile another card with this"
    /// (Superior Foes of Spider-Man, Furious Rise, Unstable Amulet). Never
    /// swept; the next card the source exiles this way revokes it.
    UntilSourceExilesAnother,
    /// "You may play lands and cast spells from among cards exiled with this"
    /// (Hedonist's Trove): lasts while `source` is on the battlefield and is
    /// usable only while the holder controls it. Printed with `CardId(0)`; the
    /// grant binds the real source ([`MayPlayDuration::bound_to_source`]) and
    /// ends in `on_left_battlefield`. With `one_spell_a_turn`, a cast parks the
    /// source's other spell grants at [`MAY_PLAY_DORMANT`] until next turn
    /// (land grants stay live). With `follows_control` the grant moves to a new
    /// controller (Nightveil Specter); without, it waits for its holder
    /// (Intrepid Paleontologist). `counts_lands`: "once each turn, you may play
    /// a card" (Evelyn) — a land play parks the grants too, lands included.
    WhileSourceOnBattlefield {
        source: CardId,
        one_spell_a_turn: bool,
        #[serde(default)]
        follows_control: bool,
        #[serde(default)]
        counts_lands: bool,
    },
    /// "You may play that card for as long as you control [this]" (Lightning,
    /// Victor Mancha, Taster of Wares, Kotose, Ghost-Spider): ends as `source`
    /// leaves or the holder loses control of it, and stays ended if control
    /// comes back (CR 611.2b). `your_turn`: only during the holder's turn
    /// (Hama, the Bloodbender). Printed with `CardId(0)`.
    WhileHolderControlsSource { source: CardId, your_turn: bool },
    /// "Threshold — As long as there are seven or more cards in your
    /// graveyard, you may cast the exiled card" (Null Summoner): a static
    /// grant of `source`'s, so it ends as `source` leaves (CR 611.3a), and
    /// usable only while the holder has threshold (CR 702.36) — checked as
    /// the card is cast (`GameState::may_play_usable`). Printed with
    /// `CardId(0)`; the grant binds the real source.
    WhileSourceOnBattlefieldWithThreshold { source: CardId },
    /// "You may play lands and cast noncreature spells from among cards you
    /// exiled that have fetch counters on them" (Haldan, Avid Arcanist): live
    /// while `holder` controls a permanent with
    /// `StaticEffect::PlayFetchCounteredExiles`, parked at
    /// [`MAY_PLAY_DORMANT`] otherwise — re-read as such a permanent enters or
    /// leaves. Printed with holder 0; the grant binds the grantee.
    WhileHolderControlsFetchPlayer { holder: usize },
    /// "During your turn, as long as you've sacrificed a nontoken permanent
    /// this turn, you may play cards exiled with this creature" (Evendo
    /// Brushrazer): parked at [`MAY_PLAY_DORMANT`] by the turn sweep, woken
    /// for `holder` by their nontoken sacrifice on their turn, and ended as
    /// `source` leaves (CR 611.3a). Printed with holder 0 and `CardId(0)`.
    HolderTurnsAfterNontokenSacrifice { holder: usize, source: CardId },
    /// "During your turn, you may play cards exiled with this" (The Temporal
    /// Anchor; Azula, Cunning Usurper adds "as though they had flash"): live on
    /// `holder`'s turns, parked at [`MAY_PLAY_DORMANT`] on everyone else's by
    /// the turn sweep, ended as `source` leaves (CR 611.3a). With `flash` the
    /// cast skips the sorcery-speed gate. Printed with holder 0 and `CardId(0)`.
    HolderTurnsWhileSource { holder: usize, source: CardId, flash: bool },
    /// "For as long as they remain exiled, you may play them if you control a
    /// [type]" (Gandalf, Goblins' Bane's Flameshape): `WhileExiled`, usable
    /// only while the holder controls a creature of `creature_type` —
    /// checked as the card is played (`GameState::may_play_usable`).
    WhileExiledIfHolderControls { creature_type: CreatureType },
    /// The planeswalker twin: "you may cast this card from exile as long as you
    /// control a [subtype] planeswalker" (Lukka, Coppercoat Outcast's +1).
    WhileExiledIfHolderControlsPlaneswalker { subtype: PlaneswalkerSubtype },
    /// "For as long as it remains exiled, it has 'You may cast this card from
    /// exile as long as you've cast another spell this turn'" (Monk Class):
    /// `WhileExiled`, castable (never played as a land) only once the holder
    /// has cast a spell this turn — checked as it is cast.
    WhileExiledAfterAnotherSpell,
    /// Draugr Necromancer's "you may cast spells from among cards in exile your
    /// opponents own with ice counters on them": `WhileExiled`, usable while the
    /// holder controls a permanent with
    /// `StaticEffect::ExileDyingOpponentCreaturesWithCounterCastable` for
    /// `counter` — checked as it is cast.
    WhileExiledIfHolderControlsCounterCaster { counter: CounterType },
    /// "During any turn you put a lore counter on this Saga, you may play that
    /// card" (Summon: Brynhildr): live on the granting turn, parked at
    /// [`MAY_PLAY_DORMANT`] by the turn sweep, woken for `holder` whenever a
    /// lore counter goes on `source`. Printed with holder 0 and `CardId(0)`.
    TurnsLoreCounterPutOnSource { holder: usize, source: CardId },
    /// "During your next turn, you may play that card" (Galvanic Relay): parked
    /// at [`MAY_PLAY_DORMANT`] when granted, woken as `holder`'s next turn
    /// begins, ended with that turn. Printed with holder 0.
    DuringHoldersNextTurn { holder: usize },
    /// "May play … they exiled with this artifact this turn" (Uba Mask):
    /// `EndOfThisTurn` that also ends as `source` leaves (CR 611.3a).
    ThisTurnWhileSource { source: CardId },
}

impl MayPlayDuration {
    /// The duration as granted to `seat`: binds a
    /// `TurnsHolderAttacksWithAToken` template (printed with holder 0) to the
    /// grantee; every other duration is seat-free.
    pub fn bound_to(self, seat: usize) -> Self {
        match self {
            Self::TurnsHolderAttacksWithAToken { .. } => {
                Self::TurnsHolderAttacksWithAToken { holder: seat }
            }
            Self::TurnsHolderAttacksWithACommander { .. } => {
                Self::TurnsHolderAttacksWithACommander { holder: seat }
            }
            Self::TurnsHolderAttacksWithType { creature_type, .. } => {
                Self::TurnsHolderAttacksWithType { holder: seat, creature_type }
            }
            Self::TurnsHolderAttacksWithEither { types, .. } => {
                Self::TurnsHolderAttacksWithEither { holder: seat, types }
            }
            Self::TurnsHolderAttacks { source, .. } => Self::TurnsHolderAttacks { holder: seat, source },
            Self::TurnsSourceAttacks { source, .. } => Self::TurnsSourceAttacks { holder: seat, source },
            Self::TurnsHolderAttacksWithThreeOrMore { .. } => Self::TurnsHolderAttacksWithThreeOrMore { holder: seat },
            Self::HolderTurnsAfterOpponentLostLife { source, .. } => {
                Self::HolderTurnsAfterOpponentLostLife { holder: seat, source }
            }
            Self::WhileHolderControlsFetchPlayer { .. } => Self::WhileHolderControlsFetchPlayer { holder: seat },
            Self::HolderTurnsAfterNontokenSacrifice { source, .. } => {
                Self::HolderTurnsAfterNontokenSacrifice { holder: seat, source }
            }
            Self::HolderTurnsWhileSource { source, flash, .. } => {
                Self::HolderTurnsWhileSource { holder: seat, source, flash }
            }
            Self::TurnsLoreCounterPutOnSource { source, .. } => {
                Self::TurnsLoreCounterPutOnSource { holder: seat, source }
            }
            Self::DuringHoldersNextTurn { .. } => Self::DuringHoldersNextTurn { holder: seat },
            d => d,
        }
    }

    /// The duration as granted by `source`: binds a
    /// `WhileSourceOnBattlefield` template to the granting permanent.
    pub fn bound_to_source(self, source: Option<CardId>) -> Self {
        match (self, source) {
            (Self::WhileSourceOnBattlefield { one_spell_a_turn, follows_control, counts_lands, .. }, Some(source)) => {
                Self::WhileSourceOnBattlefield { source, one_spell_a_turn, follows_control, counts_lands }
            }
            (Self::WhileSourceOnBattlefieldWithThreshold { .. }, Some(source)) => {
                Self::WhileSourceOnBattlefieldWithThreshold { source }
            }
            (Self::WhileHolderControlsSource { your_turn, .. }, Some(source)) => {
                Self::WhileHolderControlsSource { source, your_turn }
            }
            (Self::HolderTurnsAfterNontokenSacrifice { holder, .. }, Some(source)) => {
                Self::HolderTurnsAfterNontokenSacrifice { holder, source }
            }
            (Self::TurnsHolderAttacks { holder, .. }, Some(source)) => Self::TurnsHolderAttacks { holder, source },
            (Self::TurnsSourceAttacks { holder, .. }, Some(source)) => Self::TurnsSourceAttacks { holder, source },
            (Self::HolderTurnsAfterOpponentLostLife { holder, .. }, Some(source)) => {
                Self::HolderTurnsAfterOpponentLostLife { holder, source }
            }
            (Self::HolderTurnsWhileSource { holder, flash, .. }, Some(source)) => {
                Self::HolderTurnsWhileSource { holder, source, flash }
            }
            (Self::TurnsLoreCounterPutOnSource { holder, .. }, Some(source)) => {
                Self::TurnsLoreCounterPutOnSource { holder, source }
            }
            (d, _) => d,
        }
    }
}

/// A `MayPlayPermission::player` that matches no seat — a
/// `TurnsHolderAttacksWithAToken` grant between its live turns.
pub const MAY_PLAY_DORMANT: usize = usize::MAX;

/// CR 702.175 — a `kicked_options` entry (`GameAction::CastSpellKickers`)
/// paying a granted offspring cost (Zinnia) on a card that has a kicker or
/// offspring of its own, so a cast can pay both.
pub const GRANTED_OFFSPRING_OPTION: u8 = u8::MAX;

/// A `kicked_options` entry marking a `kicked` stamp that an alternative
/// cost's `marks_kicked` set (surge, prowl, web-slinging riders) rather than
/// a paid kicker or offspring, so it is never read as a granted offspring.
pub const ALT_COST_KICK_OPTION: u8 = u8::MAX - 1;

/// CR 702.33h — a `kicked_options` entry paying the sticker kicker a static
/// gives the spell (Wicker Picker).
pub const GRANTED_STICKER_KICKER_OPTION: u8 = u8::MAX - 2;

/// Per-instance "you may cast that card without paying its mana cost"
/// permission (Practiced Scrollsmith, Suspend Aggression). Lives on the card,
/// not the player, so it survives zone changes and is dropped when the card
/// reaches a zone where casting it makes no sense (battlefield, hand).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MayPlayPermission {
    /// Who has permission to cast. Most cards grant to the granter's
    /// controller; Suspend Aggression's "its owner may play it" instead
    /// grants to the card's owner — the caller sets this accordingly.
    pub player: usize,
    /// Turn number when the permission was granted. Used together with
    /// `duration` to compute expiry.
    pub granted_turn: u32,
    pub duration: MayPlayDuration,
    /// If `true`, the cast resolves with an instance-level
    /// "exile instead of graveyard" replacement (Nita Forum Conciliator,
    /// The Dawning Archaic). Sets `cast_via_flashback`-equivalent routing
    /// at finalize-cast time.
    #[serde(default)]
    pub exile_after: bool,
    /// CR 702.94e — a Miracle cast ignores the sorcery-speed gate: the
    /// printed window is "when the miracle trigger resolves", which the
    /// engine approximates as "during the current step" (see
    /// `MayPlayDuration::EndOfThisStep`), and the rules let the sorcery
    /// be cast there. Defaults to `false` for snapshot back-compat.
    #[serde(default)]
    pub miracle: bool,
    /// "If you cast a spell this way, pay life equal to its mana value rather
    /// than pay its mana cost" (Inside Information): the cast is free of mana
    /// and bills the caster life equal to the card's mana value instead.
    #[serde(default)]
    pub pay_life: bool,
    /// "You may cast spells from among them" rather than "play": a land
    /// among the cards can't be played (Dream Pillager, Stolen Strategy).
    #[serde(default)]
    pub cast_only: bool,
    /// "If you do, you can't cast additional spells this turn": casting the card through this permission shuts the caster's
    /// spells off for the rest of the turn. Set by
    /// `Effect::LockSpellsAfterGrantedCast`.
    #[serde(default)]
    pub locks_further_casts: bool,
    /// "You may cast a spell from among them": the grants sharing this id
    /// (the granting source) allow one cast between them — casting one
    /// clears the rest. Set by `Effect::OneCastAmongGranted`.
    #[serde(default)]
    pub one_cast_group: Option<CardId>,
    /// "If that spell would be put into a graveyard, put it on the bottom of
    /// its owner's library instead" (Quintorius, Loremaster). Set by
    /// `Effect::BottomInsteadAfterGrantedCast`.
    #[serde(default)]
    pub bottom_after: bool,
    /// CR 702.125a — "that spell has undaunted" (Durnan of the Yawning
    /// Portal): a cast through this grant costs {1} less per opponent. It
    /// rides the grant, so it outlives the granting permanent.
    #[serde(default)]
    pub undaunted: bool,
    /// "If you do, it enters tapped" (Kaldring, the Rimestaff): a land played
    /// or a permanent spell cast through this grant enters tapped. Set by
    /// `Effect::EntersTappedAfterGrantedPlay`.
    #[serde(default)]
    pub enters_tapped: bool,
    /// CR 702.41a — "if you do, it has affinity for artifacts" (Chiss-Goria,
    /// Forge Tyrant): a cast through this grant costs {1} less per artifact
    /// its caster controls. Set by `Effect::AffinityAfterGrantedCast`.
    #[serde(default)]
    pub affinity_for_artifacts: bool,
}

/// The engine's bound on counters of one kind on one object. The rules set
/// none, but a doubling chain (Doubling Season, Hardened Scales, a counter
/// trigger loop) can pass `u32::MAX`, and counts are read as `i32` P/T and
/// loyalty: 2^30 keeps those reads and their sums in range.
pub const COUNTER_CAP: u32 = 1 << 30;

/// CR 122 — the counters on a permanent, in first-added order. A `Vec` for the
/// same reasons as [`KeywordCounters`] (per-process `HashMap` order; one or two
/// kinds at most), and because `CardData` is deep-copied by the CoW unshare: an
/// empty `Vec` clone allocates nothing, an empty `hashbrown` clone still walks
/// its control bytes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CounterBag(Vec<(CounterType, u32)>);

/// The bag is empty on most permanents and cloned on every CoW unshare of
/// the card, so the length test comes before the out-of-line `Vec::clone`
/// (PERF `(-200)`, the `OftenEmpty` device on this crate's own type).
impl Clone for CounterBag {
    #[inline]
    fn clone(&self) -> Self {
        if self.0.is_empty() { Self(Vec::new()) } else { Self(self.0.clone()) }
    }
}

impl CounterBag {
    pub fn get(&self, ct: &CounterType) -> Option<&u32> {
        self.0.iter().find(|(k, _)| k == ct).map(|(_, n)| n)
    }
    pub fn get_mut(&mut self, ct: &CounterType) -> Option<&mut u32> {
        self.0.iter_mut().find(|(k, _)| k == ct).map(|(_, n)| n)
    }
    /// Set the count for `ct`, returning the previous one. Mirrors
    /// `HashMap::insert`, zero-valued entries included — the CR 122.1
    /// invariant is [`CardData::add_counters`]'s job, not this type's.
    pub fn insert(&mut self, ct: CounterType, n: u32) -> Option<u32> {
        match self.0.iter_mut().find(|(k, _)| *k == ct) {
            Some((_, have)) => Some(std::mem::replace(have, n)),
            None => {
                self.0.push((ct, n));
                None
            }
        }
    }
    /// Add `n` counters of `ct`, creating the entry at 0 first. Saturates at
    /// [`COUNTER_CAP`].
    pub fn add(&mut self, ct: CounterType, n: u32) {
        match self.0.iter_mut().find(|(k, _)| *k == ct) {
            Some((_, have)) => *have = have.saturating_add(n).min(COUNTER_CAP),
            None => self.0.push((ct, n.min(COUNTER_CAP))),
        }
    }
    pub fn remove(&mut self, ct: &CounterType) -> Option<u32> {
        let i = self.0.iter().position(|(k, _)| k == ct)?;
        Some(self.0.remove(i).1)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&CounterType, &u32)> {
        self.0.iter().map(|(k, n)| (k, n))
    }
    pub fn values(&self) -> impl Iterator<Item = &u32> {
        self.0.iter().map(|(_, n)| n)
    }
}

impl<'a> IntoIterator for &'a CounterBag {
    type Item = (&'a CounterType, &'a u32);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (CounterType, u32)>,
        fn(&'a (CounterType, u32)) -> (&'a CounterType, &'a u32),
    >;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(k, n)| (k, n))
    }
}

impl IntoIterator for CounterBag {
    type Item = (CounterType, u32);
    type IntoIter = std::vec::IntoIter<(CounterType, u32)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl FromIterator<(CounterType, u32)> for CounterBag {
    fn from_iter<I: IntoIterator<Item = (CounterType, u32)>>(iter: I) -> Self {
        let mut out = Self::default();
        for (k, n) in iter {
            out.insert(k, n);
        }
        out
    }
}

// No `Index<&CounterType>`: it panicked on a kind the bag doesn't hold and had
// no engine call site (`scripts/audit_panics.py`). Use `get(..)`, which returns
// `None` instead.

/// CR 122.1b — the keyword counters on a permanent, in first-added order.
/// Deliberately a `Vec`, not a `HashMap`: `layers.rs` walks it to grant one
/// keyword per counter kind, so per-process `HashMap` order reached game state
/// and two processes on one seed could disagree. With one or two kinds, linear
/// scans also beat hashing a `Keyword`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeywordCounters(Vec<(Keyword, u32)>);

impl KeywordCounters {
    pub fn get(&self, kw: &Keyword) -> Option<&u32> {
        self.0.iter().find(|(k, _)| k == kw).map(|(_, n)| n)
    }
    /// `get(kw).is_some()` over-approximated by tag alone — no `Keyword::eq`
    /// call, so a caller can stay call-free. Sound as a negative test only:
    /// no zero-valued entry is ever stored (see `add`/`remove_up_to`), so a
    /// tag that is absent here means the keyword is absent here.
    #[inline]
    pub fn has_tag(&self, want: std::mem::Discriminant<Keyword>) -> bool {
        self.0.iter().any(|(k, _)| std::mem::discriminant(k) == want)
    }
    /// Add `n` counters of `kw`, creating the entry at 0 first. Saturates at
    /// [`COUNTER_CAP`].
    pub fn add(&mut self, kw: Keyword, n: u32) {
        match self.0.iter_mut().find(|(k, _)| *k == kw) {
            Some((_, have)) => *have = have.saturating_add(n).min(COUNTER_CAP),
            None => self.0.push((kw, n.min(COUNTER_CAP))),
        }
    }
    /// Remove up to `n` counters of `kw`, dropping the entry when it hits 0
    /// so layer 6 can't grant a phantom zero-count keyword. Returns how many
    /// were actually removed.
    pub fn remove_up_to(&mut self, kw: &Keyword, n: u32) -> u32 {
        let Some(i) = self.0.iter().position(|(k, _)| k == kw) else { return 0 };
        let removed = self.0[i].1.min(n);
        self.0[i].1 -= removed;
        if self.0[i].1 == 0 {
            self.0.remove(i);
        }
        removed
    }
    /// Set `kw`'s count outright. `n == 0` *removes* the entry rather than
    /// storing a zero: [`Self::has_tag`]'s doc comment, and
    /// [`CardInstance::combat_keywords`]'s one-pass read, both rest on the
    /// invariant `add`/`remove_up_to` keep — that a stored entry is a granted
    /// keyword — and this was the one setter that could break it.
    pub fn insert(&mut self, kw: Keyword, n: u32) {
        if n == 0 {
            self.remove(&kw);
            return;
        }
        match self.0.iter_mut().find(|(k, _)| *k == kw) {
            Some((_, have)) => *have = n,
            None => self.0.push((kw, n)),
        }
    }
    pub fn remove(&mut self, kw: &Keyword) {
        self.0.retain(|(k, _)| k != kw);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&Keyword, &u32)> {
        self.0.iter().map(|(k, n)| (k, n))
    }
    pub fn values(&self) -> impl Iterator<Item = &u32> {
        self.0.iter().map(|(_, n)| n)
    }
}

impl<'a> IntoIterator for &'a KeywordCounters {
    type Item = (&'a Keyword, &'a u32);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (Keyword, u32)>,
        fn(&'a (Keyword, u32)) -> (&'a Keyword, &'a u32),
    >;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(k, n)| (k, n))
    }
}

impl IntoIterator for KeywordCounters {
    type Item = (Keyword, u32);
    type IntoIter = std::vec::IntoIter<(Keyword, u32)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl FromIterator<(Keyword, u32)> for KeywordCounters {
    fn from_iter<I: IntoIterator<Item = (Keyword, u32)>>(iter: I) -> Self {
        let mut out = Self::default();
        for (k, n) in iter {
            out.add(k, n);
        }
        out
    }
}

/// Keyword abilities supported by the engine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Keyword {
    Flying,
    Reach,
    Menace,
    Unblockable,
    Shadow,
    Horsemanship,
    /// Landwalk (CR 702.14) — this creature can't be blocked as long as the
    /// defending player controls a land of the named type (Forestwalk,
    /// Islandwalk, Swampwalk, Mountainwalk, Plainswalk, …).
    Landwalk(LandType),
    /// CR 702.14c — generalized landwalk: can't be blocked while the
    /// defending player controls a land matching the filter (artifact
    /// landwalk — Vectis Gloves; nonbasic/snow landwalk variants).
    LandwalkFiltered(std::sync::Arc<SelectionRequirement>),
    /// Domain landwalk (CR 702.15 + 702.43) — "for each basic land type among
    /// lands you control, this creature has landwalk of that type"
    /// (Magnigoth Treefolk). Evaluated live against both players' lands.
    DomainLandwalk,
    /// Flanking (CR 702.25) — a creature without flanking that blocks this gets -1/-1 until EOT.
    Flanking,
    /// Bushido N (CR 702.45) — when this blocks or becomes blocked, it gets +N/+N until EOT.
    Bushido(u32),
    /// Melee (CR 702.121) — whenever this attacks, it gets +1/+1 until end of
    /// turn for each opponent this player attacked this combat.
    Melee,
    /// Absorb N (CR 702.64) — if a source would deal damage to this
    /// creature, prevent N of that damage (per source, per event; multiple
    /// instances each apply).
    Absorb(u32),
    /// Rampage N (CR 702.23) — when this becomes blocked, it gets +N/+N for each blocker beyond the first.
    Rampage(u32),
    /// Frenzy N (CR 702.35) — whenever this attacks and isn't blocked, it gets
    /// +N/+0 until end of turn.
    Frenzy(u32),
    /// CR 702.158 — Space sculptor. While a permanent with this keyword is on
    /// the battlefield, every creature without a sector designation gets one
    /// (CR 704.5u); the designations clear when the last one leaves.
    SpaceSculptor,
    Intimidate,
    Skulk,
    /// CR 702.36 — Fear. "This creature can't be blocked except by
    /// artifact creatures and/or black creatures."
    Fear,
    Haste,
    Vigilance,
    FirstStrike,
    DoubleStrike,
    /// Unstable's last strike: it deals combat damage in a step after the
    /// regular one, which happens only for it.
    LastStrike,
    /// Unstable's triple strike: first-strike, regular and last-strike damage.
    TripleStrike,
    /// Unfinity's alpha strike: first strike while blocking or blocked by a
    /// creature that comes after it alphabetically.
    AlphaStrike,
    Trample,
    /// CR 702.19c — "trample over planeswalkers" (Thrasta): excess combat
    /// damage past an attacked planeswalker's loyalty hits its controller.
    TrampleOverPlaneswalkers,
    Exert,
    /// Exert gated on "if this creature hasn't been exerted this turn"
    /// (Combat Celebrant): offered only once a turn.
    ExertOncePerTurn,
    Lifelink,
    Deathtouch,
    Infect,
    Wither,
    /// Toxic N (CR 702.180) — whenever this deals combat damage to a
    /// player, that player also gets N poison counters (in addition to
    /// the normal damage).
    Toxic(u32),
    /// Poisonous N (CR 702.70) — whenever this creature deals combat damage
    /// to a player, that player gets N poison counters. Mechanically the
    /// same combat-damage poison rider as Toxic (the wording differs but the
    /// effect is identical), so it folds into the same combat path.
    Poisonous(u32),
    /// Sunburst (CR 702.44) — "this enters with a +1/+1 counter on it for
    /// each color of mana spent to cast it" (a charge counter instead if it
    /// isn't entering as a creature). The count is the cast's converge value.
    Sunburst,
    /// Modular N (CR 702.43) — a marker keyword. The enters-with-N-counters
    /// half rides `enters_with_counters` and the death trigger rides
    /// `shortcut::modular_dies()`; the keyword makes "creature with modular"
    /// filters (Arcbound Overseer) exact and surfaces the ability in the UI.
    Modular(u32),
    /// Compleated (CR 702.150) — if any of this planeswalker's Phyrexian
    /// pips were paid with life, it enters with two fewer loyalty counters
    /// per 2 life paid (tracked via `CardInstance.compleated_life_paid`).
    Compleated,
    Defender,
    /// CR 702.147 — Decayed. "This creature can't block. When it attacks,
    /// sacrifice it at end of combat." Common on Zombie tokens (MID/VOW).
    Decayed,
    Protection(Color),
    /// CR 702.16h — "protection from colored spells" (Emrakul, the Aeons
    /// Torn). Enforced as a cast-time targeting gate: a spell with one or
    /// more colors can't target this permanent.
    ProtectionFromColoredSpells,
    /// CR 702.16 — "protection from spells" (Emrakul, the World Anew):
    /// can't be targeted by any spell. Cast-time targeting gate.
    ProtectionFromSpells,
    /// CR 702.16 — "protection from creatures" (Spirit Mantle): can't be
    /// blocked, and all damage from creature sources is prevented.
    ProtectionFromCreatures,
    /// CR 702.16 — protection from every source matching `filter`, the
    /// general form of the fixed protection keywords ("protection from
    /// non-Spirit creatures" — Harbinger of Spring). Checked wherever
    /// `ProtectionFromCreatureType` is.
    ProtectionFromMatching(std::sync::Arc<SelectionRequirement>),
    /// CR 702.16e — protection from a creature type (Kitsune Riftwalker's
    /// "protection from Spirits"): can't be blocked by, damaged by, enchanted
    /// or equipped by, or targeted by a permanent of that creature type.
    ProtectionFromCreatureType(CreatureType),
    /// CR 702.16 — protection from a spell subtype (Kitsune Riftwalker's
    /// "protection from Arcane"). Cast-time targeting gate: a spell with the
    /// subtype can't target this permanent.
    ProtectionFromSpellSubtype(SpellSubtype),
    /// CR 702.16 — "protection from each mana value other than N" (Haktos the
    /// Unscarred). Can't be blocked/damaged/targeted by a source whose mana
    /// value isn't `N`. Granted at random on ETB.
    ProtectionFromManaValueExcept(u32),
    /// CR 702.16 — "protection from each mana value of the chosen quality"
    /// (Lavabrink Venturer). `odd == true` → protection from every odd mana
    /// value; `odd == false` → every even mana value (zero is even). Granted
    /// on ETB by the controller's odd/even choice.
    ProtectionFromManaValueParity { odd: bool },
    /// CR 702.16 — "protection from multicolored" (Stonecoil Serpent, Mirran
    /// Crusader). Can't be blocked/damaged/targeted/enchanted by a source that
    /// is two or more colors.
    ProtectionFromMulticolored,
    /// CR 702.16 — "protection from monocolored" (Guardian of the Guildpact).
    /// Can't be blocked/damaged/targeted/enchanted by a source that is exactly
    /// one color (a colorless source is not monocolored, so it gets through).
    ProtectionFromMonocolored,
    /// CR 702.16j — protection from a card type (Serra's Emissary's granted
    /// "protection from the chosen card type"): can't be blocked, damaged,
    /// enchanted/equipped, or targeted by a source of that type.
    ProtectionFromCardType(CardType),
    /// CR 702.16 — "protection from instants" (Hexdrinker level 3-7). Cast-time
    /// targeting gate: an instant spell can't target this permanent. (Instants
    /// are never permanents/blockers/combat sources, so this only matters at the
    /// spell-target check.)
    ProtectionFromInstants,
    /// CR 702.16 — "protection from everything" (Hexdrinker level 8+,
    /// Progenitus): can't be blocked, targeted, enchanted/equipped, or dealt
    /// damage by anything. Returns true at every protection-check site.
    ProtectionFromEverything,
    /// CR 702.16 — protection from the player chosen as it entered
    /// (`CardInstance.chosen_player`): True-Name Nemesis. Checked at the
    /// targeting, blocking and damage sites against the source's controller.
    ProtectionFromChosenPlayer,
    /// CR 702.16j — "protection from each of your opponents" (Figure of
    /// Fable's Avatar): every opponent's sources, at the targeting, blocking,
    /// damage and attach sites the chosen-player protection uses.
    ProtectionFromEachOpponent,
    /// CR 509.1b — "can't be blocked as long as defending player controls
    /// the most creatures or is tied for the most" (Hooded Horror).
    CantBeBlockedIfDefenderHasMostCreatures,
    /// CR 702.61 — split second only while the spell was kicked (Molten
    /// Disaster). Read by `stack_has_split_second` with `CardInstance.kicked`.
    SplitSecondIfKicked,
    /// The card's `Kicker` / `Multikicker` is a plain "as an additional cost to cast this spell, you may pay …"
    /// (Undergrowth): paid the same way, but the spell isn't kicked and has no kicker (CR 702.33d).
    PaidNotKicked,
    /// CR 614 — "If this creature would untap during your untap step, remove a `0` counter from it instead. If you do,
    /// untap it" (Bewitching Leechcraft): with none to remove it stays tapped.
    UntapsByRemoving(CounterType),
    /// CR 702.89 — Umbra armor (on an Aura): if the enchanted creature
    /// would be destroyed, instead remove all damage from it and destroy
    /// this Aura (Hyena Umbra, Spider Umbra).
    UmbraArmor,
    /// `UmbraArmor` only while the Aura's controller also controls the
    /// enchanted creature (Dog Umbra's "Otherwise, this Aura has umbra armor").
    UmbraArmorWhileHostIsYours,
    Hexproof,
    /// CR 702.11e — "hexproof from [color]": can't be the target of
    /// [color] spells or abilities opponents control. The targeting-only
    /// half of protection-from-color (Witchbane Orb-style, Veil of Summer's
    /// rider granted via the turn-scoped player flag).
    HexproofFromColor(Color),
    /// CR 702.11f — "hexproof from monocolored": can't be the target of
    /// exactly-one-color spells or abilities opponents control (General
    /// Ferrous Rokiric).
    HexproofFromMonocolored,
    /// CR 702.11f — "hexproof from multicolored": can't be the target of
    /// two-or-more-color spells or abilities opponents control (Niv-Mizzet,
    /// Guildpact).
    HexproofFromMulticolored,
    /// "Hexproof from each of its colors" (Tam, Mindful First-Year's grant):
    /// opponents' spells and abilities sharing a color with this permanent's
    /// current colors can't target it.
    HexproofFromItsColors,
    /// "Can't be the target of nongreen spells opponents control or abilities
    /// from nongreen sources opponents control" and its siblings (Thrun,
    /// Breaker of Silence). Blocks an opponent's spell/ability whose source
    /// includes *none* of the listed colors. `HexproofExceptColors(vec![Green])`
    /// = hexproof from nongreen opponents.
    HexproofExceptColors(Vec<Color>),
    /// CR 702.11f — "hexproof from [card types]": can't be the target of an
    /// opponent's spell or ability whose source has one of them (Nevinyrral,
    /// Urborg Tyrant; Eradicator Valkyrie; Jaheira).
    HexproofFromCardTypes(Vec<CardType>),
    /// CR 702.11d — "hexproof from [quality]" specialized to abilities: can't
    /// be the target of activated or triggered abilities opponents control
    /// (still targetable by spells). Volatile Stormdrake.
    HexproofFromAbilities,
    /// CR 702.11d — "hexproof from instants" (Elenda, Saint of Dusk): an
    /// opponent's instant spell can't target it.
    HexproofFromInstants,
    Shroud,
    CantBeCountered,
    /// CR 117.x — "If X is N or more, this spell can't be countered."
    /// Banefire's printed rider. Threaded through cast time:
    /// `caster_grants_uncounterable_with_x` flips the
    /// `StackItem::Spell.uncounterable` flag when the X paid is at
    /// least the threshold.
    CantBeCounteredIfXAtLeast(u32),
    /// "If [the card's as-cast condition held], this spell can't be
    /// countered" (Dragonlord's Prerogative: a Dragon revealed or controlled
    /// as it was cast). Read off `CardInstance.cast_condition_held`.
    CantBeCounteredIfCastCondition,
    /// "If [the as-cast condition], this spell can't be countered", asked as something would counter it (spell mastery:
    /// Exquisite Firecraft; CR 611.3a).
    CantBeCounteredWhileCastCondition,
    /// CR 702.16 — "has protection from its colors" (Earnest Fellowship).
    /// Resolved against the bearer's own computed colours at check time, so a
    /// colour change tracks.
    ProtectionFromOwnColors,
    /// CR 702.16 / CR 903.4 — "protection from each color that's not in your
    /// commander's color identity" (Commander's Plate). The complement of a
    /// game-state colour set, so resolved at check time
    /// (`GameState::outside_commander_identity`): a source gets through only if
    /// all its colours are in the identity (colourless always does). No
    /// commander, no protection (CR 903.4f, 2020-11-10 ruling).
    ///
    /// ⚠ "Your" is read as the bearer's controller, not the Equipment's. They
    /// differ only when the equipped creature changes control (Act of Treason),
    /// where the printed card keeps the Plate controller's commander. This
    /// follows the family (`ProtectionFromMatching` evaluates under
    /// `tgt.controller`) rather than threading the granting source through
    /// three check sites.
    ProtectionFromColorsOutsideCommanderIdentity,
    Indestructible,
    Regenerate(u32),
    Persist,
    Undying,
    /// Unstable — "has augment", on the card and on the creature it is part
    /// of. The ability itself is `shortcut::augment`.
    Augment,
    Recursion,
    Flash,
    Flashback(crate::mana::ManaCost),
    /// "Flashback—Tap N untapped creatures you control" — a Flashback
    /// cost paid not in mana but by tapping N creatures, optionally
    /// restricted by `filter` ("an untapped white creature" — Prismatic
    /// Strands). Recognized by `GameAction::CastFlashbackTap`. Mutually
    /// exclusive with `Keyword::Flashback(_)` in practice (a card has
    /// one Flashback variant or the other).
    FlashbackTap { count: u32, filter: Option<std::sync::Arc<SelectionRequirement>> },
    /// CR 702.133 — Jump-start: cast from the graveyard for the card's own
    /// mana cost plus discarding a card; exiles after resolving (rides the
    /// flashback cast path). Chemister's Insight, Radical Idea.
    JumpStart,
    /// "You may cast this card from your graveyard [surcharge] in addition to
    /// paying its other costs" — the card's own mana cost plus its
    /// `flashback_additional_cost` riders, with **no** exile-after tail
    /// (Wickerfolk Indomitable). Rides the flashback cast path.
    GraveyardCast,
    /// "You may cast this card from exile" (Eternal Scourge, Misthollow
    /// Griffin, Squee): the owner casts it from face-up exile for its own
    /// mana cost at its normal timing. Rides the adventure-creature cast path
    /// (`CastAdventureCreature`), which already pays the printed cost there.
    ExileCast,
    Kicker(crate::mana::ManaCost),
    /// CR 702.33c — Multikicker: a kicker cost that may be paid any number
    /// of times. `CardInstance.kick_count` records how many times;
    /// `Value::TimesKicked` reads it (Everflowing Chalice).
    Multikicker(crate::mana::ManaCost),
    /// CR 702.27 — Buyback. An optional additional cost paid when casting
    /// the spell from hand; if paid, the spell returns to its owner's hand
    /// instead of the graveyard as it resolves. Cast via
    /// `GameAction::CastSpellBuyback`.
    Buyback(crate::mana::ManaCost),
    /// CR 702.42 — Entwine. An optional additional cost on a modal spell;
    /// if paid, every mode runs in order instead of one. Cast via
    /// `GameAction::CastSpellEntwine`. Tooth and Nail.
    Entwine(crate::mana::ManaCost),
    /// CR 702.166 — Bargain. An optional additional cost: as you cast the
    /// spell you may sacrifice an artifact, enchantment, or token. If you do,
    /// the spell is "bargained" (`Predicate::SpellWasBargained` gates the
    /// bonus). Cast via `GameAction::CastSpellBargain`.
    Bargain,
    /// CR 702.62 — Suspend N—[cost] (fields: N, cost). Exile from hand with N
    /// time counters; one comes off at each of the owner's upkeeps, and when
    /// the last does the owner casts it free (a creature gains haste). Cast via
    /// `GameAction::Suspend`. Suspend X (Aeon Chronicler) is N = 0 with {X} in
    /// the cost: `GameAction::SuspendX` names X ≥ 1, paid and put on as time
    /// counters (CR 702.62a / 107.3).
    Suspend(u32, crate::mana::ManaCost),
    /// Suspend accelerant (Deep-Sea Kraken): while this card is suspended,
    /// remove a time counter from it whenever an opponent casts a spell.
    SuspendAccelerant,
    /// CR 702.132 — Assist: another player the caster chooses may pay any of
    /// this spell's generic cost (`game/assist.rs`; headless assisters pay
    /// for a teammate, or {1} for an opponent's reward).
    Assist,
    /// Arena's prismatic: you may spend mana as though it were mana of any
    /// color to cast this spell (`CardDefinition::spell_kind`).
    Prismatic,
    Convoke,
    /// CR 702.126 — Improvise: artifacts you control can help cast this
    /// spell (each tapped artifact pays {1}). Rides the Convoke cast path
    /// (`CastSpellConvoke`), accepting untapped artifacts instead of
    /// creatures.
    Improvise,
    /// "As an additional cost to cast this spell, you may tap any number of
    /// untapped creatures you control. This spell costs {1} less to cast for
    /// each creature tapped this way" (Explosive Singularity): Improvise with
    /// creatures — each helper pays {1} of the generic part, never a colored
    /// pip, and the spell isn't convoked. Rides the same `CastSpellConvoke`
    /// path.
    TapCreaturesForGeneric,
    Delve,
    Cascade,
    /// CR 702.50 — Epic. On resolution: the controller can't cast spells
    /// for the rest of the game, and the spell is copied at each of their
    /// upkeeps (Enduring Ideal).
    Epic,
    Cycling(crate::mana::ManaCost),
    /// CR 702.47 — "Splice onto [quality] [cost]": while in hand, reveal as
    /// you cast a matching spell to add this card's rules text to it for the
    /// cost. Cast via `GameAction::CastSpellSpliced` (Glacial Ray).
    Splice(crate::mana::ManaCost, SpellSubtype),
    /// CR 702.47a — "Splice onto instant or sorcery [cost]" (Splicer's Skill):
    /// [`Self::Splice`] whose quality is the host's card type, not a subtype.
    SpliceOntoInstantOrSorcery(crate::mana::ManaCost),
    /// CR 702.29 — Cycling whose cost is a life payment instead of mana
    /// ("Cycling—Pay 2 life", Street Wraith).
    CyclingLife(u32),
    /// CR 702.29 — Cycling whose cost is sacrificing a permanent matching the
    /// filter ("Cycling—Sacrifice a land", Edge of Autumn).
    CyclingSacrifice(std::sync::Arc<SelectionRequirement>),
    /// CR 702.29e — Typecycling (landcycling). A variant of Cycling: pay the
    /// cost + discard this card, then search your library for a land card with
    /// the given land type, reveal it, and put it into your hand (then
    /// shuffle). "When you cycle" triggers still fire (it is a cycling ability).
    Landcycling(crate::mana::ManaCost, LandType),
    /// CR 702.29e — Typecycling: pay and discard, then search for a card
    /// matching the requirement and put it into hand (basic landcycling =
    /// `IsBasicLand`, Wizardcycling…). Plain landcycling keeps `Landcycling`.
    /// Boxed whole so `Keyword` doesn't grow (its size feeds
    /// `SelectionRequirement`/`Effect` and debug-build recursion depth).
    Typecycling(Box<(crate::mana::ManaCost, SelectionRequirement)>),
    Echo(crate::mana::ManaCost),
    /// CR 702.30b — Echo with a non-mana cost: "Echo—Discard a card"
    /// (Rakdos Headliner). Processed by the same `process_echo` turn-based
    /// check as `Echo`.
    EchoDiscard,
    /// CR 702.30b — "Echo—Sacrifice two lands" (Skizzik Surger): paid with
    /// `count` permanents matching `filter`.
    EchoSacrifice { filter: std::sync::Arc<SelectionRequirement>, count: u32 },
    /// Echo {X} where X is your life total, read at the upkeep it is paid
    /// (Volcano Hellion). Processed by `process_echo` with `Echo`.
    EchoLifeTotal,
    /// CR 702.24 — Cumulative upkeep: at the controller's upkeep, add an age
    /// counter, then pay the cost once per age counter or sacrifice this.
    CumulativeUpkeep(CumulativeUpkeepCost),
    /// CR 702.32 — Fading N. Enters with N fade counters. At the beginning
    /// of its controller's upkeep, remove a fade counter from it; if you
    /// can't, sacrifice it.
    Fading(u32),
    /// CR 702.63 — Vanishing N. Enters with N time counters. At the
    /// beginning of its controller's upkeep, remove a time counter from it;
    /// when the last is removed, sacrifice it.
    Vanishing(u32),
    /// CR 702.176 — Impending N—[cost]. May be cast for its impending cost;
    /// if so it enters with N time counters and isn't a creature while it has
    /// one. At the beginning of its controller's end step, remove a time
    /// counter (no sacrifice — it just turns into a creature when the last
    /// comes off). The impending mana cost rides `AlternativeCost.impending`.
    Impending(u32),
    Retrace,
    /// CR 702.138 — Escape. Cast this card from your graveyard by paying
    /// its escape mana cost plus exiling N other cards from your
    /// graveyard. `Escape(cost, n)`. Instants/sorceries resolve to the
    /// graveyard normally (re-escapable); permanents enter the
    /// battlefield as usual.
    Escape(crate::mana::ManaCost, u32),
    Phasing,
    /// CR 702.26 — "this permanent can't phase out" (Spatial Binding).
    /// Suppresses the untap-step phase-out even while Phasing is granted.
    CantPhaseOut,
    Dredge(u32),
    Annihilator(u32),
    /// "This doesn't untap during your untap step if it has a [kind] counter
    /// on it" (Steel Dromedary). Checked in `do_untap`.
    DoesntUntapWhileCounter(CounterType),
    /// CR 502.1 — "You may choose not to untap this during your untap step"
    /// (Hisoka's Guard). `do_untap` asks the controller; declining leaves it
    /// tapped without cancelling the untap step for anything else.
    MayChooseNotToUntap,
    /// "Prevent all damage that would be dealt to this by [filter] sources"
    /// (Argothian Treefolk's artifact sources, Argothian Pixies' artifact
    /// creatures, Artifact Ward's host). Applied in the damage funnel.
    PreventDamageFromMatching(std::sync::Arc<SelectionRequirement>),
    /// "This can't be the target of abilities from [filter] sources"
    /// (Artifact Ward). Checked at the activated/triggered targeting gate.
    CantBeTargetedByAbilitiesFromMatching(std::sync::Arc<SelectionRequirement>),
    /// "This creature can't be the target of Aura spells" (Bartel Runeaxe,
    /// Tetsuo Umezawa). Checked alongside protection in the cast-time target
    /// gate; abilities and non-Aura spells still reach it.
    CantBeTargetedByAuras,
    /// "This can't be the target of spells" (Dense Foliage's grant). Narrower
    /// than shroud — abilities still reach it, and it isn't protection, so
    /// damage/enchant/block are unaffected.
    CantBeTargetedBySpells,
    /// "This can't be the target of [filter] spells" (Karplusan Strider's
    /// "blue or black spells") — `CantBeTargetedBySpells` for matching spells.
    CantBeTargetedBySpellsMatching(std::sync::Arc<SelectionRequirement>),
    /// "This can't be the target of [filter] spells your opponents control"
    /// (Fiendslayer Paladin's black or red spells): `CantBeTargetedBySpellsMatching`
    /// that only stops a spell whose caster isn't this permanent's controller.
    CantBeTargetedByOpponentSpellsMatching(std::sync::Arc<SelectionRequirement>),
    /// CR 704.5g — "can't be destroyed by lethal damage unless lethal damage
    /// dealt by a single source is marked on it" (Ogre Enforcer). Read against
    /// `CardInstance::max_damage_from_single_source` in the lethal-damage SBA.
    SurvivesSplitLethalDamage,
    /// "Can't be anything other than 1/1" (Just a Li'l Guy).
    StaysOneOne,
    /// Commander ninjutsu that commander tax applies to (Monet, Sensei of the Sewers).
    CommanderNinjutsuTaxed,
    /// "Doesn't go to the graveyard for having 0 toughness" (Everlasting Lich).
    SurvivesZeroToughness,
    /// "If damage would be dealt to this creature, put that many -1/-1
    /// counters on it instead" (Lichenthrope). The receiver-side twin of
    /// Wither — checked on the *victim* in the damage funnel.
    DamageBecomesMinusCounters,
    /// CR 702.14 — legendary landwalk: unblockable while the defending player
    /// controls a legendary land (Livonya Silone). A supertype-scoped walk, so
    /// it can't ride `Landwalk(LandType)`.
    LegendaryLandwalk,
    /// CR 614.9 — "All damage that would be dealt to this creature is dealt to
    /// its controller instead" (Treacherous Link's host). Consulted at both
    /// damage funnels before shields and marked damage.
    DamageToThisGoesToItsController,
    /// CR 702.189 — Firebending N. "Whenever this creature attacks, add N {R};
    /// you don't lose this mana as steps and phases end (until end of combat)."
    Firebending(u32),
    /// Firebending X, where X is this creature's power (CR 702.189 variant —
    /// Firebending Student). Resolves the same attack-triggered red mana, but N
    /// is the attacker's power at the time it attacks.
    FirebendingPower,
    /// Firebending X, where X is the number of creatures the attacker's
    /// controller controls at attack time (Sun Warriors). Sibling of
    /// `FirebendingPower`; both resolve the same attack-triggered red mana.
    FirebendingCreaturesYouControl,
    /// Firebending X, where X is the number of experience counters the
    /// attacker's controller has (Zuko, Firebending Master).
    FirebendingExperience,
    /// Firebender Ascension — "whenever a creature you control attacking
    /// causes a triggered ability of that creature to trigger, put a quest
    /// counter on this; then if it has four or more, you may copy that
    /// ability." The attack commit queues that trigger above its cause.
    AttackTriggerQuestCopy,
    /// CR 702.190 — Sneak [cost]. A spell-static alt cast: during your declare
    /// blockers step you may cast this by paying [cost] and returning an
    /// unblocked creature you control to its owner's hand. Carried for display;
    /// the alt-cost itself lives in `CardDefinition.alternative_cost`.
    Sneak(crate::mana::ManaCost),
    /// CR 702.54 — Bloodthirst N. "If an opponent was dealt damage this turn,
    /// this creature enters with N +1/+1 counters on it." Carried for display;
    /// the counters ride an ETB trigger (`shortcut::bloodthirst`).
    Bloodthirst(u32),
    /// CR 702.82 — Devour N: "As this enters, you may sacrifice any number of
    /// creatures. It enters with N times that many +1/+1 counters." `0` is
    /// "Devour X, where X is the number of creatures devoured this way"
    /// (Thromok the Insatiable). Applied at entry (`apply_devour_etb`).
    Devour(u32),
    Banding,
    /// CR 702.22d/j — "bands with other [quality]". Creatures matching the
    /// quality may attack as a band as long as one of them has this ability,
    /// and the defending player divides the damage of a creature blocked by
    /// two or more of them (Adventurers' Guildhouse, Master of the Hunt).
    BandsWithOther(std::sync::Arc<SelectionRequirement>),
    Equip(crate::mana::ManaCost),
    /// CR 702.151 — Reconfigure [cost]. An Equipment-creature attaches to a
    /// creature you control (or unattaches) for this cost at sorcery speed,
    /// and isn't a creature while attached. Attach reuses the Equip path
    /// (`has_equip` returns this cost); the "isn't a creature while attached"
    /// rider is a layer-4 `RemoveCardType(Creature)` in `compute_battlefield`.
    /// Lion Sash.
    Reconfigure(crate::mana::ManaCost),
    Fortify(crate::mana::ManaCost),
    Morph(crate::mana::ManaCost),
    /// CR 702.36b — "Morph—[non-mana cost]": the turn-face-up cost is one of
    /// the [`WardCost`] menu entries rather than mana (Putrid Raptor's "discard
    /// a Zombie card", Zombie Cutthroat's "pay 5 life"). Casting the card face
    /// down is unaffected — that's always {3}.
    MorphCost(Box<WardCost>),
    Megamorph(crate::mana::ManaCost),
    /// CR 702.77 — Reinforce N—[cost]. "[cost], Discard this card: Put N +1/+1
    /// counters on target creature." An activated ability usable from the hand.
    Reinforce(u32, crate::mana::ManaCost),
    /// CR 702.168 — Disguise. Like Morph, but the face-down permanent is a 2/2
    /// with ward {2}; turn it face up for this cost. Casts face down for {3}.
    Disguise(crate::mana::ManaCost),
    /// CR 702.146 — Disturb. Cast this card from your graveyard transformed
    /// (its back face) for this cost, sorcery speed. The back face's "would
    /// be put into a graveyard → exile instead" rider is keyed off this
    /// keyword at the graveyard funnels. `GameAction::CastDisturb`.
    Disturb(crate::mana::ManaCost),
    Prowess,
    Ward(WardCost),
    /// "Whenever this creature becomes the target of a spell or ability for
    /// the first time each turn, counter that spell or ability" — the
    /// Glasskite cycle. Enforced alongside Ward at the targeting hooks, but
    /// it fires on its own controller's spells too.
    CounterFirstTargetingEachTurn,
    Changeling,
    /// CR 702.139 — Companion. Deck-construction restriction unvalidated;
    /// a sideboard copy moves to hand for {3} at sorcery speed via
    /// `GameAction::CompanionToHand`.
    Companion,
    /// CR 702.124a — Partner. Deck-construction only: two commanders that
    /// both have it may lead one Commander deck together
    /// (`format::validate_commander_deck`). No in-game effect.
    Partner,
    /// CR 702.124j — "Partner with [name]". Lets this and the named card be
    /// co-commanders. The keyword itself is deck construction; the printed ETB
    /// ("target player may put [name] into their hand from their library") is
    /// a separate triggered ability the card carries, minted by
    /// `effect::shortcut::partner_with_search`.
    PartnerWith(String),
    /// CR 702.124i — "Partner—[text]": two commanders if each has the *same*
    /// labelled partner ability. The labels are "Character select", "Father &
    /// son", "Friends forever" and "Survivors"; one keyword rather than four,
    /// because the rule is the label equality and nothing else. Deck
    /// construction only, like the rest of the family.
    PartnerLabel(String),
    /// "If this is your commander, a [filter] card can also be your commander" (the Pride secret lair's pairs): it leads
    /// beside this and needs no permission of its own.
    AlsoCommander(std::sync::Arc<SelectionRequirement>),
    /// CR 702.124k — "Choose a Background". This commander may be paired
    /// with a legendary Background enchantment as its second commander.
    ChooseABackground,
    /// CR 702.124m — "Doctor's companion". This commander may be paired with
    /// a legendary Time Lord Doctor creature card *that has no other creature
    /// types*; the type check is `format::commanders_may_pair`'s, because the
    /// requirement is on the other card, not this one. Deck construction only.
    DoctorsCompanion,
    /// CR 702.146 — Daybound. A permanent with daybound is on the battlefield
    /// only as day; on the front face of a daybound/nightbound DFC. When it
    /// becomes night, the engine transforms it to its nightbound back face.
    /// Casting/entering a daybound permanent makes it day if it's neither.
    Daybound,
    /// CR 702.146 — Nightbound (the back face). When it becomes day, the
    /// engine transforms it back to its daybound front face.
    Nightbound,
    /// CR 702.114 — Devoid is a characteristic-defining ability: the object
    /// is colorless regardless of the colored pips in its mana cost. Honored
    /// in `colors_from_card` (the layer-5 color base), so protection-from-
    /// color and "colorless permanent" payoffs treat it as colorless.
    Devoid,
    Storm,
    /// CR 702.61 — Split second. While this spell is on the stack, players
    /// can't cast other spells or activate abilities that aren't mana
    /// abilities (special actions and triggered abilities still work).
    SplitSecond,
    /// CR 702.69 — "When you cast this spell, copy it for each permanent put
    /// into a graveyard from the battlefield this turn." A self-cast copy
    /// rider mirroring Storm but counting `permanents_to_graveyard_this_turn`.
    Gravestorm,
    /// "When you cast this spell, copy it for each other instant and
    /// sorcery spell you've cast this turn." A self-cast copy rider
    /// mirroring Storm but counting the caster's
    /// `instants_or_sorceries_cast_this_turn` (Show of Confidence).
    SpellStorm,
    Inspired,
    /// CR 707 — "This spell can't be copied." Carried by the spell card
    /// (Choreographed Sparks); `Effect::CopySpell` skips a stack spell whose
    /// definition lists this keyword.
    CantBeCopied,
    /// CR 701.21 — "can't be sacrificed" (Assault Suit's equipped creature).
    /// Read by the sacrifice funnels: effect candidates, `sacrifice_one`, and
    /// the activation-cost sacrifice walkers.
    CantBeSacrificed,
    /// "This creature can't block" — printed (Goblin Goon) or granted by a pump
    /// spell (Duel Tactics). `declare_blockers` rejects any declaration that
    /// uses it.
    CantBlock,
    /// CR 509.1b — "This creature can't block creatures with power N or
    /// greater" (Ironclaw Orcs, Ironclaw Buzzardiers). Enforced against the
    /// attacker's *computed* power in `can_block_attacker_computed`.
    CantBlockPowerAtLeast(u32),
    /// CR 509.1b — "This creature can't block creatures with power N or less"
    /// (Sunweb). The mirror of `CantBlockPowerAtLeast`, also against the
    /// attacker's computed power.
    CantBlockPowerAtMost(u32),
    /// "Can't block [creature type]s" (Burden of Proof's Detectives).
    CantBlockCreatureType(CreatureType),
    /// CR 509.1b — "This creature can't block [filter] creatures" (Gibbering
    /// Hyenas' "can't block black creatures"). The general sibling of
    /// `CantBlockCreatureType`; the attacker is matched with the full
    /// requirement walker in `declare_blockers`.
    CantBlockMatching(std::sync::Arc<SelectionRequirement>),
    /// "Enchanted creature can't block creatures you control" — "you" being an
    /// attached Aura's controller (Spectral Grasp).
    CantBlockAuraControllers,
    /// CR 509.1b — "This creature can't block creatures with power greater
    /// than this creature's power" (Spitfire Handler). The self-relative
    /// sibling of `CantBlockPowerAtLeast`; both powers are the computed ones.
    CantBlockGreaterPowerThanSelf,
    /// CR 509.1b — "This creature can block an additional N creatures each
    /// combat" (Knight of Sorrows, Sunweb). Raises the blocker's per-combat
    /// assignment cap in `declare_blockers`; instances stack.
    CanBlockAdditional(u32),
    /// CR 509.1b — "This creature can block any number of creatures"
    /// (Guardian of the Gateless, Valor Made Real).
    CanBlockAnyNumber,
    /// "This creature can't attack." A static restriction on the bearer
    /// (or an Aura/effect grant — Pacifism, Faith's Fetters, Bound in
    /// Silence). Enforced from the *computed* keyword set in
    /// `declare_attackers`, so layer-granted variants are honored.
    CantAttack,
    /// CR 506.2 restriction — "this permanent can't be attacked." Enforced
    /// from the computed keyword set when a planeswalker or battle is named
    /// as an attack target (The Aetherspark while attached).
    CantBeAttacked,
    /// CR 602.5 restriction — "activated abilities with {T} in their costs
    /// can't be activated" (Serra Bestiary).
    CantActivateTapAbilities,
    /// CR 509.1b restriction — "can't block creatures with power equal to or
    /// greater than this creature's toughness" (Ironclaw Curse).
    CantBlockPowerAtLeastOwnToughness,
    /// CR 602.5 — "[This permanent]'s activated abilities can't be
    /// activated" (Arrest, Detention Vortex). Mana abilities are activated
    /// abilities (CR 605.1a), so they are locked too: `activate_ability` and
    /// every mana walker (`GameState::mana_abilities_lock`) read it.
    CantActivateAbilities,
    /// "… its activated abilities can't be activated unless they're mana
    /// abilities" (Faith's Fetters, Bound in Gold): `CantActivateAbilities`
    /// sparing mana abilities.
    CantActivateNonManaAbilities,
    /// CR 702.98 — Unleash. The "may enter with a +1/+1 counter" half is
    /// asked as the permanent enters (`game::as_enters`), printed or granted;
    /// the "can't block while it has a +1/+1 counter" half is injected as a
    /// computed `CantBlock` in `gather_continuous_effects` when the bearer
    /// holds at least one +1/+1 counter. Rakdos Cackler, Gore-House
    /// Chainwalker, Spawn of Rix Maadi.
    Unleash,
    /// CR 508.1c — "This creature can't attack unless it's the only creature
    /// attacking" (Master of Cruelties). Enforced in `declare_attackers`:
    /// a batch that declares this creature alongside any other attacker is
    /// rejected.
    AttacksAlone,
    /// CR 508.1c — "This creature can't attack alone" (Militia Rallier,
    /// Cemetery Gatekeeper-era). Enforced in `declare_attackers`: a batch
    /// where this is the *only* attacker is rejected.
    CantAttackAlone,
    /// CR 509.1c — "This creature can't attack or block alone" (Duskmourn's
    /// Beast tokens). Enforced in `declare_attackers` / `declare_blockers`:
    /// a batch where this is the *only* attacker (resp. only blocker this
    /// combat) is rejected.
    CantAttackOrBlockAlone,
    /// CR 508.1c — "can't attack unless at least N other creatures attack"
    /// (Orcish Conscripts' two).
    CantAttackUnlessOthersAttack(u8),
    /// CR 509.1b — "can't block unless at least N other creatures block"; one
    /// is "can't block alone" (Craven Hulk).
    CantBlockUnlessOthersBlock(u8),
    /// CR 508.1a restriction — "This creature can't attack unless you've cast
    /// a creature spell this turn" (Goblin Cohort, Goblin War Strike-era
    /// aggro). Enforced in `declare_attackers` against the controller's
    /// `creatures_cast_this_turn` tally.
    CantAttackUnlessCastCreatureThisTurn,
    /// CR 508.1a restriction — "This creature can't attack unless there is a
    /// [land type] on the battlefield" (Glacial Crasher). Any player's land
    /// counts; enforced in `declare_attackers`.
    CantAttackUnlessLandTypeOnBattlefield(LandType),
    /// CR 508.1a restriction — "This creature can't attack unless defending
    /// player controls a [land type]" (Merchant Ship, Island Fish Jasconius).
    /// The defender-scoped sibling of `CantAttackUnlessLandTypeOnBattlefield`.
    CantAttackUnlessDefenderControlsLandType(LandType),
    /// CR 508.1a restriction — "This creature can't attack unless there are N
    /// or more [land type]s on the battlefield" (Harbor Serpent). Any player's
    /// lands count; the N=1 case is `CantAttackUnlessLandTypeOnBattlefield`.
    CantAttackUnlessLandCount(LandType, u32),
    /// CR 508.1a restriction — "This creature can't attack unless an opponent
    /// has been dealt damage this turn" (Bloodcrazed Goblin). Reads the
    /// per-turn `was_dealt_damage_this_turn` flag on each opponent.
    CantAttackUnlessOpponentDamaged,
    /// CR 508.1a — "can't attack unless you control more lands than defending
    /// player" (Monstrous Hound). Counts lands, not a specific land type.
    CantAttackUnlessMoreLandsThanDefender,
    /// CR 509.1b — the blocking half of
    /// `CantAttackUnlessMoreLandsThanDefender` (Monstrous Hound).
    CantBlockUnlessMoreLandsThanAttacker,
    /// CR 508.1a restriction — "This creature can't attack if defending player
    /// controls an untapped land" (Branded Brawlers).
    CantAttackIfDefenderHasUntappedLand,
    /// CR 508.1a — "can't attack if defending player controls a [filter]"
    /// (Orgg's untapped creature with power 3 or greater).
    CantAttackIfDefenderControls(std::sync::Arc<SelectionRequirement>),
    /// CR 508.1g cost — "This creature can't attack unless its controller pays
    /// {N}" (Brainwash). The attack-only sibling of
    /// `CantAttackOrBlockUnlessPay`; paid out of the same declare-attackers
    /// pool as the Propaganda tax.
    CantAttackUnlessPay(u32),
    /// CR 508.1g cost — `CantAttackUnlessPay` scaled by the source's own
    /// counters: "can't attack unless you pay {1} for each +1/+1 counter on
    /// it" (Phyrexian Marauder). Attack-only sibling of the per-counter tax.
    CantAttackUnlessPayPerCounter(CounterType),
    /// CR 502.3 — "This doesn't untap during its controller's untap step if it
    /// attacked during their last turn" (Goblin Rock Sled, Tangle Kelp).
    DoesntUntapIfAttackedLastTurn,
    /// CR 115.6 — "This creature can't be the target of spells unless it
    /// attacked or blocked this turn" (Lurker). Abilities may still target it.
    CantBeTargetedBySpellsUnlessAttackedOrBlocked,
    /// CR 508.1a restriction — "This creature can't attack if it attacked
    /// during your last turn" (Giant Turtle). Reads the bearer's
    /// `attacked_last_turn` roll-over flag.
    CantAttackIfAttackedLastTurn,
    /// CR 509.1b restriction — the blocking half of Branded Brawlers: "can't
    /// block if you control an untapped land."
    CantBlockIfYouHaveUntappedLand,
    /// CR 508.1a — "can't attack unless defending player has N or more cards
    /// in their graveyard" (Vantress Gargoyle).
    CantAttackUnlessDefenderGraveyardAtLeast(u32),
    /// CR 509.1b — "can't block unless you have N or more cards in hand"
    /// (Vantress Gargoyle).
    CantBlockUnlessHandSizeAtLeast(u32),
    /// CR 702.161 — Living metal: "During your turn, this permanent is an
    /// artifact creature in addition to its other types." A Vehicle that
    /// animates itself on its controller's turn, no crew needed.
    LivingMetal,
    /// CR 508.1g / 509.1b cost — "can't attack or block unless you tap an
    /// untapped [filter] you control not declared as an attacking or blocking
    /// creature this combat" (Hollow Warrior). Paid as attackers / blockers
    /// are declared; each such creature consumes its own helper.
    AttackBlockCostTapAnother(std::sync::Arc<SelectionRequirement>),
    /// CR 508.1a restriction — "This creature can't attack unless you control
    /// more creatures than the defending player" (Mogg Toady).
    CantAttackUnlessMoreCreaturesThanDefender,
    /// CR 509.1b restriction — the blocking half of Mogg Toady: "can't block
    /// unless you control more creatures than the attacking player."
    CantBlockUnlessMoreCreaturesThanAttacker,
    /// CR 508.1a restriction — "This creature can't attack unless a creature
    /// with greater power also attacks" (Okk). Checked against the whole
    /// declared batch, so it needs a partner big enough in the same combat.
    CantAttackUnlessGreaterPowerAttacks,
    /// CR 509.1b restriction — the blocking half of Okk: "can't block unless a
    /// creature with greater power also blocks."
    CantBlockUnlessGreaterPowerBlocks,
    /// CR 508.1g — "This creature can't attack unless you return a [filter]
    /// you control to its owner's hand." An additional cost paid as attackers
    /// are declared (Floodtide Serpent); enforced in `declare_attackers`,
    /// which picks and bounces one matching permanent per such attacker.
    AttackCostBounce(std::sync::Arc<SelectionRequirement>),
    /// CR 508.1g cost — "This creature can't attack unless you sacrifice N
    /// [filter]" (Leviathan). Paid as attackers are declared; the declaration
    /// is rejected when the pool is short.
    AttackCostSacrifice(std::sync::Arc<SelectionRequirement>, u32),
    /// CR 508.1a / 509.1b — "This creature can't attack or block unless there
    /// are N or more cards in exile" (Ketramose, the New Dawn). Every owner's
    /// exiled cards count.
    CantAttackOrBlockUnlessCardsInExile(u32),
    /// CR 508.1a / 509.1a — "This creature can't attack or block unless you
    /// have N or fewer cards in hand" (Hazoret the Fervent). Enforced in
    /// `declare_attackers` / blocker legality against the controller's hand
    /// size.
    CantAttackOrBlockUnlessHandSizeAtMost(u32),
    /// CR 508.1a / 509.1a — "can't attack or block unless a player has no
    /// cards in hand" (Lupine Prototype): any seat still in the game.
    CantAttackOrBlockUnlessAHandIsEmpty,
    /// CR 508.1a / 509.1a restriction with a cost — "This creature can't
    /// attack or block unless its controller pays {N}" (Oppressive Rays,
    /// Pacifism's taxing cousins). The controller is offered the payment as
    /// attackers/blockers are declared; declining makes the declaration
    /// illegal.
    CantAttackOrBlockUnlessPay(u32),
    /// CR 508.1a / 509.1a — the same tax, scaled by the source's own counters:
    /// "can't attack or block unless you pay {1} for each +1/+1 counter on it"
    /// (Myr Prototype).
    CantAttackOrBlockUnlessPayPerCounter(CounterType),
    /// CR 508.1a / 509.1a — the tax scaled by the hand of whoever granted it:
    /// "can't attack or block unless its controller pays {1} for each card in
    /// *your* hand" (Cowed by Wisdom). Summed per attached Aura carrying the
    /// grant, so the enchanter's hand is what's counted, not the host's.
    CantAttackOrBlockUnlessPayPerCardInEnchanterHand,
    /// CR 508.1a / 509.1a — the tax scaled by a battlefield count: "can't
    /// attack or block unless its controller pays {1} for each Cleric on the
    /// battlefield" (Whipgrass Entangler). Every matching permanent counts,
    /// whoever controls it.
    CantAttackOrBlockUnlessPayPerPermanent(std::sync::Arc<SelectionRequirement>),
    /// CR 508.1a / 509.1a restriction — "This creature can't attack or block
    /// unless there are four or more card types among cards in your graveyard"
    /// (Delirium; Patchwork Beastie). Enforced against `delirium_active`.
    CantAttackOrBlockUnlessDelirium,
    /// CR 508.1a / 509.1a restriction — "Descend N — This creature can't attack
    /// or block unless there are N or more permanent cards in your graveyard"
    /// (The Ancient One, descend 8). Enforced against the controller's
    /// permanent-card graveyard count (`descend_count`).
    CantAttackOrBlockUnlessDescend(u32),
    /// CR 508.1a / 509.1a restriction — "This creature can't attack or block
    /// unless you have the city's blessing" (CR 702.131 — Wayward Swordtooth).
    /// Enforced against the controller's `city_blessing` flag.
    CantAttackOrBlockUnlessCityBlessing,
    /// CR 508.1a / 509.1a restriction — "[This creature] can't attack or block
    /// unless a creature died under your control this turn" (Bontu the
    /// Glorified). Enforced against the controller's `creatures_died_this_turn`.
    CantAttackOrBlockUnlessCreatureDiedThisTurn,
    /// "This creature assigns no combat damage this turn" (Master of
    /// Cruelties' attack rider). A marker keyword — typically granted with
    /// `Duration::EndOfTurn` by a trigger — that `combat.rs` checks off the
    /// *computed* keyword set to zero out the bearer's combat damage in
    /// both the first-strike and regular damage steps.
    DealsNoCombatDamage,
    /// CR 615 — "prevent all damage that would be dealt by [this]", combat and
    /// noncombat alike. A marker granted for a duration (Old Fat Spider Can't
    /// See Me's chapter II, while the Saga remains); read off the source's
    /// computed keywords in the damage funnel.
    DealsNoDamage,
    /// "Can't become tapped unless it's being declared as an attacker" (Ood Sphere).
    TapsOnlyToAttack,
    /// "You may assign this creature's combat damage divided as you choose
    /// among defending player and/or any number of creatures they control"
    /// (Butcher Orgg). Read off the *computed* keyword set in `combat.rs`:
    /// the bearer's damage bypasses the CR 510.1c blocker order entirely and
    /// is divided freely over the defending player and their creatures.
    DividesCombatDamageAmongDefenders,
    /// "If this creature is unblocked, you may have it assign its combat damage to a creature
    /// defending player controls" (Cunning Giant): the same division, all to one of them.
    AssignsUnblockedDamageToOneDefender,
    /// "Assigns combat damage equal to its toughness rather than its power"
    /// (Doran, the Siege Tower; Bill the Pony's temporary grant). A marker
    /// keyword read off the *computed* keyword set in `combat.rs`: the bearer
    /// uses its toughness as the damage value it assigns in both combat-damage
    /// steps (CR 510.1c — the substitution is unconditional, so a 5/1 bearer
    /// assigns 1).
    AssignsCombatDamageByToughness,
    /// "Each creature you control *with toughness greater than its power*
    /// assigns combat damage equal to its toughness" (Ghalta the Immovable).
    /// The comparison is made on the computed body as damage is assigned: a
    /// layer-6 grant can't see layer 7.
    AssignsCombatDamageByGreaterToughness,
    /// "Assigns combat damage equal to its mana value rather than its power" (Narod, the Beige Flower).
    AssignsCombatDamageByManaValue,
    /// CR 510.1a — "If this creature's power is negative, it assigns combat
    /// damage as though its power were positive" (Loot, the Anomaly): read off
    /// the computed keyword set in `combat.rs`, the bearer assigns |power|.
    AssignsCombatDamageAsThoughPowerPositive,
    /// CR 509.1c — "must be blocked if able" (Lure; Academic Dispute's rider).
    /// `declare_blockers` rejects leaving it unblocked while the defender has
    /// an idle creature that could block it. CR 509.1c maximization across
    /// several requirements is approximated.
    MustBeBlocked,
    /// CR 509.1c — "must be blocked by N or more creatures if able" (Gorm the
    /// Great, beside its `MustBeBlocked`): with N able blockers, fewer than N
    /// on it is illegal; with fewer able, the requirement can't be met.
    MustBeBlockedByAtLeast(u8),
    /// CR 509.1c — "All creatures able to block this creature do so" (true
    /// Lure). Stronger than `MustBeBlocked` (≥1 blocker): every idle
    /// defender creature that *can* legally block this attacker must be
    /// assigned to it. Enforced in `declare_blockers`.
    AllMustBlock,
    /// CR 509.1c — "This creature blocks each combat if able." A creature
    /// carrying this keyword that can legally block at least one declared
    /// attacker must be assigned to block one of them. Enforced in
    /// `declare_blockers` (blocker side; mirror of `MustAttack`).
    MustBlock,
    /// CR 510.1c — "You may have this creature assign its combat damage as
    /// though it weren't blocked" (Thorn Elemental): asked per blocked
    /// attacker as damage is assigned; yes sends all of it to the player or
    /// planeswalker it attacks (its blockers still deal theirs).
    AssignsDamageAsThoughUnblocked,
    /// The unconditional form — "assign their combat damage this turn as
    /// though they weren't blocked" (Outmaneuver; Predatory Focus once its
    /// controller chose to use it).
    MustAssignDamageAsThoughUnblocked,
    /// CR 508.1d — "attacks each combat if able" (Juggernaut, goaded
    /// creatures). `declare_attackers` requires an untapped, non-sick bearer
    /// with a legal attack to be among the attackers. Maximization across
    /// several requirements is approximated by this per-creature gate.
    MustAttack,
    /// "If a creature you control attacks, this creature also attacks if
    /// able" (Ekundu Cyclops) — a one-directional `MustAttack` that only
    /// binds once some other creature its controller controls is declared.
    MustAttackIfAnotherAttacks,
    /// CR 508.1d — "attacks that player this combat if able" (Raving Dead):
    /// a `MustAttack` that also names the defender, the opponent stamped in
    /// the bearer's `chosen_player`. Enforced on the controller's turn while
    /// that seat is a live opponent; with no such seat it binds nothing.
    MustAttackChosenPlayer,
    /// "Attacks or blocks this turn if able" (Hustle). Satisfied by either;
    /// enforced as `MustAttack` on the bearer's controller's turn and as
    /// `MustBlock` otherwise.
    MustAttackOrBlock,
    /// "It blocks each attacking creature this turn if able" (Blaze of Glory):
    /// CR 509.1c, one requirement an attacker, as far as its block capacity goes.
    MustBlockEach,
    /// CR 726 — "can't attack unless defending player is the monarch"
    /// (Crown-Hunter Hireling).
    CantAttackUnlessDefenderIsMonarch,
    /// "This creature can't attack unless defending player controls a [filter]"
    /// (Dandân: an Island), matched among that player's permanents in
    /// `declare_attackers`.
    CanAttackOnlyIfDefenderControls(std::sync::Arc<SelectionRequirement>),
    /// "This creature can't attack unless you control a [filter]." Mirror of
    /// `CanAttackOnlyIfDefenderControls`, enforced against the attacking
    /// creature's own controller. Lovestruck Beast ("can't attack unless you
    /// control a 1/1 creature").
    CanAttackOnlyIfYouControl(std::sync::Arc<SelectionRequirement>),
    /// "This creature can't attack or block unless you control N or more
    /// [filter]" (Topiary Stomper), checked against the bearer's controller.
    /// `attack_only` gates attacking only (Lambholt Pacifist), `block_only`
    /// blocking only (Olog-hai Crusher); `exclude_self` leaves the bearer out
    /// of the count for "another [filter]" (Tiger-Dillo).
    CantAttackOrBlockUnlessYouControlCount {
        filter: std::sync::Arc<SelectionRequirement>,
        min: u32,
        #[serde(default)]
        attack_only: bool,
        #[serde(default)]
        block_only: bool,
        #[serde(default)]
        exclude_self: bool,
    },
    /// CR 702.175 — Offspring [cost]. An optional additional cast cost; if
    /// paid, the creature's ETB mints a 1/1 token copy of it. Reuses the
    /// Kicker pipeline (`has_kicker` returns this cost, `SpellWasKicked` gates
    /// the ETB token-copy). Thundertrap Trainer.
    Offspring(crate::mana::ManaCost),
    /// CR 702.157 — Squad [cost]. An optional additional cast cost payable any
    /// number of times; the creature's ETB mints one token copy of itself per
    /// payment (`Value::SquadCount` reads `CardInstance.squad_count`). Cast via
    /// `GameAction::CastSpellSquad`.
    Squad(crate::mana::ManaCost),
    /// CR 702.56 — Replicate [cost]. An optional additional cast cost on an
    /// instant/sorcery payable any number of times; when cast, the spell is
    /// copied once per payment (copies may choose new targets). Cast via
    /// `GameAction::CastSpellReplicate`.
    Replicate(crate::mana::ManaCost),
    /// Replicate whose additional cost is paid in energy rather than mana:
    /// "Replicate—Pay {E}×N" (Reiterating Bolt). Same copy-per-payment rule as
    /// `Replicate`; the cast path charges `N` energy per replication.
    ReplicateEnergy(u32),
    /// Replicate whose cost is tapping an untapped permanent you control
    /// matching the filter, once per copy: "Replicate—Tap an untapped Horror
    /// you control" (Psionic Ritual).
    ReplicateTap(std::sync::Arc<SelectionRequirement>),
    /// CR 702.78 — Conspire. An optional additional cast cost on an
    /// instant/sorcery: as you cast it, you may tap two untapped creatures you
    /// control that each share a color with the spell. Doing so copies the
    /// spell once (the copy may choose new targets). Cast via
    /// `GameAction::CastSpellConspire`.
    Conspire,
    /// "This creature can't attack or block unless it has an even number of
    /// counters on it." (Zero is even.) Enforced in `declare_attackers` and
    /// `declare_blockers` (and the bot/legal-attacker gates) by reading the
    /// total counter count on the creature. Sab-Sunen, Luxa Embodied.
    CantAttackOrBlockUnlessEvenCounters,
    /// CR 702.49 — Ninjutsu [cost]. A special action usable during the
    /// declare-blockers step: pay the cost and return an unblocked attacker
    /// you control to hand, then put this card from your hand onto the
    /// battlefield tapped and attacking the same defender. Handled by
    /// `GameState::ninjutsu`. Fallen Shinobi.
    Ninjutsu(crate::mana::ManaCost),
    /// "When you cast this spell from your hand, exile it as it resolves. At
    /// the beginning of your next upkeep, you may cast this card from exile
    /// without paying its mana cost." In `continue_spell_resolution`, a
    /// hand-cast Rebound spell goes to exile and schedules a `YourNextUpkeep`
    /// delayed trigger that reruns its effect with a fresh auto-target.
    Rebound,
    /// "Don't put a lore counter on this Saga as it enters. Put one on it at the beginning of your end step rather than
    /// your main phase." (Night of the Flying Merfolk)
    BedtimeStory,
    /// CR 702.122 — Crew N. "Tap any number of other untapped creatures you
    /// control with total power N or greater: This Vehicle becomes an
    /// artifact creature until end of turn." Activated via
    /// `GameAction::Crew`; the value is the required total power.
    Crew(u32),
    /// CR 702.171 — Saddle N. "Tap any number of other untapped creatures you
    /// control with total power N or greater: This permanent becomes saddled
    /// until end of turn. Activate only as a sorcery." Activated via
    /// `GameAction::Saddle`; the value is the required total power.
    Saddle(u32),
    /// CR 702.153 — Casualty N. "As an additional cost to cast this spell, you
    /// may sacrifice a creature with power N or greater. When you cast this
    /// spell, if a casualty cost was paid, copy it." Opt-in via
    /// `GameAction::CastSpellCasualty`; the value is the minimum power.
    Casualty(u32),
    /// CR 702.35 — Madness `cost`: a discarded madness card is exiled instead,
    /// and its owner may cast it for the madness cost. Wired in
    /// `GameState::discard_card`: the card is exiled (still a discard —
    /// `CardDiscarded` fires, discard counters bump), then the owner is offered
    /// a yes/no cast paid from the floated pool; declining or failing to pay
    /// sends it to the graveyard. `AutoDecider` declines, so tests pre-float
    /// the cost and answer `Bool(true)`.
    Madness(crate::mana::ManaCost),
    /// CR 702.187 — Mayhem `cost`. A static ability that works while the card
    /// is in a graveyard: "As long as you discarded this card this turn, you
    /// may cast it from your graveyard by paying [cost] rather than its mana
    /// cost." Routed through the flashback machinery (`cast_flashback`), gated
    /// on `Player.discarded_this_turn`; the spell is exiled if it would leave
    /// the stack (same exile-after tail as flashback).
    Mayhem(crate::mana::ManaCost),
    /// CR 702.180 — Harmonize `cost`. A static ability that works while the
    /// card is in a graveyard: "You may cast this card from your graveyard by
    /// paying [cost] and tapping up to one untapped creature you control rather
    /// than paying its mana cost; the total cost is reduced by generic mana
    /// equal to the tapped creature's power." Routed through the flashback
    /// machinery (`cast_harmonize`); exiled if it would leave the stack.
    Harmonize(crate::mana::ManaCost),
    /// CR 509.1b — "This creature can't be blocked except by [filter]"
    /// (Signal Pest — "except by artifact creatures and/or creatures with
    /// flying"; Silhana Ledgewalker — "except by creatures with flying").
    /// A blocker may be assigned to this attacker only if it matches the
    /// filter. Enforced in `can_block_attacker_computed` against the
    /// blocker's *computed* characteristics.
    CantBeBlockedExceptBy(std::sync::Arc<SelectionRequirement>),
    /// CR 509.1b — "This creature can't be blocked by [filter]"
    /// (Steel Leaf Champion — "can't be blocked by creatures with power 2 or
    /// less"). A blocker matching the filter may not be assigned to this
    /// attacker. Enforced in `can_block_attacker_computed`.
    CantBeBlockedBy(std::sync::Arc<SelectionRequirement>),
    /// CR 509.1g — "This creature can't be blocked by more than one creature"
    /// (Charging Rhino, Spectral Force). At most one blocker may be assigned
    /// to it. Enforced in `declare_blockers` (the inverse of Menace).
    CantBeBlockedByMoreThanOne,
    /// "This creature can't be blocked except by N or more creatures"
    /// (Pathrazer of Ulamog — N=3). Generalizes Menace (the N=2 case): the
    /// attacker must be blocked by `0` or `>= N` creatures. Enforced in
    /// `declare_blockers`.
    CantBeBlockedExceptByN(u32),
    /// "Creatures with power less than this creature's power can't block it"
    /// (Formation Breaker). The inverse of Skulk — gates on the *blocker's*
    /// computed power being below the attacker's. Enforced in
    /// `can_block_attacker_computed` (CR 509.1b).
    CantBeBlockedByPowerLess,
    /// "Can't be blocked by creatures with power N or less" (Questing Beast —
    /// N=2). Fixed-threshold cousin of `CantBeBlockedByPowerLess`; gates on the
    /// blocker's computed power being `<= N`. Enforced in
    /// `can_block_attacker_computed`.
    CantBeBlockedByPowerAtMost(u32),
    /// CR 509.1b — "can't be blocked by [creature type]" (Juggernaut, Otarian
    /// Juggernaut: Walls). Reads the blocker's *computed* creature types, so a
    /// changeling blocker still counts. Enforced in
    /// `can_block_attacker_computed`.
    CantBeBlockedByCreatureType(CreatureType),
    /// "Can't be blocked by creatures with power N or greater" (Squeak By —
    /// N=3). Fixed-threshold mirror of `CantBeBlockedByPowerAtMost`; gates on
    /// the blocker's computed power being `>= N`. Enforced in
    /// `can_block_attacker_computed`.
    CantBeBlockedByPowerAtLeast(u32),
    /// "…and can attack as though it didn't have defender" (The Pride of Hull
    /// Clade). Granted, never printed.
    AttacksAsThoughNoDefender,
    /// "Can attack as though it had haste" (Instill Energy): no {T} abilities.
    AttacksAsThoughHaste,
    /// "This creature can't be blocked if you've cast N or more spells this
    /// turn" (Illvoi Infiltrator — N=2). Game-state-dependent, so it's enforced
    /// in the stateful block-declaration path (`declare_blockers`) rather than
    /// the pure two-creature `can_block_attacker_computed`. CR 509.1b.
    CantBeBlockedIfControllerCastSpells(u32),
    /// CR 509.1b — "can't be blocked as long as defending player controls a
    /// [filter]" (Neurok Spy). Enforced in `declare_blockers` against the
    /// defender's board.
    CantBeBlockedIfDefenderControls(std::sync::Arc<SelectionRequirement>),
    /// CR 509.1b — "can't be blocked unless defending player controls N or
    /// more creatures that share a creature type" (Graxiplon).
    CantBeBlockedUnlessDefenderSharedType(u32),
    /// CR 509.1b — "can't be blocked unless it's attacking its owner or a
    /// permanent its owner controls" (Become the Pilot's stolen creature).
    CantBeBlockedUnlessAttackingOwner,
    /// CR 702.6c — "This creature can't be equipped" (Goblin Brawler). The
    /// equip ability may not target it.
    CantBeEquipped,
    /// "Creatures with power less than the number of [filter] you control
    /// can't block this creature" (Kraken of the Straits). The threshold is
    /// the attacker controller's count of matching permanents, so it's
    /// enforced in the stateful `declare_blockers` path (CR 509.1b).
    CantBeBlockedByPowerLessThanCount(std::sync::Arc<SelectionRequirement>),
    /// "Creatures with power less than [the greatest power among `filter`
    /// permanents you control] can't block creatures you control" (Champion
    /// of Lambholt, granted with the filter naming it — several Champions
    /// demand the greatest of their powers). Stateful, so enforced beside
    /// `CantBeBlockedByPowerLessThanCount` in `declare_blockers` (CR 509.1b).
    CantBeBlockedByPowerLessThanGreatestAmong(std::sync::Arc<SelectionRequirement>),
    /// CR 509.1b — "can't be blocked except by [filter]" only while this
    /// creature's power is `max` or less (Sidar Kondo of Jamuraa: creatures
    /// without flying or reach can't block creatures with power 2 or less).
    /// The power is the attacker's computed power at block declaration, so the
    /// grant itself needs no power filter the layers can't route.
    CantBeBlockedExceptByWhilePowerAtMost(u32, std::sync::Arc<SelectionRequirement>),
    /// CR 509.1b — "can't be blocked" only while this creature's power or
    /// toughness is `max` or less (Tetsuko Umezawa, Fugitive, granting it to
    /// every creature you control). Read off the attacker's computed stats at
    /// block declaration, so the grant needs no P/T filter the layers can't
    /// route.
    UnblockableWhilePowerOrToughnessAtMost(u32),
    /// CR 509.1b — "can't be blocked as long as its power is `max` or less"
    /// (Thieves' Tools on its equipped creature). The power-only sibling.
    UnblockableWhilePowerAtMost(u32),
    /// CR 509.1b — "This creature can't be blocked unless all creatures
    /// defending player controls block it" (Tromokratis). Enforced against
    /// the finished block assignment in `declare_blockers`.
    CantBeBlockedUnlessAllBlock,
    /// "This creature has hexproof unless it's attacking or blocking"
    /// (Tromokratis). Read wherever hexproof is consulted; the grant lapses
    /// while the bearer is an attacking or blocking creature.
    HexproofUnlessAttackingOrBlocking,
    /// "This creature can block only creatures with flying." A blocker-side
    /// restriction (the inverse of the others here): when set, the bearer
    /// can't be declared as a blocker for an attacker that lacks Flying.
    /// Enforced in `can_block_attacker_computed` (Wanderlight Spirit).
    CanBlockOnlyFlying,
    /// "This creature can block creatures with shadow as though it had
    /// shadow." Lifts only the attacker-side half of CR 702.28's restriction —
    /// the bearer still isn't a shadow creature, so nonshadow attackers can
    /// still be blocked by it (Heartwood Dryad, Wall of Diffusion).
    CanBlockShadow,
    /// "This creature can block creatures with landwalk abilities as though
    /// they didn't have those abilities" (Street Savvy).
    CanBlockLandwalkers,
    /// "This creature can block [type]s as though it had reach" (Dragon
    /// Hunter): a flying attacker of that creature type is blockable by it.
    CanBlockCreatureTypeAsThoughReach(CreatureType),
    /// "You can't lose the game and your opponents can't win the game" as an
    /// ability a permanent *has* — granted, so it reads through layers (The
    /// Book of Exalted Deeds' Angel). The printed form is
    /// `StaticEffect::ControllerCantLoseGame` (Platinum Angel).
    ControllerCantLoseGame,
    /// CR 508.1a — "Enchanted creature can't attack you or planeswalkers you
    /// control" (Vow of Duty, Vow of Malice). Granted by an Aura's
    /// `equipped_bonus`; "you" is the controller of each attached Aura that
    /// grants it, read in `attacker_target_block` against the defender.
    CantAttackAuraController,
    /// CR 508.1a — "can't attack a player it has already attacked this turn"
    /// (Port Razer). The players it attacked ride `combat_defenders`, reset as
    /// each turn begins; read in `attacker_target_block`.
    CantAttackPlayerAttackedThisTurn,
    /// CR 508.1a — "can't attack [seat] or planeswalkers [seat] controls",
    /// granted for a turn by an effect that names its controller
    /// (Illusionist's Gambit's "they can't attack you").
    CantAttackPlayer(usize),
    /// CR 508.1a — "can't attack its owner or planeswalkers its owner
    /// controls" (Xantcha, Sleeper Agent), read against the defender in
    /// `attacker_target_block`.
    CantAttackOwner,
    /// CR 702.95 — Soulbond. A marker keyword; when this or another creature
    /// enters while either is unpaired, its controller may pair them. The
    /// pairing rides `CardInstance.soulbond_partner`, and the bonus each
    /// paired creature gains is carried in `CardDefinition.soulbond_bonus`.
    /// Deadeye Navigator, Wolfir Silverheart.
    Soulbond,
    /// CR 702.179 — Start your engines! A marker keyword: when a permanent
    /// with it enters, if its controller has no speed their speed becomes 1.
    /// Speed then increases once per their turn (capped at 4) when an opponent
    /// loses life. "Max speed —" abilities (modeled as `Predicate::SpeedAtLeast
    /// { speed: 4 }`) are active at speed 4.
    StartYourEngines,
    /// CR 702.49d — Commander ninjutsu [cost]. Ninjutsu that also functions
    /// while the card is in the command zone (CR 113.6b), so its controller
    /// may reveal it from hand *or* from the command zone. No commander tax:
    /// CR 903.8 taxes *casting* from the command zone, and this puts the card
    /// onto the battlefield without casting it. Yuriko, the Tiger's Shadow.
    CommanderNinjutsu(crate::mana::ManaCost),
    /// CR 702.136 — Riot: "you may have this permanent enter with an
    /// additional +1/+1 counter on it; if you don't, it gains haste." Asked as
    /// the permanent enters (`game::as_enters`), printed or granted; each
    /// instance separately (702.136b), so a granted riot stacks.
    Riot,
    /// CR 701.60 — "can't become suspected" (Airtight Alibi's enchanted
    /// creature): `Effect::Suspect` skips it, read off the layer view.
    CantBeSuspected,
    /// "… can't crew Vehicles" (Revoke Privileges).
    CantCrew,
    /// CR 615.1 — "prevent all combat damage it would deal" as a granted
    /// marker (Woolly Razorback while iced): unlike `DealsNoCombatDamage` it
    /// is a prevention, so "damage can't be prevented" (615.12) lets it through.
    CombatDamageItDealsPrevented,
    /// CR 508.1a — "can't attack unless defending player is poisoned"
    /// (Chained Throatseeker): checked per defender, so at N > 2 it may attack
    /// only a poisoned opponent (or that opponent's planeswalkers/battles).
    CantAttackUnlessDefenderPoisoned,
    /// "Can't be the target of nongreen spells or abilities from nongreen
    /// sources" (Gaea's Revenge): `HexproofExceptColors` that binds every
    /// player, its controller included.
    ShroudExceptColors(Vec<Color>),
}

impl Keyword {
    /// The keyword as a sentence names it: "first strike", "protection from black", "ward".
    pub fn words(&self) -> String {
        if let Self::Protection(c) = self {
            return format!("protection from {}", format!("{c:?}").to_lowercase());
        }
        if let Self::Landwalk(l) = self {
            return format!("{l:?}walk").to_lowercase();
        }
        if let Self::CantBeBlockedExceptBy(f) = self {
            return format!("can't be blocked except by {}s", f.target_noun().unwrap_or_else(|| "some creature".into()));
        }
        let them = |f: &SelectionRequirement| crate::effect::words::plural(&f.target_noun().unwrap_or_else(|| "matching permanent".into()));
        match self {
            Self::ProtectionFromMatching(f) => return format!("protection from {}", them(f)),
            Self::PreventDamageFromMatching(f) => return format!("can't be dealt damage by {}", them(f)),
            Self::CantBeBlockedBy(f) => return format!("can't be blocked by {}", them(f)),
            Self::CantBeBlockedByPowerAtMost(n) => return format!("can't be blocked by creatures with power {n} or less"),
            Self::CantBeBlockedByPowerAtLeast(n) => return format!("can't be blocked by creatures with power {n} or greater"),
            Self::CantBeBlockedByCreatureType(t) => return format!("can't be blocked by {}", crate::effect::words::plural(&format!("{t:?}"))),
            Self::CantBeBlockedExceptByN(n) => return format!("can't be blocked except by {n} or more creatures"),
            Self::CantBeBlockedByMoreThanOne => return "can't be blocked by more than one creature".into(),
            Self::CanBlockAdditional(1) => return "can block an additional creature".into(),
            Self::CanBlockAdditional(n) => return format!("can block an additional {n} creatures"),
            Self::CanBlockAnyNumber => return "can block any number of creatures".into(),
            Self::CantBlockMatching(f) => return format!("can't block {}", them(f)),
            Self::ProtectionFromCardType(t) => return format!("protection from {}", crate::effect::words::plural(&format!("{t:?}").to_lowercase())),
            _ => {}
        }
        let debug = format!("{self:?}");
        let (name, rest) = debug.split_at(debug.find(['(', ' ', '{']).unwrap_or(debug.len()));
        let mut out = String::new();
        for ch in name.chars() {
            if ch.is_uppercase() && !out.is_empty() {
                out.push(' ');
            }
            out.extend(ch.to_lowercase());
        }
        // A plain number is part of the name ("toxic 2"); a cost or a filter isn't.
        if let Some(n) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')).filter(|n| n.parse::<i32>().is_ok()) {
            out = format!("{out} {n}");
        }
        out.replace("cant ", "can't ").replace("doesnt ", "doesn't ")
    }

    /// Two instances do more than one: each triggers or applies on its own
    /// (CR 113.2c; 702.180b toxic, 702.21c ward, 702.108b prowess, 702.25c
    /// flanking, 702.45b bushido, 702.23c rampage, 702.86b annihilator,
    /// 702.121b melee, 702.68b frenzy, 702.64c absorb, 702.24b cumulative
    /// upkeep, 702.136b riot, 702.189b firebending).
    pub fn instances_add(&self) -> bool {
        use Keyword as K;
        matches!(
            self,
            K::Toxic(_)
                | K::Poisonous(_)
                | K::Ward(_)
                | K::Riot
                | K::Prowess
                | K::Flanking
                | K::Bushido(_)
                | K::Rampage(_)
                | K::Annihilator(_)
                | K::Melee
                | K::Frenzy(_)
                | K::Absorb(_)
                | K::CumulativeUpkeep(_)
                | K::Firebending(_)
                | K::FirebendingPower
                | K::FirebendingCreaturesYouControl
                | K::FirebendingExperience
        )
    }

    /// Adds this to what `keywords` has: another instance where one counts ([`Self::instances_add`]), else the one.
    pub fn join(&self, keywords: &mut Vec<Keyword>) {
        if self.instances_add() || !keywords.contains(self) {
            keywords.push(self.clone());
        }
    }

    /// "Loses hexproof", "can't have hexproof": does it take `self` too? "Hexproof from [quality]" is hexproof (CR 702.11d);
    /// "all 'bands with other' abilities" (CR 702.22) are lost whatever their quality.
    pub fn is_a(&self, named: &Keyword) -> bool {
        self == named
            || matches!((self, named), (Keyword::BandsWithOther(_), Keyword::BandsWithOther(_)))
            || matches!(named, Keyword::Hexproof)
                && matches!(
                    self,
                    Keyword::HexproofFromColor(_)
                        | Keyword::HexproofFromMonocolored
                        | Keyword::HexproofFromMulticolored
                        | Keyword::HexproofFromItsColors
                        | Keyword::HexproofExceptColors(_)
                        | Keyword::HexproofFromCardTypes(_)
                        | Keyword::HexproofFromAbilities
                        | Keyword::HexproofFromInstants
                        | Keyword::HexproofUnlessAttackingOrBlocking
                )
    }

    /// "As long as [a card] has [keyword], this has [keyword]": does `self`
    /// on a donor card answer a listed `wanted`? The same variant, or any
    /// member of the protection (CR 702.16), landwalk (CR 702.14a) or
    /// hexproof (CR 702.11d-e) family — the specific variant is what's gained.
    pub fn answers_listed(&self, wanted: &Keyword) -> bool {
        use Keyword as K;
        fn family(k: &Keyword) -> u8 {
            match k {
                K::Protection(_)
                | K::ProtectionFromColoredSpells
                | K::ProtectionFromSpells
                | K::ProtectionFromCreatures
                | K::ProtectionFromMatching(_)
                | K::ProtectionFromCreatureType(_)
                | K::ProtectionFromSpellSubtype(_)
                | K::ProtectionFromManaValueExcept(_)
                | K::ProtectionFromManaValueParity { .. }
                | K::ProtectionFromMulticolored
                | K::ProtectionFromMonocolored
                | K::ProtectionFromCardType(_)
                | K::ProtectionFromInstants
                | K::ProtectionFromEverything
                | K::ProtectionFromOwnColors
                | K::ProtectionFromChosenPlayer
                | K::ProtectionFromColorsOutsideCommanderIdentity => 1,
                K::Landwalk(_) | K::LandwalkFiltered(_) | K::DomainLandwalk | K::LegendaryLandwalk => 2,
                K::Hexproof
                | K::HexproofFromColor(_)
                | K::HexproofFromMonocolored
                | K::HexproofFromMulticolored
                | K::HexproofFromItsColors
                | K::HexproofExceptColors(_)
                | K::ShroudExceptColors(_)
                | K::HexproofFromAbilities
                | K::HexproofFromInstants => 3,
                _ => 0,
            }
        }
        match family(wanted) {
            0 => std::mem::discriminant(self) == std::mem::discriminant(wanted),
            f => family(self) == f,
        }
    }

    /// "Can't be blocked", "must attack": given by an effect that states a fact, it is
    /// no ability of the creature's (the Muraganda Petroglyphs ruling).
    pub fn states_a_fact(&self) -> bool {
        use Keyword as K;
        matches!(
            self,
            K::Unblockable
                | K::CantBeBlockedBy(_)
                | K::CantBeBlockedExceptBy(_)
                | K::CantBeBlockedByMoreThanOne
                | K::CantBeBlockedExceptByN(_)
                | K::CantBeBlockedByPowerLess
                | K::CantBeBlockedByPowerAtMost(_)
                | K::CantBeBlockedByPowerAtLeast(_)
                | K::CantBeBlockedByCreatureType(_)
                | K::CantBlock
                | K::CantAttack
                | K::CantAttackPlayer(_)
                | K::CantBeSacrificed
                | K::MustAttack
                | K::MustBlock
                | K::MustBeBlocked
                | K::AllMustBlock
                | K::DealsNoCombatDamage
                | K::DealsNoDamage
                | K::AssignsCombatDamageByToughness
                | K::AssignsDamageAsThoughUnblocked
                | K::AttacksAsThoughNoDefender
                | K::AttacksAsThoughHaste
        )
    }

    /// Any protection variant (CR 702.16).
    pub fn is_protection(&self) -> bool {
        self.answers_listed(&Keyword::ProtectionFromEverything)
    }

    /// Partner or "partner with" (CR 702.124) — not the other partner
    /// variants (Akroma, Vision of Ixidor's ruling).
    pub fn is_partner(&self) -> bool {
        matches!(self, Keyword::Partner | Keyword::PartnerWith(_))
    }

    /// Any hexproof variant (CR 702.11).
    pub fn is_hexproof(&self) -> bool {
        self.answers_listed(&Keyword::Hexproof)
    }

    /// CR 702.124 — a keyword that only matters while building a Commander
    /// deck (Partner and its kin). It gives the card no in-game ability, so a
    /// heuristic that counts keywords as power should skip it.
    pub fn is_deck_construction(&self) -> bool {
        matches!(
            self,
            Keyword::Partner
                | Keyword::PartnerWith(_)
                | Keyword::PartnerLabel(_)
                | Keyword::AlsoCommander(_)
                | Keyword::ChooseABackground
                | Keyword::DoctorsCompanion
        )
    }
}

/// CR 702.24 — the maintenance cost paid (once per age counter) to keep a
/// permanent with cumulative upkeep. Mana (Mystic Remora), life (Glacial
/// Chasm), or sacrificing a matching permanent (Phyrexian Soulgorger).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CumulativeUpkeepCost {
    Mana(crate::mana::ManaCost),
    Life(u32),
    /// "Cumulative upkeep—Pay {B} and 1 life" (Infernal Darkness): both, or
    /// neither, per age counter.
    ManaAndLife(crate::mana::ManaCost, u32),
    Sacrifice(std::sync::Arc<SelectionRequirement>),
    /// "Cumulative upkeep—Flip a coin." Always payable; each flip fires the
    /// controller's win/lose-a-flip triggers (Karplusan Minotaur).
    FlipCoin,
    /// "Cumulative upkeep—Put a -1/-1 counter on this creature" (Aboroth).
    /// Always payable; the counters land on the permanent itself.
    PutCounterOnSelf(CounterType),
    /// "Cumulative upkeep—Draw a card" (Psychic Vortex). Always payable.
    Draw(u32),
    /// "Cumulative upkeep—Discard a card" (Vexing Sphinx): N cards per age counter.
    Discard(u32),
    /// "Cumulative upkeep—Exile the top card of your library" (Thought Lash):
    /// `n` cards per age counter. Unpayable with fewer in the library.
    ExileTop(u32),
    /// "Cumulative upkeep—Put two cards from a single graveyard on the
    /// bottom of their owner's library" (Jötun Grunt): `n` cards from one
    /// graveyard per age counter.
    GraveyardCardsToBottom(u32),
    /// "Cumulative upkeep—Put a +1/+1 counter on a creature an opponent
    /// controls" (Sheltering Ancient): one `kind` counter per age counter,
    /// each on a creature an opponent controls. Unpayable with none.
    PutCounterOnOpponentCreature(CounterType),
    /// "Cumulative upkeep—Add {R}" (Braid of Fire): one mana of the color per
    /// age counter. Always payable.
    AddMana(crate::mana::Color),
    /// "Cumulative upkeep—Have an opponent create a 1/1 red Survivor creature
    /// token" (Varchild's War-Riders): one token per age counter, all under
    /// one opponent's control. Payable while an opponent is alive.
    OpponentCreatesSurvivor,
    /// "Cumulative upkeep—An opponent gains N life" (Wall of Shards): N life
    /// per age counter, to one opponent. Payable while an opponent is alive.
    OpponentGainsLife(u32),
    /// "Cumulative upkeep—Gain control of a land you don't control" (Herald
    /// of Leshrac): one land per age counter, kept for good (CR 702.24a).
    /// Unpayable unless that many lands are someone else's.
    GainControlOfLand,
}

impl CumulativeUpkeepCost {
    /// Short human-readable cost phrase for tooltips/logs ("{2}", "Pay 1
    /// life", "Sacrifice").
    pub fn summary(&self) -> String {
        match self {
            CumulativeUpkeepCost::Mana(c) => c.summary(),
            CumulativeUpkeepCost::Life(n) => format!("Pay {n} life"),
            CumulativeUpkeepCost::ManaAndLife(c, n) => format!("{} and {n} life", c.summary()),
            CumulativeUpkeepCost::Sacrifice(_) => "Sacrifice".into(),
            CumulativeUpkeepCost::FlipCoin => "Flip a coin".into(),
            CumulativeUpkeepCost::PutCounterOnSelf(k) => format!("Put a {k:?} counter on this"),
            CumulativeUpkeepCost::Draw(n) => format!("Draw {n} card(s)"),
            CumulativeUpkeepCost::Discard(n) => format!("Discard {n} card(s)"),
            CumulativeUpkeepCost::ExileTop(n) => format!("Exile the top {n} card(s) of your library"),
            CumulativeUpkeepCost::OpponentCreatesSurvivor => "Have an opponent create a 1/1 red Survivor".into(),
            CumulativeUpkeepCost::OpponentGainsLife(n) => format!("An opponent gains {n} life"),
            CumulativeUpkeepCost::GainControlOfLand => "Gain control of a land you don't control".into(),
            CumulativeUpkeepCost::AddMana(c) => format!("Add one {c:?} mana"),
            CumulativeUpkeepCost::PutCounterOnOpponentCreature(k) => {
                format!("Put a {k:?} counter on a creature an opponent controls")
            }
            CumulativeUpkeepCost::GraveyardCardsToBottom(n) => {
                format!("Put {n} cards from a single graveyard on the bottom of their owner's library")
            }
        }
    }
}

/// CR 702.87 — one "LEVEL N-M / P/T / abilities" band of a leveler card.
/// While the creature's level-counter count falls in `[min, max]` (`max`
/// `None` = open-ended "N+"), the band's P/T replaces the printed base
/// (layer 7a CDA) and its keywords are granted (layer 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelBand {
    pub min: u32,
    pub max: Option<u32>,
    pub power: i32,
    pub toughness: i32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
}

/// CR 722.2 — one `{N+}[abilities][P/T]` striation of a station card.
/// While the permanent has `min` or more charge counters, it gains
/// `keywords` (layer 6); if `pt` is `Some`, it also becomes a creature with
/// that base power/toughness in addition to its other types (CR 722.2b,
/// layers 4 + 7a).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationBand {
    pub min: u32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
    #[serde(default)]
    pub pt: Option<(i32, i32)>,
    /// CR 722.2a — static abilities active only while the threshold is met
    /// (e.g. Lumen-Class Frigate's `{2+}: other creatures you control get
    /// +1/+1`). Converted to layer effects in `gather_continuous_effects`.
    #[serde(default)]
    pub statics: Vec<crate::effect::StaticEffect>,
    /// CR 722.2a — triggered abilities active only while the threshold is met
    /// (e.g. Synthesizer Labship's `{2+}` combat-damage trigger). Surfaced
    /// off the source via `statics_granted_triggers_for` when charges ≥ `min`.
    #[serde(default)]
    pub triggers: Vec<TriggeredAbility>,
    /// CR 722.2a — activated abilities active only while the threshold is met
    /// (e.g. a Planet's `12+ | {cost}: …` band). Surfaced off the source via
    /// `granted_abilities_for` (appended after printed + instance-granted) when
    /// charges ≥ `min`, so the activation index path treats them as grants.
    #[serde(default)]
    pub activated: Vec<crate::effect::ActivatedAbility>,
}

/// Composable filter for valid targets of a spell or ability.
/// `Default` is the match-anything `Any`.
/// A per-player quantity two players can be compared on
/// (`SelectionRequirement::OpponentTallyDiffers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerTally {
    Life,
    CardsInHand,
    CreaturesControlled,
    LandsControlled,
    NonbasicLandsControlled,
    CreatureCardsInGraveyard,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SelectionRequirement {
    #[default]
    Any,
    Player,
    /// A player who is an opponent of the effect's controller ("target
    /// opponent").
    OpponentPlayer,
    /// The effect's controller, as a player target ("targets you" —
    /// Reparations). The self-side mirror of `OpponentPlayer`; teammates
    /// don't match.
    YouPlayer,
    /// The owner of the effect's source, as a player target — "target player
    /// other than this artifact's owner" is `Player.and(Not(SourceOwnerPlayer))`
    /// (Crown of Doom).
    SourceOwnerPlayer,
    /// The player bound as the firing event's subject or actor
    /// (`GameState.trigger_event_player_scratch`), as a player target — "target
    /// player other than its controller" on a "whenever a token enters"
    /// trigger is `Player.and(Not(TriggerPlayer))` (Lucy MacLean).
    TriggerPlayer,
    /// "Target opponent who has/controls at least `by` more (or `fewer`)
    /// `what` than you do" — the EXO Keeper and Oath cycles' catch-up
    /// restriction, checked as the target is chosen.
    OpponentTallyDiffers { what: PlayerTally, by: u32, fewer: bool },
    Creature,
    Artifact,
    Enchantment,
    Planeswalker,
    Permanent,
    /// A *card* whose type line includes a permanent type (creature / land /
    /// artifact / enchantment / planeswalker / battle). Unlike `Permanent`
    /// (always-true on the battlefield), this discriminates in zones that
    /// also hold instants/sorceries — graveyard/exile/milled picks.
    PermanentCard,
    Land,
    Nonland,
    Noncreature,
    Tapped,
    /// `Tapped`, read only as the spell's target is chosen: "you can't choose
    /// an untapped creature as this spell's target as you cast it" (CR
    /// 601.2c — Enthralling Hold, Dream Leash). `aura_enchant_filter` drops it,
    /// so the enchant filter (CR 704.5m) doesn't shed the Aura once it untaps.
    TappedAsCastTarget,
    Untapped,
    /// Not attached to anything (an Equipment or Aura with no host).
    Unattached,
    /// CR 303.4 — attached to the evaluating player (Witchbane Orb's "Curses
    /// attached to you").
    AttachedToYou,
    /// CR 120.x — the permanent has been dealt damage this turn (Initiate of
    /// Blood // Goka's "target creature that was dealt damage this turn").
    DealtDamageThisTurn,
    /// "It was dealt noncombat damage this turn" (Grisly Sigil).
    DealtNoncombatDamageThisTurn,
    /// The permanent was dealt damage *by the evaluating source* this turn
    /// (Bushi Tenderfoot's "a creature dealt damage by this creature this
    /// turn"). Reads the dying object's LKI snapshot.
    DamagedBySourceThisTurn,
    /// The inverse of `DamagedBySourceThisTurn` — the permanent dealt damage
    /// *to* the evaluating source this turn (Brine Hag). Reads the source's
    /// `damaged_by_this_turn`, off its death LKI when it has already left.
    DealtDamageToSourceThisTurn,
    /// The *player* target was dealt damage by the evaluating source this turn
    /// (Wicked Akuba's "target player dealt damage by this creature this turn").
    PlayerDamagedBySourceThisTurn,
    /// The same, by combat damage alone (Hope of Ghirapur).
    PlayerCombatDamagedBySourceThisTurn,
    /// The *player* target was dealt damage by the evaluating source at any
    /// time this game (Diseased Vermin's "previously dealt damage by it").
    PlayerDamagedBySourceThisGame,
    /// The permanent's controller was dealt combat damage by the evaluating
    /// source this turn, whoever controlled the permanent then (Steel
    /// Hellkite's ruling). Reads `creatures_that_combat_damaged_me_this_turn`.
    ControllerCombatDamagedBySourceThisTurn,
    HasColor(Color),
    HasKeyword(Keyword),
    /// Has Toxic N for any N (CR 702.180). The parameter-agnostic sibling of
    /// `HasKeyword(Toxic(n))` — matches "a creature you control with toxic"
    /// regardless of the toxic value (Slaughter Singer, Skrelv's Hive).
    HasToxic,
    /// Has cumulative upkeep of any cost (CR 702.24) — Balduvian Shaman's
    /// "that doesn't have cumulative upkeep".
    HasCumulativeUpkeep,
    /// Has Modular N for any N (CR 702.43) — "each creature you control with
    /// modular" (Arcbound Overseer).
    HasModular,
    /// Has protection of any kind (CR 702.16) — Akroma, Vision of Ixidor's
    /// "+1/+1 if it has … protection".
    HasProtection,
    /// Hexproof, "from [quality]" included (CR 702.11d).
    HasHexproof,
    /// Has partner or "partner with" (CR 702.124) — the same card's "and
    /// partner".
    HasPartner,
    /// CR 702.62b — a suspended card: has suspend and a time counter (only
    /// true in exile — Rose Tyler, Clockspinning).
    IsSuspended,
    /// CR 702.140 — the card has a mutate cost (Pollywog Symbiote's
    /// "creature spell you cast … if it has mutate").
    HasMutate,
    /// The card has any cycling ability (Cycling / CyclingLife /
    /// Landcycling — CR 702.29). Zenith Flare's graveyard count.
    HasCyclingAbility,
    /// Has affinity for anything (Sojourner's Enforcermite).
    HasAffinity,
    /// Has shared its feelings (The Sad Creaturez): the harnessed mark.
    IsHarnessed,
    /// One creature of two cards: a host with its augment, or two mashed together (Grusilda).
    IsCombined,
    /// CR 702.33 — the card has a kicker ability (any kicker, a "kicker and/or"
    /// pair, or a non-mana kicker cost). Murasa Sproutling's return.
    HasKickerAbility,
    /// Has an activated ability — printed, a loyalty ability, or a keyword
    /// that is one (equip, crew, reconfigure, cycling): The Enigma Jewel's
    /// "four or more nonlands with activated abilities".
    HasActivatedAbility,
    /// Prints an activated ability with {T} in its cost (Magewright's Stone's
    /// "creature that has an activated ability with {T} in its cost").
    HasTapAbility,
    /// Prints an embalm (CR 702.128) or eternalize (CR 702.129) ability —
    /// Vizier of the Anointed's "creature card with eternalize or embalm".
    HasEmbalmOrEternalize,
    /// Has a Morph / Megamorph / Disguise ability (Backslide).
    HasMorphAbility,
    /// CR 702.173 — has freerunning, printed ("a card with freerunning" —
    /// Jacob Frye).
    HasFreerunning,
    /// "…with no abilities" (Rise from the Wreck): no keywords,
    /// static, triggered or activated abilities.
    HasNoAbilities,
    /// The card has Disturb (CR 702.146), regardless of its cost (Shipwreck
    /// Sifters' "Spirit card or a card with disturb" discard payoff).
    HasDisturb,
    /// The card has unearth (CR 702.84) — Meticulous Excavation's "if it has
    /// unearth". Read off the printed `shortcut::unearth` ability.
    HasUnearth,
    /// CR 702.84 — the permanent was unearthed (as it was, once it has left): Malfegor Avatar.
    WasUnearthed,
    /// "Is damaged": has damage marked on it now (Case of the Market Melee).
    HasMarkedDamage,
    /// Has hybrid mana in its mana cost (CR 107.4e — Providence of Night).
    HasHybridManaInCost,
    /// CR 702.177 — has an exhaust ability (Sala, Deck Boss).
    HasExhaustAbility,
    /// A card its owner drew this turn, while a card watches (`game/hand_watch.rs`).
    DrawnThisTurn,
    /// A card put into a hand this turn, while a card watches.
    PutIntoHandThisTurn,
    /// Shares a name with a permanent that dealt damage to you last turn
    /// (Herald of Vengeance).
    NamedLikeLastTurnsDamagerOfYou,
    /// A card exiled from your graveyard this turn (Soovril).
    ExiledFromYourGraveyardThisTurn,
    /// The card has flashback (CR 702.34) in any of its cost shapes
    /// (Flashback / FlashbackTap). Tombfire's graveyard sweep.
    HasFlashback,
    /// The card has madness (CR 702.35), printed or granted (Anje
    /// Falkenrath's "if it has madness").
    HasMadness,
    /// The card has warp (Blade of the Swarm's "exiled card with warp").
    HasWarp,
    /// A permanent that was cast from its owner's hand on its way to the
    /// battlefield (Chainer's "if you didn't cast it from your hand").
    /// False for anything that entered without being cast.
    WasCastFromHand,
    /// The library-top sibling: a permanent cast from the top of its owner's
    /// library on its way to the battlefield (Mikey & Don's extra counter).
    WasCastFromLibrary,
    /// A permanent that entered the battlefield directly from a library
    /// (`CardInstance::entered_from_library`) — Fblthp, the Lost.
    EnteredFromLibrary,
    /// The graveyard sibling: a permanent cast from a graveyard on its way to
    /// the battlefield (Rocket-Powered Goblin Glider's mayhem attach).
    WasCastFromGraveyard,
    /// The exile sibling: a permanent cast from exile on its way to the
    /// battlefield (Extraordinary Journey's "or was cast from exile").
    WasCastFromExile,
    /// A permanent whose current battlefield entry was its own spell
    /// resolving, cast from any zone — the command zone included
    /// (`CardInstance::entered_by_cast`; The Tarrasque's "as long as it was
    /// cast").
    EnteredByCast,
    /// A spell cast as a creature's prepare spell (SOS prepare): its
    /// definition is the very `prepare_spell` a permanent carries, shared
    /// into the copy by `cast_prepare_spell` (Codie, Ravenous Codex).
    IsPreparedSpell,
    /// The card shares a card type with a card exiled by the evaluating
    /// source (`exiled_with == source`) — Holistic Wisdom's return gate.
    SharesCardTypeWithExiledBySource,
    PowerAtMost(i32),
    /// Power no greater than the *source's* current power (Old Man of the Sea's
    /// "creature with power less than or equal to this creature's power").
    PowerAtMostSourcePower,
    ToughnessAtMost(i32),
    /// "Toughness X or less, where X is the number of [filter] you control"
    /// (Scourge of Fleets' Islands). The count is taken from the evaluating
    /// player's battlefield.
    ToughnessAtMostYourCount(std::sync::Arc<SelectionRequirement>),
    /// "Toughness less than or equal to the number of cards in your graveyard"
    /// (Ghastly Demise). Counted from the evaluating player's graveyard.
    ToughnessAtMostGraveyardCount,
    /// "Power less than the number of cards in your graveyard" (Temporary
    /// Insanity). Counted from the evaluating player's graveyard.
    PowerLessThanYourGraveyardCount,
    /// "Power X or less, where X is the number of [filter] you control"
    /// (Vedalken Shackles' Islands) — the power-side mirror of
    /// `ToughnessAtMostYourCount`.
    PowerAtMostYourCount(std::sync::Arc<SelectionRequirement>),
    /// "Power less than or equal to the number of creature cards in its
    /// controller's graveyard" (Neural Network).
    PowerAtMostItsControllersBuriedCreatures,
    /// "…with power less than or equal to the number of [kind] counters on
    /// this" (Legacy's Allure). Reads the *source's* counters, not the
    /// candidate's.
    PowerAtMostSourceCounters(CounterType),
    WithCounter(CounterType),
    /// "…that you've put one or more +1/+1 counters on this turn" (Kid Loki,
    /// Beast): "you" placed one, read off the dispatched `CounterAdded`
    /// (`TurnRegistries::p1p1_put_this_turn`). A layer leaf, as above.
    YouPutPlusOneCounterOnThisTurn,
    /// "…that you've put a counter on this turn" — any kind, any permanent
    /// (La Forge, Thoughtful as Ever; `TurnRegistries::counter_put_this_turn`).
    /// A layer leaf, as above.
    YouPutCounterOnThisTurn,
    /// "…with N or more [kind] counters on it" (Bomb Squad's fuse check).
    WithCounterAtLeast(CounterType, u32),
    /// "… with fewer than X [kind] counters on it" (Figure of Destiny Avatar). Fixed by `resolve_x`.
    WithFewerCountersThanX(CounterType),
    /// True when the candidate has at least one counter of any kind on it —
    /// "a creature with a counter on it" (Delta Bloodflies, Stalwart
    /// Successor). The any-kind complement of `WithCounter`.
    WithAnyCounter,
    /// True when the candidate has no counters of any kind on it (CR 122).
    /// Powers "target creature with no counters on it" (Heartless Act mode 0).
    HasNoCounters,
    /// CR 702.143 — a card with foretell (Niko Defies Destiny's "return target
    /// card with foretell from your graveyard").
    HasForetell,
    /// CR 702.143 — a card foretold this turn (face down in exile): Dream
    /// Devourer's "whenever you foretell a card", read off the exile event.
    ForetoldThisTurn,
    /// A creature whose printed power or toughness is `n` — "creature you
    /// control with base power or toughness 1" (Sword of the Squeak). Reads
    /// the definition, which is the token's for a token.
    BasePowerOrToughnessIs(i32),
    /// A creature whose printed power or toughness is `n` or less — "each
    /// with base power or toughness 1 or less" (Angelic Aberration).
    BasePowerOrToughnessAtMost(i32),
    /// A creature whose printed power is `n` — "creatures you control with
    /// base power 1" (Zinnia, Rapid Augmenter). Same definition read as
    /// `BasePowerOrToughnessIs`.
    BasePowerIs(i32),
    /// A creature whose printed (base) power and toughness are exactly
    /// these — Bess, Soul Nourisher's "base power and toughness 1/1".
    BasePowerToughnessIs(i32, i32),
    /// The object is in exile because an until-end-of-turn "if it would die,
    /// exile it instead" replacement moved it there this turn
    /// (`dies_to_exile_eot` — Cosmic Intervention's end-step return).
    ExiledInsteadOfDyingThisTurn,
    /// True when the candidate's name differs from every card moved so far
    /// in the current resolution — "with different names" multi-search
    /// clauses (Saheeli Rai's -7).
    NameDiffersFromLastMoved,
    ControlledByYou,
    ControlledByOpponent,
    /// Controlled by the active player (Maddening Imp's attack compulsion).
    ControlledByActivePlayer,
    /// The object is controlled by the player bound as the firing event's
    /// subject — "target creature *that player* controls" on a triggered
    /// ability (Satyr Firedancer). Reads
    /// `GameState.trigger_event_player_scratch`; false outside a trigger.
    ControlledByTriggerPlayer,
    /// CR 506.2 / 508.1a — controlled by the player the source is attacking (or
    /// that planeswalker's controller); for an Aura/Equipment, the player its
    /// host is attacking. "Target creature defending player controls" (provoke,
    /// Cyclops Gladiator). Same as `ControlledByOpponent` in a duel. False
    /// outside combat or when the source isn't attacking.
    ControlledByDefendingPlayer,
    /// CR 506.2 — controlled by the defending player of the *trigger subject*
    /// ("whenever a creature you control attacks, tap target creature
    /// defending player controls": Elite Scaleguard, Nazahn). Read through
    /// the stamped `trigger_subject`, else as `ControlledByDefendingPlayer`.
    ControlledByTriggerSubjectsDefender,
    /// Controlled by one fixed seat (a spell by its caster) — the filter of a
    /// resolved "protection from that player" grant.
    ControlledBySeat(u8),
    /// This very object, bound as an effect resolves ("creatures other than
    /// target creature" outlives the target slot). Never printed.
    IsObject(CardId),
    /// Controlled by "the opponent to your left" (Barroom Brawl) — the nearest
    /// living opponent clockwise of the evaluating player (CR 101.4 seats).
    ControlledByOpponentToYourLeft,
    /// Controlled by the player the effect's source chose as it entered
    /// (`chosen_player`) — a spell by its caster. Emissary of Grudges: "if
    /// it's controlled by the chosen player".
    ControlledByChosenPlayerOfSource,
    /// CR 108.3 — the object's owner is you (regardless of who controls it).
    /// Gruul Charm's "gain control of all permanents you own".
    OwnedByYou,
    /// CR 506.2 — owned by the player being attacked by the effect's source
    /// (or, for an Aura/Equipment source, by its host). "Target creature card
    /// from defending player's graveyard" — Chorale of the Void. False outside
    /// combat or when the source isn't attacking.
    OwnedByDefendingPlayer,
    HasSupertype(Supertype),
    HasCreatureType(CreatureType),
    /// CR 700.12 — the object is an **outlaw**: a creature that is an Assassin,
    /// Mercenary, Pirate, Rogue, or Warlock. Convenience filter for the
    /// five outlaw creature types (Vial Smasher, Rakish Crew, Hellspur Brute).
    IsOutlaw,
    HasLandType(LandType),
    /// The object's *controller* controls a land of this type ("target
    /// attacking or blocking creature whose controller controls an Island" —
    /// Dwarven Sea Clan). A card in a hidden zone falls back to its owner.
    ControllerControlsLandType(LandType),
    HasArtifactSubtype(ArtifactSubtype),
    HasEnchantmentSubtype(EnchantmentSubtype),
    HasPlaneswalkerType(PlaneswalkerSubtype),
    /// Spell subtype on an instant/sorcery (Arcane — Kamigawa spiritcraft
    /// triggers gate on `Spirit creature OR Arcane`).
    HasSpellSubtype(SpellSubtype),
    PowerAtLeast(i32),
    ToughnessAtLeast(i32),
    /// Creature whose toughness is strictly greater than its power (Catapult
    /// Fodder's "creatures that each have toughness greater than their power").
    /// Battlefield-only; false for non-creatures.
    ToughnessGreaterThanPower,
    /// Creature whose power and toughness aren't equal (Gilt-Leaf Winnower).
    /// Battlefield-only; false for non-creatures.
    PowerToughnessUnequal,
    /// CR 123.4 — has a sticker of one of these kinds on it.
    HasSticker(crate::sticker::StickerKinds),
    /// Has the source's power and/or its toughness (Unhinged Beast Hunt's
    /// ability sticker).
    PowerOrToughnessOfSource,
    /// Has at least this many creature types.
    CreatureTypesAtLeast(u8),
    /// Candidate's current power exceeds its printed base power — i.e. it has
    /// been pumped (counters / bonuses). Kutzil, Malamet Exemplar; Sovereign
    /// Okinec Ahau. Battlefield-only; false for non-creatures.
    PowerGreaterThanBasePower,
    /// Candidate's current power differs from its printed base power (Jason
    /// Bright's "if its power was different from its base power", read on
    /// a dying creature's last-known information).
    PowerDifferentFromBasePower,
    /// Candidate's power + toughness (layer-computed) is at most `n`. Used
    /// by Cut Down ("destroy target creature with total power and toughness
    /// 5 or less"). Battlefield-only; false for non-creatures.
    PowerPlusToughnessAtMost(i32),
    /// The candidate's power is strictly less than the source's, both read at
    /// evaluation time — Mentor's "target attacking creature with lesser
    /// power". Battlefield-only; false when the source is missing or either
    /// side isn't a creature.
    PowerLessThanSource,
    /// Toughness less than the source's — read off the card in any zone
    /// (printed plus counters) against the source permanent's live toughness
    /// (Thunderkin Awakener's "Elemental creature card … with toughness less
    /// than this creature's toughness").
    ToughnessLessThanSource,
    /// True when the candidate creature has strictly greater power than the
    /// source permanent (both read at evaluation time). Mirror of
    /// `PowerLessThanSource`; powers Training (CR 702.149 — "if it's
    /// attacking with another creature with greater power"). Battlefield-only.
    PowerGreaterThanSource,
    /// The candidate has greater power or greater toughness than the source,
    /// both read at evaluation time — Evolve (CR 702.100). Battlefield-only;
    /// false when the source is missing or either side isn't a creature.
    GreaterPowerOrToughnessThanSource,
    IsToken,
    NotToken,
    /// The object has a mana ability (CR 605.1a) among its printed activated
    /// abilities — "artifacts without mana abilities" is its negation
    /// (Midnight Arsonist).
    HasManaAbility,
    /// CR 702.185 — the permanent was cast for its warp cost (its `warped` flag
    /// is set). Backs Full Bore's "if it was cast for its warp cost" rider.
    Warped,
    /// The exiled card is there because it was warped (CR 702.185a), and may be cast on a later turn (Frie, Displaced in Time).
    ExiledByWarp,
    /// The spell was cast bargained (CR 702.166; Dan, Shrewd Trader).
    Bargained,
    /// The permanent's mana value ties the lowest among all nonland permanents
    /// on the battlefield (Culling Scales' "with the lowest mana value").
    LowestManaValueAmongNonland,
    /// Has the same name as the card exiled with the ability's source
    /// (Extraplanar Lens' imprint).
    SameNameAsExiledWithSource,
    /// CR 107.4f — the card's mana cost contains at least one Phyrexian mana
    /// symbol ("a spell with {H} in its mana cost" — Rage Extractor).
    HasPhyrexianManaInCost,
    /// The candidate shares a name with some permanent on the battlefield
    /// (Mitotic Manipulation). A permanent matches itself.
    SameNameAsAPermanent,
    /// Shares a name with another creature the evaluating player controls,
    /// the ability's source excluded (Pattern Matcher's search).
    SameNameAsACreatureYouControl,
    /// Shares a name with a nontoken permanent on the battlefield (Bazaar of
    /// Wonders). A permanent matches itself.
    SameNameAsANontokenPermanent,
    /// Shares a name with a card in any graveyard (Bazaar of Wonders).
    SameNameAsAGraveyardCard,
    /// Shares a name with a card in the evaluating player's graveyard (Frostpyre Arcanist's search).
    SameNameAsACardInYourGraveyard,
    /// Another card in its owner's hand has its name (Hint of Insanity).
    SharesNameWithAnotherHandCard,
    /// Was sacrificed this turn (Urza's Miter's "if it wasn't sacrificed").
    SacrificedThisTurn,
    /// The candidate shares a name with the effect's first target (Pack Hunt).
    SameNameAsTarget,
    /// Shares a colour with the card exiled with the ability's source
    /// (Mourner's Shield's imprint).
    SharesColorWithExiledBySource,
    /// Shares a colour with the permanent the ability's source is attached to
    /// (Konda's Banner). False when the source is unattached.
    SharesColorWithAttachedHost,
    /// Shares a creature type with the permanent the ability's source is
    /// attached to (Konda's Banner). Changeling hosts share with everything.
    SharesCreatureTypeWithAttachedHost,
    /// Shares a colour with any permanent the evaluating player controls —
    /// Empty-Shrine Kannushi's "protection from the colors of permanents you
    /// control".
    SharesColorWithPermanentYouControl,
    /// Shares a color with a permanent the evaluating player controls that
    /// matches the inner filter (Ringsight: "a legendary creature you
    /// control"). A colorless candidate shares nothing.
    SharesColorWithYourPermanentMatching(std::sync::Arc<SelectionRequirement>),
    /// Shares a creature type with a creature the evaluating player controls
    /// (Descendants' Path's revealed card). Changelings on either side share
    /// with everything; a creature's layer-4 types count.
    SharesCreatureTypeWithCreatureYouControl,
    /// Shares a creature type with a creature card in the evaluating player's
    /// graveyard (Volo, Guide to Monsters). Changelings on either side share
    /// with everything; the card itself never counts.
    SharesCreatureTypeWithCreatureCardInYourGraveyard,
    /// Shares a colour with the permanent sacrificed to pay this spell's
    /// additional cost (Mind Extraction). False with nothing sacrificed.
    SharesColorWithSacrificed,
    /// "A creature card that's exactly that many colors plus `n`" — the
    /// card's printed colour count against the sacrificed permanent's
    /// (Evolving Door). Off-battlefield card walk only; elsewhere, false.
    ColorCountEqualsSacrificedPlus(u32),
    /// Shares a creature type with *every* permanent tapped to pay the
    /// resolving ability's `tap_n_filter` cost (Cryptic Gateway). Vacuously
    /// false when nothing was tapped this way.
    SharesCreatureTypeWithTapped,
    /// Shares a creature type with the permanent sacrificed to pay this
    /// spell's additional cost (Endemic Plague). Changelings match.
    SharesCreatureTypeWithSacrificed,
    /// Shares a land type with the card this resolution last moved — the
    /// earlier pick of a two-step search (Myriad Landscape's "two basic land
    /// cards that share a land type"). True when nothing has moved yet.
    SharesLandTypeWithLastMoved,
    /// Shares a creature type with the first card `Selector::LastMoved`
    /// names (Resplendent Marshal's "the exiled card"); changelings share
    /// every type (CR 702.73a). Matches nothing when nothing moved.
    SharesCreatureTypeWithLastMoved,
    /// Shares a creature type with the ability's source, read from last-known
    /// information if it has left (Heirloom Blade). Changelings match
    /// everything. A library walk concretizes it via
    /// [`resolve_source_creature_types`](Self::resolve_source_creature_types);
    /// the source-less card walker reads it as false.
    SharesCreatureTypeWithSource,
    /// Shares a colour with the ability's source — its live colours, else its
    /// last-known ones (Kasmina's −8 on whichever planeswalker activates it).
    /// Concretized by [`resolve_source_colors`](Self::resolve_source_colors).
    SharesColorWithSource,
    /// Is of a creature type chosen by an `EachPlayerChoosesCreatureTypeThen`
    /// resolution (Harsh Mercy, Patriarch's Bidding). Changelings match.
    IsTypeChosenThisWay,
    /// Shares a colour with the mana spent on this activation's cost
    /// (Protective Sphere). Concretized to an `Or` chain of `HasColor` at
    /// resolution; colourless mana matches nothing.
    SharesColorWithManaSpent,
    /// CR 601.2c — cross-slot filter: controlled by the same player as the
    /// target already chosen for slot `.0` ("two target creatures controlled
    /// by the same player" — Barrin's Spite). Vacuously true while that slot
    /// is unchosen, so it never blocks the first pick.
    SameControllerAsTargetSlot(u8),
    /// The positive mirror: controlled by a different player than slot `.0`'s
    /// target ("two target creatures controlled by different players" —
    /// Modify Memory). Vacuously true while that slot is unchosen, so a
    /// resolution-time read without the cast's slots never filters it out
    /// (a `Not(SameControllerAsTargetSlot)` there read false).
    DifferentControllerFromTargetSlot(u8),
    /// CR 601.2c — the printed "another" between two target slots: not the
    /// object chosen for slot `.0` ("target creature fights another target
    /// creature"). Without it a creature fought itself and Cone of Flame dealt
    /// 1+2+3 to one permanent. Vacuously true while that slot is unchosen; read
    /// like `SameControllerAsTargetSlot`, from
    /// `GameState::target_slots_scratch`.
    OtherThanTargetSlot(u8),
    /// CR 601.2c — cross-slot filter: the same toughness as the creature
    /// already chosen for slot `.0` ("any number of target creatures with
    /// equal toughness" — V.A.T.S.). Vacuously true while that slot is
    /// unchosen; read like `SameControllerAsTargetSlot`.
    SameToughnessAsTargetSlot(u8),
    /// CR 601.2c — the candidate's mana value is at most slot N's ("target
    /// nonland permanent an opponent controls with equal or lesser mana
    /// value", Puca's Mischief). Vacuously true while slot N is unchosen;
    /// read like `SameToughnessAsTargetSlot`.
    ManaValueAtMostTargetSlot(u8),
    /// CR 601.2c — the candidate's power is at most slot N's ("target creature
    /// with power less than or equal to that creature's power an opponent
    /// controls", Spawnbroker). Vacuously true while slot N is unchosen.
    PowerAtMostTargetSlot(u8),
    /// CR 601.2c — the candidate is attached to slot N's permanent ("up to one
    /// target Equipment attached to that creature", Fiery Annihilation).
    /// Vacuously true while slot N is unchosen.
    AttachedToTargetSlot(u8),
    /// CR 601.2c — cross-slot filter: shares a creature type with the
    /// creature already chosen for slot `.0` ("two target creatures you
    /// control that share a creature type" — Secret Tunnel). Vacuously true
    /// while that slot is unchosen.
    SharesCreatureTypeWithTargetSlot(u8),
    /// "Two target creatures that share no creature types" (Rivals' Duel). Its
    /// own atom, not a `Not`: a slot atom read with no slots bound says yes.
    SharesNoCreatureTypeWithTargetSlot(u8),
    /// CR 601.2c — cross-slot filter: shares a card type with the object
    /// already chosen for slot `.0` ("two target permanents that share a
    /// permanent type" — Role Reversal). Vacuously true while unchosen.
    SharesCardTypeWithTargetSlot(u8),
    /// CR 601.2c — cross-slot filter: a name no other chosen target has
    /// ("up to six target creature cards with different names" — Behold the
    /// Sinister Six!). Read against every slot chosen so far.
    NameDiffersFromOtherTargets,
    /// CR 601.2c — cross-slot filter: a mana value no other chosen target has
    /// ("any number of target creature cards that each have a different mana
    /// value" — Agadeem's Awakening, Long Rest). Read like
    /// `NameDiffersFromOtherTargets`.
    ManaValueDiffersFromOtherTargets,
    /// CR 601.2c — "target cards from **a single graveyard**": in the same
    /// graveyard as the card already chosen for slot `.0`. Vacuously true
    /// while that slot is unchosen; read like `SameControllerAsTargetSlot`.
    SameGraveyardAsTargetSlot(u8),
    /// CR 601.2c — "target … card in **that player's** graveyard": in the
    /// graveyard of the player who controls slot `.0`'s permanent (Goblin
    /// Welder). Vacuously true while that slot is unchosen.
    InGraveyardOfTargetSlotController(u8),
    /// CR 601.2c / 102.3 — controlled by an opponent of slot `.0`'s player
    /// ("target player and any number of target attacking creatures **their
    /// opponents** control" — Portal Manipulator). Vacuously true while unchosen.
    ControlledByOpponentOfTargetSlot(u8),
    /// Controlled by a player slot `.0`'s creature dealt combat damage this turn (Glen Elendra).
    ControllerCombatDamagedByTargetSlot(u8),
    /// The permanent's mana value equals the evaluating player's unspent
    /// (floating) mana — Glissa Sunseeker.
    ManaValueEqualsYourUnspentMana,
    IsBasicLand,
    /// A player who attacked this turn (Fire and Brimstone). Only meaningful
    /// against a player target.
    PlayerAttackedThisTurn,
    /// A player who lost life this turn (Rix Maadi Guildmage's target).
    PlayerLostLifeThisTurn,
    /// "Target player with exactly seven poison counters" (Hidetsugu's Poison Rite).
    PlayerWithPoison(u32),
    /// A player who attacked the source's controller during that player's most
    /// recent turn (O-Kagachi, Vengeful Kami). Reads
    /// `Player::attacked_players_this_turn`, cleared as their next turn begins.
    PlayerAttackedYouLastTurn,
    /// The candidate is (one of) the colour the source permanent chose as it
    /// entered (`CardInstance.chosen_color` — Story Circle's Circle-of-
    /// Protection shield). False when the source never chose one.
    HasChosenColorOfSource,
    /// The candidate land has the basic land type the source permanent chose
    /// as it entered (`CardInstance.chosen_land_type` — Roots of Life). False
    /// when the source never chose one.
    HasChosenLandTypeOfSource,
    /// CR 702.113 — the card has an Awaken alternative cost (Halimar Tidecaller).
    HasAwaken,
    /// A land without the Basic supertype (CR 305.6) — Thalia, Heretic Cathar's
    /// "nonbasic lands … enter tapped" and nonbasic-land targeting.
    IsNonbasicLand,
    /// A permanent with a mana ability that could produce {C} (an
    /// `Effect::AddMana` whose payload adds colorless). "Land that … could
    /// produce {C}" — Break the Ice, Obsidian Charmaw.
    ProducesColorless,
    /// A snow permanent/card (CR 205.4g — the Snow supertype). Break the Ice.
    IsSnow,
    IsAttacking,
    /// An attacking creature whose defender is the evaluating player — "creatures
    /// attacking you" (CR 506.3: attacking *you*, not a planeswalker or battle
    /// of yours). In a pod, a creature attacking someone else is not one of
    /// them (Arachnogenesis).
    IsAttackingYou,
    /// `IsAttackingYou` or attacking a planeswalker the evaluating player
    /// controls — "a creature that's attacking you or a planeswalker you
    /// control" (Soul Snare). A creature attacking another seat is not one.
    IsAttackingYouOrYourPlaneswalker,
    /// An attacking creature whose defender is an opponent of the evaluating
    /// player or a planeswalker one controls — "creatures attacking your
    /// opponents and/or planeswalkers they control" (Roar of Resistance).
    /// Plain "attacking one of your opponents" is `IsAttackingOpponentPlayer`.
    IsAttackingAnOpponent,
    /// Attacking an opponent of the evaluating player — the player, not a
    /// planeswalker or battle ("whenever Kaalia attacks an opponent").
    IsAttackingOpponentPlayer,
    /// Attacking a battle — "whenever this creature attacks a battle"
    /// (War-Trained Slasher).
    IsAttackingBattle,
    /// An attacking creature whose defender is the player stamped on the
    /// evaluating source's `chosen_player` — "creatures attacking the last
    /// chosen player" (Triarch Stalker). False without a source.
    IsAttackingChosenPlayerOfSource,
    /// An attacking creature attacking the same player, planeswalker or
    /// battle as the source — "another target creature attacking the same
    /// player or planeswalker" (Kitesail Skirmisher; `game/same_defender.rs`).
    /// False when either isn't attacking or there's no source.
    IsAttackingSameAsSource,
    /// An attacking creature whose defender is the player the firing event
    /// named — "target creature that's attacking that player" on a
    /// `YouAttackedPlayer` trigger (Echoing Assault). False outside a trigger.
    IsAttackingTriggerPlayer,
    /// An attacking creature that hasn't been blocked (CR 509.1h). Reads live
    /// combat state — Sneak's "return an unblocked creature you control".
    IsUnblocked,
    /// An attacking creature that has become blocked (CR 509.1h). Reads live
    /// combat state — Smite's "destroy target blocked creature".
    IsBlocked,
    IsBlocking,
    /// CR 509 — the permanent is blocking the evaluating source, or is
    /// blocked by it (Sentinel's "target creature blocking or blocked by
    /// this creature"). Reads `block_map` both ways.
    BlockingOrBlockedBySource,
    /// "… that's blocking a creature you control" (Sisters of Stone Death Avatar).
    BlockingYourCreature,
    /// CR 509 — the permanent is blocking the creature the source Equipment
    /// or Aura is attached to ("target creature that's blocking equipped
    /// creature" — Plasma Caster). Reads `block_map`.
    BlockingHostOfSource,
    /// `BlockingHostOfSource` both ways — blocking the source's host or
    /// blocked by it (Sting, the Glinting Dagger's "blocking or blocked by a
    /// Goblin or Orc").
    BlockingOrBlockedByHostOfSource,
    /// "Creatures blocked by [source] this turn" — reads the game-level
    /// `blocks_declared_this_turn` pair log, so it still answers after combat
    /// has been torn down (Wall of Nets' end-of-combat exile).
    BlockedBySourceThisTurn,
    /// "Target creature [source] is blocking" — live while the source is on
    /// the battlefield, else (CR 608.2b reads a sacrificed source by last
    /// known information) the blocks it declared, while combat lasts. Tinder
    /// Wall's "{R}, Sacrifice: 2 damage to target creature it's blocking".
    BlockedBySourceNowOrAsItLeft,
    /// The mirror: "creatures that blocked [source] this combat". Reads
    /// `GameState.blocks_declared_this_turn`, not the candidate's own field,
    /// so it still answers after `resolve_combat` has dropped `block_map` —
    /// which is where every "whenever this becomes blocked … at end of combat"
    /// body needs it (Tolarian Entrancer, Infernal Medusa).
    BlockedSourceThisCombat,
    /// "that blocked or was blocked by a [filter] this turn" (You Cannot
    /// Pass!): a block pair in this turn's log with the candidate on one
    /// side and a permanent matching the inner filter on the other.
    BlockedOrWasBlockedByThisTurn(std::sync::Arc<SelectionRequirement>),
    /// True when the candidate is blocking, or is blocked by, the ability's
    /// source — the symmetric combat-partner filter (Sisters of Stone Death's
    /// "creature blocking or blocked by this creature").
    InCombatWithSource,
    /// True when the candidate creature was declared as an attacker at any
    /// point this turn (`CardInstance.attacked_this_turn`). Relentless
    /// Assault's "untap all creatures that attacked this turn".
    AttackedThisTurn,
    /// The candidate creature attacked the evaluating player this turn
    /// (`CardInstance.attacked_players`; a planeswalker of theirs isn't
    /// them) — Jabari's Influence's "creature that attacked you this turn".
    AttackedYouThisTurn,
    /// True when the candidate creature was declared as a blocker at any point
    /// this turn (`CardInstance.blocked_this_turn`) — for "creature that
    /// attacked or blocked this turn" filters (Gideon's Triumph).
    BlockedThisTurn,
    /// The mirror of `BlockedThisTurn`: the candidate creature *was blocked*
    /// this turn (read off `GameState.blocks_declared_this_turn`). Fyndhorn
    /// Druid's "if it was blocked this turn".
    WasBlockedThisTurn,
    /// The candidate creature attacked / blocked / was blocked since the evaluating player's last
    /// upkeep, this turn included (the two Wiitigos). Earlier turns are
    /// `GameState::combat_history`, kept only while a permanent that asks is out
    /// (`StaticEffect::RemembersCombat`).
    InCombatSinceYourLastUpkeep {
        attacked: bool,
        blocked: bool,
        was_blocked: bool,
    },
    /// "… chosen at random" on a target (CR 115.1): every candidate matches, and slot 0 is
    /// drawn uniformly from the legal ones as the ability goes on the stack, by nobody's
    /// choice (`game/random_target.rs`; Scab-Clan Giant, Goblin Test Pilot).
    TargetChosenAtRandom,
    /// CR 708 — true when the candidate permanent is face down (a manifested /
    /// morphed / cloaked / disguised permanent showing a 2/2 vanilla). Powers
    /// DSK "face-down permanent you control" matters (Cryptid Inspector).
    FaceDown,
    /// True when the candidate permanent is the source of an activated or
    /// triggered ability currently on the stack. Targeting filter for
    /// `Effect::CounterAbility` (Stifle — CR 113.9).
    HasAbilityOnStack,
    /// [`Self::HasAbilityOnStack`] for a *triggered* ability only (Strionic
    /// Resonator, Mister Fantastic — CR 113.3c).
    HasTriggeredAbilityOnStack,
    /// CR 603.4 — true when the candidate permanent entered the battlefield
    /// this turn (its `CardInstance.entered_turn` equals the current
    /// `GameState.turn_number`). Battlefield-only; powers "each creature that
    /// entered the battlefield under your control this turn" (Shaile, Dean of
    /// Radiance). Combine with `ControlledByYou` for the controller clause.
    EnteredThisTurn,
    /// Entered since the evaluating player's last turn ended (Premature
    /// Burial): this turn, and every turn between, whoever's it was.
    EnteredSinceYourLastTurn,
    /// The spell on the stack was the second any player cast this turn
    /// (Second Guess).
    SecondSpellCastThisTurn,
    /// CR 302.6 — its controller has controlled it continuously since their
    /// most recent turn began (any permanent: `summoning_sick` is clear).
    /// Rocket Launcher's activation window.
    ControlledSinceYourTurnBegan,
    /// On the battlefield untapped as this turn began (not entered since):
    /// "if ~ started the turn untapped" (Rasputin Dreamweaver).
    StartedTurnUntapped,
    /// CR 702.175 — a permanent whose spell paid an offspring cost granted to
    /// it (`StaticEffect::CreatureSpellsGainOffspring`): it was cast kicked
    /// and carries no kicker or offspring of its own. Cleared when it
    /// re-enters as a new object (CR 400.7).
    PaidGrantedOffspring,
    /// True when the candidate entered the battlefield from a graveyard —
    /// or was cast from one — this turn (Prized Amalgam's intervening-if).
    /// Reads `GameState.entered_from_graveyard_this_turn`.
    EnteredFromGraveyardThisTurn,
    /// True when the candidate entered the battlefield directly from exile
    /// this turn (not via a cast). Reads `GameState.entered_from_exile_this_turn`
    /// (Fire Lord Zuko's "whenever a permanent you control enters from exile").
    EnteredFromExileThisTurn,
    /// True when the candidate entered the battlefield from a hand this turn
    /// (a land drop or a put-from-hand). Reads
    /// `GameState.entered_from_hand_this_turn` (The Lost and the Damned's
    /// "enters from anywhere other than your hand").
    EnteredFromHandThisTurn,
    /// A hand card that is the last its owner drew this turn (Jandor's Ring's cost).
    LastDrawnThisTurn,
    /// The candidate has an Aura attached (CR 303, "enchanted permanent"):
    /// battlefield-only, scans for an enchantment whose `attached_to` is the
    /// candidate (Kestia's "whenever an enchanted creature you control
    /// attacks").
    IsEnchanted,
    /// An Aura the source's controller controls is attached to the candidate
    /// (Killian, Decisive Mentor; Eriette of the Charmed Apple). Battlefield
    /// only.
    EnchantedByYourAura,
    /// An Aura other than the source is attached to the candidate — "enchant
    /// creature with another Aura attached to it" (Daybreak Coronet). Without
    /// a source in scope it reads as [`Self::IsEnchanted`].
    EnchantedByAnotherAura,
    /// The permanent is a commander — any player's (`Player.commanders`):
    /// CR 903.3, a commander stays one under another player's control, so
    /// "commanders you control" pairs this with the controller scope (Falthis,
    /// Shadowcat Familiar), and "target commander" is this alone (Witch's
    /// Clinic). A board fact, so it never takes the layer system's card-only
    /// `CardMatch` route.
    IsCommander,
    /// True for a graveyard card that got there from the battlefield this turn
    /// (`GameState.graveyard_from_battlefield_this_turn`) — Gleancrawler's
    /// "all creature cards in your graveyard that were put there from the
    /// battlefield this turn".
    PutIntoGraveyardFromBattlefieldThisTurn,
    /// The card reached a graveyard from *anywhere* this turn (Reenact the
    /// Crime). Backed by `Player.graveyard_ids_this_turn`.
    PutIntoGraveyardThisTurn,
    /// The card reached a graveyard since this turn's latest combat began
    /// (Storrev, Devkarin Lich's "that wasn't put there this combat").
    /// Backed by `Player.graveyard_ids_at_combat`.
    PutIntoGraveyardThisCombat,
    /// The card was put into a graveyard from a library this turn, milled or
    /// not (Captain N'ghathrod). Backed by `Player.binned_from_library_this_turn`.
    PutIntoGraveyardFromLibraryThisTurn,
    /// The card was milled this turn (Raul, Trouble Shooter): a surveil or a
    /// look's leftovers aren't (CR 701.13).
    MilledThisTurn,
    /// True when the candidate permanent has an Equipment attached
    /// (CR 301.5 "equipped"). Battlefield-only. Kor Duelist.
    IsEquipped,
    /// An Equipment matching the filter is attached (Kassandra, Eagle
    /// Bearer's "with a legendary Equipment attached to it"). Battlefield-only;
    /// the filter is read from the evaluating controller's view.
    EquippedByMatching(std::sync::Arc<SelectionRequirement>),
    /// Any permanent attached to it matches the filter (Marooned's "can't be
    /// beamed up").
    AttachedByMatching(std::sync::Arc<SelectionRequirement>),
    /// It is attached to a permanent matching the filter (Remove Enchantments).
    AttachedToMatching(std::sync::Arc<SelectionRequirement>),
    /// CR 701.60 — true while the candidate creature is suspected (has the
    /// `suspected` flag). Powers "Sacrifice a suspected creature" costs
    /// (Rune-Brand Juggler) and suspected-creature payoffs.
    IsSuspected,
    /// CR 702.112b — true once the candidate creature has become renowned
    /// (the `renowned` flag). Enshrouding Mist's "if it's renowned".
    IsRenowned,
    /// CR 701.15 — goaded by anyone, by any of `GameState::goaders`' three
    /// sources (Hot Pursuit, Vengeful Ancestor).
    IsGoaded,
    /// CR 508.1d — a requirement bound it as attackers were declared this
    /// combat: goad, "attacks each combat if able", a lure (Firkraag).
    HadToAttackThisCombat,
    /// CR 702.103 — true while the candidate is on the battlefield as a
    /// bestowed Aura rather than a creature ("if it's an Aura" —
    /// Everflame Eidolon).
    IsBestowed,
    /// True when the candidate is currently attached to *some* permanent
    /// (`attached_to.is_some()`). Source-precise "attached to this creature"
    /// filters (Faunsbane Troll's "Sacrifice an Aura attached to this
    /// creature") intersect this with the source id in the cost path, since a
    /// source-blind requirement can't know which permanent "this" is.
    AttachedToSource,
    /// The candidate is attached to a creature on the battlefield — "each
    /// Aura you control that's attached to a creature" (Sage's Reverie).
    AttachedToCreature,
    /// ... to a land (Pyramids).
    AttachedToLand,
    /// [`Self::AttachedToCreature`] whose host the evaluating player controls
    /// — "target Aura or Equipment attached to a creature you control"
    /// (Halvar, God of Battle).
    AttachedToCreatureYouControl,
    /// CR 702.51 — a spell that has convoke: printed, granted by a static
    /// (Chief Engineer) or by a one-shot "next spell" grant (Wand of the
    /// Worldsoul). Kasla, Joyful Stormsculptor, Saint Traft and Rem Karolus.
    HasConvoke,
    /// The object is all five colors (CR 105.2c — a Kavu token, Fallaji
    /// Wayfarer). Computed colors on the battlefield, printed ones elsewhere.
    AllColors,
    /// A planeswalker one of whose loyalty abilities was activated this turn
    /// (Cut Short).
    LoyaltyActivatedThisTurn,
    /// The mirror of `AttachedToSource`: true when the candidate is the
    /// permanent the *source* is attached to. Source-blind evaluators answer
    /// `true`; the cost path intersects against the real host, which is what
    /// makes "{T}, Unattach this Equipment" costs tap the right creature
    /// (Leonin Bola, Surestrike Trident).
    IsHostOfSource,
    /// Attached to the ability's source itself — "target Equipment attached to
    /// it" on a trigger a creature was granted (Shackles of Treachery). Unlike
    /// `AttachedToSource` (attached to anything) it reads the source id, so a
    /// source-less or off-battlefield walk matches nothing.
    AttachedToThisSource,
    /// True when the candidate permanent has at least `n` Equipment attached
    /// (CR 301.5). Battlefield-only. Balan's "double strike as long as two or
    /// more Equipment are attached to it".
    EquippedByAtLeast(u32),
    /// CR 700.9 — "modified": the permanent has one or more counters, is
    /// equipped, or is enchanted by an Aura its own controller controls.
    /// Battlefield-only. Kodama of the West Tree.
    IsModified,
    /// True when the candidate creature dealt damage to the ability's
    /// controller this turn (combat or non-combat). Reads the controller's
    /// `Player.creatures_that_damaged_me_this_turn`. Battlefield-only;
    /// powers Spear of Heliod's "destroy target creature that dealt damage
    /// to you this turn".
    DealtDamageToControllerThisTurn,
    /// The candidate was dealt damage this turn by a source matching the
    /// inner filter (read as it last existed) — "another creature dealt
    /// damage this turn by a Spider you controlled" (Shelob, Child of
    /// Ungoliant). A creature that just died is read off its death snapshot.
    DamagedThisTurnByMatching(std::sync::Arc<SelectionRequirement>),
    /// "a source you controlled" in the past tense: the candidate dealt damage
    /// this turn while you controlled it (a resolved spell's caster is in the
    /// turn's damage log); a source with no logged damage reads its controller.
    YouControlledAsItDealtDamage,
    /// The candidate Vehicle was crewed this turn by a creature matching the
    /// inner filter ("if an Assassin crewed it this turn" — Adrestia).
    CrewedThisTurnByMatching(std::sync::Arc<SelectionRequirement>),
    /// The candidate dealt COMBAT damage this turn to the controller of the
    /// ability's source — not the evaluating player, who is the sacrificer in
    /// an edict (Witch-king of Angmar). Battlefield-only.
    CombatDamagedSourceControllerThisTurn,
    /// The candidate creature dealt damage to a player other than its
    /// controller this turn — "one of them" after "whenever one or more
    /// creatures you control deal combat damage to a player" (Descendants'
    /// Fury). Reads every seat's
    /// `creatures_that_damaged_me_this_turn`. Battlefield-only.
    DamagedAPlayerThisTurn,
    /// As `DamagedAPlayerThisTurn`, combat damage only (Wave of Rats: "if it
    /// dealt combat damage to a player this turn"); reads every seat's
    /// `creatures_that_combat_damaged_me_this_turn`.
    CombatDamagedAPlayerThisTurn,
    /// The permanent dealt damage to anything this turn (Red Guardian's
    /// "creature an opponent controls that dealt damage this turn"): read off
    /// every player's `creatures_that_damaged_me_this_turn` and every
    /// permanent's `damaged_by_this_turn`. Battlefield-only.
    DealtDamageThisTurnAsSource,
    /// The permanent dealt combat damage to a creature this turn (Thirsting Axe).
    CombatDamagedACreatureThisTurn,
    /// CR 506.5 — attacking alone: the only creature declared as an attacker
    /// ("whenever this creature attacks alone" payoffs). True when the card is
    /// in `GameState.attacking` and `attacking.len() == 1`.
    IsAttackingAlone,
    /// CR 506.5: "A creature blocks alone if it's the only creature
    /// declared as a blocker during the declare blockers step. A
    /// creature is blocking alone if it's blocking but no other
    /// creatures are." Returns true when the card is in
    /// `block_map.keys()` AND `block_map.len() == 1`.
    IsBlockingAlone,
    IsSpellOnStack,
    /// A stack spell at least one of whose chosen targets is the choosing
    /// player or a permanent they control (Hindering Light's "counter target
    /// spell that targets you or a permanent you control"). Only meaningful
    /// against a `StackItem::Spell`.
    SpellTargetsControllerOrControlled,
    /// A stack spell that targets at least one creature (Intervene).
    SpellTargetsCreature,
    /// A stack spell at least one of whose targets is a permanent matching the
    /// inner filter (Echoing Boon's "targets a creature you control with the
    /// chosen name").
    SpellTargetsMatching(std::sync::Arc<SelectionRequirement>),
    /// A permanent that is the source of an ability on the stack at least one
    /// of whose targets matches the inner filter (Siren Stormtamer's "ability
    /// that targets you or a creature you control"). `HasAbilityOnStack`'s
    /// narrowing, as `SpellTargetsMatching` narrows `IsSpellOnStack`.
    AbilityTargetsMatching(std::sync::Arc<SelectionRequirement>),
    /// A stack spell whose effect would destroy a land the evaluating player
    /// controls — either a mass destroy whose filter can catch one, or a
    /// targeted destroy pointed at one (Equinox).
    SpellWouldDestroyALandYouControl,
    /// A face-down permanent whose card is a creature card (Hauntwoods Shrieker).
    FaceDownCreatureCard,
    /// A *player* who cast one or more sorcery spells this turn (Backdraft).
    CastSorceryThisTurn,
    /// A spell *or ability* on the stack with a permanent the evaluating
    /// player controls matching the inner filter among its targets (Not of
    /// This World).
    TargetsAPermanentYouControlMatching(std::sync::Arc<SelectionRequirement>),
    /// True when the candidate stack spell targets *only* the ability's
    /// source — one target slot, filled with the source (Ink-Treader
    /// Nephilim's "if that spell targets only this creature").
    SpellTargetsOnlySource,
    /// The permanent's latest activated ability on the stack targets *only*
    /// the evaluating source — one slot, filled with it (Bill Potts' "activate
    /// an ability that targets only Bill Potts").
    ActivatedAbilityTargetsOnlySource,
    /// The permanent's latest activated ability on the stack has a target
    /// matching the inner filter (Ertha Jo, Frontier Mentor's "an ability that
    /// targets a creature or player").
    ActivatedAbilityTargetsMatching(std::sync::Arc<SelectionRequirement>),
    /// CR 115.7 — a stack spell with exactly one target ("target spell with a
    /// single target" — Ricochet Trap, Deflection), any object: a counterspell
    /// aimed at a spell qualifies (Redirect Lightning).
    SpellWithSingleTarget,
    /// `SpellWithSingleTarget` narrowed to "targets only a single permanent or
    /// player" (Radiant Performer): a battlefield permanent or a player.
    SpellTargetsSinglePermanentOrPlayer,
    /// A stack spell that targets only one creature, however many times it names it (Muck Drubb).
    SpellTargetsOnlyOneCreature,
    /// A stack spell that targets only a single opponent of the evaluating
    /// player or a single permanent one controls (Zevlor, Elturel Exile).
    /// Read by the card walk too, so a "when you next cast" gate sees it.
    SpellTargetsOnlyOneOpponentOrTheirs,
    /// CR 115.1 — a stack spell or ability with one or more targets ("target
    /// spell or ability with one or more targets" — Wyll's Reversal).
    SpellWithAnyTarget,
    /// A stack spell that was NOT cast from its owner's hand (Wash Away's
    /// bracketed base mode — flashback/graveyard/exile casts qualify).
    SpellNotCastFromHand,
    /// A stack spell no mana was spent to cast (`StackItem::Spell.mana_spent`
    /// is 0: free casts, {0} costs, copies — Nix's rulings).
    SpellNoManaSpent,
    /// CR 702.171 — this creature saddled the evaluating source this turn
    /// (`CardInstance.saddled_by`; The Gitrog's sacrifice filter).
    SaddledSourceThisTurn,
    /// CR 702.122 — this creature crewed the evaluating source this turn
    /// (`CardInstance.crewed_by`; Golden Argosy's "each creature that crewed
    /// it this turn").
    CrewedSourceThisTurn,
    ManaValueAtMost(u32),
    /// "…with mana value X or less, where X is the number of players you
    /// attacked this combat" (Custodi Soulcaller): the declared defenders.
    ManaValueAtMostOpponentsAttackedThisCombat,
    /// CR 905.2b — power at most the highest number the controller noted for
    /// the ability's source card name (Custodi Peacekeeper).
    PowerAtMostDraftNoteMax,
    /// CR 905.2b — the object is one or more of the colors the controller
    /// noted for the ability's source card name (Regicide).
    HasDraftNotedColorOfSource,
    /// CR 905.2b — the object has one of the creature types the controller
    /// noted for the ability's source card name (Paliano Vanguard).
    HasDraftNotedCreatureTypeOfSource,
    /// MV at most the number of battlefield permanents matching the inner
    /// filter that the evaluating player controls (Spellstutter Sprite's
    /// "mana value X or less, where X is the number of Faeries you control").
    ManaValueAtMostYourCount(std::sync::Arc<SelectionRequirement>),
    /// MV at most the number of counters (every kind, keyword counters
    /// included — CR 122.1) among permanents the evaluating player controls
    /// (Dimension X Pizzasaur's reflexive destroy).
    ManaValueAtMostCountersAmongYours,
    /// LCI fathomless descent — MV at most the number of permanent cards in the
    /// evaluating player's graveyard (Squirming Emergence's reanimation cap).
    ManaValueAtMostPermanentsInYourGraveyard,
    /// MV at most the evaluating player's devotion to a color (Grim Servant —
    /// "search for a card with mana value ≤ your devotion to black").
    ManaValueAtMostDevotion(crate::mana::Color),
    /// "… with mana value X or less, where X is your devotion to [these colors]" (Devoted Sultai).
    ManaValueAtMostDevotionTo(Vec<crate::mana::Color>),
    /// Mana value ≤ the mana spent to cast the source permanent's spell
    /// (`CardInstance.cast_mana_spent`). Read source-relative at filter time —
    /// Astelli Reclaimer's "with mana value X or less, where X is the amount of
    /// mana spent to cast this".
    ManaValueAtMostCastManaSpent,
    /// "…with mana value X or less, where X is the amount of life you
    /// gained this turn" (Moseo, Vein's New Dean's Infusion). Evaluated
    /// against the requirement CONTROLLER's `life_gained_this_turn`.
    ManaValueAtMostLifeGainedThisTurn,
    /// Mana value at most the life the requirement's controller lost this
    /// turn (Betor, Ancestor's Voice's returned creature card).
    ManaValueAtMostLifeLostThisTurn,
    /// Mana value ≤ the source permanent's power, read last-known-information
    /// aware (battlefield power first, then the `leaves_bf_lki` snapshot of a
    /// dying source). Sandbender Scavengers' "return a creature with mana value
    /// ≤ this creature's power" reflexive death reanimation.
    ManaValueAtMostSourcePower,
    /// The same against its *base* power (Kodama of the Center Tree's X, its own
    /// characteristic-defining count): pumps and counters aside.
    ManaValueAtMostSourceBasePower,
    /// An alternative cost that is blitz (CR 702.152).
    HasBlitz,
    /// Mana value < the source's power (Sisay, Weatherlight Captain's "with
    /// mana value less than Sisay's power"). Concretized like its sibling.
    ManaValueLessThanSourcePower,
    /// Mana value ≤ the X paid into the resolving spell's cost. Resolved to
    /// a concrete `ManaValueAtMost(x)` by `resolve_x` at search-resolution
    /// time (Chord of Calling); unresolved instances evaluate false.
    ManaValueAtMostXFromCost,
    /// CR 601.2c — "any number of target … with total mana value N or less"
    /// (March from the Tomb): the candidate's mana value plus every OTHER
    /// chosen slot's is at most N. A cross-slot atom: the cast validator and
    /// the auto-targeter hand it the chosen slots; with none chosen it is
    /// the candidate's own mana value against N.
    SlotsTotalManaValueAtMost(u32),
    /// [`SlotsTotalManaValueAtMost`](Self::SlotsTotalManaValueAtMost) with
    /// N the X paid into the cost — Rampaging Yao Guai's "with total mana
    /// value X or less". `resolve_x` concretizes it; unresolved, it reads the
    /// source permanent's cast X.
    SlotsTotalManaValueAtMostX,
    /// CR 601.2c / 115.3 — "up to one target artifact, up to one target
    /// creature, … and/or up to one target land" (Chaotic Transformation),
    /// written as one target group: the chosen targets must take distinct
    /// types from the list, each a type it has (a matching). The positional
    /// target list can't leave an earlier typed slot empty, so separate
    /// optional slots couldn't name only a later one.
    TargetsTakeDistinctTypeSlots(Vec<CardType>),
    /// Mana value == the X paid into the resolving spell/ability's cost.
    /// Resolved to a concrete `ManaValueExactly(x)` by `resolve_x` (Hearth
    /// Kami's "destroy target artifact with mana value X"); unresolved
    /// instances evaluate false.
    ManaValueExactlyXFromCost,
    /// Power ≤ the X paid into the resolving spell/ability's cost. Resolved to
    /// a concrete `PowerAtMost(x)` by `resolve_x` (Entrancing Lyre's "tap
    /// target creature with power X or less"); unresolved instances eval false.
    PowerAtMostXFromCost,
    /// Power == the X in force (a cast's X, or an `Effect::WithX` binding).
    /// Resolved by `resolve_x` to `PowerAtMost(x) ∧ PowerAtLeast(x)`
    /// (Localized Destruction's "power equal to the amount of {E} paid");
    /// unresolved instances evaluate false.
    PowerExactlyXFromCost,
    /// Total power plus toughness exactly X (`resolve_x`) — Wild Pair's "the
    /// same total power and toughness" under a `WithX`.
    PowerPlusToughnessExactlyXFromCost,
    /// Toughness ≤ the X paid into the resolving spell/ability's cost. Resolved
    /// to a concrete `ToughnessAtMost(x)` by `resolve_x` (Finale of Eternity's
    /// "destroy up to three target creatures with toughness X or less").
    ToughnessAtMostXFromCost,
    /// Mana value ≤ the resolving spell's converge count (distinct colors of
    /// mana spent — CR 702.86). Resolved to a concrete `ManaValueAtMost(n)`
    /// by `resolve_converge` at search-resolution time (Bring to Light);
    /// unresolved instances evaluate false.
    ManaValueAtMostConverged,
    ManaValueAtLeast(u32),
    /// True when the card's mana value (CMC) is exactly `n`. Useful for
    /// effects that want a precise CMC gate (Fix What's Broken returns
    /// "with mana value equal to X", which requires this exact-match
    /// shape rather than the `AtMost`/`AtLeast` approximations).
    /// Composes naturally with `And`/`Or` for range gates.
    ManaValueExactly(u32),
    /// Mana value equal to the firing event's amount — "destroy all permanents
    /// with that spell's mana value" (Celestial Kirin).
    ManaValueEqualsTriggerAmount,
    /// Mana value equal to the number of `0` counters on the ability's source
    /// ("…with mana value equal to the number of coin counters on this" —
    /// Wishing Well).
    ManaValueEqualsCountersOnSource(CounterType),
    /// Its "less than" sibling, read live (target legality included): "mana
    /// value less than Nahiri's loyalty" (Nahiri, the Unforgiving).
    ManaValueLessThanCountersOnSource(CounterType),
    /// Its "at most" sibling: "mana value less than or equal to the number of
    /// void counters on it" (Sphere of Annihilation).
    ManaValueAtMostCountersOnSource(CounterType),
    /// True when the card's mana value has the given parity — odd when
    /// `odd: true`, even (incl. 0) otherwise. Extinction Event's "exile each
    /// creature with mana value of the chosen parity".
    ManaValueParity { odd: bool },
    /// True when the creature's power has the given parity — odd when
    /// `odd: true`, even (incl. 0 and negatives by `rem_euclid`) otherwise.
    /// Zimone's Hypothesis's "each creature with power of the chosen
    /// quality".
    PowerParity { odd: bool },
    /// Controlled by the monarch (CR 726; Azure Fleet Admiral's "can't be
    /// blocked by creatures the monarch controls").
    ControlledByMonarch,
    /// Controlled by a player whom at least `n` creatures matching `filter`
    /// dealt combat damage this turn (Admiral Beckett Brass's "a player who
    /// was dealt combat damage by three or more Pirates this turn"). Reads
    /// `Player.creatures_that_combat_damaged_me_this_turn` against the
    /// creatures' current characteristics.
    ControlledByPlayerDamagedByAtLeast { filter: std::sync::Arc<SelectionRequirement>, n: u32 },
    /// A card its owner discarded this turn (Ghost of Ramirez DePietro's
    /// "a card in a graveyard that was discarded … this turn").
    DiscardedThisTurn,
    /// True when the card's mana value equals the number of counters of the
    /// given kind on the resolving ability's source (Aether Vial). Resolved
    /// to a concrete `ManaValueExactly(n)` by `resolve_source_counters` at
    /// effect resolution; unresolved instances evaluate false.
    ManaValueEqualsSourceCounters(CounterType),
    /// "…with mana value less than or equal to the number of [kind] counters on
    /// *it*" (Corrosion's rust counters). Reads the candidate's own counters,
    /// unlike `ManaValueEqualsSourceCounters`.
    ManaValueAtMostOwnCounters(CounterType),
    /// "…with mana value X or less, where X is the number of [kind] counters
    /// on [this]" (Jhoira, Ageless Innovator). Concretized to
    /// `ManaValueAtMost(n)` by `resolve_source_counters`; unresolved, false.
    ManaValueAtMostSourceCounters(CounterType),
    /// MV ≤ the mana value of the card discarded earlier in this resolution
    /// (Argentum Masticore's reflexive destroy).
    ManaValueAtMostDiscardedThisEffect,
    /// MV *equal to* the card discarded earlier in this resolution (Disciple
    /// of Deceit's tutor).
    ManaValueEqualsDiscardedThisEffect,
    /// The card's mana value equals the most recently sacrificed creature's
    /// plus `offset`, read from `GameState.sacrificed_mana_value` (Birthing
    /// Pod). With nothing recorded it compares against `0 + offset`.
    ManaValueEqualsSacrificedPlus(u32),
    /// The card's mana value is at most the most recently sacrificed creature's
    /// plus `offset` (`GameState.sacrificed_mana_value`; Eldritch Evolution).
    ManaValueAtMostSacrificedPlus(u32),
    /// True when the card's mana value is strictly less than the cost-
    /// sacrificed permanent's (`GameState.sacrificed_mana_value`, 0 when none
    /// was recorded). Scrap Welder's "artifact card with mana value less than
    /// X", X being the sacrificed artifact's.
    ManaValueLessThanSacrificed,
    /// The card's mana value is strictly less than the firing event's amount —
    /// for a died event, the dying card's mana value
    /// (`GameState.trigger_event_amount_scratch`; Scrap Trawler). False outside
    /// a trigger context (scratch = 0).
    ManaValueLessThanEventAmount,
    HasCardType(CardType),
    /// The printed mana cost has at least one `{X}` (Paradox Surveyor's "a land
    /// card or a card with {X} in its mana cost"). Read off the candidate's
    /// definition in zone searches, and off a permanent's printed cost when
    /// targeting.
    HasXInCost,
    /// CR 202.1a — the card has no mana cost at all (`no_mana_cost`: Lotus
    /// Bloom), which is not a mana cost of {0} (Urza's Saga's chapter III).
    HasNoManaCost,
    /// The card's mana cost has at least N colored mana symbols (Omnath,
    /// Locus of All's reveal).
    ColoredManaSymbolsAtLeast(u32),
    /// Two or more distinct coloured pips in the mana cost (Mage Tower
    /// Referee's "multicolored spell"). Hybrid pips count both halves,
    /// Phyrexian pips their coloured half.
    Multicolored,
    /// Mana value equals the number chosen earlier in this resolution
    /// (`Effect::PlayerChoosesNumber` — Void's hand half).
    ManaValueEqualsChosenNumber,
    /// The card's name begins with the letter the source chose
    /// (`Effect::ChooseLetterForSource` — Katerina of Myra's Marvels).
    NameBeginsWithChosenLetterOfSource,
    /// A permanent of the planeswalker type the source chose as it entered
    /// (Deification's "planeswalkers you control of the chosen type").
    HasChosenPlaneswalkerTypeOfSource,
    /// Mana value equals that of at least one battlefield permanent matching
    /// the inner filter, read from the evaluating controller's side — Rebbec,
    /// Architect of Ascension's "protection from each mana value among
    /// artifacts you control" (CR 702.16b).
    ManaValueEqualsOneAmong(std::sync::Arc<SelectionRequirement>),
    /// Mana value less than that of at least one battlefield permanent
    /// matching the inner filter, from the evaluating controller's side —
    /// Scrap Welder's target, payable by some artifact it could sacrifice.
    ManaValueLessThanOneAmong(std::sync::Arc<SelectionRequirement>),
    /// The card's mana value is one more than that of some permanent matching
    /// the filter ("sacrifice a creature with mana value X: … target creature
    /// card with mana value X plus 1").
    ManaValueOneAboveOneAmong(std::sync::Arc<SelectionRequirement>),
    /// A land whose activated abilities include at least one that isn't a mana
    /// ability (CR 605.1a) — Tsabo's Web's untap lock.
    HasNonManaActivatedAbility,
    /// Another permanent on the battlefield shares this permanent's name
    /// (Winnow). Never matches when the object is the only copy out.
    SharesNameWithAnotherPermanent,
    /// [`Self::SharesNameWithAnotherPermanent`] among the evaluating player's
    /// permanents only (Yenna's "another permanent you control").
    SharesNameWithAnotherPermanentYouControl,
    /// Has the same name as the ability's source (Callidus Assassin's "other
    /// target creature with the same name as this creature"). The source-less
    /// card walker reads it as false.
    SharesNameWithSource,
    /// Has a name chosen for the source so far (its `named_card` or one
    /// `Effect::RememberNamedCard` kept — Day of the Moon). The source-less
    /// card walker reads it as false.
    NameChosenForSource,
    /// Shares a card type with the effect's first target — concretized by the
    /// effect that reads it (`resolve_target_card_types`; Spirit-Sister's
    /// Call's sacrifice). Unconcretized, it matches nothing.
    SharesCardTypeWithTarget,
    /// CR 709.5 — a Room whose door `bit` (1 = left, 2 = right) is unlocked
    /// (Dusty Parlor reading its own Secret Arcade).
    RoomDoorUnlocked(u8),
    /// No permanent the evaluating player controls shares this card's name
    /// (Central Elevator's "a Room card that doesn't have the same name as a
    /// Room you control").
    NameNotSharedWithYourPermanents,
    /// No token the evaluating player controls shares this card's name (The
    /// Apprentice's Folly's "doesn't have the same name as a token you
    /// control").
    NameNotSharedWithYourTokens,
    /// Shares a colour with the most common colour among all permanents, or a
    /// colour tied for most common (Barrin's Unmaking, Tsabo's Assassin).
    /// Never matches a colourless object.
    SharesMostCommonColor,
    /// No coloured pips in the mana cost (generic, colorless and snow only),
    /// for colorless-spell and colorless-permanent payoffs.
    Colorless,
    /// Exactly one distinct colour in the mana cost (Vanishing Verse's
    /// "nonland, monocolored permanent"). Hybrid pips count both halves,
    /// Phyrexian pips their coloured half; colourless fails (use `Colorless`).
    Monocolored,
    /// Not the source permanent of the surrounding ability — printed "other" /
    /// "another" (Hofri Ghostforge's "Other creatures you control…"). In a
    /// static's `applies_to`, `affected_from_requirement` turns it into
    /// `exclude_source: true` on the `AffectedPermanents` variant; as a
    /// targeting filter, `evaluate_requirement_*` reads the source id from the
    /// resolution context.
    OtherThanSource,
    /// "**another** target …" relative to the object a trigger fired on
    /// rather than the ability's source (Puca's Covenant: "another target
    /// permanent card" than the creature that died). Read off
    /// `ResolutionScratch::trigger_subject`, stamped as the trigger is
    /// targeted and again as it resolves (`mentions_trigger_subject`).
    OtherThanTriggerSubject,
    /// Toughness less than the trigger's subject's — last known, read off the
    /// dying creature (Colfenor, the Last Yew's "creature card with lesser
    /// toughness"). Same stamp as `OtherThanTriggerSubject`.
    ToughnessLessThanTriggerSubject,
    /// Mana value equal to the trigger's subject's — "fights up to one target
    /// creature you don't control with the same mana value" (Boxing Ring).
    /// Same stamp as `OtherThanTriggerSubject`.
    ManaValueEqualsTriggerSubject,
    /// Shares a name with the trigger's subject — "target card with the same
    /// name as that spell" (Harness the Storm). Same stamp as
    /// `OtherThanTriggerSubject`; a nameless subject matches nothing.
    SameNameAsTriggerSubject,
    /// CR 205.2 — shares a card type with the trigger's subject (Confusion in the Ranks). Same stamp.
    SharesCardTypeWithTriggerSubject,
    /// "Another player controls": not controlled by the controller, last known, of the trigger's subject. Same stamp.
    ControlledByOtherThanTriggerSubjects,
    /// An opponent of the trigger subject's controller, last known, controls it (Necrotic Plague). Same stamp.
    ControlledByOpponentOfTriggerSubjects,
    /// Excludes the permanent stamped on the source's `chosen_permanent` slot
    /// — the "creatures other than this and the chosen creature" half of an
    /// ETB choose-a-creature rider (Zenos yae Galvus).
    NotSourcesChosenPermanent,
    /// The candidate was NOT sacrificed during this resolution — the printed
    /// "another permanent card" in a sacrifice-then-recur line (Deadly Brew).
    /// Backed by `GameState::cards_sacrificed_this_resolution`.
    NotSacrificedThisResolution,
    /// The candidate shares a card type with the first permanent sacrificed
    /// this resolution — "each opponent may sacrifice a permanent that shares
    /// a card type with it" (Braids, Arisen Nightmare). Backed by
    /// `GameState::cards_sacrificed_this_resolution`'s first entry.
    SharesCardTypeWithFirstSacrificed,
    /// The mirror of [`SelectionRequirement::OtherThanSource`] — the candidate
    /// *is* the ability's source. Lets a cost name the permanent itself
    /// ("Return this enchantment to its owner's hand:" — Attunement).
    IsSource,
    /// CR 708 — the candidate permanent was turned face up this turn
    /// (`TurnRegistries.turned_face_up_this_turn`; Kaust, Eyes of the Glade).
    TurnedFaceUpThisTurn,
    /// CR 716.1 — the card has an Adventure (Frantic Firebolt's count).
    HasAdventure,
    /// CR 712.18 — a permanent with its back face up: "transformed permanents
    /// you control" (Mutagen Connoisseur, Oculus Whelp, Invasion of Pyrulea).
    IsTransformed,
    /// Exactly `n` colors ("exactly three colors": Threefold Signal, Meeting
    /// of the Five).
    ColorCount(u8),
    /// A permanent card with level up (CR 702.87 — Venerated Teacher).
    HasLevelUp,
    /// Power at least the evaluating player's life total (Blazing Hope).
    PowerAtLeastYourLife,
    /// Toughness less than the source creature's power (Stone Giant).
    ToughnessLessThanSourcePower,
    /// Shares a land type with a land the evaluating player controls
    /// (Hiveheart Shaman, negated).
    SharesLandTypeWithLandYouControl,
    /// Has the name of a spell any player cast this turn (Twinning Glass).
    SameNameAsSpellCastThisTurn,
    /// Mana value at least that of every other permanent matching `inner`,
    /// whoever controls it; ties pass (Favor of the Mighty). Battlefield only.
    HasGreatestManaValueAmong(std::sync::Arc<SelectionRequirement>),
    /// CR 701.14 — the candidate fought this turn
    /// (`TurnRegistries.fought_this_turn`; Boxing Ring).
    FoughtThisTurn,
    /// CR 702.62 — the card has suspend: the printed keyword, or suspend it
    /// gained (`CardInstance.granted_suspend`, CR 702.62a — Kang Prime, The
    /// Tenth Doctor). "If it doesn't have suspend, it gains suspend."
    HasSuspend,
    /// CR 702.95 — the candidate is the source's soulbond partner ("a
    /// creature it's paired with", Donna Noble).
    PairedWithSource,
    /// CR 701.54c — the candidate is some player's Ring-bearer (read through
    /// `GameState::effective_ring_bearer`, so a bearer that left or changed
    /// control no longer counts). Lord of the Nazgûl's "protection from
    /// Ring-bearers".
    IsRingBearer,
    /// The candidate permanent was put onto the battlefield by the ability's
    /// source (`CardData::put_onto_battlefield_by`) — Kodama of the East
    /// Tree's "if it wasn't put onto the battlefield with this ability".
    PutOntoBattlefieldBySource,
    /// The candidate is the permanent the source remembers
    /// (`chosen_permanent`, `Effect::RememberPermanentOnSource`) — Havengul
    /// Mystery's "when the creature put onto the battlefield with it leaves".
    ChosenPermanentOfSource,
    /// The candidate card is in some player's graveyard, so a battlefield
    /// permanent can't match "exile up to one target card from a graveyard"
    /// (Lorehold Acolyte). `evaluate_requirement_static` looks it up in
    /// `players[*].graveyard`; false for non-permanent targets and other zones.
    InGraveyard,
    /// True when the candidate card is in the evaluating player's own
    /// graveyard (CR 702.47a "your graveyard" — Soulshift). Stricter than
    /// `InGraveyard`, which matches any player's graveyard.
    InYourGraveyard,
    /// True when the candidate card is in an opponent's graveyard ("target
    /// card from an opponent's graveyard" — Nezumi Graverobber). Complement
    /// of `InYourGraveyard`.
    InOpponentGraveyard,
    /// Descend N (CR 701.x — LCI) — true when the candidate's controller has
    /// N or more permanent cards in their graveyard. Used as the `condition`
    /// of a `SelfHasKeywordWhile` for "Descend 8 — this can't be blocked as
    /// long as there are eight or more permanent cards in your graveyard"
    /// (Watertight Gondola), and as a generic gate for Descend payoffs.
    ControllerDescend(u32),
    /// CR 702.166 Corrupted, as a *target* filter — true when the candidate
    /// permanent's controller has three or more poison counters. Widens
    /// Anoint with Affliction's exile to any creature whose controller is
    /// corrupted.
    ControllerCorrupted,
    /// True when the candidate shares its name with a card in its controller's
    /// graveyard ("a spell that has the same name as a card in your graveyard"
    /// — Pyromancer Ascension). The candidate itself (typically a spell on the
    /// stack, not yet in the graveyard) is not counted.
    SharesNameWithControllerGraveyardCard,
    /// True when the candidate's controller has drawn N or more cards this turn
    /// (CR 121 — `Player.cards_drawn_this_turn`). Used as the `condition` of a
    /// `SelfHasKeywordWhile` for "as long as you've drawn two or more cards this
    /// turn" grants (Foggy Swamp Hunters' lifelink/menace, June's unblockable).
    ControllerDrewAtLeastThisTurn(u32),
    /// True when the candidate's controller has sacrificed an artifact this turn
    /// (`Player.artifacts_sacrificed_this_turn > 0`). Used as the `condition` of
    /// a `SelfHasKeywordWhile` for "can't be blocked as long as you've sacrificed
    /// an artifact this turn" (Furtive Courier).
    ControllerSacrificedArtifactThisTurn,
    /// True when it's the candidate's controller's turn (`active_player_idx ==
    /// controller`). Used as the `condition` of a `SelfHasKeywordWhile` for
    /// "during your turn, this creature has [keyword]" (Pompous Gadabout).
    ControllersTurn,
    /// True when the candidate card is in the exile zone. Mirrors
    /// `InGraveyard`; used by impulse "if you don't cast it" fallbacks
    /// (Chandra, Torch of Defiance) to detect an uncast exiled card.
    InExile,
    /// True when the candidate card is in some player's command zone (CR
    /// 408) — Reyhan's "a creature you control … is put into the command zone".
    InCommandZone,
    /// True when the candidate is the top card of its owner's library —
    /// Elsha of the Infinite's "if you cast a spell this way" flash grant.
    OnTopOfLibrary,
    /// A permanent on the battlefield: the on-board half of a mixed clause
    /// ("target creatures from the battlefield and/or creature cards from
    /// graveyards", Angel of Serenity). Written zone-free instead, that half
    /// would also match cards in hand, exile and libraries.
    OnBattlefield,
    /// True when the candidate is an exile-zone card stamped
    /// `exiled_with == source` — "target creature card exiled with [this]"
    /// (The Darkness Crystal's recursion).
    ExiledWithSource,
    /// The candidate matches `inner` and has MV ≥ every other permanent
    /// matching `inner` under the same controller (End of the Hunt: "…with the
    /// greatest mana value among creatures and planeswalkers they control").
    /// Ties pass permissively (the auto-target heuristic picks among them).
    /// Battlefield-only.
    HasGreatestManaValueAmongControlled(std::sync::Arc<SelectionRequirement>),
    /// The power sibling of `HasGreatestManaValueAmongControlled` (Professor
    /// Onyx's −3: "each opponent sacrifices a creature with the greatest power
    /// among creatures that player controls"). Ties pass; battlefield-only.
    HasGreatestPowerAmongControlled(std::sync::Arc<SelectionRequirement>),
    /// "A creature with the least power among [filter] that player controls"
    /// (Witch-king, Bringer of Ruin). Ties pass; battlefield-only.
    HasLeastPowerAmongControlled(std::sync::Arc<SelectionRequirement>),
    /// "A creature with the greatest power among all creatures on the
    /// battlefield" — the candidate must be a creature whose power ≥ every
    /// other creature's (any controller). Ties pass. Gates Getaway Glamer's
    /// "destroy target creature if no other creature has greater power."
    HasGreatestPowerAmongAllCreatures,
    /// "its power is greater than each other creature's power" (Selvala,
    /// Heart of the Wilds): the strict form — a tie fails (2014-05-29 ruling).
    HasGreaterPowerThanEachOtherCreature,
    /// The candidate matches `inner` and no other battlefield permanent
    /// matching `inner` has greater computed power, across controllers —
    /// "the greatest power among creatures your opponents control"
    /// (Padishah Emperor Shaddam IV). Ties pass; battlefield-only.
    HasGreatestPowerAmong(std::sync::Arc<SelectionRequirement>),
    /// [`Self::HasGreatestPowerAmong`]'s least-power mirror (ties pass): with
    /// `choose_one_then`, "the creature with the least power … if two or more
    /// are tied, you choose one" (Drop of Honey, Porphyry Nodes).
    HasLeastPowerAmong(std::sync::Arc<SelectionRequirement>),
    /// The least-toughness mirror (ties pass): Purging Scythe, Bounce Chamber.
    HasLeastToughnessAmong(std::sync::Arc<SelectionRequirement>),
    /// The candidate's printed `definition.name` matches exactly
    /// (Grandeur-style "discard another card with this name": Page, Loose
    /// Leaf). A `String` so it round-trips through serde without a
    /// `static_str_serde` adapter.
    HasName(String),
    /// "…with 'Familiar' in its name" (Chea).
    NameContains(String),
    /// "…whose name begins with 'The'" (The Sabertooth Wizard).
    NameStartsWith(String),
    /// "…with three or more words in its name" (The Karfell Rocker).
    NameWordsAtLeast(u8),
    /// "…if its name contains fifteen or more letters" (Chic).
    NameLettersAtLeast(u8),
    /// "Two or more capitalized words in its name that begin with the same
    /// letter": alliterative (Treacherous Trapezist).
    NameAlliterative,
    /// Its name has as many words as the source's chosen number (Ineffable
    /// Blessing).
    NameWordsAreChosenNumber,
    /// Its name has / begins with the letter an `Effect::PickLetterThen` in
    /// progress chose (Gray Merchant of Alphabet, Leading Performance).
    NameHasPickedLetter,
    NameStartsWithPickedLetter,
    /// An ability that isn't a keyword is printed on it (TL;DR).
    HasNonKeywordAbility,
    /// "A playtest card" (Rinta, Magic Designer).
    IsPlaytest,
    /// "A card that creates a token" (The Brewing Chef), of this name if one is given.
    CreatesToken(Option<String>),
    /// True when the candidate's printed name was originally printed in the
    /// named expansion (CR 201.3 — Golgothian Sylex's "a name originally
    /// printed in the Antiquities expansion"). Matched against a static name
    /// table, so reprints under the same name still count.
    OriginallyPrintedIn(OriginalSet),
    /// The candidate's name matches the one the resolving source stamped via
    /// `Effect::NameCard` (its `named_card`) — pair `NameCard { This }` with
    /// `RevealUntilFind { find: NamedBySource, .. }` (Spoils of the Vault). No
    /// match when the source has named nothing.
    NamedBySource,
    /// CR 702.106b — the candidate's name is either of the source's two
    /// secretly chosen names (Summoner's Bond's double agenda).
    NamedByEitherAgendaOfSource,
    /// CR 905.2b — true when the candidate's name is one the evaluating
    /// player noted as they drafted cards with the source's name
    /// (Aether Searcher). No match outside a drafted game.
    NameNotedForSource,
    /// True when the candidate's card types include the type the resolving
    /// source chose via `Effect::ChooseCardTypeForSource` (World Queller's
    /// "each player sacrifices a permanent of their choice of that type").
    /// Falls back to "no match" when the source hasn't chosen one.
    IsSourceChosenCardType,
    /// True when the candidate shares the creature type the resolving source
    /// chose via `Effect::NameCreatureType` (Belbe's Portal). Changeling
    /// satisfies any type; no match when nothing was chosen.
    IsSourceChosenCreatureType,
    /// The candidate's mana value is ≤ the number of permanents matching
    /// `inner` that the evaluating player controls (Lay Down Arms: "…number of
    /// Plains you control").
    ManaValueAtMostControlledCount(std::sync::Arc<SelectionRequirement>),
    /// "with mana value less than or equal to the number of cards in your
    /// hand" (Rending Vines). Counts the *evaluating controller's* hand, not
    /// the candidate's owner's.
    ManaValueAtMostControllerHand,
    /// The candidate's mana value is ≤ the number of cards in its controller's
    /// graveyard (Drown in the Loch). Works on stack spells and permanents
    /// alike, since both carry a `controller`.
    ManaValueAtMostControllerGraveyard,
    /// "…whose controller has N or more cards in their graveyard" (Lullmage's
    /// Domination).
    ControllerGraveyardAtLeast(u32),
    /// A double-faced card (CR 712.1): one carrying a back-face
    /// `CardDefinition`, or a permanent showing its back face (transformed —
    /// Tetzin's "double-faced artifact", The Golden-Gear Colossus's target).
    HasBackFace,
    /// True when the candidate is a preparation card — a creature
    /// carrying an inset prepare spell (`prepare_spell.is_some()`).
    /// Enforces the SOS Prepare reminder "(Only creatures with prepare
    /// spells can become prepared.)" on Biblioplex Tomekeeper /
    /// Skycoach Waypoint's target filters.
    HasPrepareSpell,
    /// CR 310.9e — a battle whose protector is an opponent of the evaluating
    /// player ("each battle they protect", Joyful Stormsculptor).
    ProtectedByOpponent,
    /// "Battle that player protects" (Rampaging Raptor): the player the event named.
    ProtectedByTriggerPlayer,
    And(std::sync::Arc<SelectionRequirement>, std::sync::Arc<SelectionRequirement>),
    Or(std::sync::Arc<SelectionRequirement>, std::sync::Arc<SelectionRequirement>),
    Not(std::sync::Arc<SelectionRequirement>),
    /// CR 601.3e — "cast a [filter] spell from among [cards]": a card some face of which is such a spell, for a seat that is
    /// asked which (`game/free_face.rs`); its front alone for one that isn't. As the filter of what an immediate cast casts,
    /// the faces it allows.
    CastAs(std::sync::Arc<SelectionRequirement>),
    /// The player the effect's source is attached to, as a player target — a
    /// Curse's "target players other than that player" is
    /// `Player.and(Not(SourceEnchantedPlayer))` (Curse of Surveillance).
    SourceEnchantedPlayer,
    /// CR 601.2c — "any number of target creature cards with total power N or
    /// less" (Reunion of the House, Nethroi): the power sibling of
    /// [`SlotsTotalManaValueAtMost`](Self::SlotsTotalManaValueAtMost), read off
    /// each card as it is (a card in a graveyard: its printed power).
    SlotsTotalPowerAtMost(u32),
    /// CR 303.4a — an Aura whose enchant filter is exactly "enchant creature"
    /// (Tallowisp's search, Rootwater Shaman's flash): not "enchant creature
    /// you control" or "enchant artifact creature". A printed characteristic.
    AuraWithEnchantCreature,
}

impl SelectionRequirement {
    /// The filter less a trailing cast-only leaf (`And(f, TappedAsCastTarget)`
    /// → `f`): what the target must still satisfy at resolution (CR 601.2c,
    /// 608.2b) and what "enchant ___" means (CR 303.4a). A mana value held
    /// against what the cost sacrificed is settled once that is paid.
    pub fn without_cast_only(&self) -> &SelectionRequirement {
        match self {
            SelectionRequirement::And(f, cast) if matches!(
                **cast,
                SelectionRequirement::TappedAsCastTarget
                    | SelectionRequirement::ManaValueLessThanOneAmong(_)
                    | SelectionRequirement::ManaValueOneAboveOneAmong(_)
            ) => f,
            f => f,
        }
    }

    /// `Any`, as a function so it can be a `#[serde(default)]` for filter
    /// fields added to existing effect variants.
    pub fn any() -> Self {
        SelectionRequirement::Any
    }

    /// CR 115.3 — one instance of "target" over several slots: this filter for a slot that must
    /// differ from every slot in `earlier`.
    pub fn unlike_slots(self, earlier: std::ops::Range<u8>) -> Self {
        earlier.fold(self, |f, slot| f.and(Self::OtherThanTargetSlot(slot)))
    }

    /// CR 115.4 — "any target": a creature, player, planeswalker, or battle.
    pub fn any_target() -> Self {
        Self::Creature
            .or(Self::Player)
            .or(Self::Planeswalker)
            .or(Self::HasCardType(CardType::Battle))
    }

    /// CR 700.6 — "historic": an artifact, a legendary, or a Saga.
    pub fn historic() -> Self {
        Self::Artifact
            .or(Self::HasSupertype(Supertype::Legendary))
            .or(Self::HasEnchantmentSubtype(EnchantmentSubtype::Saga))
    }

    pub fn and(self, other: Self) -> Self {
        Self::And(std::sync::Arc::new(self), std::sync::Arc::new(other))
    }
    pub fn or(self, other: Self) -> Self {
        Self::Or(std::sync::Arc::new(self), std::sync::Arc::new(other))
    }
    pub fn negate(self) -> Self {
        Self::Not(std::sync::Arc::new(self))
    }
    /// [`Self::CastAs`]: a card that may be cast as such a spell.
    pub fn as_a_spell(self) -> Self {
        Self::CastAs(std::sync::Arc::new(Self::Nonland.and(self)))
    }

    /// This filter, restricted to a card in your graveyard. The filter language
    /// has no implicit zone: `legal_targets_for_filter` applies a requirement
    /// to every zone the effect reaches, so a zone-free reanimation filter also
    /// matches permanents, exiled cards and opponents' graveyards. See
    /// `core_rules::target_walkers::offboard_gate`.
    pub fn from_your_graveyard(self) -> Self {
        Self::InYourGraveyard.and(self)
    }

    /// This filter, restricted to a card in **any** graveyard — the
    /// "from a graveyard" wording (Reanimate, Animate Dead).
    pub fn from_any_graveyard(self) -> Self {
        Self::InGraveyard.and(self)
    }

    /// Rewrite every `IsSource` atom to a constant. Used when a filter is
    /// evaluated against a card that has already left the battlefield, where
    /// the "is this the granting source?" answer is known up front but the
    /// card-only evaluator can't look it up (CR 603.10a death LKI).
    pub fn resolve_is_source(&self, is_source: bool) -> Self {
        match self {
            Self::IsSource => {
                if is_source { Self::Any } else { Self::Any.negate() }
            }
            Self::And(a, b) => a.resolve_is_source(is_source).and(b.resolve_is_source(is_source)),
            Self::Or(a, b) => a.resolve_is_source(is_source).or(b.resolve_is_source(is_source)),
            Self::Not(a) => a.resolve_is_source(is_source).negate(),
            other => other.clone(),
        }
    }

    /// CR 611.2c — bind a live lock's slot reads to the resolved targets:
    /// `SameControllerAsTargetSlot(n)` becomes `ControlledBySeat` (or nothing
    /// when the slot is gone); a top-level `OtherThanTargetSlot(n)` conjunct
    /// moves that card into `except` (Mark for Death's "other creatures").
    pub fn bind_target_slots(
        &self,
        seat_of: &dyn Fn(u8) -> Option<u8>,
        card_of: &dyn Fn(u8) -> Option<CardId>,
        except: &mut Vec<CardId>,
    ) -> Self {
        match self {
            Self::SameControllerAsTargetSlot(n) => match seat_of(*n) {
                Some(seat) => Self::ControlledBySeat(seat),
                None => Self::Any.negate(),
            },
            Self::OtherThanTargetSlot(n) => {
                except.extend(card_of(*n));
                Self::Any
            }
            // The player a `ForEach` is at (Stand or Fall).
            Self::ControlledByTriggerPlayer => match seat_of(u8::MAX) {
                Some(seat) => Self::ControlledBySeat(seat),
                None => Self::Any.negate(),
            },
            Self::And(a, b) => a.bind_target_slots(seat_of, card_of, except).and(b.bind_target_slots(seat_of, card_of, except)),
            other => other.clone(),
        }
    }

    /// Concretize `NamedBySource` against the source's chosen card name
    /// (`HasName`, or "matches nothing" when nothing was named), recursing
    /// through And/Or/Not. CR 702.106 hidden agenda.
    pub fn resolve_named_by_source(&self, name: Option<&str>) -> Self {
        match self {
            Self::NamedBySource => match name {
                Some(n) => Self::HasName(n.to_string()),
                None => Self::Not(std::sync::Arc::new(Self::Any)),
            },
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_named_by_source(name)),
                std::sync::Arc::new(b.resolve_named_by_source(name)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_named_by_source(name)),
                std::sync::Arc::new(b.resolve_named_by_source(name)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_named_by_source(name))),
            other => other.clone(),
        }
    }

    /// Is `leaf` anywhere in this And / Or / Not tree?
    pub fn mentions(&self, leaf: &Self) -> bool {
        match self {
            Self::And(a, b) | Self::Or(a, b) => a.mentions(leaf) || b.mentions(leaf),
            Self::Not(a) => a.mentions(leaf),
            _ => self == leaf,
        }
    }

    /// True when this requirement tree has a `NameNotedForSource` leaf, so a
    /// source-blind matcher knows it must resolve the notes first.
    pub fn mentions_noted_names(&self) -> bool {
        match self {
            Self::NameNotedForSource => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_noted_names() || b.mentions_noted_names()
            }
            Self::Not(inner) => inner.mentions_noted_names(),
            _ => false,
        }
    }

    /// Concretize `NameNotedForSource` against the names the controller
    /// noted for the source (CR 905.2b) — an `Or` chain of `HasName`, or
    /// "matches nothing" when no name was noted.
    pub fn resolve_noted_names(&self, names: &[String]) -> Self {
        match self {
            Self::NameNotedForSource => names
                .iter()
                .map(|n| Self::HasName(n.clone()))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_noted_names(names)),
                std::sync::Arc::new(b.resolve_noted_names(names)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_noted_names(names)),
                std::sync::Arc::new(b.resolve_noted_names(names)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_noted_names(names))),
            other => other.clone(),
        }
    }

    /// Does the filter read `SharesCardTypeWithTarget` anywhere?
    pub fn mentions_target_card_types(&self) -> bool {
        match self {
            Self::SharesCardTypeWithTarget => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_target_card_types() || b.mentions_target_card_types(),
            Self::Not(inner) => inner.mentions_target_card_types(),
            _ => false,
        }
    }

    /// Does the filter read `SharesCardTypeWithExiledBySource` anywhere?
    pub fn mentions_exiled_by_source_types(&self) -> bool {
        match self {
            Self::SharesCardTypeWithExiledBySource => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_exiled_by_source_types() || b.mentions_exiled_by_source_types()
            }
            Self::Not(inner) => inner.mentions_exiled_by_source_types(),
            _ => false,
        }
    }

    /// Concretize `SharesCardTypeWithExiledBySource` against the card types of
    /// the cards exiled with the source, for an evaluator that can't see the
    /// source (Cemetery Illuminator's library-top grant).
    pub fn resolve_exiled_by_source_types(&self, types: &[CardType]) -> Self {
        match self {
            Self::SharesCardTypeWithExiledBySource => types
                .iter()
                .map(|t| Self::HasCardType(t.clone()))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_exiled_by_source_types(types)),
                std::sync::Arc::new(b.resolve_exiled_by_source_types(types)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_exiled_by_source_types(types)),
                std::sync::Arc::new(b.resolve_exiled_by_source_types(types)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_exiled_by_source_types(types))),
            other => other.clone(),
        }
    }

    /// Concretize `SharesCardTypeWithTarget` against the target's card types
    /// (an `Or` of `HasCardType`, or "matches nothing"), recursing through
    /// And/Or/Not.
    pub fn resolve_target_card_types(&self, types: &[CardType]) -> Self {
        match self {
            Self::SharesCardTypeWithTarget => types
                .iter()
                .map(|t| Self::HasCardType(t.clone()))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_target_card_types(types)),
                std::sync::Arc::new(b.resolve_target_card_types(types)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_target_card_types(types)),
                std::sync::Arc::new(b.resolve_target_card_types(types)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_target_card_types(types))),
            other => other.clone(),
        }
    }

    /// Does this tree compare a permanent with a target slot's controller, or
    /// with the target itself?
    pub fn mentions_target_slot(&self) -> bool {
        match self {
            Self::SameControllerAsTargetSlot(_)
            | Self::DifferentControllerFromTargetSlot(_)
            | Self::OtherThanTargetSlot(_) => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_target_slot() || b.mentions_target_slot(),
            Self::Not(inner) => inner.mentions_target_slot(),
            _ => false,
        }
    }

    /// Bind those comparisons to what each slot holds, `(object, controller)`:
    /// an untargeted "another permanent with the same controller" (Glamer
    /// Spinners) is read as the effect resolves, when no slot is being chosen.
    pub fn resolve_target_slots(&self, slots: &[(Option<CardId>, u8)]) -> Self {
        let arc = std::sync::Arc::new;
        match self {
            Self::SameControllerAsTargetSlot(n) => {
                slots.get(usize::from(*n)).map_or(Self::Not(arc(Self::Any)), |&(_, seat)| Self::ControlledBySeat(seat))
            }
            Self::DifferentControllerFromTargetSlot(n) => slots
                .get(usize::from(*n))
                .map_or(Self::Any, |&(_, seat)| Self::Not(arc(Self::ControlledBySeat(seat)))),
            Self::OtherThanTargetSlot(n) => slots
                .get(usize::from(*n))
                .and_then(|&(id, _)| id)
                .map_or(Self::Any, |id| Self::Not(arc(Self::IsObject(id)))),
            Self::And(a, b) => Self::And(arc(a.resolve_target_slots(slots)), arc(b.resolve_target_slots(slots))),
            Self::Or(a, b) => Self::Or(arc(a.resolve_target_slots(slots)), arc(b.resolve_target_slots(slots))),
            Self::Not(inner) => Self::Not(arc(inner.resolve_target_slots(slots))),
            other => other.clone(),
        }
    }

    /// Concretize `SameNameAsTarget` against the effect's target name
    /// (`HasName`, or "matches nothing" with no target), recursing through
    /// And/Or/Not. Pack Hunt.
    pub fn resolve_target_name(&self, name: Option<&str>) -> Self {
        match self {
            Self::SameNameAsTarget => match name {
                Some(n) => Self::HasName(n.to_string()),
                None => Self::Not(std::sync::Arc::new(Self::Any)),
            },
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_target_name(name)),
                std::sync::Arc::new(b.resolve_target_name(name)),
            ),
            Self::Or(a, b) => {
                Self::Or(std::sync::Arc::new(a.resolve_target_name(name)), std::sync::Arc::new(b.resolve_target_name(name)))
            }
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_target_name(name))),
            other => other.clone(),
        }
    }

    /// Concretize `SameNameAsACreatureYouControl` against those creatures'
    /// names (`HasName` each; "matches nothing" with none), recursing through
    /// And/Or/Not. The library search is source-blind (Pattern Matcher).
    pub fn resolve_same_name_creature(&self, names: &[String]) -> Self {
        match self {
            Self::SameNameAsACreatureYouControl => names
                .iter()
                .map(|n| Self::HasName(n.clone()))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_same_name_creature(names)),
                std::sync::Arc::new(b.resolve_same_name_creature(names)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_same_name_creature(names)),
                std::sync::Arc::new(b.resolve_same_name_creature(names)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_same_name_creature(names))),
            other => other.clone(),
        }
    }

    /// Does this tree name [`SameNameAsACreatureYouControl`](Self::SameNameAsACreatureYouControl)?
    pub fn mentions_same_name_creature(&self) -> bool {
        match self {
            Self::SameNameAsACreatureYouControl => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_same_name_creature() || b.mentions_same_name_creature(),
            Self::Not(inner) => inner.mentions_same_name_creature(),
            _ => false,
        }
    }

    /// Does this tree name [`SameNameAsTarget`](Self::SameNameAsTarget)?
    pub fn mentions_target_name(&self) -> bool {
        match self {
            Self::SameNameAsTarget => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_target_name() || b.mentions_target_name(),
            Self::Not(inner) => inner.mentions_target_name(),
            _ => false,
        }
    }

    /// Does this tree name [`SharesCreatureTypeWithSource`](Self::SharesCreatureTypeWithSource)?
    pub fn mentions_source_creature_types(&self) -> bool {
        match self {
            Self::SharesCreatureTypeWithSource => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_source_creature_types() || b.mentions_source_creature_types()
            }
            Self::Not(inner) => inner.mentions_source_creature_types(),
            _ => false,
        }
    }

    /// Does this ask the matched object's own color?
    pub fn reads_own_color(&self) -> bool {
        match self {
            Self::And(a, b) | Self::Or(a, b) => a.reads_own_color() || b.reads_own_color(),
            Self::Not(inner) => inner.reads_own_color(),
            other => other.colorless_answer().is_some(),
        }
    }

    /// This filter as a colorless object answers it (Ghostly Flame).
    pub fn as_if_colorless(&self) -> Self {
        let arc = std::sync::Arc::new;
        match self {
            Self::And(a, b) => Self::And(arc(a.as_if_colorless()), arc(b.as_if_colorless())),
            Self::Or(a, b) => Self::Or(arc(a.as_if_colorless()), arc(b.as_if_colorless())),
            Self::Not(inner) => Self::Not(arc(inner.as_if_colorless())),
            other => match other.colorless_answer() {
                Some(true) => Self::Any,
                Some(false) => Self::Not(arc(Self::Any)),
                None => other.clone(),
            },
        }
    }

    fn colorless_answer(&self) -> Option<bool> {
        match self {
            Self::Colorless => Some(true),
            Self::HasColor(_)
            | Self::HasChosenColorOfSource
            | Self::SharesColorWithManaSpent
            | Self::Multicolored
            | Self::Monocolored => Some(false),
            _ => None,
        }
    }

    /// Concretize `SharesColorWithSource` against the source's colours: an `Or`
    /// of `HasColor`, "matches nothing" for a colourless source.
    pub fn resolve_source_colors(&self, colors: &[Color]) -> Self {
        match self {
            Self::SharesColorWithSource => colors
                .iter()
                .map(|c| Self::HasColor(*c))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.resolve_source_colors(colors)), std::sync::Arc::new(b.resolve_source_colors(colors))),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.resolve_source_colors(colors)), std::sync::Arc::new(b.resolve_source_colors(colors))),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_source_colors(colors))),
            other => other.clone(),
        }
    }

    /// Does this tree name [`SharesColorWithSource`](Self::SharesColorWithSource)?
    pub fn mentions_source_colors(&self) -> bool {
        match self {
            Self::SharesColorWithSource => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_source_colors() || b.mentions_source_colors(),
            Self::Not(inner) => inner.mentions_source_colors(),
            _ => false,
        }
    }

    /// Concretize `SharesCreatureTypeWithSource` against the source's types:
    /// an `Or` of `HasCreatureType` over them, `Any` for a changeling source,
    /// and "matches nothing" for a source with no creature type. Recurses
    /// through And/Or/Not. Heirloom Blade.
    pub fn resolve_source_creature_types(&self, types: &[CreatureType], changeling: bool) -> Self {
        match self {
            Self::SharesCreatureTypeWithSource => {
                if changeling {
                    Self::Any
                } else {
                    types
                        .iter()
                        .map(|t| Self::HasCreatureType(*t))
                        .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                        .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any)))
                }
            }
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_source_creature_types(types, changeling)),
                std::sync::Arc::new(b.resolve_source_creature_types(types, changeling)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_source_creature_types(types, changeling)),
                std::sync::Arc::new(b.resolve_source_creature_types(types, changeling)),
            ),
            Self::Not(inner) => {
                Self::Not(std::sync::Arc::new(inner.resolve_source_creature_types(types, changeling)))
            }
            other => other.clone(),
        }
    }

    /// Concretize `IsSourceChosenCreatureType` against the source's stamped
    /// choice (`HasCreatureType(ct)`, or "matches nothing" when unchosen),
    /// recursing through And/Or/Not. Belbe's Portal.
    pub fn resolve_chosen_creature_type(&self, chosen: Option<CreatureType>) -> Self {
        match self {
            Self::IsSourceChosenCreatureType => match chosen {
                Some(ct) => Self::HasCreatureType(ct),
                None => Self::Not(std::sync::Arc::new(Self::Any)),
            },
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_chosen_creature_type(chosen)),
                std::sync::Arc::new(b.resolve_chosen_creature_type(chosen)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_chosen_creature_type(chosen)),
                std::sync::Arc::new(b.resolve_chosen_creature_type(chosen)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_chosen_creature_type(chosen))),
            other => other.clone(),
        }
    }

    /// Concretize `HasChosenColorOfSource` against the source's stamped colour
    /// (`HasColor(c)`, or "matches nothing" when unchosen), recursing through
    /// And/Or/Not — for a walker that has no source (a departed damage dealer
    /// read by Circle of Affliction).
    pub fn resolve_chosen_color(&self, chosen: Option<crate::mana::Color>) -> Self {
        match self {
            Self::HasChosenColorOfSource => match chosen {
                Some(c) => Self::HasColor(c),
                None => Self::Not(std::sync::Arc::new(Self::Any)),
            },
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.resolve_chosen_color(chosen)), std::sync::Arc::new(b.resolve_chosen_color(chosen))),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.resolve_chosen_color(chosen)), std::sync::Arc::new(b.resolve_chosen_color(chosen))),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_chosen_color(chosen))),
            other => other.clone(),
        }
    }

    /// Does a `DamagedBySourceThisTurn` leaf sit under the And/Or/Not spine?
    pub fn mentions_damaged_by_source(&self) -> bool {
        match self {
            Self::DamagedBySourceThisTurn => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_damaged_by_source() || b.mentions_damaged_by_source(),
            Self::Not(a) => a.mentions_damaged_by_source(),
            _ => false,
        }
    }

    /// The same tree with every `DamagedBySourceThisTurn` leaf answered `hit`
    /// — for a sourceless walk over a card whose damage record was read already.
    pub fn bind_damaged_by_source(&self, hit: bool) -> Self {
        match self {
            Self::DamagedBySourceThisTurn if hit => Self::Any,
            Self::DamagedBySourceThisTurn => Self::Not(std::sync::Arc::new(Self::Any)),
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.bind_damaged_by_source(hit)), std::sync::Arc::new(b.bind_damaged_by_source(hit))),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.bind_damaged_by_source(hit)), std::sync::Arc::new(b.bind_damaged_by_source(hit))),
            Self::Not(a) => Self::Not(std::sync::Arc::new(a.bind_damaged_by_source(hit))),
            other => other.clone(),
        }
    }

    /// The cap of a `SlotsTotalPowerAtMost` atom in this tree (through `And`).
    pub fn slots_total_power_cap(&self) -> Option<u32> {
        match self {
            Self::SlotsTotalPowerAtMost(n) => Some(*n),
            Self::And(a, b) => a.slots_total_power_cap().or_else(|| b.slots_total_power_cap()),
            _ => None,
        }
    }

    /// The cap of a `SlotsTotalManaValueAtMost` / `…AtMostX` atom in this tree
    /// (through `And`), with `x` for the X form — `None` when the filter has no
    /// total-mana-value budget.
    pub fn slots_total_mana_value_cap(&self, x: u32) -> Option<u32> {
        match self {
            Self::SlotsTotalManaValueAtMost(n) => Some(*n),
            Self::SlotsTotalManaValueAtMostX => Some(x),
            Self::And(a, b) => a.slots_total_mana_value_cap(x).or_else(|| b.slots_total_mana_value_cap(x)),
            _ => None,
        }
    }

    /// Does this tree carry any leaf that [`resolve_x`](Self::resolve_x) or
    /// [`resolve_converge`](Self::resolve_converge) would rewrite? Both return
    /// `Self`, so on a tree naming neither they deep-clone it for nothing (PERF
    /// `(-358)`); a caller that only needs `&SelectionRequirement` asks this
    /// first and borrows.
    ///
    /// ⚠ The leaf list must match the two rewriters' arms. The callers
    /// `debug_assert_eq!` the rewrite on the borrowed path, so a leaf missing
    /// here fails loudly instead of leaving a filter unresolved.
    pub fn names_x_or_converge(&self) -> bool {
        match self {
            Self::ManaValueAtMostXFromCost
            | Self::ManaValueExactlyXFromCost
            | Self::WithFewerCountersThanX(_)
            | Self::PowerAtMostXFromCost
            | Self::PowerExactlyXFromCost
            | Self::PowerPlusToughnessExactlyXFromCost
            | Self::ToughnessAtMostXFromCost
            | Self::SlotsTotalManaValueAtMostX
            | Self::ManaValueAtMostConverged => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.names_x_or_converge() || b.names_x_or_converge()
            }
            Self::Not(inner) | Self::CastAs(inner) => inner.names_x_or_converge(),
            _ => false,
        }
    }

    /// Replace X-dependent atoms with concrete values
    /// (`ManaValueAtMostXFromCost` → `ManaValueAtMost(x)`), recursing through
    /// And/Or/Not. Called by `Effect::Search` with the resolving spell's paid X
    /// (Chord of Calling, CR 601.2b).
    pub fn resolve_x(&self, x: u32) -> Self {
        match self {
            Self::ManaValueAtMostXFromCost => Self::ManaValueAtMost(x),
            Self::SlotsTotalManaValueAtMostX => Self::SlotsTotalManaValueAtMost(x),
            Self::ManaValueExactlyXFromCost => Self::ManaValueExactly(x),
            Self::WithFewerCountersThanX(kind) => Self::Not(std::sync::Arc::new(Self::WithCounterAtLeast(*kind, x))),
            Self::PowerAtMostXFromCost => Self::PowerAtMost(x as i32),
            Self::PowerExactlyXFromCost => {
                Self::And(std::sync::Arc::new(Self::PowerAtMost(x as i32)), std::sync::Arc::new(Self::PowerAtLeast(x as i32)))
            }
            Self::ToughnessAtMostXFromCost => Self::ToughnessAtMost(x as i32),
            Self::PowerPlusToughnessExactlyXFromCost => Self::And(
                std::sync::Arc::new(Self::PowerPlusToughnessAtMost(x as i32)),
                std::sync::Arc::new(Self::Not(std::sync::Arc::new(Self::PowerPlusToughnessAtMost(x as i32 - 1)))),
            ),
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.resolve_x(x)), std::sync::Arc::new(b.resolve_x(x))),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.resolve_x(x)), std::sync::Arc::new(b.resolve_x(x))),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_x(x))),
            Self::CastAs(inner) => Self::CastAs(std::sync::Arc::new(inner.resolve_x(x))),
            other => other.clone(),
        }
    }

    /// True when the filter reads [`Self::SameNameAsExiledWithSource`] — a
    /// source-blind matcher (a library search) concretizes it first with
    /// [`Self::resolve_exiled_names`].
    pub fn mentions_exiled_names(&self) -> bool {
        match self {
            Self::SameNameAsExiledWithSource => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_exiled_names() || b.mentions_exiled_names(),
            Self::Not(inner) => inner.mentions_exiled_names(),
            _ => false,
        }
    }

    /// [`Self::SameNameAsExiledWithSource`] as the names `names` of the cards
    /// exiled with the source (Omenpath Journey's "different names").
    pub fn resolve_exiled_names(&self, names: &[&str]) -> Self {
        match self {
            Self::SameNameAsExiledWithSource => names
                .iter()
                .map(|n| Self::HasName((*n).to_string()))
                .reduce(|a, b| Self::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
                .unwrap_or_else(|| Self::Not(std::sync::Arc::new(Self::Any))),
            Self::And(a, b) => {
                Self::And(std::sync::Arc::new(a.resolve_exiled_names(names)), std::sync::Arc::new(b.resolve_exiled_names(names)))
            }
            Self::Or(a, b) => {
                Self::Or(std::sync::Arc::new(a.resolve_exiled_names(names)), std::sync::Arc::new(b.resolve_exiled_names(names)))
            }
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_exiled_names(names))),
            other => other.clone(),
        }
    }

    /// Concretize `ManaValueAtMostSourcePower` against the source's power
    /// (Velomachus Lorehold's "with mana value less than or equal to this
    /// creature's power"), so source-less card matchers (library walks)
    /// evaluate a plain `ManaValueAtMost`. Same shape as `resolve_x`.
    pub fn resolve_source_power(&self, power: i32) -> Self {
        match self {
            Self::ManaValueAtMostSourcePower => Self::ManaValueAtMost(power.max(0) as u32),
            Self::ManaValueLessThanSourcePower if power >= 1 => Self::ManaValueAtMost((power - 1) as u32),
            Self::ManaValueLessThanSourcePower => Self::Not(std::sync::Arc::new(Self::Any)),
            // Shadowfax's "creature card with lesser power" from hand.
            Self::PowerLessThanSource => Self::PowerAtMost(power - 1),
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_source_power(power)),
                std::sync::Arc::new(b.resolve_source_power(power)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_source_power(power)),
                std::sync::Arc::new(b.resolve_source_power(power)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_source_power(power))),
            other => other.clone(),
        }
    }

    /// True when the filter requires a card in an off-board zone (graveyard /
    /// exile). Such targets have no board entity, so UIs gather the pick
    /// through a card-list modal instead of the targeting cursor. Recurses
    /// through And/Or; a `Not` of a zone requirement doesn't demand the zone.
    pub fn mentions_offboard_zone(&self) -> bool {
        match self {
            Self::InGraveyard
            | Self::InYourGraveyard
            | Self::InOpponentGraveyard
            | Self::InExile
            // "a card exiled with this" is in exile by definition.
            | Self::ExiledWithSource
            | Self::OnTopOfLibrary => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_offboard_zone() || b.mentions_offboard_zone()
            }
            _ => false,
        }
    }

    /// Does the filter ask for a spell on the stack ("counter target creature spell")?
    pub fn mentions_the_stack(&self) -> bool {
        match self {
            Self::IsSpellOnStack => true,
            Self::And(a, b) => a.mentions_the_stack() || b.mentions_the_stack(),
            Self::Or(a, b) => a.mentions_the_stack() && b.mentions_the_stack(),
            _ => false,
        }
    }

    /// CR 109.2 — "target creature", "target artifact", "target nonland …":
    /// the filter names a kind of permanent and no zone, so it is a permanent.
    /// "Target creature card from your graveyard" names its zone
    /// (`scripts/audit_target_zone.py`); a bare `Any` or "instant or sorcery"
    /// could be a card anywhere, and is not.
    pub fn is_board_only(&self) -> bool {
        !self.mentions_offboard_zone() && self.names_permanent_kind()
    }

    fn names_permanent_kind(&self) -> bool {
        match self {
            Self::Permanent
            | Self::Creature
            | Self::Artifact
            | Self::Enchantment
            | Self::Planeswalker
            | Self::Land
            | Self::Nonland
            // CR 109.2 — so does a subtype: "target Vehicle", "target Goblin".
            | Self::HasCreatureType(_)
            | Self::HasArtifactSubtype(_)
            | Self::HasEnchantmentSubtype(_)
            | Self::HasLandType(_)
            | Self::HasPlaneswalkerType(_)
            | Self::IsBasicLand
            | Self::IsNonbasicLand
            // "Target spell or permanent".
            | Self::IsSpellOnStack
            // "Any target" (CR 115.4): a player is no card either.
            | Self::Player
            | Self::OpponentPlayer => true,
            Self::HasCardType(t) => !matches!(t, CardType::Instant | CardType::Sorcery | CardType::Kindred),
            Self::And(a, b) => a.names_permanent_kind() || b.names_permanent_kind(),
            Self::Or(a, b) => a.names_permanent_kind() && b.names_permanent_kind(),
            _ => false,
        }
    }

    /// True when the filter reads a permanent's tap state anywhere in its
    /// tree (Augusta, Dean of Order's "other untapped creatures"): a tap or
    /// an untap alone can move a permanent in or out of it. Recurses through
    /// And/Or/Not.
    pub fn mentions_tap_state(&self) -> bool {
        match self {
            Self::Tapped | Self::Untapped => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_tap_state() || b.mentions_tap_state(),
            Self::Not(inner) => inner.mentions_tap_state(),
            _ => false,
        }
    }

    /// True when no match can be controlled by the evaluating player — an
    /// `And` holding `ControlledByOpponent` or `Not(ControlledByYou)` ("target
    /// creature you don't control"). An `Or` qualifies only if both arms do.
    pub fn excludes_your_side(&self) -> bool {
        match self {
            Self::ControlledByOpponent => true,
            Self::Not(inner) => matches!(**inner, Self::ControlledByYou),
            Self::And(a, b) => a.excludes_your_side() || b.excludes_your_side(),
            Self::Or(a, b) => a.excludes_your_side() && b.excludes_your_side(),
            _ => false,
        }
    }

    /// The mirror of [`excludes_your_side`](Self::excludes_your_side): true
    /// when every match must be the evaluating player's own ("target land you
    /// control") — an `And` holding `ControlledByYou`. An `Or` qualifies only
    /// if both arms do.
    pub fn excludes_opponents_side(&self) -> bool {
        match self {
            // A card in your own graveyard is your side (Anikthea's "from your
            // graveyard" copy is friendly, not graveyard hate).
            Self::ControlledByYou | Self::InYourGraveyard => true,
            Self::And(a, b) => a.excludes_opponents_side() || b.excludes_opponents_side(),
            Self::Or(a, b) => a.excludes_opponents_side() && b.excludes_opponents_side(),
            _ => false,
        }
    }

    /// True when every match must be controlled by an opponent ("enchant
    /// creature an opponent controls") — an `And` holding
    /// `ControlledByOpponent`. An `Or` qualifies only if both arms do.
    pub fn mentions_controlled_by_opponent(&self) -> bool {
        match self {
            Self::ControlledByOpponent => true,
            Self::And(a, b) => a.mentions_controlled_by_opponent() || b.mentions_controlled_by_opponent(),
            Self::Or(a, b) => a.mentions_controlled_by_opponent() && b.mentions_controlled_by_opponent(),
            _ => false,
        }
    }

    /// True when every match must be controlled by the filter's controller
    /// ("target creature you control") — the `ControlledByYou` sibling of
    /// [`Self::mentions_controlled_by_opponent`].
    pub fn mentions_controlled_by_you(&self) -> bool {
        match self {
            Self::ControlledByYou => true,
            Self::And(a, b) => a.mentions_controlled_by_you() || b.mentions_controlled_by_you(),
            Self::Or(a, b) => a.mentions_controlled_by_you() && b.mentions_controlled_by_you(),
            _ => false,
        }
    }

    /// True when the filter holds an atom answered against the ability's
    /// source (its chosen color, its exiled card, its host) — the atoms the
    /// source-less card walker answers `false`. Recurses through And/Or/Not.
    /// "Unless a [filter] also attacks" (Scarred Puma), written `CanAttackOnlyIfYouControl` of an
    /// attacking creature: the partner's own filter, to be asked of the declared batch.
    pub fn attack_partner(&self) -> Option<Self> {
        fn strip(r: &SelectionRequirement, found: &mut bool) -> Option<SelectionRequirement> {
            match r {
                SelectionRequirement::IsAttacking => {
                    *found = true;
                    None
                }
                SelectionRequirement::OtherThanSource => None,
                SelectionRequirement::And(a, b) => match (strip(a, found), strip(b, found)) {
                    (Some(a), Some(b)) => Some(a.and(b)),
                    (a, b) => a.or(b),
                },
                r => Some(r.clone()),
            }
        }
        let mut found = false;
        let rest = strip(self, &mut found);
        found.then(|| rest.unwrap_or(Self::Any))
    }

    pub fn mentions_source_context(&self) -> bool {
        match self {
            Self::HasChosenColorOfSource
            | Self::HasChosenLandTypeOfSource
            | Self::SharesColorWithExiledBySource
            | Self::SameNameAsExiledWithSource
            | Self::SharesNameWithSource
            | Self::NameChosenForSource
            | Self::SharesColorWithAttachedHost
            | Self::SharesCreatureTypeWithAttachedHost
            | Self::SharesCreatureTypeWithSource
            | Self::SharesColorWithSource => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_source_context() || b.mentions_source_context(),
            Self::Not(a) => a.mentions_source_context(),
            _ => false,
        }
    }

    /// True when the filter reads the triggering object
    /// (`OtherThanTriggerSubject`), so the trigger paths stamp it first.
    pub fn mentions_trigger_subject(&self) -> bool {
        match self {
            Self::OtherThanTriggerSubject
            | Self::ToughnessLessThanTriggerSubject
            | Self::ManaValueEqualsTriggerSubject
            | Self::SameNameAsTriggerSubject
            | Self::SharesCardTypeWithTriggerSubject
            | Self::ControlledByOtherThanTriggerSubjects
            | Self::ControlledByOpponentOfTriggerSubjects
            | Self::ControlledByTriggerSubjectsDefender => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_trigger_subject() || b.mentions_trigger_subject(),
            Self::Not(a) => a.mentions_trigger_subject(),
            _ => false,
        }
    }

    /// True when the filter names an ability on the stack (CR 115.1) — the
    /// candidates `GameState::stack_ability_targets` walks.
    pub fn mentions_stack_ability(&self) -> bool {
        match self {
            Self::HasAbilityOnStack | Self::HasTriggeredAbilityOnStack | Self::AbilityTargetsMatching(_) => true,
            Self::And(a, b) | Self::Or(a, b) => a.mentions_stack_ability() || b.mentions_stack_ability(),
            _ => false,
        }
    }

    /// An atom only a spell on the stack satisfies as a target — the auto-target
    /// walker's stack-spell gate. One list, so a new `Spell*` atom can't be seen
    /// by the filter and missed by the walk (Rebuff the Wicked's `SpellTargetsMatching`).
    pub fn is_stack_spell_atom(&self) -> bool {
        matches!(
            self,
            Self::IsSpellOnStack
                | Self::SpellTargetsControllerOrControlled
                | Self::SpellTargetsCreature
                | Self::SpellTargetsMatching(_)
                | Self::SpellWouldDestroyALandYouControl
                | Self::FaceDownCreatureCard
                | Self::SpellTargetsOnlySource
                | Self::SpellWithSingleTarget
                | Self::SpellTargetsSinglePermanentOrPlayer
                | Self::SpellTargetsOnlyOneCreature
                | Self::SpellTargetsOnlyOneOpponentOrTheirs
                | Self::SpellWithAnyTarget
                | Self::SpellNotCastFromHand
                | Self::SpellNoManaSpent
        )
    }

    /// Whether an And/Or of the filter names an `is_stack_spell_atom` — the gate
    /// both target walkers (auto picker and UI enumeration) ask before walking
    /// stack spells.
    pub fn mentions_stack_spell(&self) -> bool {
        match self {
            Self::And(a, b) | Self::Or(a, b) => a.mentions_stack_spell() || b.mentions_stack_spell(),
            _ => self.is_stack_spell_atom(),
        }
    }

    /// True when the filter can match an object on the stack (a spell or an
    /// ability) — candidates no battlefield/graveyard/exile walk sees.
    /// Recurses through And/Or/Not.
    pub fn mentions_stack_object(&self) -> bool {
        match self {
            Self::IsSpellOnStack
            | Self::HasAbilityOnStack
            | Self::HasTriggeredAbilityOnStack
            | Self::HasSpellSubtype(_)
            | Self::SpellTargetsControllerOrControlled
            | Self::SpellTargetsCreature
            | Self::SpellTargetsMatching(_)
            | Self::SpellWouldDestroyALandYouControl
            | Self::SpellTargetsOnlySource
            | Self::SpellWithSingleTarget
            | Self::SpellTargetsSinglePermanentOrPlayer
            | Self::SpellTargetsOnlyOneCreature
            | Self::SpellTargetsOnlyOneOpponentOrTheirs
            | Self::SpellNotCastFromHand
            | Self::SpellNoManaSpent => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_stack_object() || b.mentions_stack_object()
            }
            Self::Not(a) => a.mentions_stack_object(),
            _ => false,
        }
    }

    /// True when the filter has a cross-slot atom
    /// (`SameControllerAsTargetSlot`, `OtherThanTargetSlot`), answered against
    /// the other chosen targets. Asked once per slot so the per-candidate walk
    /// can skip `cross_slot_targets_ok`; almost no filter carries one.
    pub fn mentions_cross_slot(&self) -> bool {
        match self {
            Self::SameControllerAsTargetSlot(_)
            | Self::DifferentControllerFromTargetSlot(_)
            | Self::OtherThanTargetSlot(_)
            | Self::SameToughnessAsTargetSlot(_)
            | Self::ManaValueAtMostTargetSlot(_)
            | Self::PowerAtMostTargetSlot(_)
            | Self::AttachedToTargetSlot(_)
            | Self::SharesCreatureTypeWithTargetSlot(_)
            | Self::SharesNoCreatureTypeWithTargetSlot(_)
            | Self::SharesCardTypeWithTargetSlot(_)
            | Self::NameDiffersFromOtherTargets
            | Self::ManaValueDiffersFromOtherTargets
            | Self::SameGraveyardAsTargetSlot(_)
            | Self::InGraveyardOfTargetSlotController(_)
            | Self::ControlledByOpponentOfTargetSlot(_)
            | Self::ControllerCombatDamagedByTargetSlot(_)
            | Self::SlotsTotalManaValueAtMost(_)
            | Self::SlotsTotalManaValueAtMostX
            | Self::SlotsTotalPowerAtMost(_)
            | Self::TargetsTakeDistinctTypeSlots(_) => true,
            Self::And(a, b) | Self::Or(a, b) => {
                a.mentions_cross_slot() || b.mentions_cross_slot()
            }
            Self::Not(a) => a.mentions_cross_slot(),
            _ => false,
        }
    }

    /// The same filter with every cross-slot atom read as satisfied — for a
    /// resolution-time re-check (CR 608.2b), where the cast's slot scratch
    /// isn't the resolving target list.
    pub fn without_cross_slot(&self) -> Self {
        match self {
            Self::SameControllerAsTargetSlot(_)
            | Self::DifferentControllerFromTargetSlot(_)
            | Self::OtherThanTargetSlot(_)
            | Self::SameToughnessAsTargetSlot(_)
            | Self::ManaValueAtMostTargetSlot(_)
            | Self::PowerAtMostTargetSlot(_)
            | Self::AttachedToTargetSlot(_)
            | Self::SharesCreatureTypeWithTargetSlot(_)
            | Self::SharesNoCreatureTypeWithTargetSlot(_)
            | Self::SharesCardTypeWithTargetSlot(_)
            | Self::NameDiffersFromOtherTargets
            | Self::ManaValueDiffersFromOtherTargets
            | Self::SameGraveyardAsTargetSlot(_)
            | Self::InGraveyardOfTargetSlotController(_)
            | Self::ControlledByOpponentOfTargetSlot(_)
            | Self::ControllerCombatDamagedByTargetSlot(_)
            | Self::SlotsTotalManaValueAtMost(_)
            | Self::SlotsTotalManaValueAtMostX
            | Self::SlotsTotalPowerAtMost(_)
            | Self::TargetsTakeDistinctTypeSlots(_) => Self::Any,
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.without_cross_slot()), std::sync::Arc::new(b.without_cross_slot())),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.without_cross_slot()), std::sync::Arc::new(b.without_cross_slot())),
            // "Not" of a cross atom: leave it to the slot-aware check.
            Self::Not(a) if a.mentions_cross_slot() => Self::Any,
            other => other.clone(),
        }
    }

    /// The same filter with each "target slot N" atom moved to slot N + `by`:
    /// a cast-time mode's own slot 0 is the spell's slot `by` (CR 601.2c).
    pub fn shift_target_slots(&self, by: u8) -> Self {
        let s = |n: &u8| n.saturating_add(by);
        match self {
            Self::SameControllerAsTargetSlot(n) => Self::SameControllerAsTargetSlot(s(n)),
            Self::OtherThanTargetSlot(n) => Self::OtherThanTargetSlot(s(n)),
            Self::SameToughnessAsTargetSlot(n) => Self::SameToughnessAsTargetSlot(s(n)),
            Self::ManaValueAtMostTargetSlot(n) => Self::ManaValueAtMostTargetSlot(s(n)),
            Self::PowerAtMostTargetSlot(n) => Self::PowerAtMostTargetSlot(s(n)),
            Self::AttachedToTargetSlot(n) => Self::AttachedToTargetSlot(s(n)),
            Self::SharesCreatureTypeWithTargetSlot(n) => Self::SharesCreatureTypeWithTargetSlot(s(n)),
            Self::SharesNoCreatureTypeWithTargetSlot(n) => Self::SharesNoCreatureTypeWithTargetSlot(s(n)),
            Self::SharesCardTypeWithTargetSlot(n) => Self::SharesCardTypeWithTargetSlot(s(n)),
            Self::SameGraveyardAsTargetSlot(n) => Self::SameGraveyardAsTargetSlot(s(n)),
            Self::InGraveyardOfTargetSlotController(n) => Self::InGraveyardOfTargetSlotController(s(n)),
            Self::ControllerCombatDamagedByTargetSlot(n) => Self::ControllerCombatDamagedByTargetSlot(s(n)),
            Self::ControlledByOpponentOfTargetSlot(n) => Self::ControlledByOpponentOfTargetSlot(s(n)),
            Self::DifferentControllerFromTargetSlot(n) => Self::DifferentControllerFromTargetSlot(s(n)),
            Self::And(a, b) => Self::And(std::sync::Arc::new(a.shift_target_slots(by)), std::sync::Arc::new(b.shift_target_slots(by))),
            Self::Or(a, b) => Self::Or(std::sync::Arc::new(a.shift_target_slots(by)), std::sync::Arc::new(b.shift_target_slots(by))),
            Self::Not(a) => Self::Not(std::sync::Arc::new(a.shift_target_slots(by))),
            other => other.clone(),
        }
    }

    /// Replace `ManaValueAtMostConverged` with a concrete
    /// `ManaValueAtMost(n)` for the resolving spell's converge count
    /// (Bring to Light), recursing through And/Or/Not.
    pub fn resolve_converge(&self, n: u32) -> Self {
        match self {
            Self::ManaValueAtMostConverged => Self::ManaValueAtMost(n),
            Self::And(a, b) => {
                Self::And(std::sync::Arc::new(a.resolve_converge(n)), std::sync::Arc::new(b.resolve_converge(n)))
            }
            Self::Or(a, b) => {
                Self::Or(std::sync::Arc::new(a.resolve_converge(n)), std::sync::Arc::new(b.resolve_converge(n)))
            }
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_converge(n))),
            Self::CastAs(inner) => Self::CastAs(std::sync::Arc::new(inner.resolve_converge(n))),
            other => other.clone(),
        }
    }

    /// Replace `ManaValueEqualsSourceCounters(kind)` with a concrete
    /// `ManaValueExactly(n)` where `n` is the source's live counter count —
    /// called at effect resolution (Aether Vial's `{T}: put a creature card
    /// with mana value equal to the number of charge counters …`).
    pub fn resolve_source_counters(&self, counts: &dyn Fn(CounterType) -> u32) -> Self {
        match self {
            Self::ManaValueEqualsSourceCounters(kind) => Self::ManaValueExactly(counts(*kind)),
            Self::ManaValueAtMostSourceCounters(kind) => Self::ManaValueAtMost(counts(*kind)),
            // The live-read trio, for a walk that can't see the source.
            Self::ManaValueEqualsCountersOnSource(kind) => Self::ManaValueExactly(counts(*kind)),
            Self::ManaValueAtMostCountersOnSource(kind) => Self::ManaValueAtMost(counts(*kind)),
            Self::ManaValueLessThanCountersOnSource(kind) => match counts(*kind) {
                0 => Self::Not(std::sync::Arc::new(Self::Any)),
                n => Self::ManaValueAtMost(n - 1),
            },
            Self::And(a, b) => Self::And(
                std::sync::Arc::new(a.resolve_source_counters(counts)),
                std::sync::Arc::new(b.resolve_source_counters(counts)),
            ),
            Self::Or(a, b) => Self::Or(
                std::sync::Arc::new(a.resolve_source_counters(counts)),
                std::sync::Arc::new(b.resolve_source_counters(counts)),
            ),
            Self::Not(inner) => Self::Not(std::sync::Arc::new(inner.resolve_source_counters(counts))),
            other => other.clone(),
        }
    }

    /// A short noun for a target matching this filter ("creature", "creature
    /// you control") for prompt and label text (`Effect::effect_short_text`,
    /// the mode picker, trigger prompts). `None` for filters it can't cleanly
    /// name, so callers fall back to "target". Deliberately small: it only
    /// needs the common filters (a modal Abrade reads "destroy target
    /// artifact").
    pub fn target_noun(&self) -> Option<String> {
        use SelectionRequirement as S;
        let base = match self {
            S::Player => "player",
            S::OpponentPlayer => "opponent",
            S::IsSpellOnStack => "spell",
            S::Creature => "creature",
            S::Artifact => "artifact",
            S::Enchantment => "enchantment",
            S::Planeswalker => "planeswalker",
            S::Permanent => "permanent",
            S::Land => "land",
            S::Nonland => "nonland permanent",
            S::Noncreature => "noncreature permanent",
            S::IsBasicLand => "basic land",
            S::IsNonbasicLand => "nonbasic land",
            S::IsToken => "token",
            S::IsCommander => "commander",
            S::HasCreatureType(t) => return Some(spaced(&format!("{t:?}"))),
            S::HasArtifactSubtype(t) => return Some(spaced(&format!("{t:?}"))),
            S::HasEnchantmentSubtype(t) => return Some(spaced(&format!("{t:?}"))),
            S::HasLandType(t) => return Some(spaced(&format!("{t:?}"))),
            S::HasPlaneswalkerType(t) => return Some(format!("{t:?} planeswalker")),
            S::HasCardType(t) => return Some(spaced(&format!("{t:?}")).to_lowercase()),
            // "artifact or enchantment", when both sides have words.
            S::Or(a, b) => {
                let (a, b) = (a.target_noun()?, b.target_noun()?);
                let either = match a.split_once(' ') {
                    // "creature you control or artifact you control".
                    Some((noun, rest)) if b.ends_with(rest) => format!("{noun} or {b}"),
                    _ => format!("{a} or {b}"),
                };
                return Some(either);
            }
            // A type noun, what is said of it before and after, and whose it is. What has no words is left out; without
            // a noun there is nothing to say.
            S::And(..) => {
                let mut parts = Vec::new();
                self.conjuncts(&mut parts);
                let kind = |r: &&&S| matches!(r, S::HasCreatureType(_));
                let token = parts.iter().any(|r| matches!(r, S::IsToken));
                let noun = parts.iter().filter(|r| !kind(r) && !(token && matches!(r, S::IsToken))).find_map(|r| r.target_noun());
                let noun = match noun {
                    Some(noun) if token => Some(format!("{noun} token")),
                    None if token => Some("token".to_string()),
                    noun => noun,
                };
                // "another target white creature" leads with it.
                parts.sort_by_key(|r| !matches!(r, S::OtherThanSource));
                let mut out: Vec<String> = parts.iter().filter_map(|r| r.quality_before()).collect();
                if noun.is_some() || parts.iter().any(|r| kind(&r)) {
                    out.extend(parts.iter().filter(kind).filter_map(|r| r.target_noun()));
                }
                match noun {
                    Some(noun) => out.push(noun),
                    None if !parts.iter().any(|r| kind(&r)) => return None,
                    None => {}
                }
                out.extend(parts.iter().find_map(|r| controller_suffix(r)));
                out.extend(parts.iter().filter_map(|r| r.quality_after()));
                return Some(out.join(" "));
            }
            _ => return None,
        };
        Some(base.to_string())
    }

    /// Whether [`target_noun`](Self::target_noun) leaves nothing out.
    pub fn is_fully_named(&self) -> bool {
        match self {
            Self::And(a, b) => a.is_fully_named() && b.is_fully_named(),
            one => {
                one.target_noun().is_some()
                    || one.quality_before().is_some()
                    || one.quality_after().is_some()
                    || controller_suffix(one).is_some()
            }
        }
    }

    fn conjuncts<'a>(&'a self, out: &mut Vec<&'a Self>) {
        match self {
            Self::And(a, b) => {
                a.conjuncts(out);
                b.conjuncts(out);
            }
            one => out.push(one),
        }
    }

    /// The word this puts before a noun: "tapped", "red", "nontoken".
    fn quality_before(&self) -> Option<String> {
        use SelectionRequirement as S;
        Some(match self {
            S::Tapped => "tapped".into(),
            S::Untapped => "untapped".into(),
            S::IsAttacking => "attacking".into(),
            S::IsBlocking => "blocking".into(),
            S::NotToken => "nontoken".into(),
            S::OtherThanSource => "other".into(),
            S::Colorless => "colorless".into(),
            S::IsSnow => "snow".into(),
            S::IsModified => "modified".into(),
            S::IsEquipped => "equipped".into(),
            S::IsEnchanted => "enchanted".into(),
            S::Multicolored => "multicolored".into(),
            S::HasColor(c) => format!("{c:?}").to_lowercase(),
            S::HasSupertype(t) => format!("{t:?}").to_lowercase(),
            S::Not(inner) => match &**inner {
                S::HasColor(_) | S::HasSupertype(_) => format!("non{}", inner.quality_before()?),
                S::HasCreatureType(_) => format!("non-{}", inner.target_noun()?),
                S::IsToken => "nontoken".into(),
                S::Artifact | S::Creature | S::Enchantment | S::Land => format!("non{}", inner.target_noun()?),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// What this puts after a noun: "with power 2 or less".
    fn quality_after(&self) -> Option<String> {
        use SelectionRequirement as S;
        Some(match self {
            S::PowerAtMost(n) => format!("with power {n} or less"),
            S::PowerAtLeast(n) => format!("with power {n} or greater"),
            S::ToughnessAtMost(n) => format!("with toughness {n} or less"),
            S::ToughnessAtLeast(n) => format!("with toughness {n} or greater"),
            S::ManaValueAtMost(n) => format!("with mana value {n} or less"),
            S::ManaValueAtLeast(n) => format!("with mana value {n} or greater"),
            S::HasKeyword(k) => format!("with {}", k.words()),
            S::HasName(name) => format!("named {name}"),
            S::WithCounter(kind) => format!("with {} on it", kind.counted(1)),
            S::WithAnyCounter => "with a counter on it".into(),
            S::EnteredThisTurn => "that entered this turn".into(),
            S::AttackedThisTurn => "that attacked this turn".into(),
            S::FoughtThisTurn => "that fought this turn".into(),
            S::AttachedToThisSource => "attached to this".into(),
            S::InYourGraveyard => "in your graveyard".into(),
            S::InGraveyard => "in a graveyard".into(),
            S::InOpponentGraveyard => "in an opponent's graveyard".into(),
            _ => return None,
        })
    }

    /// Whether a player could satisfy this requirement, for targeting
    /// heuristics deciding whether to consider players ("divided among any
    /// number of targets" vs "among target creatures"). Conservative: `And`
    /// needs both halves to admit a player; `Or` / `Not` are permissive.
    pub fn can_match_player(&self) -> bool {
        match self {
            Self::Any | Self::Player => true,
            Self::And(a, b) => a.can_match_player() && b.can_match_player(),
            Self::Or(a, b) => a.can_match_player() || b.can_match_player(),
            // "Any other target": a player is other than any permanent.
            Self::Not(_) | Self::OtherThanSource | Self::OtherThanTriggerSubject => true,
            _ => self.is_player_only(),
        }
    }

    /// True when only a player can satisfy this requirement. Narrower than
    /// [`can_match_player`](Self::can_match_player), which says yes to `Any`. A
    /// player-only slot is a player slot whatever the effect does with the
    /// player, which the target enumerator needs: `accepts_player_target`
    /// classifies `Effect::Move { what: CardsInZone { who: Target(0) } }` as
    /// permanent-targeting, and that left Mudhole, Hurkyl's Recall and the
    /// "enchant player" Curses with zero legal targets.
    pub fn is_player_only(&self) -> bool {
        match self {
            Self::Player | Self::OpponentPlayer | Self::YouPlayer => true,
            Self::And(a, b) => a.is_player_only() || b.is_player_only(),
            Self::Or(a, b) => a.is_player_only() && b.is_player_only(),
            _ => false,
        }
    }
}

/// A variant's name in words: "ArtifactCreature" is "Artifact Creature".
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// The "you control" / "an opponent controls" clause for a controller-scoped
/// requirement, used by [`SelectionRequirement::target_noun`] to build phrases
/// like "creature you control". `None` for non-controller requirements.
fn controller_suffix(r: &SelectionRequirement) -> Option<String> {
    match r {
        SelectionRequirement::ControlledByYou => Some("you control".to_string()),
        SelectionRequirement::OpponentPlayer => Some("opponent".to_string()),
        SelectionRequirement::YouPlayer => Some("you".to_string()),
        SelectionRequirement::ControlledByOpponent => Some("an opponent controls".to_string()),
        SelectionRequirement::ControlledByTriggerPlayer => Some("that player controls".to_string()),
        SelectionRequirement::ControlledByDefendingPlayer
        | SelectionRequirement::ControlledByTriggerSubjectsDefender => {
            Some("defending player controls".to_string())
        }
        SelectionRequirement::ControlledByOtherThanTriggerSubjects => Some("another player controls".to_string()),
        SelectionRequirement::ControlledByOpponentOfTriggerSubjects => {
            Some("one of that player's opponents controls".to_string())
        }
        _ => None,
    }
}

// ── Token definition ──────────────────────────────────────────────────────────

/// Describes a token to be created on the battlefield.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct TokenDefinition {
    /// Token name. Stored as `String` (rather than `&'static str` like
    /// `CardDefinition.name`) so `Effect::CreateToken { definition: ... }`
    /// can round-trip through serde without a static-lifetime borrow
    /// constraint. The catalog still constructs token names from string
    /// literals; they're cloned into a `String` once at construction time.
    pub name: String,
    pub power: i32,
    pub toughness: i32,
    pub keywords: Vec<Keyword>,
    pub card_types: Vec<CardType>,
    pub colors: Vec<Color>,
    pub supertypes: Vec<Supertype>,
    pub subtypes: Subtypes,
    /// Activated abilities the token enters with. Used for Treasures
    /// (`{T}, Sac: Add one mana of any color`), Food (`{2}, {T}, Sac:
    /// Gain 3 life`), Clues (`{2}, Sac: Draw a card`), etc. Copied into
    /// the resulting `CardDefinition` by `token_to_card_definition`.
    pub activated_abilities: Vec<ActivatedAbility>,
    /// Triggered abilities the token enters with (SOS Pest tokens' "whenever
    /// this token attacks, you gain 1 life"). Copied into the token's
    /// `CardDefinition` by `token_to_card_definition`.
    #[serde(default)]
    pub triggered_abilities: Vec<TriggeredAbility>,
    /// Static abilities the token enters with (Karn's Construct: "+1/+1 for
    /// each artifact you control"). Copied into the token's `CardDefinition` by
    /// `token_to_card_definition`.
    #[serde(default)]
    pub static_abilities: Vec<StaticAbility>,
    /// Equip bonus for Equipment tokens (CR 301; Mabel's Cragflame): the token
    /// carries this `equipped_bonus`. Pair it with `Keyword::Equip(cost)` in
    /// `keywords` so the token can be equipped.
    #[serde(default)]
    pub equipped_bonus: Option<EquipBonus>,
    /// Mint-time dynamic P/T: evaluated against the minting effect's
    /// context and stamped over `power`/`toughness` (Shark Typhoon's
    /// "X/X … where X is that spell's mana value"). Type riders chosen at
    /// mint time survive copies per CR 707.2.
    #[serde(default)]
    pub dynamic_pt: Option<(crate::effect::Value, crate::effect::Value)>,
    /// CR 508.3a — the token enters tapped (a "tapped <token>" gift / mint).
    /// Defaults to `false` (enters untapped) via `#[serde(default)]`.
    #[serde(default)]
    pub tapped: bool,
    /// CR 111.10i / 712 — back face for a double-faced token (the Incubator
    /// token's transformable Phyrexian back). Lifted onto the resulting
    /// `CardDefinition.back_face` so `Effect::Transform` can toggle it.
    #[serde(default)]
    pub back_face: Option<Box<TokenDefinition>>,
    /// A planeswalker token's loyalty abilities (CR 306.5d — "Empower Jace":
    /// the blue Jace token's −1 and −3). Its loyalty comes from counters put
    /// on it, not a printed value.
    #[serde(default)]
    pub loyalty_abilities: Vec<LoyaltyAbility>,
    /// "Create a [token] with N [kind] counters on it." Placed as part of the
    /// entry (CR 614.1c), before `PermanentEntered` or ETB triggers, so a
    /// printed 0/0 Fractal is never a 0/0 on the battlefield. Evaluated in the
    /// creating effect's context (X, hand size) once the token is there, so
    /// "for each creature you control" counts it — which is why it doesn't lift
    /// onto `CardDefinition::enters_with_counters` (that reads the permanent's
    /// own context and would see X as 0).
    #[serde(default)]
    pub enters_with_counters: Option<(CounterType, crate::effect::Value)>,
    /// CR 111.3 — a mana cost the creating effect defines ("She's a
    /// {5}{W}{W}{W} legendary 6/6 Angel" — Nivea's Akroma). Empty for most
    /// tokens, whose mana value is then 0 (CR 202.3b).
    #[serde(default)]
    pub cost: crate::mana::ManaCost,
}

impl TokenDefinition {
    /// `Box::new(self.clone())` in its own frame. A token definition is ~8 KB
    /// by value; cloned inline it is a stack slot the caller keeps for its
    /// whole life, and `run_effect` keeps ~970 arms' slots (PERF
    /// "run_effect's frame"). Never inline: the point is where the temporary
    /// lives.
    #[inline(never)]
    /// Builder for `enters_with_counters`: "create this token with `amount`
    /// `kind` counters on it".
    pub fn entering_with(mut self, kind: CounterType, amount: crate::effect::Value) -> Self {
        self.enters_with_counters = Some((kind, amount));
        self
    }
}

/// A `CardDefinition.exile_countdown` fuse: exile the card with `count`
/// counters of `counter`, tick one off at each of the owner's upkeeps, and
/// resolve `effect` (after the card is put into its owner's graveyard) when
/// the last one comes off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExileCountdown {
    pub counter: CounterType,
    pub count: u32,
    pub effect: crate::effect::Effect,
}

// ── Card definition ───────────────────────────────────────────────────────────

/// An optional "exile [filter] cards from your graveyard" additional cost
/// (`CardDefinition::graveyard_exile_cost`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraveyardExileCost {
    pub filter: SelectionRequirement,
    /// Generic mana each exiled card takes off the cost.
    pub discount: u32,
    /// At most this many (`None`: any number).
    pub max: Option<u32>,
}

/// The `once_per_turn_used` slot a capped Equip / Crew keyword activation
/// spends ([`CardDefinition::keyword_once_per_turn`]) — past every real
/// ability index.
pub const KEYWORD_ACTIVATION_SLOT: usize = usize::MAX;

/// Static blueprint for a card; cloned into `CardInstance` at game time.
/// `Default` (empty name, free cost, empty `Vec`s, `Effect::Noop`, `None`s, 0
/// P/T and loyalty) lets a constructor write `..Default::default()` and set
/// only `name`, `cost`, `card_types`, P/T and the relevant abilities.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct CardDefinition {
    #[serde(with = "crate::static_str_serde")]
    pub name: crate::static_str_serde::StaticStr,
    /// CR 123.1 — set only on the clone stickers make (`sticker::stickered`):
    /// the definition they went on over, and how many there were. Changes from
    /// stickers aren't copiable values, so a copy reads
    /// [`CardDefinition::copiable`].
    #[serde(skip)]
    pub unstickered: Option<(Arc<CardDefinition>, u8)>,
    /// Set on a card an effect changed "perpetually": the definition the first
    /// change went on over. The changes aren't copiable values either.
    #[serde(default, with = "crate::def_wire::opt")]
    pub unmodified: Option<Arc<CardDefinition>>,
    /// The perpetual changes in it, their values fixed: what a card that
    /// specializes carries over.
    #[serde(default)]
    pub perpetual_changes: Vec<crate::effect::Perpetual>,
    /// A face a card specializes into (`Effect::Specialize`), never a card in
    /// a deck.
    #[serde(default)]
    pub specialized: bool,
    /// Arena's intensity: the printed starting intensity, then what it has
    /// intensified to ("intensify" is a perpetual change).
    #[serde(default)]
    pub intensity: u32,
    pub cost: ManaCost,
    pub supertypes: Vec<Supertype>,
    pub card_types: Vec<CardType>,
    pub subtypes: Subtypes,
    /// CR 202.2 / 105.2c — color indicator. Defines the object's color when it
    /// has no mana symbols to define it (tokens, DFC/Omen back faces). The
    /// object's colors are the union of its mana cost's colors and this
    /// indicator. Empty for ordinary cards whose color comes from their cost.
    #[serde(default)]
    pub color_indicator: Vec<Color>,
    /// CR 105 — colours forced onto this object, replacing everything its cost
    /// and indicator would give (Vodalian Mystic recolouring a stack spell).
    #[serde(default)]
    pub color_override: Option<Vec<Color>>,
    pub power: i32,
    pub toughness: i32,
    /// CR 211 / 212 — a Vanguard's hand-size and starting-life modifiers,
    /// applied by `GameState::seat_vanguard`. Zero for every other card.
    #[serde(default)]
    pub hand_modifier: i32,
    #[serde(default)]
    pub life_modifier: i32,
    pub base_loyalty: u32,
    /// CR 310.7 — printed defense of a Battle. The permanent enters with this
    /// many `CounterType::Defense` counters. 0 for non-battles.
    #[serde(default)]
    pub defense: u32,
    pub keywords: Vec<Keyword>,
    pub static_abilities: Vec<StaticAbility>,
    /// For instants/sorceries: the effect that resolves. Defaults to `Effect::Noop`
    /// for permanents whose ETB behaviour lives in `triggered_abilities`.
    pub effect: Effect,
    pub activated_abilities: Vec<ActivatedAbility>,
    pub triggered_abilities: Vec<TriggeredAbility>,
    /// CR 702.87 — Level-up bands (Student of Warfare). Empty for
    /// non-leveler cards.
    #[serde(default)]
    pub level_bands: Vec<LevelBand>,
    /// CR 718.1 — the numbers lit up on this Attraction card. A visit ability
    /// triggers when the controller's roll-to-visit result is one of these.
    /// Empty for every non-Attraction card.
    #[serde(default)]
    pub attraction_lights: Vec<u8>,
    /// CR 722 — Station-card striations (`{N+}` symbols), ordered by `min`.
    /// Empty for non-station cards. Cards with any station band always carry
    /// the Station ability (CR 722.4); add it via `shortcut::station()`.
    #[serde(default)]
    pub station: Vec<StationBand>,
    pub loyalty_abilities: Vec<LoyaltyAbility>,
    /// CR 606.3 override — "You may activate the loyalty abilities of [this]
    /// twice each turn rather than only once." (Urza, Planeswalker.)
    #[serde(default)]
    pub loyalty_twice_each_turn: bool,
    /// CR 606.3b override — "As long as [this] entered this turn, you may
    /// activate its loyalty abilities any time you could cast an instant."
    /// (The Wandering Emperor — pairs with `Keyword::Flash`.)
    #[serde(default)]
    pub flash_loyalty: bool,
    /// Optional alternative ("pitch") cost. When `Some`, the player can cast
    /// this spell by paying the alternative cost instead of `cost` — typically
    /// some life and exiling a card from hand matching `exile_filter`.
    /// Used for Force of Will, Force of Negation, and similar.
    pub alternative_cost: Option<AlternativeCost>,
    /// Modal-double-faced-card back face. When `Some`, the player can play
    /// the card via its back face (e.g. `GameAction::PlayLandBack`); the
    /// resulting `CardInstance` adopts this definition wholesale, so all
    /// downstream abilities, types, and costs are the back face's. Only the
    /// front face stores `back_face` — the back's `back_face` is `None`.
    pub back_face: Option<Box<CardDefinition>>,
    /// SOS preparation card — the inset "prepare spell" (an
    /// Adventure/Omen-style frame, not an MDFC back face). The card is a
    /// creature in every zone and this spell is never castable from hand. While
    /// the permanent is prepared (`CounterType::Prepared`), its controller may
    /// cast a copy from exile via `GameAction::CastPrepareSpell`, which
    /// unprepares it. "Enters prepared" is `enters_with_counters:
    /// Some((CounterType::Prepared, Value::Const(1)))`.
    ///
    /// An `Arc`, not a `Box`: `cast_prepare_spell` builds a `CardInstance` per
    /// cast around it, and an owned copy deep-cloned the definition each time
    /// (PERF `(-265)`).
    #[serde(default)]
    pub prepare_spell: Option<Arc<CardDefinition>>,
    /// CR 710 — flip card. When `Some`, this is the *unflipped* (top) face and
    /// the value is the flipped (bottom) characteristics. Unlike a DFC, a flip
    /// card is single-faced — it is never cast or rendered as its flip side; it
    /// only flips in place via `Effect::Flip`. Only the top stores this.
    #[serde(default)]
    pub flip_face: Option<Box<CardDefinition>>,
    /// CR 603.8 — state-triggered flip. When `Some(kw)`, this flip card flips
    /// (`Effect::Flip`) the moment its *computed* keywords include `kw`
    /// (externally granted Flying counts). Checked once per SBA pass; flipping
    /// removes the condition so it fires once. Student of Elements (Flying).
    #[serde(default)]
    pub flip_when_has_keyword: Option<Keyword>,
    /// CR 603.8 — state-triggered flip on a live board `Predicate`, evaluated
    /// from the permanent's own controller once per SBA pass (Rune-Tail,
    /// Kitsune Ascendant — "when you have 30 or more life, flip this").
    /// Flipping clears the condition, so it fires once.
    #[serde(default)]
    pub flip_when_predicate: Option<crate::effect::Predicate>,
    /// Opening-hand effect ("If this card is in your opening hand…"): start
    /// in play (Leyline of Sanctity, Gemstone Caverns), reveal for a delayed
    /// effect (Chancellor of the Tangle, Chancellor of the Annex), or mark
    /// as a mulligan helper (Serum Powder). Resolved post-mulligan by
    /// `GameState::apply_opening_hand_effects`.
    pub opening_hand: Option<OpeningHandEffect>,
    /// CR 702.37 / 708 — "As this creature is turned face up, put N `kind`
    /// counters on it" (Hooded Hydra). Applied in `CardInstance::turn_face_up`,
    /// so every turn-up path (morph cost, `TurnFaceUpFree`) puts them on before
    /// state-based actions look.
    #[serde(default)]
    pub turned_face_up_counters: Option<(CounterType, u32)>,
    /// CR 614.12 "enters with N counters" replacement: `Some((kind, value))`
    /// puts the counters on before the first state-based-action sweep, so a
    /// base-0 toughness body that enters with counters (Pterafractyl) survives.
    /// Resolved in `place_card_in_dest` with the controller's `EffectContext`
    /// and the source's `x_value`, so `Value::XFromCost` reads the X paid at
    /// cast.
    #[serde(default)]
    pub enters_with_counters: Option<(CounterType, crate::effect::Value)>,
    /// "If this card is in a graveyard, effects from spells named X count it
    /// as a card named X" (Pardic Firecat / Flame Burst). Read by the
    /// name-counting `Value`s alongside the card's real name.
    #[serde(with = "crate::static_str_serde::opt", default)]
    pub counts_as_named_in_graveyard: Option<crate::static_str_serde::StaticStr>,
    /// CR 707 — "You may have this enter as a copy of [filter] permanent."
    /// Applied during ETB placement (`continue_spell_resolution`) before the
    /// first SBA sweep, so a printed 0/0 (Clone) never dies before the copy
    /// locks in. The engine picks the highest-power match; with none the
    /// permanent stays itself (a 0/0 dies, as on the "you may" decline). Reuses
    /// `Effect::BecomeCopyOf`, so the copied card's own ETB triggers don't
    /// re-fire.
    #[serde(default)]
    pub enters_as_copy: Option<EntersAsCopy>,
    /// CR 708.8 — "As this is turned face up, …" (Gift of Doom's "you may
    /// attach it to a creature"): run inside the turn-up special action, not
    /// as a trigger, so it happens before any player gets priority or a state-
    /// based action sees the permanent. Read off the face-up definition.
    #[serde(default)]
    pub as_turned_face_up: Option<crate::effect::Effect>,
    /// CR 614 — "As this enters, it becomes your choice of [modes]." An
    /// as-enters replacement that sets base P/T and grants keywords before the
    /// first SBA sweep, so a printed `*/*` (0/0) body never dies before the
    /// choice locks in. The controller picks a mode via a `ChooseMode`
    /// decision at ETB. Corrupted Shapeshifter.
    #[serde(default)]
    pub enters_as_choice: Option<Vec<EntersChoiceMode>>,
    /// CR 614 — "As this permanent enters, [effect]": a one-shot replacement
    /// during the battlefield hop, before the first SBA sweep and any ETB
    /// trigger, so a `*/*` CDA that depends on it never dies as a 0/0
    /// (Ixidron). Unlike an `EntersBattlefield` trigger, it doesn't use the
    /// stack.
    #[serde(default)]
    pub as_enters_effect: Option<crate::effect::Effect>,
    /// CR 701.27 — "As this permanent transforms into [this face], [effect]."
    /// Held on the *back* face and resolved inside the face swap, before the
    /// `Transformed` event, so nothing can happen between the flip and the
    /// effect (Sephiroth, One-Winged Angel's Super Nova emblem).
    #[serde(default)]
    pub as_transforms_effect: Option<crate::effect::Effect>,
    /// CR 603.8 state trigger — "When [condition], [effect]." Checked once per
    /// state-based-action pass; the ability goes on the stack and doesn't
    /// trigger again until the condition has been false (`CardInstance
    /// ::state_trigger_armed`). The Hidden/Veiled animations that key on a
    /// board state rather than an event (Hidden Predators, Veiled Crocodile).
    #[serde(default)]
    pub state_trigger: Option<StateTriggeredAbility>,
    /// CR 613 layer 1 — "As long as the top card of your graveyard is a
    /// creature card, this has that card's full text" (Volrath's
    /// Shapeshifter). Re-evaluated each state-based-action pass; the printed
    /// definition's activated abilities ride along on the copy.
    #[serde(default)]
    pub copies_top_graveyard_creature: bool,
    /// An exile fuse: the card exiles itself with `count` counters
    /// (`Effect::ExileSelfWithCountdown`), one comes off at each of the
    /// owner's upkeeps, and when the last is removed the engine puts the card
    /// into its owner's graveyard and resolves `effect`. All Hallow's Eve.
    #[serde(default)]
    pub exile_countdown: Option<ExileCountdown>,
    /// CR 614 — "As this enters, choose [mode A] or [mode B]": a persistent
    /// mode choice (unlike `enters_as_choice`, which only sets P/T). The chosen
    /// mode's abilities and keywords stay baked onto the permanent while it
    /// remains (the Tarkir: Dragonstorm Sieges). `CardInstance.chosen_mode`
    /// records the pick so a snapshot round-trip re-bakes it.
    #[serde(default)]
    pub enter_modes: Option<Vec<EnterMode>>,
    /// CR 122.4 — "This permanent can't have more than N `kind` counters on it"
    /// (Helix Pinnacle): the SBA sweep removes the excess down to `max`. `None`
    /// means no cap.
    #[serde(default)]
    pub max_counters_of_kind: Option<(CounterType, u32)>,
    /// CR 603.8 state trigger — "When a player other than this permanent's
    /// owner controls it, that player sacrifices it. If they do, it deals N
    /// damage to that player." (Bronze Bombshell: `Some(7)`.) Checked in the
    /// SBA pass; latched per-instance so it fires once per control change.
    #[serde(default)]
    pub sacrifice_and_burn_when_stolen: Option<u32>,
    /// CR 603.8 state trigger — "When you control no other [filter], sacrifice
    /// this permanent" (Synod Centurion). Checked in the SBA pass against the
    /// controller's other permanents; latched per-instance so the sacrifice is
    /// queued once while the condition holds.
    #[serde(default)]
    pub sacrifice_when_you_control_no_other: Option<SelectionRequirement>,
    /// CR 604.3 — characteristic-defining dynamic P/T formula (Tarmogoyf,
    /// Death's Shadow). When `Some`, `compute_battlefield` injects a
    /// layer-7a SetPT effect from the formula on every recompute.
    #[serde(default)]
    pub dynamic_pt: Option<DynamicPt>,
    /// CR 614.6 — "If this would be put into a graveyard from anywhere,
    /// shuffle it into its owner's library instead." Checked at the
    /// `route_to_graveyard` funnel (Darksteel / Blightsteel Colossus).
    #[serde(default)]
    pub shuffles_into_library_instead: bool,
    /// CR 603-style self-replacement — "If this permanent would die, exile it
    /// instead." Scoped to battlefield deaths (checked in
    /// `remove_from_battlefield_to_graveyard_raw`, alongside finality counters),
    /// so a discard/mill from another zone still lands in the graveyard.
    /// Gloomshrieker, and the escape/Titan self-exile clauses.
    #[serde(default)]
    pub dies_to_exile: bool,
    /// With `dies_to_exile`: "… instead exile it and take an extra turn after
    /// this one" (Ugin's Nexus) — the replaced death banks an extra turn for
    /// the permanent's controller.
    #[serde(default)]
    pub dies_to_exile_extra_turn: bool,
    /// CR 614.6 — "If this creature would die, put it on the bottom of its
    /// owner's library instead." The library sibling of `dies_to_exile`,
    /// checked at the same battlefield-death funnel (Nissa's Chosen).
    #[serde(default)]
    pub dies_to_library_bottom: bool,
    /// "Counters remain on this as it moves to any zone other than a player's
    /// hand or library" — the card's own exception to CR 122.2 (Skullbriar).
    #[serde(default)]
    pub keeps_counters_off_battlefield: bool,
    /// "As an additional cost to cast this spell, you may exile [up to `max`]
    /// [filter] cards from your graveyard [; it costs {discount} less for
    /// each]" (Gorex, the Tombshell; Redemptor Dreadnought's one, no
    /// discount): the exiled cards are stamped `exiled_with` the spell. Rides
    /// the delve cast path (`CastSpellDelve`).
    #[serde(default)]
    pub graveyard_exile_cost: Option<GraveyardExileCost>,
    /// CR 704.5j exception — "If there are exactly two permanents with this
    /// name on the battlefield, the legend rule doesn't apply to them."
    /// (Brothers Yamazaki.) When the same-name legend group has exactly two
    /// members and all are flagged, the SBA skips it.
    #[serde(default)]
    pub legend_pair_exempt: bool,
    /// "[This] isn't legendary if it's a token" (Aeve, Progenitor Ooze).
    /// The legend-rule SBA skips token instances of this definition.
    #[serde(default)]
    pub nonlegendary_as_token: bool,
    /// CR 202.1a / 601.3e — this card has **no printed mana cost** (distinct
    /// from `{0}`, which is payable): the normal pay-the-cost cast path
    /// rejects it; suspend / "cast without paying its mana cost" still work
    /// (Ancestral Vision, Living End, Gaea's Will, Lotus Bloom).
    #[serde(default, alias = "suspend_only")]
    pub no_mana_cost: bool,
    /// CR 903.3a — "[this card] can be your commander." A legendary card that
    /// is not a legendary *creature* may still lead a deck when it prints this
    /// (the planeswalker commanders, and the odd legendary sorcery/artifact).
    /// Read by `format::validate_commander_deck`; false everywhere else.
    #[serde(default)]
    pub can_be_commander: bool,
    /// CR 113.6b — this card's static abilities also function in its owner's
    /// command zone (The Ur-Dragon's eminence). Card-level, unlike the trigger
    /// axis (`EventSpec.zone`), because no printed card has one static that
    /// functions there beside one that doesn't. Set it only when every static
    /// does.
    #[serde(default)]
    pub statics_in_command_zone: bool,
    /// CR 604.3 CDA — "As long as [this] isn't on the battlefield, it's a
    /// 1/1 Insect creature in addition to its other types" (Grist). Zone
    /// filters treat the card as a creature everywhere but the battlefield.
    #[serde(default)]
    pub creature_off_battlefield: bool,
    /// CR 715 — Saga chapter abilities as `(chapter_number, effect)`; a
    /// combined chapter ("I, II — …") is listed once per number. Non-empty
    /// marks a Saga: it enters with one lore counter, gains one at each of its
    /// controller's precombat main phases (firing that chapter), and is
    /// sacrificed by SBA once its lore counters reach the final chapter and
    /// none of its chapter abilities is still on the stack.
    #[serde(default)]
    pub saga_chapters: Vec<(u32, crate::effect::Effect)>,
    /// CR 702.155 — Read Ahead. A Saga with this flag enters with a chosen
    /// number of lore counters (1..final chapter) instead of one, firing only
    /// the chosen chapter. Defaults to `false`.
    #[serde(default)]
    pub read_ahead: bool,
    /// "Then exile this spell" for instants and sorceries (Divergent Equation):
    /// when `true`, `continue_spell_resolution` puts the resolved card into
    /// exile instead of its owner's graveyard. No effect on permanent spells.
    #[serde(default)]
    pub exile_on_resolve: bool,
    /// Cards exiled to pay this spell's delve are linked to it
    /// (`exiled_with`), for Soulflayer's keyword check.
    #[serde(default)]
    pub links_delved_cards: bool,
    /// "You can't spend mana to cast this spell" (Hogaak, Arisen Necropolis):
    /// convoke and delve must pay the whole cost (`GameState::pay_without_mana`).
    #[serde(default)]
    pub no_mana_spend: bool,
    /// "Put [this] on the bottom of its owner's library" as the spell
    /// finishes resolving (Spell Crumple): the resolved card goes there
    /// instead of the graveyard.
    #[serde(default)]
    pub library_bottom_on_resolve: bool,
    /// "Shuffle this card into its owner's library" as the spell finishes
    /// resolving (the Sun's Zenith cycle).
    #[serde(default)]
    pub shuffle_into_library_on_resolve: bool,
    /// CR 702.62 — "Exile [this] with N time counters on it" as it resolves
    /// (Suspended Sentence): with suspend on the card, it is suspended again.
    #[serde(default)]
    pub exile_on_resolve_time_counters: u32,
    /// CR 601.2b — "You may cast this spell as though it had flash if you pay
    /// [cost] more to cast it" (the Invasion "or Flight" cycle). The surcharge
    /// is only owed when the spell is actually cast outside sorcery timing.
    #[serde(default)]
    pub flash_surcharge: Option<crate::mana::ManaCost>,
    /// CR 601.2b — "You may cast this spell as though it had flash by [a
    /// non-mana cost] in addition to paying its other costs" (Tegwyll's
    /// Scouring's "tapping three untapped creatures you control with
    /// flying"). Owed, like `flash_surcharge`, only outside sorcery timing.
    #[serde(default)]
    pub flash_additional_cost: Option<AdditionalCastCost>,
    /// "This spell costs {1} less to cast for each [filter]" — an
    /// Affinity-style generic reduction scaling with the caster's matching
    /// permanents (Vanquish the Horde: `Creature`). Generic pips only, clamped
    /// at the printed generic (CR 601.2f / 118.7a); read by
    /// `cost_reduction_for_spell` at cast time. Witherbloom, the Balancer uses
    /// it for its own discount only; its static granting affinity to other
    /// spells is not modelled.
    #[serde(default)]
    pub affinity_filter: Option<SelectionRequirement>,
    /// CR 614 — "This permanent enters under the control of an opponent of your
    /// choice." A control-setting entry replacement applied at the battlefield
    /// hop (Captive Audience). Defaults to `false`.
    #[serde(default)]
    pub enters_under_opponent_control: bool,
    /// CR 106.6 — "Spend only mana produced by creatures to cast this spell"
    /// (Myr Superion). Surfaces on `spell_kind()` as
    /// `SpellKind::creature_mana_only`, which narrows payment to the pool's
    /// creature-produced provenance and keeps auto-tap off non-creature
    /// sources. Defaults to `false`.
    #[serde(default)]
    pub spend_only_creature_mana: bool,
    /// "This spell costs {1} less to cast for each [filter] card in your
    /// graveyard" — the graveyard-counting sibling of `affinity_filter`
    /// (Tolarian Terror). Generic only, clamped by the caller.
    #[serde(default)]
    pub affinity_graveyard_filter: Option<SelectionRequirement>,
    /// "This spell costs `{amount}` less to cast if it targets a [filter]"
    /// (Ride's End: a tapped permanent). Generic only, clamped by the caller;
    /// evaluated against the chosen target at cast time.
    #[serde(default)]
    pub self_cost_reduction_if_target: Option<(SelectionRequirement, u32)>,
    /// The coloured sibling of `self_cost_reduction_if_target`: "costs [cost]
    /// less to cast if it targets [filter]" (Brush Off). Removed pip by pip via
    /// `ManaCost::reduce_by_cost`; a mandatory reduction (CR 601.2f), not an
    /// alternative cost.
    #[serde(default)]
    pub self_cost_reduction_cost_if_target: Option<(SelectionRequirement, ManaCost)>,
    /// "As an additional cost to cast this spell, pay X life" (Vicious
    /// Rivalry). X is chosen at cast (the X prompt fires even without an {X}
    /// pip, capped at the caster's life), checked against life (CR 119.4 —
    /// paying down to exactly 0 is legal) and paid as a cost (CR 601.2h), so it
    /// stays paid if the spell is countered. Resolution reads X via
    /// `Value::XFromCost`.
    #[serde(default)]
    pub additional_cost_pay_x_life: bool,
    /// "This spell costs {amount} less to cast if you control a [filter]" —
    /// flat, board-gated generic reductions (Pearl of Wisdom). Clauses apply
    /// independently (Geistlight Snare has two). Unlike `affinity_filter`, it
    /// doesn't scale. Generic only, clamped by the caller.
    #[serde(default)]
    pub self_cost_reduction_if_control: Vec<(SelectionRequirement, u32)>,
    /// "This spell costs `{amount}` less to cast if it's night" (Moonrager's
    /// Slash). Generic-only, clamped by the caller. `None` by default for
    /// snapshot back-compat.
    #[serde(default)]
    pub self_cost_reduction_if_night: Option<u32>,
    /// "This spell costs `{amount}` less to cast as long as there are four or
    /// more card types among cards in your graveyard" (Delirium — Drag to the
    /// Roots). Generic-only, clamped by the caller. `None` by default.
    #[serde(default)]
    pub self_cost_reduction_if_delirium: Option<u32>,
    /// "This spell costs `{amount}` less to cast if you've committed a crime
    /// this turn" (Seize the Secrets). Generic-only, clamped by the caller.
    /// Reads `Player.committed_crime_this_turn`. `None` by default.
    #[serde(default)]
    pub self_cost_reduction_if_crime: Option<u32>,
    /// "This spell costs `{amount}` less to cast if you've sacrificed an
    /// artifact this turn" (Suspicious Detonation). Generic-only, clamped by the
    /// caller. Reads `Player.artifacts_sacrificed_this_turn`. `None` by default.
    #[serde(default)]
    pub self_cost_reduction_if_sacrificed_artifact: Option<u32>,
    /// "This spell costs {1} less to cast for each card you've drawn this
    /// turn" (Deem Inferior). Generic-only, clamped by the caller. Reads
    /// `Player.cards_drawn_this_turn`. Defaults to `false`.
    #[serde(default)]
    pub self_cost_reduction_per_cards_drawn: bool,
    /// "This spell costs {1} less to cast for each permanent sacrificed this
    /// way" — the companion clause of a `SacrificeAnyNumber` additional cost
    /// (Rottenmouth Viper). Generic-only, clamped by the caller.
    #[serde(default)]
    pub self_cost_reduction_per_sacrificed: bool,
    /// The per-sacrifice amount of that discount when it isn't {1} (Dargo, the
    /// Shipwrecker's {2}); `0` reads as `{1}`.
    #[serde(default)]
    pub self_cost_reduction_per_sacrificed_amount: u32,
    /// "This spell costs `{amount}` less to cast if you've cast another spell
    /// this turn" (Rally the Monastery). Generic-only, clamped by the caller.
    /// Reads `Player.spells_cast_this_game_turn`, which does not yet count the
    /// spell being cast, so `> 0` means a prior spell. `None` by default.
    #[serde(default)]
    pub self_cost_reduction_if_cast_spell: Option<u32>,
    /// "This spell costs `{amount}` less to cast if [condition]" — the general
    /// predicate-gated sibling of the `self_cost_reduction_if_*` family
    /// (the Prophecy Avatar cycle's board-state discounts). Generic-only,
    /// clamped by the caller; the predicate is evaluated from the caster's
    /// seat with no source or target.
    #[serde(default)]
    pub self_cost_reduction_if: Option<(crate::effect::Predicate, u32)>,
    /// "This spell costs `{amount}` less to cast if evidence was collected"
    /// (Bite Down on Crime, CR 701.59). Pairs with an
    /// `AdditionalCastCost::CollectEvidence`; generic-only, clamped by the
    /// caller. `None` by default.
    #[serde(default)]
    pub self_cost_reduction_if_collect_evidence: Option<u32>,
    /// CR 702.157 — the non-mana part of a squad cost, paid once per squad
    /// copy on top of `Keyword::Squad`'s mana ("Squad—{1}, Discard a card",
    /// Thrill-Kill Disciple; "Squad—Exile four cards from your graveyard",
    /// Ruthless Radrat, whose squad mana is empty). Only `Discard` and
    /// `ExileFromGraveyard` are read.
    #[serde(default)]
    pub squad_extra_cost: Option<AdditionalCastCost>,
    /// CR 702.138 — escape whose exiled cards must match a filter ("cast
    /// this card from your graveyard by exiling another creature card from
    /// your graveyard in addition to paying its other costs", Helbrute's
    /// Sarcophagus, printed as `Keyword::Escape(cost, 1)` with its mana cost).
    /// `None`: any other graveyard card.
    #[serde(default)]
    pub escape_exile_filter: Option<SelectionRequirement>,
    /// CR 702.138 — escape that also exiles a permanent you control
    /// ("Escape—{4}{G}{U}, Exile a land you control, Exile five other cards
    /// from your graveyard", Lunar Hatchling). The pick rides in
    /// `CastEscape::exile_cards` beside the graveyard cards; without one the
    /// cheapest match is taken. `None`: no permanent.
    #[serde(default)]
    pub escape_exile_permanent: Option<SelectionRequirement>,
    /// "This spell costs `{per}` less to cast for each [`Value`]" — the
    /// scaled sibling of `self_cost_reduction_if` (Domain: Draco's `{2}` and
    /// Stratadon's `{1}` per basic land type among lands you control).
    /// Generic-only, clamped by the caller; the value is evaluated from the
    /// caster's seat with no source or target.
    #[serde(default)]
    pub self_cost_reduction_per: Option<(crate::effect::Value, u32)>,
    /// "This cost is reduced by {1} for each [Value]" on the *disguise / morph
    /// turn-up* cost, not the cast cost (Fugitive Codebreaker). Generic-only,
    /// clamped by the caller.
    #[serde(default)]
    pub disguise_cost_reduction_per: Option<crate::effect::Value>,
    /// "Equipped creature gets +P/+T and has [keywords]." `compute_battlefield`
    /// emits it as layer-7 and layer-6 effects on the creature an Equipment's
    /// `attached_to` points at. `None` for non-Equipment and for Equipment
    /// whose only relevant text is an activated ability (Lightning Greaves).
    #[serde(default)]
    pub equipped_bonus: Option<EquipBonus>,
    /// Additional {E} (energy) cost paid to equip, on top of `Keyword::Equip`'s
    /// mana. "Equip—Pay {E}{E}" (Inventor's Axe). Paid from the activator's
    /// energy pool during `equip`. Defaults to 0 via `#[serde(default)]`.
    #[serde(default)]
    pub equip_energy_cost: u32,
    /// Additional life paid to equip, on top of `Keyword::Equip`'s mana.
    /// "Equip—Pay 3 life" (Nightmare Lash). Defaults to 0.
    #[serde(default)]
    pub equip_life_cost: u32,
    /// "Equip—Pay {N} or discard a card" (Bloodthorn Flail): the mana in
    /// `Keyword::Equip`, or a card from hand when that mana can't be paid.
    #[serde(default)]
    pub equip_or_discard: bool,
    /// "Equip {0}. Activate only once each turn." (Leather Armor) / "Crew 1.
    /// Activate only once each turn." (Luxurious Locomotive): the printed
    /// equip or crew keyword carries a per-turn cap (CR 602.5b). Spent in the
    /// permanent's `once_per_turn_used` tally under
    /// [`KEYWORD_ACTIVATION_SLOT`].
    #[serde(default)]
    pub keyword_once_per_turn: bool,
    /// "Equip—Sacrifice an artifact" (Piston Sledge): a sacrifice paid on top
    /// of (usually instead of) the mana equip cost. The lowest-power match is
    /// auto-picked; equipping fails cleanly when nothing matches.
    #[serde(default)]
    pub equip_sacrifice_filter: Option<SelectionRequirement>,
    /// Cheaper alternate equip cost usable when the equip target is a
    /// creature *token* — "Equip creature token {1}" (Team Pennant, the
    /// STX mascot-equipment cycle). Consulted in `equip` before the
    /// regular `Keyword::Equip` cost. Defaults to `None`.
    #[serde(default)]
    pub equip_token_cost: Option<crate::mana::ManaCost>,
    /// "Equip [quality] {cost}" — a cheaper equip cost usable when the host
    /// matches `filter` (Thinking Cap's "Equip Detective {1}"). Consulted in
    /// `equip` before the regular `Keyword::Equip` cost.
    #[serde(default)]
    pub equip_filtered_cost: Option<(SelectionRequirement, crate::mana::ManaCost)>,
    /// "Secretly choose …" (A Killer Among Us) — the server view withholds
    /// this permanent's `chosen_creature_type` from every seat but its
    /// controller.
    #[serde(default)]
    pub secret_chosen_type: bool,
    /// CR 301.5c — "This Equipment can be attached only to a [filter]"
    /// (Konda's Banner). Gates `equip` and the CR 704.5n unattach sweep, so a
    /// host that stops matching sheds the Equipment.
    #[serde(default)]
    pub attach_only_filter: Option<SelectionRequirement>,
    /// "When you cast this spell, copy it X times", X being the cast's
    /// `x_value` — the Storm-style copy rider with a caster-chosen count (Plumb
    /// the Forbidden, where the sacrifice count is X). Copies are uncounterable
    /// stack objects above the original, like Storm's.
    #[serde(default)]
    pub copies_on_cast_x: bool,
    /// "Choose one. If …, choose any number / both instead." (CR 700.2): a
    /// `ChooseModesCast` cast may choose past its `max` — as the kicked cast
    /// (the Inscriptions, CR 702.33d), or while a condition holds as it is
    /// cast (the Will cycle's "if you control a commander", CR 601.2b).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modes_widen: Option<ModesWiden>,
    /// CR 601.2 — "if [this] as you cast this spell" (not a cast gate — that is
    /// `cast_condition`): evaluated once as the
    /// spell is cast and stamped on it (`CardData::cast_condition_held`), so
    /// `Predicate::CastConditionHeld` reads the cast, not the board now
    /// (Orator of Ojutai's Dragon, Steer Clear's Mount).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_cast_condition: Option<crate::effect::Predicate>,
    /// "where X is … as you cast this spell": evaluated once in `finalize_cast`
    /// and stamped as the spell's X, so the body reads `Value::XFromCost`
    /// (Monstrous Onslaught, Volcanic Wind — CR 601.2d's division needs it then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_as_cast: Option<Value>,
    /// CR 601.2b / 107.3 — "X can't be greater than …" (Winter's Chill: your
    /// snow lands): the cast validator rejects a larger declared X, and the
    /// bot's X sizing stops there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_max: Option<Value>,
    /// CR 107.3 / 601.2b — "X can't be 0." (Ertai's Meddling, Mind Grind):
    /// the cast validator rejects a declared X of 0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x_nonzero: bool,
    /// "This ability still resolves if its target becomes illegal" (Gilded
    /// Drake): the CR 608.2b fizzle of this card's triggers leaves a target
    /// hole and resolves the rest of the effect.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trigger_resolves_if_target_illegal: bool,
    /// "Tap that creature as it phases in this way" (Oubliette): a creature
    /// this card holds phased out (`PhaseOut { until_source_leaves }`) phases
    /// in tapped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held_creatures_phase_in_tapped: bool,
    /// CR 601.2g — "Spend only [colour] mana on X." (Consume Spirit): X is
    /// paid as that many coloured pips. The ability twin is
    /// `ActivatedAbility::x_mana_color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_mana_color: Option<crate::mana::Color>,
    /// … "and/or" a second colour (Soul Burn): X is paid as pips of either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_mana_also: Option<crate::mana::Color>,
    /// "X is [this] as you cast this spell", and it is paid for (Spoils of War): the caster names no X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_exact: Option<Value>,
    /// CR 601.2g — "Spend only mana produced by [these] to cast this spell" (Imperiosaur).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_mana_from: Option<ManaFrom>,
    /// CR 702.95 — Soulbond bonus. When `Some`, this card carries the Soulbond
    /// keyword and, while paired (`CardInstance.soulbond_partner`), confers
    /// this bonus on BOTH itself and its partner. Defaults to `None`.
    #[serde(default)]
    pub soulbond_bonus: Option<SoulbondBonus>,
    /// "If a creature dealt damage by this would die this turn, exile it
    /// instead" (Kumano Master Yamabushi): every creature this permanent
    /// damages joins `GameState.dies_to_exile_eot` for the rest of the turn.
    #[serde(default)]
    pub damage_exiles_if_dies: bool,
    /// CR 601.2b / 601.2f — additional costs ("As an additional cost to cast
    /// this spell, …"), paid during casting: the spell can't be cast unless
    /// every cost is payable, and sacrifice / discard / life payments happen
    /// immediately, so their triggers fire before it resolves (Tend the Pests).
    #[serde(default)]
    pub additional_cast_cost: Vec<AdditionalCastCost>,
    /// CR 702.34a — additional cost(s) that apply only on the **flashback**
    /// cast ("Flashback—{1}{B}, Pay 3 life"; "Flashback—Sacrifice a Mountain").
    /// Paid on top of the flashback mana cost by `cast_flashback`.
    #[serde(default)]
    pub flashback_additional_cost: Vec<AdditionalCastCost>,
    /// CR 702.41 — a non-mana Entwine cost ("Entwine—Sacrifice two lands" —
    /// Solar Tide, Betrayal of Flesh). Paid as an additional cost of an
    /// entwined cast, alongside (or instead of) `Keyword::Entwine`'s mana.
    #[serde(default)]
    pub entwine_additional_cost: Option<AdditionalCastCost>,
    /// CR 702.120a — Escalate: a `ChooseModesCast` spell's cost for each mode
    /// chosen beyond the first, paid as the spell is cast.
    #[serde(default)]
    pub escalate: Option<Escalate>,
    /// CR 702.27 — the non-mana half of a Buyback cost ("Buyback—Sacrifice a
    /// land", Constant Mists). Paid alongside `Keyword::Buyback`'s mana on a
    /// bought-back cast.
    #[serde(default)]
    pub buyback_additional_cost: Vec<AdditionalCastCost>,
    /// CR 702.47 — a non-mana Splice cost ("Splice onto Arcane—Sacrifice two
    /// Mountains" — Torrent of Stone). Paid alongside `Keyword::Splice`'s mana
    /// when this card is spliced onto a spell.
    #[serde(default)]
    pub splice_extra_cost: Option<AdditionalCastCost>,
    /// "This spell costs {N} more to cast if it targets a [filter]" —
    /// Vanish into Eternity. Read by `extra_cost_for_spell` off the chosen
    /// target at cast time.
    #[serde(default)]
    pub cost_increase_if_targets: Option<(SelectionRequirement, u32)>,
    /// "This spell costs [cost] more to cast for each target beyond the first"
    /// — Fireball's `{1}`, and the JOU **Strive** cycle's colored riders
    /// ({2}{W} and friends). Charged off the chosen target-slot count at cast
    /// time by `strive_cost_for_spell`.
    #[serde(default)]
    pub cost_per_extra_target: Option<crate::mana::ManaCost>,
    /// "If you cast this spell during your main phase, you may [target one
    /// additional …]" (Return to Dust). Casts with filled extra target slots
    /// are rejected outside the caster's own main phase.
    #[serde(default)]
    pub extra_targets_main_phase_only: bool,
    /// "Cast this spell only during combat after blockers are declared"
    /// (Flash Foliage). Checked at the cast gate.
    #[serde(default)]
    pub cast_only_after_blockers: bool,
    /// "Cast this spell only during combat before blockers are declared"
    /// (Blaze of Glory). Gated in the cast-timing check.
    pub cast_only_before_blockers: bool,
    /// "Cast this spell only during combat" (Cauldron Dance, Spinal Embrace).
    /// Any combat step, either player's turn.
    #[serde(default)]
    pub cast_only_during_combat: bool,
    /// CR 407.3 — "Remove this card from your deck before playing if you're not
    /// playing for ante." Deck legality rejects the card outside an ante game.
    #[serde(default)]
    pub ante_only: bool,
    /// "Cast this spell only before attackers are declared" (Master Warcraft).
    /// Gated in the cast-timing check: legal until the turn's first declare
    /// attackers step begins (CR 506.8a, 506.8d).
    #[serde(default)]
    pub cast_only_before_attackers: bool,
    /// "Cast this spell only before combat or during combat before blockers
    /// are declared" (Berserker's Frenzy). Legal from the untap step through
    /// the Declare Attackers step, attackers on the board or not; illegal once
    /// blockers are declared and in every later step of the turn.
    #[serde(default)]
    pub cast_only_before_blockers_step: bool,
    /// "You can't cast this spell unless [condition]" (Rakdos, Lord of Riots).
    /// Checked at the cast gate against the caster's game state.
    #[serde(default)]
    pub cast_condition: Option<crate::effect::Predicate>,
    /// Gate on casting via Flashback ("Corrupted — … this card has flashback"
    /// — Viral Spawning). Checked at the graveyard-cast gate.
    #[serde(default)]
    pub flashback_condition: Option<crate::effect::Predicate>,
    /// CR 702.33 / 601.2b — an *optional* non-mana additional cost:
    /// "Kicker—Sacrifice an artifact or creature" (Vayne's Treachery),
    /// "Kicker—Return a land you control" (Chocobo Kick), "you may sacrifice
    /// an artifact" (Voltage Surge). Opting in via `GameAction::CastSpellKicked`
    /// pays this cost through the additional-cast-cost machinery and stamps
    /// the cast `kicked`, which `Predicate::SpellWasKicked` reads.
    #[serde(default)]
    pub kicker_action_cost: Option<AdditionalCastCost>,
    /// CR 716.3 / 601.2b — "As an additional cost to cast this spell, …"
    /// printed on the card's Adventure half (My Precious // Allure of Power's
    /// "sacrifice a creature"): paid by an Adventure cast only, never by a
    /// cast of the card's main half.
    #[serde(default)]
    pub adventure_additional_cast_cost: Vec<AdditionalCastCost>,
    /// CR 702.33b — "Kicker {A} and/or {B}": two independently payable kicker
    /// costs (the Apocalypse Volver cycle, Illuminate). Cast via
    /// `GameAction::CastSpellKickers`; each paid index is stamped onto the
    /// spell and read back by `Predicate::SpellWasKickedWith`.
    #[serde(default)]
    pub kicker_options: Vec<crate::mana::ManaCost>,
    /// CR 614 — "If a spell or ability an opponent controls causes you to
    /// discard this card, put it onto the battlefield with N `CounterType`
    /// counters on it instead of putting it into your graveyard" (Dodecapod).
    /// A discard-destination replacement, applied in `discard_card`.
    #[serde(default)]
    pub opponent_discard_deploys: Option<(CounterType, u32)>,
    /// CR 702.35 / 119.4 — the "Pay N life" half of a madness cost
    /// (Shadowgrange Archfiend's "Madness—{2}{B}, Pay 8 life").
    #[serde(default)]
    pub madness_life_cost: u32,
    /// CR 702.103 — Bestow alternative cost. When `Some(cost)`, the card may
    /// be cast as an Aura spell targeting a creature for this cost (via
    /// `GameAction::CastBestow`); it enters attached, grants its
    /// `equipped_bonus`, and is *not* a creature while bestowed. If the host
    /// leaves, the bestowed permanent stays as a creature. Defaults to
    /// `None` for snapshot back-compat.
    #[serde(default)]
    pub bestow: Option<crate::mana::ManaCost>,
    /// CR 702.143 — Foretell. `Some(cost)` marks the card as foretellable:
    /// pay {2} to exile it face-down (`GameAction::Foretell`); on a later
    /// turn cast it from exile for this foretell `cost`
    /// (`GameAction::CastForetell`). Defaults to `None`.
    #[serde(default)]
    pub foretell_cost: Option<crate::mana::ManaCost>,
    /// CR 716 — Adventure. When `Some`, this creature card also has an
    /// instant/sorcery "adventure" half that can be cast instead
    /// (`GameAction::CastAdventure`). On resolution the card is exiled
    /// (rather than going to the graveyard) with permission to cast the
    /// creature half from exile later (`GameAction::CastAdventureCreature`).
    /// Defaults to `None` via `#[serde(default)]` for snapshot back-compat.
    #[serde(default)]
    pub adventure: Option<Box<Adventure>>,
    /// CR 702.183 — Omen. When `Some`, this creature card also has an
    /// instant/sorcery "Omen" half that can be cast from hand for the listed
    /// cost (`GameAction::CastOmen`). On resolution or counter the card is
    /// shuffled into its owner's library instead of going to the graveyard.
    /// Reuses the [`Adventure`] shape (name/cost/types/effect).
    #[serde(default)]
    pub omen: Option<Box<Adventure>>,
    /// CR 702.174 — Gift. When `Some`, as the spell is cast its controller may
    /// promise a gift to an opponent (`GameAction::CastGift`); if promised, the
    /// opponent receives the gift and the spell resolves its enhanced
    /// `gifted_effect` instead of the printed base `effect`.
    #[serde(default)]
    pub gift: Option<Box<Gift>>,
    /// CR 702.160 — Prototype. When `Some`, this colorless artifact creature
    /// may instead be cast for the prototype cost (`GameAction::CastPrototype`),
    /// entering with the prototype's mana cost, color, and size; it keeps its
    /// abilities and types. Defaults to `None` via `#[serde(default)]`.
    #[serde(default)]
    pub prototype: Option<Box<Prototype>>,
    /// A "[cost], Discard this card: [effect]" from-hand activated ability
    /// (`GameAction::ActivateDiscardAbility`). Magma Opus's Treasure mode.
    #[serde(default)]
    pub discard_activated: Option<Box<DiscardActivated>>,
    /// CR 702.140 — Mutate. `Some(cost)` lets this non-Human creature spell
    /// be cast for its mutate cost (`GameAction::CastMutate`), merging with a
    /// target non-Human creature you own instead of entering on its own.
    /// Defaults to `None` via `#[serde(default)]`.
    #[serde(default)]
    pub mutate: Option<crate::mana::ManaCost>,
    /// "You may cast this card from your graveyard using its mutate ability"
    /// (Brokkos, Apex of Forever): `CastMutate` also takes it from the
    /// graveyard, through the same hop into hand as a graveyard cast.
    #[serde(default)]
    pub mutate_from_graveyard: bool,
    /// CR 701.67 — Waterbend. `Some` adds an "as an additional cost to cast
    /// this spell, waterbend {N}" rider (`GameAction::CastSpellWaterbend`).
    /// Each generic of the waterbend cost may be paid by tapping an untapped
    /// artifact or creature you control (Convoke restricted to the sub-cost,
    /// over artifacts as well as creatures), or with mana. Defaults to `None`.
    #[serde(default)]
    pub waterbend: Option<Waterbend>,
    /// CR 702.139 — Companion deck restriction. `Some` for the ten companion
    /// legends; `format::companion_restriction_met` checks a deck against it.
    #[serde(default)]
    pub companion: Option<CompanionRule>,
    /// CR 702.170 — Plot. `Some(cost)` marks the card as plottable: during
    /// your main phase with an empty stack, pay this cost to exile it
    /// face-up (`GameAction::Plot`); on a later turn cast it from exile
    /// without paying its mana cost (`GameAction::CastPlotted`). Defaults to
    /// `None` via `#[serde(default)]` for snapshot back-compat.
    #[serde(default)]
    pub plot_cost: Option<crate::mana::ManaCost>,
    /// CR 709 — Split card. When `Some`, the main definition fields describe
    /// the **left** half (cast via the normal cast path); `right` holds the
    /// right half (cast via `GameAction::CastSplitRight`). With `fuse`, both
    /// halves can be cast as a single spell (`GameAction::CastSplitFused`).
    /// Defaults to `None` for snapshot back-compat.
    #[serde(default)]
    pub split: Option<Box<SplitCard>>,
    /// CR 702.94 — Miracle: `Some(cost)` lets the owner reveal this as the
    /// first card they draw in a turn and cast it for `cost`. Wired as a
    /// draw-time grant of the alt cost (`granted_alt_cast_cost_eot` +
    /// `may_play_until`), bounded to the step
    /// (`MayPlayDuration::EndOfThisStep`) and exempt from sorcery timing
    /// (`MayPlayPermission.miracle`).
    #[serde(default)]
    pub miracle: Option<crate::mana::ManaCost>,
    /// CR 709.5 — Room enchantment doors. When `Some`, this card is a split
    /// permanent: cast either door (`GameAction::CastRoomDoor`); on the
    /// battlefield only unlocked doors' abilities are live
    /// (`CardInstance.unlocked_doors` + `room_definition_with`), and a locked
    /// door can be unlocked at sorcery speed for its cost
    /// (`GameAction::UnlockRoomDoor`). Defaults to `None` for back-compat.
    #[serde(default)]
    pub room: Option<Box<RoomDoors>>,
    /// MKM Case enchantments (Enchantment — Case). When `Some`, the card's own
    /// `triggered_abilities` are its always-on abilities; `case.solved_*` are the
    /// "Solved —" abilities, live only once solved. At the beginning of the
    /// controller's end step an unsolved Case whose `case.to_solve` predicate
    /// holds becomes solved (`CardInstance.case_solved` + `case_definition_solved`).
    /// Defaults to `None` for back-compat.
    #[serde(default)]
    pub case: Option<Box<CaseData>>,
}

/// MKM Case enchantment data. The parent [`CardDefinition`] carries the Case's
/// always-on abilities (its first line); this struct holds the "To solve"
/// condition and the "Solved —" abilities that switch on once the Case is
/// solved.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct CaseData {
    /// "To solve —" condition, evaluated (source = the Case, controller = its
    /// controller) at the beginning of the controller's end step. When it holds
    /// and the Case is unsolved, the Case is solved.
    pub to_solve: crate::effect::Predicate,
    #[serde(default)]
    pub solved_triggered: Vec<TriggeredAbility>,
    #[serde(default)]
    pub solved_activated: Vec<ActivatedAbility>,
    #[serde(default)]
    pub solved_static: Vec<StaticAbility>,
}

/// CR 709.5 — a Room's two door halves. The parent `CardDefinition` is the
/// combined object (full name, Enchantment — Room); each door carries its
/// own name, cost, and abilities, live only while that door is unlocked.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct RoomDoors {
    pub left: RoomDoor,
    pub right: RoomDoor,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct RoomDoor {
    /// Door name (e.g. "Ritual Chamber"). Owned: door names only feed
    /// logs/UI labels, so no `&'static str` interning is needed.
    pub name: String,
    pub cost: ManaCost,
    pub triggered_abilities: Vec<TriggeredAbility>,
    pub activated_abilities: Vec<ActivatedAbility>,
    #[serde(default)]
    pub static_abilities: Vec<StaticAbility>,
}

/// CR 709 — the split layout. The left half lives on the parent
/// [`CardDefinition`]'s own `cost` / `card_types` / `effect`; this struct
/// carries the right half plus the Fuse flag.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct SplitCard {
    pub right: SplitHalf,
    /// CR 702.102 — Fuse: may cast both halves as one spell from hand.
    pub fuse: bool,
    /// CR 702.127 — Aftermath: the right half can be cast *only* from the
    /// graveyard (`GameAction::CastAftermath`), and is exiled on resolution.
    /// The left half is cast from hand normally and lands in the graveyard,
    /// where the aftermath half then becomes available.
    pub aftermath: bool,
}

/// One half of a split card (the left half's data lives directly on the
/// parent [`CardDefinition`]). The half's name isn't stored — the combined
/// card name on the parent definition is used for the log.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct SplitHalf {
    pub cost: ManaCost,
    /// Instant or Sorcery (governs cast timing).
    pub card_types: Vec<CardType>,
    pub effect: crate::effect::Effect,
}

impl SplitHalf {
    /// True if this half can be cast at instant speed.
    pub fn is_instant_speed(&self) -> bool {
        self.card_types.contains(&CardType::Instant)
    }
}

/// CR 716 — the instant/sorcery "adventure" half of an Adventurer card. The
/// creature half lives on the parent [`CardDefinition`]; this struct holds
/// only what the adventure spell needs to be cast and resolved.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct Adventure {
    #[serde(with = "crate::static_str_serde")]
    pub name: crate::static_str_serde::StaticStr,
    pub cost: ManaCost,
    /// Instant or Sorcery (governs cast timing).
    pub card_types: Vec<CardType>,
    pub effect: crate::effect::Effect,
}

impl Adventure {
    /// True if the adventure half can be cast at instant speed.
    pub fn is_instant_speed(&self) -> bool {
        self.card_types.contains(&CardType::Instant)
    }
}

/// A "[cost], Discard this card: [effect]" ability usable from the hand at
/// instant speed (Magma Opus's {U/R}{U/R} Treasure mode). The effect resolves
/// as a targetless activated ability with the card as its source.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct DiscardActivated {
    pub cost: ManaCost,
    pub effect: crate::effect::Effect,
}

/// CR 702.174 — Gift. The printed spell's base resolution lives in the parent
/// [`CardDefinition::effect`]; when the gift is promised, the spell resolves
/// `gifted_effect` (which itself bestows the promised gift on the opponent
/// before its other effects). `label` is the gift's printed name, for the
/// client's "Gift a Food / a card / a tapped Fish" prompt.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct Gift {
    #[serde(with = "crate::static_str_serde")]
    pub label: crate::static_str_serde::StaticStr,
    pub gifted_effect: crate::effect::Effect,
}

/// CR 701.67 — Waterbend. The "waterbend {N}" additional cast cost. `amount`
/// is the generic to pay (a [`Value`] so `waterbend {X}` reads the chosen X);
/// `optional` marks "you may waterbend {N}" riders, where paying enables an
/// "if its additional cost was paid" clause (`Predicate::SpellWasWaterbend`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(bound = "")]
pub struct Waterbend {
    pub amount: Value,
    #[serde(default)]
    pub optional: bool,
}

impl Default for Waterbend {
    fn default() -> Self {
        Waterbend { amount: Value::ZERO, optional: false }
    }
}

/// CR 702.160 — the Prototype alternative cast of a Brothers' War artifact
/// creature. The printed (full) cost/color/size live on the parent
/// [`CardDefinition`]; this holds the smaller, colored prototype face.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Prototype {
    pub cost: ManaCost,
    pub power: i32,
    pub toughness: i32,
}

/// CR 702.139 — the deck-construction restriction a Companion imposes on your
/// starting deck. If every card in the deck satisfies it, the companion may be
/// brought from the sideboard to hand once (`GameAction::CompanionToHand`,
/// {3}). Checked by `format::companion_restriction_met`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompanionRule {
    /// Lurrus — every permanent card has mana value ≤ N.
    PermanentsManaValueAtMost(u32),
    /// Keruga — every card with mana value ≥ N (lands exempt).
    NonlandManaValueAtLeast(u32),
    /// Gyruda — every card has even mana value (lands exempt).
    NonlandEvenManaValue,
    /// Obosh — every card has odd mana value (lands exempt).
    NonlandOddManaValue,
    /// Jegantha — no card's mana cost contains two or more of the same mana
    /// symbol (`{R}{R}`, `{G}{G}`, hybrid pairs, etc.).
    NoDuplicateManaSymbols,
    /// Lutri — at most one copy of each nonland card (singleton).
    Singleton,
    /// Kaheera — every creature card is among these types.
    CreatureTypesAmong(Vec<CreatureType>),
    /// Umori — every nonland card shares one card type.
    NonlandShareACardType,
    /// Yorion — the deck contains at least N cards beyond the format minimum.
    DeckSizeAtLeastOverMinimum(u32),
    /// Zirda — every permanent card has an activated ability.
    PermanentsHaveActivatedAbility,
}

/// CR 707 — "enters as a copy of [filter] permanent" spec, stored on
/// `CardDefinition.enters_as_copy`. The copier becomes a copy of the
/// chosen permanent; `extra_creature_types` are layered on top of the
/// copied subtypes (Phantasmal Image's "it's an Illusion in addition to
/// its other types").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EntersAsCopy {
    #[serde(default)]
    pub filter: SelectionRequirement,
    #[serde(default)]
    pub extra_creature_types: Vec<CreatureType>,
    /// Triggered abilities layered on top of the copy (Phantasmal Image's
    /// "it gains 'When this becomes the target of a spell or ability,
    /// sacrifice it'"). Appended after the copiable characteristics are
    /// stamped, so they survive the definition rewrite.
    #[serde(default)]
    pub extra_triggered: Vec<crate::effect::TriggeredAbility>,
    /// Keywords layered on top of the copy (Stunt Double's "except it has
    /// flash" — though flash matters at cast time; Sakashima-style riders).
    #[serde(default)]
    pub extra_keywords: Vec<Keyword>,
    /// CR 707.2 name-retention exception ("except its name is still ~").
    /// When true the copier keeps its own printed name instead of the
    /// copied object's.
    #[serde(default)]
    pub keep_name: bool,
    /// Card types layered on top of the copy ("except it's an artifact in
    /// addition to its other types" — Phyrexian Metamorph). Added after the
    /// copiable characteristics are stamped, so they survive the rewrite.
    #[serde(default)]
    pub extra_card_types: Vec<CardType>,
    /// Land types it has besides the copied ones ("except it's a Cave in
    /// addition to its other types", Echoing Deeps).
    #[serde(default)]
    pub extra_land_types: Vec<LandType>,
    /// CR 707.2 — "except it's legendary in addition to its other types"
    /// (Sakashima the Impostor). Added after the copiable characteristics are
    /// stamped.
    #[serde(default)]
    pub legendary: bool,
    /// CR 707.9b — "except it's not legendary." When true the copy strips the
    /// Legendary supertype so it doesn't trigger the legend rule (Mirror Image).
    #[serde(default)]
    pub non_legendary: bool,
    /// "You may have this enter **tapped** as a copy" (Vesuva): the copy
    /// enters tapped; declining leaves it untapped.
    #[serde(default)]
    pub tapped: bool,
    /// Activated abilities layered on top of the copy (Mercurial Pretender's
    /// "except it has '{2}{U}{U}: Return this creature to its owner's hand'").
    #[serde(default)]
    pub extra_activated: Vec<crate::effect::ActivatedAbility>,
    /// Static abilities layered on top of the copy (Sakashima of a Thousand
    /// Faces — "except it has Sakashima's other abilities", i.e. "the legend
    /// rule doesn't apply to permanents you control").
    #[serde(default)]
    pub extra_static: Vec<crate::effect::StaticAbility>,
    /// CR 707.2 — "a copy of any creature card in a graveyard" (Body Double):
    /// the copy source is a card in any graveyard matching `filter` rather
    /// than a permanent.
    #[serde(default)]
    pub from_graveyards: bool,
    /// "a copy of a creature card in exile with a takeover counter on it"
    /// (The Master, Formed Anew): the copy source is an exiled card matching
    /// `filter` that carries this counter.
    #[serde(default)]
    pub from_exile_with_counter: Option<CounterType>,
    /// CR 707.2 — "except it's an artifact … (It's not a creature.)"
    /// (Machine God's Effigy): the copy loses the creature type it copied.
    #[serde(default)]
    pub not_a_creature: bool,
    /// Supertypes layered on top of the copy ("legendary and snow in
    /// addition to its other types" — Moritte of the Frost's snow half).
    #[serde(default)]
    pub extra_supertypes: Vec<Supertype>,
    /// CR 707.9 + 614.1c — "except it enters with N additional [kind]
    /// counters if it's a [filter]" (Moritte of the Frost): placed as the copy
    /// enters, not by a trigger. Each entry applies when the copy matches.
    #[serde(default)]
    pub extra_counters: Vec<(SelectionRequirement, CounterType, u32)>,
    /// CR 707.9 + 614.1c — "except it enters with a shield counter on it if
    /// you control that creature" (Undercover Operative): like
    /// `extra_counters`, but `filter` reads the copied permanent (checked
    /// from the copier's controller's view) rather than the copy.
    #[serde(default)]
    pub copied_counters: Vec<(SelectionRequirement, CounterType, u32)>,
    /// CR 707.9 + 614.1c — "it enters with additional counters on it equal
    /// to the same number and kinds of counters the copied permanent has on
    /// it" (Dominion Saboteur). Plain counters; keyword counters are not read.
    #[serde(default)]
    pub mirror_counters: bool,
    /// "except it enters with X additional [kind] counters" (Altered Ego): only
    /// as a copy, X the one paid.
    #[serde(default)]
    pub x_counters: Option<CounterType>,
    /// "except it's a Vehicle artifact with crew N and it loses all other
    /// card types" (Imposter Mech): the copy is an artifact only, with the
    /// Vehicle subtype and crew N; subtypes of the lost types go with them.
    #[serde(default)]
    pub as_vehicle_crew: Option<u32>,
    /// "When you do, tap the copied creature and it doesn't untap during its
    /// controller's untap step for as long as [the copier stays]" (Wall of
    /// Stolen Identity).
    #[serde(default)]
    pub lock_copied: bool,
    /// "When you do, exile that card" (Superior Spider-Man): a reflexive
    /// trigger (CR 603.12) exiles the graveyard card the copy was taken from.
    #[serde(default)]
    pub exile_copied: bool,
    /// "As this enters, you may have it become a copy of … **until end of
    /// turn**" (Cursed Mirror): the copy, and every rider above, ends at the
    /// cleanup step (`BecomeCopyOfFor`) and the printed card returns.
    #[serde(default)]
    pub until_end_of_turn: bool,
    /// "…until this creature is turned face down" (Vesuvan Shapeshifter):
    /// the copy is `Duration::UntilTurnedFaceDown`.
    #[serde(default)]
    pub until_turned_face_down: bool,
    /// "As this creature enters **or is turned face up**" (Vesuvan
    /// Shapeshifter): the turn-up special action offers the copy too (CR
    /// 708.8).
    #[serde(default)]
    pub as_turned_face_up: bool,
    /// CR 707.9b — "except it's 4/4": the copy's base power and toughness,
    /// overriding the copied values and any copied characteristic-defining
    /// P/T (Lazotep Convert).
    #[serde(default)]
    pub override_pt: Option<(i32, i32)>,
    /// "…and it has 'This creature's power and toughness are each equal to
    /// …'" (Colossal Clone Master): a characteristic-defining P/T the copy
    /// gains, replacing the copied P/T (CR 707.9b).
    #[serde(default)]
    pub override_dynamic_pt: Option<DynamicPt>,
    /// "…and its power and toughness are equal to this creature's power and
    /// toughness" (Hulking Metamorph): the copier's own base P/T as it
    /// enters — its prototype size when cast prototyped (CR 702.160 +
    /// 707.9b) — overrides the copied values.
    #[serde(default)]
    pub keep_own_pt: bool,
    /// CR 707.9 — "except it's black in addition to its other colors"
    /// (Lazotep Convert): colors added to the copied ones.
    #[serde(default)]
    pub add_colors: Vec<Color>,
    /// CR 707.9b — "except it doesn't copy that creature's color" (Vesuvan
    /// Doppelganger): the copy keeps the copier's own colors.
    #[serde(default)]
    pub keep_own_colors: bool,
    /// A condition the "may have it enter as a copy" depends on, read as it
    /// enters — raid's "if you attacked this turn" (Protean Raider). `None`
    /// is unconditional.
    #[serde(default)]
    pub condition: Option<crate::effect::Predicate>,
}

/// CR 614 — one mode of a `CardDefinition.enters_as_choice` as-enters
/// replacement. The chosen mode's `power`/`toughness` overwrite the printed
/// (`*/*`) base and its `keywords` are granted. Corrupted Shapeshifter's
/// "a 3/3 with flying, a 2/5 with vigilance, or a 0/12 with defender."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EntersChoiceMode {
    pub power: i32,
    pub toughness: i32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
    /// Creature types gained in addition to its own (Primal Clay's Wall).
    #[serde(default)]
    pub creature_types: Vec<CreatureType>,
    /// A coin picks, heads for the first of the two modes (Molten Sentry). Read off the first.
    #[serde(default)]
    pub by_coin: bool,
}

/// CR 614 — one arm of a `CardDefinition.enter_modes` persistent mode choice.
/// The chosen arm's abilities are baked onto the permanent when it enters
/// (Tarkir Siege cycle). `label` is the printed mode name ("Abzan", "Mardu").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EnterMode {
    #[serde(with = "crate::static_str_serde")]
    pub label: crate::static_str_serde::StaticStr,
    #[serde(default)]
    pub triggered_abilities: Vec<crate::effect::TriggeredAbility>,
    #[serde(default)]
    pub static_abilities: Vec<crate::effect::StaticAbility>,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
}

/// An expansion a card name was *originally* printed in — the reference set
/// for `SelectionRequirement::OriginallyPrintedIn` (CR 201.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OriginalSet {
    Antiquities,
    ArabianNights,
    Homelands,
}

impl OriginalSet {
    /// The set's full name list. Reprints share the name, so a matching
    /// printed name is the whole test.
    pub fn contains(self, name: &str) -> bool {
        match self {
            OriginalSet::Antiquities => ANTIQUITIES_NAMES.binary_search(&name).is_ok(),
            OriginalSet::ArabianNights => ARABIAN_NIGHTS_NAMES.binary_search(&name).is_ok(),
            OriginalSet::Homelands => HOMELANDS_NAMES.binary_search(&name).is_ok(),
        }
    }
}

/// Antiquities' 85 distinct card names, sorted for `binary_search`.
static ANTIQUITIES_NAMES: [&str; 85] = [
    "Amulet of Kroog", "Argivian Archaeologist", "Argivian Blacksmith", "Argothian Pixies",
    "Argothian Treefolk", "Armageddon Clock", "Artifact Blast", "Artifact Possession",
    "Artifact Ward", "Ashnod's Altar", "Ashnod's Battle Gear", "Ashnod's Transmogrant", "Atog",
    "Battering Ram", "Bronze Tablet", "Candelabra of Tawnos",
    "Circle of Protection: Artifacts", "Citanul Druid", "Clay Statue", "Clockwork Avian",
    "Colossus of Sardia", "Coral Helm", "Crumble", "Cursed Rack", "Damping Field", "Detonate",
    "Drafna's Restoration", "Dragon Engine", "Dwarven Weaponsmith", "Energy Flux",
    "Feldon's Cane", "Gaea's Avenger", "Gate to Phyrexia", "Goblin Artisans",
    "Golgothian Sylex", "Grapeshot Catapult", "Haunting Wind", "Hurkyl's Recall",
    "Ivory Tower", "Jalum Tome", "Martyrs of Korlis", "Mightstone", "Millstone",
    "Mishra's Factory", "Mishra's War Machine", "Mishra's Workshop", "Obelisk of Undoing",
    "Onulet", "Orcish Mechanics", "Ornithopter", "Phyrexian Gremlins", "Power Artifact",
    "Powerleech", "Priest of Yawgmoth", "Primal Clay", "Rakalite", "Reconstruction",
    "Reverse Polarity", "Rocket Launcher", "Sage of Lat-Nam", "Shapeshifter", "Shatterstorm",
    "Staff of Zegon", "Strip Mine", "Su-Chi", "Tablet of Epityr", "Tawnos's Coffin",
    "Tawnos's Wand", "Tawnos's Weaponry", "Tetravus", "The Rack", "Titania's Song",
    "Transmute Artifact", "Triskelion", "Urza's Avenger", "Urza's Chalice", "Urza's Mine",
    "Urza's Miter", "Urza's Power Plant", "Urza's Tower", "Wall of Spears", "Weakstone",
    "Xenic Poltergeist", "Yawgmoth Demon", "Yotian Soldier",
];

/// Homelands' 115 distinct card names, sorted for `binary_search`.
static HOMELANDS_NAMES: [&str; 115] = [
    "Abbey Gargoyles", "Abbey Matron", "Aether Storm", "Aliban's Tower", "Ambush", "Ambush Party",
    "An-Havva Constable", "An-Havva Inn", "An-Havva Township", "An-Zerrin Ruins", "Anaba Ancestor",
    "Anaba Bodyguard", "Anaba Shaman", "Anaba Spirit Crafter", "Apocalypse Chime", "Autumn Willow",
    "Aysen Abbey", "Aysen Bureaucrats", "Aysen Crusader", "Aysen Highway", "Baki's Curse", "Baron Sengir",
    "Beast Walkers", "Black Carriage", "Broken Visage", "Carapace", "Castle Sengir", "Cemetery Gate",
    "Chain Stasis", "Chandler", "Clockwork Gnomes", "Clockwork Steed", "Clockwork Swarm", "Coral Reef",
    "Dark Maze", "Daughter of Autumn", "Death Speakers", "Didgeridoo", "Drudge Spell", "Dry Spell",
    "Dwarven Pony", "Dwarven Sea Clan", "Dwarven Trader", "Ebony Rhino", "Eron the Relentless",
    "Evaporate", "Faerie Noble", "Feast of the Unicorn", "Feroz's Ban", "Folk of An-Havva", "Forget",
    "Funeral March", "Ghost Hounds", "Giant Albatross", "Giant Oyster", "Grandmother Sengir",
    "Greater Werewolf", "Hazduhr the Abbot", "Headstone", "Heart Wolf", "Hungry Mist", "Ihsan's Shade",
    "Irini Sengir", "Ironclaw Curse", "Jinx", "Joven", "Joven's Ferrets", "Joven's Tools", "Koskun Falls",
    "Koskun Keep", "Labyrinth Minotaur", "Leaping Lizard", "Leeches", "Mammoth Harness", "Marjhan",
    "Memory Lapse", "Merchant Scroll", "Mesa Falcon", "Mystic Decree", "Narwhal", "Orcish Mine",
    "Primal Order", "Prophecy", "Rashka the Slayer", "Reef Pirates", "Renewal", "Retribution",
    "Reveka, Wizard Savant", "Root Spider", "Roots", "Roterothopter", "Rysorian Badger", "Samite Alchemist",
    "Sea Sprite", "Sea Troll", "Sengir Autocrat", "Sengir Bats", "Serra Aviary", "Serra Bestiary",
    "Serra Inquisitors", "Serra Paladin", "Serrated Arrows", "Shrink", "Soraya the Falconer",
    "Spectral Bears", "Timmerian Fiends", "Torture", "Trade Caravan", "Truce", "Veldrane of Sengir",
    "Wall of Kelp", "Willow Faerie", "Willow Priestess", "Winter Sky", "Wizards' School",
];

/// Arabian Nights' 78 distinct card names, sorted for `binary_search`.
static ARABIAN_NIGHTS_NAMES: [&str; 78] = [
    "Abu Ja'far", "Aladdin", "Aladdin's Lamp", "Aladdin's Ring", "Ali Baba", "Ali from Cairo",
    "Army of Allah", "Bazaar of Baghdad", "Bird Maiden", "Bottle of Suleiman", "Brass Man",
    "Camel", "City in a Bottle", "City of Brass", "Cuombajj Witches", "Cyclone",
    "Dancing Scimitar", "Dandân", "Desert", "Desert Nomads", "Desert Twister",
    "Diamond Valley", "Drop of Honey", "Ebony Horse", "El-Hajjâj", "Elephant Graveyard",
    "Erg Raiders", "Erhnam Djinn", "Eye for an Eye", "Fishliver Oil", "Flying Carpet",
    "Flying Men", "Ghazbán Ogre", "Giant Tortoise", "Guardian Beast", "Hasran Ogress",
    "Hurr Jackal", "Ifh-Bíff Efreet", "Island Fish Jasconius", "Island of Wak-Wak",
    "Jandor's Ring", "Jandor's Saddlebags", "Jeweled Bird", "Jihad", "Junún Efreet",
    "Juzám Djinn", "Khabál Ghoul", "King Suleiman", "Kird Ape", "Library of Alexandria",
    "Magnetic Mountain", "Merchant Ship", "Metamorphosis", "Mijae Djinn", "Moorish Cavalry",
    "Mountain", "Nafs Asp", "Oasis", "Old Man of the Sea", "Oubliette", "Piety", "Pyramids",
    "Repentant Blacksmith", "Ring of Ma'rûf", "Rukh Egg", "Sandals of Abdallah", "Sandstorm",
    "Serendib Djinn", "Serendib Efreet", "Shahrazad", "Sindbad", "Singing Tree",
    "Sorceress Queen", "Stone-Throwing Devils", "Unstable Mutation", "War Elephant",
    "Wyluli Wolf", "Ydwen Efreet",
];

fn one_u32() -> u32 { 1 }

/// [`CardDefinition::has_name`] over a bare name: `name` ("Fire // Ice")
/// has `n` ("Fire") per CR 709.4a; the empty `n` matches nothing.
pub fn name_has(name: &str, n: &str) -> bool {
    !n.is_empty() && (name == n || name.contains(" // ") && name.split(" // ").any(|h| h == n))
}

impl CardDefinition {
    /// CR 709.4a — an object has a chosen name if one of its names is that
    /// name: a split card or Room ("Fire // Ice") has each half's name too.
    /// The empty name (nothing named, a fully locked Room) matches nothing.
    pub fn has_name(&self, n: &str) -> bool {
        name_has(self.name, n)
    }

    /// The `i`th half's name of a split card or Room (CR 709.4a); the whole
    /// name for any other card.
    pub fn half_name(&self, i: usize) -> &'static str {
        let name: &'static str = self.name;
        name.split(" // ").nth(i).unwrap_or(name)
    }

    /// `self` with `modes_widen` set — the builder form for a helper-built card.
    pub fn widening_modes(mut self, w: ModesWiden) -> Self {
        self.modes_widen = Some(w);
        self
    }
}

/// When a "choose one" spell may choose more (`CardDefinition::modes_widen`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModesWiden {
    /// Choosing more is the kicked cast.
    Kicked,
    /// Choosing more needs this to hold as the spell is cast.
    If(crate::effect::Predicate),
}

/// CR 601.2b/601.2f — an additional cost paid as the spell is cast, listed
/// in `CardDefinition.additional_cast_cost`. Determined and paid during
/// casting; the spell can't be cast unless every cost is payable.
/// CR 702.120a — what one escalate payment is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Escalate {
    /// "Escalate {1}" (Collective Defiance).
    Mana(crate::mana::ManaCost),
    /// "Escalate—Discard a card" / "—Tap an untapped creature you control".
    Cost(AdditionalCastCost),
}

impl Escalate {
    /// The non-mana additional cost of `extra` modes beyond the first.
    pub fn times(&self, extra: u32) -> Option<AdditionalCastCost> {
        let Escalate::Cost(c) = self else { return None };
        if extra == 0 {
            return None;
        }
        Some(match c {
            AdditionalCastCost::Discard { count, filter } => {
                AdditionalCastCost::Discard { count: count * extra, filter: filter.clone() }
            }
            AdditionalCastCost::TapPermanents { filter, count } => {
                AdditionalCastCost::TapPermanents { filter: filter.clone(), count: count * extra }
            }
            other => other.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]

pub enum AdditionalCastCost {
    /// "As an additional cost to cast this spell, sacrifice [count] [filter]."
    /// The first sacrificed permanent's power becomes the spell's X (read at
    /// resolution via `Value::XFromCost`) — powers Tend the Pests. `count`
    /// defaults to 1 for snapshots/cards predating the field.
    SacrificePermanent {
        filter: SelectionRequirement,
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// "As an additional cost to cast this spell, you may sacrifice one or
    /// more [filter]" (Plumb the Forbidden). The caster communicates the
    /// chosen count as the cast's `x_value`; the cast pipeline rewrites
    /// this into `SacrificePermanent { count: x }` before payment, so
    /// downstream payment/trigger machinery is shared.
    SacrificeAnyNumber { filter: SelectionRequirement },
    /// "As an additional cost to cast this spell, sacrifice all [filter]"
    /// (Soulblast). Concretized to a `SacrificePermanent` of the live count at
    /// cast time.
    SacrificeAll { filter: SelectionRequirement },
    /// "As an additional cost to cast this spell, sacrifice half the
    /// [filter] you control, rounded up" (Tectonic Split). Concretized to a
    /// `SacrificePermanent` of half the live count at cast time.
    SacrificeHalfRoundedUp { filter: SelectionRequirement },
    /// "As an additional cost, discard N card(s)." When `filter` is set, the
    /// discard is restricted to matching cards ("discard a land card" —
    /// Magmatic Insight); `None` allows any card (Big Score, Illuminate
    /// History). The cast is rejected if the hand holds fewer than `count`
    /// matching cards.
    Discard {
        count: u32,
        #[serde(default)]
        filter: Option<SelectionRequirement>,
    },
    /// "As an additional cost to cast this spell, discard N cards at random"
    /// (Acceptable Losses). The caster gets no pick, so the cost never
    /// suspends.
    DiscardRandom { count: u32 },
    /// "Discard X cards", where X is the cast's chosen X (Conflagrate's
    /// flashback). Concretized to a `Discard` of that count at cast time.
    DiscardXFromCost,
    /// "Discard X [filter] cards" (Scorched Earth's lands), as above.
    DiscardXMatchingFromCost { filter: SelectionRequirement },
    /// "Remove X loyalty counters from among planeswalkers you control. … X
    /// can't be 0" (Light Up the Night's flashback), X the cast's chosen X.
    RemoveLoyaltyXFromCost,
    /// The above with its X settled.
    RemoveLoyalty { count: u32 },
    /// "As an additional cost to cast this spell, exile X [filter] cards from
    /// your graveyard" (Haunting Misery). Like `DiscardXFromCost`, X is the
    /// cast's declared `x_value` even though the mana cost has no `{X}` pip.
    ExileFromGraveyardXFromCost { filter: SelectionRequirement },
    /// "Sacrifice X [filter]", X the cast's chosen X (Firecat Blitz's
    /// flashback). Concretized to a counted `SacrificePermanent` at cast time.
    SacrificeXFromCost { filter: SelectionRequirement },
    /// "Discard X cards at random", where X is the cast's chosen X
    /// (Devastating Dreams). Concretized to a `DiscardRandom` at cast time.
    DiscardXRandomFromCost,
    /// "Discard your hand" (Kaervek's Spite), empty or not. Concretized to a
    /// `Discard` of the rest of the hand at cast time.
    DiscardHand,
    /// "As an additional cost to cast this spell, return N permanent(s) you
    /// control matching `filter` to their owner's hand." Devour in Flames
    /// ("return a land you control"). Auto-picker bounces the lowest-impact
    /// matches (tapped first, then lowest mana value).
    ReturnToHand {
        filter: SelectionRequirement,
        #[serde(default = "one_u32")]
        count: u32,
        /// The count is the spell's announced X instead of `count` (Infernal
        /// Harvest's "return X Swamps you control").
        #[serde(default)]
        count_x: bool,
    },
    /// "As an additional cost to cast this spell, exile [count] [filter]
    /// card(s) from your graveyard." The auto-picker exiles the lowest-MV
    /// matches and the first one's mana value becomes X (`Value::XFromCost`;
    /// Draconic Intervention). Rejected if fewer than `count` match. `count`
    /// defaults to 1 for older snapshots (Abhorrent Oculus exiles six).
    ExileFromGraveyard {
        filter: SelectionRequirement,
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// "…exile [count] [filter] card(s) from your graveyard or pay [pay]"
    /// (Soaring Stoneglider). The registered cost, and so the mana value, stays
    /// printed. With enough matches the exile half is paid (lowest MV, as
    /// `ExileFromGraveyard`); otherwise `pay` joins the cost symbol for symbol
    /// (`or_pay_cost_symbols`). No "which half?" chooser for `wants_ui` seats
    /// yet, as with `SacrificeOrPay`.
    ExileFromGraveyardOrPay {
        filter: SelectionRequirement,
        #[serde(default = "one_u32")]
        count: u32,
        pay: crate::mana::ManaCost,
    },
    /// "As an additional cost to cast this spell, reveal a [filter] card from
    /// your hand or pay {pay}." Silvergill Adept. When the caster's hand
    /// (excluding the spell itself) holds a matching card the cost is free
    /// (the reveal is knowledge-only); otherwise `pay` generic is added to
    /// the spell's cost via `extra_cost_for_spell`.
    RevealFromHandOrPay {
        filter: SelectionRequirement,
        pay: u32,
    },
    /// "As an additional cost to cast this spell, reveal a [filter] card from
    /// your hand." The card stays in hand; its power is stamped for the body to
    /// read via `Value::RevealedForCostPower` (Titan's Presence). Announcing is
    /// gated on having a match.
    RevealFromHand { filter: SelectionRequirement },
    /// "As an additional cost to cast this spell, put a card an opponent
    /// owns from exile into that player's graveyard." (Process — Processor
    /// Assault.)
    ProcessExile,
    /// "As an additional cost to cast this spell, sacrifice a [filter] or
    /// pay {pay}." (Bayou Groff.) When the caster controls a matching
    /// permanent the sacrifice half is paid (auto-picking the cheapest
    /// match); otherwise `pay` generic joins the cost via
    /// `extra_cost_for_spell`. A "which half?" chooser for `wants_ui`
    /// seats is a follow-up.
    SacrificeOrPay {
        filter: SelectionRequirement,
        pay: u32,
        /// The pay half's coloured pips beside its generic `pay` ("or pay
        /// {3}{B}" — Eaten Alive), joined by `or_pay_cost_symbols`.
        #[serde(default)]
        pay_pips: Vec<crate::mana::Color>,
    },
    /// "As an additional cost to cast this spell, tap any number of untapped
    /// [filter] you control" (Burn at the Stake): the count is the cast's X.
    TapAnyNumber { filter: SelectionRequirement },
    /// "As an additional cost to cast this spell, tap N untapped permanents you
    /// control matching `filter`." Guardian of the Great Door ("tap four
    /// untapped artifacts, creatures, and/or lands you control"). The cast is
    /// rejected unless that many untapped matches exist; the auto-picker taps
    /// the lowest-impact ones (non-mana sources, then lowest mana value).
    TapPermanents {
        filter: SelectionRequirement,
        count: u32,
    },
    /// "Tap any number of untapped [filter] you control with total power
    /// `power` or more" — teamwork N (Go Nuts!), as an optional kicker-slot
    /// cost. Auto-pays biggest first, so the fewest are tapped.
    TapTotalPower {
        filter: SelectionRequirement,
        power: u32,
    },
    /// "As an additional cost to cast this spell, pay N life." (CR 119.4 —
    /// payable only if life ≥ N.) Deep Analysis's "Flashback—{1}{U}, Pay 3
    /// life". Paid immediately during casting, so any "loses life" watcher
    /// fires before the spell resolves.
    PayLife { amount: u32 },
    /// "As an additional cost to cast this spell, pay X life" (Toxic Deluge):
    /// concretized to `PayLife { amount: X }` from the cast's X before payment,
    /// so CR 119.4's "life ≥ X" gates the cast.
    PayLifeX,
    /// "As an additional cost to cast this spell, pay N life for each target"
    /// (Phyrexian Purge): concretized to `PayLife` from the cast's target count.
    PayLifePerTarget { per: u32 },
    /// "As an additional cost to cast this spell, exile [count] [filter]
    /// permanent(s) you control." (Necrotic Fumes.) Auto-picker exiles the
    /// cheapest matches (tokens first, then lowest mana value); a `wants_ui`
    /// caster is prompted like a sacrifice pick.
    ExilePermanent {
        filter: SelectionRequirement,
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// "As an additional cost, sacrifice a [filter] or pay N life." (Final
    /// Payment.) Auto path: sacrifice a matching token if one exists, else
    /// pay the life when affordable, else sacrifice the cheapest match.
    SacrificeOrPayLife {
        filter: SelectionRequirement,
        life: u32,
    },
    /// "As an additional cost to cast this spell, choose a creature you control
    /// or reveal a creature card from your hand." (Monstrous Emergence.) The
    /// chosen/revealed creature's power is threaded into the spell's X (read via
    /// `Value::XFromCost`); nothing is sacrificed or moved. Rejected if the
    /// caster controls no creature and reveals none. Auto-picks the highest
    /// power (battlefield first, then hand).
    ChooseOrRevealCreature,
    /// "…, choose a creature you control or a warped creature card you own in
    /// exile" (Close Encounter); its power becomes the spell's X as above.
    ChooseCreatureOrWarped,
    /// "As an additional cost to cast this spell, you may behold a [filter]"
    /// whose power the spell then reads (CR 701.4a — Dragon's Fire). Taken
    /// only for a power of `at_least` or more (where it beats the default the
    /// body falls back to), threaded into X as `ChooseOrRevealCreature`'s.
    BeholdPower { filter: SelectionRequirement, at_least: u32 },
    /// "As an additional cost to cast this spell, behold a [filter] and exile
    /// it" (Champions of the Perfect): exile a [filter] card from your hand or
    /// a [filter] permanent you control. The exiled card is linked to the
    /// spell (`exiled_with`, CR 607.2a) so the permanent's "return the exiled
    /// card" reads it back through `Selector::CardExiledWithSource`. Auto-pay
    /// takes a hand card first (it comes back), else the cheapest permanent.
    BeholdAndExile { filter: SelectionRequirement },
    /// "As an additional cost to cast this spell, forage or pay {pay}." (Feed
    /// the Cycle.) When the caster can forage (three cards in the graveyard or a
    /// Food to sacrifice) the forage half is paid; otherwise `pay` generic joins
    /// the cost via `extra_cost_for_spell`. CR 701.61.
    ForageOrPay { pay: u32 },
    /// "As an additional cost to cast this spell, discard a card or pay
    /// {pay}" (Pumpkin Bombardment). With another card in hand the discard
    /// half is paid; otherwise `pay` generic joins the cost.
    DiscardOrPay { pay: u32 },
    /// "Pay `life` life or pay {`pay`}" (Redirect Lightning). Life is paid
    /// while it leaves the caster at 10 or more (`pick_one_of_cost`'s line),
    /// else `pay` generic joins the cost via `extra_cost_for_spell`.
    PayLifeOrPay { life: u32, pay: u32 },
    /// "As an additional cost, (you may) collect evidence N" (CR 701.59 — exile
    /// cards with total mana value ≥ `amount` from your graveyard). When
    /// `optional`, whether it was paid is read via
    /// `Predicate::SpellCollectedEvidence` (Behind the Mask) and can unlock a
    /// `self_cost_reduction_if_collect_evidence` discount (Bite Down on Crime).
    /// The auto-decider collects whenever it can.
    CollectEvidence {
        amount: u32,
        #[serde(default)]
        optional: bool,
    },
    /// "As an additional cost, an opponent gains N life" (Roar of Jukai's
    /// splice cost). Always payable; the caster's first opponent gains it.
    OpponentGainsLife { amount: u32 },
    /// CR 701.68 — "blight N" as a cost: put N -1/-1 counters on a creature
    /// you control (Burning Curiosity's optional "you may blight 1", as a
    /// `kicker_action_cost`). Payable while you control a creature.
    Blight { n: u32 },
    /// "As an additional cost, blight N or pay {P}" (Bogslither's Embrace):
    /// the `…OrPay` shape — with a creature to blight the blight half is paid,
    /// else the pay half joins the cost (CR 601.2b, 701.68b).
    BlightOrPay { n: u32, pay: u32 },
    /// CR 701.4a — "behold a [filter]": choose a [filter] permanent you control
    /// or reveal a [filter] card from your hand; nothing moves. As a
    /// `kicker_action_cost` it is "you may behold", read by
    /// `Predicate::SpellWasKicked` (Hulk's Thunderclap).
    Behold { filter: SelectionRequirement },
    /// CR 701.4a — "choose a creature type and behold `count` creatures of that
    /// type" (Celestial Reunion, as a `kicker_action_cost`): the type is chosen
    /// as the cost is announced and stamped on the spell's
    /// `chosen_creature_type`; nothing moves.
    BeholdOfChosenType { count: u32 },
    /// "As an additional cost to cast this spell, exile a [filter] card from
    /// your graveyard", the spell reading that card's power (Corpse
    /// Explosion): the greatest-power match goes, its power becoming the X
    /// `Value::XFromCost` reads.
    ExileFromGraveyardForPower { filter: SelectionRequirement },
    /// CR 701.4a — "behold a [filter] or pay {pay}": with no matching
    /// permanent you control and no matching card in hand (the spell aside),
    /// `pay` generic joins the cost (Lys Alana Dignitary).
    BeholdOrPay { filter: SelectionRequirement, pay: u32 },
    /// CR 701.68a + 601.2b — "blight X. X can't be greater than the greatest
    /// toughness among creatures you control" (Soul Immolation): X -1/-1
    /// counters on a creature you control, X threaded into the spell's X
    /// (read via `Value::XFromCost`). Auto: X is that greatest toughness and
    /// the counters go on the cheapest creature (a token first) — X is capped
    /// by the biggest creature, not the one that takes them.
    BlightX,
    /// "You may remove any number of `kind` counters from among creatures you
    /// control" as a discount cost (Hierophant Bio-Titan, paired with a
    /// `SelfCostReducedByValue` over the same `count`). `count` is read at
    /// payment from the caster's side; the counters come off the creatures
    /// carrying the most first. Always payable (zero is a legal choice).
    RemoveCountersAmong { kind: CounterType, count: crate::effect::Value },
    /// "Removing `count` counters from among creatures you control" (any
    /// kinds, CR 122.1) — Falco Spara's library-top casts. Payable while
    /// creatures you control carry that many.
    RemoveCountersFromCreatures { count: u32 },
    /// CR 601.2b — "sacrifice a creature, discard a card, or pay 4 life"
    /// (Dusk Mangler): the caster pays exactly one of the options. Payable
    /// when any option is; the cast pipeline concretizes it to one option
    /// (`GameState::pick_one_of_cost`) before anything is paid.
    OneOf(Vec<AdditionalCastCost>),
    /// "As an additional cost to cast this spell, tap an untapped [filter]
    /// you control or pay {N}" (Disruption Protocol). Same auto-pick as the
    /// other `…OrPay` costs: with an untapped match the tap half is paid
    /// (lowest-impact pick, as `TapPermanents`), else the pay half joins the
    /// cost.
    TapOrPay { filter: SelectionRequirement, pay: u32 },
}

/// The static bonus an Equipment confers on the creature it's attached to.
/// Mirrors the printed "Equipped creature gets +P/+T and has [keywords]"
/// clause. Stored on `CardDefinition.equipped_bonus`; applied by
/// `compute_battlefield` only while the Equipment is attached to a creature
/// that's currently on the battlefield.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipBonus {
    /// Power modification granted to the equipped creature (layer 7c).
    pub power: i32,
    /// Toughness modification granted to the equipped creature (layer 7c).
    pub toughness: i32,
    /// Keywords granted to the equipped creature (layer 6).
    pub keywords: Vec<Keyword>,
    /// Keywords REMOVED from the equipped creature (layer 6 — CR 613.1f).
    /// "Enchanted creature loses flying" (Sky Tether) and similar auras.
    #[serde(default)]
    pub remove_keywords: Vec<Keyword>,
    /// Keywords granted to the equipped creature only during the source's
    /// controller's turn (layer 6, gated on active player). Dragoon's Lance —
    /// "During your turn, equipped creature has flying."
    #[serde(default)]
    pub during_your_turn_keywords: Vec<Keyword>,
    /// "During your turn, equipped creature gets +P/+T" (layer 7c, gated on the
    /// source controller's turn — Knife's "+1/+0" half). `(0, 0)` for the
    /// common always-on case.
    #[serde(default)]
    pub during_your_turn_pt: (i32, i32),
    /// "Equipped/enchanted creature gets +P/+T while `condition` holds" (layer
    /// 7c, gated on a predicate evaluated against the source's controller —
    /// Taste for Mayhem's Hellbent `+2/+0`). `(0, 0, _)` is unused; `None` for
    /// the common unconditional case.
    #[serde(default)]
    pub conditional_pt: Option<(i32, i32, crate::effect::Predicate)>,
    /// Optional board-count scaling (CR 613 layer 7c): the attached creature
    /// gets an additional `per_power`/`per_toughness` for each permanent
    /// matching `filter` the source's controller controls, on top of the flat
    /// `power`/`toughness` (Nettlecyst — "+1/+1 for each artifact and/or
    /// enchantment you control"). `None` for the common static-bonus case.
    #[serde(default)]
    pub scale: Option<EquipScale>,
    /// CR 702.16k — "This effect doesn't remove Auras" (Spectra Ward). The
    /// protection this bonus grants doesn't shed Auras attached to the host,
    /// so the 704.5m sweep skips that host entirely.
    #[serde(default)]
    pub protection_keeps_auras: bool,
    /// "Whenever this Equipment becomes unattached from a permanent,
    /// sacrifice that permanent" (Grafted Wargear, Grafted Exoskeleton) —
    /// queued by `GameState::note_unattached` at every unattach site.
    #[serde(default)]
    pub sacrifice_host_when_unattached: bool,
    /// "Whenever this Equipment becomes unattached from a permanent, destroy
    /// that permanent" (Captain's Hook) — the destroy twin of
    /// `sacrifice_host_when_unattached`, with no controller check.
    #[serde(default)]
    pub destroy_host_when_unattached: bool,
    /// "Enchanted creature can't be the target of spells or abilities your opponents
    /// control": the attachment's controller's opponents, where hexproof is the host's
    /// (Canopy Cover, Shielding Plax).
    #[serde(default)]
    pub untargetable_by_opponents: bool,
    /// CR 702.16k — "This effect doesn't remove this Aura" (Pledge of
    /// Loyalty): the narrower sibling of `protection_keeps_auras`, exempting
    /// only the granting Aura itself from the 704.5m shed.
    #[serde(default)]
    pub protection_keeps_self: bool,
    /// "Enchanted permanent can't be enchanted by other Auras" (Anti-Magic
    /// Aura, Consecrate Land): any other Aura on the host is shed by the
    /// CR 704.5m sweep.
    #[serde(default)]
    pub no_other_auras: bool,
    /// CR 702.16k — "This effect doesn't remove Auras and Equipment you
    /// control that are already attached to it" (Benevolent Blessing): the
    /// 704.5m shed spares Auras sharing this one's controller.
    #[serde(default)]
    pub protection_keeps_yours: bool,
    /// Triggered abilities granted to the equipped creature (CR 702.6e). Each
    /// fires as though printed on the equipped creature — `EventScope::
    /// SelfSource` reads the creature, and a `DealsCombatDamageToPlayer` body
    /// can refer to the damaged player via `PlayerRef::Target(0)`. The Sword
    /// cycle's combat-damage triggers. Empty for the common static-bonus case.
    #[serde(default)]
    pub triggered_abilities: Vec<crate::effect::TriggeredAbility>,
    /// An Aura whose bonus, while it enchants an Equipment, is that
    /// Equipment's "equipped creature gets …" (the Rune cycle — Rune of Might,
    /// Rune of Mortality): the bonus lands on the equipped creature.
    #[serde(default)]
    pub relays_through_equipment: bool,
    /// Equipped creature has "You may look at the top card of your library
    /// any time" (Glowcap Lantern): its controller sees that card (CR 401.5).
    #[serde(default)]
    pub library_top_look: bool,
    /// Activated abilities granted to the equipped creature (CR 702.6e). Each
    /// resolves as though printed on the creature — its `{T}` taps the
    /// creature, `Selector::This` reads the creature. Surfaced through
    /// `granted_abilities_for` alongside the Soulbond/static grants (Wrench's
    /// "{3}, {T}: Tap target creature"). Empty for the common static case.
    #[serde(default)]
    pub activated_abilities: Vec<crate::effect::ActivatedAbility>,
    /// When true, `triggered_abilities` resolve with the **Equipment** as the
    /// trigger source (so `Selector::This` reads the Equipment, not the equipped
    /// creature). Umezawa's Jitte's "whenever equipped creature deals combat
    /// damage, put two charge counters on this Equipment". `false` keeps the
    /// default CR 702.6e behavior (the ability fires off the creature).
    #[serde(default)]
    pub triggers_on_equipment: bool,
    /// Host-conditional riders: each entry applies only while the attached
    /// creature matches its filter ("As long as enchanted creature is green,
    /// it gets +1/+1 and has indestructible" — Shield of the Oversoul,
    /// Steel of the Godhead).
    #[serde(default)]
    pub conditional: Vec<ConditionalEquipBonus>,
    /// Continuous characteristic overrides applied to the host while attached
    /// (the "becomes a 0/1 Fish with no abilities" auras — Ichthyomorphosis,
    /// One with the Stars). Each `Some`/`true` installs the matching layer
    /// modification on the host. `None`/`false` leaves that characteristic
    /// untouched (the common stat-bonus Equipment/Aura case).
    #[serde(default)]
    pub set_base_pt: Option<(i32, i32)>,
    /// When true, the host's base power and toughness are both set (layer 7b)
    /// to the Equipment controller's life total — "equipped creature has base
    /// power and toughness X/X, where X is your life total" (Aettir and Priwen).
    /// Recomputed each layer pass, so it tracks life changes live.
    #[serde(default)]
    pub set_base_pt_controller_life: bool,
    /// "As long as enchanted artifact isn't a creature, it's an artifact
    /// creature with power and toughness each equal to its mana value"
    /// (Animate Artifact): layer 4 adds Creature, 7b sets P/T to its mana
    /// value, while the host's printed card isn't a creature.
    #[serde(default)]
    pub animate_noncreature_mv: bool,
    #[serde(default)]
    pub set_card_types: Option<Vec<CardType>>,
    #[serde(default)]
    pub set_creature_types: Option<Vec<CreatureType>>,
    /// Creature types the host gains *in addition* to its own (the "enchanted
    /// creature is an X in addition to its other types" auras — Avatar Destiny's
    /// "is an Avatar"). Additive layer-4, distinct from the `set_creature_types`
    /// override.
    #[serde(default)]
    pub add_creature_types: Vec<CreatureType>,
    /// Layer-4 additive card types — "enchanted creature … is an artifact in
    /// addition to its other types" (Transmogrifying Licid).
    #[serde(default)]
    pub add_card_types: Vec<CardType>,
    /// Card types the host loses (layer 4) — Luxior's "isn't a planeswalker".
    #[serde(default)]
    pub remove_card_types: Vec<CardType>,
    /// Land types the host's type line becomes (the "is a Forest land" auras —
    /// Song of the Dryads). Pairs with `set_card_types: Some([Land])` so the
    /// intrinsic basic-land mana ability follows the granted type.
    #[serde(default)]
    pub set_land_types: Option<Vec<LandType>>,
    /// Artifact subtypes the host's type line becomes (the "is a Food artifact"
    /// auras — Sugar Coat). Pairs with `set_card_types: Some([Artifact])`.
    #[serde(default)]
    pub set_artifact_types: Option<Vec<ArtifactSubtype>>,
    #[serde(default)]
    pub set_colors: Option<Vec<crate::mana::Color>>,
    /// Colours the host gains in addition to its own (layer 5) — "is a white
    /// Angel in addition to its other colors and types" (Angelic Armaments).
    #[serde(default)]
    pub add_colors: Vec<crate::mana::Color>,
    /// When true the host loses all abilities (layer 6 — CR 613.1f).
    #[serde(default)]
    pub remove_abilities: bool,
}

impl EquipBonus {
    /// Whether the host is better for wearing it: a bot puts it on its own.
    pub fn is_a_gift(&self) -> bool {
        self.power >= 0
            && self.toughness >= 0
            && !self.remove_abilities
            && self.remove_keywords.is_empty()
            && self.set_base_pt.is_none()
            && self.keywords.iter().all(crate::effect::Effect::keyword_is_friendly)
    }

    /// The (source, controller) a `triggered_abilities` entry fires with: the
    /// host and its controller (CR 702.6e, a granted ability), or under
    /// `triggers_on_equipment` the attachment and its controller — the
    /// attachment's own ability (CR 603.3a; Skullclamp's draw is its
    /// controller's after a steal).
    pub fn trigger_binding(&self, attachment: (CardId, usize), host: (CardId, usize)) -> (CardId, usize) {
        if self.triggers_on_equipment { attachment } else { host }
    }
}

/// One "as long as enchanted creature is [filter]" rider of an
/// [`EquipBonus`]. Evaluated against the host each layer pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalEquipBonus {
    pub host_filter: SelectionRequirement,
    pub power: i32,
    pub toughness: i32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
    /// Extra game-state gate ("Corrupted — enchanted creature gets an
    /// additional +1/+0 and has first strike" — Zealot's Conviction).
    /// Evaluated against the bonus source's controller each layer pass.
    #[serde(default)]
    pub condition: Option<crate::effect::Predicate>,
    /// "Otherwise, it has base power and toughness 1/1" (Burden of Proof) —
    /// a layer-7b set applied only while `host_filter` matches.
    #[serde(default)]
    pub set_base_pt: Option<(i32, i32)>,
    /// Activated abilities the host gains only while `host_filter` matches
    /// ("as long as enchanted creature is a Wizard, it has …" — Lavamancer's
    /// Skill). Surfaced alongside `EquipBonus.activated_abilities`.
    #[serde(default)]
    pub activated_abilities: Vec<crate::effect::ActivatedAbility>,
}

/// CR 702.95 — the bonus each member of a Soulbond pair gains while paired.
/// Stored on `CardDefinition.soulbond_bonus` of the card that carries the
/// Soulbond keyword; `gather_continuous_effects` applies it to BOTH paired
/// creatures while the link is live, and `granted_abilities_for` surfaces
/// `activated_abilities` on both (Deadeye Navigator's flicker).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoulbondBonus {
    /// Power each paired creature gains (layer 7c).
    pub power: i32,
    /// Toughness each paired creature gains (layer 7c).
    pub toughness: i32,
    /// Keywords each paired creature gains (layer 6).
    pub keywords: Vec<Keyword>,
    /// Activated abilities each paired creature gains, surfaced through
    /// `granted_abilities_for` just like `StaticEffect::GrantActivatedAbility`.
    #[serde(default)]
    pub activated_abilities: Vec<crate::effect::ActivatedAbility>,
    /// Triggered abilities each paired creature gains (CR 702.6e-style grant).
    /// A `DealsCombatDamageToPlayer` one fires off either paired creature via
    /// the combat hook — Tandem Lookout's "deals combat damage → draw a card".
    #[serde(default)]
    pub triggered_abilities: Vec<crate::effect::TriggeredAbility>,
}

/// Board-count scaling for an [`EquipBonus`] (CR 613 layer 7c). See
/// `EquipBonus.scale`. `Default` filter is the match-anything `Any` (used by
/// the counter/graveyard-count variants, which ignore `filter`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipScale {
    pub filter: SelectionRequirement,
    pub per_power: i32,
    pub per_toughness: i32,
    /// When set, the count is the number of counters of this kind on the
    /// source permanent itself (Lion Sash — "+1/+1 for each +1/+1 counter on
    /// this Equipment") rather than the controlled-permanent count by `filter`.
    #[serde(default)]
    pub count_self_counters: Option<CounterType>,
    /// Every counter on the source, of whatever kind (Luxior, Ignited).
    #[serde(default)]
    pub count_all_self_counters: bool,
    /// When set, the count is the number of cards matching this filter in the
    /// source's controller's graveyard (Avatar Destiny — "+1/+1 for each
    /// creature card in your graveyard") rather than the battlefield count.
    #[serde(default)]
    pub count_graveyard: Option<SelectionRequirement>,
    /// When set, the count is the number of cards matching this filter across
    /// *every* player's graveyard (Bonehoard — "+X/+X where X is the number of
    /// creature cards in all graveyards"), rather than just the controller's.
    #[serde(default)]
    pub count_all_graveyards: Option<SelectionRequirement>,
    /// When true, the count is the number of *other* creatures the host's
    /// controller controls that share a creature type with the host
    /// (Stoneforge Masterwork). Changelings share every type (CR 702.73a).
    #[serde(default)]
    pub count_sharing_type_with_host: bool,
    /// When true, the count is the number of colors of the attached host itself
    /// (Blessing of the Nephilim — "+1/+1 for each of its colors"), rather than
    /// any board/graveyard count.
    #[serde(default)]
    pub count_host_colors: bool,
    /// When set, the count is the number of permanents matching this filter
    /// attached to the *host* (Golem-Skin Gauntlets — "+1/+0 for each
    /// Equipment attached to it"), rather than a controlled-permanent count.
    #[serde(default)]
    pub count_host_attachments: Option<SelectionRequirement>,
    /// When true, the count is every counter on the *host*, keyword
    /// counters included (Luxior, Giada's Gift — "+1/+1 for each counter on
    /// it").
    #[serde(default)]
    pub count_host_counters: bool,
    /// When true, the attached host is excluded from the `filter` count —
    /// the printed "for each **other** creature you control" (Bravado).
    #[serde(default)]
    pub exclude_host: bool,
    /// When true, the `filter` count spans *every* battlefield rather than
    /// just the source controller's — the printed "for each other enchantment
    /// on the battlefield" (Ancestral Mask).
    #[serde(default)]
    pub count_all_controllers: bool,
    /// When true, the Aura/Equipment itself is excluded from the `filter`
    /// count — the "**other**" in Ancestral Mask's "each other enchantment".
    #[serde(default)]
    pub exclude_source: bool,
    /// When true, the count is the number of cards in the *host creature's
    /// controller's* hand (Righteous Authority — "+1/+1 for each card in its
    /// controller's hand"), rather than the source-controller counts above.
    #[serde(default)]
    pub count_host_controller_hand: bool,
    /// When true, the count is the number of cards in the *source's*
    /// controller's hand — "gets -X/-X, where X is the number of cards in
    /// your hand" (Kagemaro's Clutch). The your-side sibling of
    /// `count_host_controller_hand`.
    #[serde(default)]
    pub count_source_controller_hand: bool,
    /// When set, the count is the number of cards matching this filter in the
    /// *host creature's controller's* graveyard (Death's Approach — "-X/-X
    /// where X is the number of creature cards in its controller's graveyard").
    #[serde(default)]
    pub count_host_controller_graveyard: Option<SelectionRequirement>,
    /// When true, the count is the permanents on the battlefield matching
    /// `filter` whose name is one of the cards exiled with this source
    /// (Strata Scythe's imprint). The exile zone is read once, not per
    /// candidate — a per-permanent `SameNameAsExiledWithSource` leaf walked
    /// the whole exile zone for every land, every layer pass.
    #[serde(default)]
    pub count_named_like_exiled_with_source: bool,
}

/// Characteristic-defining P/T formula, stored on `CardDefinition.dynamic_pt`;
/// `compute_battlefield` injects it as a layer-7 `SetPowerToughness`. Each
/// variant encodes both scalars, so a new dynamic-P/T card needs no engine-side
/// table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DynamicPt {
    /// The general CR 604.3 CDA: power = `base_p` + the number of permanents
    /// matching `filter` the controller controls, toughness = `base_t` + that
    /// count. Squelching Leeches (`*/*` = Swamps you control).
    PermanentsControlledMatching {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// Power is the fixed `base_p`; toughness = `base_t` + the number of
    /// permanents matching `filter` the controller controls. The `*`-toughness
    /// sibling of `PermanentsControlledMatching` (Treefolk Seedlings, `2/*`).
    PermanentsControlledMatchingToughness {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// The `*`-power sibling: power = `base_p` + the number of permanents
    /// matching `filter` the controller controls; toughness is the fixed
    /// `base_t` (Collective Drone, `*/2`).
    PermanentsControlledMatchingPower {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// Power is the fixed `base_p`; toughness = `base_t` + the number of
    /// permanents matching `filter` on the battlefield, under **any** control
    /// (An-Havva Constable, `2/1+*`). The board-wide sibling of
    /// `PermanentsControlledMatchingToughness`.
    PermanentsOnBattlefieldMatchingToughness {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// Power = `base_p` + the number of permanents matching `filter` on the
    /// battlefield under **any** control; toughness is the fixed `base_t`
    /// (Dauthi Warlord, `*/1`). The power sibling of
    /// `PermanentsOnBattlefieldMatchingToughness`.
    PermanentsOnBattlefieldMatching {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// `*/*` = the lands of `land_type` on the battlefield, by computed type
    /// (Swampbenders' Swamps, its own "lands you control are Swamps" counted).
    LandsOfTypeOnBattlefield { land_type: LandType },
    /// `base_p`/`base_t` plus the number of permanents matching `filter` the
    /// controller's *opponents* control (Gaea's Avenger).
    BasePlusOpponentsMatching {
        base_p: i32,
        base_t: i32,
        filter: std::sync::Arc<SelectionRequirement>,
    },
    /// Power = toughness = the controller's life total (Serra Avatar).
    ControllerLife,
    /// Power = toughness = the number stamped on this permanent as it entered
    /// (`CardInstance.chosen_number`) — Nameless Race's paid life.
    ChosenNumberAsEntered,
    /// Power = the number stamped as this entered, toughness = the number it
    /// remembered (`Effect::AsEntersSacrificeForTotalPt` writes both).
    /// Dracoplasm.
    EnteredTotals,
    /// Power = tapped lands the source's remembered player controls (Pallimud).
    /// `base_p`/`base_t` plus the chosen player's tally — the EXO
    /// as-enters-choose-an-opponent bodies (Entropic Specter's hand size,
    /// Skyshroud War Beast's nonbasic lands).
    ChosenPlayerTally { base_p: i32, base_t: i32, what: PlayerTally, power_only: bool },
    /// Power = `base_p` plus the cards matching `filter` in the source's
    /// remembered player's graveyard (Haunting Apparition — "1 plus the number
    /// of green creature cards in the chosen player's graveyard"). The
    /// filtered sibling of `ChosenPlayerTally`'s fixed tallies.
    /// `scales_toughness`: toughness is `base_t` plus the same count (Sewer
    /// Nemesis's "power and toughness are each equal to …").
    ChosenPlayerGraveyardMatching {
        base_p: i32,
        base_t: i32,
        filter: SelectionRequirement,
        #[serde(default)]
        scales_toughness: bool,
    },
    TappedLandsChosenPlayerControls { base_t: i32 },
    /// `inner` during the controller's turn, `base_p`/`base_t` on every other
    /// turn (Angry Mob).
    OnlyDuringYourTurn { inner: Box<DynamicPt>, base_p: i32, base_t: i32 },
    /// "This creature gets +1/+1 for each …" over a formula `*/*` cards also use
    /// (Knight of the Reliquary beside Terravore): see [`Self::bonus_base`].
    Gets(Box<DynamicPt>),
    /// `base_p`/`base_t` plus one for each untapped permanent the controller's
    /// *opponents* control (Copperhoof Vorrac).
    BasePlusOpponentsUntappedPermanents { base_p: i32, base_t: i32 },
    /// Power = N, toughness = N+1 where N is the count of distinct card
    /// types across every player's graveyard. Tarmogoyf, Cosmogoyf.
    DistinctTypesInAllGraveyards,
    /// Power = the controller's devotion to `color` (CR 700.5), with a
    /// fixed printed toughness. Anax, Hardened in the Forge (`*/3`).
    DevotionTo { color: crate::mana::Color, base_t: i32 },
    /// Power = `base_p` + toughness = `base_t` + the amount of unspent
    /// `color` mana in the controller's pool. Omnath, Locus of Mana (1/1 +
    /// green mana). Live-recomputes as mana is added/spent (CR 604.3).
    BasePlusUnspentColorMana { base_p: i32, base_t: i32, color: crate::mana::Color },
    /// The any-color sibling: `base` + the controller's whole unspent pool
    /// (Omnath, Locus of the Void — "+1/+1 for each unspent mana you have").
    BasePlusUnspentMana { base_p: i32, base_t: i32 },
    /// Toughness = the controller's devotion to `color`, with a fixed
    /// printed power. Daxos, Blessed by the Sun (`2/*`).
    DevotionToToughness { color: crate::mana::Color, base_p: i32 },
    /// Power = toughness = size of the controller's graveyard. Cruel
    /// Somnophage.
    ControllerGraveyardSize,
    /// CR 702.43 Domain — power = toughness = the number of distinct basic
    /// land types among lands the controller controls (0-5). Territorial
    /// Kavu. Defers to [`crate::effect::Value::DomainCount`], which is the
    /// same count the domain spells and Leyline Binding read.
    DomainCount,
    /// Power = toughness = `base` + the number of creature cards in the
    /// controller's graveyard. Fiend Artisan (base 1/1).
    BasePlusCreaturesInControllerGraveyard { base: i32 },
    /// Fathomless descent (LCI) — power = `base_p` + the number of permanent
    /// cards in the controller's graveyard, toughness = `base_t` + that count.
    /// Souls of the Lost (*/*+1 → base_p 0, base_t 1).
    PermanentCardsInControllerGraveyard { base_p: i32, base_t: i32 },
    /// Power = the number of cards the controller owns in exile, toughness =
    /// that number + `base_t`. Cosmogoyf (*/*+1 → base_t 1).
    CardsYouOwnInExile { base_t: i32 },
    /// Power = toughness = the number of creatures the controller controls
    /// that have any of `types`. The Mycotyrant (Fungi and/or Saprolings).
    CreaturesYouControlWithTypes { types: Vec<CreatureType> },
    /// Power = the number of creatures the controller controls (including
    /// itself), with a fixed printed toughness. Snow Villiers (`*/3`).
    CreaturesYouControl { base_t: i32 },
    /// Power: permanents you control and cards in your graveyard with a sticker
    /// of one of these kinds (Roxi, Publicist to the Stars).
    Stickered { kinds: crate::sticker::StickerKinds, base_t: i32 },
    /// Power = toughness = `base` + the number of *other* creatures the
    /// controller controls that have flying. Skycat Sovereign (base 1/1).
    /// Reads printed flying (granted flying isn't counted).
    BasePlusOtherFlyersControlled { base: i32 },
    /// Power = toughness = the number of creatures on the battlefield, any
    /// controller. Beast of Burden.
    AllCreaturesOnBattlefield,
    /// "Power and toughness are each equal to the total mana value of other
    /// creatures you control" (Ancient Ooze).
    TotalManaValueOfOtherControlledCreatures,
    /// Power = toughness = the total number of cards in ALL players' hands.
    /// Multani, Maro-Sorcerer.
    AllPlayersHandTotal,
    /// Power = toughness = `base` + the number of *other* creatures on the
    /// battlefield with flying, any controller. Radiant, Archangel.
    BasePlusOtherFlyersOnBattlefield { base: i32 },
    /// Power = toughness = base + total land cards in all graveyards.
    /// Knight of the Reliquary (base 2/2; grows +1/+1 per land in any
    /// player's graveyard).
    BasePlusLandsInAllGraveyards { base_p: i32, base_t: i32 },
    /// Power = base_p + creature cards in all graveyards; toughness = base_t +
    /// that count. Lhurgoyf (0/1+*), Mortivore (0/0 + {B} regenerate).
    CreatureCardsInAllGraveyards { base_p: i32, base_t: i32 },
    /// Power = creature cards in all graveyards; toughness is the fixed
    /// `base_t`. Necrogoyf (`*`/4).
    CreatureCardsInAllGraveyardsPower { base_t: i32 },
    /// CR 604.3 — "power and toughness are each equal to the number of
    /// [card type] cards in all graveyards" (the Odyssey Lhurgoyf cycle:
    /// Cantivore, Cognivore, Magnivore, Terravore).
    CardTypeInAllGraveyards(CardType),
    /// Power = toughness = base + land cards in the *controller's*
    /// graveyard. Wight of the Reliquary (base 1/1, +1/+1 per land in
    /// your graveyard).
    BasePlusLandsInControllerGraveyard { base_p: i32, base_t: i32 },
    /// Power = base_p − controller's life total, toughness = base_t − life.
    /// Death's Shadow (13/13 that "gets −X/−X where X is your life total").
    BaseMinusControllerLife { base_p: i32, base_t: i32 },
    /// Power = number of colorless creatures the controller controls,
    /// toughness = `base_t`. Vile Aggregate (*/5). "Colorless" is read as
    /// Devoid-or-no-colored-pips, covering every printed colorless creature.
    ColorlessCreaturesControlled { base_t: i32 },
    /// Power = toughness = `base` + the number of creatures the controller
    /// controls (counting the source itself). Burrowguard Mentor (base 0/0).
    CreaturesControlled { base: i32 },
    /// `*`/`*` equal to the number of permanents of the source's ETB-chosen
    /// colour that its controller's opponents control (Chameleon Spirit).
    PermanentsOfChosenColorOpponentsControl,
    /// Power = `base_p` + the number of creatures the controller controls;
    /// toughness is the fixed `base_t` (`*`/N creatures — Suki, Kyoshi
    /// Warrior `*`/4). The power-only sibling of `CreaturesControlled`.
    CreaturesControlledPower { base_p: i32, base_t: i32 },
    /// Power = `base_p` + the total +1/+1 counters on lands the controller
    /// controls; toughness is the fixed `base_t` (Toph, the Blind Bandit
    /// `*`/3, tracking earthbent lands).
    PlusCountersOnLandsControlledPower { base_p: i32, base_t: i32 },
    /// Power = toughness = the number of creatures of `creature_type` the
    /// controller controls (counting the source). Pack Rat.
    CreaturesOfTypeControlled { creature_type: CreatureType },
    /// `*/*` = creatures of `creature_type` you control plus cards of that
    /// type in your graveyard (Abomination of Llanowar).
    CreaturesOfTypeControlledAndInGraveyard { creature_type: CreatureType },
    /// Power = toughness = the number of creatures on the battlefield (any
    /// controller) sharing the source's `chosen_creature_type`. Caller of
    /// the Hunt.
    CreaturesOfSourceChosenType,
    /// Power = toughness = the number of `creature_type` creatures on the
    /// battlefield, any controller; `also_graveyards` adds the matching
    /// creature *cards* in every graveyard. The Onslaught Avatar cycle
    /// (Doubtless One, Heedless One, Nameless One, Reckless One, Soulless One).
    CreaturesOfTypeOnBattlefield {
        creature_type: CreatureType,
        also_graveyards: bool,
    },
    /// Power = the number of lands of `land_type` on the battlefield (any
    /// controller); toughness = `base_t`. Coiling Woodworm (`*`/1).
    LandsOfTypeInPlayPower { land_type: LandType, base_t: i32 },
    /// Power = `base_p` + the controller's experience counters; toughness =
    /// `base_t` + that count. Daxos the Returned's Spirit token (0/0 base) and
    /// Kalemne, Disciple of Iroas (3/3 base, "+1/+1 for each experience").
    ControllerExperience { base_p: i32, base_t: i32 },
    /// Power = toughness = `base` + the number of lands the controller
    /// controls. Lumra, Bellow of the Woods (base 0/0).
    LandsControlled { base: i32 },
    /// CR 604.3 — power and toughness each equal the number of differently
    /// named lands the controller controls (Star Trek's strange new worlds:
    /// Lt. Arex, Ever-Adapting).
    DistinctLandNamesControlled,
    /// Power only: differently named lands; toughness the printed `base_t`
    /// (The Traveler, `*/3`).
    DistinctLandNamesPower { base_t: i32 },
    /// Power = `base_p` + the lands the controller controls; toughness is
    /// the fixed `base_t`. `*`-power Vehicles whose power tracks lands
    /// while toughness is printed (Lumbering Worldwagon, `*/8`).
    LandsControlledPower { base_p: i32, base_t: i32 },
    /// Power = toughness = `base` + lands the controller controls + land cards
    /// in the controller's graveyard. Multani, Yavimaya's Avatar (base 0/0).
    LandsControlledPlusLandsInControllerGraveyard { base: i32 },
    /// Power = `base_p` + the number of card types among cards in the
    /// controller's *opponents'* graveyards; toughness is the fixed `base_t`.
    /// Nighthawk Scavenger (1+*/3).
    CardTypesInOpponentsGraveyards { base_p: i32, base_t: i32 },
    /// Power = `base_p` + the number of card types among cards in the
    /// *controller's own* graveyard; toughness = `base_t` + that count.
    /// Nethergoyf (*/1+* → base_p 0, base_t 1).
    CardTypesInControllerGraveyard { base_p: i32, base_t: i32 },
    /// Power = toughness = the number of cards in the controller's hand.
    /// Maro, Kagemaro.
    ControllerHandSize,
    /// Power = toughness = `factor` × the cards in the controller's hand.
    /// Masumaro, First to Live (twice your hand size).
    ControllerHandSizeTimes { factor: i32 },
    /// `*`/`base_t`: power is the controller's hand size, toughness printed
    /// (Syr Elenora, the Discerning).
    ControllerHandSizePower { base_t: i32 },
    /// Base `base_p`/`base_t`, then −`per`/−`per` for each card in the
    /// controller's hand. Dread Slag (9/9, −4/−4 per card in your hand).
    BaseMinusPerCardInHand { base_p: i32, base_t: i32, per: i32 },
    /// Power = toughness = the size of the largest hand among the controller's
    /// opponents. Adamaro, First to Desire.
    MaxOpponentHandSize,
    /// Base `base_p`/`base_t`, then −1/−1 for each card in opponents' hands
    /// (Enemy of Enlightenment — "gets -1/-1 for each card in your
    /// opponents' hands").
    BaseMinusOpponentsHandTotal { base_p: i32, base_t: i32 },
    /// Power = toughness = `base` + the number of artifacts the controller
    /// controls (counting the source). Broodstar (base 0/0, CR 604.3 CDA).
    ArtifactsControlled { base: i32 },
    /// Power = `base_p` + the number of artifacts the controller controls;
    /// toughness fixed at `base_t` (Akiri, Line-Slinger — "+1/+0 for each
    /// artifact you control").
    ArtifactsControlledPower { base_p: i32, base_t: i32 },
    /// Power = `base_p` + the number of enchantments on the battlefield,
    /// toughness = `base_t` + that count. Yavimaya Enchantress (2/2 + one per
    /// enchantment in play, any controller; CR 604.3 CDA).
    EnchantmentsInPlay { base_p: i32, base_t: i32 },
    /// Power = toughness = `base` + the number of nonland permanents the
    /// controller controls. Regal Bunnicorn (`*/*`, CR 604.3 CDA).
    NonlandPermanentsControlled { base: i32 },
    /// Power = `base_p`; toughness = number of Forests on the battlefield (any
    /// controller). Traproot Kami (0/*, CR 604.3 CDA).
    ForestsInPlay { base_p: i32 },
    /// Power = number of instant and sorcery cards in the controller's
    /// graveyard and exile; toughness = `base_t`. Crackling Drake (0/4).
    InstantsSorceriesInGraveyardAndExile { base_t: i32 },
    /// Power = number of instant and sorcery cards in the controller's
    /// graveyard (only); toughness = `base_t`. Enigma Drake (*/4).
    InstantsSorceriesInControllerGraveyard { base_t: i32 },
    /// Power = number of noncreature, nonland cards in the controller's
    /// graveyard; toughness = `base_t`. Dragonfly Swarm (*/3).
    NoncreatureNonlandCardsInControllerGraveyard { base_t: i32 },
    /// P/T = `base_p`/`base_t`, each raised by the number of noncreature,
    /// nonland cards in the controller's graveyard (the +N/+N sibling of
    /// `NoncreatureNonlandCardsInControllerGraveyard`). Xande, Dark Mage.
    BasePlusNoncreatureNonlandInControllerGraveyard { base_p: i32, base_t: i32 },
    /// Power = `base_p` + the number of distinct colors among Ally creatures
    /// the controller controls; toughness = `base_t`. Earthen Ally (`*`/2).
    ColorsAmongAlliesControlledPower { base_p: i32, base_t: i32 },
    /// Imprint CDA (CR 604.3): P/T of the creature card exiled with this
    /// permanent; printed base when nothing is exiled. Duplicant.
    ExiledWithSourcePt { base_p: i32, base_t: i32 },
    /// P/T = base + `per` for each Aura attached to this permanent.
    /// Kor Spiritdancer (0/2, +2/+2 per Aura).
    BasePlusPerAttachedAura { base_p: i32, base_t: i32, per: i32 },
    /// P/T = base + `per` for each Equipment attached to this permanent.
    /// Goblin Gaveleer (1/1, +2/+0 per Equipment).
    BasePlusPerAttachedEquipment { base_p: i32, base_t: i32, per: i32 },
    /// P/T = base + (`per_p`, `per_t`) for each Aura and/or Equipment attached
    /// (as `auras` / `equipment` say): Goblin Gaveleer's +2/+0 per Equipment,
    /// Champion of the Flame's +2/+2 per Aura and Equipment.
    BasePlusPerAttached { base_p: i32, base_t: i32, per_p: i32, per_t: i32, auras: bool, equipment: bool },
    /// P/T = base − the highest life total among players (Scourge of the
    /// Skyclaves: 20 − highest life).
    BaseMinusHighestLife { base_p: i32, base_t: i32 },
    /// P/T = half the highest life total among the controller's opponents,
    /// rounded up (Malignus).
    HalfHighestOpponentLife,
    /// Power = toughness = base + cards in opponents' graveyards, optionally
    /// creature cards only. Consuming Aberration (base 0, all cards), Wight
    /// of Precinct Six (base 1, creatures only).
    BasePlusOpponentGraveyards { base: i32, creatures_only: bool },
    /// P/T = base + 1/+1 for each land of `land_type` the controller controls.
    /// Outcaster Greenblade (1/2, +1/+1 per Desert).
    BasePlusLandsOfTypeControlled { land_type: LandType, base_p: i32, base_t: i32 },
    /// Base P/T plus +1/+0 per land of `land_type` you control (Tempest
    /// Djinn's "+1/+0 for each basic Island").
    PowerPlusLandsOfTypeControlled { land_type: LandType, base_p: i32, base_t: i32 },
    /// Power = `base_p` + the greatest mana value among *other* artifacts the
    /// controller controls; toughness = the fixed `base_t`. Models "gets +X/+0,
    /// where X is the greatest mana value among other artifacts you control"
    /// (Emissary Escort, base 0/4).
    BasePlusGreatestOtherArtifactMv { base_p: i32, base_t: i32 },
    /// P/T = base + `per_p`/`per_t` for each `counter_type` counter on this
    /// permanent itself. "+1/+1 per oil" (Evolving Adaptive, per 1/1) or
    /// "+1/+0 per oil" (Exuberant Fuseling, per 1/0). `per_*` default to 1.
    BasePlusCountersOnSelf {
        counter_type: CounterType,
        base_p: i32,
        base_t: i32,
        #[serde(default = "one_i32")]
        per_p: i32,
        #[serde(default = "one_i32")]
        per_t: i32,
    },
    /// Power = the number of cards the controller has drawn this turn;
    /// toughness = the fixed `base_t`. Duelist of the Mind (`*`/3, CR 604.3).
    CardsDrawnThisTurnPower { base_t: i32 },
    /// Power = toughness = `mult` × the number of instant and sorcery cards in
    /// the controller's graveyard. Melek, Reforged Researcher (`*/*`, mult 2).
    InstantSorceryCardsInControllerGraveyard { mult: i32 },
    /// Power = the total power, toughness = the total toughness, of the cards
    /// exiled with this permanent (`CardInstance.exiled_with`). Sutured Ghoul.
    ExiledWithSourceTotals,
    /// Power = toughness = the total power of the cards exiled with this
    /// permanent (Wretched Bonemass — "the exiled cards used to craft it").
    ExiledWithSourceTotalPower,
    /// Its power-only sibling with a printed toughness (Mastercraft Raptor's */4).
    ExiledWithSourceTotalPowerFixedToughness { base_t: i32 },
    /// Power = toughness = the mana value of the card exiled with this
    /// permanent; 0 with none (Living Lore).
    ExiledWithSourceManaValue,
    /// Power = toughness = the number of colors among the cards exiled with
    /// this permanent (Sunbird Effigy — "the exiled cards used to craft it").
    ExiledWithSourceColorCount,
    /// Power = the greatest mana value among the controller's noncreature
    /// permanents and the noncreature cards in their graveyard (Dragon Man,
    /// Reformed Robot); toughness fixed.
    GreatestNoncreatureManaValueYoursAndGraveyard { toughness: i32 },
}

impl DynamicPt {
    /// The printed P/T of a "gets +N/+N for each …" static (CR 613.4c: a layer-7c
    /// change, on the battlefield only), which a base-P/T setter leaves alone.
    /// `None` for a characteristic-defining `*/*` (CR 604.3, layer 7a).
    pub fn bonus_base(&self) -> Option<(i32, i32)> {
        use DynamicPt as D;
        Some(match *self {
            D::Gets(ref inner) => match **inner {
                D::BasePlusLandsInAllGraveyards { base_p, base_t }
                | D::CreatureCardsInAllGraveyards { base_p, base_t }
                | D::ArtifactsControlledPower { base_p, base_t }
                | D::LandsControlledPower { base_p, base_t }
                | D::BasePlusLandsOfTypeControlled { base_p, base_t, .. }
                | D::BasePlusGreatestOtherArtifactMv { base_p, base_t }
                | D::BasePlusCountersOnSelf { base_p, base_t, .. }
                | D::PermanentsControlledMatchingPower { base_p, base_t, .. } => (base_p, base_t),
                D::BasePlusCreaturesInControllerGraveyard { base } | D::BasePlusOpponentGraveyards { base, .. } => {
                    (base, base)
                }
                D::InstantsSorceriesInControllerGraveyard { base_t } => (0, base_t),
                ref other => return other.bonus_base(),
            },
            D::BaseMinusControllerLife { base_p, base_t }
            | D::BaseMinusOpponentsHandTotal { base_p, base_t }
            | D::BaseMinusPerCardInHand { base_p, base_t, .. }
            | D::ControllerExperience { base_p, base_t }
            | D::EnchantmentsInPlay { base_p, base_t }
            | D::BasePlusUnspentMana { base_p, base_t }
            | D::BasePlusUnspentColorMana { base_p, base_t, .. }
            | D::BasePlusNoncreatureNonlandInControllerGraveyard { base_p, base_t }
            | D::BasePlusOpponentsUntappedPermanents { base_p, base_t }
            | D::BasePlusPerAttachedAura { base_p, base_t, .. }
            | D::BasePlusPerAttachedEquipment { base_p, base_t, .. }
            | D::BasePlusPerAttached { base_p, base_t, .. }
            | D::ColorsAmongAlliesControlledPower { base_p, base_t } => (base_p, base_t),
            D::LandsControlledPlusLandsInControllerGraveyard { base }
            | D::BasePlusOtherFlyersControlled { base }
            | D::BasePlusOtherFlyersOnBattlefield { base } => (base, base),
            _ => return None,
        })
    }
}

/// The sources whose mana alone may pay a cost (`only_mana_from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManaFrom {
    BasicLands,
    /// Any land (Word of Command's victim).
    Lands,
    Treasures,
}

fn one_i32() -> i32 { 1 }

/// An alternative (pitch) cost. Replaces the normal mana cost when the
/// player chooses to cast via this path. Models pitch (Force of Will,
/// Force of Negation) and evoke (Solitude) — the latter additionally
/// sacrifices the resulting permanent on ETB via `evoke_sacrifice`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AlternativeCost {
    /// CR 601.2g — "Spend only mana produced by Treasures to cast it this way" (Security Rhox).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_mana_from: Option<ManaFrom>,
    /// Mana paid for the alternative cast (often empty / `{0}` for pitch
    /// spells, but non-empty for evoke or kicker-style alternatives).
    /// The alternative cost is only for a cast **from the graveyard** ("you
    /// may cast this card from your graveyard by paying … rather than paying
    /// its mana cost" — Scourge of Nel Toth); it is not offered from hand.
    #[serde(default)]
    pub from_graveyard: bool,
    /// The alternative cost is offered from hand as usual **and** from your
    /// graveyard ("You may cast this card from your graveyard using its blitz
    /// ability" — Sabin, Master Monk).
    #[serde(default)]
    pub also_from_graveyard: bool,
    /// "If you cast this spell this way and it would be put into a graveyard,
    /// exile it instead" on a `from_graveyard` cast (Glimpse the Cosmos).
    #[serde(default)]
    pub graveyard_cast_exiles: bool,
    pub mana_cost: ManaCost,
    /// Life paid as additional cost.
    pub life_cost: u32,
    /// Energy paid instead of mana (CR 107.16) — "you may pay eight {E}
    /// rather than pay the mana cost" (Nissa, Worldsoul Speaker).
    #[serde(default)]
    pub energy_cost: u32,
    /// If `Some`, the player must exile a card from their hand matching this
    /// filter as part of casting via the alternative.
    pub exile_filter: Option<SelectionRequirement>,
    /// More hand cards matching `exile_filter` exiled beside the pitch card,
    /// lowest mana value first — "exile two blue cards from your hand"
    /// (Commandeer, Fury of the Horde) is 1.
    #[serde(default)]
    pub exile_filter_extra: u32,
    /// True for evoke costs — the resulting permanent is sacrificed on ETB
    /// (after its ETB triggers fire).
    pub evoke_sacrifice: bool,
    /// CR 702.113 — this alternative cost is Awaken, so the card matches
    /// `SelectionRequirement::HasAwaken` (Halimar Tidecaller).
    #[serde(default)]
    pub awaken: bool,
    /// True if this alt cost is only legal on a turn that isn't the caster's
    /// (Force of Negation, Foundation Breaker, Force of Vigor, etc.). The
    /// engine rejects the alt cast when the caster *is* the active player.
    pub not_your_turn_only: bool,
    /// The mirror gate: legal only on the caster's own turn (Mine Collapse's
    /// "if it's your turn, you may sacrifice a Mountain rather than pay").
    #[serde(default)]
    pub your_turn_only: bool,
    /// An extra target filter applied only on the alt-cast path, so a cheaper
    /// alt cost can be restricted to narrower targets (Mystical Dispute: any
    /// spell normally, a blue spell for {U}). `cast_spell_alternative` checks
    /// it on top of the spell's normal filter.
    pub target_filter: Option<SelectionRequirement>,
    /// Optional cast-time predicate on the caster's context (no source, target
    /// or mode): the alt cast is rejected unless it holds (Wilt in the Heat:
    /// `CardsLeftGraveyardThisTurnAtLeast(You, 1)`). `target_filter` gates on
    /// the target; this gates on game state.
    #[serde(default)]
    pub condition: Option<crate::effect::Predicate>,
    /// Optional additional cost: exile N cards from the caster's graveyard (as
    /// `exile_filter` exiles one from hand). The auto-picker takes the
    /// lowest-CMC matches; rejected with
    /// `GameError::SelectionRequirementViolated` when fewer than N are there
    /// (Soaring Stoneglider).
    #[serde(default)]
    pub exile_from_graveyard_count: u32,
    /// What those cards must be — "exile a creature card from your graveyard"
    /// (Stalwart Valkyrie); `None` takes any.
    #[serde(default)]
    pub exile_from_graveyard_filter: Option<SelectionRequirement>,
    /// "…exile the **top** N [filter] cards of your graveyard" (Spinning
    /// Darkness): the most recent matches, not the player's pick.
    #[serde(default)]
    pub exile_from_graveyard_top: bool,
    /// Optional additional cost: return N matching permanents the caster
    /// controls to their owner's hand (Gush, Daze). The auto-picker returns the
    /// lowest-impact ones (untapped basics first); rejected with
    /// `SelectionRequirementViolated` when fewer than N match.
    #[serde(default)]
    pub return_to_hand: Option<(SelectionRequirement, u32)>,
    /// CR 702.190 — this is a sneak cost: the permanent spell enters tapped
    /// and attacking what the returned creature was attacking (702.190b).
    #[serde(default)]
    pub sneak: bool,
    /// Optional additional cost: sacrifice N matching permanents the caster
    /// controls (Fireblast, Snuff Out). Rejected with
    /// `SelectionRequirementViolated` when fewer than N match; the auto-picker
    /// sacrifices the lowest-impact ones.
    #[serde(default)]
    pub sacrifice_permanents: Option<(SelectionRequirement, u32)>,
    /// Effect used instead of `definition.effect` when cast via this
    /// alternative cost (Overload's "each" instead of "target").
    #[serde(default)]
    pub effect_override: Option<crate::effect::Effect>,
    /// True for Dash (CR 702.109) alternative costs — the resulting
    /// creature gains haste and is returned to its owner's hand at the
    /// beginning of the next end step.
    #[serde(default)]
    pub dash: bool,
    /// True for Blitz (CR 702.152) alternative costs — the resulting creature
    /// gains haste and "When this creature dies, draw a card," and is
    /// sacrificed at the beginning of the next end step.
    #[serde(default)]
    pub blitz: bool,
    /// The total mana value of the creature(s) `return_to_hand` bounced becomes
    /// the spell's X — "enters with X +1/+1 counters, where X is the mana value
    /// of the returned creature" (Scarlet Spider, Ben Reilly's Sensational Save).
    #[serde(default)]
    pub returned_mana_value_is_x: bool,
    /// True when casting via this alternative cost grants the spell flash
    /// timing (e.g. Rout's "cast as though it had flash if you pay {2}
    /// more"). Bypasses the sorcery-speed gate the alt-cast path otherwise
    /// enforces on noninstant spells.
    #[serde(default)]
    pub flash: bool,
    /// True when paying this alternative cost stamps the resolving spell as
    /// "kicked" (`CardInstance.kicked`), so "if its [surge/...] cost was paid"
    /// ETB riders fire via `Predicate::SpellWasKicked`. Reuses the kicker
    /// pipeline for Surge (CR 702.117) — Reckless Bushwhacker, Tyrant of
    /// Valakut.
    #[serde(default)]
    pub marks_kicked: bool,
    /// CR 702.119 — Emerge. When `Some(filter)`, this alternative cost
    /// requires sacrificing a creature you control matching `filter`, and the
    /// `mana_cost` (the emerge cost) is reduced generically by that creature's
    /// mana value. The auto-picker sacrifices the highest-MV match (max
    /// reduction). Elder Deep-Fiend, Wretched Gryff, Distended Mindbender.
    #[serde(default)]
    pub emerge: Option<SelectionRequirement>,
    /// CR 702.176 — Impending N. When non-zero, casting via this alternative
    /// cost stamps the resolving permanent with N time counters
    /// (`CardInstance.impending_counters`), so it enters as a non-creature
    /// that turns into a creature once the counters tick off.
    #[serde(default)]
    pub impending: u32,
    /// CR 702.48 — Offering. When `Some(filter)`, this alternative cost may be
    /// paid any time you could cast an instant (grants flash) by sacrificing a
    /// permanent you control matching `filter` (the offering's creature type)
    /// and reducing `mana_cost` by that permanent's whole mana cost, color
    /// included (`ManaCost::reduce_by_cost`). The auto-picker sacrifices the
    /// highest-MV match for maximum reduction. The five Kamigawa Patrons.
    #[serde(default)]
    pub offering: Option<SelectionRequirement>,
    /// Optional additional cost: tap N untapped matching creatures the caster
    /// controls (the Mercadian "tap an untapped creature you control rather
    /// than pay" cycle: Orim's Cure). Rejected with
    /// `SelectionRequirementViolated` when short; the auto-picker taps the
    /// lowest-power ones. Tapping as a cost doesn't trigger "becomes tapped"
    /// abilities the way `Effect::Tap` does.
    #[serde(default)]
    pub tap_creatures: Option<(SelectionRequirement, u32)>,
    /// Optional additional cost: an opponent gains N life ("rather than pay
    /// this spell's mana cost, you may have an opponent gain 3 life" —
    /// Invigorate). The auto-picker gives the life to the opponent with the
    /// lowest life total.
    #[serde(default)]
    pub opponent_gains_life: u32,
    /// "…you may have each other player gain N life" (Reverent Silence,
    /// Skyshroud Cutter): paid to every other player still in the game.
    #[serde(default)]
    pub each_other_player_gains_life: u32,
    /// Optional additional cost: discard N cards matching each filter ("you
    /// may discard a Plains card rather than pay this spell's mana cost" —
    /// Abolish; Foil's "an Island card and another card" is two entries).
    /// Rejected with `SelectionRequirementViolated` when the hand can't cover
    /// every entry; the auto-picker discards the lowest-mana-value matches.
    #[serde(default)]
    pub discard_filters: Vec<(SelectionRequirement, u32)>,
    /// EOE Warp (CR 702.x). When `true`, casting via this alternative cost
    /// stamps the resolving permanent `warped`: at the beginning of the next
    /// end step it's exiled and gains a `WhileExiled` may-play permission so
    /// its owner can recast it from exile (paying its full mana cost).
    #[serde(default)]
    pub warp: bool,
    /// CR 702.162 / 701.28 — More Than Meets the Eye: the spell is cast
    /// *converted*, so the permanent enters with its back face up.
    #[serde(default)]
    pub converted: bool,
    /// Demon of Fate's Design — casting via this cost spends the caster's
    /// once-per-turn `LifeAlternativeCostOncePerYourTurn` grant
    /// (`Player.life_alt_cast_used_this_turn`).
    #[serde(default)]
    pub once_per_turn_grant: bool,
    /// Darksteel Monolith — casting via this cost spends the caster's
    /// once-each-turn `ZeroAlternativeCostOncePerTurn` grant.
    #[serde(default)]
    pub once_per_turn_zero: bool,
    /// CR 702.173 — this is a freerunning cost ("a card with freerunning" —
    /// Jacob Frye; Brotherhood Headquarters' mana).
    #[serde(default)]
    pub freerunning: bool,
}

/// The bits [`CardDefinition::debug_flags`] answers. One `{:?}` scan and one
/// cache serve all of them; add a bit here rather than a second cached
/// predicate.
pub(crate) mod debug_flag {
    /// The card's text reads the converge count.
    pub const CONVERGE: u16 = 1 << 0;
    /// The card asks how many spells with its own name were cast this game.
    pub const OWN_NAME_CASTS: u16 = 1 << 1;
    /// The card asks which players and planeswalkers **it** has damaged this
    /// game (`Selector::DamagedBySourceThisGame` — The Fallen).
    pub const DAMAGE_VICTIMS: u16 = 1 << 2;
    /// The card asks how much damage sources **sharing its name** have dealt
    /// it this turn (`Value::DamageToSourceThisTurnFromOthersNamedSame` —
    /// Blazing Effigy).
    pub const DAMAGE_BY_NAME: u16 = 1 << 3;
    /// The card's "choose a color" is read off the **opponents'** side — a
    /// protection grant, a cast lock, a damage prevention or redirect, a P/T
    /// counting their permanents of the colour.
    pub const CHOSEN_COLOR_HOSTILE: u16 = 1 << 4;
    /// The card asks which players creatures **sharing its name** have dealt
    /// combat damage this game (`Selector::OpponentsCombatDamagedByOwnName` —
    /// Gollum, Obsessed Stalker).
    pub const COMBAT_VICTIMS_BY_NAME: u16 = 1 << 5;
    /// The card asks whether it has dealt damage yet
    /// (`Predicate::SourceHasDealtDamage` — Ratonhnhaké꞉ton).
    pub const OWN_DAMAGE: u16 = 1 << 6;
    /// The same question about **combat** damage only
    /// (`Predicate::SourceHasDealtCombatDamage` — Ruric Thar, Magecrusher).
    pub const OWN_COMBAT_DAMAGE: u16 = 1 << 7;
    /// The card asks what mana was spent on it (`asked_mana`).
    pub const ASKS_MANA: u16 = 1 << 8;
    /// An ability of the card counts the colors spent on it (Paragon of Modernity).
    pub const ABILITY_CONVERGE: u16 = 1 << 9;
}

/// The questions [`CardDefinition::asked_mana`] reads, as `Debug` prints them.
const ASKS: [&str; 6] = [
    "ManaSpentOfColorAtLeast { color: ",
    "SourceCastWithColorSpent { color: ",
    "SourceCastWithOneColorSpent { at_least: ",
    "ColorlessManaSpentAtLeast(",
    "CastSpellColorlessManaSpent { spent: true",
    "SourceCastInOneColorAtMost",
];

/// CR 202.3b / 712.6d — `front`'s back face as a face-up one: a nonmodal
/// (costless) back has its front's mana value, carried as generic mana. The
/// printed face stays under it (`unmodified`), so a copy's mana value is 0.
#[inline(never)]
fn back_face_with_mana_value(front: &CardDefinition) -> Option<Arc<CardDefinition>> {
    Some(front.back_face.as_ref()?.clone_arc().with_mana_value(front.cost.cmc()))
}

impl CardDefinition {
    /// What its perpetual "gets +X/+Y"s come to: they are in the printed size already, and over any base size set since.
    /// None on a characteristic-defining size, where each is a static of its own.
    pub fn perpetual_pump(&self) -> (i32, i32) {
        if self.dynamic_pt.is_some() {
            return (0, 0);
        }
        let fixed = |v: &crate::effect::Value| if let crate::effect::Value::Const(n) = v { *n } else { 0 };
        let pumps = self.perpetual_changes.iter().filter_map(|c| c.pump.as_ref());
        pumps.fold((0, 0), |(p, t), (dp, dt)| (p + fixed(dp), t + fixed(dt)))
    }

    /// CR 202.3b-c — this costless face with the mana value its other faces
    /// give it (a melded permanent's two fronts'); a copy of it has none.
    pub fn with_mana_value(self: Arc<Self>, mana_value: u32) -> Arc<Self> {
        if mana_value == 0 || !self.cost.symbols.is_empty() {
            return self;
        }
        let mut face = self.boxed_clone();
        face.cost.symbols.push(crate::mana::ManaSymbol::Generic(mana_value));
        face.unmodified = Some(self);
        Arc::from(face)
    }

    /// A modal double-faced card with a land on its back (CR 712.11).
    pub fn has_modal_land_back(&self) -> bool {
        self.back_face.as_ref().is_some_and(|b| b.is_land()) && !self.is_transforming_dfc()
    }

    /// CR 712.1 — a transforming double-faced card, told apart from a modal one
    /// (CR 712.8b) by an ability on either face that transforms it or returns
    /// it transformed (Search for Azcanta, the Ojer gods). Only a modal DFC's
    /// back face may be played or cast from hand (CR 712.2); a transforming
    /// card enters front face up.
    pub fn is_transforming_dfc(&self) -> bool {
        use crate::effect::Effect;
        let Some(back) = self.back_face.as_deref() else { return false };
        let turns = |e: &Effect| {
            matches!(
                e,
                Effect::Transform { .. }
                    | Effect::ExileSelfReturnTransformed
                    | Effect::ExileSelfReturnTransformedToOwner
                    | Effect::ReturnSelfTransformedTappedToOwner
                    | Effect::ReturnSelfTransformedTapped
                    | Effect::ReturnSelfTransformedAttached
                    | Effect::ReturnSelfTransformedAttachedTo { .. }
            )
        };
        [self, back].iter().any(|face| {
            let granted = face.equipped_bonus.iter().flat_map(|b| b.triggered_abilities.iter());
            face.triggered_abilities.iter().chain(granted).any(|t| t.effect.any_nested(&turns))
                || face.activated_abilities.iter().any(|a| a.effect.any_nested(&turns))
                || face.effect.any_nested(&turns)
        })
    }

    /// CR 123.1 / 707.2 — this definition's copiable values: itself, or, on a
    /// stickered definition, the one under the stickers.
    pub fn copiable(self: &Arc<Self>) -> Arc<Self> {
        let base = self.unstickered.as_ref().map_or(self, |(d, _)| d);
        Arc::clone(base.unmodified.as_ref().unwrap_or(base))
    }

    /// `Arc::new(self.clone())` in its own frame: a `CardDefinition` is
    /// 8,232 bytes, and four of them cloned inline were a third of
    /// `run_effect`'s 97 KB frame. Never inline.
    #[inline(never)]
    pub fn clone_arc(&self) -> Arc<CardDefinition> {
        Arc::new(self.clone())
    }

    /// [`clone_arc`](Self::clone_arc)'s `Box` form, for a caller that edits
    /// the clone before sharing it: `Arc::from(Box<T>)` moves heap to heap,
    /// where `Arc::make_mut` would inline an 8 KB clone path into the caller.
    #[inline(never)]
    pub fn boxed_clone(&self) -> Box<CardDefinition> {
        Box::new(self.clone())
    }

    // `#[inline]` on the card-type predicates, measured at `c58f8407`:
    // `release-fast` (no LTO) -0.91 / -0.74 / -0.83 % on fixed / cube / sealed,
    // thin LTO -0.18 / -0.12 / -0.16 %. The body is one load and a short scan,
    // so nearly all of the no-LTO figure was the call. See PERF's Baseline,
    // ninety-third pass (3).
    #[inline] pub fn is_land(&self) -> bool { self.card_types.contains(&CardType::Land) }
    #[inline] pub fn is_creature(&self) -> bool { self.card_types.contains(&CardType::Creature) }
    #[inline] pub fn is_instant(&self) -> bool { self.card_types.contains(&CardType::Instant) }
    #[inline] pub fn is_sorcery(&self) -> bool { self.card_types.contains(&CardType::Sorcery) }
    #[inline] pub fn is_artifact(&self) -> bool { self.card_types.contains(&CardType::Artifact) }
    /// A card with augment: it has the keyword and no mana cost.
    pub fn is_augment_card(&self) -> bool {
        self.cost.symbols.is_empty() && self.keywords.has_kw(&Keyword::Augment)
    }

    /// The creature this host and `augment` make: the names run together over
    /// the host's last word, the augment's modifiers, colors, types and
    /// abilities are added, and "When this creature enters" becomes the
    /// augment's condition or cost ([`Effect::HostsAbility`](crate::effect::Effect)).
    pub fn augmented(&self, augment: &CardDefinition) -> CardDefinition {
        use crate::effect::{Effect, EventKind, EventScope};
        let mut def = self.clone();
        let last = self.name.rsplit(' ').next().unwrap_or(self.name);
        let gap = if augment.name.ends_with('-') { "" } else { " " };
        def.name = crate::static_str_serde::intern(format!("{}{gap}{last}", augment.name));
        def.power += augment.power;
        def.toughness += augment.toughness;
        def.supertypes.retain(|s| *s != Supertype::Host);
        for t in &augment.card_types {
            if !def.card_types.contains(t) {
                def.card_types.push(t.clone());
            }
        }
        for t in &augment.subtypes.creature_types {
            if !def.subtypes.creature_types.contains(t) {
                def.subtypes.creature_types.push(*t);
            }
        }
        for c in &augment.color_indicator {
            if !def.color_indicator.contains(c) {
                def.color_indicator.push(*c);
            }
        }
        for kw in &augment.keywords {
            kw.join(&mut def.keywords);
        }
        let hosts = def
            .triggered_abilities
            .iter()
            .position(|t| t.event.kind == EventKind::EntersBattlefield && matches!(t.event.scope, EventScope::SelfSource))
            .map(|at| def.triggered_abilities.remove(at).effect)
            .unwrap_or(Effect::Noop);
        def.triggered_abilities.extend(augment.triggered_abilities.iter().cloned().map(|mut t| {
            if matches!(t.effect, Effect::HostsAbility) {
                t.effect = hosts.clone();
            }
            t
        }));
        def.activated_abilities.extend(augment.activated_abilities.iter().filter(|a| !a.from_hand && !a.from_graveyard).cloned().map(|mut a| {
            if matches!(a.effect, Effect::HostsAbility) {
                a.effect = hosts.clone();
            }
            a
        }));
        def.static_abilities.extend(augment.static_abilities.iter().cloned());
        def
    }

    /// Two creature cards as one (Monster Mash-Up): total power and toughness, and both cards' names, costs, types and
    /// text.
    pub fn mashed_with(&self, other: &CardDefinition) -> CardDefinition {
        fn union<T: Clone + PartialEq>(to: &mut Vec<T>, from: &[T]) {
            for t in from {
                if !to.contains(t) {
                    to.push(t.clone());
                }
            }
        }
        let mut def = self.clone();
        def.name = crate::static_str_serde::intern(format!("{} and {}", self.name, other.name));
        def.power += other.power;
        def.toughness += other.toughness;
        def.cost.symbols.extend(other.cost.symbols.iter().cloned());
        for t in &other.card_types {
            if !def.card_types.contains(t) {
                def.card_types.push(t.clone());
            }
        }
        for s in &other.supertypes {
            if !def.supertypes.contains(s) {
                def.supertypes.push(*s);
            }
        }
        union(&mut def.subtypes.creature_types, &other.subtypes.creature_types);
        union(&mut def.subtypes.artifact_subtypes, &other.subtypes.artifact_subtypes);
        for c in &other.color_indicator {
            if !def.color_indicator.contains(c) {
                def.color_indicator.push(*c);
            }
        }
        for kw in &other.keywords {
            kw.join(&mut def.keywords);
        }
        def.triggered_abilities.extend(other.triggered_abilities.iter().cloned());
        def.activated_abilities.extend(other.activated_abilities.iter().cloned());
        def.static_abilities.extend(other.static_abilities.iter().cloned());
        def.enters_with_counters = def.enters_with_counters.or_else(|| other.enters_with_counters.clone());
        def.dynamic_pt = def.dynamic_pt.or_else(|| other.dynamic_pt.clone());
        def
    }

    /// CR 702.140e — the abilities of a component `below` in a merged pile that are fields of their own here, where the pile
    /// shows none of its kind yet.
    fn take_abilities_beneath(&mut self, below: &CardDefinition) {
        macro_rules! first {
            ($($f:ident),*) => { $(if self.$f.is_none() { self.$f.clone_from(&below.$f); })* };
        }
        macro_rules! any {
            ($($f:ident),*) => { $(self.$f |= below.$f;)* };
        }
        first!(
            soulbond_bonus, state_trigger, sacrifice_when_you_control_no_other, sacrifice_and_burn_when_stolen, exile_countdown,
            opponent_discard_deploys, as_turned_face_up, max_counters_of_kind
        );
        any!(shuffles_into_library_instead, dies_to_exile, dies_to_library_bottom, legend_pair_exempt);
        self.loyalty_abilities.extend(below.loyalty_abilities.iter().cloned());
        // A `*` is an ability that sets the pile's size (CR 604.3, 613.4a); "gets +1/+1 for each" is told by its printed size.
        if self.dynamic_pt.is_none() && (below.power == 0 || below.toughness == 0) {
            self.dynamic_pt.clone_from(&below.dynamic_pt);
        }
    }

    /// A card of a Contraption deck: a Contraption with no mana cost.
    #[inline] pub fn is_contraption_card(&self) -> bool {
        self.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Contraption) && self.cost.symbols.is_empty()
    }
    #[inline] pub fn is_enchantment(&self) -> bool { self.card_types.contains(&CardType::Enchantment) }
    #[inline] pub fn is_planeswalker(&self) -> bool { self.card_types.contains(&CardType::Planeswalker) }
    #[inline] pub fn is_battle(&self) -> bool { self.card_types.contains(&CardType::Battle) }
    /// A battle its own controller protects.
    pub fn is_control_point(&self) -> bool { self.subtypes.battle_subtypes.contains(&BattleSubtype::ControlPoint) }
    pub fn is_vanguard(&self) -> bool { self.card_types.contains(&CardType::Vanguard) }
    pub fn is_conspiracy(&self) -> bool { self.card_types.contains(&CardType::Conspiracy) }
    /// CR 314.1 — a scheme card.
    pub fn is_scheme(&self) -> bool { self.card_types.contains(&CardType::Scheme) }
    /// CR 311.1 — a plane card.
    pub fn is_plane(&self) -> bool { self.card_types.contains(&CardType::Plane) }
    /// CR 113.6b — true if any printed trigger states it functions from the
    /// command zone (Eminence). Read by the two command-zone trigger walks,
    /// both of which are already behind an "is any command zone occupied"
    /// gate, so the scan costs nothing outside Commander.
    pub fn has_command_zone_trigger(&self) -> bool {
        self.triggered_abilities.iter().any(|t| t.event.zone.in_command_zone())
    }
    /// The Hero's Path — a Hero card.
    pub fn is_hero(&self) -> bool { self.card_types.contains(&CardType::Hero) }
    /// CR 312.1 — a phenomenon card.
    pub fn is_phenomenon(&self) -> bool { self.card_types.contains(&CardType::Phenomenon) }
    /// CR 904.11 — an "Ongoing Scheme", exempt from the 904.10 sweep.
    pub fn is_ongoing_scheme(&self) -> bool {
        self.is_scheme() && self.supertypes.contains(&Supertype::Ongoing)
    }
    /// "…with no abilities" — no printed keywords and no static, triggered,
    /// activated or state-triggered ability (Rise from the Wreck).
    pub fn has_no_abilities(&self) -> bool {
        self.keywords.is_empty() && self.has_only_keyword_abilities()
    }

    /// CR 113 — no abilities, with `kws` its keywords now and `stripped` when it
    /// lost what is printed. Granted activated and triggered ones are the caller's.
    pub fn has_no_abilities_with(&self, kws: &[Keyword], stripped: bool) -> bool {
        kws.iter().all(Keyword::states_a_fact) && (stripped || self.has_no_abilities())
    }

    /// Nothing printed but keywords, if that.
    pub fn has_only_keyword_abilities(&self) -> bool {
        self.static_abilities.is_empty()
            && self.triggered_abilities.is_empty()
            && self.activated_abilities.is_empty()
            && self.state_trigger.is_none()
    }
    /// CR 707.9d — a copy given its own power and toughness drops the ability that defined them.
    pub fn drop_defining_pt(&mut self) {
        self.dynamic_pt = None;
        self.static_abilities.retain(|s| !matches!(s.effect, StaticEffect::SelfBasePtFromValue { .. }));
    }

    pub fn is_permanent(&self) -> bool {
        self.card_types.iter().any(|t| {
            matches!(
                t,
                CardType::Land
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Artifact
                    | CardType::Planeswalker
                    | CardType::Battle
                    | CardType::Hero
            )
        })
    }
    pub fn is_instant_speed(&self) -> bool {
        self.is_instant() || self.keywords.has_kw(&Keyword::Flash)
    }

    /// True if any activated ability could add {C} ("could produce {C}" —
    /// Break the Ice, Obsidian Charmaw). Walks `AddMana` payloads, seeing
    /// through `Restricted` wrappers and `Seq` bodies.
    pub fn produces_colorless(&self) -> bool {
        fn payload_colorless(p: &crate::effect::ManaPayload) -> bool {
            use crate::effect::ManaPayload as MP;
            match p {
                MP::Colorless(_) => true,
                MP::Restricted(inner, _) | MP::RestrictedToChosenType(inner) => {
                    payload_colorless(inner)
                }
                _ => false,
            }
        }
        fn effect_colorless(e: &crate::effect::Effect) -> bool {
            use crate::effect::Effect;
            match e {
                Effect::AddMana { pool, .. } => payload_colorless(pool),
                Effect::Seq(v) => v.iter().any(effect_colorless),
                _ => false,
            }
        }
        self.activated_abilities.iter().any(|a| effect_colorless(&a.effect))
    }

    /// Printed colors from the mana cost's coloured pips (CR 105.2); Devoid (CR
    /// 702.114) yields colourless. Allocation-free (one call per layer pass
    /// when measured at the forty-seventh tip); the `Vec` form is
    /// [`Self::printed_colors`].
    pub fn printed_color_set(&self) -> crate::mana::ColorSet {
        use crate::mana::{ColorSet, ManaSymbol};
        if let Some(forced) = &self.color_override {
            return forced.iter().collect();
        }
        if self.keywords.has_kw(&Keyword::Devoid) {
            return ColorSet::empty();
        }
        let mut colors = ColorSet::empty();
        // CR 105.2c — a color indicator defines color for objects (tokens,
        // back faces) whose mana cost can't.
        for c in &self.color_indicator {
            colors.insert(*c);
        }
        for sym in &self.cost.symbols {
            match sym {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::MonoHybrid(_, c)
                | ManaSymbol::ColorlessHybrid(c) => colors.insert(*c),
                // `PhyrexianHybrid` ({G/U/P}) is a hybrid pip too — it was
                // in `ManaCost::distinct_colors`' arm and missing from this
                // one, so an object printing it read a colour short.
                ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                    colors.insert(*a);
                    colors.insert(*b);
                }
                _ => {}
            }
        }
        colors
    }

    /// The state-based-action sweep's board-scan bits for this printing —
    /// see [`sba_bits`]. Pure function of the definition; `CardData`
    /// memoizes it (`CardData::sba_scan_bits`), which is what keeps the five
    /// list walks below off the sweep's per-card path.
    pub fn sba_scan_bits(&self) -> u64 {
        use crate::effect::StaticEffect;
        use sba_bits as b;
        let mut m = 0u64;
        if self.flip_when_has_keyword.is_some() {
            m |= b::FLIP_KEYWORD;
        }
        if self.flip_when_predicate.is_some() {
            m |= b::FLIP_PREDICATE;
        }
        if self.state_trigger.is_some() {
            m |= b::STATE_TRIGGER;
        }
        if self.sacrifice_and_burn_when_stolen.is_some() {
            m |= b::STEAL_PENALTY;
        }
        if self.sacrifice_when_you_control_no_other.is_some() {
            m |= b::NO_OTHER;
        }
        if self.max_counters_of_kind.is_some() {
            m |= b::MAX_COUNTERS;
        }
        if !self.saga_chapters.is_empty() {
            m |= b::SAGA;
        }
        if self.copies_top_graveyard_creature {
            m |= b::SHAPESHIFTER;
        }
        if self.is_equipment() {
            m |= b::EQUIPMENT;
        }
        for kw in self.keywords.iter() {
            match kw {
                Keyword::Persist | Keyword::Undying => m |= b::PERSIST_UNDYING,
                Keyword::StartYourEngines => m |= b::START_ENGINES,
                Keyword::SpaceSculptor => m |= b::SCULPTOR,
                _ => {}
            }
        }
        for st in self.supertypes.iter() {
            match st {
                Supertype::Legendary => m |= b::LEGENDARY,
                Supertype::World => m |= b::WORLD,
                _ => {}
            }
        }
        for t in self.card_types.iter() {
            match t {
                CardType::Planeswalker => m |= b::PLANESWALKER,
                CardType::Battle if self.defense > 0 => m |= b::BATTLE,
                _ => {}
            }
        }
        for es in self.subtypes.enchantment_subtypes.iter() {
            match es {
                EnchantmentSubtype::Aura => m |= b::AURA,
                EnchantmentSubtype::Role => m |= b::ROLE,
                _ => {}
            }
        }
        for sa in &self.static_abilities {
            match sa.effect.ungated() {
                StaticEffect::AllNonlandPermanentsAreLegendary | StaticEffect::AttachedHasSupertype(_) => {
                    m |= b::SUPERTYPE_GRANT
                }
                // Either scope sets the bit; the SBA reads which one it is.
                StaticEffect::LegendRuleDoesntApply
                | StaticEffect::LegendRuleDoesntApplyToYourPermanents
                | StaticEffect::LegendRuleDoesntApplyToYourMatching(_) => m |= b::LEGEND_RULE_OFF,
                StaticEffect::LethalDamageByPower { .. } => m |= b::LETHAL_BY_POWER,
                StaticEffect::GrantStaticAbility { .. }
                | StaticEffect::ControlEnchanted
                | StaticEffect::GraveyardCardsLoseAbilities => {
                    STATIC_GRANT_SEEN.store(true, std::sync::atomic::Ordering::Relaxed)
                }
                _ => {}
            }
        }
        m
    }

    /// The layer gather's pre-scan bits for this printing — see
    /// [`gather_spec`]. Pure function of the definition; `CardData`
    /// memoizes it (`CardData::gather_scan_bits`), which is what keeps the
    /// static-ability walk and the keyword scan below off the gather's
    /// per-card path. The two instance facts the same loop reads
    /// (`suspected`, `attached_to`) are not definition facts and stay there.
    pub fn gather_scan_bits(&self) -> u64 {
        use gather_spec as g;
        let mut m = 0u64;
        if !self.static_abilities.is_empty() {
            m |= g::HAS_STATICS;
            for sa in &self.static_abilities {
                m |= static_effect_gather_bits(&sa.effect);
            }
        }
        if self.equipped_bonus.is_some() {
            m |= g::EQUIPPED_BONUS;
        }
        if self.soulbond_bonus.is_some() {
            m |= g::SOULBOND_BONUS;
        }
        if self.dynamic_pt.is_some() {
            m |= g::DYNAMIC_PT;
        }
        if !self.level_bands.is_empty() {
            m |= g::LEVEL_BANDS;
        }
        if !self.station.is_empty() {
            m |= g::STATION;
        }
        for kw in self.keywords.iter() {
            match kw {
                Keyword::Impending(_) => m |= g::IMPENDING,
                Keyword::Reconfigure(_) => m |= g::RECONFIGURE,
                Keyword::Unleash => m |= g::UNLEASH,
                Keyword::HexproofUnlessAttackingOrBlocking => m |= g::HEXPROOF_UNLESS,
                Keyword::LivingMetal => m |= g::LIVING_METAL,
                _ => {}
            }
        }
        if self.can_grant_keyword(&is_ability_lock_keyword) {
            m |= g::ABILITY_LOCK_GRANT;
        }
        m
    }

    /// True when this printing can contribute a layer-6 `AddKeyword` matching
    /// `pred` from one of its five grant containers — the printed half of
    /// `GameState::keyword_grant_in_scope`, minus the two instance-level
    /// self-grants (`grant_bits::SYNTH_KEYWORD`, `suspected`).
    ///
    /// Monotone in `pred` (no negation anywhere), which is what makes
    /// `grant_scan_bits`' `ANY_GRANT` — this at `|_| true` — a sound gate, and
    /// why the two share one body.
    pub fn can_grant_keyword(&self, pred: &impl Fn(&Keyword) -> bool) -> bool {
        use crate::effect::static_effect_grants_keyword as grants;
        let any = |kws: &[Keyword]| kws.iter().any(pred);
        if let Some(b) = &self.equipped_bonus
            && (any(&b.keywords)
                || any(&b.during_your_turn_keywords)
                || b.conditional.iter().any(|c| any(&c.keywords)))
        {
            return true;
        }
        if self.soulbond_bonus.as_ref().is_some_and(|b| any(&b.keywords)) {
            return true;
        }
        if self.level_bands.iter().any(|b| any(&b.keywords)) {
            return true;
        }
        self.station
            .iter()
            .any(|b| any(&b.keywords) || b.statics.iter().any(|sa| grants(sa, pred)))
            || self.static_abilities.iter().any(|sa| grants(&sa.effect, pred))
    }

    /// `card_can_grant_keyword`'s two prologue questions for this printing —
    /// see [`grant_bits`]. Pure function of the definition; `CardData`
    /// memoizes it (`CardData::grant_scan_bits`).
    pub fn grant_scan_bits(&self) -> u64 {
        use grant_bits as b;
        let mut m = 0u64;
        if self
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::HexproofUnlessAttackingOrBlocking | Keyword::Unleash))
        {
            m |= b::SYNTH_KEYWORD;
        }
        if self.can_grant_keyword(&|_: &Keyword| true) {
            m |= b::ANY_GRANT;
        }
        m
    }

    /// `card_can_change_card_types` for this printing — see [`type_bits`].
    /// Pure function of the definition; `CardData` memoizes it
    /// (`CardData::type_scan_bits`).
    pub fn type_scan_bits(&self) -> u64 {
        use crate::effect::static_effect_changes_card_types;
        use type_bits as b;
        let mut m = 0u64;
        if self.has_reconfigure().is_some()
            || self
                .equipped_bonus
                .as_ref()
                .is_some_and(|e| e.set_card_types.is_some() || !e.add_card_types.is_empty() || e.animate_noncreature_mv)
        {
            m |= b::ATTACHED;
        }
        if self.keywords.iter().any(|k| matches!(k, Keyword::Impending(_) | Keyword::LivingMetal))
            || self.station.iter().any(|band| {
                band.pt.is_some() || band.statics.iter().any(static_effect_changes_card_types)
            })
            || self.static_abilities.iter().any(|sa| static_effect_changes_card_types(&sa.effect))
        {
            m |= b::ALWAYS;
        }
        m
    }

    /// `card_can_change_land_types` + `card_can_change_creature_types` for
    /// this printing — see [`layer4_bits`]. Pure function of the definition;
    /// `CardData` memoizes it (`CardData::layer4_scan_bits`).
    pub fn layer4_scan_bits(&self) -> u64 {
        use crate::effect::{
            static_effect_changes_creature_types, static_effect_changes_land_types,
        };
        use layer4_bits as b;
        let bonus = self.equipped_bonus.as_ref();
        let mut m = 0u64;
        if bonus.is_some_and(|b| b.set_land_types.is_some())
            || self.static_abilities.iter().any(|sa| static_effect_changes_land_types(&sa.effect))
            || self
                .station
                .iter()
                .any(|band| band.statics.iter().any(static_effect_changes_land_types))
        {
            m |= b::LAND;
        }
        if bonus
            .is_some_and(|b| b.set_creature_types.is_some() || !b.add_creature_types.is_empty())
            || self
                .static_abilities
                .iter()
                .any(|sa| static_effect_changes_creature_types(&sa.effect))
            || self
                .station
                .iter()
                .any(|band| band.statics.iter().any(static_effect_changes_creature_types))
            || matches!(self.dynamic_pt, Some(DynamicPt::ExiledWithSourcePt { .. }))
        {
            m |= b::CREATURE;
        }
        m
    }

    /// The [`EventKind::fold`] of every printed trigger's kind: a card whose
    /// fold misses a batch's has no printed trigger any event in it can reach.
    /// Memoized per object by [`CardData::trigger_kind_fold`].
    pub fn trigger_kind_fold(&self) -> u64 {
        self.triggered_abilities.iter().fold(0u64, |m, t| m | t.event.kind.fold())
    }

    /// Can any card-intrinsic cost reduction fire for this printing? Gates the
    /// tail of `actions::cost_reduction_for_spell_full_over` (a couple dozen
    /// field loads and a `static_abilities` walk per affordability check).
    /// Memoized per object by [`CardData::has_self_cost_reduction`].
    ///
    /// ⚠ Every read of the cast card in that tail must be represented here — a
    /// field added there and not here is silently skipped. The two
    /// `self_cost_reduction_*` fields the tail doesn't read (`_cost_if_target`,
    /// `_per_sacrificed`) are included anyway: a false positive costs one empty
    /// pass, a false negative a wrong mana cost.
    pub fn has_self_cost_reduction(&self) -> bool {
        self.affinity_filter.is_some()
            || self.affinity_graveyard_filter.is_some()
            || self.self_cost_reduction_if_target.is_some()
            || self.self_cost_reduction_cost_if_target.is_some()
            || !self.self_cost_reduction_if_control.is_empty()
            || self.self_cost_reduction_if_night.is_some()
            || self.self_cost_reduction_if_delirium.is_some()
            || self.self_cost_reduction_if_crime.is_some()
            || self.self_cost_reduction_if_sacrificed_artifact.is_some()
            || self.self_cost_reduction_per_cards_drawn
            || self.self_cost_reduction_per_sacrificed
            || self.self_cost_reduction_if_cast_spell.is_some()
            || self.self_cost_reduction_if.is_some()
            || self.self_cost_reduction_if_collect_evidence.is_some()
            || self.self_cost_reduction_per.is_some()
            || self
                .static_abilities
                .iter()
                .any(|sa| crate::effect::static_effect_is_self_cost_reduction(&sa.effect))
    }

    /// The trigger dispatcher's board-scan bits for this printing — see
    /// [`dispatch_bits`]. Memoized by `CardData::dispatch_scan_bits`, which
    /// keeps the per-permanent `static_abilities` walk off the dispatch path.
    pub fn dispatch_scan_bits(&self) -> u64 {
        use crate::effect::{
            StaticEffect, static_effect_strips_abilities, static_grants_triggered_ability,
        };
        use dispatch_bits as b;
        let mut m = 0u64;
        if let Some(bonus) = self.equipped_bonus.as_ref() {
            if !bonus.triggered_abilities.is_empty() {
                m |= b::EQUIP_TRIGGER_GRANT;
            }
            if bonus.remove_abilities {
                m |= b::STRIP_ATTACHED;
            }
        }
        for sa in &self.static_abilities {
            if matches!(
                sa.effect,
                StaticEffect::SuppressCreatureEtbTriggers { also_dies: true, .. }
            ) {
                m |= b::DIES_SUPPRESS;
            }
            if static_effect_strips_abilities(&sa.effect) {
                m |= b::STRIP;
            }
            if static_grants_triggered_ability(&sa.effect) {
                m |= b::GRANT_TRIGGER;
            }
            if matches!(
                sa.effect,
                StaticEffect::ManaProductionDoubled
                    | StaticEffect::ManaProductionTripled
                    | StaticEffect::BasicLandManaTripled
                    | StaticEffect::ExtraManaOnLandTap { .. }
                    | StaticEffect::NamedSourcesActivationTax { .. }
                    | StaticEffect::ArtifactActivatedAbilitiesLockedInclMana
                    | StaticEffect::NamedSourcesAbilitiesCantBeActivatedInclMana
                    | StaticEffect::CreatureActivatedAbilitiesLockedInclMana
            ) {
                m |= b::MANA_STATIC;
            }
        }
        if self
            .station
            .iter()
            .any(|band| band.statics.iter().any(static_effect_strips_abilities))
        {
            m |= b::STRIP;
        }
        // The two whole-board listener scopes. `fire_combat_damage_triggers`
        // walks every permanent's printed trigger list per damage event
        // looking for exactly these; the bits turn that into a word load on
        // every permanent that carries neither, which is most of a board.
        for t in &self.triggered_abilities {
            match t.event.scope {
                crate::effect::EventScope::YourControl => m |= b::YOUR_CONTROL_TRIGGER,
                crate::effect::EventScope::AnyPlayer => m |= b::ANY_PLAYER_TRIGGER,
                _ => {}
            }
        }
        m
    }

    /// [`Self::printed_color_set`] in WUBRG order as a `Vec`.
    pub fn printed_colors(&self) -> Vec<crate::mana::Color> {
        self.printed_color_set().to_vec()
    }

    pub fn is_legendary(&self) -> bool { self.supertypes.contains(&Supertype::Legendary) }
    pub fn is_basic(&self) -> bool { self.supertypes.contains(&Supertype::Basic) }
    pub fn is_snow(&self) -> bool { self.supertypes.contains(&Supertype::Snow) }
    /// As printed; a changeling is of every type (CR 702.73a).
    pub fn has_creature_type(&self, ct: CreatureType) -> bool {
        self.subtypes.creature_types.contains(&ct) || self.keywords.contains(&Keyword::Changeling)
    }
    pub fn has_land_type(&self, lt: LandType) -> bool {
        self.subtypes.land_types.contains(&lt)
    }

    /// Whether casting this card cares which colours pay for it: its text reads
    /// converge as `Value::ConvergedValue` or
    /// `SelectionRequirement::ManaValueAtMostConverged` (Sundering Archaic).
    /// The payment path then taps toward distinct colours instead of the
    /// mana-conserving default, which drained colourless-then-WUBRG greedily
    /// and routinely counted one colour on a five-colour board.
    ///
    /// This is the one oracle: a second, hand-written bot walker for the same
    /// question had rotted in both directions.
    pub fn wants_converge(&self) -> bool {
        self.debug_flags() & debug_flag::CONVERGE != 0
    }

    /// What the text asks of the mana spent to cast it ("if at least three red mana was spent to cast
    /// this spell", CR 702.137): the most of each kind.
    pub fn asked_mana(&self) -> crate::mana::AskedMana {
        use std::collections::HashMap;
        use std::sync::{OnceLock, RwLock};
        let mut out = crate::mana::AskedMana::default();
        if self.debug_flags() & debug_flag::ASKS_MANA == 0 {
            return out;
        }
        static CACHE: OnceLock<RwLock<HashMap<String, crate::mana::AskedMana>>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        if let Some(hit) = cache.read().unwrap().get(self.name) {
            return *hit;
        }
        let dbg = format!("{self:?}");
        let [spell, source, one, colorless, eldrazi, few] = ASKS;
        let number = |t: &str| t.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(0);
        for tail in dbg.split(spell).skip(1).chain(dbg.split(source).skip(1)) {
            let (color, n) = tail.split_once(", at_least: ").unwrap_or_default();
            if let Some(i) = Color::ALL.iter().position(|c| format!("{c:?}") == color) {
                out.colors[i] = out.colors[i].max(number(n));
            }
        }
        out.one_color = dbg.split(one).skip(1).map(number).max().unwrap_or(0);
        out.colorless = dbg.split(colorless).skip(1).map(number).max().unwrap_or(0).max(u8::from(dbg.contains(eldrazi)));
        out.snow = dbg.contains("SnowManaSpentToCastSource");
        out.few_colors = dbg.contains(few);
        cache.write().unwrap().insert(self.name.to_string(), out);
        out
    }

    /// Whether this card's text asks how many spells with its name were cast
    /// this game (`Predicate::CastOwnNameThisGameAtLeast` — Approach of the
    /// Second Sun). `finalize_cast` bumps
    /// `PlayerData::spells_cast_by_name_this_game` only for such cards: the
    /// predicate reads the source's own name, so no other name is ever read
    /// back, and the map stays hashbrown's empty singleton (a cheap clone).
    /// PERF `(-149)`.
    pub fn counts_own_name_casts(&self) -> bool {
        self.debug_flags() & debug_flag::OWN_NAME_CASTS != 0
    }

    /// Whether this card remembers who it has damaged this game
    /// (`Selector::DamagedBySourceThisGame` — The Fallen). The damage paths
    /// gate their "this game" tallies on it; recording for every source
    /// unshared the whole battlefield per damage event. PERF `(-154)`.
    pub fn remembers_damage_victims(&self) -> bool {
        self.debug_flags() & debug_flag::DAMAGE_VICTIMS != 0
    }

    /// Whether a `DamageDealt` (combat or not) from this card stamps
    /// `CardInstance::has_dealt_damage`: any damage for
    /// `Predicate::SourceHasDealtDamage`, combat only for
    /// `SourceHasDealtCombatDamage` (Ruric Thar, Magecrusher). One flag read.
    pub fn stamps_own_damage(&self, combat: bool) -> bool {
        let f = self.debug_flags();
        f & debug_flag::OWN_DAMAGE != 0 || combat && f & debug_flag::OWN_COMBAT_DAMAGE != 0
    }

    /// Whether combat damage this card deals is remembered **by its name**
    /// (`Selector::OpponentsCombatDamagedByOwnName`, Gollum). Gates the combat
    /// path's write into `combat_victims_by_name`.
    pub fn remembers_combat_victims_by_name(&self) -> bool {
        self.debug_flags() & debug_flag::COMBAT_VICTIMS_BY_NAME != 0
    }

    /// Whether this card asks how much damage sources sharing its name have
    /// dealt it this turn (`Value::DamageToSourceThisTurnFromOthersNamedSame`,
    /// which is Blazing Effigy and nothing else). Gates
    /// `record_damage_from_named`, whose `Vec` is otherwise cloned on every
    /// `CardData` unshare carrying entries nobody can read. PERF `(-154)`.
    pub fn counts_damage_by_source_name(&self) -> bool {
        self.debug_flags() & debug_flag::DAMAGE_BY_NAME != 0
    }

    /// Whether this card's "choose a color" is aimed at the opponents —
    /// protection (Voice of All), a cast lock (Iona), a prevention gated on it
    /// (Story Circle) — rather than its controller's own board (Heraldic
    /// Banner, a "name a colour" mana source). A headless seat's pick keys on
    /// it.
    ///
    /// It has to be a text question: the choice is one
    /// `Effect::ChooseColorForSelf` shared by both kinds, so the consumer is
    /// only on the card. The halves are about even, which is why one answer for
    /// all (first legal, White) was wrong for half the catalog.
    pub fn chosen_color_aimed_at_opponents(&self) -> bool {
        self.debug_flags() & debug_flag::CHOSEN_COLOR_HOSTILE != 0
    }

    /// The `{:?}`-derived per-definition flags, all answered by one scan behind
    /// one cache. Rendering a `CardDefinition` is the expensive part, so a new
    /// text question belongs in this word, not in its own `format!` and cache.
    ///
    /// The scan looks for variant names in the Debug rendering, once per card
    /// name: the effect tree has no generic walker and a hand-written match
    /// would rot as variants are added; a catalog name maps to one definition,
    /// so the cache is sound. Two levels, since this is asked per cast payment
    /// on every actor thread: L1 is a thread-local direct-mapped table keyed on
    /// the name's pointer (catalog names are `&'static str`; a multiply instead
    /// of a SipHash), L2 the process-wide map, so `format!` runs at most once
    /// per name per process and the steady state never takes the lock.
    fn debug_flags(&self) -> u16 {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use std::sync::{OnceLock, RwLock};
        const L1: usize = 512;
        // ⚠ `(0, _)` is the empty marker, so the *value* cannot double as
        // "present": a definition with no flags set stores 0 and must still
        // hit. The key is the discriminator, as it always was.
        thread_local! {
            static NEAR: RefCell<[(usize, u16); L1]> =
                const { RefCell::new([(0, 0); L1]) };
        }
        let key = self.name.as_ptr() as usize;
        // Key 0 is the empty marker; a `&str`'s data pointer is never null.
        let slot = ((key as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 48) as usize & (L1 - 1);
        if let Some(hit) = NEAR.with(|c| {
            let c = c.borrow();
            (c[slot].0 == key).then_some(c[slot].1)
        }) {
            return hit;
        }
        static CACHE: OnceLock<RwLock<HashMap<String, u16>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
        let name: &str = self.name;
        let hit = cache.read().unwrap().get(name).copied();
        let val = match hit {
            Some(v) => v,
            None => {
                let dbg = format!("{self:?}");
                let mut v = 0u16;
                if dbg.contains("ConvergedValue") || dbg.contains("ManaValueAtMostConverged")
                    || self.keywords.contains(&Keyword::Sunburst)
                {
                    v |= debug_flag::CONVERGE;
                }
                if ASKS.iter().any(|a| dbg.contains(a)) || dbg.contains("SnowManaSpentToCastSource") {
                    v |= debug_flag::ASKS_MANA;
                }
                if dbg.contains("DistinctColorsSpent") {
                    v |= debug_flag::ABILITY_CONVERGE;
                }
                if dbg.contains("CastOwnNameThisGameAtLeast") {
                    v |= debug_flag::OWN_NAME_CASTS;
                }
                if dbg.contains("DamagedBySourceThisGame") {
                    v |= debug_flag::DAMAGE_VICTIMS;
                }
                if dbg.contains("SourceHasDealtDamage") {
                    v |= debug_flag::OWN_DAMAGE;
                }
                if dbg.contains("SourceHasDealtCombatDamage") {
                    v |= debug_flag::OWN_COMBAT_DAMAGE;
                }
                if dbg.contains("DamageToSourceThisTurnFromOthersNamedSame") {
                    v |= debug_flag::DAMAGE_BY_NAME;
                }
                if dbg.contains("OpponentsCombatDamagedByOwnName") {
                    v |= debug_flag::COMBAT_VICTIMS_BY_NAME;
                }
                // `HasChosenColorOfSource` carries the whole prevention /
                // prohibition family in one string (Story Circle, Prismatic
                // Circle, Teferi's Moat, Wash Out, Searing Rays, Psychic
                // Allergy, Zombie Boa, Root Greevil, Jihad).
                if [
                    "GrantProtectionFromChosenColor",
                    "OpponentsCantCastChosenColor",
                    "RedirectChosenColorSpellDamageToController",
                    "PermanentsOfChosenColorOpponentsControl",
                    "HasChosenColorOfSource",
                    "PreventAllDamageFromChosenColor",
                ]
                .iter()
                .any(|m| dbg.contains(m))
                    // "Whenever a player casts a spell of the chosen color,
                    // that player loses 1 life" (Curse of Wizardry) — the
                    // caster pays, so name the opponents' colour.
                    || (dbg.contains("DiscardChosen") && dbg.contains("HasChosenColorOfSource"))
                    || (dbg.contains("CastSpellSharesChosenColorOfSource")
                        && dbg.contains("LoseLife { who: Player(Triggerer)"))
                {
                    v |= debug_flag::CHOSEN_COLOR_HOSTILE;
                }
                cache.write().unwrap().insert(name.to_string(), v);
                v
            }
        };
        NEAR.with(|c| c.borrow_mut()[slot] = (key, val));
        val
    }

    /// Spend-restriction context for casting this card as a spell — gates
    /// which restricted mana [`crate::mana::ManaPool::pay_for_spell`] may drain.
    pub fn spell_kind(&self) -> crate::mana::SpellKind {
        // One colour read, not two `printed_colors()` calls — each of those
        // was a `ColorSet::to_vec` allocation for a question the set answers
        // with a mask test. Same for the three `is_creature` and two
        // `is_artifact` `Vec::contains` walks.
        let colors = self.printed_color_set();
        let creature = self.is_creature();
        let artifact = self.is_artifact();
        let kindred = self.card_types.contains(&CardType::Kindred);
        crate::mana::SpellKind {
            card: None,
            not_from_starting_deck: false,
            flashback: self.keywords.iter().any(|k| matches!(k, Keyword::Flashback(_) | Keyword::FlashbackTap { .. }))
                || !self.flashback_additional_cost.is_empty(),
            disturb: false,
            not_owned: false,
            cumulative_upkeep: false,
            not_a_cast_or_activation: false,
            freerunning: self.alternative_cost.as_ref().is_some_and(|a| a.freerunning),
            wants_converge: self.wants_converge(),
            asked: self.asked_mana(),
            instant_or_sorcery: self.is_instant() || self.is_sorcery(),
            artifact,
            creature_types: if creature || kindred {
                smallvec::SmallVec::from_slice(&self.subtypes.creature_types)
            } else {
                smallvec::SmallVec::new()
            },
            changeling: (creature || kindred) && self.keywords.has_kw(&Keyword::Changeling),
            kindred,
            land_ability: false,
            creature,
            creature_ability: false,
            casting_nonartifact_spell: !artifact,
            activating_ability: false,
            class_level: false,
            power_up: false,
            from_hand: false,
            any_color: self.keywords.has_kw(&Keyword::Prismatic),
            lesson: self.subtypes.spell_subtypes.contains(&crate::card::SpellSubtype::Lesson),
            kicked: false,
            shrine: self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Shrine),
            devoid: self.keywords.has_kw(&Keyword::Devoid),
            foretell: self.foretell_cost.is_some(),
            foretell_action: false,
            equipment: self.is_equipment(),
            vehicle: self.is_vehicle(),
            aura: self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura),
            case: self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Case),
            saga: self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Saga),
            colorless: colors.is_empty(),
            mana_value: self.cost.cmc(),
            has_x: self.cost.has_x(),
            omen: false,
            enchantment: self.is_enchantment(),
            multicolored: colors.len() >= 2,
            planeswalker: self.is_planeswalker(),
            legendary: self.supertypes.contains(&Supertype::Legendary),
            no_abilities: creature && self.has_no_abilities(),
            creature_mana_only: self.spend_only_creature_mana,
            room_or_door: self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Room),
            name: Some(self.name),
            face_down: false,
            turning_face_up: false,
            // A property of the game, not the card — `GameState::spell_kind_for`
            // sets it.
            commander: false,
            from_graveyard: false,
            from_exile: false,
            colors,
        }
    }

    /// Spend-restriction context for activating an ability of this card
    /// ("… or activate abilities of artifacts" — Power Depot).
    pub fn ability_spend_kind(&self) -> crate::mana::SpellKind {
        let creature = self.is_creature();
        let kindred = self.card_types.contains(&CardType::Kindred);
        crate::mana::SpellKind {
            artifact: self.is_artifact(),
            land_ability: self.is_land(),
            creature_ability: creature,
            // The source's types, for "an ability of a creature of [type]" —
            // and of a Kindred source, which is "an Elemental" too (CR 308.3).
            creature_types: if creature || kindred {
                smallvec::SmallVec::from_slice(&self.subtypes.creature_types)
            } else {
                smallvec::SmallVec::new()
            },
            changeling: (creature || kindred) && self.keywords.has_kw(&Keyword::Changeling),
            kindred,
            activating_ability: true,
            wants_converge: self.debug_flags() & debug_flag::ABILITY_CONVERGE != 0,
            // "abilities of colorless [type]" (Eldrazi Temple).
            colorless: self.printed_color_set().is_empty(),
            equipment: self.is_equipment(),
            any_color: self.static_abilities.iter().any(|sa| {
                matches!(
                    sa.effect,
                    crate::effect::StaticEffect::HasActivatedAbilitiesOfOpponentCreatures
                        | crate::effect::StaticEffect::HasActivatedAbilitiesOfChosenPermanent
                        | crate::effect::StaticEffect::HasActivatedAbilitiesOfBattlefieldLands
                        | crate::effect::StaticEffect::HasNonmanaActivatedAbilitiesOfOpponentLands
                )
            }),
            ..Default::default()
        }
    }

    // Vehicles (CR 301.7) carry printed P/T even though they aren't
    // creatures until crewed, so their base P/T must survive into the layer
    // system — when a Crew activation animates them via a layer-4
    // AddCardType(Creature), the printed power/toughness is what the new
    // creature uses. A non-crewed Vehicle is still not a creature, so the
    // base P/T is inert for combat / "creatures you control" purposes.
    #[inline]
    pub fn base_power(&self) -> i32 {
        if self.is_creature() || self.is_vehicle() { self.power } else { 0 }
    }
    #[inline]
    pub fn base_toughness(&self) -> i32 {
        if self.is_creature() || self.is_vehicle() { self.toughness } else { 0 }
    }

    pub fn is_equipment(&self) -> bool {
        self.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)
    }
    pub fn is_vehicle(&self) -> bool {
        self.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Vehicle)
    }
    /// Returns the Crew cost (required total power) if this card has
    /// `Keyword::Crew(N)`.
    pub fn crew_cost(&self) -> Option<u32> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Crew(n) = kw { Some(*n) } else { None }
        })
    }
    /// Returns the Saddle cost (required total power) if this card has
    /// `Keyword::Saddle(N)` (CR 702.171).
    pub fn saddle_cost(&self) -> Option<u32> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Saddle(n) = kw { Some(*n) } else { None }
        })
    }
    /// Returns the Casualty number (minimum power of the creature to
    /// sacrifice) if this card has `Keyword::Casualty(N)` (CR 702.153).
    pub fn casualty_cost(&self) -> Option<u32> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Casualty(n) = kw { Some(*n) } else { None }
        })
    }
    #[inline]
    pub fn is_aura(&self) -> bool {
        self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura)
    }

    /// True if this definition ever attaches itself — via its cast effect
    /// (Pacifism) or a triggered ability (Animate Dead). Read by the CR 704.5m
    /// orphan-Aura sweep: an Aura the engine can't attach is an approximation
    /// (Ossification's "enchant basic land you control"), and binning it on
    /// entry is worse than leaving it in play. Walks `Seq` and an "if it's on
    /// the battlefield" (Animate Dead); other nesting reads `false`, the safe
    /// answer (it spares the Aura).
    pub fn attaches_itself(&self) -> bool {
        fn is_self_attach(e: &crate::effect::Effect) -> bool {
            use crate::effect::{Effect, Selector};
            match e {
                Effect::Attach { what: Selector::This, .. } => true,
                Effect::Seq(inner) => inner.iter().any(is_self_attach),
                Effect::If { then, .. } => is_self_attach(then),
                _ => false,
            }
        }
        is_self_attach(&self.effect)
            || self.triggered_abilities.iter().any(|t| is_self_attach(&t.effect))
    }
    /// CR 717 — a Class enchantment (enters at level 1, gains levels at
    /// sorcery speed via its `Level N` activated abilities).
    pub fn is_class(&self) -> bool {
        self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Class)
    }

    /// The "enchant ___" restriction an Aura attaches under, recovered from
    /// its resolution `Effect::Attach { to: TargetFiltered { filter, .. } }`
    /// (CR 303.4a). Returns `None` when the attach target can't be read as a
    /// single filtered selector (bestow, scripted attaches), so callers that
    /// re-check legality (the 704.5n SBA) can conservatively skip it.
    pub fn aura_enchant_filter(&self) -> Option<&SelectionRequirement> {
        fn from_effect(e: &crate::effect::Effect) -> Option<&SelectionRequirement> {
            use crate::effect::{Effect, Selector};
            match e {
                // A cast-only restriction isn't part of "enchant ___" (CR 601.2c).
                Effect::Attach { to: Selector::TargetFiltered { filter, .. }, .. } => {
                    Some(filter.without_cast_only())
                }
                Effect::Seq(inner) => inner.iter().find_map(from_effect),
                _ => None,
            }
        }
        from_effect(&self.effect)
    }

    /// CR 303.4g — "enchant creature card in a graveyard" (Animate Dead, Dance
    /// of the Dead, Necromancy): nothing attaches on resolution; the enters
    /// trigger attaches it to the creature it returns. No permanent is ever a
    /// legal host for one being put onto the battlefield.
    pub fn enchants_a_graveyard_card(&self) -> bool {
        fn attaches_to_returned(e: &crate::effect::Effect) -> bool {
            use crate::effect::{Effect, Selector};
            match e {
                Effect::Attach { what: Selector::This, to: Selector::LastMoved } => true,
                Effect::Seq(inner) => inner.iter().any(attaches_to_returned),
                Effect::If { then, else_, .. } => attaches_to_returned(then) || attaches_to_returned(else_),
                _ => false,
            }
        }
        self.is_aura()
            && self.aura_enchant_filter().is_none()
            && self.triggered_abilities.iter().any(|t| {
                t.event.kind == EventKind::EntersBattlefield
                    && t.event.scope == EventScope::SelfSource
                    && attaches_to_returned(&t.effect)
            })
    }

    /// CR 303.4a — an Aura whose enchant filter is exactly `Creature`
    /// ([`SelectionRequirement::AuraWithEnchantCreature`]).
    pub fn is_aura_with_enchant_creature(&self) -> bool {
        self.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura)
            && self.aura_enchant_filter() == Some(&SelectionRequirement::Creature)
    }

    /// CR 702.36 / 702.109 / 702.166 — does this card print a cast-face-down
    /// ability (Morph, Megamorph, Disguise)? The one copy of a `matches!` that
    /// six call sites used to keep in step by hand.
    pub fn has_morph_ability(&self) -> bool {
        self.keywords.iter().any(|k| {
            matches!(
                k,
                Keyword::Morph(_)
                    | Keyword::MorphCost(_)
                    | Keyword::Megamorph(_)
                    | Keyword::Disguise(_)
            )
        })
    }

    /// CR 702.29 — does this card print a cycling ability of any kind
    /// (plain, life-paying, landcycling or typecycling)?
    /// CR 602.1 — any activated ability: printed, loyalty (CR 606.1), or a
    /// keyword that is one. See `SelectionRequirement::HasActivatedAbility`.
    pub fn has_activated_ability(&self) -> bool {
        !self.activated_abilities.is_empty()
            || !self.loyalty_abilities.is_empty()
            || self.has_keyword_activated_ability()
    }

    /// CR 702 — a keyword that is an activated ability (cycling, equip, crew, saddle …).
    pub fn has_keyword_activated_ability(&self) -> bool {
        self.has_cycling_ability()
            || self.keywords.iter().any(|k| {
                matches!(k, Keyword::Equip(_) | Keyword::Crew(_) | Keyword::Reconfigure(_) | Keyword::Saddle(_) | Keyword::Ninjutsu(_))
            })
    }

    /// CR 702.128 / 702.129 — does this card print embalm or eternalize?
    pub fn has_embalm_or_eternalize(&self) -> bool {
        self.activated_abilities.iter().any(crate::effect::ActivatedAbility::is_embalm_like)
    }

    /// CR 702.33 — any kicker: a mana kicker, a "kicker and/or" pair, or a
    /// non-mana kicker cost.
    pub fn has_kicker_ability(&self) -> bool {
        !self.keywords.has_kw(&Keyword::PaidNotKicked)
            && (self.has_kicker().is_some() || !self.kicker_options.is_empty() || self.kicker_action_cost.is_some())
    }

    /// "Affinity for [quality]", whichever way the card spells it.
    pub fn has_affinity(&self) -> bool {
        self.affinity_filter.is_some()
            || self.affinity_graveyard_filter.is_some()
            || self.static_abilities.iter().any(|sa| {
                matches!(
                    sa.effect,
                    crate::effect::StaticEffect::SelfCostReducedPerPermanentMatching { .. }
                        | crate::effect::StaticEffect::GrantAffinityToSpells { .. }
                )
            })
    }

    pub fn has_cycling_ability(&self) -> bool {
        self.keywords.iter().any(|k| {
            matches!(
                k,
                Keyword::Cycling(_)
                    | Keyword::CyclingLife(_)
                    | Keyword::CyclingSacrifice(_)
                    | Keyword::Landcycling(_, _)
                    | Keyword::Typecycling(_)
            )
        })
    }

    /// CR 702.84 — does this card print unearth (`shortcut::unearth`'s shape)?
    pub fn has_unearth(&self) -> bool {
        self.activated_abilities.iter().any(|a| a.is_unearth())
    }

    /// CR 702.146 — does this card print Disturb?
    pub fn has_disturb(&self) -> bool {
        self.keywords.iter().any(|k| matches!(k, Keyword::Disturb(_)))
    }

    /// CR 702.33 — does this card print Flashback in either form? The
    /// presence question; [`Self::has_flashback`] and
    /// [`Self::has_flashback_tap`] are the two cost questions.
    pub fn has_flashback_ability(&self) -> bool {
        self.keywords
            .iter()
            .any(|k| matches!(k, Keyword::Flashback(_) | Keyword::FlashbackTap { .. }))
    }

    pub fn has_flashback(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Flashback(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 702.138 — how many card types an escape's exiled cards must show
    /// among them, where that is the cost (Nethergoyf).
    pub fn escape_card_types(&self) -> Option<usize> {
        self.static_abilities.iter().find_map(|sa| match sa.effect {
            crate::effect::StaticEffect::EscapeExilesCardTypes(n) => Some(n as usize),
            _ => None,
        })
    }
    /// Returns the number of creatures that must be tapped to flashback
    /// this card if it has `Keyword::FlashbackTap`. None otherwise.
    pub fn has_flashback_tap(&self) -> Option<u32> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::FlashbackTap { count, .. } = kw { Some(*count) } else { None }
        })
    }

    /// The per-creature filter on this card's `Keyword::FlashbackTap`, if any.
    pub fn flashback_tap_filter(&self) -> Option<&SelectionRequirement> {
        self.keywords.iter().find_map(|kw| match kw {
            Keyword::FlashbackTap { filter, .. } => filter.as_deref(),
            _ => None,
        })
    }
    /// True if this card has Retrace (CR 702.81) — castable from the
    /// graveyard for its mana cost plus discarding a land card.
    pub fn has_retrace(&self) -> bool {
        self.keywords.has_kw(&Keyword::Retrace)
    }
    /// CR 702.139 — the escape mana cost and the number of other
    /// graveyard cards that must be exiled, if this card has Escape.
    pub fn has_escape(&self) -> Option<(&ManaCost, u32)> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Escape(cost, n) = kw { Some((cost, *n)) } else { None }
        })
    }
    /// CR 702.103 — the Bestow mana cost, if this card has Bestow.
    pub fn has_bestow(&self) -> Option<&ManaCost> {
        self.bestow.as_ref()
    }
    /// CR 716 — the adventure half, if this card has Adventure.
    pub fn has_adventure(&self) -> Option<&Adventure> {
        self.adventure.as_deref()
    }
    /// CR 702.183 — the Omen half, if this card has Omen.
    pub fn has_omen(&self) -> Option<&Adventure> {
        self.omen.as_deref()
    }
    /// CR 702.160 — the Prototype face, if this card has Prototype.
    pub fn has_prototype(&self) -> Option<&Prototype> {
        self.prototype.as_deref()
    }
    /// CR 702.160a — a clone of this definition with the prototype cost,
    /// color, and size applied (color follows the cost; the `prototype`
    /// field is retained so a snapshot round-trip can re-apply it).
    pub fn with_prototype_applied(&self) -> Option<CardDefinition> {
        let proto = self.has_prototype()?;
        let mut def = self.clone();
        def.cost = proto.cost.clone();
        def.power = proto.power;
        def.toughness = proto.toughness;
        Some(def)
    }
    /// CR 614 — this definition with mode `idx` of `enter_modes` baked in: its
    /// triggered/static abilities and keywords are appended. Returns `None`
    /// when the card has no such mode. Used both at ETB and on snapshot load
    /// (re-baking the recorded `chosen_mode`).
    pub fn with_mode_applied(&self, idx: usize) -> Option<CardDefinition> {
        let mode = self.enter_modes.as_ref()?.get(idx)?;
        let mut def = self.clone();
        def.triggered_abilities.extend(mode.triggered_abilities.iter().cloned());
        def.static_abilities.extend(mode.static_abilities.iter().cloned());
        for kw in &mode.keywords {
            kw.join(&mut def.keywords);
        }
        Some(def)
    }
    /// CR 709 — the split definition, if this is a split card.
    pub fn has_split(&self) -> Option<&SplitCard> {
        self.split.as_deref()
    }
    /// The Vengeance half of a permanent card (Hela // Dark Tutor): cast only from
    /// the graveyard like an Aftermath half, but the card has the main half's
    /// characteristics alone everywhere else.
    pub fn vengeance(&self) -> Option<&SplitCard> {
        self.split.as_deref().filter(|s| s.aftermath && self.is_permanent())
    }
    /// CR 702.27 — the Buyback mana cost, if this card has Buyback.
    pub fn has_buyback(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Buyback(cost) = kw { Some(cost) } else { None }
        })
    }
    pub fn has_entwine(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Entwine(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 709.5 — this Room definition with only the unlocked doors' (bit 0 =
    /// left, bit 1 = right) abilities live. Locked halves contribute nothing.
    pub fn room_definition_with(&self, unlocked: u8) -> CardDefinition {
        let Some(room) = self.room.as_deref() else {
            return self.clone();
        };
        let mut d = self.clone();
        d.triggered_abilities.clear();
        d.activated_abilities.clear();
        d.static_abilities.clear();
        for (bit, door) in [(1u8, &room.left), (2u8, &room.right)] {
            if unlocked & bit != 0 {
                d.triggered_abilities.extend(door.triggered_abilities.iter().cloned());
                d.activated_abilities.extend(door.activated_abilities.iter().cloned());
                d.static_abilities.extend(door.static_abilities.iter().cloned());
            }
        }
        d
    }
    /// The live definition of a solved Case: the always-on abilities plus the
    /// Case's "Solved —" abilities. A no-op clone for a non-Case.
    pub fn case_definition_solved(&self) -> CardDefinition {
        let Some(case) = self.case.as_deref() else {
            return self.clone();
        };
        let mut d = self.clone();
        d.triggered_abilities.extend(case.solved_triggered.iter().cloned());
        d.activated_abilities.extend(case.solved_activated.iter().cloned());
        d.static_abilities.extend(case.solved_static.iter().cloned());
        d
    }
    /// [`Self::case_definition_solved`] undone: the "Solved —" abilities it appended, dropped.
    pub fn case_definition_unsolved(&self) -> CardDefinition {
        let mut d = self.clone();
        if let Some(case) = self.case.as_deref() {
            let (t, a, s) = (&mut d.triggered_abilities, &mut d.activated_abilities, &mut d.static_abilities);
            t.truncate(t.len().saturating_sub(case.solved_triggered.len()));
            a.truncate(a.len().saturating_sub(case.solved_activated.len()));
            s.truncate(s.len().saturating_sub(case.solved_static.len()));
        }
        d
    }
    pub fn has_kicker(&self) -> Option<&ManaCost> {
        // Offspring (CR 702.175) is an optional additional cast cost that
        // reuses the Kicker pipeline (pay it → `SpellWasKicked` → ETB mints a
        // 1/1 token copy). A card carries one or the other, not both.
        self.keywords.iter().find_map(|kw| match kw {
            Keyword::Kicker(cost) | Keyword::Offspring(cost) => Some(cost),
            _ => None,
        })
    }

    /// CR 702.33c — the Multikicker cost, if this card has the keyword.
    pub fn has_multikicker(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Multikicker(cost) = kw { Some(cost) } else { None }
        })
    }

    /// The Offspring cost (CR 702.166), if this card has the keyword.
    pub fn has_offspring(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Offspring(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 702.157 — the Squad cost if this card has `Keyword::Squad`.
    pub fn squad_cost(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Squad(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 702.107 — the Replicate cost if this card has `Keyword::Replicate`.
    pub fn replicate_cost(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Replicate(cost) = kw { Some(cost) } else { None }
        })
    }
    /// Energy paid per replication for a `Keyword::ReplicateEnergy` card.
    pub fn replicate_energy_cost(&self) -> Option<u32> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::ReplicateEnergy(n) = kw { Some(*n) } else { None }
        })
    }
    /// The permanent a `Keyword::ReplicateTap` card taps per replication.
    pub fn replicate_tap_filter(&self) -> Option<&SelectionRequirement> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::ReplicateTap(f) = kw { Some(&**f) } else { None }
        })
    }
    /// CR 702.35 — the Madness cost if this card has `Keyword::Madness`.
    pub fn madness_cost(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Madness(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 702.187 — the Mayhem cost if this card has `Keyword::Mayhem`.
    pub fn mayhem_cost(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Mayhem(cost) = kw { Some(cost) } else { None }
        })
    }
    /// CR 702.180 — the Harmonize cost if this card has `Keyword::Harmonize`.
    pub fn harmonize_cost(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Harmonize(cost) = kw { Some(cost) } else { None }
        })
    }
    pub fn has_equip(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| match kw {
            Keyword::Equip(cost) | Keyword::Reconfigure(cost) => Some(cost),
            _ => None,
        })
    }

    /// The Reconfigure cost (CR 702.151), if this card has the keyword.
    pub fn has_reconfigure(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Reconfigure(cost) = kw { Some(cost) } else { None }
        })
    }

    /// The Fortify cost (CR 702.71), if this card has the keyword.
    pub fn has_fortify(&self) -> Option<&ManaCost> {
        self.keywords.iter().find_map(|kw| {
            if let Keyword::Fortify(cost) = kw { Some(cost) } else { None }
        })
    }
}

/// CR 708.2 — the characteristics of a face-down permanent: a 2/2 colorless
/// creature with no name, types, subtypes, abilities, or mana cost. Used as
/// the active `definition` while a permanent is face down (morph / manifest);
/// the real card is stashed in `CardInstance.face_up_def`.
pub fn facedown_creature_definition() -> CardDefinition {
    CardDefinition {
        name: "",
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        ..Default::default()
    }
}

/// CR 708.2 — a face-down 2/2 an effect lists one creature type for ("They're
/// 2/2 Horror creatures" — Illithid Harvester).
pub fn facedown_typed_definition(t: CreatureType) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { creature_types: vec![t], ..Default::default() },
        ..facedown_creature_definition()
    }
}

/// The face-down Forest land Yedora, Grave Gardener returns a creature as:
/// nameless, colorless, a Forest with no other types or abilities (its
/// {T}: Add {G} is the basic land type's intrinsic ability, CR 305.6).
pub fn facedown_forest_definition() -> CardDefinition {
    CardDefinition {
        name: "",
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: vec![LandType::Forest], ..Default::default() },
        ..Default::default()
    }
}

/// "Put it onto the battlefield face down. It's a 2/2 Cyberman artifact
/// creature" (Missy, Cybership, Death in Heaven, The Cyber-Controller, Cyber
/// Conversion — CR 708.2's characteristics, overridden by the effect).
pub fn facedown_cyberman_definition() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Cyberman], ..Default::default() },
        ..facedown_creature_definition()
    }
}

/// Tezzeret, Cruel Machinist's −7: "They're 5/5 artifact creatures."
pub fn facedown_construct_definition() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        power: 5,
        toughness: 5,
        ..facedown_creature_definition()
    }
}

/// Magar of the Magic Strings' face-down body: a nameless colorless 3/3. Its
/// combat-damage ability is baked on by `Effect::PutFaceDownAsNotedSpell`.
pub fn facedown_noted_spell_definition() -> CardDefinition {
    CardDefinition { power: 3, toughness: 3, ..facedown_creature_definition() }
}

/// CR 702.166c — a face-down permanent cast/manifested via Disguise (or Cloak)
/// is a 2/2 colorless creature with ward {2}.
pub fn facedown_disguise_definition() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::Mana(crate::mana::ManaCost {
            symbols: vec![crate::mana::ManaSymbol::Generic(2)],
        }))],
        ..facedown_creature_definition()
    }
}

/// CR 603.6e linked exile — where a card returns when the permanent that
/// exiled it (Banisher Priest, Brain Maggot, Oblivion Ring, …) leaves the
/// battlefield.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExileReturnZone {
    /// Return to the battlefield under its owner's control (Banisher
    /// Priest, Fiend Hunter, Oblivion Ring).
    Battlefield,
    /// Return to the battlefield tapped under its owner's control
    /// (Parallax Tide — "return all cards exiled with it to the
    /// battlefield tapped").
    BattlefieldTapped,
    /// Return to its owner's hand (Brain Maggot, Tidehollow Sculler,
    /// Kitesail Freebooter).
    Hand,
    /// The card stays in exile; its owner instead creates an X/X blue
    /// Illusion token, X = the exiled card's mana value (Skyclave
    /// Apparition).
    IllusionToken,
    /// The same with an X/X white Spirit (Severance Priest).
    SpiritToken,
    /// Return to its owner's graveyard (Gravegouger).
    Graveyard,
    /// Return under its owner's control; one entering under the control of
    /// the source's controller gets `n` +1/+1 counters (Lagrella, the Magpie).
    BattlefieldCountersIfYours(u8),
}

/// Records that a card sits in exile because of another permanent's
/// "exile until ~ leaves the battlefield" ability. When the linking
/// `source` permanent leaves play, the engine returns this card to
/// `return_to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExileLink {
    pub source: CardId,
    pub return_to: ExileReturnZone,
    /// CR 726 — Palace Jailer's "until an opponent becomes the monarch". When
    /// `Some(p)`, the card returns as soon as the monarchy leaves player `p`
    /// (not when `source` leaves the battlefield), so `return_linked_exiles`
    /// skips it and `set_monarch` drives the return instead.
    #[serde(default)]
    pub monarch_guard: Option<usize>,
}

// ── Runtime card instance ─────────────────────────────────────────────────────

/// A card in play.  Tracks mutable game state layered on top of the static definition.
///
/// CR 508.1a — a pending or active "can't attack during its controller's
/// next turn" ban (Wall of Dust). Set to `Pending` when the ban lands; the
/// bearer's untap step promotes it to `Active`, and that turn's cleanup
/// clears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AttackBan {
    #[default]
    None,
    Pending,
    Active,
}

/// CR 514.2 — the fields Cleanup wears off a permanent, written once.
/// `CardData::clear_end_of_turn_effects` and its guard
/// `CardData::end_of_turn_effects_are_clear` both expand from this list, so a
/// field can't reach one without the other (a field only in the clear would
/// make the guard skip the sweep while the effect still mattered).
///
/// A new until-end-of-turn field goes here in one of three shapes: `scalar`
/// (`!=` / assign), `empty` (`is_empty` / `clear`), `none` (`is_some` / `=
/// None`).
///
/// The split by home group is load-bearing (see [`CardData::cold_written`]):
/// the `cold` half is exactly the [`CardCold`] members, so a card whose cold
/// group was never written is provably clear on them and the guards skip those
/// probes (PERF candidate (B)). `cold_membership_check` below fails to compile
/// if a cold-list field isn't a `CardCold` member; a field mis-filed in the hot
/// list is merely always probed.
macro_rules! eot_wear_off_hot {
    ($m:ident) => {
        $m!(scalar power_bonus, 0);
        $m!(scalar toughness_bonus, 0);
        $m!(scalar loyalty_uses_this_turn, 0);
        $m!(scalar loyalty_twice_this_turn, false);
        $m!(scalar dealt_deathtouch_damage, false);
        $m!(scalar dealt_damage_this_turn, false);
        $m!(scalar dealt_noncombat_damage_this_turn, false);
        $m!(scalar damage_dealt_to_this_turn, 0);
        $m!(scalar excess_damage_this_turn, 0);
        $m!(empty damaged_by_this_turn);
        $m!(empty damage_by_source_name_this_turn);
        $m!(empty damage_by_source_this_turn);
        // CR 701.19 — unused regeneration shields expire at end of turn,
        // and so does the "can't be regenerated this turn" lock.
        $m!(scalar regeneration_shields, 0);
        $m!(none regeneration_control_grant);
        $m!(scalar cant_regenerate_this_turn, false);
        $m!(scalar damage_prevention_off_eot, false);
        // CR 702.171 — "saddled until end of turn" ends here.
        $m!(scalar saddled, false);
    };
}

/// The [`CardCold`]-resident half of [`eot_wear_off`]. Every field here must
/// be a `CardCold` member — `cold_membership_check` is the compiler's word
/// for it.
macro_rules! eot_wear_off_cold {
    ($m:ident) => {
        $m!(empty once_per_turn_used);
        $m!(empty granted_keywords_eot);
        $m!(empty granted_keywords_eot_ts);
        $m!(empty granted_activated_eot);
        $m!(empty removed_keywords_eot);
        $m!(none granted_flashback_eot);
        $m!(none granted_harmonize_eot);
        $m!(scalar granted_jumpstart_eot, false);
        $m!(none granted_alt_cast_cost_eot);
        $m!(none granted_cast_surcharge_eot);
        $m!(empty regeneration_draws);
        $m!(empty tapped_to_pay_this_turn);
        $m!(empty saddled_by);
        $m!(empty crewed_by);
    };
}

/// Every field a cast stamps on its card — `CardInstance::forget_cast_history`'s
/// list. `split_cast`, `cast_as_prototype` and `entered_by_cast` are reset by
/// their own readers' paths.
macro_rules! cast_history {
    ($m:ident) => {
        $m!(scalar kicked, false);
        $m!(scalar kick_count, 0);
        $m!(scalar squad_count, 0);
        $m!(scalar cast_mana_spent, 0);
        $m!(empty cast_mana_spent_by_color);
        $m!(scalar cast_x_value, 0);
        $m!(scalar cast_discarded_mana_value, None);
        $m!(scalar bargained, false);
        $m!(scalar bought_back, false);
        $m!(scalar entwined, false);
        $m!(scalar cast_condition_held, false);
        $m!(scalar gift_promised, false);
        $m!(scalar evoked, false);
        $m!(scalar dashed, false);
        $m!(scalar blitzed, false);
        $m!(scalar warped, false);
        $m!(scalar cast_converted, false);
        $m!(scalar impending_counters, 0);
        $m!(scalar cast_from_hand, false);
        $m!(scalar cast_from_exile, false);
        $m!(scalar cast_from_library, false);
        $m!(scalar cast_from_graveyard, false);
        $m!(scalar cast_from_command, false);
        $m!(scalar cast_from_suspend, false);
        $m!(scalar cast_from_escape, false);
        $m!(scalar cast_via_flashback, false);
        $m!(scalar cast_via_mayhem, false);
        $m!(scalar cast_via_madness, false);
        $m!(scalar cast_via_waterbend, false);
        $m!(scalar cast_collected_evidence, false);
        $m!(scalar cast_with_treasure_mana, false);
        $m!(scalar cast_treasure_mana, 0);
        $m!(scalar cast_marked_mana, 0);
        $m!(scalar cast_artifact_mana, 0);
        $m!(scalar cast_desert_mana, 0);
        $m!(scalar cast_cave_mana, 0);
        $m!(scalar cast_snow_mana, 0);
        $m!(scalar cast_snow_colors, 0);
        $m!(scalar cast_opponent_picks, 0);
        $m!(scalar cast_creature_mana, 0);
        $m!(scalar cast_bf_slots, 0);
        $m!(empty kicked_options);
        $m!(empty spree_modes);
        $m!(empty cast_division);
    };
}

macro_rules! eot_wear_off {
    ($m:ident) => {
        eot_wear_off_hot!($m);
        eot_wear_off_cold!($m);
    };
}

/// [`eot_wear_off_cold`]'s soundness check, and it is the compiler's: naming
/// the fields on a `&CardCold` fails to build if one of them lives in
/// `CardData` instead, which is the premise every `cold_written` skip rests
/// on.
#[allow(dead_code)]
fn cold_membership_check(c: &CardCold) {
    macro_rules! touch {
        (scalar $f:ident, $v:expr) => {
            let _ = &c.$f;
        };
        (empty $f:ident) => {
            let _ = &c.$f;
        };
        (none $f:ident) => {
            let _ = &c.$f;
        };
    }
    eot_wear_off_cold!(touch);
}

/// CR 611.2b — what a [`CardCold::goad_holds`] entry lasts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoadHold {
    /// While this permanent remains on the battlefield (Hot Pursuit).
    WhileOnBattlefield(CardId),
    /// While the goaded creature has a counter of this kind; it also can't
    /// attack the goader or their permanents, nor block the goader's
    /// creatures (Immortal Obligation's duty counter).
    Obligation(CounterType),
    /// While the goaded creature's controller is still this seat (Vislor
    /// Turlough's "for as long as they control it").
    WhileControlledBy(u8),
    /// While this permanent stays on the battlefield under this seat's control
    /// (Kang's "for as long as you control Kang").
    WhileSourceControlledBy(CardId, u8),
    /// "Goaded for the rest of the game" (Nettling Nuisance's Pirate): this
    /// goader's entry never lapses; another goader's ordinary goad still does.
    ForTheGame,
}

/// The rarely-written tail of a card object: registries, cast-time riders and
/// the until-end-of-turn grants only a few cards touch. Behind one CoW handle
/// so a `CardData` unshare (the deep copy every zone write pays) bumps a
/// refcount instead of cloning thirty-odd fields that are empty on nearly every
/// card; `Deref`/`DerefMut` keep `card.field` access unchanged.
///
/// The group is a `CardData` width lever: the unshare is essentially a byte
/// move, so every byte taken out of `CardData` pays on every copy. A field
/// belongs here if it is written rarely and either owns heap or is wide (16+
/// bytes). A per-turn or per-zone-change `clear()` counts as a write, so the
/// sweeps that clear these guard on `is_empty()`.
///
/// ⚠ "Written rarely" is a measurement, not a reading of the name: the four
/// damage-bookkeeping vectors (`damaged_by_this_turn` and siblings) look like
/// members, but combat writes them on every creature it damages, and moving
/// them cost far more on `resolve_combat`'s `make_mut` than it saved. They stay
/// in `CardData`.
#[derive(Debug, Clone, Default)]
pub struct CardCold {
    /// CR 712.21c / 730.3c — the merged permanent (its id then) this exiled card was
    /// one of: "return that card" finds all of them. Cleared as it leaves exile.
    pub pile_left: Option<CardId>,
    /// How many times it has attacked since it entered, counted only for a
    /// card that reads it (Rampaging Ursaguana).
    pub times_attacked_this_game: u16,
    /// "This permanent costs {N} less to turn face up" (Harrowing Swarm).
    pub turn_up_discount: u8,
    /// Its owner's `turns_begun` as it was foretold (Lupine Harbingers).
    pub foretold_at: u32,
    /// Activated abilities granted to this specific permanent by resolved
    /// effects (`Effect::GainActivatedAbility` — Urza's Saga chapters I/II).
    /// Cleared when the permanent leaves the battlefield (a new object,
    /// CR 400.7). Surfaced after the printed abilities in both
    /// `activate_ability` index space and the client view.
    pub granted_activated_abilities: Vec<ActivatedAbility>,
    /// Static abilities a `GrantStaticAbility` source wrote into this
    /// permanent's definition, with that source — what
    /// `GameState::sync_granted_statics` takes back out when the grant ends.
    /// Cleared with the baked grants as the permanent leaves (CR 400.7).
    pub granted_statics: Vec<(CardId, crate::effect::StaticAbility)>,
    /// "Until end of turn" sibling of `granted_activated_abilities` — cleared
    /// by `clear_end_of_turn_effects` (Lightning Volley, Retraction Helix).
    pub granted_activated_eot: Vec<ActivatedAbility>,
    /// One-shot cast-time rider: when this spell resolves as a permanent it
    /// enters with these counters (Noctis's graveyard-cast finality counter).
    /// Drained at ETB by the stack resolver; empty for ordinary casts.
    pub pending_etb_counters: Vec<(CounterType, u32)>,
    /// CR 702.172 — Spree mode indices chosen at cast time (empty for
    /// non-Spree spells). Stamped by `GameAction::CastSpellSpree` and read at
    /// resolution by `Effect::Spree`.
    pub spree_modes: Vec<u8>,
    /// CR 601.2d — the division announced as this spell was cast, one share a
    /// target slot; empty when nothing is divided.
    pub cast_division: Vec<u32>,
    /// CR 702.47 — rules text gained by splicing cards onto this spell,
    /// resolved after the main effect (each entry reads its target from the
    /// matching `additional_targets` slot). Cleared when the spell leaves
    /// the stack (702.47e).
    pub spliced_effects: Vec<Effect>,
    /// Names of the cards spliced onto this spell, parallel to
    /// `spliced_effects` — Minamo's Meddling discards by name. Cleared with
    /// them when the spell leaves the stack.
    pub spliced_names: Vec<String>,
    /// Modes this permanent has already picked for a "choose one that hasn't
    /// been chosen" ability (Captive Audience). Persists across turns.
    pub modes_chosen: Vec<u8>,
    /// The source that assimilated this permanent (`Effect::Assimilate`), read
    /// by `Selector::AssimilatedBySource`.
    pub assimilated_by: Option<CardId>,
    /// Indices of activated abilities flagged `once_per_turn` that have
    /// already been used this turn. Cleared at the start of each turn by
    /// `clean_per_turn_state`. Empty for the common case (most abilities
    /// don't have the flag set).
    pub once_per_turn_used: Vec<usize>,
    /// CR 702.177 — indices of `exhaust` activated abilities already used.
    /// Unlike `once_per_turn_used`, this is **never** cleared (once per game).
    pub exhausted_abilities: Vec<usize>,
    /// Keywords removed until end of turn via `Effect::LoseKeyword`
    /// (Shadowspear's "creatures your opponents control lose hexproof and
    /// indestructible until end of turn"). Removal beats printed/granted/
    /// counter sources for the turn; cleared at Cleanup.
    pub removed_keywords_eot: Vec<Keyword>,
    /// Keywords removed indefinitely (`Duration::Permanent`) — Ageless
    /// Sentinels' "it loses defender". Survives cleanup.
    pub removed_keywords: Vec<Keyword>,
    /// CR 706.8a — die results "stored" on this permanent (Centaur of
    /// Attention). Every stored result on a card in the wild is a d6, so only
    /// the value is noted; `Effect::RerollStoredResults` rolls the same kind
    /// again.
    pub stored_die_results: Vec<u8>,
    /// CR 201.3 — a card name chosen as this permanent entered (Pithing
    /// Needle, Phyrexian Revoker "as this enters, choose a card name").
    /// Persistent state read by `activate_ability` to suppress non-mana
    /// activated abilities of sources with the chosen name. `None` for the
    /// vast majority of permanents that never name a card.
    pub named_card: Option<String>,
    /// CR 702.106b double agenda — the second of two secretly chosen names
    /// (Summoner's Bond). `None` for every single-name namer.
    pub named_card_2: Option<String>,
    /// Every name chosen for this permanent so far — "all creatures with a
    /// name chosen for this enchantment" (Day of the Moon). Appended by
    /// `Effect::RememberNamedCard`.
    pub chosen_names: Vec<String>,
    /// The numbers this permanent has secretly chosen (The Toymaker's Trap's
    /// "a number … that hasn't been chosen").
    pub chosen_numbers: Vec<u8>,
    /// Creature types noted for this permanent (Volo's Journal). Read by
    /// `Value::NotedCreatureTypesOf`; a new object starts with none.
    pub noted_creature_types: Vec<CreatureType>,
    /// CR 702.33b — which of the definition's `kicker_options` were paid for
    /// this cast (Anavolver kicked with {1}{U} only). Empty for every other
    /// spell. [`GRANTED_OFFSPRING_OPTION`] marks a granted offspring paid
    /// beside the card's own kicker or offspring.
    pub kicked_options: Vec<u8>,
    /// Two colors chosen as this permanent entered (Tablet of the Guilds).
    /// Empty until an `Effect::ChooseTwoColorsForSource` stamps them.
    pub chosen_colors: Vec<crate::mana::Color>,
    /// A planeswalker type chosen as this permanent entered (Deification);
    /// `None` until `Effect::NamePlaneswalkerType` stamps it.
    pub chosen_planeswalker_type: Option<PlaneswalkerSubtype>,
    /// CR 701.15 — players who have goaded this creature. A goaded creature
    /// attacks each combat if able and attacks a player other than a goader
    /// if able, until that goader's next turn. Each goader's entry is
    /// cleared when their turn begins (`do_untap`). Empty for the vast
    /// majority of creatures. Round-trips through `CardInstanceWire` with a
    /// `#[serde(default)]` for snapshot back-compat.
    pub goaded_by: Vec<usize>,
    /// CR 701.15 / 611.2b — goads that last "as long as" something holds
    /// rather than until the goader's next turn (Hot Pursuit, Immortal
    /// Obligation). Read through `GameState::goaders`, never directly.
    pub goad_holds: Vec<(usize, GoadHold)>,
    /// Territorial Hellkite — `Some` while this creature tracks the players
    /// it attacks in its controller's current combat (armed by
    /// `Effect::ChooseRandomOpponentNotAttackedLastCombat`, filled at declare
    /// attackers); Port Razer's players attacked this turn
    /// (`Keyword::CantAttackPlayerAttackedThisTurn`); `None` for every other
    /// creature.
    pub combat_defenders: Option<Vec<usize>>,
    /// Galea, Kindler of Hope — an Equipment spell cast off the library top
    /// "this way" gains "when this Equipment enters, attach it to target
    /// creature you control"; stamped on the spell, read at entry.
    pub attach_on_entry: bool,
    /// Bell Borca's note — the greatest mana value it has noted, with the turn
    /// and the `battlefield_timestamp` it was noted under, so a note from
    /// another turn or a previous object (CR 400.7) reads as nothing.
    pub exile_note: Option<(u32, u64, u8)>,
    /// CR 702.171 — the creatures that have saddled this permanent this turn
    /// (the riders tapped by a Saddle activation). Read by
    /// `Effect::ExileAndReturnSelfWithSaddler` for "exile it and up to one
    /// creature that saddled it this turn" (Fortune, Loyal Steed). Cleared with
    /// `saddled`.
    pub saddled_by: Vec<CardId>,
    /// Seats that may draw as a shield of `Effect::RegenerateThenMayDraw` is used, one per
    /// shield; gone with the shields.
    pub regeneration_draws: Vec<u8>,
    /// Permanents tapped this turn to pay for abilities of this one that say so
    /// (`ActivatedAbility::remembers_tapped`, Vodalian War Machine).
    pub tapped_to_pay_this_turn: Vec<CardId>,
    /// CR 702.9 — the creatures that have crewed this Vehicle this turn. Read by
    /// `Value::SourceCrewerCount` for "for each creature that crewed it this
    /// turn" (Luxurious Locomotive). Cleared at end of turn / on leaving play.
    pub crewed_by: Vec<CardId>,
    /// CR 713.8 — the two component cards of a melded permanent. Non-empty
    /// only on a melded object; when it leaves the battlefield, the parts go
    /// to that zone instead and the melded shell ceases to exist.
    pub meld_parts: Vec<CardInstance>,
    /// CR 702.140 — the component cards of a merged (mutated) permanent,
    /// top-to-bottom. Non-empty only on a mutate pile; `definition` is the
    /// synthesized union (top card's characteristics + every card's
    /// abilities). When the pile leaves the battlefield each component goes
    /// to that zone as its own card.
    pub mutate_stack: Vec<CardInstance>,
    /// Keywords granted until end of turn by `Effect::GrantKeyword`, cleared at
    /// Cleanup with `power_bonus` / `toughness_bonus`. Kept apart from
    /// `definition.keywords` so an EOT grant never mutates the printed
    /// keywords; `has_keyword` checks both.
    pub granted_keywords_eot: Vec<Keyword>,
    /// Per-grant layer timestamps for `granted_keywords_eot` (same indices;
    /// CR 613.7). Lets the layer walk order an EOT grant against
    /// RemoveKeyword / RemoveAllAbilities effects instead of always
    /// pre-merging it. Grants pushed without a timestamp (tests, legacy
    /// snapshots) default to 0 — ordered before every tracked effect,
    /// matching the old pre-merge behavior.
    pub granted_keywords_eot_ts: Vec<u64>,
    /// Until-end-of-turn flashback granted to this card in a graveyard ("…gains
    /// flashback until end of turn; the flashback cost equals its mana cost").
    /// Read by `cast_flashback` via [`effective_flashback`]; cleared at
    /// cleanup, graveyard cards included. Serialized for mid-turn snapshot
    /// consistency.
    pub granted_flashback_eot: Option<crate::mana::ManaCost>,
    /// Until-end-of-turn Harmonize (CR 702.180) granted to this card while it
    /// sits in a graveyard — "target instant/sorcery card in your graveyard
    /// gains harmonize until end of turn; its harmonize cost equals its mana
    /// cost" (Songcrafter Mage). Read by `cast_harmonize` via
    /// [`effective_harmonize`]; cleared at cleanup.
    pub granted_harmonize_eot: Option<crate::mana::ManaCost>,
    /// Until-end-of-turn jump-start (CR 702.133) granted to this card in a
    /// graveyard (Filigree Racer). Read by [`has_jump_start`]; cleared at
    /// cleanup.
    ///
    /// [`has_jump_start`]: CardInstance::has_jump_start
    pub granted_jumpstart_eot: bool,
    /// Alternative cost the controller may pay to cast this card via its
    /// `may_play_until` permission instead of casting it for free — the
    /// "miracle {N}" cost granted by Lorehold, the Historian. Read by
    /// `cast_from_zone_without_paying`; its lifetime tracks `may_play_until`
    /// (cleared together by the expiry sweep and when a cast consumes the
    /// permission). `None` for ordinary free may-play grants.
    pub granted_alt_cast_cost_eot: Option<crate::mana::ManaCost>,
    /// Conditional surcharge on a granted may-play cast: "it costs [cost]
    /// more to cast this way unless the spell targets a permanent matching
    /// [filter]" (Mavinda, Students' Advocate's {8}-unless-your-creature).
    /// Shares `may_play_until`'s lifetime.
    pub granted_cast_surcharge_eot: Option<(crate::mana::ManaCost, SelectionRequirement)>,
    /// CR 712 — the front-face definition, kept while `transformed` so the
    /// permanent can flip back. In-memory only (not serialized): the serde
    /// wire stores the front name and rebuilds this on load.
    pub front_face: Option<Arc<CardDefinition>>,
    /// CR 702.160 — the printed (full, colorless) definition, kept while
    /// `cast_as_prototype` so the permanent reverts to its full mana cost,
    /// color, and size when it leaves the battlefield. In-memory only: the
    /// wire keeps the name + `cast_as_prototype` and rebuilds this on load.
    pub prototype_printed: Option<Arc<CardDefinition>>,
    /// CR 710 — the unflipped (top) definition, kept while `flipped`. In-memory
    /// only: the serde wire stores the top name + the `flipped` flag.
    pub unflipped_def: Option<Arc<CardDefinition>>,
    /// CR 708 — while this permanent is on the battlefield face down (morph /
    /// manifest), `definition` is swapped to the vanilla 2/2 face-down
    /// definition and the real card is stashed here so it can be turned face
    /// up (and is restored as the card leaves the battlefield). In-memory
    /// only: the serde wire stores the real name + a `face_down_permanent`
    /// flag and rebuilds this on load.
    pub face_up_def: Option<Arc<CardDefinition>>,
    /// Licid — while this permanent is an Aura, its creature definition waits
    /// here. In-memory only: the wire carries `licid_attached` and
    /// `make_licid_aura` re-derives from the freshly-resolved printed card.
    pub licid_creature_def: Option<Arc<CardDefinition>>,
    /// CR 122.1b — keyword counters: the host has each keyword while it has one
    /// or more of its counters, applied as a layer-6 addition in
    /// `compute_battlefield`. Kept apart from `definition.keywords` and
    /// `granted_keywords_eot` so the three sources can be inspected separately
    /// ("remove all abilities").
    pub keyword_counters: KeywordCounters,
    /// CR 613.7 — the layer timestamp of the latest keyword counter put on
    /// this permanent by `Effect::AddKeywordCounter`; a "loses all abilities"
    /// effect older than it doesn't strip the counters' keywords (Abigale).
    /// 0 orders before every tracked effect.
    pub keyword_counters_ts: u64,
    /// "You may cast/play this card without paying its mana cost" (Practiced
    /// Scrollsmith). Set by `Effect::GrantMayPlay`, consumed by
    /// `GameAction::CastFromZoneWithoutPaying`, cleared on expiry by
    /// `clean_per_turn_state` and on any zone change (the grantor's "that card"
    /// stops referring to it).
    pub may_play_until: Option<MayPlayPermission>,
    /// CR 603.6e — set on a card in exile that a permanent's "exile until
    /// ~ leaves" ability put there. When that source leaves the
    /// battlefield the engine returns this card to `ExileLink::return_to`.
    /// `None` for ordinary (permanent) exile.
    pub exiled_by: Option<ExileLink>,
    /// CR 123 — the stickers on this object, `(sticker, position)` in timestamp
    /// order (a name sticker's word follows `position` words, CR 123.6b/c; 0 on
    /// the other kinds). Written by [`CardInstance::put_sticker`] /
    /// [`CardInstance::strip_stickers`], both guarded.
    pub stickers: Vec<(crate::sticker::StickerId, u8)>,
    /// Ability stickers on something else whose abilities this permanent has
    /// (Pin Collection, Clandestine Chameleon); `game/stickers.rs` keeps it.
    pub borrowed_stickers: Vec<crate::sticker::StickerId>,
    /// CR 400.7 — this permanent's definition before a `Duration::Permanent`
    /// keyword / trigger grant was baked into it ([`CardInstance::bake_grant`]);
    /// restored as it leaves the battlefield so the grant ends with the
    /// object. Any wholesale definition swap drops it.
    pub pre_grant_definition: Option<Arc<CardDefinition>>,
    /// Its abilities are off while it lies in a graveyard (Yixlid Jailer), the
    /// whole of it kept in `pre_grant_definition` ([`CardInstance::mute`]).
    pub muted: bool,
    /// The Rod of Absorption / River Song's Diary on the battlefield as this
    /// instant or sorcery was cast: it is exiled with that permanent as it
    /// resolves (`game/absorb.rs`).
    pub absorbed_by: Option<CardId>,
    /// CR 702.82 — the creatures this permanent devoured as it entered, as
    /// they last existed (Voracious Dragon's "twice the number of Goblins it
    /// devoured"). Cleared as it leaves the battlefield.
    pub devoured: Vec<CardInstance>,
    /// CR 702.84 — it was unearthed: `R::WasUnearthed`. Goes as it leaves the battlefield.
    pub unearthed: bool,
}

impl crate::cow::CowRelease for CardCold {}

/// `slice.has_kw(&Keyword::X)` without the out-of-line `Keyword::eq` call.
/// `Keyword`'s derived `PartialEq` is a real call, not inlined at `-C lto=off`.
/// Comparing discriminants first answers the miss — nearly every element — in
/// three instructions; the full `==` runs only on a tag match, so payload
/// variants (`Ward(n)`) compare exactly as `contains` did. (`Keyword::eq` was
/// 0.68 % of Ir at the forty-seventh tip.)
pub trait KeywordSlice {
    fn has_kw(&self, k: &Keyword) -> bool;
    /// `has_kw`'s tag half on its own — an over-approximation with no
    /// `Keyword::eq` call in it, so a caller that only needs "could this
    /// slice hold that keyword" stays call-free. See `CardInstance::
    /// has_keyword`, which is the reason this exists.
    fn has_kw_tag(&self, want: std::mem::Discriminant<Keyword>) -> bool;
}

impl KeywordSlice for [Keyword] {
    #[inline]
    fn has_kw(&self, k: &Keyword) -> bool {
        let want = std::mem::discriminant(k);
        self.iter().any(|x| std::mem::discriminant(x) == want && x == k)
    }
    #[inline]
    fn has_kw_tag(&self, want: std::mem::Discriminant<Keyword>) -> bool {
        self.iter().any(|x| std::mem::discriminant(x) == want)
    }
}

/// The value-less keywords the combat heuristics ask about, as bits of
/// [`CardInstance::combat_keywords`]' one-pass answer. All unit variants, so
/// `has_kw`'s discriminant test is the whole comparison. A valued keyword
/// (Rampage N) doesn't belong here: its callers want the value.
pub mod combat_kw {
    use super::Keyword;

    pub const FLYING: u32 = 1 << 0;
    pub const REACH: u32 = 1 << 1;
    pub const TRAMPLE: u32 = 1 << 2;
    pub const INDESTRUCTIBLE: u32 = 1 << 3;
    pub const LIFELINK: u32 = 1 << 4;
    pub const DEATHTOUCH: u32 = 1 << 5;
    pub const MENACE: u32 = 1 << 6;
    pub const FIRST_STRIKE: u32 = 1 << 7;
    pub const DOUBLE_STRIKE: u32 = 1 << 8;
    pub const INFECT: u32 = 1 << 9;
    pub const MUST_BE_BLOCKED: u32 = 1 << 10;

    /// The family, for the agreement test.
    pub const ALL: [(u32, Keyword); 11] = [
        (FLYING, Keyword::Flying),
        (REACH, Keyword::Reach),
        (TRAMPLE, Keyword::Trample),
        (INDESTRUCTIBLE, Keyword::Indestructible),
        (LIFELINK, Keyword::Lifelink),
        (DEATHTOUCH, Keyword::Deathtouch),
        (MENACE, Keyword::Menace),
        (FIRST_STRIKE, Keyword::FirstStrike),
        (DOUBLE_STRIKE, Keyword::DoubleStrike),
        (INFECT, Keyword::Infect),
        (MUST_BE_BLOCKED, Keyword::MustBeBlocked),
    ];

    /// The family's per-keyword half. `pub` because the engine's block
    /// planner folds a *computed* keyword slice with it — same bits, one
    /// definition, so the instance and view answers cannot drift.
    #[inline]
    pub fn bit_of(k: &Keyword) -> u32 {
        match k {
            Keyword::Flying => FLYING,
            Keyword::Reach => REACH,
            Keyword::Trample => TRAMPLE,
            Keyword::Indestructible => INDESTRUCTIBLE,
            Keyword::Lifelink => LIFELINK,
            Keyword::Deathtouch => DEATHTOUCH,
            Keyword::Menace => MENACE,
            Keyword::FirstStrike => FIRST_STRIKE,
            Keyword::DoubleStrike => DOUBLE_STRIKE,
            Keyword::Infect => INFECT,
            Keyword::MustBeBlocked => MUST_BE_BLOCKED,
            _ => 0,
        }
    }
}

/// Set once any definition carrying a `StaticEffect::GrantStaticAbility` has
/// had its [`sba_bits`] computed in this process. The SBA walk asks it before
/// looking for one on the board, so a process that never builds such a card
/// pays one load a walk. The `sba_bits` memo word has no free bit for it.
static STATIC_GRANT_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// See [`STATIC_GRANT_SEEN`].
#[inline]
pub fn static_grant_seen() -> bool {
    STATIC_GRANT_SEEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Presence bits the state-based-action sweep's board scan reads off a
/// definition, at their storage offsets in [`CardMemo`] so the scan ORs the
/// memo word straight in. All are pure functions of the definition; the four
/// that also need an instance condition ([`UNFLIPPED`]'s two,
/// [`STEAL_PENALTY`], [`EQUIPMENT`]) carry only the definition half, and the
/// scan ANDs them.
pub mod sba_bits {
    pub const FLIP_KEYWORD: u64 = 1 << 8;
    pub const FLIP_PREDICATE: u64 = 1 << 9;
    pub const STATE_TRIGGER: u64 = 1 << 11;
    pub const STEAL_PENALTY: u64 = 1 << 12;
    pub const NO_OTHER: u64 = 1 << 13;
    pub const MAX_COUNTERS: u64 = 1 << 14;
    pub const SAGA: u64 = 1 << 15;
    pub const PERSIST_UNDYING: u64 = 1 << 16;
    pub const START_ENGINES: u64 = 1 << 17;
    pub const SCULPTOR: u64 = 1 << 18;
    pub const LEGENDARY: u64 = 1 << 19;
    pub const WORLD: u64 = 1 << 20;
    pub const PLANESWALKER: u64 = 1 << 21;
    pub const BATTLE: u64 = 1 << 22;
    pub const AURA: u64 = 1 << 23;
    pub const ROLE: u64 = 1 << 24;
    pub const EQUIPMENT: u64 = 1 << 25;
    pub const SHAPESHIFTER: u64 = 1 << 26;
    pub const SUPERTYPE_GRANT: u64 = 1 << 27;
    pub const LEGEND_RULE_OFF: u64 = 1 << 28;
    pub const LETHAL_BY_POWER: u64 = 1 << 29;

    /// Set by the definition alone.
    pub const UNCONDITIONAL: u64 = STATE_TRIGGER
        | NO_OTHER
        | MAX_COUNTERS
        | SAGA
        | PERSIST_UNDYING
        | START_ENGINES
        | SCULPTOR
        | LEGENDARY
        | WORLD
        | PLANESWALKER
        | BATTLE
        | AURA
        | ROLE
        | SHAPESHIFTER
        | SUPERTYPE_GRANT
        | LEGEND_RULE_OFF
        | LETHAL_BY_POWER;
    /// Set only on an unflipped permanent.
    pub const UNFLIPPED: u64 = FLIP_KEYWORD | FLIP_PREDICATE;
    /// The memo's payload — every definition bit.
    pub const ALL: u64 = UNCONDITIONAL | UNFLIPPED | STEAL_PENALTY | EQUIPMENT;
}

/// Which of `gather_continuous_effects_inner`'s per-static passes can fire.
/// Thirty-eight passes each walk `sa_cards` for one `StaticEffect` variant, and
/// a typical board carries none of them. One pre-scan walk sets these bits per
/// card (OR'd board-wide), and a pass skips a card whose bit is clear
/// ([`sa_open`]). Bits over-approximate — every pass still runs its own
/// `match`.
///
/// The gate is per card, not a slice swap on the whole list, because an empty
/// `sa_cards` must cost what it did before: a `mask & bit` per pass over a
/// shared list measured +1.03 % on `--decks fixed`, where all thirty-eight
/// passes were already free.
pub mod gather_spec {
    pub const GRANT_KEYWORD: u64 = 1 << 0;
    pub const GRANT_KEYWORD_TO_ATTACKERS: u64 = 1 << 1;
    pub const PUMP_PT: u64 = 1 << 2;
    pub const SELF_HAS_KEYWORD_WHILE: u64 = 1 << 3;
    pub const SELF_HAS_KEYWORD_WHILE_PREDICATE: u64 = 1 << 4;
    pub const NOT_CREATURE_WHILE_DEVOTION_BELOW: u64 = 1 << 5;
    pub const NON_AURA_ENCHANTMENTS_ARE_CREATURES: u64 = 1 << 6;
    pub const NONCREATURE_ARTIFACTS_ARE_CREATURES: u64 = 1 << 7;
    pub const NONCREATURE_ARTIFACTS_LOSE_ABILITIES: u64 = 1 << 8;
    pub const PUMP_PT_PER_OTHER_OF_TYPE: u64 = 1 << 9;
    pub const SELF_IS_CREATURE_WHILE_COUNTERS_AT_LEAST: u64 = 1 << 10;
    pub const SELF_HAS_KEYWORD_WHILE_COUNTERS_AT_LEAST: u64 = 1 << 11;
    pub const GAIN_KEYWORDS_FROM_EXILED_WITH: u64 = 1 << 12;
    pub const PUMP_SELF_BY_EXILED_WITH_STATS: u64 = 1 << 13;
    pub const PROTECTION_FROM_EXILED_WITH_CARD_TYPES: u64 = 1 << 14;
    pub const NAMED_LANDS_NEUTRALIZED: u64 = 1 << 15;
    pub const PUMP_SELF_BY_CONTROLLED_PERMANENTS: u64 = 1 << 17;
    pub const PUMP_SELF_BY_VALUE: u64 = 1 << 18;
    pub const PUMP_TEAM_PER_ATTACHMENT_ON_SOURCE: u64 = 1 << 19;
    pub const PUMP_TEAM_BY_CONTROLLED_PERMANENTS: u64 = 1 << 20;
    pub const PUMP_SELF_IF: u64 = 1 << 21;
    pub const SET_BASE_PT_IF: u64 = 1 << 22;
    pub const GRANT_PUMP_SELF_IF: u64 = 1 << 23;
    pub const PUMP_PT_BY_VALUE: u64 = 1 << 24;
    pub const PUMP_TEAM_IF: u64 = 1 << 25;
    pub const PUMP_PER_BUSHIDO: u64 = 1 << 26;
    pub const ANTHEM_FOR_CHOSEN_TYPE: u64 = 1 << 27;
    pub const ANTHEM_FOR_CHOSEN_COLOR: u64 = 1 << 28;
    pub const GRANT_KEYWORD_TO_CHOSEN_TYPE: u64 = 1 << 29;
    pub const ANTHEM_FOR_COLOR_SHARED_WITH_LIBRARY_TOP: u64 = 1 << 30;
    pub const SET_BASE_PT_FOR_FILTER: u64 = 1 << 31;
    pub const SELF_HAS_DRAFT_NOTED_KEYWORDS: u64 = 1 << 33;
    pub const SELF_IS_CREATURE_IF: u64 = 1 << 34;
    pub const ANNIHILATOR_PER_PLUS_ONE_COUNTER: u64 = 1 << 35;
    pub const SELF_BASE_PT_FROM_VALUE: u64 = 1 << 36;
    pub const SET_BASE_PT_FOR_FILTER_FROM_VALUE: u64 = 1 << 37;
    pub const ARTIFACTS_ARE_EQUIPMENT: u64 = 1 << 38;
    /// `PumpPerSharedType` and `PumpPerSameNameCreatureYouControl` share one
    /// state-aware per-creature walk, so one bit.
    pub const PUMP_PER_SHARED_TYPE: u64 = 1 << 39;
    /// `AnthemForFilter` and `AnthemForFilterIf` share one walk, so one bit.
    pub const ANTHEM_FILTER: u64 = 1 << 40;

    /// The static-effect half — every bit
    /// [`static_effect_gather_bits`](super::static_effect_gather_bits) can
    /// set. Bump this with the highest bit above.
    pub const STATIC_ALL: u64 = (1 << 41) - 1;

    // The definition-derived facts the gather's pre-scan ORs board-wide
    // alongside the static bits. Same word, above the static half, so one
    // memo read answers both — see [`CardDefinition::gather_scan_bits`].
    /// The definition carries at least one static ability.
    pub const HAS_STATICS: u64 = 1 << 41;
    /// `equipped_bonus.is_some()`.
    pub const EQUIPPED_BONUS: u64 = 1 << 42;
    /// `soulbond_bonus.is_some()`.
    pub const SOULBOND_BONUS: u64 = 1 << 43;
    /// `dynamic_pt.is_some()`.
    pub const DYNAMIC_PT: u64 = 1 << 44;
    /// `!level_bands.is_empty()`.
    pub const LEVEL_BANDS: u64 = 1 << 45;
    /// `!station.is_empty()`.
    pub const STATION: u64 = 1 << 46;
    /// A printed `Keyword::Impending`.
    pub const IMPENDING: u64 = 1 << 47;
    /// A printed `Keyword::Reconfigure`.
    pub const RECONFIGURE: u64 = 1 << 48;
    /// A printed `Keyword::Unleash`.
    pub const UNLEASH: u64 = 1 << 49;
    /// A printed `Keyword::HexproofUnlessAttackingOrBlocking`.
    pub const HEXPROOF_UNLESS: u64 = 1 << 50;
    /// A printed `Keyword::LivingMetal`.
    pub const LIVING_METAL: u64 = 1 << 51;
    /// The definition can grant one of the two CR 602.5 ability-lock
    /// keywords ([`is_ability_lock_keyword`]) — `can_grant_keyword` at that
    /// predicate. Not a pass gate: the exact-keyword answer every land tap and
    /// activation asks, off the grant members' memo word instead of a static
    /// walk per member.
    pub const ABILITY_LOCK_GRANT: u64 = 1 << 52;

    /// The memo's payload — both halves and the grant bit.
    pub const ALL: u64 = (1 << 53) - 1;
}

/// The two CR 602.5 restrictions `activate_ability` reads off the computed
/// keyword set — "activated abilities with {T} can't be activated" and "this
/// permanent's activated abilities can't be activated". One list, so the
/// [`gather_spec::ABILITY_LOCK_GRANT`] bit and the engine's continuous-effect
/// family fold cannot disagree with the gates that consume them.
#[inline]
pub fn is_ability_lock_keyword(k: &Keyword) -> bool {
    matches!(
        k,
        Keyword::CantActivateTapAbilities | Keyword::CantActivateAbilities | Keyword::CantActivateNonManaAbilities
    )
}

/// The [`gather_spec`] bits `effect` can contribute.
///
/// The five gate wrappers recurse rather than returning a bit of their own:
/// `active_static` peels them, so a pass reached through one still sees the
/// inner variant. Anything unmapped is `0` — a pass whose variant is missing
/// here is skipped, which is what [`sa_audit`] exists to catch.
pub fn static_effect_gather_bits(effect: &crate::effect::StaticEffect) -> u64 {
    use crate::effect::StaticEffect as SE;
    use gather_spec as g;
    match effect {
        SE::WhileClassLevelAtLeast { inner, .. }
        | SE::WhileYourTurn { inner }
        | SE::WhileNotYourTurn { inner }
        | SE::WhileCondition { inner, .. }
        | SE::WhileCountersAtLeast { inner, .. } => static_effect_gather_bits(inner),
        SE::GrantKeyword { .. } => g::GRANT_KEYWORD,
        SE::GrantKeywordToAttackers { .. } => g::GRANT_KEYWORD_TO_ATTACKERS,
        SE::PumpPT { .. } | SE::PumpPTPerCounterOnSource { .. } => g::PUMP_PT,
        SE::SelfHasKeywordWhile { .. } => g::SELF_HAS_KEYWORD_WHILE,
        SE::SelfHasKeywordWhilePredicate { .. } => g::SELF_HAS_KEYWORD_WHILE_PREDICATE,
        SE::NotCreatureWhileDevotionBelow { .. } | SE::NotCreatureUnless { .. } => {
            g::NOT_CREATURE_WHILE_DEVOTION_BELOW
        }
        SE::NonAuraEnchantmentsAreCreatures { .. } => g::NON_AURA_ENCHANTMENTS_ARE_CREATURES,
        SE::NoncreatureArtifactsAreCreatures { .. } => g::NONCREATURE_ARTIFACTS_ARE_CREATURES,
        SE::NoncreatureArtifactsLoseAbilities => g::NONCREATURE_ARTIFACTS_LOSE_ABILITIES,
        SE::PumpPTPerOtherOfType { .. } => g::PUMP_PT_PER_OTHER_OF_TYPE,
        SE::SelfIsCreatureWhileCountersAtLeast { .. } => {
            g::SELF_IS_CREATURE_WHILE_COUNTERS_AT_LEAST
        }
        SE::SelfHasKeywordWhileCountersAtLeast { .. } => {
            g::SELF_HAS_KEYWORD_WHILE_COUNTERS_AT_LEAST
        }
        SE::GainKeywordsOfCards { .. } => g::GAIN_KEYWORDS_FROM_EXILED_WITH,
        SE::PumpSelfByExiledWithStats => g::PUMP_SELF_BY_EXILED_WITH_STATS,
        SE::ProtectionFromExiledWithCardTypes => g::PROTECTION_FROM_EXILED_WITH_CARD_TYPES,
        SE::NamedLandsNeutralized => g::NAMED_LANDS_NEUTRALIZED,
        SE::PumpSelfByControlledPermanents { .. } => g::PUMP_SELF_BY_CONTROLLED_PERMANENTS,
        SE::PumpSelfByValue { .. } => g::PUMP_SELF_BY_VALUE,
        SE::PumpTeamPerAttachmentOnSource { .. } => g::PUMP_TEAM_PER_ATTACHMENT_ON_SOURCE,
        SE::PumpTeamByControlledPermanents { .. } => g::PUMP_TEAM_BY_CONTROLLED_PERMANENTS,
        SE::PumpSelfIf { .. } => g::PUMP_SELF_IF,
        SE::SetBasePtIf { .. } => g::SET_BASE_PT_IF,
        SE::GrantPumpSelfIf { .. } => g::GRANT_PUMP_SELF_IF,
        SE::PumpPTByValue { .. } => g::PUMP_PT_BY_VALUE,
        SE::PumpTeamIf { .. } => g::PUMP_TEAM_IF,
        SE::PumpPerBushido { .. } | SE::CountersWorkBackwards => g::PUMP_PER_BUSHIDO,
        SE::AnthemForChosenType { .. } => g::ANTHEM_FOR_CHOSEN_TYPE,
        SE::AnthemForChosenColor { .. } => g::ANTHEM_FOR_CHOSEN_COLOR,
        SE::GrantKeywordToChosenType { .. } => g::GRANT_KEYWORD_TO_CHOSEN_TYPE,
        SE::AnthemForColorSharedWithLibraryTop { .. } => {
            g::ANTHEM_FOR_COLOR_SHARED_WITH_LIBRARY_TOP
        }
        SE::SetBasePtForFilter { .. }
        | SE::MatchingLoseAllCreatureTypes { .. }
        | SE::AddCreatureTypeToMatching { .. } => g::SET_BASE_PT_FOR_FILTER,
        // The player-scoped form is live-resolved beside them; the
        // `EachPermanent` form keeps its static path.
        SE::MatchingLoseAllAbilities { applies_to: crate::effect::Selector::ControlledBy { .. } } => g::SET_BASE_PT_FOR_FILTER,
        SE::SelfHasDraftNotedKeywords => g::SELF_HAS_DRAFT_NOTED_KEYWORDS,
        SE::SelfIsCreatureIf { .. } => g::SELF_IS_CREATURE_IF,
        SE::AnnihilatorPerPlusOneCounter => g::ANNIHILATOR_PER_PLUS_ONE_COUNTER,
        SE::SelfBasePtFromValue { .. } => g::SELF_BASE_PT_FROM_VALUE,
        SE::SetBasePtForFilterFromValue { .. } => g::SET_BASE_PT_FOR_FILTER_FROM_VALUE,
        SE::ArtifactsAreEquipment | SE::MatchingArtifactsAreEquipment { .. } => g::ARTIFACTS_ARE_EQUIPMENT,
        SE::PumpPerSharedType { .. } | SE::PumpPerSameNameCreatureYouControl { .. } | SE::WarOrPeace => {
            g::PUMP_PER_SHARED_TYPE
        }
        SE::AnthemForFilter { .. } | SE::AnthemForFilterIf { .. } => g::ANTHEM_FILTER,
        _ => 0,
    }
}

/// The two presence questions `card_can_grant_keyword`'s prologue asks of a
/// definition before it can answer "no" — see [`sba_bits`] for the device.
pub mod grant_bits {
    /// The definition carries one of the two printed keywords the layer
    /// gather *synthesizes* a grant from rather than reading out of a field
    /// (`HexproofUnlessAttackingOrBlocking`, `Unleash`).
    pub const SYNTH_KEYWORD: u64 = 1 << 32;
    /// One of the five grant containers (`equipped_bonus`, `soulbond_bonus`,
    /// `level_bands`, `station`, `static_abilities`) actually holds a keyword
    /// grant — [`CardDefinition::can_grant_keyword`] at `|_| true`. Clear means
    /// the card can't grant any keyword to anything. (Before the ninetieth pass
    /// this was "one of the five is non-empty"; the tighter test costs the same
    /// and excludes the many cards whose printed static grants no keyword.)
    ///
    /// [`CardDefinition::can_grant_keyword`]: super::CardDefinition::can_grant_keyword
    pub const ANY_GRANT: u64 = 1 << 33;
    /// The memo's payload.
    pub const ALL: u64 = SYNTH_KEYWORD | ANY_GRANT;
}

/// `card_can_change_card_types`, split into its attachment-gated half and
/// its unconditional half — see [`sba_bits`] for the device.
pub mod type_bits {
    /// The definition can change card types **while attached**: Reconfigure,
    /// or an `equipped_bonus` that sets or adds one.
    pub const ATTACHED: u64 = 1 << 34;
    /// The definition can change card types on its own: `Impending` /
    /// `LivingMetal`, a station band with a P/T or a type-changing static, or
    /// a type-changing printed static.
    pub const ALWAYS: u64 = 1 << 35;
    /// The memo's payload.
    pub const ALL: u64 = ATTACHED | ALWAYS;
}

/// `card_can_change_land_types` and `card_can_change_creature_types` — the
/// [`type_bits`] device for the other two layer-4 type families. One bit each
/// rather than an attached/always pair: neither predicate reads an instance
/// field (the attachment route is folded in and widened), so the zone's memo
/// can key on a definition epoch. They are the per-card body of the walk behind
/// `zone::Battlefield`'s type-gate memo, run per permanent on every miss (PERF
/// `(-87)`).
pub mod layer4_bits {
    /// The definition can contribute a layer-4 land-type modification: an
    /// `equipped_bonus` that sets land types, a land-type-changing printed
    /// static, or a station band that carries one.
    pub const LAND: u64 = 1 << 58;
    /// The creature-type twin of [`LAND`].
    pub const CREATURE: u64 = 1 << 59;
    /// The memo's payload.
    pub const ALL: u64 = LAND | CREATURE;
}

/// The four presence questions the trigger dispatcher's board scan asks of a
/// definition (see [`sba_bits`] for the device). Three are the answer, ORed
/// straight in; only [`GRANT_TRIGGER`] still needs the walk, because it builds
/// a list. The two attachment-gated bits carry the definition half; the caller
/// ANDs `attached_to`.
///
/// [`GRANT_TRIGGER`]: self::GRANT_TRIGGER
pub mod dispatch_bits {
    /// `equipped_bonus` exists and carries at least one triggered ability
    /// (host-sourced or Jitte-style `triggers_on_equipment`; the grant carries
    /// its own source). Attachment-gated.
    ///
    /// ⚠ The non-empty check is load-bearing: without it every plain buff Aura
    /// and Equipment set this bit, `dispatch_board_scan` pushed `(host, &[])`
    /// into `equip_grants`, and `dispatch_triggers_for_events` lost its member
    /// lane, fast-path gate and a freeze scope for the rest of the game (PERF
    /// `(-120)`).
    pub const EQUIP_TRIGGER_GRANT: u64 = 1 << 36;
    /// `equipped_bonus.remove_abilities`. Attachment-gated; the other half of
    /// `card_can_strip_abilities`.
    pub const STRIP_ATTACHED: u64 = 1 << 37;
    /// A printed static suppresses creature death triggers
    /// (`SuppressCreatureEtbTriggers { also_dies: true }`).
    pub const DIES_SUPPRESS: u64 = 1 << 38;
    /// A printed static or a CR 722.2a Station band static strips abilities.
    pub const STRIP: u64 = 1 << 39;
    /// A printed static can be a `GrantTriggeredAbility` once the gate
    /// wrappers `active_static` peels are peeled. Over-approximates the
    /// gates, exactly as the walk it replaces does before evaluating them.
    pub const GRANT_TRIGGER: u64 = 1 << 40;
    /// The definition carries a printed triggered ability whose scope is
    /// `EventScope::YourControl`, and the twin for `EventScope::AnyPlayer`.
    /// These are the two the combat-damage dispatch's whole-board listener
    /// walk looks for; unlike the five above they are about
    /// `triggered_abilities`, not `static_abilities`, so they are kept out of
    /// [`BOARD_SCAN`].
    pub const YOUR_CONTROL_TRIGGER: u64 = 1 << 61;
    /// See [`YOUR_CONTROL_TRIGGER`].
    pub const ANY_PLAYER_TRIGGER: u64 = 1 << 62;
    /// A printed static the mana-ability path reads on **every** activation:
    /// `ManaProductionDoubled` / `ManaProductionTripled` (the CR 614.5
    /// multiplier), `ExtraManaOnLandTap` (CR 605.1b) or
    /// `NamedSourcesActivationTax` (Skyseer's Chariot). Each was a
    /// whole-board `static_abilities` walk per land tap; the zone's
    /// mana-static lane answers all three from this bit (PERF `(-197)`).
    pub const MANA_STATIC: u64 = 1 << 63;
    /// The subset `GameState::dispatch_board_scan` acts on, so its `bits == 0`
    /// early-out keeps its meaning when a bit is added for another caller.
    pub const BOARD_SCAN: u64 =
        EQUIP_TRIGGER_GRANT | STRIP_ATTACHED | DIES_SUPPRESS | STRIP | GRANT_TRIGGER;
    /// The two listener bits, as the combat dispatch asks for them.
    pub const LISTENER: u64 = YOUR_CONTROL_TRIGGER | ANY_PLAYER_TRIGGER;
    /// The memo's payload.
    pub const ALL: u64 = BOARD_SCAN | LISTENER | MANA_STATIC;
}

/// ⚠ The second memo word has four tenants and they must not overlap. A `1 <<
/// 53` added to [`gather_spec`] would be a silently wrong cost reduction, not a
/// compile error ([`CardMemo::set_gather`] is a load-modify-store and would
/// clear `COSTRED_VALID` and refill it from a gather bit). This module-level
/// `const` makes a collision a build failure.
const _: () = assert!(
    gather_spec::ALL
        & (CardMemo::COSTRED_VALID
            | CardMemo::COSTRED
            | CardMemo::CMC_VALID
            | CardMemo::CMC_MASK
            | CardMemo::GATHER_VALID)
        == 0
        && CardMemo::CMC_MASK
            & (CardMemo::COSTRED_VALID | CardMemo::COSTRED | CardMemo::GATHER_VALID)
            == 0,
    "the memo's second word has overlapping tenants",
);

/// Answers about a card's definition, memoized on the object (printed colour
/// set, board-scan bits, …). Each is a pure function of the immutable,
/// `Arc`-shared definition, asked per permanent per layer pass or SBA sweep,
/// and nothing changes it between passes over an untouched board.
///
/// First word: bits 0-4 the [`ColorSet`], bit 5 its valid flag, bit 6 the SBA
/// valid flag, bit 7 the keyword-grant one, bits 8-29 the [`sba_bits`] mask,
/// bit 30 the card-type valid flag, bit 31 the dispatch one, bits 32-33
/// [`grant_bits`], 34-35 [`type_bits`], 36-40 [`dispatch_bits`]. Zero is
/// "nothing known".
///
/// Second word: the layer gather's [`gather_spec`] mask (bits 0-52, too wide
/// for the first word) with its valid flag at bit 63,
/// [`CardDefinition::has_self_cost_reduction`]'s flag and answer at bits 53-54,
/// and [`CardData::printed_cmc`]'s flag and seven-bit value at 55-62 — hence
/// [`Self::set_gather`] is a load-modify-store. ⚠ That word is full; a `const`
/// assertion says so. Third word: [`CardDefinition::trigger_kind_fold`], valid
/// flag at bit 63 (a kind folding onto bit 63 always passes the gate, the sound
/// direction). All words are cleared together in [`Self::clear`], so no slot
/// can outlive a definition rewrite.
///
/// Atomic rather than `Cell` because `CardData` sits behind an `Arc` that must
/// stay `Send`. A plain load-modify-store is enough: [`Self::clear`] only runs
/// on a uniquely owned `CardData` (`Arc::make_mut` clones a shared one first),
/// so the only concurrent writers are setters storing pure functions of the
/// same definition, and a lost update costs a recompute.
#[derive(Debug, Default)]
pub struct CardMemo(
    std::sync::atomic::AtomicU64,
    std::sync::atomic::AtomicU64,
    std::sync::atomic::AtomicU64,
    /// The auto-tapper's printed mana summary ([`CardData::mana_summary`]),
    /// valid flag at bit 63; the packing is the engine's.
    std::sync::atomic::AtomicU64,
    /// The net encoder's printed half ([`CardData::printed_encoding`]),
    /// valid flag at bit 63; the packing is the encoder's (PERF `(-269)`).
    std::sync::atomic::AtomicU64,
);

impl CardMemo {
    const COLOR_MASK: u64 = 0x1f;
    const COLOR_VALID: u64 = 1 << 5;
    const SBA_VALID: u64 = 1 << 6;
    const GRANT_VALID: u64 = 1 << 7;
    const TYPE_VALID: u64 = 1 << 30;
    /// Bit 57 is the flag and bits 41-56 the value; see
    /// [`CardData::vocab_index`].
    const VOCAB_VALID: u64 = 1 << 57;
    const VOCAB_SHIFT: u32 = 41;
    const VOCAB_MASK: u64 = 0xffff << Self::VOCAB_SHIFT;
    const DISPATCH_VALID: u64 = 1 << 31;
    /// Bits 58-59 are [`layer4_bits`]' payload, so the flag is 60.
    const LAYER4_VALID: u64 = 1 << 60;
    /// On the *second* word; see the type doc.
    const GATHER_VALID: u64 = 1 << 63;

    #[inline]
    fn get(&self) -> Option<crate::mana::ColorSet> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::COLOR_VALID != 0)
            .then_some(crate::mana::ColorSet((v & Self::COLOR_MASK) as u8))
    }

    #[inline]
    fn set(&self, cs: crate::mana::ColorSet) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !Self::COLOR_MASK) | u64::from(cs.0) | Self::COLOR_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_sba(&self) -> Option<u64> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::SBA_VALID != 0).then_some(v & sba_bits::ALL)
    }

    #[inline]
    fn set_sba(&self, bits: u64) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !sba_bits::ALL) | bits | Self::SBA_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_grant(&self) -> Option<u64> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::GRANT_VALID != 0).then_some(v & grant_bits::ALL)
    }

    #[inline]
    fn set_grant(&self, bits: u64) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !grant_bits::ALL) | bits | Self::GRANT_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_type(&self) -> Option<u64> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::TYPE_VALID != 0).then_some(v & type_bits::ALL)
    }

    #[inline]
    fn set_type(&self, bits: u64) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !type_bits::ALL) | bits | Self::TYPE_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_layer4(&self) -> Option<u64> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::LAYER4_VALID != 0).then_some(v & layer4_bits::ALL)
    }

    #[inline]
    fn set_layer4(&self, bits: u64) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !layer4_bits::ALL) | bits | Self::LAYER4_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_dispatch(&self) -> Option<u64> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::DISPATCH_VALID != 0).then_some(v & dispatch_bits::ALL)
    }

    #[inline]
    fn set_dispatch(&self, bits: u64) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !dispatch_bits::ALL) | bits | Self::DISPATCH_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_vocab(&self) -> Option<u16> {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::VOCAB_VALID != 0)
            .then_some(((v & Self::VOCAB_MASK) >> Self::VOCAB_SHIFT) as u16)
    }

    #[inline]
    fn set_vocab(&self, idx: u16) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.0.store(
            (v & !Self::VOCAB_MASK) | (u64::from(idx) << Self::VOCAB_SHIFT) | Self::VOCAB_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_gather(&self) -> Option<u64> {
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::GATHER_VALID != 0).then_some(v & gather_spec::ALL)
    }

    #[inline]
    fn set_gather(&self, bits: u64) {
        // Load-modify-store, not a plain store: bits 53-54 of this word are
        // the self-cost-reduction tenants below.
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        self.1.store(
            (v & !gather_spec::ALL) | bits | Self::GATHER_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// Bits 53 and 54 of the *second* word — the flag and the payload of
    /// [`CardDefinition::has_self_cost_reduction`]. `gather_spec::ALL` is
    /// bits 0-52 and [`GATHER_VALID`](Self::GATHER_VALID) bit 63, so this is
    /// the first word in the memo with room for a one-bit answer.
    const COSTRED_VALID: u64 = 1 << 53;
    const COSTRED: u64 = 1 << 54;

    /// Bit 55 is the flag and bits 56-62 the value of
    /// [`CardData::printed_cmc`] — seven bits, and the printed mana value of
    /// every card in the catalog is far under 127. The last free room on the
    /// second word; see the type doc's layout paragraph.
    const CMC_VALID: u64 = 1 << 55;
    const CMC_SHIFT: u32 = 56;
    const CMC_MASK: u64 = 0x7f << Self::CMC_SHIFT;

    #[inline]
    fn get_cmc(&self) -> Option<u32> {
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::CMC_VALID != 0).then_some(((v & Self::CMC_MASK) >> Self::CMC_SHIFT) as u32)
    }

    #[inline]
    fn set_cmc(&self, mv: u32) {
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        self.1.store(
            (v & !Self::CMC_MASK) | (u64::from(mv) << Self::CMC_SHIFT) | Self::CMC_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    #[inline]
    fn get_costred(&self) -> Option<bool> {
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::COSTRED_VALID != 0).then_some(v & Self::COSTRED != 0)
    }

    #[inline]
    fn set_costred(&self, yes: bool) {
        let v = self.1.load(std::sync::atomic::Ordering::Relaxed);
        let payload = if yes { Self::COSTRED } else { 0 };
        self.1.store(
            (v & !Self::COSTRED) | payload | Self::COSTRED_VALID,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// On the *third* word; see the type doc.
    const KINDS_VALID: u64 = 1 << 63;

    #[inline]
    fn get_kinds(&self) -> Option<u64> {
        let v = self.2.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::KINDS_VALID != 0).then_some(v)
    }

    #[inline]
    fn set_kinds(&self, fold: u64) {
        self.2.store(fold | Self::KINDS_VALID, std::sync::atomic::Ordering::Relaxed);
    }

    /// On the *fourth* word; see the type doc.
    const MANA_VALID: u64 = 1 << 63;

    #[inline]
    fn get_mana(&self) -> Option<u64> {
        let v = self.3.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::MANA_VALID != 0).then_some(v & !Self::MANA_VALID)
    }

    #[inline]
    fn set_mana(&self, word: u64) {
        self.3.store(word | Self::MANA_VALID, std::sync::atomic::Ordering::Relaxed);
    }

    /// On the *fifth* word; see the type doc.
    const ENC_VALID: u64 = 1 << 63;

    #[inline]
    fn get_enc(&self) -> Option<u64> {
        let v = self.4.load(std::sync::atomic::Ordering::Relaxed);
        (v & Self::ENC_VALID != 0).then_some(v & !Self::ENC_VALID)
    }

    #[inline]
    fn set_enc(&self, word: u64) {
        self.4.store(word | Self::ENC_VALID, std::sync::atomic::Ordering::Relaxed);
    }

    /// The invalidation, called from [`CardInstance`]'s `DerefMut`.
    #[inline]
    fn clear(&self) {
        self.0.store(0, std::sync::atomic::Ordering::Relaxed);
        self.1.store(0, std::sync::atomic::Ordering::Relaxed);
        self.2.store(0, std::sync::atomic::Ordering::Relaxed);
        self.3.store(0, std::sync::atomic::Ordering::Relaxed);
        self.4.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Clone for CardMemo {
    /// The clone describes the same definition, so it keeps the answers.
    fn clone(&self) -> Self {
        Self(
            std::sync::atomic::AtomicU64::new(
                self.0.load(std::sync::atomic::Ordering::Relaxed),
            ),
            std::sync::atomic::AtomicU64::new(
                self.1.load(std::sync::atomic::Ordering::Relaxed),
            ),
            std::sync::atomic::AtomicU64::new(
                self.2.load(std::sync::atomic::Ordering::Relaxed),
            ),
            std::sync::atomic::AtomicU64::new(
                self.3.load(std::sync::atomic::Ordering::Relaxed),
            ),
            std::sync::atomic::AtomicU64::new(
                self.4.load(std::sync::atomic::Ordering::Relaxed),
            ),
        )
    }
}

/// The definition handle on a [`CardData`], and why [`CardMemo`] survives most
/// writes to a card. `Deref`s to the `Arc`, so every read site is unchanged; it
/// has no `DerefMut` and no public field, so a definition rewrite must go
/// through [`CardData::definition_mut`] or [`CardData::set_definition`], which
/// clear the memo.
///
/// Clearing at `CardInstance`'s `DerefMut` chokepoint was provable but far too
/// conservative: most memo recomputes came from taps, damage and counters, none
/// an input to any memoized value (PERF `(-91)`). Keying the memo on the `Arc`
/// pointer would be unsound (`Arc::make_mut` rewrites a uniquely owned
/// definition in place), so the clear lives at the write sites, and this type
/// makes "every write site" a compiler-checked claim.
#[derive(Debug, Clone)]
pub struct Definition {
    def: Arc<CardDefinition>,
    /// The memo lives here, not on [`CardData`], which makes the invariant
    /// structural: both fields are private, so `def` changes only through a
    /// clearing accessor, and `c.definition = other.definition.clone()` carries
    /// the memo along with the definition it describes. No expression leaves a
    /// memo beside a definition it isn't a function of.
    memo: CardMemo,
}

impl Definition {
    #[inline]
    pub(crate) fn new(def: Arc<CardDefinition>) -> Self {
        Self { def, memo: CardMemo::default() }
    }

    /// The `Arc`, cloned. A bare `.clone()` on the field gives a
    /// `Definition` (the outer type's `Clone` wins), so a caller that wants
    /// the `Arc` — which is what every such site wanted before this type
    /// existed — says `arc()`.
    #[inline]
    pub fn arc(&self) -> Arc<CardDefinition> {
        self.def.clone()
    }
}

impl std::ops::Deref for Definition {
    type Target = Arc<CardDefinition>;
    #[inline]
    fn deref(&self) -> &Arc<CardDefinition> {
        &self.def
    }
}


/// Monotone count of definition rewrites anywhere in the process, bumped by the
/// only two accessors that can do one ([`CardData::definition_mut`],
/// [`CardData::set_definition`]). A collection-level memo over definitions
/// can't see a rewrite through an element handle (`iter_mut` hands out `&mut
/// CardInstance`), so it reads this counter beside its memo —
/// `crate::zone::Battlefield`'s type-gate lanes do.
///
/// Process-wide on purpose: a `GameState` can be built on one thread and played
/// on another, so a per-thread counter could be compared against a sequence the
/// memo was never stamped from. A rewrite on another thread costs only an extra
/// recompute, and rewrites are rare (PERF `(-213)`).
static DEFINITION_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The current value of [`DEFINITION_EPOCH`]. A memo stamped with this value
/// is valid for definition reads; any other value means re-read.
#[inline]
pub fn definition_epoch() -> u64 {
    DEFINITION_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

#[inline]
fn bump_definition_epoch() {
    DEFINITION_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
/// A card's mutable per-object state. Reached only through
/// [`CardInstance`], which owns it behind an `Arc` — see that type for why.
#[derive(Debug, Clone)]
pub struct CardData {
    // Fields whose clone calls something come first; the plain ones follow as
    // one run. Declaration order is the derived `Clone`'s statement order and
    // `&self` is not `noalias` (PERF `(-139)`), so a scalar between two
    // collections is its own fenced load/store pair. PERF `(-142)`; the orders
    // are ranked in `(-141)`.
    /// Static blueprint, shared behind an `Arc` so materializing a `CardData`
    /// doesn't deep-copy the definition's two dozen `Vec`s. The few effects
    /// that rewrite it (MDFC face-swap, "loses all abilities", overload,
    /// keyword grants) go through `Arc::make_mut`, which clones only when
    /// shared.
    pub definition: Definition,
    pub counters: CounterBag,
    /// Sources that have dealt damage to this creature this turn ("When a
    /// creature dealt damage by this creature this turn dies", Bushi
    /// Tenderfoot), read off the LKI snapshot at death-trigger time. Reset at
    /// cleanup.
    ///
    /// Inline (the same 24 bytes as the `Vec` it was), because the first push
    /// onto an empty list was the combat damage step's allocator growth (PERF
    /// `(-271)`). The three lists below stay
    /// [`OftenEmpty`](crate::oftenempty::OftenEmpty): empty on nearly every
    /// permanent and cloned on every CoW unshare, so their `Clone` tests the
    /// length first (PERF `(-200)`).
    pub damaged_by_this_turn: crate::copyvec::CopyVec<[CardId; 4]>,
    /// CR 601 — per-colour mana spent on this spell's cost, stamped at cast.
    /// Read by `Predicate::ManaSpentOfColorAtLeast` (Adamant, CR 702.137) and
    /// `Predicate::CastSpellNoColoredManaSpent` (Void Mirror); empty for free
    /// or uncast objects. Inline and here, not in [`CardCold`]: every paid cast
    /// writes it, and as a cold `Vec` it deep-copied the cold group on every
    /// paying cast probe (PERF `(-287)`). Five colours, so it never spills.
    pub cast_mana_spent_by_color: crate::copyvec::CopyVec<[(crate::mana::Color, u32); 5]>,
    /// Seats this permanent has dealt damage to this *game*, and the
    /// planeswalkers likewise (The Fallen). Never reset per turn.
    pub damaged_players_this_game: crate::oftenempty::OftenEmpty<usize>,
    pub damaged_permanents_this_game: crate::oftenempty::OftenEmpty<CardId>,
    /// Damage dealt to this permanent this turn, tallied per damaging
    /// source's *name* (Blazing Effigy's "other sources named Blazing
    /// Effigy"). Reset at cleanup.
    pub damage_by_source_name_this_turn: crate::oftenempty::OftenEmpty<(&'static str, u32)>,
    /// The rarely-written tail — see [`CardCold`].
    pub cold: crate::cow::CowBox<CardCold>,
    /// Has anything ever taken `&mut` at [`cold`](Self::cold) on this object or
    /// the card it was cloned from? `false` is authoritative: every `CardCold`
    /// field still holds its `Default`, so the cleanup guard answers its cold
    /// probes without the pointer chase. Set at the group's one `&mut` route,
    /// [`DerefMut for CardData`], and never cleared — the conservative
    /// direction, so the gate degrades over a game but is never wrong. Costs
    /// one byte of `CardData` width (see [`CardCold`]'s width rule).
    ///
    /// [`DerefMut for CardData`]: CardData#impl-DerefMut-for-CardData
    cold_written: bool,
    pub id: CardId,
    pub owner: usize,
    pub controller: usize,
    pub damage: u32,
    pub power_bonus: i32,
    pub toughness_bonus: i32,
    /// Permanent-duration P/T deltas (`Effect::PumpPT { duration: Permanent }`,
    /// e.g. Wall of Roots's -0/-1). Unlike `power_bonus`/`toughness_bonus`,
    /// these survive Cleanup and clear only when the permanent leaves the
    /// battlefield (new object, CR 400.7).
    pub perm_power_bonus: i32,
    pub perm_toughness_bonus: i32,
    pub attached_to: Option<CardId>,
    /// CR 303.4a — the seat this Aura enchants, for "enchant player" Auras
    /// (the Curse cycle, Psychic Possession). Mutually exclusive with
    /// `attached_to`.
    pub attached_to_player: Option<usize>,
    /// CR 702.95 — the creature this one is Soulbond-paired with, if any.
    /// Either member of a pair points at the other. Cleared when either
    /// creature leaves the battlefield (SBA in `stack.rs`).
    pub soulbond_partner: Option<CardId>,
    pub kicked: bool,
    /// CR 702.33c — how many times this spell's Multikicker cost was paid.
    /// Persists onto the permanent so `Value::TimesKicked` can read it
    /// (Everflowing Chalice's enters-with-counters). Defaults to 0.
    pub kick_count: u32,
    /// CR 702.157 — how many times this spell's optional Squad cost was paid.
    /// Persists onto the permanent so its ETB mints one token copy per payment
    /// (`Value::SquadCount`). Defaults to 0 (no Squad / not paid).
    pub squad_count: u32,
    /// Mana spent to cast the spell that became this permanent, stamped at
    /// resolution so ETB riders can read it after the spell left the stack
    /// (`Value::CastSpellManaSpent`, `ManaValueAtMostCastManaSpent` — Astelli
    /// Reclaimer). Defaults to 0.
    pub cast_mana_spent: u32,
    /// X paid into the spell that became this permanent, stamped at resolution
    /// so ETB *triggered abilities* can read the cast's X after the spell left
    /// the stack (`Value::XFromCost`, `ManaValueAtMostXFromCost` — Dune
    /// Drifter's "return an artifact/creature card with MV ≤ X"). Defaults to 0.
    pub cast_x_value: u32,
    /// CR 601.2h — total mana value of the cards discarded to pay this
    /// spell's discard cost (a "Kicker—discard a creature card" included; one
    /// card's own value for a one-card cost), stamped at cast so the permanent's
    /// ETB reads it after the spell left the stack (Dralnu's Pet's "X is the
    /// discarded card's mana value"; Nahiri's Wrath's total).
    pub cast_discarded_mana_value: Option<u32>,
    /// CR 702.176 — true if this spell was cast paying its optional Bargain
    /// cost (sacrifice an artifact, enchantment, or token). Read at resolution
    /// by `Predicate::SpellWasBargained`.
    pub bargained: bool,
    /// CR 702.27 — true if this spell was cast paying its optional Buyback
    /// cost. On resolution the resolver returns the card to its owner's
    /// hand instead of the graveyard.
    pub bought_back: bool,
    /// CR 702.41 — true if this spell was cast paying its optional Entwine
    /// cost: its `ChooseMode` runs every mode in order.
    pub entwined: bool,
    /// CR 601.2 — its definition's `as_cast_condition` held as this spell was
    /// cast. Stamped at cast; copies keep it; a non-cast entry clears it.
    pub cast_condition_held: bool,
    /// CR 702.165 — true if this spell was cast with its Gift promised: on
    /// resolution it runs `definition.gift.gifted_effect` instead of `effect`.
    pub gift_promised: bool,
    /// CR 702.103 — true while this permanent is on the battlefield as a
    /// bestowed Aura. It's an Aura (not a creature) for as long as this is
    /// set; cleared by the SBA when the enchanted creature leaves, at which
    /// point it reverts to a creature.
    pub bestowed: bool,
    pub face_down: bool,
    /// CR 712 — true while this double-faced permanent is showing its back
    /// face. `definition` is swapped to the active face; `front_face` stashes
    /// the front so `Effect::Transform` can toggle back. Reconstructed on
    /// snapshot load from the front name + this flag.
    pub transformed: bool,
    /// CR 710 — true while this flip card is showing its flipped (bottom) face.
    /// `definition` is swapped to the flip face; `unflipped_def` stashes the
    /// top so it can be restored on zone change. Reconstructed on snapshot load
    /// from the top name + this flag.
    pub flipped: bool,
    /// CR 701.58 — true while this permanent is face down because it was
    /// Cloaked (so its 2/2 face-down body has ward {2}, like Disguise). The
    /// real card carries no keyword to re-derive this, so it's tracked here and
    /// serialized.
    pub cloaked: bool,
    /// Face down by an effect that is neither manifest nor cloak (Ixidron,
    /// Missy's Cybermen): only a morph-family cost turns it up, not its mana
    /// cost (CR 701.40a is manifest's rule, not theirs).
    pub turn_up_by_morph_only: bool,
    /// CR 709.5c — Room unlocked-door designations (bit 0 = left, bit 1 =
    /// right). The live `definition` is rebuilt to the union of unlocked
    /// doors' abilities (`room_definition_with`).
    pub unlocked_doors: u8,
    /// MKM Case — true once this Case has been solved. The live `definition` is
    /// rebuilt to include the "Solved —" abilities (`case_definition_solved`).
    pub case_solved: bool,
    /// CR 717.2 — a Class enchantment's current level (0 for non-Class cards;
    /// a Class enters at level 1). Its level-2/3 abilities are gated on this
    /// via `Predicate::SourceClassLevelIs`/`SourceClassLevelAtLeast` and
    /// `StaticEffect::WhileClassLevelAtLeast`, so no definition rebuild is
    /// needed.
    pub class_level: u8,
    pub is_token: bool,
    /// CR 606.3 — loyalty activations so far this turn (normally capped at
    /// one; two with `CardDefinition.loyalty_twice_each_turn`).
    pub loyalty_uses_this_turn: u8,
    /// One-turn "activate loyalty abilities twice" grant (Kaito, Dancing
    /// Shadow's combat-damage rider). Cleared at end-of-turn cleanup.
    pub loyalty_twice_this_turn: bool,
    /// True if this card was cast via an evoke alternative cost — it will
    /// be sacrificed on ETB after its ETB triggers fire.
    pub evoked: bool,
    /// True if this card was cast via a Dash alternative cost (CR 702.110)
    /// — on ETB it gains haste and is scheduled to return to its owner's
    /// hand at the beginning of the next end step.
    pub dashed: bool,
    /// True if this card was free-cast off the last Suspend time counter
    /// (CR 702.62f) — on ETB a creature so cast gains haste.
    pub cast_from_suspend: bool,
    /// True if this card was cast via Escape (CR 702.138) from the
    /// graveyard. Read by the "sacrifice it unless it escaped" ETB rider
    /// on the Theros-Beyond-Death titans (Kroxa, Uro).
    pub cast_from_escape: bool,
    /// True if this card was cast via a Blitz alternative cost (CR 702.152)
    /// — on ETB it gains haste and a death-draw rider, and is sacrificed at
    /// the next end step.
    pub blitzed: bool,
    /// True if this card was cast via a Warp alternative cost (EOE) — on ETB
    /// it arms a delayed exile-at-next-end-step that grants a `WhileExiled`
    /// may-play so it can be recast from exile.
    pub warped: bool,
    /// CR 701.28 — this permanent spell was cast *converted* (its More Than
    /// Meets the Eye alternative cost), so it enters with its back face up.
    /// Consumed at ETB resolution, then irrelevant.
    pub cast_converted: bool,
    /// CR 702.183 — number of time counters this permanent should enter with
    /// because it was cast for its Impending cost. Consumed at ETB (the
    /// counters are added to the permanent), then irrelevant. 0 = cast
    /// normally / not impending.
    pub impending_counters: u32,
    /// True if this card was cast from its owner's hand on its current
    /// trip through the stack. Used by the rebound resolution path to
    /// distinguish hand-casts (rebound triggers) from re-casts from exile
    /// (rebound does **not** chain).
    pub cast_from_hand: bool,
    /// CR 608.2b — bit `i` set when this spell's target slot `i` was a
    /// battlefield permanent at cast time (slots past 31 unchecked), so
    /// resolution can tell "left the battlefield" from a graveyard-card slot.
    pub cast_bf_slots: u32,
    /// True if this permanent's current battlefield entry was caused by
    /// resolving the spell you cast (not a token, reanimation, or blink).
    /// Set when a permanent spell resolves; cleared at the CR 400.7 new-object
    /// reset on any other entry. Read by `Predicate::EnteredByCast` for
    /// "whenever a creature you control enters, if you cast it, …" (The Sibsig
    /// Ceremony).
    pub entered_by_cast: bool,
    /// True if this card was cast from a graveyard via its Flashback
    /// cost. On resolution the resolver routes the card to exile instead
    /// of the owner's graveyard. Replaces an earlier overload of the
    /// `kicked` flag so that a card with both Kicker and Flashback can
    /// be disambiguated cleanly.
    pub cast_via_flashback: bool,
    /// Feather, the Redeemed — when set on a stacked instant/sorcery, the
    /// resolver exiles it instead of routing to the graveyard, then schedules
    /// its return to the caster's hand at the next end step.
    /// Cleared off the stack.
    pub feather_exile_return: bool,
    /// Lilah, Undefeated Slickshot — when set on a stacked instant/sorcery, the
    /// resolver exiles it plotted (CR 702.170) instead of routing it to the
    /// graveyard. Cleared off the stack.
    pub plot_on_resolve: bool,
    /// Goliath Daydreamer — when set on a stacked spell, the resolver exiles
    /// it with one counter of this kind instead of routing it to the
    /// graveyard. Consumed as the spell resolves.
    pub exile_on_resolve_counter: Option<CounterType>,
    /// Gandalf of the Secret Fire — when non-zero on a stacked spell, the
    /// resolver exiles it with this many time counters and suspend
    /// (CR 702.62a). Consumed as the spell resolves.
    pub suspend_on_resolve: u8,
    /// Quintorius, Loremaster — "if that spell would be put into a graveyard,
    /// put it on the bottom of its owner's library instead": set by a cast
    /// through a `MayPlayPermission::bottom_after` grant, read wherever the
    /// spell leaves the stack for a graveyard.
    pub bottom_on_leave_stack: bool,
    /// Forger's Foundry — the permanent whose rider mana funded this stacked
    /// instant/sorcery; as it resolves it is exiled "with" that permanent
    /// instead of going to the graveyard. Taken on resolution.
    pub exile_with_on_resolve: Option<CardId>,
    /// Mana from a Treasure was spent to cast this spell (the pool's
    /// Treasure provenance fell during its payment). Read by
    /// `Predicate::CastWithTreasureMana`.
    pub cast_with_treasure_mana: bool,
    /// How much Treasure mana was spent to cast this spell, capped at 255.
    /// Read by `StaticEffect::OtherCreaturesEnterWithCountersPerTreasureMana`
    /// (Kalain, Reclusive Painter).
    pub cast_treasure_mana: u8,
    /// Bit `i` set: `SpendRestriction::MarksCast(i)` mana funded this spell.
    /// Read by `Predicate::CastWithMarkedMana`.
    pub cast_marked_mana: u8,
    /// Mana from artifact sources spent to cast this spell, capped at 255.
    /// Read by `Value::ArtifactManaSpentToCastSource` (Coin of
    /// Mastery).
    pub cast_artifact_mana: u8,
    /// Mana from Deserts spent to cast this spell, capped at 255. Read by
    /// `Value::DesertManaSpentToCastSource` (Cataclysmic
    /// Prospecting).
    pub cast_desert_mana: u8,
    /// Its twin for Caves (Bat Colony).
    pub cast_cave_mana: u8,
    /// Mana from snow sources spent to cast this spell, capped at 255. Read
    /// by `Value::SnowManaSpentToCastSource` (Blessing of
    /// Frost).
    pub cast_snow_mana: u8,
    /// The colours of that snow mana, a WUBRG bitmask (bit `i` for
    /// `Color::ALL[i]`). Read by `Predicate::SnowOfItsColorSpentToCast`
    /// (Boreal Outrider).
    pub cast_snow_colors: u8,
    /// CR 601.2c — how many of this spell's targets, the last ones, an opponent
    /// chose (`announced_pick.rs`).
    pub cast_opponent_picks: u8,
    /// Mana from creatures spent to cast this spell, capped at 255. Read by
    /// `Value::CreatureManaSpentToCastTriggerSource` (Inga and
    /// Esika).
    pub cast_creature_mana: u8,
    /// The source whose `PutFromHandOntoBattlefield` put this permanent onto
    /// the battlefield; cleared as it leaves (CR 400.7). Read by
    /// `SelectionRequirement::PutOntoBattlefieldBySource`.
    pub put_onto_battlefield_by: Option<CardId>,
    /// CR 702.187 — true if this card was cast from a graveyard for its Mayhem
    /// cost. Read by `Predicate::SpellWasMayhem` so "if this spell's mayhem cost
    /// was paid" riders (Sandman's Quicksand) can branch. Cleared off the stack.
    pub cast_via_mayhem: bool,
    /// CR 702.35 — true if this card was cast for its madness cost. Read by
    /// `Predicate::SpellWasMadness` ("if its madness cost was paid" — Grave
    /// Scrabbler, From Under the Floorboards). Cleared as it leaves the
    /// battlefield.
    pub cast_via_madness: bool,
    /// CR 701.67 — true if this spell's optional "you may waterbend {N}"
    /// additional cost was paid. Read by `Predicate::SpellWasWaterbend` for
    /// "if its additional cost was paid" riders. Cleared off the stack.
    pub cast_via_waterbend: bool,
    /// CR 701.59 — true if this spell's "collect evidence N" additional cost was
    /// paid at cast time. Read by `Predicate::SpellCollectedEvidence` so
    /// "if evidence was collected" branches (Behind the Mask, Analyze the
    /// Pollen) can fork at resolution. Cleared off the stack.
    pub cast_collected_evidence: bool,
    /// True if this card was cast from exile on its current trip through the
    /// stack (suspend/foretell/plot/impulse free or alt-cost casts). Powers
    /// "whenever you cast a spell from exile" payoffs (Nassari, Dean of
    /// Expression). Cleared when the card leaves the stack.
    pub cast_from_exile: bool,
    /// True if this card was cast from its owner's library on its current trip
    /// through the stack (a play-from-top-of-library grant). Powers
    /// "whenever you cast a spell from your library" payoffs (Melek, Izzet
    /// Paragon). Cleared when the card leaves the stack.
    pub cast_from_library: bool,
    /// True if this card was cast from a graveyard on its current trip
    /// through the stack (flashback, escape, retrace, a graveyard-cast grant).
    /// Kept on the permanent it becomes, like `cast_from_hand`. River
    /// Kelpie's "whenever a player casts a spell from a graveyard".
    pub cast_from_graveyard: bool,
    /// CR 903.8 — cast from the command zone on its current trip through the
    /// stack; kept on the permanent, like `cast_from_hand`.
    pub cast_from_command: bool,
    /// One-shot permission to cast this MDFC's back face from the graveyard:
    /// set by `Effect::GrantCastBackFromGraveyard` while the card is there,
    /// cleared by `cast_spell_back_face` when it hops the card to hand to cast
    /// it. ⚠ No card grants it — the printed shape is Disturb, a keyword. Serde
    /// goes through the wire-mirror struct, like `cast_via_flashback`.
    pub may_cast_back_from_graveyard: bool,
    /// "As [this] enters, choose a creature type." Cavern of Souls. The
    /// chosen type narrows which creature spells the controller can cast as
    /// uncounterable through this permanent. `None` until the ETB choice
    /// resolves — `caster_grants_uncounterable` treats `None` as
    /// "unrestricted" (legacy behaviour, used by tests that hand-craft a
    /// Cavern via `add_card_to_battlefield` without firing its ETB).
    pub chosen_creature_type: Option<CreatureType>,
    /// "As [this] enters, choose a basic land type." Realmwright. Read by
    /// `StaticEffect::LandsYouControlAreChosenType` to add that type to the
    /// controller's lands. `None` until the ETB choice resolves.
    pub chosen_land_type: Option<LandType>,
    /// The second type of a pair chosen as this entered (Illusionary Terrain).
    pub second_land_type: Option<LandType>,
    /// A number chosen as this permanent entered (Sanctum Prelate — "choose a
    /// number"). Read by `noncreature_spell_cast_locked` for the chosen-MV lock.
    pub chosen_number: Option<u32>,
    /// CR 614 — the `enter_modes` index chosen as this permanent entered (the
    /// Tarkir Siege cycle). Recorded so a snapshot round-trip re-bakes the same
    /// mode's abilities onto the freshly-resolved definition. `None` for cards
    /// without a persistent mode choice.
    pub chosen_mode: Option<u8>,
    /// A card type chosen as this permanent entered (Serra's Emissary).
    /// Read by the chosen-card-type protection static.
    pub chosen_card_type: Option<CardType>,
    /// CR 702.29 — set once this permanent's echo cost has been paid (or on
    /// a permanent without echo). `false` on battlefield entry; `process_echo`
    /// checks unpaid echoes at the controller's upkeep.
    pub echo_paid: bool,
    /// CR 800.4a — who controlled this permanent before a control-changing
    /// effect first took it (`change_control`); `None` while its controller is
    /// the one it entered under. Reset on each battlefield entry.
    pub pre_effect_controller: Option<u8>,
    /// CR 702.62a — this exiled card gained suspend from an effect (the card
    /// "Suspend"): `process_suspend` ticks it even though its definition
    /// carries no `Keyword::Suspend`.
    pub granted_suspend: bool,
    /// This permanent is phased out "until [source] leaves the battlefield"
    /// (Out of Time): `do_phasing` skips it, and it phases in when the
    /// source leaves.
    pub phased_out_by: Option<CardId>,
    /// CR 502.1 — "during your next untap step, as you untap your permanents,
    /// return this to its owner's hand" (Undiscovered Paradise). Cleared when
    /// `do_untap` acts on it.
    pub bounce_at_next_untap: bool,
    /// Bitmask of name choices already taken from this permanent's
    /// choose-a-name ability (Garth One-Eye — each name once per game).
    pub name_choices_used: u32,
    /// Another permanent chosen and remembered as this one entered (Dauntless
    /// Bodyguard — "As this enters, choose another creature you control").
    /// `Selector::ChosenPermanentOfSource` resolves to it. `None` until the
    /// ETB choice resolves (or if no legal choice existed).
    pub chosen_permanent: Option<CardId>,
    /// The first permanent tapped to pay this spell's `TapPermanents`
    /// additional cost (CR 601.2h), stamped by the cast path. Read by
    /// `Selector::CostTappedPermanentOfSource` (Swallow
    /// Whole).
    pub cost_tapped: Option<CardId>,
    /// A player chosen and remembered by this permanent
    /// (`Effect::RememberPlayerOnSource`). `PlayerRef::ChosenPlayerOfSource`
    /// resolves to it — "that player" on a later trigger (Soul Scourge).
    pub chosen_player: Option<usize>,
    /// A number this permanent remembered (`Effect::LoseAllButLifeRemembered`
    /// stamps the life lost). `Value::RememberedAmountOfSource` reads it —
    /// "gain life equal to the life you lost" (Soulgorger Orgg).
    pub remembered_amount: Option<i32>,
    /// CR 704.5h: true if this creature has been dealt damage by a source
    /// with deathtouch since the last time SBAs were checked. Causes
    /// destruction regardless of damage amount vs toughness.
    pub dealt_deathtouch_damage: bool,
    /// CR 120.x — true if this permanent has been dealt damage this turn
    /// (any source, combat or not, including wither/-1/-1 damage). Reset at
    /// cleanup. Powers "target creature that was dealt damage this turn"
    /// (Initiate of Blood // Goka).
    pub dealt_damage_this_turn: bool,
    /// Its noncombat half (Grisly Sigil).
    pub dealt_noncombat_damage_this_turn: bool,
    /// This permanent has dealt damage since it entered (Ratonhnhaké꞉ton's
    /// "hasn't dealt damage yet"). Written only for a card that asks
    /// (`CardDefinition::stamps_own_damage`).
    pub has_dealt_damage: bool,
    /// CR 120.x — total damage dealt to this permanent this turn (any source,
    /// combat or not). Unlike `damage`, this survives regeneration and damage
    /// wipes, so "if 4 or more damage was dealt to it this turn" (Rushing-Tide
    /// Zubera) reads correctly. Reset at cleanup.
    pub damage_dealt_to_this_turn: u32,
    /// CR 120.10 — excess damage dealt to this creature this turn: what each
    /// damage event dealt beyond lethal (Overclocked Electromancer). Reset at
    /// cleanup.
    pub excess_damage_this_turn: u32,
    /// Controller of the source that most recently dealt *combat* damage to
    /// this creature. Stamped at the combat-damage chokepoint so a
    /// "whenever this is dealt combat damage" trigger can name the attacking
    /// player (`PlayerRef::CombatDamagerController` — Souls of the Faultless)
    /// after `block_map` has already been torn down. Transient.
    pub combat_damager_controller: Option<usize>,
    /// CR 701.15 — Regeneration shields. Each is a one-shot replacement:
    /// "the next time this permanent would be destroyed this turn, instead
    /// remove a regeneration shield, tap it, remove it from combat, and
    /// heal all marked damage." Transient (cleared every cleanup, like
    /// `granted_keywords_eot`), and like it on the wire: a reloaded turn
    /// keeps its shields.
    pub regeneration_shields: u32,
    /// CR 701.19 — "it can't be regenerated this turn": shields already on
    /// the permanent stop applying and new ones do nothing. Transient, cleared
    /// at cleanup like `regeneration_shields`.
    pub cant_regenerate_this_turn: bool,
    /// "You gain control of that creature if it regenerates this way" (Debt of
    /// Loyalty) — the seat a consumed regeneration shield hands control to.
    /// Transient alongside `regeneration_shields`.
    pub regeneration_control_grant: Option<usize>,
    /// CR 702.83 — Exert. When this creature attacks and is exerted, it
    /// won't untap during its controller's next untap step. Set at attack
    /// time; consumed (and the untap skipped) by `do_untap`.
    /// On the wire with the rest (`card_rest.rs`).
    pub skip_next_untap: bool,
    /// CR 701.43a — whose untap step `skip_next_untap` names when it is "your
    /// next untap step" (an exert, Reveka): under another player's control the
    /// permanent untaps in theirs. `None`: its controller's, whoever that is.
    pub untap_skip_seat: Option<u8>,
    /// Untap steps it also skips after that one (Telekinesis's "next two").
    pub untap_skips_after_next: u8,
    /// Entrancing Lyre — this permanent doesn't untap during its controller's
    /// untap step for as long as the linked source permanent stays tapped (and
    /// on the battlefield). Cleared once the source untaps or leaves.
    pub untap_locked_by: Option<CardId>,
    /// Shipbreaker Kraken — this permanent doesn't untap for as long as the
    /// linked source permanent remains on the battlefield (regardless of the
    /// source's tapped state). Released once the source leaves.
    pub untap_locked_while_present: Option<CardId>,
    /// "…for as long as you control [the source]" (Shipbreaker Kraken, Merchant
    /// Raiders): the seat whose control of that source the lock also needs.
    /// `None` is Somnophore's "for as long as it remains on the battlefield".
    pub untap_lock_controller: Option<u8>,
    /// Wall of Dust — "that creature can't attack during its controller's
    /// next turn". `Pending` is set when the ban lands; it promotes to
    /// `Active` at the bearer's controller's untap step and clears at that
    /// turn's cleanup.
    pub attack_ban: AttackBan,
    /// Damage marked on this permanent this turn, tallied per damaging source
    /// *instance* — "unless lethal damage dealt by a single source is marked
    /// on it" (Ogre Enforcer). Reset at cleanup.
    pub damage_by_source_this_turn: crate::copyvec::CopyVec<[(CardId, u32); 2]>,
    /// CR 702.39 — Provoke: the attacker this creature must block this
    /// combat if able. Set when an attacker provokes it (untap + force
    /// block); cleared at end of combat. Transient.
    pub must_block: Option<CardId>,
    /// The permanent whose ability created this token — "tokens created with
    /// this enchantment" (Saproling Burst). `None` for cards and for tokens
    /// minted outside a permanent's ability.
    pub created_by: Option<CardId>,
    /// "Until end of turn, this loses 'Prevent all damage that would be dealt
    /// to this'" (the Glittering Lion / Lynx escape hatch). Consulted by
    /// `permanent_prevents_all_damage_to_self`; cleared at cleanup.
    pub damage_prevention_off_eot: bool,
    /// CR 721-style "exiled with [a permanent]": a permanent tag stamped on a
    /// card in exile that some source put there and keeps caring about (e.g.
    /// Keen-Eyed Curator's "card types among cards exiled with this
    /// creature"). Unlike `exiled_by`, the card never returns — this is a
    /// pure association used by counting effects. `None` for ordinary exile.
    pub exiled_with: Option<CardId>,
    /// CR 702.99 — Cipher. While this card is exiled "encoded on" a creature,
    /// `encoded_on` holds that creature's id. Whenever the encoded creature
    /// deals combat damage to a player, the controller may cast a free copy of
    /// this card. `None` for ordinary exile.
    pub encoded_on: Option<CardId>,
    /// A color chosen as this permanent entered (CR 614/107.4 — Coldsteel
    /// Heart, choose-a-color mana rocks). Read by `ManaPayload::
    /// ChosenColorOfSource` so a `{T}: Add the chosen color` ability taps for
    /// it. `None` until an `Effect::ChooseColorForSelf` stamps it.
    pub chosen_color: Option<crate::mana::Color>,
    /// CR 701.37 — true once this permanent has become monstrous. Persistent
    /// (never cleared); gates the once-only `Effect::Monstrosity` counter add
    /// and any "as long as ~ is monstrous" state. Round-trips through
    /// `CardInstanceWire` with `#[serde(default)]`.
    pub monstrous: bool,
    /// CR 702.158b — this permanent's sector designation, assigned by the
    /// space-sculptor state-based action (CR 704.5u).
    pub sector: Option<Sector>,
    /// The sprocket (1-3) this Contraption is on; 0 for everything else.
    pub sprocket: u8,
    /// Half of two creature cards made one (Monster Mash-Up): both show (`CardDefinition::mashed_with`).
    pub mashed: bool,
    /// CR 702.112 — true once this creature has become renowned. Persistent;
    /// gates the once-only Renown counter add.
    pub renowned: bool,
    /// CR 701.64b — true once this permanent has become harnessed; its ∞
    /// abilities (CR 702.186b) work while it is. Lasts until it leaves the
    /// battlefield and is not a copiable value.
    pub harnessed: bool,
    /// CR 701.60 — true while this creature is suspected. A suspected
    /// creature has menace and can't block (injected as computed keywords).
    /// Persistent until it leaves the battlefield. Round-trips through
    /// `CardInstanceWire` with a `#[serde(default)]`.
    pub suspected: bool,
    /// CR 716 — true while this card is on the stack as its adventure
    /// (instant/sorcery) half. The resolver runs `definition.adventure`'s
    /// effect instead of the creature body and exiles the card (setting
    /// `on_adventure`) instead of sending it to the graveyard.
    pub adventuring: bool,
    /// CR 716 — true while this card sits in exile after going on an
    /// adventure, available to be cast as its creature half from exile
    /// (`GameAction::CastAdventureCreature`). Cleared once the creature is
    /// cast (or the card otherwise changes zones).
    pub on_adventure: bool,
    /// CR 702.183 — true while this card is on the stack as its Omen
    /// (instant/sorcery) half. The resolver runs `definition.omen`'s effect
    /// instead of the creature body and, on resolution or counter, shuffles the
    /// card into its owner's library instead of the graveyard.
    pub omen_casting: bool,
    /// CR 702.160 — true when this card was cast for its Prototype cost, so it
    /// entered with the prototype's mana cost, color, and size. The live
    /// `definition` already carries the applied values; this flag lets a
    /// snapshot round-trip re-apply them (`with_prototype_applied`).
    pub cast_as_prototype: bool,
    /// CR 702.171 — true while this permanent is saddled (a marker set by a
    /// Saddle activation, until end of turn). Read by `Predicate::SourceSaddled`
    /// to gate "whenever this attacks while saddled" triggers. Cleared by
    /// `clear_end_of_turn_effects`.
    pub saddled: bool,
    /// CR 709 — which half of a split card this spell is being cast as while
    /// on the stack: `None`/`0` = left (default cast path), `1` = right
    /// (`CastSplitRight`), `2` = fused (`CastSplitFused`). Drives effect
    /// selection in `continue_spell_resolution`. Cleared off the stack.
    pub split_cast: Option<u8>,
    /// CR 603.4 — the turn number on which this permanent last entered the
    /// battlefield. `Some(t)` lets "creatures that entered this turn" filters
    /// (`SelectionRequirement::EnteredThisTurn` — Shaile, Dean of Radiance)
    /// compare against `GameState.turn_number`. `None` for objects that never
    /// entered through the battlefield-entry path (hand/library/stack cards).
    pub entered_turn: Option<u32>,
    /// CR 613.7a/d — this object's timestamp, drawn from the same counter as
    /// resolved-effect timestamps when it entered the battlefield, and
    /// re-stamped on attach (613.7e), face up/down (613.7f), and transform
    /// (613.7g). Static-ability continuous effects order by it. 0 = never
    /// stamped (the layer walk falls back to `id` order).
    pub battlefield_timestamp: u64,
    /// CR 701.35 — Detain. `Some(detainer)` while this permanent is detained:
    /// it can't attack or block and its activated abilities can't be activated
    /// until the detaining player's next turn (cleared at the start of that
    /// player's turn). `None` for the common undetained case. Round-trips with
    /// `#[serde(default)]`.
    pub detained_by: Option<usize>,
    /// CR 702.150 — life paid to Phyrexian pips while casting a Compleated
    /// planeswalker. Consumed (and cleared) when it enters, dropping the
    /// starting loyalty by this amount. 0 otherwise.
    pub compleated_life_paid: u32,
    /// Set on a mutate spell on the stack: `(host id, on_top)`. On resolution
    /// the spell merges onto the host instead of entering as a new creature.
    pub mutate_onto: Option<(CardId, bool)>,
    /// CR 310.6 — the protector of a Battle: the opponent its controller chose
    /// as it entered. That player is the defending player for attacks aimed at
    /// the battle (CR 508.4) and its creatures block them. `None` for
    /// non-battles. Round-trips via `CardInstanceWire` with `#[serde(default)]`.
    pub protected_by: Option<usize>,
    /// Riders `Effect::CopySpellWithRiders` stamps on a permanent-spell copy
    /// (Choreographed Sparks: "the copy gains haste and 'At the beginning of
    /// the end step, sacrifice this token.'"). Applied as it resolves onto the
    /// battlefield: `.0` grants haste until end of turn, `.1` schedules a
    /// next-end-step sacrifice. Round-trips via `CardInstanceWire` with
    /// `#[serde(default)]`.
    pub resolve_riders: Option<(bool, bool)>,
}

/// Field access on the cold group reads like a `CardData` field.
impl CardData {
    /// [`CardDefinition::printed_color_set`] for this object, memoized.
    ///
    /// The `debug_assert!` is the audit: it costs nothing in any release
    /// profile and makes the whole suite — and any `-C debug-assertions=yes`
    /// ladder run — a check that no write path reaches a card without
    /// clearing the memo.
    #[inline]
    pub fn printed_color_set(&self) -> crate::mana::ColorSet {
        if let Some(cs) = self.definition.memo.get() {
            crate::memo_audit_eq!(
                cs,
                self.definition.printed_color_set(),
                "printed-colour memo is stale: a definition rewrite did not clear it",
            );
            return cs;
        }
        let cs = self.definition.printed_color_set();
        self.definition.memo.set(cs);
        cs
    }

    /// [`CardDefinition::sba_scan_bits`] for this object, memoized on the
    /// same word and audited by the same `debug_assert!`.
    #[inline]
    pub fn sba_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_sba() {
            crate::memo_audit_eq!(
                bits,
                self.definition.sba_scan_bits(),
                "SBA scan memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.sba_scan_bits();
        self.definition.memo.set_sba(bits);
        bits
    }

    /// The one way to get `&mut` at the definition, and the only place
    /// besides [`Self::set_definition`] that clears the memo. Reach it
    /// through [`Self::definition_make_mut`] for an in-place rewrite; this
    /// form is for a caller that swaps the `Arc` itself. See [`Definition`].
    #[inline]
    pub fn definition_mut(&mut self) -> &mut Arc<CardDefinition> {
        self.definition.memo.clear();
        bump_definition_epoch();
        &mut self.definition.def
    }

    /// `Arc::make_mut(self.definition_mut())` in its own frame. The
    /// definition is shared with the catalog's `Arc` on most cards, so
    /// `make_mut` clones its 8 KB — and inlined into `run_effect` that clone
    /// was an unnamed 8 KB slot of a 97 KB frame, twice (PERF "run_effect's
    /// frame"). Never inline.
    #[inline(never)]
    pub fn definition_make_mut(&mut self) -> &mut CardDefinition {
        Arc::make_mut(self.definition_mut())
    }

    /// Replace the definition wholesale (face swap, copy effect, revert),
    /// clearing the memo. See [`Definition`].
    #[inline]
    pub fn set_definition(&mut self, def: Arc<CardDefinition>) {
        // CR 123.5 / 123.6c — whatever it becomes, its stickers go on over it.
        let def = if def.unstickered.is_some() || self.has_stickers() { self.restickered(def) } else { def };
        self.swap_definition(def);
    }

    fn swap_definition(&mut self, def: Arc<CardDefinition>) {
        self.definition.memo.clear();
        bump_definition_epoch();
        self.definition.def = def;
        if self.pre_grant_definition.is_some() {
            self.pre_grant_definition = None;
        }
    }

    /// Whether any sticker shapes this object: its own, or one it borrows.
    #[inline]
    pub fn has_stickers(&self) -> bool {
        self.cold_any(|k| !k.stickers.is_empty() || !k.borrowed_stickers.is_empty())
    }

    /// CR 123.4 — it has a sticker of one of `kinds` on it.
    pub fn has_sticker_of(&self, kinds: crate::sticker::StickerKinds) -> bool {
        self.cold_any(|k| k.stickers.iter().any(|(id, _)| kinds.meets(crate::sticker::sticker_kind(*id))))
    }

    #[inline(never)]
    fn restickered(&self, def: Arc<CardDefinition>) -> Arc<CardDefinition> {
        let printed = (self.stickers.len() + self.borrowed_stickers.len()) as u8;
        // The current definition with something else written into it (an Aura
        // subtype) has its stickers on already; a stashed face may lack some.
        if printed > 0 && def.unstickered.as_ref().is_some_and(|(_, n)| *n == printed) {
            return def;
        }
        let base = def.copiable();
        if printed == 0 {
            return base;
        }
        crate::sticker::stickered(base, &self.stickers, &self.borrowed_stickers)
    }

    /// CR 123.3 — put `sticker` on this object; a name sticker goes after `pos`
    /// words of its name (CR 123.6b). What else was written into the
    /// definition stays.
    pub fn put_sticker(&mut self, sticker: crate::sticker::StickerId, pos: u8) {
        self.stickers.push((sticker, pos));
        self.print_stickers(&[sticker]);
    }

    /// Have the abilities of `stickers`, ability stickers on something else,
    /// in place of those borrowed before.
    pub fn borrow_stickers(&mut self, stickers: Vec<crate::sticker::StickerId>) {
        let before = std::mem::take(&mut self.borrowed_stickers);
        if let Some(more) = stickers.strip_prefix(&before[..]) {
            let more = more.to_vec();
            self.borrowed_stickers = stickers;
            self.print_stickers(&more);
            return;
        }
        // An ability can't be taken back out of a definition: start over.
        let base = self.copiable_definition();
        self.borrowed_stickers = stickers;
        self.set_definition(base);
    }

    /// Write `new`, the last of the stickers on this object, into its
    /// definition and into the one kept under a baked grant.
    fn print_stickers(&mut self, new: &[crate::sticker::StickerId]) {
        use crate::sticker::{StickerKinds, print_sticker, sticker_kind, stickered_name};
        let printed = (self.stickers.len() + self.borrowed_stickers.len()) as u8;
        let names: Vec<_> =
            self.stickers.iter().copied().filter(|(id, _)| sticker_kind(*id) == StickerKinds::NAME).collect();
        let base = self.copiable_definition();
        let write = |def: &CardDefinition| {
            let mut def = def.clone();
            if new.iter().any(|id| sticker_kind(*id) == StickerKinds::NAME) {
                def.name = crate::static_str_serde::intern(stickered_name(base.name, &names));
            }
            new.iter().for_each(|id| print_sticker(&mut def, *id));
            def.unstickered = Some((Arc::clone(&base), printed));
            Arc::new(def)
        };
        let under = self.pre_grant_definition.as_ref().map(|d| write(d));
        let def = write(&self.definition);
        self.swap_definition(def);
        if under.is_some() {
            self.pre_grant_definition = under;
        }
    }

    /// This object's copiable values — its definition without its stickers,
    /// and without what [`Self::bake_grant`] wrote into it: a granted ability
    /// is an effect, not a copiable value (CR 707.2).
    pub fn copiable_definition(&self) -> Arc<CardDefinition> {
        // CR 710.3 — flipped is a status: what is copied is the top half.
        match self.unflipped_def.as_ref().filter(|_| self.flipped) {
            Some(top) => top.copiable(),
            // CR 719.3c — so is solved: a copy of a solved Case isn't.
            None if self.case_solved => Arc::new(self.own_definition().case_definition_unsolved()),
            None => self.own_definition(),
        }
    }

    /// [`Self::copiable_definition`] with the face it shows, for what gives it back later.
    pub fn own_definition(&self) -> Arc<CardDefinition> {
        self.pre_grant_definition.as_ref().unwrap_or(&self.definition.arc()).copiable()
    }

    /// CR 707.8a — a token copying a transformed permanent has both faces, and
    /// `front` is the one it isn't showing.
    pub fn copy_shows_back(&mut self, front: Arc<CardDefinition>) {
        self.front_face = Some(front);
        self.transformed = true;
    }

    /// [`Self::definition_make_mut`] for a grant that lasts as long as this
    /// permanent does: the first bake stashes the pre-grant definition for
    /// [`Self::revert_baked_grants`] (CR 400.7).
    pub fn bake_grant(&mut self) -> &mut CardDefinition {
        if self.pre_grant_definition.is_none() {
            self.pre_grant_definition = Some(self.definition.arc());
        }
        self.definition_make_mut()
    }

    /// `def` written into the copiable values of a token, which has no others; onto a card for as long as it is in play (CR 400.7).
    pub fn amend_definition(&mut self, def: CardDefinition) {
        if self.is_token {
            self.set_definition(Arc::new(def));
        } else {
            *self.bake_grant() = def;
        }
    }

    /// Take `face` as the definition under the abilities the permanent gained
    /// (CR 708.8, Arena's specialize): effects on the object, so they stay as
    /// its face changes.
    pub fn set_face_under_grants(&mut self, face: Arc<CardDefinition>) {
        let Some(under) = self.pre_grant_definition.take() else {
            self.set_definition(face);
            return;
        };
        fn gained<T: Clone>(now: &[T], under: &[T]) -> Vec<T> {
            now.get(under.len()..).unwrap_or_default().to_vec()
        }
        let had = self.definition.arc();
        let triggered = gained(&had.triggered_abilities, &under.triggered_abilities);
        let activated = gained(&had.activated_abilities, &under.activated_abilities);
        let statics = gained(&had.static_abilities, &under.static_abilities);
        self.set_definition(face);
        let def = self.bake_grant();
        def.triggered_abilities.extend(triggered);
        def.activated_abilities.extend(activated);
        def.static_abilities.extend(statics);
    }

    /// CR 613.1f — a card in a graveyard loses its abilities: what it can do
    /// from there, and what it would do on its way out of it. The spell a
    /// nonpermanent card makes (`effect`) stays: it is not one it has here.
    pub fn mute(&mut self) {
        if self.cold_any(|k| k.muted) {
            return;
        }
        self.muted = true;
        let def = self.bake_grant();
        def.keywords = Default::default();
        def.static_abilities.clear();
        def.triggered_abilities.clear();
        def.activated_abilities.clear();
        def.dynamic_pt = None;
        def.counts_as_named_in_graveyard = None;
        def.mutate_from_graveyard = false;
        if def.alternative_cost.as_ref().is_some_and(|a| a.from_graveyard || a.also_from_graveyard) {
            def.alternative_cost = None;
        }
        if let Some(split) = def.split.as_mut().filter(|s| s.aftermath) {
            split.aftermath = false;
        }
    }

    /// Every way out of a graveyard gives a [`Self::mute`]d card itself back.
    #[inline]
    pub fn unmute(&mut self) {
        if self.cold_any(|k| k.muted) {
            self.muted = false;
            self.revert_baked_grants();
        }
    }

    /// CR 400.7 — the object that left the battlefield is gone, and with it
    /// every grant [`Self::bake_grant`] wrote into its definition.
    pub fn revert_baked_grants(&mut self) {
        if self.cold_any(|k| !k.borrowed_stickers.is_empty()) {
            self.borrow_stickers(Vec::new());
        }
        if self.pre_grant_definition.is_none() {
            return;
        }
        if let Some(def) = self.pre_grant_definition.take() {
            self.set_definition(def);
        }
    }

    /// [`CardDefinition::gather_scan_bits`] for this object, memoized on the
    /// memo's second word and audited by the same `debug_assert!`.
    #[inline]
    pub fn gather_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_gather() {
            crate::memo_audit_eq!(
                bits,
                self.definition.gather_scan_bits(),
                "gather scan memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.gather_scan_bits();
        self.definition.memo.set_gather(bits);
        bits
    }

    /// [`CardDefinition::grant_scan_bits`] for this object, memoized on the
    /// same word and audited by the same `debug_assert!`.
    #[inline]
    pub fn grant_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_grant() {
            crate::memo_audit_eq!(
                bits,
                self.definition.grant_scan_bits(),
                "keyword-grant memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.grant_scan_bits();
        self.definition.memo.set_grant(bits);
        bits
    }

    /// [`CardDefinition::type_scan_bits`] for this object, memoized on the
    /// same word and audited by the same `debug_assert!`.
    #[inline]
    pub fn type_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_type() {
            crate::memo_audit_eq!(
                bits,
                self.definition.type_scan_bits(),
                "card-type-change memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.type_scan_bits();
        self.definition.memo.set_type(bits);
        bits
    }

    /// [`CardDefinition::layer4_scan_bits`] for this object, memoized on the
    /// same word and audited by the same `debug_assert!`.
    #[inline]
    pub fn layer4_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_layer4() {
            crate::memo_audit_eq!(
                bits,
                self.definition.layer4_scan_bits(),
                "layer-4 type-change memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.layer4_scan_bits();
        self.definition.memo.set_layer4(bits);
        bits
    }

    /// The encoder's vocabulary index for this object, memoized on the same
    /// word — the one slot whose meaning lives outside this crate.
    /// `server::encode::Vocab::index_of` is a hash lookup on the name, asked
    /// per encoded object and per library card. The vocabulary is frozen
    /// (`VOCAB_SNAPSHOT`, one constructor), so it memoizes like the bit
    /// families above. `compute` is the caller's lookup; the `debug_assert!`
    /// re-runs it on every hit, so the suite audits both the invalidation and
    /// the one-vocabulary claim.
    #[inline]
    pub fn vocab_index(&self, compute: impl Fn(&CardDefinition) -> u16) -> u16 {
        if let Some(i) = self.definition.memo.get_vocab() {
            crate::memo_audit_eq!(
                i,
                compute(&self.definition),
                "vocab-index memo is stale: a definition rewrite did not clear it, \
                 or a second vocabulary is in play",
            );
            return i;
        }
        let i = compute(&self.definition);
        self.definition.memo.set_vocab(i);
        i
    }

    /// The printed mana value of this object's definition, memoized on the
    /// second word (PERF `(-348)`): `ManaCost::cmc` walks the symbol `Vec`, and
    /// the affordability, valuation and scoring paths ask it constantly. A pure
    /// function of the definition, so it memoizes like the bit families above.
    ///
    /// ⚠ Seven bits: a cost over 127 isn't memoized and recomputes every time,
    /// as `mana_summary`'s unpackable case does. No printed cost comes near; a
    /// synthesized one could.
    #[inline]
    pub fn printed_cmc(&self) -> u32 {
        if let Some(mv) = self.definition.memo.get_cmc() {
            crate::memo_audit_eq!(
                mv,
                self.definition.cost.cmc(),
                "printed-cmc memo is stale: a definition rewrite did not clear it",
            );
            return mv;
        }
        let mv = self.definition.cost.cmc();
        if mv <= 127 {
            self.definition.memo.set_cmc(mv);
        }
        mv
    }

    /// [`CardDefinition::dispatch_scan_bits`] for this object, memoized on the
    /// same word and audited by the same `debug_assert!`.
    #[inline]
    pub fn dispatch_scan_bits(&self) -> u64 {
        if let Some(bits) = self.definition.memo.get_dispatch() {
            crate::memo_audit_eq!(
                bits,
                self.definition.dispatch_scan_bits(),
                "dispatch scan memo is stale: a definition rewrite did not clear it",
            );
            return bits;
        }
        let bits = self.definition.dispatch_scan_bits();
        self.definition.memo.set_dispatch(bits);
        bits
    }

    /// The auto-tapper's printed mana summary for this object, memoized on
    /// the fourth word — `compute` packs it (bit 63 is the memo's), and
    /// `None` from it means "not packable, do not memoize" (an ability
    /// index past 63). Pure in the definition by the caller's contract:
    /// the engine asks only when nothing in scope can grant, strip or
    /// retype, which is what makes the printed answer the live one.
    #[inline]
    pub fn mana_summary(&self, compute: impl Fn(&CardDefinition) -> Option<u64>) -> Option<u64> {
        if let Some(w) = self.definition.memo.get_mana() {
            crate::memo_audit_eq!(
                Some(w),
                compute(&self.definition),
                "mana-summary memo is stale: a definition rewrite did not clear it",
            );
            return Some(w);
        }
        let w = compute(&self.definition)?;
        debug_assert_eq!(w & CardMemo::MANA_VALID, 0, "mana summary packs into bit 63");
        self.definition.memo.set_mana(w);
        Some(w)
    }

    /// The net encoder's printed half for this object, memoized on the
    /// fifth word — `compute` packs it (bit 63 is the memo's). Pure in the
    /// definition: cost, printed types and subtypes, nothing an instance
    /// field can move. PERF `(-269)`.
    #[inline]
    pub fn printed_encoding(&self, compute: impl Fn(&CardDefinition) -> u64) -> u64 {
        if let Some(w) = self.definition.memo.get_enc() {
            crate::memo_audit_eq!(
                w,
                compute(&self.definition),
                "printed-encoding memo is stale: a definition rewrite did not clear it",
            );
            return w;
        }
        let w = compute(&self.definition);
        debug_assert_eq!(w & CardMemo::ENC_VALID, 0, "printed encoding packs into bit 63");
        self.definition.memo.set_enc(w);
        w
    }

    /// [`CardDefinition::trigger_kind_fold`] for this object, memoized on the
    /// third word. The valid flag rides along in bit 63, which only ever
    /// makes the gate *keep* a card.
    #[inline]
    pub fn trigger_kind_fold(&self) -> u64 {
        if let Some(fold) = self.definition.memo.get_kinds() {
            crate::memo_audit_eq!(
                fold & !CardMemo::KINDS_VALID,
                self.definition.trigger_kind_fold() & !CardMemo::KINDS_VALID,
                "trigger-kind memo is stale: a definition rewrite did not clear it",
            );
            return fold;
        }
        let fold = self.definition.trigger_kind_fold();
        self.definition.memo.set_kinds(fold);
        fold | CardMemo::KINDS_VALID
    }

    /// [`CardDefinition::has_self_cost_reduction`] for this object, memoized
    /// beside the gather mask on the second word.
    #[inline]
    pub fn has_self_cost_reduction(&self) -> bool {
        if let Some(v) = self.definition.memo.get_costred() {
            crate::memo_audit_eq!(
                v,
                self.definition.has_self_cost_reduction(),
                "self-cost-reduction memo is stale: a definition rewrite did not clear it",
            );
            return v;
        }
        let v = self.definition.has_self_cost_reduction();
        self.definition.memo.set_costred(v);
        v
    }
}

impl CardData {
    /// Has this object's [`CardCold`] group never been written, i.e. does every
    /// field still hold its `Default`? See
    /// [`cold_written`](Self::cold_written). `true` is authoritative and is the
    /// answer for most permanents most of a game, so a hot reader of a cold
    /// field opens on this instead of chasing the group's pointer.
    ///
    /// ⚠ Every caller carries a recompute-and-compare `debug_assert!` on the
    /// path this opens, as `(-349)`/`(-350)` do — that is what keeps the bit
    /// exact when a later pass adds a route to the group.
    #[inline]
    pub fn cold_pristine(&self) -> bool {
        !self.cold_written
    }

    /// Ask a yes/no question of the [`CardCold`] group; a pristine group
    /// answers `false` without chasing its pointer. The gate every whole-zone
    /// walk over a cold field opens on (PERF `(-354)`): one device instead of a
    /// hand-written gate per site, so the whole class has one audit.
    ///
    /// ⚠ `f` must answer `false` on a `CardCold::default()` (every `is_empty` /
    /// `is_some` / `contains` / `any` form does). The `debug_assert!`
    /// recomputes `f` on the skipped path, so a predicate that doesn't, or a
    /// later route into the group, fails under `-C debug-assertions=yes`
    /// instead of answering stale.
    #[inline]
    pub fn cold_any(&self, f: impl FnOnce(&CardCold) -> bool) -> bool {
        if self.cold_pristine() {
            debug_assert!(
                !f(&self.cold),
                "cold_any: a pristine cold group answered true — the predicate reads a \
                 non-default answer out of `CardCold::default()`, or a write reached the \
                 group without going through `DerefMut`",
            );
            return false;
        }
        f(&self.cold)
    }
}

impl std::ops::Deref for CardData {
    type Target = CardCold;
    #[inline]
    fn deref(&self) -> &CardCold {
        &self.cold
    }
}

/// Writing any cold field unshares the whole group once — see [`CardCold`].
///
/// The group's **only** `&mut` route, which is what lets
/// [`CardData::cold_written`] be exact: `cold` is written nowhere by name
/// outside this file, so every reach lands here.
impl std::ops::DerefMut for CardData {
    #[inline]
    fn deref_mut(&mut self) -> &mut CardCold {
        self.cold_written = true;
        &mut self.cold
    }
}

/// A card object: a copy-on-write handle around [`CardData`]. The engine clones
/// whole zones constantly (the `perform_action` checkpoint, every bot probe);
/// behind the `Arc` a clone is a refcount bump and only a card actually written
/// pays a deep copy. `Deref`/`DerefMut` make it read and write like the plain
/// struct — `card.tapped = true` works, unsharing that one card first.
///
/// `Serialize`/`Deserialize` are manual: `definition` round-trips by card name
/// (`catalog::lookup_by_name`), since serializing the `CardDefinition` with its
/// `&'static str` name would bound `'de: 'static`, and containers like
/// `Box<CardInstance>` in `StackItem` need `Deserialize<'de>` for any `'de`.
///
/// The six combat/untap flags live on the handle, outside the `Arc`: they are
/// what a write reaches on a card it otherwise leaves alone (a `{T}` activation
/// writes only `tapped`), and inside the group each such write deep-copied the
/// whole `CardData` (PERF `(-51)(a)`). On the handle they are bytes in the
/// zone's own vector, already unshared to reach the card. Field lookup finds
/// them before `Deref`, so `card.tapped` reads and writes as before, but `&mut
/// CardData` can't see them — which the compiler checks.
#[derive(Clone)]
pub struct CardInstance {
    data: Arc<CardData>,
    /// CR 301.4 / 302.6 — tapped.
    pub tapped: bool,
    /// CR 302.6 — this creature has not been controlled since its
    /// controller's turn began, so it cannot attack or pay `{T}`.
    pub summoning_sick: bool,
    /// CR 506.3c — attacked this combat (any turn's).
    pub attacked_this_turn: bool,
    /// Attacked during its controller's own turn — the half
    /// `attacked_last_turn` is promoted from at untap.
    pub attacked_own_turn: bool,
    /// How many times it has attacked this turn (CR 508.1 declarations;
    /// Moraug's "+1/+0 for each time it has attacked this turn"). Reset with
    /// `attacked_this_turn`.
    pub times_attacked_this_turn: u8,
    /// The seats it attacked this turn, one bit a seat (CR 506.3c — a
    /// planeswalker or battle attacked isn't its player). Angel of Destiny's
    /// "each player this creature attacked this turn". Reset with
    /// `attacked_this_turn`; rides the handle's padding.
    pub attacked_players: u16,
    /// `attacked_own_turn` as of the previous turn (Kithkin Greatheart's
    /// "attacked during your last turn").
    pub attacked_last_turn: bool,
    /// CR 509.1 — blocked at least one attacker this combat.
    pub blocked_this_turn: bool,
    /// Became tapped this turn, and a second time — "the first time that
    /// creature has become tapped this turn" (Captain America, Living
    /// Legend). Stamped as `PermanentTapped` dispatches; reset each turn.
    pub tapped_this_turn: bool,
    pub tapped_again_this_turn: bool,
    /// Last placed by a library pile, and no other zone has taken it since —
    /// so a library write of it is a reorder, not "put into a library" (Wan
    /// Shi Tong's ruling: scry and surveil don't count). See `CardPile::admit`.
    pub in_library: bool,
    /// This permanent entered the battlefield straight from a library (not via
    /// a cast) — stamped off `in_library` by `Battlefield::push` (Fblthp).
    pub entered_from_library: bool,
    /// Tapped as the current turn began, before its untap step (Rasputin
    /// Dreamweaver's "started the turn untapped"). Rides the handle's padding.
    pub tapped_at_turn_start: bool,
    /// The seats that know this card's identity *in its current hidden zone*
    /// (hand or library), one bit a seat ([`seat_bit`]; [`KNOWN_ALL`] = every
    /// seat). Bookkeeping for the bots' redeals, which keep a card a seat
    /// knows where it is instead of re-dealing it (ML_NOTES "the hidden
    /// distribution model", step 1). Read by nothing in the rules.
    ///
    /// Stamped `KNOWN_ALL` as a card enters a public zone (battlefield,
    /// graveyard), carried through a draw or a move into hand, given the
    /// owner's bit on any library placement (a scry, a put-on-top), the
    /// looker's bit by a hand reveal, and cleared by a library shuffle. Every
    /// route it misses errs toward *less* knowledge (a stale 0), except the
    /// documented ones in `zone.rs`'s `CardPile::admit`. Rides the handle's
    /// padding, with [`hand_evidence`](Self::hand_evidence).
    pub known_to: u8,
    /// What the table has seen this card's owner *not* do while it sat in
    /// their hand — public evidence about a hidden card, tied to the card
    /// (its id is public; its identity is not). [`HELD_NO_LAND`] and the
    /// held-mana level in the low bits ([`HELD_MANA_MASK`]): the most
    /// untapped lands its owner ended one of their own turns with, still
    /// holding it. Written at the owner's cleanup, zeroed whenever the card
    /// enters a hand or a library. Read only by the bots' posterior redeal
    /// (`server::posterior`, step 4 of the hidden-distribution model).
    pub hand_evidence: u8,
}

// PERF `(-377)`: a zone's `Arc<Vec<_>>` box is recycled across unshares.
crate::cow_pool!(CardInstance, 32);

// The knowledge bytes ride the handle's padding: a card handle stays three
// words (zones are vectors of handles, cloned on every probe). In a 32-bit
// browser the words are smaller.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<CardInstance>() == 24);

/// Every seat — [`CardInstance::known_to`] for a card that was public.
pub const KNOWN_ALL: u8 = u8::MAX;

/// One seat's bit in [`CardInstance::known_to`]. Seats past the eighth (the
/// engine seats eight at most) share no bit (`0`): they know nothing, the
/// safe direction.
#[inline]
pub const fn seat_bit(seat: usize) -> u8 {
    if seat < 8 { 1 << seat } else { 0 }
}

/// [`CardInstance::hand_evidence`]: its owner ended one of their turns
/// holding it without having played a land that turn, though they could
/// have — so it is probably not a land.
pub const HELD_NO_LAND: u8 = 0x80;
/// [`CardInstance::hand_evidence`]: the held-mana level's bits.
pub const HELD_MANA_MASK: u8 = 0x7F;

impl std::ops::Deref for CardInstance {
    type Target = CardData;
    #[inline]
    fn deref(&self) -> &CardData {
        &self.data
    }
}

/// The unshare point: every `&mut` reach into a card goes through here, so a
/// shared card is cloned exactly once and then written in place — and so this
/// is also where a memo of anything derived from the card is invalidated.
impl std::ops::DerefMut for CardInstance {
    #[inline]
    fn deref_mut(&mut self) -> &mut CardData {
        // No memo clear here. Every memoized value is a pure function of
        // `definition`, and `definition` cannot be written through this
        // handle — see [`Definition`]. Clearing here was sound and cost
        // 89.5 % of every recompute in the program (PERF `(-91)`).
        crate::cow::make_mut(&mut self.data)
    }
}

impl std::fmt::Debug for CardInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.data, f)
    }
}

impl From<CardData> for CardInstance {
    fn from(data: CardData) -> Self {
        Self {
            data: Arc::new(data),
            tapped: false,
            summoning_sick: false,
            attacked_this_turn: false,
            attacked_own_turn: false,
            times_attacked_this_turn: 0,
            attacked_players: 0,
            attacked_last_turn: false,
            blocked_this_turn: false,
            tapped_this_turn: false,
            tapped_again_this_turn: false,
            in_library: false,
            entered_from_library: false,
            tapped_at_turn_start: false,
            known_to: 0,
            hand_evidence: 0,
        }
    }
}

impl CardInstance {
    /// The instant/sorcery alternate half (Adventure or Omen) this card is
    /// currently on the stack as, if any. While set, the card resolves down the
    /// spell path with the half's card types and effect (CR 716 / CR 702.183).
    pub fn alt_spell_half(&self) -> Option<&Adventure> {
        self.alt_spell_half_of(&self.definition)
    }

    /// [`alt_spell_half`](Self::alt_spell_half)'s pick, resolved against a
    /// definition the caller already holds — so the returned reference is tied
    /// to `def`'s lifetime, not to this `CardInstance`'s. A resolver that owns
    /// the card by value can then clone the `Arc<CardDefinition>` once and
    /// *borrow* the resolving effect instead of deep-copying the tree
    /// (`continue_spell_resolution`). One walker, two lifetimes.
    pub fn alt_spell_half_of<'a>(&self, def: &'a CardDefinition) -> Option<&'a Adventure> {
        if self.adventuring {
            def.adventure.as_deref()
        } else if self.omen_casting {
            def.omen.as_deref()
        } else {
            None
        }
    }

    /// True while this card is on the stack as an instant/sorcery alternate
    /// half (Adventure, Omen or Vengeance) — i.e. it resolves as a noncreature
    /// spell.
    pub fn casting_alt_half(&self) -> bool {
        self.adventuring || self.omen_casting || self.split_cast == Some(1) && self.definition.vengeance().is_some()
    }

    /// This card with its definition rewritten by `f` — a read-only view
    /// (the definition epoch is not bumped; nothing stores it).
    pub fn view_with(&self, f: impl FnOnce(&mut CardDefinition)) -> CardInstance {
        let mut v = (**self.definition).clone();
        f(&mut v);
        let mut card = self.clone();
        card.definition = Definition::new(Arc::new(v));
        card
    }

    /// This permanent's name (CR 709.5: a Room has only its unlocked doors'
    /// names, and none while both are locked).
    pub fn battlefield_name(&self) -> &'static str {
        if self.definition.room.is_none() {
            return self.definition.name;
        }
        match self.unlocked_doors & 3 {
            0 => "",
            1 => self.definition.half_name(0),
            2 => self.definition.half_name(1),
            _ => self.definition.name,
        }
    }

    /// CR 709.5 — a Room on the battlefield has only its unlocked doors' mana
    /// costs and names (neither door unlocked: no mana cost, mana value 0, no
    /// name). `None` for a non-Room. For readers only.
    pub fn room_battlefield_view(&self) -> Option<CardInstance> {
        let r = self.definition.room.as_deref()?;
        let mut cost = ManaCost::default();
        if self.unlocked_doors & 1 != 0 {
            cost.symbols.extend(r.left.cost.symbols.iter().cloned());
        }
        if self.unlocked_doors & 2 != 0 {
            cost.symbols.extend(r.right.cost.symbols.iter().cloned());
        }
        let name = self.battlefield_name();
        Some(self.view_with(|d| {
            d.cost = cost;
            d.name = name;
        }))
    }

    /// True when [`face_view`](Self::face_view) can differ from the card.
    #[inline]
    /// "You may cast this card from exile" (`Keyword::ExileCast`): a
    /// face-up, nonland card in exile its owner may cast for its own cost.
    /// CR 715.3d — on an adventure, waiting for `p`: whoever cast the Adventure spell, which
    /// needn't be the card's owner.
    pub fn adventure_of(&self, p: usize) -> bool {
        self.on_adventure && self.controller == p
    }

    pub fn self_exile_castable(&self) -> bool {
        !self.face_down
            && !self.definition.is_land()
            && self.definition.keywords.contains(&Keyword::ExileCast)
    }

    pub fn has_face_view(&self) -> bool {
        let d = &**self.definition;
        d.split.is_some() || d.room.is_some() || self.adventuring || self.omen_casting || self.bestowed
    }

    /// CR 709.3b / 709.4 / 716.3b — this card with the characteristics it has
    /// in its zone when they aren't the main face's: an Adventure / Omen or a
    /// split half on the stack has only that half's; a split card or Room
    /// anywhere else has both halves combined (cost, colors, mana value,
    /// types); a bestowed spell is an Aura. `None` when the main face is the
    /// answer. For readers only.
    pub fn face_view(&self, on_stack: bool) -> Option<CardInstance> {
        let def = &**self.definition;
        let mut v = def.clone();
        let combine = |v: &mut CardDefinition, cost: &ManaCost, types: &[CardType]| {
            v.cost.symbols.extend(cost.symbols.iter().cloned());
            for t in types {
                if !v.card_types.contains(t) {
                    v.card_types.push(t.clone());
                }
            }
        };
        // CR 702.103b — a bestowed spell is an Aura enchantment spell, not a
        // creature spell, with no creature types: as it is cast and priced, before it is on the stack, too.
        if self.bestowed {
            v.card_types.retain(|t| *t != CardType::Creature);
            if !v.card_types.contains(&CardType::Enchantment) {
                v.card_types.push(CardType::Enchantment);
            }
            v.subtypes.creature_types.clear();
            if !v.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) {
                v.subtypes.enchantment_subtypes.push(EnchantmentSubtype::Aura);
            }
            let mut card = self.clone();
            card.definition = Definition::new(Arc::new(v));
            card.bestowed = false;
            return Some(card);
        }
        match (on_stack, self.alt_spell_half_of(def), def.split.as_deref(), def.room.as_deref()) {
            (true, Some(h), ..) => {
                v.name = h.name;
                v.cost = h.cost.clone();
                v.card_types = h.card_types.clone();
                v.subtypes = Subtypes::default();
                v.supertypes.clear();
                v.keywords.clear();
                v.power = 0;
                v.toughness = 0;
                v.effect = h.effect.clone();
            }
            // CR 709.3b — a split spell has only the cast half's name too.
            (true, None, Some(s), _) => match self.split_cast {
                Some(1) => {
                    v.name = def.half_name(1);
                    v.cost = s.right.cost.clone();
                    v.card_types = s.right.card_types.clone();
                    v.effect = s.right.effect.clone();
                    if def.vengeance().is_some() {
                        v.subtypes = Subtypes::default();
                        v.supertypes.clear();
                        v.keywords.clear();
                        v.power = 0;
                        v.toughness = 0;
                    }
                }
                _ if def.vengeance().is_some() => return None,
                // CR 709.4d — a fused split spell has both halves.
                Some(2) => combine(&mut v, &s.right.cost, &s.right.card_types),
                _ => v.name = def.half_name(0),
            },
            // CR 709.5 — a Room door spell has that door's cost and name.
            (true, None, None, Some(r)) if self.split_cast == Some(1) => {
                v.name = def.half_name(1);
                v.cost = r.right.cost.clone();
            }
            (true, None, None, Some(_)) => v.name = def.half_name(0),
            (false, _, Some(_), _) if def.vengeance().is_some() => return None,
            (false, _, Some(s), _) => combine(&mut v, &s.right.cost, &s.right.card_types),
            (false, _, None, Some(r)) => combine(&mut v, &r.right.cost, &[]),
            _ => return None,
        }
        v.split = None;
        v.room = None;
        v.adventure = None;
        v.omen = None;
        let mut card = self.clone();
        card.definition = Definition::new(Arc::new(v));
        card.adventuring = false;
        card.omen_casting = false;
        card.split_cast = None;
        Some(card)
    }

    pub fn new(id: CardId, definition: impl Into<Arc<CardDefinition>>, owner: usize) -> Self {
        let definition = definition.into();
        // CR 123.1 — a new object has no stickers: one built from a stickered
        // definition (a token copy of a stickered permanent) gets its
        // copiable values.
        let definition = if definition.unstickered.is_some() || definition.unmodified.is_some() {
            definition.copiable()
        } else {
            definition
        };
        let summoning_sick = definition.is_creature();
        let base_loyalty = definition.base_loyalty;
        let is_planeswalker = definition.is_planeswalker();
        let mut counters = CounterBag::default();
        if is_planeswalker && base_loyalty > 0 {
            counters.insert(CounterType::Loyalty, base_loyalty);
        }
        // CR 310.7 — a Battle enters with defense counters equal to its printed
        // defense (re-seeded on reanimate/blink in `move_card_to`).
        if definition.is_battle() && definition.defense > 0 {
            counters.insert(CounterType::Defense, definition.defense);
        }
        let mut inst: CardInstance = CardData {
            id,
            definition: Definition::new(definition),
            owner,
            controller: owner,
            damage: 0,
            power_bonus: 0,
            toughness_bonus: 0,
            perm_power_bonus: 0,
            perm_toughness_bonus: 0,
            counters,
            damaged_by_this_turn: crate::copyvec::CopyVec::new(),
            cast_mana_spent_by_color: crate::copyvec::CopyVec::new(),
            damaged_players_this_game: Default::default(),
            damaged_permanents_this_game: Default::default(),
            damage_by_source_name_this_turn: Default::default(),
            attached_to: None,
            attached_to_player: None,
            soulbond_partner: None,
            kicked: false,
            kick_count: 0,
            squad_count: 0,
            cast_mana_spent: 0,
            cast_x_value: 0,
            cast_discarded_mana_value: None,
            bargained: false,
            bought_back: false,
            entwined: false,
            cast_condition_held: false,
            gift_promised: false,
            bestowed: false,
            face_down: false,
            transformed: false,
            flipped: false,
            unlocked_doors: 0,
            case_solved: false,
            class_level: 0,
            cloaked: false,
            turn_up_by_morph_only: false,
            is_token: false,
            loyalty_uses_this_turn: 0,
            loyalty_twice_this_turn: false,
            evoked: false,
            dashed: false,
            cast_from_suspend: false,
            cast_from_escape: false,
            blitzed: false,
            warped: false,
            cast_converted: false,
            impending_counters: 0,
            cast_from_hand: false,
            cast_bf_slots: 0,
            entered_by_cast: false,
            cast_via_flashback: false,
            feather_exile_return: false,
            plot_on_resolve: false,
            exile_on_resolve_counter: None,
            suspend_on_resolve: 0,
            bottom_on_leave_stack: false,
            exile_with_on_resolve: None,
            cast_with_treasure_mana: false,
            cast_treasure_mana: 0,
            cast_marked_mana: 0,
            cast_artifact_mana: 0,
            cast_desert_mana: 0,
            cast_cave_mana: 0,
            cast_snow_mana: 0,
            cast_snow_colors: 0,
            cast_opponent_picks: 0,
            cast_creature_mana: 0,
            put_onto_battlefield_by: None,
            cast_via_mayhem: false,
            cast_via_madness: false,
            cast_via_waterbend: false,
            cast_collected_evidence: false,
            cast_from_exile: false,
            cast_from_library: false,
            cast_from_graveyard: false,
            cast_from_command: false,
            may_cast_back_from_graveyard: false,
            chosen_creature_type: None,
            chosen_land_type: None,
            second_land_type: None,
            chosen_number: None,
            chosen_mode: None,
            chosen_card_type: None,
            echo_paid: false,
            pre_effect_controller: None,
            granted_suspend: false,
            phased_out_by: None,
            bounce_at_next_untap: false,
            name_choices_used: 0,
            chosen_permanent: None,
            cost_tapped: None,
            chosen_player: None,
            remembered_amount: None,
            dealt_deathtouch_damage: false,
            dealt_damage_this_turn: false,
            dealt_noncombat_damage_this_turn: false,
            has_dealt_damage: false,
            damage_dealt_to_this_turn: 0,
            excess_damage_this_turn: 0,
            combat_damager_controller: None,
            regeneration_shields: 0,
            regeneration_control_grant: None,
            cant_regenerate_this_turn: false,
            skip_next_untap: false,
            untap_skip_seat: None,
            untap_skips_after_next: 0,
            untap_locked_by: None,
            created_by: None,
            damage_prevention_off_eot: false,
            untap_locked_while_present: None,
            untap_lock_controller: None,
            attack_ban: AttackBan::None,
            damage_by_source_this_turn: crate::copyvec::CopyVec::new(),
            must_block: None,
            exiled_with: None,
            encoded_on: None,
            chosen_color: None,
            monstrous: false,
            sector: None,
            sprocket: 0,
            mashed: false,
            renowned: false,
            harnessed: false,
            suspected: false,
            adventuring: false,
            on_adventure: false,
            omen_casting: false,
            cast_as_prototype: false,
            saddled: false,
            split_cast: None,
            entered_turn: None,
            battlefield_timestamp: 0,
            detained_by: None,
            compleated_life_paid: 0,
            mutate_onto: None,
            protected_by: None,
            resolve_riders: None,
            cold: crate::cow::CowBox::default(),
            cold_written: false,
        }
        .into();
        // The one handle flag `new` does not leave at its default: CR 302.6.
        inst.summoning_sick = summoning_sick;
        inst
    }

    pub fn new_token(id: CardId, definition: impl Into<Arc<CardDefinition>>, owner: usize) -> Self {
        let mut instance = Self::new(id, definition, owner);
        instance.is_token = true;
        instance
    }

    /// CR 613.7a — the timestamp this object's static-ability effects order
    /// by. Id-order fallback for objects never stamped (direct test pushes,
    /// pre-stamp snapshots).
    pub fn object_timestamp(&self) -> u64 {
        if self.battlefield_timestamp != 0 {
            self.battlefield_timestamp
        } else {
            self.id.0 as u64
        }
    }

    /// Add to the until-end-of-turn P/T bonus, saturating. Power is unbounded
    /// (Exponential Growth doubles it X times), so a bare `+=` could wrap — a
    /// panic under `overflow-checks` (which the sweep binary runs), a huge
    /// negative power in release. Every pump goes through here or
    /// [`pump_permanent`], so the class can't come back one arm at a time.
    /// Saturating, not clamped: the total stays exact for every value the rules
    /// distinguish, and consumers that scale it (the encoder, the evaluator)
    /// clamp for themselves.
    ///
    /// [`pump_permanent`]: Self::pump_permanent
    pub fn pump(&mut self, power: i32, toughness: i32) {
        self.power_bonus = self.power_bonus.saturating_add(power);
        self.toughness_bonus = self.toughness_bonus.saturating_add(toughness);
    }

    /// [`pump`](Self::pump) for the permanent-duration deltas, which survive
    /// Cleanup and clear only when the permanent changes zone (CR 400.7).
    pub fn pump_permanent(&mut self, power: i32, toughness: i32) {
        self.perm_power_bonus = self.perm_power_bonus.saturating_add(power);
        self.perm_toughness_bonus = self.perm_toughness_bonus.saturating_add(toughness);
    }

    /// One pass over the counter bag rather than a `counter_count` scan per P/T
    /// counter kind; the bag holds one entry per kind, so the sum is the same
    /// (PERF `(-259)`). Saturating for [`pump`](Self::pump)'s reason: a bonus
    /// at `i32::MAX` plus printed power overflows on the read too.
    pub fn power(&self) -> i32 {
        let mut p = self
            .definition
            .base_power()
            .saturating_add(self.power_bonus)
            .saturating_add(self.perm_power_bonus);
        for (ct, n) in self.counters.iter() {
            let n = *n as i32;
            p = p.saturating_add(match ct {
                CounterType::PlusOnePlusOne | CounterType::PlusOnePlusZero | CounterType::PlusOnePlusTwo => n,
                CounterType::MinusOneMinusOne | CounterType::MinusOneMinusZero => -n,
                CounterType::PlusTwoPlusZero | CounterType::PlusTwoPlusTwo => 2 * n,
                CounterType::MinusTwoMinusOne | CounterType::MinusTwoMinusTwo => -2 * n,
                _ => 0,
            });
        }
        p
    }

    pub fn toughness(&self) -> i32 {
        let mut t = self
            .definition
            .base_toughness()
            .saturating_add(self.toughness_bonus)
            .saturating_add(self.perm_toughness_bonus);
        for (ct, n) in self.counters.iter() {
            let n = *n as i32;
            t = t.saturating_add(match ct {
                CounterType::PlusOnePlusOne | CounterType::PlusZeroPlusOne => n,
                CounterType::MinusOneMinusOne | CounterType::MinusZeroMinusOne | CounterType::MinusTwoMinusOne => -n,
                CounterType::MinusZeroMinusTwo | CounterType::MinusTwoMinusTwo => -2 * n,
                CounterType::PlusZeroPlusTwo | CounterType::PlusTwoPlusTwo | CounterType::PlusOnePlusTwo => 2 * n,
                _ => 0,
            });
        }
        t
    }

    pub fn counter_count(&self, ct: CounterType) -> u32 {
        self.counters.get(&ct).copied().unwrap_or(0)
    }

    /// CR 702.62b — has suspend (printed or gained) and a time counter. Only
    /// meaningful for a card in exile; callers walk `GameState::exile`.
    pub fn is_suspended(&self) -> bool {
        !self.counters.is_empty() && self.counter_count(CounterType::Time) > 0 && self.has_suspend()
    }

    /// CR 122.1 — a counter kind is on a permanent or it is not; a stored
    /// count of zero is neither, and readers that ask "does this map have
    /// entries" (CR 700.9 `IsModified`) can't tell the difference. These two
    /// maintain the invariant: no zero-valued entry ever lands in `counters`.
    pub fn add_counters(&mut self, ct: CounterType, n: u32) {
        if n == 0 {
            return;
        }
        self.counters.add(ct, n);
        if ct == CounterType::Exalted {
            let list = &mut self.bake_grant().triggered_abilities;
            (0..n.min(64)).for_each(|_| list.push(crate::effect::shortcut::exalted()));
        }
    }

    /// Remove up to `n` counters of kind `ct`; returns how many came off.
    /// Callers use it as a probe (`remove_counters(Prepared, 1) > 0`), so it
    /// must not materialize an entry for a kind the permanent doesn't have.
    pub fn remove_counters(&mut self, ct: CounterType, n: u32) -> u32 {
        let Some(have) = self.counters.get_mut(&ct) else { return 0 };
        let removed = (*have).min(n);
        *have -= removed;
        if *have == 0 {
            self.counters.remove(&ct);
        }
        if ct == CounterType::Exalted && removed > 0 {
            let exalted = crate::effect::shortcut::exalted();
            let list = &mut self.bake_grant().triggered_abilities;
            for _ in 0..removed.min(64) {
                if let Some(i) = list.iter().rposition(|t| *t == exalted) {
                    list.remove(i);
                }
            }
        }
        removed
    }

    pub fn is_dead(&self) -> bool {
        if !self.definition.is_creature() { return false; }
        if self.has_keyword(&Keyword::Indestructible) { return false; }
        self.damage as i32 >= self.toughness()
    }

    /// Printed keyword, EOT grant or keyword counter (CR 122.1b) qualify; a
    /// removal (EOT or permanent) beats all three.
    ///
    /// Split so the common answer costs no stack frame: if none of the three
    /// positive sources holds the asked tag the answer is `false` whatever the
    /// removals say, and a tag test needs no `Keyword::eq`, so this fast half
    /// gets no callee-saved registers and the prologue moves onto the few calls
    /// that reach [`Self::has_keyword_exact`]. Out of line deliberately, so the
    /// profile row attributes the change.
    ///
    /// ⚠ Don't put `#[inline]` on this without measuring: on the pre-split body
    /// it cost `cube` +0.35 % — LLVM still inlined it nowhere, and the
    /// attribute pushed its callee `KeywordCounters::get` out of line instead.
    pub fn has_keyword(&self, kw: &Keyword) -> bool {
        // ⚠ All four instance sources (the EOT grant, the keyword counters,
        // both removal lists) live in [`CardCold`], so a card that never wrote
        // the group is answered by its printed list alone (PERF `(-350)`).
        // `cold_written` false is authoritative; the recompute-and-compare
        // below is the ratchet.
        if !self.cold_written {
            let printed = self.definition.keywords.has_kw(kw);
            debug_assert_eq!(
                printed,
                self.has_keyword_written(kw),
                "cold_written said pristine and a CardCold keyword source disagrees",
            );
            return printed;
        }
        self.has_keyword_written(kw)
    }

    /// [`Self::has_keyword`]'s general body — the one a card that has written
    /// its cold group takes, and the one the pristine path is audited against.
    fn has_keyword_written(&self, kw: &Keyword) -> bool {
        let want = std::mem::discriminant(kw);
        if !self.definition.keywords.has_kw_tag(want)
            && !self.granted_keywords_eot.has_kw_tag(want)
            && !self.keyword_counters.has_tag(want)
        {
            return false;
        }
        self.has_keyword_exact(kw)
    }

    /// `has_keyword`'s exact half — reached only once a tag matched.
    #[inline(never)]
    fn has_keyword_exact(&self, kw: &Keyword) -> bool {
        if self.removed_keywords_eot.has_kw(kw) || self.removed_keywords.has_kw(kw) {
            return false;
        }
        self.definition.keywords.has_kw(kw)
            || self.granted_keywords_eot.has_kw(kw)
            || self.keyword_counters.get(kw).copied().unwrap_or(0) > 0
    }

    /// One pass over the four keyword sources for [`combat_kw`]'s family. The
    /// bot's attack and block pickers ask eight or nine of these per candidate,
    /// and [`Self::has_keyword`] walks up to three slices per ask (PERF
    /// `(-330)`). Same answer as `has_keyword` for every bit, asserted by
    /// `combat_keywords_agrees_with_has_keyword`.
    pub fn combat_keywords(&self) -> u32 {
        // Four of this body's five passes are over [`CardCold`] members, so a
        // pristine card is the printed pass alone — [`Self::has_keyword`]'s
        // gate, and the pickers ask this once per combat candidate.
        if !self.cold_written {
            let mut m = 0u32;
            for k in self.definition.keywords.iter() {
                m |= combat_kw::bit_of(k);
            }
            debug_assert_eq!(
                m,
                self.combat_keywords_written(),
                "cold_written said pristine and a CardCold keyword source disagrees",
            );
            return m;
        }
        self.combat_keywords_written()
    }

    /// [`Self::combat_keywords`]' general body — see
    /// [`Self::has_keyword_written`].
    fn combat_keywords_written(&self) -> u32 {
        let mut m = 0u32;
        for k in self.definition.keywords.iter() {
            m |= combat_kw::bit_of(k);
        }
        for k in self.granted_keywords_eot.iter() {
            m |= combat_kw::bit_of(k);
        }
        // CR 122.1b — a keyword counter grants its keyword. No zero-valued
        // entry is ever stored — `add`, `remove_up_to` and `insert` all drop
        // an entry that reaches zero — so presence is the whole test.
        for (k, _) in self.keyword_counters.iter() {
            m |= combat_kw::bit_of(k);
        }
        // A removal beats all three positive sources, as in
        // `has_keyword_exact`. Both lists are empty on nearly every
        // permanent, and neither can strip a bit nothing granted.
        if m != 0 {
            for k in self.removed_keywords_eot.iter() {
                m &= !combat_kw::bit_of(k);
            }
            for k in self.removed_keywords.iter() {
                m &= !combat_kw::bit_of(k);
            }
        }
        m
    }

    /// [`Self::has_keyword`]'s value-agnostic sibling: true when any of the
    /// same sources carries a keyword of `sample`'s variant that no removal
    /// strips. `Toxic N` / `Modular N` callers want the variant, and each used
    /// to hand-roll the scan over a subset of the sources, so a granted or
    /// countered valued keyword read as absent. Same prefilter and removal
    /// precedence as `has_keyword`, so the two can't drift.
    pub fn has_keyword_tag(&self, sample: &Keyword) -> bool {
        // [`Self::has_keyword`]'s cold gate, same premise and same ratchet.
        if !self.cold_written {
            let want = std::mem::discriminant(sample);
            let printed = self.definition.keywords.has_kw_tag(want);
            debug_assert_eq!(
                printed,
                self.has_keyword_tag_written(sample),
                "cold_written said pristine and a CardCold keyword source disagrees",
            );
            return printed;
        }
        self.has_keyword_tag_written(sample)
    }

    /// [`Self::has_keyword_tag`]'s general body — see
    /// [`Self::has_keyword_written`].
    fn has_keyword_tag_written(&self, sample: &Keyword) -> bool {
        let want = std::mem::discriminant(sample);
        if !self.definition.keywords.has_kw_tag(want)
            && !self.granted_keywords_eot.has_kw_tag(want)
            && !self.keyword_counters.has_tag(want)
        {
            return false;
        }
        self.has_keyword_tag_exact(want)
    }

    /// `has_keyword_tag`'s exact half — reached only once a tag matched.
    /// A removal is matched by *value*, as in [`Self::has_keyword_exact`], so
    /// stripping `Toxic(1)` does not strip a granted `Toxic(2)`.
    #[inline(never)]
    fn has_keyword_tag_exact(&self, want: std::mem::Discriminant<Keyword>) -> bool {
        let kept = |k: &Keyword| {
            std::mem::discriminant(k) == want
                && !self.removed_keywords_eot.has_kw(k)
                && !self.removed_keywords.has_kw(k)
        };
        self.definition.keywords.iter().any(&kept)
            || self.granted_keywords_eot.iter().any(&kept)
            // CR 122.1b — a keyword counter grants its keyword; no zero-valued
            // entry is ever stored, so presence is the whole test.
            || self.keyword_counters.iter().any(|(k, _)| kept(k))
    }

    /// CR 122.1 — does this object have any counter, in `counters` or
    /// `keyword_counters` (CR 122.1b — a keyword counter is a counter)?
    /// `WithAnyCounter` and `HasNoCounters` are exact complements and must stay
    /// so: three hand-written copies disagreed about the second map, and a
    /// creature with only a keyword counter answered false to both.
    pub fn has_any_counter(&self) -> bool {
        self.counter_kinds().next().is_some()
            || self.keyword_counters.values().any(|&n| n > 0)
    }

    /// True if this permanent has Toxic N for any N, from any of the four
    /// keyword sources (CR 702.180).
    pub fn has_toxic(&self) -> bool {
        self.has_keyword_tag(&Keyword::Toxic(0))
    }

    /// True if this permanent has cumulative upkeep of any cost (CR 702.24).
    pub fn has_cumulative_upkeep(&self) -> bool {
        self.has_keyword_tag(&Keyword::CumulativeUpkeep(CumulativeUpkeepCost::FlipCoin))
    }

    /// True if this permanent has Modular N for any N (CR 702.43), from any
    /// of the four keyword sources.
    pub fn has_modular(&self) -> bool {
        self.has_keyword_tag(&Keyword::Modular(0))
    }

    /// True if this object has protection of any kind (CR 702.16), from any
    /// of the four keyword sources.
    pub fn has_protection(&self) -> bool {
        self.has_keyword_where(Keyword::is_protection)
    }

    /// True if this object has partner or "partner with" (CR 702.124).
    pub fn has_partner(&self) -> bool {
        self.has_keyword_where(Keyword::is_partner)
    }

    /// Any keyword `pred` accepts, from any of the four keyword sources.
    fn has_keyword_where(&self, pred: fn(&Keyword) -> bool) -> bool {
        let kept = |k: &Keyword| pred(k) && !self.removed_keywords_eot.has_kw(k) && !self.removed_keywords.has_kw(k);
        self.definition.keywords.iter().any(&kept)
            || self.granted_keywords_eot.iter().any(&kept)
            || self.keyword_counters.iter().any(|(k, _)| kept(k))
    }

    /// True if this permanent can't be destroyed — either the
    /// Indestructible keyword (printed, granted, or via a keyword counter)
    /// or one or more `CounterType::Indestructible` counters (CR 122.1).
    pub fn is_indestructible(&self) -> bool {
        self.has_keyword(&Keyword::Indestructible)
            || self.counter_count(CounterType::Indestructible) > 0
    }

    /// CR 708 — flip this permanent face down: stash the real definition in
    /// CR 902.5 / 315.5 — this command-zone card's abilities function from
    /// there. A Vanguard avatar, a plane and a scheme always do; a Conspiracy only while it is
    /// face up (CR 315.5b — a face-down conspiracy has no characteristics).
    pub fn command_zone_abilities_active(&self) -> bool {
        self.definition.is_vanguard()
            || self.definition.is_plane()
            || self.definition.is_scheme()
            || (self.definition.is_conspiracy() && !self.face_down)
    }

    /// This plane's statics give every player what they give one
    /// (`StaticEffect::EachPlayerHasThese`).
    pub fn statics_for_each_player(&self) -> bool {
        self.definition.static_abilities.iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::EachPlayerHasThese))
    }

    /// CR 113.6b — whether this card's *static* abilities function from the
    /// command zone: the whole-card cases above, plus a card that prints the
    /// zone on its statics (Eminence).
    pub fn command_zone_statics_active(&self) -> bool {
        self.command_zone_abilities_active() || self.definition.statics_in_command_zone
    }

    /// `face_up_def` and swap `definition` to the vanilla 2/2 face-down
    /// creature. No-op if already face down.
    pub fn turn_face_down(&mut self) {
        if self.face_up_def.is_some() {
            return;
        }
        // CR 702.168 / 701.58 — a Disguise or Cloak permanent is face down
        // with ward {2}.
        let warded = self.cloaked
            || self
                .definition
                .keywords
                .iter()
                .any(|k| matches!(k, Keyword::Disguise(_)));
        if self.turn_up_discount != 0 {
            self.turn_up_discount = 0;
        }
        self.face_up_def = Some(self.pre_grant_definition.clone().unwrap_or_else(|| self.definition.arc()));
        self.set_face_under_grants(Arc::new(if warded {
            facedown_disguise_definition()
        } else {
            facedown_creature_definition()
        }));
        self.face_down = true;
    }

    /// CR 713.8 — a double-faced permanent (either face up, or melded) can't
    /// be turned face down.
    pub fn is_double_faced(&self) -> bool {
        self.definition.back_face.is_some() || self.front_face.is_some() || !self.meld_parts.is_empty()
            || self.mutate_stack.iter().any(|c| c.is_double_faced())
    }

    /// The cards this permanent is made of when it is more than one (CR 712.4 / 730.2):
    /// a melded pair, a mutated pile, or a pile with a melded pair in it.
    pub fn component_cards(&self) -> impl Iterator<Item = &CardInstance> {
        self.meld_parts.iter().chain(self.mutate_stack.iter().flat_map(|c| {
            c.meld_parts.iter().chain(c.meld_parts.is_empty().then_some(c))
        }))
    }

    /// Turn this card face down as a 2/2 of creature type `t`
    /// ([`facedown_typed_definition`]); no-op if already face down.
    pub fn turn_face_down_as_type(&mut self, t: CreatureType) {
        if self.face_up_def.is_some() {
            return;
        }
        self.face_up_def = Some(self.definition.arc());
        self.set_definition(Arc::new(facedown_typed_definition(t)));
        self.face_down = true;
        self.turn_up_by_morph_only = true;
    }

    /// Turn this card face down as Magar's 3/3 ([`facedown_noted_spell_definition`]);
    /// only a morph-family cost could turn it up, and it has none.
    pub fn turn_face_down_as_noted_spell(&mut self) {
        if self.face_up_def.is_some() {
            return;
        }
        self.face_up_def = Some(self.definition.arc());
        self.set_definition(Arc::new(facedown_noted_spell_definition()));
        self.face_down = true;
        self.turn_up_by_morph_only = true;
    }

    /// Turn this card face down as a Forest land (Yedora, Grave Gardener).
    /// No-op if already face down.
    pub fn turn_face_down_as_forest(&mut self) {
        if self.face_up_def.is_some() {
            return;
        }
        self.face_up_def = Some(self.definition.arc());
        self.set_definition(Arc::new(facedown_forest_definition()));
        self.face_down = true;
    }

    /// CR 702.62 — has suspend: printed, or gained (CR 702.62a).
    pub fn has_suspend(&self) -> bool {
        self.granted_suspend || self.definition.keywords.iter().any(|k| matches!(k, Keyword::Suspend(..)))
    }

    /// Turn this card face down as a 5/5 artifact creature
    /// ([`facedown_construct_definition`]); no-op if already face down.
    pub fn turn_face_down_as_construct(&mut self) {
        if self.face_up_def.is_some() {
            return;
        }
        self.face_up_def = Some(self.definition.arc());
        self.set_definition(Arc::new(facedown_construct_definition()));
        self.face_down = true;
        self.turn_up_by_morph_only = true;
    }

    /// Turn this card face down as a 2/2 Cyberman artifact creature
    /// ([`facedown_cyberman_definition`]); no-op if already face down.
    pub fn turn_face_down_as_cyberman(&mut self) {
        if self.face_up_def.is_some() {
            return;
        }
        self.face_up_def = Some(self.definition.arc());
        self.set_definition(Arc::new(facedown_cyberman_definition()));
        self.face_down = true;
        self.turn_up_by_morph_only = true;
    }

    /// CR 701.58 — Cloak this card: turn it face down with a ward-{2} body. It
    /// can later be turned face up for its mana cost if it's a creature card.
    pub fn cloak(&mut self) {
        self.cloaked = true;
        self.turn_face_down();
    }

    /// CR 708.5/708.10 — flip this permanent face up (or restore the real
    /// card as it leaves the battlefield), restoring its real definition.
    /// Returns the real definition's name when a flip actually happened.
    /// CR 709.5c — unlocked-door designations are battlefield-only; clear
    /// them (and restore the printed no-abilities definition) as a Room
    /// permanent leaves the battlefield.
    pub fn reset_room_doors(&mut self) {
        if self.unlocked_doors != 0 && self.definition.room.is_some() {
            self.unlocked_doors = 0;
            let d = self.definition.room_definition_with(0);
            self.set_definition(Arc::new(d));
        }
    }

    /// CR 717.2d — the level every rule reads: a permanent with no level is
    /// treated as level 1 (a Class put onto the battlefield, not cast).
    pub fn level(&self) -> u8 {
        self.class_level.max(1)
    }

    /// CR 717.2 — the Class level is battlefield-only; clear it as a Class
    /// leaves the battlefield so it re-enters at level 1.
    pub fn reset_class_level(&mut self) {
        self.class_level = 0;
    }

    /// MKM — the solved designation is battlefield-only; clear it (and restore
    /// the printed always-on definition) as a Case leaves the battlefield.
    pub fn reset_case(&mut self) {
        if self.case_solved && self.definition.case.is_some() {
            self.case_solved = false;
            let unsolved = Arc::new(self.definition.case_definition_unsolved());
            self.set_definition(unsolved);
        }
    }

    /// MKM — mark this Case solved and rebuild its live definition to switch on
    /// the "Solved —" abilities. Returns false if not a Case or already solved.
    pub fn solve_case(&mut self) -> bool {
        if self.case_solved || self.definition.case.is_none() {
            return false;
        }
        self.case_solved = true;
        let d = self.definition.case_definition_solved();
        self.set_definition(Arc::new(d));
        true
    }

    /// CR 709.5c/f — give this Room permanent an unlocked-door designation
    /// (bit 0 = left, bit 1 = right) and rebuild the live definition to the
    /// union of unlocked doors. Returns false if not a Room or already
    /// unlocked.
    pub fn unlock_room_door(&mut self, right: bool) -> bool {
        if self.definition.room.is_none() {
            return false;
        }
        let bit = if right { 2u8 } else { 1u8 };
        if self.unlocked_doors & bit != 0 {
            return false;
        }
        self.unlocked_doors |= bit;
        let d = self.definition.room_definition_with(self.unlocked_doors);
        self.set_definition(Arc::new(d));
        true
    }

    /// Licid (Stronghold) — stash the creature definition and rewrite the
    /// live one to an Aura enchantment whose only ability is the `end_cost`
    /// detach. Returns false if it is already an Aura or the card carries no
    /// `Effect::LicidAttach` ability.
    pub fn make_licid_aura(&mut self) -> bool {
        use crate::effect::Effect;
        if self.licid_creature_def.is_some() {
            return false;
        }
        // Alone, or the first step of what else it does (Dominating Licid).
        fn end_cost_of(e: &Effect) -> Option<&crate::mana::ManaCost> {
            match e {
                Effect::LicidAttach { end_cost, .. } => Some(end_cost),
                Effect::Seq(steps) => steps.iter().find_map(end_cost_of),
                _ => None,
            }
        }
        let Some(end_cost) =
            self.definition.activated_abilities.iter().find_map(|a| end_cost_of(&a.effect)).cloned()
        else {
            return false;
        };
        let mut def = (**self.definition).clone();
        def.card_types = vec![CardType::Enchantment];
        def.subtypes.creature_types.clear();
        def.subtypes.enchantment_subtypes = vec![EnchantmentSubtype::Aura];
        def.power = 0;
        def.toughness = 0;
        // The attach ability is what's lost; any other printed activation
        // (Nurturing Licid's regenerate) rides along on the Aura.
        def.activated_abilities
            .retain(|a| end_cost_of(&a.effect).is_none());
        def.activated_abilities.insert(
            0,
            crate::effect::ActivatedAbility {
                mana_cost: end_cost,
                effect: Effect::LicidDetach,
                ..Default::default()
            },
        );
        self.licid_creature_def = Some(self.definition.arc());
        self.set_definition(Arc::new(def));
        true
    }

    /// Undo [`make_licid_aura`]: the permanent unattaches and is a creature
    /// again.
    ///
    /// [`make_licid_aura`]: Self::make_licid_aura
    pub fn unchoose_entry_mode(&mut self) {
        let Some(modes) = self.definition.enters_as_choice.as_deref().filter(|m| {
            let d = &self.definition;
            m.iter().any(|m| (m.power, m.toughness) == (d.power, d.toughness))
        }) else {
            return;
        };
        let (keywords, types): (Vec<_>, Vec<_>) =
            modes.iter().map(|m| (m.keywords.clone(), m.creature_types.clone())).unzip();
        let (keywords, types) = (keywords.concat(), types.concat());
        let def = self.definition_make_mut();
        // (Every such card is printed */*.)
        (def.power, def.toughness) = (0, 0);
        def.keywords.retain(|k| !keywords.contains(k));
        def.subtypes.creature_types.retain(|t| !types.contains(t));
    }

    pub fn undo_licid_aura(&mut self) {
        if self.licid_creature_def.is_none() {
            return;
        }
        if let Some(def) = self.licid_creature_def.take() {
            self.set_definition(def);
            self.attached_to = None;
        }
    }

    /// The `…_def.take()` resets here and below ask through `Deref` before
    /// taking: `take()` needs `&mut`, `CardInstance`'s `DerefMut` is
    /// `Arc::make_mut`, and the zone-change path calls all five on every
    /// leaving permanent, where nearly all are `None` — an ungated take
    /// deep-copies a shared card to write that `None` back.
    ///
    /// CR 404.2 / 406.3 / 708.9 — a face-down card moving to a zone where cards
    /// are face up (a graveyard, the command zone) is turned face up.
    pub fn reveal(&mut self) {
        if self.face_down {
            self.turn_face_up();
            self.face_down = false;
            self.cloaked = false;
        }
    }

    pub fn turn_face_up(&mut self) -> Option<&'static str> {
        self.face_up_def.as_ref()?;
        let real = self.face_up_def.take()?;
        let name = real.name;
        let counters = real.turned_face_up_counters;
        self.set_face_under_grants(real);
        self.face_down = false;
        self.cloaked = false;
        self.turn_up_by_morph_only = false;
        if let Some((kind, n)) = counters {
            self.add_counters(kind, n);
        }
        // CR 730.2e — turned face up over the cards beneath it.
        if !self.mutate_stack.is_empty() {
            self.mutate_stack[0].turn_face_up();
            self.rebuild_mutate_definition();
        }
        Some(name)
    }

    /// CR 710.2 — flip this permanent to its flipped (bottom) face in place.
    /// No-op if already flipped or it has no flip face. Returns the flip
    /// face's name when a flip happened.
    pub fn flip(&mut self) -> Option<&'static str> {
        if self.flipped {
            return None;
        }
        let mut flip = self.definition.flip_face.as_ref().map(|f| (**f).clone())?;
        let name = flip.name;
        // CR 710.1c — a flip card's colour and mana cost don't change when it
        // flips, so the bottom half inherits the top's cost (catalog flip
        // faces are written costless).
        if flip.cost.cmc() == 0 && !self.definition.cost.symbols.is_empty() {
            flip.cost = self.definition.cost.clone();
            flip.color_indicator = self.definition.printed_colors();
        }
        self.unflipped_def = Some(self.definition.arc());
        self.set_definition(Arc::new(flip));
        self.flipped = true;
        Some(name)
    }

    /// CR 123.5 — stickers are not retained as an object moves to a hidden
    /// zone. Guarded, so an unstickered card pays no CoW unshare.
    pub fn strip_stickers(&mut self) {
        if !self.has_stickers() {
            return;
        }
        let base = self.own_definition();
        self.stickers.clear();
        self.borrowed_stickers.clear();
        self.set_definition(base);
    }

    /// CR 710.2 — outside the battlefield only the unflipped characteristics
    /// exist; restore the top face as the card changes zones.
    pub fn revert_flip(&mut self) {
        if self.unflipped_def.is_none() {
            return;
        }
        if let Some(top) = self.unflipped_def.take() {
            self.set_definition(top);
            self.flipped = false;
        }
    }

    /// CR 712.6a — a transforming double-faced permanent that leaves the
    /// battlefield has only its front-face characteristics in the new zone.
    /// Restore the front face (no-op for a permanent showing its front).
    /// CR 712 — turn a double-faced card its back face up (presence checked by
    /// the caller); `false` with no back face.
    pub fn turn_back_face_up(&mut self) -> bool {
        let Some(back) = back_face_with_mana_value(&self.definition) else { return false };
        // CR 701.27c — what the permanent gained stays with it.
        self.front_face = Some(self.pre_grant_definition.clone().unwrap_or_else(|| self.definition.arc()));
        self.set_face_under_grants(back);
        self.transformed = true;
        true
    }

    /// CR 712.11 — play or cast a modal double-faced card as its back face. It hasn't
    /// transformed; [`revert_transform`](Self::revert_transform) turns it front up again
    /// in the next zone (CR 712.8a) or when the play is refused.
    pub fn play_back_face(&mut self) {
        let Some(back) = self.definition.back_face.clone() else { return };
        self.front_face = Some(self.definition.arc());
        self.set_definition(Arc::new(*back));
    }

    pub fn revert_transform(&mut self) {
        if self.front_face.is_none() {
            return;
        }
        if let Some(front) = self.front_face.take() {
            self.set_definition(front);
            self.transformed = false;
        }
    }

    /// CR 702.160a — a permanent cast for its prototype cost has only its
    /// printed (full, colorless) characteristics once it leaves the
    /// battlefield. Restore the printed definition as the card changes zones.
    pub fn revert_prototype(&mut self) {
        if self.prototype_printed.is_none() {
            return;
        }
        if let Some(printed) = self.prototype_printed.take() {
            self.set_definition(printed);
            self.cast_as_prototype = false;
        }
    }

    /// Does it remember damage it dealt or was dealt, this turn or this game?
    pub fn has_damage_history(&self) -> bool {
        self.dealt_damage_this_turn
            || self.has_dealt_damage
            || self.dealt_deathtouch_damage
            || self.damage_dealt_to_this_turn != 0
            || self.excess_damage_this_turn != 0
            || self.combat_damager_controller.is_some()
            || !self.damaged_by_this_turn.is_empty()
            || !self.damage_by_source_this_turn.is_empty()
            || !self.damaged_players_this_game.is_empty()
            || !self.damaged_permanents_this_game.is_empty()
            || !self.damage_by_source_name_this_turn.is_empty()
    }

    /// CR 400.7 — a permanent that enters dealt none and was dealt none. (Until then it is last known information.)
    pub fn forget_damage_history(&mut self) {
        if !self.has_damage_history() {
            return;
        }
        self.dealt_damage_this_turn = false;
        self.dealt_noncombat_damage_this_turn = false;
        self.has_dealt_damage = false;
        self.dealt_deathtouch_damage = false;
        self.damage_dealt_to_this_turn = 0;
        self.excess_damage_this_turn = 0;
        self.combat_damager_controller = None;
        self.damaged_by_this_turn = Default::default();
        self.damage_by_source_this_turn = Default::default();
        self.damaged_players_this_game = Default::default();
        self.damaged_permanents_this_game = Default::default();
        self.damage_by_source_name_this_turn = Default::default();
    }

    /// CR 702.103b — an Aura in play: printed one, or a creature that is bestowed.
    #[inline]
    pub fn is_aura_now(&self) -> bool {
        self.bestowed || self.definition.is_aura()
    }

    /// [`Self::is_aura_now`] for any enchantment subtype.
    #[inline]
    pub fn is_enchantment_kind(&self, kind: &EnchantmentSubtype) -> bool {
        self.definition.subtypes.enchantment_subtypes.contains(kind) || *kind == EnchantmentSubtype::Aura && self.bestowed
    }

    /// CR 708.9 / 712.6a / 718.3 — a spell that leaves the stack for anywhere but the battlefield is the printed card again: face up,
    /// by its front, not prototyped.
    pub fn leave_the_stack(&mut self) {
        if let Some(real) = &self.face_up_def {
            let bonus = real.turned_face_up_counters;
            self.turn_face_up();
            // (It wasn't turned up: no megamorph counter.)
            if let Some((kind, n)) = bonus {
                self.remove_counters(kind, n);
            }
        }
        self.revert_transform();
        self.revert_prototype();
        // CR 400.7 — nor kicked, nor of any X, nor what the cast wrote on it (an overload's "each").
        self.forget_cast_history();
        self.revert_baked_grants();
    }

    /// CR 702.140e — merge `incoming` onto this host permanent. `on_top`
    /// puts the incoming card's characteristics on top of the merged pile.
    /// The host keeps its id, counters, damage, and summoning sickness; only
    /// its printed characteristics + abilities change.
    pub fn apply_mutate(&mut self, incoming: CardInstance, on_top: bool) {
        if self.mutate_stack.is_empty() {
            // Seed the pile with a bare component carrying the host's printed
            // card, so leaving the battlefield can scatter every component.
            // It keeps what it was showing and what lies under that: a melded
            // pair's halves, a front face, a face-down card, a prototype's card.
            let face = self.pre_grant_definition.clone().unwrap_or_else(|| self.definition.arc());
            let mut host = CardInstance::new(self.id, face, self.owner);
            host.is_token = self.is_token;
            host.meld_parts = std::mem::take(&mut self.meld_parts);
            host.front_face = self.front_face.clone();
            host.transformed = self.transformed;
            host.face_up_def = self.face_up_def.clone();
            host.face_down = self.face_down;
            host.unflipped_def = self.unflipped_def.clone();
            host.flipped = self.flipped;
            host.prototype_printed = self.prototype_printed.clone();
            host.cast_as_prototype = self.cast_as_prototype;
            self.mutate_stack.push(host);
        }
        let mut incoming = incoming;
        incoming.mutate_onto = None;
        if on_top {
            // CR 730.2a — only the topmost card's characteristics show.
            self.front_face = None;
            self.transformed = false;
            self.face_up_def = None;
            self.face_down = false;
            self.cloaked = false;
            self.unflipped_def = None;
            self.flipped = false;
            self.prototype_printed = None;
            self.cast_as_prototype = false;
            self.mutate_stack.insert(0, incoming);
        } else {
            self.mutate_stack.push(incoming);
        }
        self.rebuild_mutate_definition();
    }

    /// Unstable — combine this host with a card with augment, as one creature
    /// of two cards ([`CardDefinition::augmented`]).
    pub fn combine(&mut self, augment: CardInstance) {
        self.apply_mutate(augment, false);
    }

    pub fn is_combined(&self) -> bool {
        self.mutate_stack.iter().skip(1).any(|c| c.mashed || c.definition.is_augment_card())
    }

    /// Make this and `other` one creature that shows both cards.
    pub fn mash(&mut self, mut other: CardInstance) {
        other.mashed = true;
        self.apply_mutate(other, false);
    }

    /// CR 731.2i — a pile transforms by its double-faced cards, each of them. False if it has none that can.
    pub fn transform_pile(&mut self) -> bool {
        let mut turned = false;
        for c in &mut self.mutate_stack {
            let spell = |d: &CardDefinition| d.is_instant() || d.is_sorcery();
            if c.transformed {
                let Some(front) = c.front_face.clone().filter(|f| !spell(f)) else { continue };
                c.front_face = None;
                c.set_face_under_grants(front);
                c.transformed = false;
                turned = true;
            } else if c.definition.back_face.as_ref().is_some_and(|b| !spell(b)) {
                turned |= c.turn_back_face_up();
            }
        }
        if turned {
            let top = &self.mutate_stack[0];
            (self.front_face, self.transformed) = (top.front_face.clone(), top.transformed);
            self.rebuild_mutate_definition();
        }
        turned
    }

    /// Recompute the merged permanent's live `definition`: the top card's
    /// characteristics with every component card's abilities unioned in.
    pub fn rebuild_mutate_definition(&mut self) {
        let Some(top) = self.mutate_stack.first() else { return };
        let mut def = (**top.definition).clone();
        for comp in self.mutate_stack.iter().skip(1) {
            if comp.definition.is_augment_card() {
                def = def.augmented(&comp.definition);
                continue;
            }
            if comp.mashed {
                def = def.mashed_with(&comp.definition);
                continue;
            }
            def.triggered_abilities
                .extend(comp.definition.triggered_abilities.iter().cloned());
            def.activated_abilities
                .extend(comp.definition.activated_abilities.iter().cloned());
            def.static_abilities
                .extend(comp.definition.static_abilities.iter().cloned());
            for kw in &comp.definition.keywords {
                kw.join(&mut def.keywords);
            }
            def.take_abilities_beneath(&comp.definition);
        }
        // CR 731.2d — the merged permanent is a token only if its *topmost*
        // component is one.
        let top_is_token = top.is_token;
        self.set_face_under_grants(Arc::new(def));
        self.is_token = top_is_token;
    }

    pub fn can_attack(&self) -> bool {
        self.definition.is_creature()
            && !self.tapped
            && (!self.has_keyword(&Keyword::Defender)
                || self.has_keyword(&Keyword::AttacksAsThoughNoDefender))
            && !self.has_keyword(&Keyword::CantAttack)
            && (!self.summoning_sick || self.has_keyword(&Keyword::Haste))
    }

    pub fn can_block(&self) -> bool {
        self.definition.is_creature() && !self.tapped
    }

    /// The full Ward cost, if any (CR 702.21). Engine ward enforcement
    /// matches on the `WardCost` variants directly; this is the inspection
    /// helper.
    pub fn ward(&self) -> Option<&WardCost> {
        self.definition.keywords.iter().find_map(|kw| {
            if let Keyword::Ward(cost) = kw {
                Some(cost)
            } else {
                None
            }
        })
    }

    /// Mana-Ward mana value, `None` for no ward or a non-mana ward. Colored
    /// pips count via cmc — use [`Self::ward`] when the exact cost matters.
    pub fn ward_cost(&self) -> Option<u32> {
        match self.ward() {
            Some(WardCost::Mana(cost)) => Some(cost.cmc()),
            _ => None,
        }
    }

    /// CR 702.146 — true for a transformed Disturb card (a back face whose
    /// front prints Disturb): "if it would be put into a graveyard from
    /// anywhere, exile it instead." Consulted at the graveyard funnels.
    pub fn disturb_back_exiles(&self) -> bool {
        self.transformed
            && self
                .front_face
                .as_ref()
                .is_some_and(|f| f.keywords.iter().any(|k| matches!(k, Keyword::Disturb(_))))
    }

    /// Fold `amount` damage from a source named `name` into this turn's
    /// per-name tally (Blazing Effigy).
    pub fn record_damage_from_named(&mut self, name: &'static str, amount: u32) {
        match self.damage_by_source_name_this_turn.iter_mut().find(|(n, _)| *n == name) {
            Some((_, n)) => *n += amount,
            None => self.damage_by_source_name_this_turn.push((name, amount)),
        }
    }

    /// Fold `amount` damage from source instance `src` into this turn's
    /// per-source tally (Ogre Enforcer).
    pub fn record_damage_from(&mut self, src: CardId, amount: u32) {
        match self.damage_by_source_this_turn.iter_mut().find(|(s, _)| *s == src) {
            Some((_, n)) => *n += amount,
            None => self.damage_by_source_this_turn.push((src, amount)),
        }
    }

    /// The largest damage tally any single source has marked on this permanent
    /// this turn.
    pub fn max_damage_from_single_source(&self) -> u32 {
        self.damage_by_source_this_turn.iter().map(|(_, n)| *n).max().unwrap_or(0)
    }

    /// True when every field [`clear_end_of_turn_effects`] resets already holds
    /// its cleared value. Read through `Deref`, so the cleanup sweep never
    /// unshares the CoW `Arc` for a permanent with nothing to clear (most of
    /// them, most turns). Both are expanded from [`eot_wear_off`], so a field
    /// can't reach one without the other.
    pub fn end_of_turn_effects_are_clear(&self) -> bool {
        macro_rules! probe {
            (scalar $f:ident, $v:expr) => {
                if self.$f != $v {
                    return false;
                }
            };
            (empty $f:ident) => {
                if !self.$f.is_empty() {
                    return false;
                }
            };
            (none $f:ident) => {
                if self.$f.is_some() {
                    return false;
                }
            };
        }
        eot_wear_off_hot!(probe);
        if !self.cold_written {
            // The recompute-and-compare ratchet every gate on this branch
            // carries: the suite and every `debug-assertions` sweep re-run
            // the eleven skipped probes and assert the bit was telling the
            // truth, so a cold field written through some route other than
            // `DerefMut` fails loudly instead of surviving Cleanup.
            debug_assert!(
                self.cold_eot_effects_are_clear(),
                "cold_written said pristine and a CardCold cleanup field is set",
            );
            return true;
        }
        self.cold_eot_effects_are_clear()
    }

    /// [`Self::end_of_turn_effects_are_clear`]'s [`CardCold`] half, split out
    /// so the `cold_written` skip and its `debug_assert!` share one body.
    #[inline]
    fn cold_eot_effects_are_clear(&self) -> bool {
        macro_rules! probe {
            (scalar $f:ident, $v:expr) => {
                if self.$f != $v {
                    return false;
                }
            };
            (empty $f:ident) => {
                if !self.$f.is_empty() {
                    return false;
                }
            };
            (none $f:ident) => {
                if self.$f.is_some() {
                    return false;
                }
            };
        }
        eot_wear_off_cold!(probe);
        true
    }

    /// "It doesn't untap during your next untap step", `seat` being "you".
    pub fn sleep_through_untap_of(&mut self, seat: usize) {
        self.skip_next_untap = true;
        self.untap_skip_seat = Some(seat as u8);
    }

    /// `skip_next_untap` holds this permanent down in its controller's untap step.
    pub fn skips_controllers_untap(&self) -> bool {
        self.skip_next_untap && self.untap_skip_seat.is_none_or(|s| usize::from(s) == self.controller)
    }

    /// CR 302.1 / 506.4 — drop summoning sickness at the turn boundary. Guarded
    /// like [`clear_end_of_turn_effects`]: the untap step calls it on every
    /// permanent it untaps, and the flag is already `false` for all but last
    /// turn's arrivals; the `Deref` read means an unchanged permanent never
    /// unshares.
    ///
    /// [`clear_end_of_turn_effects`]: Self::clear_end_of_turn_effects
    pub fn clear_summoning_sickness(&mut self) {
        if self.summoning_sick {
            self.summoning_sick = false;
        }
    }

    /// CR 400.7 — the object entering the battlefield is new: nothing its last
    /// life marked on it (damage, pumps of either duration, an attachment, a
    /// saddle or crew, a paid echo) comes along. One list for every entry route
    /// (the resolving spell, `move_card_to`, `play_land`) so they can't drift
    /// apart again (a Golgari Thug recast after dying entered with its damage).
    /// Not for the resolving spell's own entry: CR 400.7d keeps a change
    /// applied to the permanent spell, so that route resets damage alone and
    /// relies on [`Self::leave_battlefield_state`]. Loyalty / defense seeding
    /// and `entered_by_cast` stay with the caller. Every field is a `DerefMut`
    /// write, so call it where the data is already being written or behind
    /// [`Self::carries_old_object_state`].
    pub fn enter_as_new_object(&mut self) {
        self.damage = 0;
        self.power_bonus = 0;
        self.toughness_bonus = 0;
        self.perm_power_bonus = 0;
        self.perm_toughness_bonus = 0;
        self.attached_to = None;
        self.attached_to_player = None;
        self.saddled = false;
        if !self.saddled_by.is_empty() || !self.crewed_by.is_empty() {
            self.saddled_by.clear();
            self.crewed_by.clear();
        }
        self.echo_paid = false;
        self.pre_effect_controller = None;
        // A flickered or reanimated permanent was not cast: no kicker, X,
        // mana spent or cast zone (its ETB riders read none).
        self.forget_cast_history();
    }

    /// CR 702.33d — is this a kicked spell? Its optional cost was paid, and that cost is a kicker.
    pub fn is_kicked_spell(&self) -> bool {
        self.kicked && !self.definition.keywords.has_kw(&Keyword::PaidNotKicked)
    }

    /// CR 702.175 — see `SelectionRequirement::PaidGrantedOffspring`. A card
    /// with no optional cost of its own pays it through `kicked`; one with its
    /// own (Agate Instigator) through [`GRANTED_OFFSPRING_OPTION`].
    pub fn paid_granted_offspring(&self) -> bool {
        self.kicked
            && !self.kicked_options.contains(&ALT_COST_KICK_OPTION)
            && !self.kicked_options.contains(&GRANTED_STICKER_KICKER_OPTION)
            && ((self.definition.has_kicker().is_none()
                && self.definition.kicker_action_cost.is_none()
                && self.definition.kicker_options.is_empty())
                || self.kicked_options.contains(&GRANTED_OFFSPRING_OPTION))
    }

    /// CR 400.7 — a spell's cast history and a may-play permission name the
    /// old object; the card a zone change makes carries neither. Guarded: a
    /// write unshares the CoW card.
    pub fn forget_spell_choices(&mut self) {
        self.forget_cast_history();
        if self.may_play_until.is_some() {
            self.may_play_until = None;
        }
        // What it could be cast for where it was (Gonti's any mana), and what more.
        if self.granted_alt_cast_cost_eot.is_some() {
            self.granted_alt_cast_cost_eot = None;
        }
        if self.granted_cast_surcharge_eot.is_some() {
            self.granted_cast_surcharge_eot = None;
        }
    }

    /// True if any `cast_history!` field holds a cast's stamp.
    #[inline]
    pub fn has_cast_history(&self) -> bool {
        macro_rules! probe {
            (scalar $f:ident, $v:expr) => {
                if self.$f != $v {
                    return true;
                }
            };
            (empty $f:ident) => {
                if !self.$f.is_empty() {
                    return true;
                }
            };
        }
        cast_history!(probe);
        false
    }

    /// CR 400.7 — how a spell was cast (alternative cost, X, mana spent, the
    /// zone it came from) belongs to that spell and the permanent it became;
    /// the card's next object has none. One list for every zone change but the
    /// resolving spell's own entry (an evoked Mulldrifter regrown and
    /// hard-cast was sacrificed again; a reanimated X permanent kept its X).
    #[inline]
    pub fn forget_cast_history(&mut self) {
        if !self.has_cast_history() {
            return;
        }
        macro_rules! reset {
            (scalar $f:ident, $v:expr) => {
                self.$f = $v;
            };
            (empty $f:ident) => {
                if !self.$f.is_empty() {
                    self.$f.clear();
                }
            };
        }
        cast_history!(reset);
    }

    /// The kinds of ordinary counter on it with how many of each: no stored
    /// zero and no designation (prepared), neither of which is a counter
    /// (CR 122.1).
    pub fn counter_kinds(&self) -> impl Iterator<Item = (CounterType, u32)> + '_ {
        self.counters.iter().filter(|(k, n)| **n > 0 && !k.is_designation()).map(|(k, n)| (*k, *n))
    }

    /// Its ordinary counters (no keyword counters), saturating.
    pub fn counter_sum(&self) -> u32 {
        self.counter_kinds().fold(0u32, |a, (_, n)| a.saturating_add(n))
    }

    /// Every counter on it, keyword counters included (CR 122.1), saturating:
    /// a doubling loop can stack more than a `u32` holds.
    pub fn total_counters(&self) -> u32 {
        self.keyword_counters.values().fold(self.counter_sum(), |a, &n| a.saturating_add(n))
    }

    /// CR 702.34a / 702.127a — cast with flashback (or its kin), or as an
    /// aftermath half: exiled whenever it leaves the stack.
    pub fn exiled_off_the_stack(&self) -> bool {
        self.cast_via_flashback
            || self.split_cast == Some(1) && self.definition.split.as_ref().is_some_and(|s| s.aftermath)
    }

    /// "Doesn't untap for as long as …" is over.
    pub fn release_untap_lock(&mut self) {
        if self.untap_locked_by.is_some() || self.untap_locked_while_present.is_some() || self.untap_lock_controller.is_some() {
            self.untap_locked_by = None;
            self.untap_locked_while_present = None;
            self.untap_lock_controller = None;
        }
    }

    /// CR 400.7 — the leave-side half: what an object's next zone must not
    /// inherit and no later entry can tell apart from a change made to the
    /// spell it becomes (CR 400.7d): the permanent-duration pump, both
    /// attachments, a paid echo. Every write is guarded — each is a CoW copy of
    /// a card a bot clone may share, and nearly no leaving card holds any.
    /// End-of-turn effects, saddle and crew are
    /// `clear_effects_on_zone_change`'s; damage is the entry's (`stack.rs`).
    pub fn leave_battlefield_state(&mut self) {
        self.forget_spell_choices();
        // CR 400.7 — a Licid that was an Aura is a creature card, and what a Primal Clay was is chosen anew.
        self.undo_licid_aura();
        self.unchoose_entry_mode();
        if self.chosen_mode.is_some() {
            self.chosen_mode = None;
        }
        if self.perm_power_bonus != 0 || self.perm_toughness_bonus != 0 {
            self.perm_power_bonus = 0;
            self.perm_toughness_bonus = 0;
        }
        if self.attached_to.is_some() {
            self.attached_to = None;
        }
        if self.attached_to_player.is_some() {
            self.attached_to_player = None;
        }
        if self.echo_paid {
            self.echo_paid = false;
        }
        // CR 400.7 — an "as this enters, choose" answer belongs to the
        // permanent; the next object asks again (a bounced Unclaimed Territory
        // kept its Knight).
        if self.chosen_creature_type.is_some() {
            self.chosen_creature_type = None;
        }
        if self.chosen_land_type.is_some() {
            self.chosen_land_type = None;
        }
        if self.second_land_type.is_some() {
            self.second_land_type = None;
        }
        if self.chosen_number.is_some() {
            self.chosen_number = None;
        }
        if self.chosen_card_type.is_some() {
            self.chosen_card_type = None;
        }
        if self.chosen_permanent.is_some() {
            self.chosen_permanent = None;
        }
        // CR 717 — a Class's level is battlefield-only (a destroyed Fortune
        // Teller's Talent sat in a graveyard at level 1).
        if self.class_level != 0 {
            self.class_level = 0;
        }
        // CR 702.95e — leaving unpairs it (the SBA clears the partner's side);
        // a bounced Cathodion kept its link in hand.
        if self.soulbond_partner.is_some() {
            self.soulbond_partner = None;
        }
        // CR 701.37b / 702.112b / 701.60a / 701.64b — monstrous, renowned,
        // suspected and harnessed last until the permanent leaves the
        // battlefield; a bounced Fleecemane Lion comes back able to go again.
        if self.monstrous || self.renowned || self.suspected || self.harnessed {
            self.monstrous = false;
            self.renowned = false;
            self.suspected = false;
            self.harnessed = false;
        }
        if self.sprocket != 0 {
            self.sprocket = 0;
        }
        // CR 400.7 — "hasn't dealt damage yet" asks of this object only.
        if self.has_dealt_damage {
            self.has_dealt_damage = false;
        }
        // CR 400.7 — so does "one that hasn't been chosen" (Sol'Kanar comes
        // back from its own donation with a fresh menu).
        if !self.modes_chosen.is_empty() {
            self.modes_chosen.clear();
        }
        if self.cold_any(|k| !k.chosen_names.is_empty() || !k.chosen_numbers.is_empty()) {
            self.chosen_names.clear();
            self.chosen_numbers.clear();
        }
        if self.name_choices_used != 0 {
            self.name_choices_used = 0;
        }
        if self.assimilated_by.is_some() {
            self.assimilated_by = None;
        }
        // CR 400.7 — a goad, a detain, an untap lock and a provocation were
        // put on the creature that left.
        if self.cold_any(|k| !k.goaded_by.is_empty() || !k.goad_holds.is_empty()) {
            self.goaded_by.clear();
            self.goad_holds.clear();
        }
        if self.detained_by.is_some() {
            self.detained_by = None;
        }
        if self.skip_next_untap {
            self.skip_next_untap = false;
            self.untap_skip_seat = None;
            self.untap_skips_after_next = 0;
        }
        self.release_untap_lock();
        if self.must_block.is_some() {
            self.must_block = None;
        }
        if self.attack_ban != AttackBan::default() {
            self.attack_ban = AttackBan::default();
        }
    }

    /// CR 122.2 — counters cease to exist as the object changes zones, unless
    /// the card keeps them and `to` is neither a hand nor a library
    /// (Skullbriar). Guarded: a write unshares the CoW card.
    pub fn drop_counters_for_zone_change(&mut self, to: Zone) {
        if self.definition.keeps_counters_off_battlefield && !matches!(to, Zone::Hand | Zone::Library) {
            return;
        }
        if !self.counters.is_empty() {
            self.counters.clear();
        }
        if !self.keyword_counters.is_empty() {
            self.keyword_counters.clear();
            self.keyword_counters_ts = 0;
        }
    }

    /// Read-only probe for [`Self::enter_as_new_object`]: does any field it
    /// resets hold a non-default value? A card from hand almost never does,
    /// and the probe costs no CoW copy where the reset would.
    pub fn carries_old_object_state(&self) -> bool {
        self.damage != 0
            || self.power_bonus != 0
            || self.toughness_bonus != 0
            || self.perm_power_bonus != 0
            || self.perm_toughness_bonus != 0
            || self.attached_to.is_some()
            || self.attached_to_player.is_some()
            || self.saddled
            || !self.saddled_by.is_empty()
            || !self.crewed_by.is_empty()
            || self.echo_paid
            || self.pre_effect_controller.is_some()
            || self.has_cast_history()
    }

    /// CR 400.7 — "until end of turn" effects on this card end as it leaves the
    /// battlefield, not at the next cleanup: a bounced creature recast this
    /// turn isn't still pumped, hasted or unable to block (the `(-190)` audit's
    /// Coral Eel). Same list as [`eot_wear_off`] minus the per-turn history
    /// fields: `damaged_by_this_turn` and its siblings are last-known
    /// information that death and leave triggers read off the graveyard card
    /// (Scythe of the Wretched), so they wear off at cleanup only. Guarded like
    /// the cleanup clear, so a clean card pays no CoW unshare.
    pub fn clear_effects_on_zone_change(&mut self) {
        macro_rules! probe {
            (empty damaged_by_this_turn) => {};
            (empty damage_by_source_name_this_turn) => {};
            (empty damage_by_source_this_turn) => {};
            (scalar dealt_deathtouch_damage, $v:expr) => {};
            (scalar dealt_damage_this_turn, $v:expr) => {};
            (scalar dealt_noncombat_damage_this_turn, $v:expr) => {};
            (scalar damage_dealt_to_this_turn, $v:expr) => {};
            (scalar excess_damage_this_turn, $v:expr) => {};
            (scalar $f:ident, $v:expr) => {
                if self.$f != $v {
                    return self.clear_effects_on_zone_change_slow();
                }
            };
            (empty $f:ident) => {
                if !self.$f.is_empty() {
                    return self.clear_effects_on_zone_change_slow();
                }
            };
            (none $f:ident) => {
                if self.$f.is_some() {
                    return self.clear_effects_on_zone_change_slow();
                }
            };
        }
        eot_wear_off_hot!(probe);
        if !self.cold_written {
            debug_assert!(
                self.cold_eot_effects_are_clear(),
                "cold_written said pristine and a CardCold zone-change field is set",
            );
            return;
        }
        eot_wear_off_cold!(probe);
    }

    /// The write half of [`Self::clear_effects_on_zone_change`], reached
    /// only once its probe found a field set.
    fn clear_effects_on_zone_change_slow(&mut self) {
        macro_rules! reset {
            (empty damaged_by_this_turn) => {};
            (empty damage_by_source_name_this_turn) => {};
            (empty damage_by_source_this_turn) => {};
            (scalar dealt_deathtouch_damage, $v:expr) => {};
            (scalar dealt_damage_this_turn, $v:expr) => {};
            (scalar dealt_noncombat_damage_this_turn, $v:expr) => {};
            (scalar damage_dealt_to_this_turn, $v:expr) => {};
            (scalar excess_damage_this_turn, $v:expr) => {};
            (scalar $f:ident, $v:expr) => {
                self.$f = $v;
            };
            (empty $f:ident) => {
                self.$f.clear();
            };
            (none $f:ident) => {
                self.$f = None;
            };
        }
        eot_wear_off!(reset);
    }

    /// CR 514.2 — the Cleanup wear-off. The set is [`eot_wear_off`]; see
    /// [`Self::end_of_turn_effects_are_clear`] for why the guard exists and
    /// why it is generated from the same list.
    pub fn clear_end_of_turn_effects(&mut self) {
        if self.end_of_turn_effects_are_clear() {
            return;
        }
        macro_rules! reset {
            (scalar $f:ident, $v:expr) => {
                self.$f = $v;
            };
            (empty $f:ident) => {
                self.$f.clear();
            };
            (none $f:ident) => {
                self.$f = None;
            };
        }
        eot_wear_off!(reset);
    }

    /// The flashback cost this card can currently be cast with from a
    /// graveyard — its printed `Keyword::Flashback`, or an until-end-of-turn
    /// grant (the SOS "Flashback" instant). `None` if neither applies.
    pub fn effective_flashback(&self) -> Option<&ManaCost> {
        self.definition
            .has_flashback()
            .or(self.granted_flashback_eot.as_ref())
    }

    /// The Harmonize cost this card can currently be cast with from a
    /// graveyard — its printed `Keyword::Harmonize`, or an until-end-of-turn
    /// grant (Songcrafter Mage). `None` if neither applies.
    pub fn effective_harmonize(&self) -> Option<&ManaCost> {
        self.definition
            .harmonize_cost()
            .or(self.granted_harmonize_eot.as_ref())
    }

    /// CR 702.133 — jump-start, printed or granted until end of turn.
    pub fn has_jump_start(&self) -> bool {
        self.definition.keywords.has_kw(&Keyword::JumpStart) || self.granted_jumpstart_eot
    }
}

// ── CardInstance serde: round-trip the definition by name ────────────────────
//
// Manual impls so `CardInstance: Deserialize<'de>` for any `'de` (a derive
// would inherit `'de: 'static` from the definition's `&'static str` name): the
// name is serialized and re-resolved through `catalog::lookup_by_name`. A
// definition the name doesn't give back (most tokens, a copy, a rewritten
// permanent) rides along in `base_def` / `live_def` (`def_wire.rs`).

#[derive(Serialize, Deserialize)]
struct CardInstanceWire {
    id: CardId,
    name: String,
    owner: usize,
    controller: usize,
    tapped: bool,
    damage: u32,
    summoning_sick: bool,
    power_bonus: i32,
    toughness_bonus: i32,
    /// Permanent-duration pump deltas. `#[serde(default)]` for back-compat.
    #[serde(default)]
    perm_power_bonus: i32,
    #[serde(default)]
    perm_toughness_bonus: i32,
    counters: Vec<(CounterType, u32)>,
    attached_to: Option<CardId>,
    /// CR 303.4a — enchanted seat for "enchant player" Auras.
    #[serde(default)]
    attached_to_player: Option<usize>,
    /// CR 702.95 Soulbond partner. `#[serde(default)]` so older snapshots load
    /// as `None`.
    #[serde(default)]
    soulbond_partner: Option<CardId>,
    kicked: bool,
    /// CR 702.33c multikicker count (Everflowing Chalice's ETB counters).
    /// `#[serde(default)]` for back-compat.
    #[serde(default)]
    kick_count: u32,
    /// CR 702.157 squad-payment count. `#[serde(default)]` for back-compat.
    #[serde(default)]
    squad_count: u32,
    /// Mana spent to cast this permanent's spell. `#[serde(default)]`.
    #[serde(default)]
    cast_mana_spent: u32,
    /// X paid into this permanent's spell. `#[serde(default)]`.
    #[serde(default)]
    cast_x_value: u32,
    /// Mana value of the card discarded for this spell's cost.
    #[serde(default)]
    cast_discarded_mana_value: Option<u32>,
    #[serde(default)]
    cast_mana_spent_by_color: Vec<(crate::mana::Color, u32)>,
    /// CR 702.176 bargain flag. `#[serde(default)]` for back-compat.
    #[serde(default)]
    bargained: bool,
    /// Noctis cast-time ETB-counter rider. `#[serde(default)]` for back-compat.
    #[serde(default)]
    pending_etb_counters: Vec<(CounterType, u32)>,
    /// CR 702.47 spliced rules text. `#[serde(default)]` for back-compat.
    #[serde(default)]
    spliced_effects: Vec<Effect>,
    #[serde(default)]
    spliced_names: Vec<String>,
    /// CR 702.46 — creature this card is ciphered onto. `#[serde(default)]`
    /// for back-compat.
    #[serde(default)]
    encoded_on: Option<CardId>,
    /// CR 608.2b fizzle bookkeeping — `CardInstance::cast_bf_slots`.
    #[serde(default)]
    cast_bf_slots: u32,
    /// `Effect::GainActivatedAbility` grants (Urza's Saga). `#[serde(default)]`
    /// for back-compat.
    #[serde(default)]
    granted_activated_abilities: Vec<ActivatedAbility>,
    /// `GrantStaticAbility` statics baked into this permanent's definition.
    #[serde(default)]
    granted_statics: Vec<(CardId, crate::effect::StaticAbility)>,
    /// The EOT-duration half of the same grant. `#[serde(default)]` for
    /// back-compat.
    #[serde(default)]
    granted_activated_eot: Vec<ActivatedAbility>,
    /// CR 702.27 buyback flag. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    bought_back: bool,
    /// CR 702.41 entwine flag. `#[serde(default)]` for back-compat.
    #[serde(default)]
    entwined: bool,
    /// CR 601.2 "as you cast this spell" stamp.
    #[serde(default)]
    cast_condition_held: bool,
    /// CR 702.165 gift-promised flag. `#[serde(default)]` for back-compat.
    #[serde(default)]
    gift_promised: bool,
    /// CR 702.103 bestowed flag. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    bestowed: bool,
    face_down: bool,
    /// CR 709.5c — Room unlocked-door bitmask. `#[serde(default)]` for
    /// back-compat; the live definition is rebuilt on load.
    #[serde(default)]
    unlocked_doors: u8,
    /// MKM — Case solved flag. `#[serde(default)]` for back-compat; the live
    /// definition is rebuilt on load.
    #[serde(default)]
    case_solved: bool,
    /// CR 717.2 — Class level. `#[serde(default)]` (0) for back-compat.
    #[serde(default)]
    class_level: u8,
    /// CR 708 — on the battlefield face down (morph / manifest). `name` stores
    /// the real card's name so the registry resolves it; on load the real
    /// definition is stashed and `definition` swapped to the vanilla 2/2.
    /// `#[serde(default)]` for back-compat.
    #[serde(default)]
    face_down_permanent: bool,
    /// CR 701.58 — face down because Cloaked (ward-{2} body). `#[serde(default)]`
    /// for back-compat.
    #[serde(default)]
    cloaked: bool,
    /// Face down by Ixidron / Missy: morph-family turn-up only.
    #[serde(default)]
    turn_up_by_morph_only: bool,
    /// CR 712 — showing the back face. `name` always stores the FRONT face's
    /// name so the registry resolves it; the back is recovered as
    /// `front.back_face` on load. `#[serde(default)]` for back-compat.
    #[serde(default)]
    transformed: bool,
    /// CR 710 — showing the flipped face. `name` stores the unflipped (top)
    /// name; the flip face is recovered as `top.flip_face` on load.
    #[serde(default)]
    flipped: bool,
    is_token: bool,
    #[serde(default)]
    loyalty_uses_this_turn: u8,
    #[serde(default)]
    loyalty_twice_this_turn: bool,
    evoked: bool,
    #[serde(default)]
    dashed: bool,
    #[serde(default)]
    cast_from_suspend: bool,
    #[serde(default)]
    cast_from_escape: bool,
    #[serde(default)]
    blitzed: bool,
    #[serde(default)]
    warped: bool,
    #[serde(default)]
    impending_counters: u32,
    cast_from_hand: bool,
    /// `#[serde(default)]` so snapshots predating the field deserialize
    /// as `false` (matching the old "not cast via flashback" path).
    #[serde(default)]
    cast_via_flashback: bool,
    #[serde(default)]
    cast_via_mayhem: bool,
    #[serde(default)]
    cast_via_madness: bool,
    #[serde(default)]
    cast_via_waterbend: bool,
    #[serde(default)]
    cast_collected_evidence: bool,
    #[serde(default)]
    cast_from_exile: bool,
    #[serde(default)]
    cast_from_library: bool,
    #[serde(default)]
    cast_from_graveyard: bool,
    #[serde(default)]
    cast_from_command: bool,
    #[serde(default)]
    modes_chosen: Vec<u8>,
    #[serde(default)]
    assimilated_by: Option<CardId>,
    #[serde(default)]
    may_cast_back_from_graveyard: bool,
    chosen_creature_type: Option<CreatureType>,
    #[serde(default)]
    chosen_land_type: Option<LandType>,
    #[serde(default)]
    chosen_number: Option<u32>,
    #[serde(default)]
    chosen_mode: Option<u8>,
    #[serde(default)]
    chosen_card_type: Option<CardType>,
    #[serde(default)]
    echo_paid: bool,
    #[serde(default)]
    pre_effect_controller: Option<u8>,
    #[serde(default)]
    granted_suspend: bool,
    #[serde(default)]
    phased_out_by: Option<CardId>,
    #[serde(default)]
    name_choices_used: u32,
    #[serde(default)]
    chosen_permanent: Option<CardId>,
    #[serde(default)]
    chosen_player: Option<usize>,
    #[serde(default)]
    remembered_amount: Option<i32>,
    #[serde(default)]
    once_per_turn_used: Vec<usize>,
    #[serde(default)]
    exhausted_abilities: Vec<usize>,
    #[serde(default)]
    may_play_until: Option<MayPlayPermission>,
    /// CR 122.1b keyword counters — permanent state (never cleared at
    /// cleanup), so it must survive a snapshot round-trip just like
    /// `counters`. Stored as a `Vec` because `Keyword` can't be a JSON
    /// map key. `#[serde(default)]` so snapshots predating the field
    /// load as empty.
    #[serde(default)]
    keyword_counters: Vec<(Keyword, u32)>,
    /// Until-end-of-turn keyword grants. Cleared at cleanup, but
    /// `power_bonus`/`toughness_bonus` share that lifetime and are
    /// serialized, so a mid-turn snapshot must preserve these too for a
    /// consistent restore. `#[serde(default)]` for back-compat.
    #[serde(default)]
    granted_keywords_eot: Vec<Keyword>,
    /// Grant timestamps for `granted_keywords_eot` (CR 613.7). Same
    /// indices; `#[serde(default)]` for back-compat (missing = 0).
    #[serde(default)]
    granted_keywords_eot_ts: Vec<u64>,
    /// Until-end-of-turn keyword removals (Shadowspear). Shares
    /// `granted_keywords_eot`'s lifetime. `#[serde(default)]` for back-compat.
    #[serde(default)]
    removed_keywords_eot: Vec<Keyword>,
    /// Indefinite keyword removals (Ageless Sentinels).
    #[serde(default)]
    removed_keywords: Vec<Keyword>,
    /// Until-end-of-turn flashback grant (SOS "Flashback"). Shares the
    /// transient lifetime of `granted_keywords_eot`; serialized so a
    /// mid-turn snapshot restores it. `#[serde(default)]` for back-compat.
    #[serde(default)]
    granted_flashback_eot: Option<crate::mana::ManaCost>,
    #[serde(default)]
    granted_harmonize_eot: Option<crate::mana::ManaCost>,
    #[serde(default)]
    granted_jumpstart_eot: bool,
    /// Until-end-of-turn alternative cast cost (Lorehold's miracle {N}).
    /// Shares `may_play_until`'s lifetime. `#[serde(default)]` for
    /// back-compat.
    #[serde(default)]
    granted_alt_cast_cost_eot: Option<crate::mana::ManaCost>,
    /// Conditional may-play surcharge (Mavinda). `#[serde(default)]`.
    #[serde(default)]
    granted_cast_surcharge_eot: Option<(crate::mana::ManaCost, SelectionRequirement)>,
    /// CR 201.3 named card (Pithing Needle / Phyrexian Revoker). Persistent
    /// state; `#[serde(default)]` so older snapshots load as `None`.
    #[serde(default)]
    named_card: Option<String>,
    /// Licid — true while this permanent is an Aura. The restore re-applies
    /// `make_licid_aura` to the freshly-resolved printed card.
    #[serde(default)]
    licid_attached: bool,
    #[serde(default)]
    named_card_2: Option<String>,
    #[serde(default)]
    chosen_names: Vec<String>,
    /// Chosen color (Coldsteel Heart-style mana rocks). `#[serde(default)]`
    /// so older snapshots load as `None`.
    #[serde(default)]
    chosen_color: Option<crate::mana::Color>,
    #[serde(default)]
    chosen_colors: Vec<crate::mana::Color>,
    /// CR 702.33b — the paid "and/or" kicker indices.
    #[serde(default)]
    kicked_options: Vec<u8>,
    /// CR 701.38 goad — players who have goaded this creature.
    /// `#[serde(default)]` so older snapshots load as empty.
    #[serde(default)]
    goaded_by: Vec<usize>,
    #[serde(default)]
    goad_holds: Vec<(usize, GoadHold)>,
    #[serde(default)]
    combat_defenders: Option<Vec<usize>>,
    /// CR 701.37 monstrous flag. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    monstrous: bool,
    /// CR 702.112 renowned flag. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    renowned: bool,
    /// CR 701.64 harnessed designation.
    #[serde(default)]
    harnessed: bool,
    /// CR 701.60 suspected flag. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    suspected: bool,
    /// CR 716 Adventure flags. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    adventuring: bool,
    #[serde(default)]
    on_adventure: bool,
    /// CR 702.183 Omen marker. `#[serde(default)]` so older snapshots load
    /// as `false`.
    #[serde(default)]
    omen_casting: bool,
    /// CR 702.160 prototype marker. `#[serde(default)]` so older snapshots
    /// load as `false`.
    #[serde(default)]
    cast_as_prototype: bool,
    /// CR 702.171 saddled marker. `#[serde(default)]` so older snapshots
    /// load as `false`.
    #[serde(default)]
    saddled: bool,
    /// CR 702.171 — riders that saddled this permanent this turn.
    #[serde(default)]
    saddled_by: Vec<CardId>,
    #[serde(default)]
    crewed_by: Vec<CardId>,
    /// CR 709 split-half marker. `#[serde(default)]` so older snapshots load
    /// as `None`.
    #[serde(default)]
    split_cast: Option<u8>,
    /// CR 603.6e linked-exile state. `exiled_by` powers "return when source
    /// leaves" (Banisher Priest); `exiled_with` powers imprint / linked-exile
    /// reads (Chrome Mox, Isochron Scepter, Keen-Eyed Curator). Persisted so
    /// mid-game name→factory snapshots keep the links. `#[serde(default)]` for
    /// back-compat.
    #[serde(default)]
    exiled_by: Option<ExileLink>,
    #[serde(default)]
    exiled_with: Option<CardId>,
    /// Rod of Absorption's cast-time stamp. `#[serde(default)]`.
    #[serde(default)]
    absorbed_by: Option<CardId>,
    /// CR 603.4 — turn this permanent last entered. `#[serde(default)]` so
    /// older snapshots load as `None`.
    #[serde(default)]
    entered_turn: Option<u32>,
    /// CR 613.7 object timestamp. `#[serde(default)]` so older snapshots
    /// load as 0 (id-order fallback).
    #[serde(default)]
    battlefield_timestamp: u64,
    /// CR 701.35 Detain marker. `#[serde(default)]` so older snapshots load as
    /// `None`.
    #[serde(default)]
    detained_by: Option<usize>,
    /// CR 702.150 Compleated life payment. `#[serde(default)]`.
    #[serde(default)]
    compleated_life_paid: u32,
    /// CR 713.8 melded-component cards. `#[serde(default)]` so older
    /// snapshots load as empty.
    #[serde(default)]
    meld_parts: Vec<CardInstance>,
    /// CR 702.140 merged-component cards. `#[serde(default)]` so older
    /// snapshots load as empty; the union `definition` is rebuilt on load.
    #[serde(default)]
    mutate_stack: Vec<CardInstance>,
    /// Pending mutate-onto target for a mutate spell on the stack.
    #[serde(default)]
    mutate_onto: Option<(CardId, bool)>,
    /// Entrancing Lyre tap-lock: this permanent doesn't untap while the
    /// linked source stays tapped. `#[serde(default)]` for back-compat.
    #[serde(default)]
    untap_locked_by: Option<CardId>,
    /// CR 310.6 Battle protector. `#[serde(default)]` for back-compat.
    #[serde(default)]
    protected_by: Option<usize>,
    /// The permanent whose ability minted this token. `#[serde(default)]`
    /// for back-compat.
    #[serde(default)]
    created_by: Option<CardId>,
    /// Spell-copy riders (haste, sac-at-end-step). `#[serde(default)]`
    /// for back-compat.
    #[serde(default)]
    resolve_riders: Option<(bool, bool)>,
    /// CR 123 stickers, re-applied over `name` on load.
    #[serde(default)]
    stickers: Vec<(crate::sticker::StickerId, u8)>,
    #[serde(default)]
    borrowed_stickers: Vec<crate::sticker::StickerId>,
    /// [`CardInstance::known_to`]; absent in older snapshots (knows nothing).
    #[serde(default)]
    known_to: u8,
    /// [`CardInstance::hand_evidence`]; absent in older snapshots.
    #[serde(default)]
    hand_evidence: u8,
    /// CR 712.11 — the back face was played as itself: front stashed, not `transformed`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    played_as_back: bool,
    /// The definition the other fields apply over, where `name` alone gives
    /// a different one or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_def: Option<crate::def_wire::DefWire>,
    /// The live definition, where the restore above ends on another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live_def: Option<crate::def_wire::DefWire>,
    /// Everything else the instance carries (`card_rest.rs`).
    #[serde(default)]
    rest: crate::card_rest::CardRest,
}

impl serde::Serialize for CardInstance {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        self.wire().serialize(ser)
    }
}

impl CardInstance {
    /// The printed definition a face, sticker or Aura form is stashed over.
    fn stashed_definition(&self) -> Option<&Arc<CardDefinition>> {
        self.face_up_def
            .as_ref()
            .or(self.front_face.as_ref())
            .or(self.unflipped_def.as_ref())
            .or(self.licid_creature_def.as_ref())
            .or(self.prototype_printed.as_ref())
            // CR 123.6 — the unstickered card; the stickers ride along.
            .map(|d| d.unstickered.as_ref().map_or(d, |(d, _)| d))
            .or(self.definition.unstickered.as_ref().map(|(d, _)| d))
    }

    /// The wire form, with the definitions a restore by name would lose: the
    /// restore itself is run and its definition compared.
    fn wire(&self) -> CardInstanceWire {
        use crate::def_wire::{DefWire, is_registered};
        let mut wire = self.wire_by_name();
        let stash = self.stashed_definition();
        if stash.is_none() && is_registered(&self.definition) {
            return wire;
        }
        let base = stash.cloned().unwrap_or_else(|| self.definition.arc());
        if !is_registered(&base) && (stash.is_some() || crate::registry::resolve_card(&wire.name).is_none()) {
            wire.base_def = Some(DefWire(base));
        }
        let restored = CardInstance::from_wire(CardInstanceWire { base_def: wire.base_def.clone(), ..self.wire_by_name() });
        if !restored.is_ok_and(|c| **c.definition == **self.definition) {
            wire.live_def = Some(DefWire(self.definition.arc()));
        }
        wire
    }

    fn wire_by_name(&self) -> CardInstanceWire {
        CardInstanceWire {
            id: self.id,
            // The FRONT name, so the registry can resolve it: a transformed
            // permanent's active definition is the (unregistered) back face.
            name: self.stashed_definition().map_or(self.definition.name, |f| f.name).to_string(),
            owner: self.owner,
            controller: self.controller,
            tapped: self.tapped,
            damage: self.damage,
            summoning_sick: self.summoning_sick,
            power_bonus: self.power_bonus,
            toughness_bonus: self.toughness_bonus,
            perm_power_bonus: self.perm_power_bonus,
            perm_toughness_bonus: self.perm_toughness_bonus,
            counters: self.counters.iter().map(|(k, v)| (*k, *v)).collect(),
            attached_to: self.attached_to,
            attached_to_player: self.attached_to_player,
            soulbond_partner: self.soulbond_partner,
            kicked: self.kicked,
            kicked_options: self.kicked_options.clone(),
            kick_count: self.kick_count,
            squad_count: self.squad_count,
            cast_mana_spent: self.cast_mana_spent,
            cast_x_value: self.cast_x_value,
            cast_discarded_mana_value: self.cast_discarded_mana_value,
            cast_mana_spent_by_color: self.cast_mana_spent_by_color.to_vec(),
            bargained: self.bargained,
            pending_etb_counters: self.pending_etb_counters.clone(),
            spliced_effects: self.spliced_effects.clone(),
            spliced_names: self.spliced_names.clone(),
            encoded_on: self.encoded_on,
            cast_bf_slots: self.cast_bf_slots,
            granted_activated_abilities: self.granted_activated_abilities.clone(),
            granted_statics: self.granted_statics.clone(),
            granted_activated_eot: self.granted_activated_eot.clone(),
            bought_back: self.bought_back,
            entwined: self.entwined,
            cast_condition_held: self.cast_condition_held,
            gift_promised: self.gift_promised,
            bestowed: self.bestowed,
            face_down: self.face_down,
            unlocked_doors: self.unlocked_doors,
            case_solved: self.case_solved,
            class_level: self.class_level,
            face_down_permanent: self.face_up_def.is_some(),
            licid_attached: self.licid_creature_def.is_some(),
            cloaked: self.cloaked,
            turn_up_by_morph_only: self.turn_up_by_morph_only,
            transformed: self.transformed,
            flipped: self.flipped,
            is_token: self.is_token,
            loyalty_uses_this_turn: self.loyalty_uses_this_turn,
            loyalty_twice_this_turn: self.loyalty_twice_this_turn,
            evoked: self.evoked,
            dashed: self.dashed,
            cast_from_suspend: self.cast_from_suspend,
            cast_from_escape: self.cast_from_escape,
            blitzed: self.blitzed,
            warped: self.warped,
            impending_counters: self.impending_counters,
            cast_from_hand: self.cast_from_hand,
            cast_via_flashback: self.cast_via_flashback,
            cast_via_mayhem: self.cast_via_mayhem,
            cast_via_madness: self.cast_via_madness,
            cast_via_waterbend: self.cast_via_waterbend,
            cast_collected_evidence: self.cast_collected_evidence,
            cast_from_exile: self.cast_from_exile,
            cast_from_library: self.cast_from_library,
            cast_from_graveyard: self.cast_from_graveyard,
            cast_from_command: self.cast_from_command,
            modes_chosen: self.modes_chosen.clone(),
            assimilated_by: self.assimilated_by,
            may_cast_back_from_graveyard: self.may_cast_back_from_graveyard,
            chosen_creature_type: self.chosen_creature_type,
            chosen_land_type: self.chosen_land_type,
            chosen_number: self.chosen_number,
            chosen_mode: self.chosen_mode,
            chosen_card_type: self.chosen_card_type.clone(),
            echo_paid: self.echo_paid,
            pre_effect_controller: self.pre_effect_controller,
            granted_suspend: self.granted_suspend,
            phased_out_by: self.phased_out_by,
            name_choices_used: self.name_choices_used,
            chosen_permanent: self.chosen_permanent,
            chosen_player: self.chosen_player,
            remembered_amount: self.remembered_amount,
            once_per_turn_used: self.once_per_turn_used.clone(),
            exhausted_abilities: self.exhausted_abilities.clone(),
            may_play_until: self.may_play_until,
            keyword_counters: self
                .keyword_counters
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
            granted_keywords_eot: self.granted_keywords_eot.clone(),
            granted_keywords_eot_ts: self.granted_keywords_eot_ts.clone(),
            removed_keywords_eot: self.removed_keywords_eot.clone(),
            removed_keywords: self.removed_keywords.clone(),
            granted_flashback_eot: self.granted_flashback_eot.clone(),
            granted_harmonize_eot: self.granted_harmonize_eot.clone(),
            granted_jumpstart_eot: self.granted_jumpstart_eot,
            granted_alt_cast_cost_eot: self.granted_alt_cast_cost_eot.clone(),
            granted_cast_surcharge_eot: self.granted_cast_surcharge_eot.clone(),
            named_card: self.named_card.clone(),
            named_card_2: self.named_card_2.clone(),
            chosen_names: self.chosen_names.clone(),
            chosen_color: self.chosen_color,
            chosen_colors: self.chosen_colors.clone(),
            goaded_by: self.goaded_by.clone(),
            goad_holds: self.goad_holds.clone(),
            combat_defenders: self.combat_defenders.clone(),
            monstrous: self.monstrous,
            renowned: self.renowned,
            harnessed: self.harnessed,
            suspected: self.suspected,
            adventuring: self.adventuring,
            on_adventure: self.on_adventure,
            omen_casting: self.omen_casting,
            cast_as_prototype: self.cast_as_prototype,
            saddled: self.saddled,
            saddled_by: self.saddled_by.clone(),
            crewed_by: self.crewed_by.clone(),
            split_cast: self.split_cast,
            exiled_by: self.exiled_by,
            absorbed_by: self.absorbed_by,
            exiled_with: self.exiled_with,
            entered_turn: self.entered_turn,
            battlefield_timestamp: self.battlefield_timestamp,
            detained_by: self.detained_by,
            compleated_life_paid: self.compleated_life_paid,
            meld_parts: self.meld_parts.clone(),
            mutate_stack: self.mutate_stack.clone(),
            mutate_onto: self.mutate_onto,
            untap_locked_by: self.untap_locked_by,
            created_by: self.created_by,
            protected_by: self.protected_by,
            resolve_riders: self.resolve_riders,
            stickers: self.stickers.clone(),
            borrowed_stickers: self.borrowed_stickers.clone(),
            known_to: self.known_to,
            hand_evidence: self.hand_evidence,
            played_as_back: self.front_face.is_some() && !self.transformed,
            base_def: None,
            live_def: None,
            rest: crate::card_rest::CardRest::of(self),
        }
    }

    fn from_wire(wire: CardInstanceWire) -> Result<Self, String> {
        let def = match wire.base_def {
            Some(d) => d.0,
            None => Arc::new(
                crate::registry::resolve_card(&wire.name).ok_or_else(|| format!("unknown card name: {:?}", wire.name))?,
            ),
        };
        let mut c = CardInstance::new(wire.id, def, wire.owner);
        c.controller = wire.controller;
        c.tapped = wire.tapped;
        c.damage = wire.damage;
        c.summoning_sick = wire.summoning_sick;
        c.power_bonus = wire.power_bonus;
        c.toughness_bonus = wire.toughness_bonus;
        c.perm_power_bonus = wire.perm_power_bonus;
        c.perm_toughness_bonus = wire.perm_toughness_bonus;
        c.counters = wire.counters.into_iter().collect();
        c.attached_to = wire.attached_to;
        c.attached_to_player = wire.attached_to_player;
        c.soulbond_partner = wire.soulbond_partner;
        c.kicked = wire.kicked;
        c.kicked_options = wire.kicked_options;
        c.kick_count = wire.kick_count;
        c.squad_count = wire.squad_count;
        c.cast_mana_spent = wire.cast_mana_spent;
        c.cast_x_value = wire.cast_x_value;
        c.cast_discarded_mana_value = wire.cast_discarded_mana_value;
        c.cast_mana_spent_by_color = wire.cast_mana_spent_by_color.into_iter().collect();
        c.bargained = wire.bargained;
        c.pending_etb_counters = wire.pending_etb_counters.clone();
        c.spliced_effects = wire.spliced_effects.clone();
        c.spliced_names = wire.spliced_names.clone();
        c.encoded_on = wire.encoded_on;
        c.cast_bf_slots = wire.cast_bf_slots;
        c.granted_activated_abilities = wire.granted_activated_abilities;
        c.granted_statics = wire.granted_statics;
        c.granted_activated_eot = wire.granted_activated_eot;
        c.bought_back = wire.bought_back;
        c.entwined = wire.entwined;
        c.cast_condition_held = wire.cast_condition_held;
        c.gift_promised = wire.gift_promised;
        c.bestowed = wire.bestowed;
        c.face_down = wire.face_down;
        // CR 708 — restore a face-down permanent: stash the real definition
        // (resolved from `name`) and swap to the vanilla 2/2 face-down body.
        if wire.face_down_permanent {
            // Set `cloaked` first so the warded face-down body is restored.
            c.cloaked = wire.cloaked;
            c.turn_face_down();
            c.turn_up_by_morph_only = wire.turn_up_by_morph_only;
        }
        // CR 712 — restore a transformed permanent: stash the front, flip the
        // active definition to the back face.
        if wire.transformed
        {
            c.turn_back_face_up();
        } else if wire.played_as_back {
            c.play_back_face();
        }
        // CR 710 — restore a flipped permanent: stash the top, swap the active
        // definition to the flip face.
        if wire.flipped
            && let Some(flip) = c.definition.flip_face.as_ref().map(|f| (**f).clone())
        {
            c.unflipped_def = Some(c.definition.arc());
            c.set_definition(Arc::new(flip));
            c.flipped = true;
        }
        // CR 709.5 — restore a Room permanent's unlocked doors (the live
        // definition is the union of unlocked doors' abilities).
        if wire.unlocked_doors != 0 && c.definition.room.is_some() {
            c.unlocked_doors = wire.unlocked_doors;
            let d = c.definition.room_definition_with(wire.unlocked_doors);
            c.set_definition(Arc::new(d));
        }
        // MKM — restore a solved Case (switch on its "Solved —" abilities).
        if wire.case_solved && c.definition.case.is_some() {
            c.case_solved = true;
            let d = c.definition.case_definition_solved();
            c.set_definition(Arc::new(d));
        }
        // CR 717.2 — Class level round-trips as a plain field (abilities are
        // predicate-gated, so no definition rebuild is needed).
        c.class_level = wire.class_level;
        c.is_token = wire.is_token;
        c.loyalty_uses_this_turn = wire.loyalty_uses_this_turn;
        c.loyalty_twice_this_turn = wire.loyalty_twice_this_turn;
        c.evoked = wire.evoked;
        c.dashed = wire.dashed;
        c.cast_from_suspend = wire.cast_from_suspend;
        c.cast_from_escape = wire.cast_from_escape;
        c.blitzed = wire.blitzed;
        c.warped = wire.warped;
        c.impending_counters = wire.impending_counters;
        c.cast_from_hand = wire.cast_from_hand;
        c.cast_via_flashback = wire.cast_via_flashback;
        c.cast_via_mayhem = wire.cast_via_mayhem;
        c.cast_via_madness = wire.cast_via_madness;
        c.cast_via_waterbend = wire.cast_via_waterbend;
        c.cast_collected_evidence = wire.cast_collected_evidence;
        c.cast_from_exile = wire.cast_from_exile;
        c.cast_from_library = wire.cast_from_library;
        c.cast_from_graveyard = wire.cast_from_graveyard;
        c.cast_from_command = wire.cast_from_command;
        c.modes_chosen = wire.modes_chosen;
        if wire.assimilated_by.is_some() {
            c.assimilated_by = wire.assimilated_by;
        }
        c.chosen_creature_type = wire.chosen_creature_type;
        c.chosen_land_type = wire.chosen_land_type;
        c.chosen_number = wire.chosen_number;
        c.chosen_mode = wire.chosen_mode;
        // CR 614 — re-bake the recorded Siege mode onto the freshly-resolved
        // definition (the name→factory lookup returns the printed card).
        if let Some(idx) = wire.chosen_mode
            && let Some(def) = c.definition.with_mode_applied(idx as usize)
        {
            c.set_definition(Arc::new(def));
        }
        c.chosen_card_type = wire.chosen_card_type;
        c.echo_paid = wire.echo_paid;
        c.pre_effect_controller = wire.pre_effect_controller;
        c.granted_suspend = wire.granted_suspend;
        c.phased_out_by = wire.phased_out_by;
        c.name_choices_used = wire.name_choices_used;
        c.chosen_permanent = wire.chosen_permanent;
        c.chosen_player = wire.chosen_player;
        c.once_per_turn_used = wire.once_per_turn_used;
        c.exhausted_abilities = wire.exhausted_abilities;
        c.may_play_until = wire.may_play_until;
        c.keyword_counters = wire.keyword_counters.into_iter().collect();
        c.granted_keywords_eot = wire.granted_keywords_eot;
        c.granted_keywords_eot_ts = wire.granted_keywords_eot_ts;
        c.removed_keywords_eot = wire.removed_keywords_eot;
        c.removed_keywords = wire.removed_keywords;
        c.granted_flashback_eot = wire.granted_flashback_eot;
        c.granted_harmonize_eot = wire.granted_harmonize_eot;
        c.granted_jumpstart_eot = wire.granted_jumpstart_eot;
        c.granted_alt_cast_cost_eot = wire.granted_alt_cast_cost_eot;
        c.granted_cast_surcharge_eot = wire.granted_cast_surcharge_eot;
        c.named_card = wire.named_card;
        if wire.licid_attached {
            c.make_licid_aura();
        }
        c.named_card_2 = wire.named_card_2;
        if !wire.chosen_names.is_empty() {
            c.chosen_names = wire.chosen_names;
        }
        c.chosen_color = wire.chosen_color;
        c.chosen_colors = wire.chosen_colors;
        c.goaded_by = wire.goaded_by;
        c.goad_holds = wire.goad_holds;
        c.combat_defenders = wire.combat_defenders;
        c.monstrous = wire.monstrous;
        c.renowned = wire.renowned;
        c.harnessed = wire.harnessed;
        c.suspected = wire.suspected;
        c.adventuring = wire.adventuring;
        c.on_adventure = wire.on_adventure;
        c.omen_casting = wire.omen_casting;
        // CR 702.160 — restore a prototype-cast permanent: the name→factory
        // definition is the full (colorless, big) card, so re-apply the
        // prototype cost/color/size that it entered with.
        if wire.cast_as_prototype
            && let Some(proto_def) = c.definition.with_prototype_applied()
        {
            c.prototype_printed = Some(c.definition.arc());
            c.set_definition(Arc::new(proto_def));
            c.cast_as_prototype = true;
        }
        c.saddled = wire.saddled;
        c.saddled_by = wire.saddled_by;
        c.crewed_by = wire.crewed_by;
        c.split_cast = wire.split_cast;
        c.exiled_by = wire.exiled_by;
        c.exiled_with = wire.exiled_with;
        if wire.absorbed_by.is_some() {
            c.absorbed_by = wire.absorbed_by;
        }
        c.remembered_amount = wire.remembered_amount;
        c.entered_turn = wire.entered_turn;
        c.battlefield_timestamp = wire.battlefield_timestamp;
        c.detained_by = wire.detained_by;
        c.compleated_life_paid = wire.compleated_life_paid;
        c.meld_parts = wire.meld_parts;
        c.mutate_stack = wire.mutate_stack;
        c.mutate_onto = wire.mutate_onto;
        if !c.mutate_stack.is_empty() {
            c.rebuild_mutate_definition();
        }
        c.untap_locked_by = wire.untap_locked_by;
        c.created_by = wire.created_by;
        c.protected_by = wire.protected_by;
        c.resolve_riders = wire.resolve_riders;
        if !wire.stickers.is_empty() || !wire.borrowed_stickers.is_empty() {
            c.stickers = wire.stickers;
            c.borrow_stickers(wire.borrowed_stickers);
        }
        c.known_to = wire.known_to;
        c.hand_evidence = wire.hand_evidence;
        if let Some(d) = wire.live_def {
            // Already stickered: only what is under the stickers was skipped.
            let mut def = d.0;
            if c.definition.unstickered.is_some() {
                Arc::make_mut(&mut def).unstickered = c.definition.unstickered.clone();
            }
            c.swap_definition(def);
        }
        wire.rest.restore(&mut c);
        Ok(c)
    }
}

impl<'de> serde::Deserialize<'de> for CardInstance {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        Self::from_wire(CardInstanceWire::deserialize(de)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod cold_group_tests {
    use super::*;

    fn card() -> CardInstance {
        CardInstance::new(CardId(1), CardDefinition { name: "Test", ..Default::default() }, 0)
    }

    /// The [`CardCold`] contract, and the reason the group pays: a clone
    /// shares it, a *read* of a cold field keeps sharing it, a hot-field
    /// write deep-copies `CardData` but only bumps the group's refcount,
    /// and the first cold write unshares exactly once.
    #[test]
    fn cold_group_unshares_only_on_write() {
        let mut a = card();
        let b = a.clone();
        assert!(a.cold.shares_with(&b.cold), "clone shares the cold group");
        assert!(a.goaded_by.is_empty() && a.named_card.is_none());
        assert!(a.cold.shares_with(&b.cold), "a read never unshares");
        a.tapped = true;
        assert!(a.cold.shares_with(&b.cold), "a hot write leaves the group shared");
        a.goaded_by.push(1);
        assert!(!a.cold.shares_with(&b.cold), "the first cold write unshares");
        assert!(b.goaded_by.is_empty(), "the snapshot kept the old group");
    }

    /// The Cleanup wear-off guard and its body come from one list
    /// ([`eot_wear_off`]); this pins that pairing end to end, one write per
    /// shape the macro has — `scalar`, `empty`, `none`.
    #[test]
    fn cleanup_wears_off_each_shape_and_no_ops_on_a_clean_card() {
        let mut a = card();
        let b = a.clone();
        a.clear_end_of_turn_effects();
        assert!(a.cold.shares_with(&b.cold), "a clean card is not written");
        assert!(a.end_of_turn_effects_are_clear());

        let mut a = card();
        a.power_bonus = 3;
        a.granted_flashback_eot = Some(ManaCost::default());
        a.granted_activated_eot.push(ActivatedAbility::default());
        assert!(!a.end_of_turn_effects_are_clear());
        a.clear_end_of_turn_effects();
        assert_eq!(a.power_bonus, 0);
        assert!(a.granted_flashback_eot.is_none());
        assert!(a.granted_activated_eot.is_empty());
        assert!(a.end_of_turn_effects_are_clear());
    }

    /// Every clear site that runs on a turn or zone boundary guards on
    /// `is_empty()`; this pins the read those guards make — an untouched
    /// card answers all of them without unsharing.
    #[test]
    fn a_fresh_card_reads_every_cold_collection_empty() {
        let a = card();
        let b = a.clone();
        assert!(a.spliced_effects.is_empty() && a.spliced_names.is_empty());
        assert!(a.saddled_by.is_empty() && a.crewed_by.is_empty());
        assert!(a.granted_activated_abilities.is_empty() && a.granted_activated_eot.is_empty());
        assert!(a.exhausted_abilities.is_empty() && a.once_per_turn_used.is_empty());
        assert!(a.pending_etb_counters.is_empty());
        assert!(a.cold.shares_with(&b.cold), "the guards' reads leave the group shared");
    }

    /// `cold_written` is the premise the cleanup guards' skip rests on: it
    /// tracks `&mut` reaches at the group, not at the card, and it survives a
    /// clone. The `debug_assert!` on the skip path audits the other
    /// direction on every board the suite and the sweeps deal.
    #[test]
    fn cold_written_tracks_the_group_not_the_card() {
        let mut a = card();
        assert!(!a.cold_written, "a fresh card has never written cold");
        a.tapped = true;
        a.power_bonus = 3;
        assert!(!a.cold_written, "a hot write is not a cold write");
        assert!(a.clone().cold_written == a.cold_written, "the bit clones with the card");

        a.goaded_by.push(1);
        assert!(a.cold_written, "a cold write sets the bit");
        assert!(a.clone().cold_written, "and the clone inherits it");

        // Never cleared: a card that wrote cold once pays the full probe for
        // the rest of the game, which is the conservative direction.
        a.goaded_by.clear();
        assert!(a.cold_written);
        a.clear_end_of_turn_effects();
        assert!(a.end_of_turn_effects_are_clear());
    }

    /// The skipped half still wears off: a cold-resident cleanup field set on
    /// a card whose bit is live is cleared by the same sweep.
    #[test]
    fn cleanup_wears_off_the_cold_half_too() {
        let mut a = card();
        a.granted_keywords_eot.push(Keyword::Flying);
        a.saddled_by.push(CardId(7));
        a.crewed_by.push(CardId(8));
        assert!(a.cold_written);
        assert!(!a.end_of_turn_effects_are_clear());
        a.clear_end_of_turn_effects();
        assert!(a.granted_keywords_eot.is_empty());
        assert!(a.saddled_by.is_empty() && a.crewed_by.is_empty());
        assert!(a.end_of_turn_effects_are_clear());
    }
}
