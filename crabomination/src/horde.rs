//! Horde: one to four players together against an army that plays by itself.
//!
//! The Horde is the last seat of the game, which [`Variant::Horde`] adds to
//! those who play against it. They are one team, take their turns together and
//! share their life. The Horde has no hand and no life: whatever it would lose
//! of that, it loses off the top of its library instead ([`GameState::adjust_life`]),
//! and it draws nothing. For its first turns it waits. From then on, as its main
//! phase begins, cards are turned up from its library until some of them are real
//! cards: the tokens among them enter, and the cards are cast for free
//! ([`GameState::horde_rises`]). Everything it has is hasty and attacks.
//!
//! It is beaten once its library is empty and it has no creatures.
//!
//! [`Variant::Horde`]: crate::variant::Variant::Horde

use std::sync::Arc;

use rand::RngExt;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::card::{
    CardDefinition, CardId, CardInstance, CardType, CreatureType, Keyword, SelectionRequirement as R, StaticAbility, Subtypes,
    TokenDefinition, Zone,
};
use crate::effect::{Selector, StaticEffect};
use crate::game::{GameEvent, GameState};
use crate::mana::Color;
use crate::player::{LossCause, Player};

/// Who is coming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Army {
    #[default]
    Zombies,
    Goblins,
    Vampires,
    Beasts,
    Eldrazi,
}

/// The tokens of an army, and in how many of those each is.
type Tokens = Vec<(TokenDefinition, usize)>;

/// What it is called, and its card in the command zone.
pub const NAME: &str = "The Horde";

impl Army {
    pub const ALL: [Self; 5] = [Self::Zombies, Self::Goblins, Self::Vampires, Self::Beasts, Self::Eldrazi];

    pub fn label(self) -> &'static str {
        match self {
            Self::Zombies => "Zombies",
            Self::Goblins => "Goblins",
            Self::Vampires => "Vampires",
            Self::Beasts => "Beasts",
            Self::Eldrazi => "Eldrazi",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Zombies => "Slow and many, and those that lead them make them all stronger.",
            Self::Goblins => "Small, but there is no end to them.",
            Self::Vampires => "They come from above and drain you.",
            Self::Beasts => "Not many, but each of them is a problem.",
            Self::Eldrazi => "Harmless at first. Be done before the big ones come.",
        }
    }

    /// The card whose art it looks like.
    fn face(self) -> &'static str {
        match self {
            Self::Zombies => "Endless Ranks of the Dead",
            Self::Goblins => "Goblin Warchief",
            Self::Vampires => "Captivating Vampire",
            Self::Beasts => "Ravenous Baloth",
            Self::Eldrazi => "Ulamog, the Infinite Gyre",
        }
    }

    fn tokens(self) -> Tokens {
        use Color::{Black, Green, Red};
        use CreatureType as T;
        let of = |name: &str, (power, toughness): (i32, i32), color: Option<Color>, kind: T, keywords: &[Keyword]| TokenDefinition {
            name: name.into(),
            power,
            toughness,
            colors: color.into_iter().collect(),
            card_types: vec![CardType::Creature],
            subtypes: Subtypes { creature_types: vec![kind], ..Default::default() },
            keywords: keywords.to_vec(),
            ..Default::default()
        };
        match self {
            Self::Zombies => vec![(of("Zombie", (2, 2), Some(Black), T::Zombie, &[]), 9), (of("Zombie", (5, 5), Some(Black), T::Zombie, &[]), 1)],
            Self::Goblins => vec![(of("Goblin", (1, 1), Some(Red), T::Goblin, &[]), 1)],
            Self::Vampires => vec![
                (of("Vampire", (1, 1), Some(Black), T::Vampire, &[Keyword::Lifelink]), 3),
                (of("Vampire", (2, 2), Some(Black), T::Vampire, &[Keyword::Flying]), 2),
            ],
            Self::Beasts => vec![
                (of("Beast", (3, 3), Some(Green), T::Beast, &[]), 5),
                (of("Beast", (4, 4), Some(Green), T::Beast, &[]), 2),
                (of("Wurm", (6, 6), Some(Green), T::Wurm, &[]), 1),
            ],
            Self::Eldrazi => vec![
                (of("Eldrazi Scion", (1, 1), None, T::Eldrazi, &[]), 6),
                (of("Eldrazi Horror", (3, 2), None, T::Eldrazi, &[]), 3),
                (of("Eldrazi", (10, 10), None, T::Eldrazi, &[]), 1),
            ],
        }
    }

    /// How many of ten cards are tokens.
    fn tokens_in_ten(self) -> usize {
        match self {
            Self::Goblins => 6,
            Self::Beasts | Self::Eldrazi => 3,
            _ => 4,
        }
    }

    /// The cards that come with the tokens, each once. None of them needs mana, or
    /// anyone to think, to do what it is there for.
    fn cards(self) -> &'static [&'static str] {
        match self {
            Self::Zombies => &[
                "Infectious Horror", "Vengeful Dead", "Fleshbag Marauder", "Syphon Flesh", "Bad Moon", "Lord of the Accursed",
                "Undead Warchief", "Death Baron", "Lord of the Undead", "Cemetery Reaper", "Nested Ghoul", "Zombie Goliath",
                "Soulless One", "Diregraf Captain", "Diregraf Colossus", "Dread Slaver", "Moan of the Unhallowed",
                "Endless Ranks of the Dead", "Noxious Ghoul", "Geralf's Messenger", "Cruel Edict", "Gravecrawler", "Grave Titan",
                "Army of the Damned",
            ],
            Self::Goblins => &[
                "Raging Goblin", "Mogg Fanatic", "Goblin Chieftain", "Goblin King", "Goblin Warchief", "Goblin Piledriver",
                "Reckless One", "Krenko's Command", "Dragon Fodder", "Hordeling Outburst", "Goblin Rally", "Empty the Warrens",
                "Beetleback Chief", "Goblin Gang Leader", "Siege-Gang Commander", "Goblin Assault", "Goblin Rabblemaster",
                "Krenko, Mob Boss", "Battle Squadron", "Shared Animosity", "Lightning Strike", "Searing Spear", "Goblin Instigator",
                "Volley Veteran",
            ],
            Self::Vampires => &[
                "Vampire Nighthawk", "Stromkirk Captain", "Bloodghast", "Falkenrath Noble", "Malakir Bloodwitch", "Vampire Nocturnus",
                "Captivating Vampire", "Butcher of Malakir", "Legion Lieutenant", "Sanctum Seeker", "Vona, Butcher of Magan",
                "Dusk Legion Zealot", "Bloodlord of Vaasgoth", "Kalitas, Bloodchief of Ghet", "Feast of Blood", "Urge to Feed",
                "Bloodline Keeper", "Olivia Voldaren", "Edgar Markov", "Cruel Edict", "Bad Moon",
            ],
            Self::Beasts => &[
                "Ravenous Baloth", "Enormous Baloth", "Terra Stomper", "Garruk's Packleader", "Carnage Tyrant", "Colossal Dreadmaw",
                "Thundering Spineback", "Charging Monstrosaur", "Regisaur Alpha", "Thragtusk", "Overwhelming Stampede",
                "Rampaging Baloths", "Kalonian Hydra", "Craterhoof Behemoth", "Ghalta, Primal Hunger", "Vigor", "Primal Rage",
                "Beast Within", "Thrashing Brontodon", "Ripjaw Raptor", "Savage Stomp",
            ],
            Self::Eldrazi => &[
                "Kozilek's Predator", "Emrakul's Hatcher", "Awakening Zone", "Call the Scions", "Catacomb Sifter", "From Beyond",
                "Flayer Drone", "Broodwarden", "Kozilek's Channeler", "Reality Smasher", "Thought-Knot Seer", "Hand of Emrakul",
                "Artisan of Kozilek", "Ulamog's Crusher", "Pathrazer of Ulamog", "Bane of Bala Ged", "Breaker of Armies",
                "Barrage Tyrant", "Eldrazi Devastator", "Desolation Twin", "Void Winnower", "It That Betrays",
            ],
        }
    }
}

/// The Horde of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Horde {
    pub seat: usize,
    pub army: Army,
    /// How many turns it has had.
    pub turns: u32,
    /// How many it lets pass first.
    pub waits: u32,
    /// After so many turns of coming, another card comes with each.
    pub grows_every: u32,
    /// Those of its cards that are tokens: the ids from the first to before the
    /// second.
    tokens: (u32, u32),
}

impl Horde {
    /// How many real cards come on its turn number `turn`.
    fn cards_on(&self, turn: u32) -> u32 {
        turn.checked_sub(self.waits + 1).map_or(0, |came| 1 + came / self.grows_every)
    }

    /// How many real cards come on its next turn, or on the one it is on.
    pub fn next(&self, its_turn: bool) -> u32 {
        self.cards_on(self.turns + u32::from(!its_turn))
    }

    /// On which of its turns it comes, counted from here: 1 is its next one, 0 that it
    /// has come. `about_to`: it is on a turn now, and that one's main phase is ahead.
    pub fn comes_in(&self, about_to: bool) -> u32 {
        (self.waits + 1).saturating_sub(self.turns + u32::from(about_to))
    }

    pub(crate) fn is_token(&self, card: CardId) -> bool {
        (self.tokens.0..self.tokens.1).contains(&card.0)
    }
}

/// What the Horde is up against: how many, and with what life each. Its library
/// grows with them, and against Commander decks, which begin with more life, it
/// grows faster. Bots hold out about every other time against all of these.
struct Size {
    library: usize,
    life: i32,
    waits: u32,
    grows_every: u32,
}

impl Size {
    fn against(players: usize, life: i32) -> Self {
        let commander = life > 20;
        let library = if commander { 10 + 20 * players } else { 5 + 10 * players };
        Size {
            library,
            life: life + life / 2 * (players as i32 - 1),
            // Nobody helps whoever is on their own.
            waits: if players == 1 { 4 } else { 3 },
            grows_every: if commander { 5 } else { 6 },
        }
    }
}

/// What everything of the Horde's goes by. It lies in its command zone.
fn standard() -> CardDefinition {
    let all = |keyword| StaticEffect::GrantKeyword {
        applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
        keyword,
    };
    CardDefinition {
        name: NAME,
        card_types: vec![CardType::Vanguard],
        static_abilities: vec![
            StaticAbility { description: "Creatures you control have haste.", effect: all(Keyword::Haste) },
            StaticAbility { description: "Creatures you control attack each combat if able.", effect: all(Keyword::MustAttack) },
        ],
        ..Default::default()
    }
}

impl GameState {
    /// Bring `army` to a game that is about to begin, against everyone in it.
    pub fn raise_horde(&mut self, army: Army) {
        let seat = self.players.len();
        let size = Size::against(seat, self.players[0].starting_life);
        self.players.push(Player::new(seat, NAME));
        let first = self.starting_player.min(seat - 1);
        self.assign_teams(vec![(0..seat).collect(), vec![seat]]).expect("every seat is on one side");
        self.shared_team_turns = true;
        for player in &mut self.players[..seat] {
            player.life = size.life;
            player.starting_life = size.life;
            player.life_at_turn_start = size.life;
        }
        if seat > 1 {
            self.teams[0].shared_life = Some(size.life);
        }
        self.set_starting_player(first);
        self.skip_first_draw = false;

        let tokens = size.library * army.tokens_in_ten() / 10;
        let kinds: Vec<Arc<CardDefinition>> = army
            .tokens()
            .iter()
            .flat_map(|(token, n)| std::iter::repeat_n(Arc::new(crabomination_base::tokens::token_to_card_definition(token)), *n))
            .collect();
        let from = self.next_id;
        let mut library: Vec<CardInstance> =
            (0..tokens).map(|i| CardInstance::new(self.next_id(), Arc::clone(&kinds[i % kinds.len()]), seat)).collect();
        self.horde = Some(Horde {
            seat,
            army,
            turns: 0,
            waits: size.waits,
            grows_every: size.grows_every,
            tokens: (from, self.next_id),
        });
        let horde = &mut self.players[seat];
        horde.look.portrait = army.face().into();
        // What is left of its library is its life.
        (horde.starting_life, horde.life_at_turn_start) = (size.library as i32, size.library as i32);
        let mut rng = self.rng.draw();
        let mut names = army.cards().to_vec();
        names.shuffle(&mut rng);
        let mut cards: Vec<Arc<CardDefinition>> = names
            .iter()
            .cycle()
            .take(size.library - tokens)
            .map(|name| crate::card_registry::lookup_arc_by_name(name).expect("an army's cards are in the catalog"))
            .collect();
        // The big ones come later, on the whole.
        cards.sort_by_cached_key(|card| card.cost.cmc() + rng.random_range(0..5));
        // Which places of the library are theirs.
        let mut real: Vec<bool> = (0..size.library).map(|i| i >= tokens).collect();
        real.shuffle(&mut rng);
        library.shuffle(&mut rng);
        let mut cards = cards.into_iter();
        for real in real {
            let card = match real.then(|| cards.next()).flatten() {
                Some(def) => CardInstance::new(self.next_id(), def, seat),
                None => library.pop().expect("as many tokens as places for them"),
            };
            self.players[seat].library.push(card);
        }
        let standard = CardInstance::new(self.next_id(), standard(), seat);
        self.players[seat].command.push(standard);
        self.offboard_keyword_grants = true;
        self.count_horde();
    }

    /// The seat of the Horde, in a game with one.
    #[inline]
    pub fn horde_seat(&self) -> Option<usize> {
        self.horde.as_ref().map(|horde| horde.seat)
    }

    /// Its library is all the life it has, and its life says so to whoever looks.
    fn count_horde(&mut self) {
        let Some(seat) = self.horde_seat() else { return };
        let left = self.players[seat].library.len() as i32;
        if self.players[seat].life != left {
            self.players[seat].life = left;
        }
    }

    /// The Horde would lose so much life: that many cards go instead, a token among
    /// them for good.
    pub(crate) fn wound_horde(&mut self, amount: u32) {
        let Some(seat) = self.horde_seat() else { return };
        let mut events = Vec::new();
        for _ in 0..amount {
            if self.players[seat].library.is_empty() {
                break;
            }
            let card = self.players[seat].library.remove(0);
            if self.horde.as_ref().is_some_and(|horde| horde.is_token(card.id)) {
                continue;
            }
            let id = card.id;
            if !self.route_to_graveyard(card, &mut events) {
                self.note_milled(seat, id);
                events.push(GameEvent::CardMilled { player: seat, card_id: id });
            }
        }
        self.queue_payment_events(events);
        self.count_horde();
    }

    /// Whether the Horde is beaten, as state-based actions are checked. Its tokens
    /// are nothing outside its library.
    pub(crate) fn horde_is_beaten(&mut self) -> bool {
        let Some(horde) = self.horde.clone() else { return false };
        let seat = horde.seat;
        let stray = |c: &CardInstance| c.owner == seat && horde.is_token(c.id);
        if self.players[seat].graveyard.iter().any(stray) {
            self.players[seat].graveyard.retain(|c| !stray(c));
        }
        if self.players[seat].hand.iter().any(stray) {
            self.players[seat].hand.retain(|c| !stray(c));
        }
        if self.exile.iter().any(stray) {
            self.exile.retain(|c| !stray(c));
        }
        self.count_horde();
        self.players[seat].library.is_empty()
            && !self.stack.iter().any(|item| crate::server::encode::stack_item_controller(item) == seat)
            && !self.battlefield.iter().any(|c| c.controller == seat && c.definition.is_creature())
    }

    /// The Horde's main phase begins. What was put back into its hand comes first.
    pub(crate) fn horde_rises(&mut self, events: &mut Vec<GameEvent>) {
        let seat = self.active_player_idx;
        let Some(horde) = self.horde.as_mut().filter(|horde| horde.seat == seat) else { return };
        horde.turns += 1;
        let horde = horde.clone();
        let mut left = horde.cards_on(horde.turns);
        if left == 0 {
            return;
        }
        let mut coming: Vec<CardInstance> = std::mem::take(&mut *self.players[seat].hand).into_iter().collect();
        while left > 0 && !self.players[seat].library.is_empty() {
            let card = self.players[seat].library.remove(0);
            if horde.is_token(card.id) {
                self.mint_token_onto_battlefield(card.definition.arc(), seat, false, events);
            } else {
                coming.push(card);
                left -= 1;
            }
        }
        // The last one cast is the first to resolve.
        for card in coming.into_iter().rev() {
            let id = card.id;
            self.exile.push(card);
            let cast = match self.aim_free_cast(seat, id) {
                Some(aim) => self.cast_card_aimed(seat, id, Zone::Exile, aim, None, false),
                None => Ok(Vec::new()),
            };
            events.extend(cast.unwrap_or_default());
            // It couldn't be.
            if let Some(at) = self.exile.iter().position(|c| c.id == id) {
                let card = self.exile.remove(at);
                self.route_to_graveyard(card, events);
            }
        }
        self.count_horde();
    }

    /// It is out: whoever held out has won.
    pub(crate) fn horde_falls(&mut self) -> usize {
        let seat = self.horde_seat().expect("only a Horde that is there is beaten");
        self.players[seat].eliminated = true;
        self.players[seat].loss_cause.get_or_insert(LossCause::Other);
        seat
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::game::multi_player_game;
    use crate::variant::Variant;

    /// So many players against `army`, each with a few lands to draw.
    fn against(players: usize, army: Army) -> GameState {
        let mut game = multi_player_game(players);
        crate::game::stock_libraries(&mut game, 10);
        let army = Army::ALL.iter().position(|a| *a == army).unwrap();
        Variant::Horde.set_up(&mut game, army);
        game
    }

    /// The Horde's next main phase, with what it casts resolved.
    fn horde_turn(game: &mut GameState) {
        game.active_player_idx = game.horde_seat().unwrap();
        let mut events = Vec::new();
        game.horde_rises(&mut events);
        while !game.stack.is_empty() {
            game.resolve_top_of_stack().unwrap();
        }
        game.check_state_based_actions();
    }

    #[test]
    fn every_army_is_as_large_as_it_should_be() {
        for army in Army::ALL {
            for players in 1..=4 {
                let game = against(players, army);
                let horde = game.horde.clone().unwrap();
                let library = &game.players[players].library;
                assert_eq!((horde.seat, library.len(), game.players.len()), (players, 5 + 10 * players, players + 1));
                let tokens = library.iter().filter(|c| horde.is_token(c.id)).count();
                assert_eq!(tokens, library.len() * army.tokens_in_ten() / 10, "{}", army.label());
                assert!(library.iter().all(|c| horde.is_token(c.id) || !c.definition.is_land() && c.definition.cost.cmc() > 0));
                let life = 20 + 10 * (players as i32 - 1);
                assert!((0..players).all(|seat| game.effective_life(seat) == life && game.same_team(0, seat)));
                assert_eq!(game.effective_life(players), library.len() as i32);
            }
        }
    }

    #[test]
    fn what_the_horde_would_lose_comes_off_its_library() {
        let mut game = against(2, Army::Zombies);
        let before = game.players[2].library.len();
        game.adjust_life(2, -5);
        game.adjust_life(2, 3);
        game.set_life(2, 1);
        game.add_poison(2, 2, None, &mut Vec::new());
        game.draw_one(2, &mut Vec::new());
        assert_eq!((game.players[2].library.len(), game.players[2].hand.len()), (before - 7, 0));
        assert_eq!(game.effective_life(2), before as i32 - 7);
        // A card is in its graveyard, a token is gone.
        let horde = game.horde.clone().unwrap();
        assert!(game.players[2].graveyard.iter().all(|c| !horde.is_token(c.id)));
        game.adjust_life(2, -1000);
        assert_eq!((game.players[2].library.len(), game.game_over), (0, None));
        game.check_state_based_actions();
        assert!(game.game_over.flatten().is_some_and(|winner| game.same_team(winner, 0)));
    }

    #[test]
    fn it_waits_then_comes_and_everything_it_has_attacks() {
        let mut game = against(1, Army::Goblins);
        assert_eq!(game.horde.as_ref().map(|h| (h.comes_in(false), h.next(false))), Some((5, 0)));
        (0..4).for_each(|_| horde_turn(&mut game));
        assert!(!game.battlefield.iter().any(|c| c.controller == 1));
        let soon = game.horde.as_ref().unwrap();
        assert_eq!((soon.comes_in(false), soon.next(false), soon.comes_in(true)), (1, 1, 0));
        let before = game.players[1].library.len();
        // It has no more cards than it is to get.
        for _ in 0..6 {
            horde_turn(&mut game);
        }
        assert!(game.players[1].library.len() <= before.saturating_sub(6) && game.players[1].hand.is_empty());
        assert_eq!(game.horde.as_ref().map(|h| h.next(false)), Some(2), "it gets stronger");
        let theirs: Vec<CardId> =
            game.battlefield.iter().filter(|c| c.controller == 1 && c.definition.is_creature()).map(|c| c.id).collect();
        assert!(!theirs.is_empty());
        for id in &theirs {
            let keywords = game.computed_permanent(*id).unwrap();
            let keywords = keywords.keywords();
            assert!(keywords.contains(&Keyword::Haste) && keywords.contains(&Keyword::MustAttack));
        }
        game.step = TurnStep::DeclareAttackers;
        assert!(!game.would_accept(crate::game::GameAction::DeclareAttackers(Vec::new())), "they have to");
        // Its library is empty, but not the table.
        game.adjust_life(1, -1000);
        game.check_state_based_actions();
        assert_eq!(game.game_over, None);
        game.battlefield.retain(|c| c.controller != 1);
        game.check_state_based_actions();
        assert_eq!(game.game_over, Some(Some(0)));
    }

    #[test]
    fn whoever_holds_out_loses_together() {
        let mut game = against(3, Army::Eldrazi);
        game.adjust_life(1, -40);
        game.check_state_based_actions();
        assert_eq!(game.game_over, Some(Some(3)));
    }

    #[test]
    fn a_game_against_it_goes_on_after_a_reload() {
        let game = against(2, Army::Vampires);
        let mut kept: GameState = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!((kept.horde.clone(), kept.effective_life(2)), (game.horde.clone(), 25));
        (0..4).for_each(|_| horde_turn(&mut kept));
        assert!(kept.battlefield.iter().any(|c| c.controller == 2) || !kept.players[2].graveyard.is_empty());
    }

    /// How often bots hold out, `HORDE=players,army,commander,games`, and if it is to
    /// be another than there is: `,library,waits,grows_every`, and `,n` without every
    /// n-th token.
    #[test]
    #[ignore = "a measurement"]
    fn how_often_bots_hold_out() {
        use crate::recommend::Pilot;
        use crate::server::EvalWeights;
        let asked = std::env::var("HORDE").unwrap_or_default();
        let asked: Vec<usize> = asked.split(',').filter_map(|n| n.parse().ok()).collect();
        let [players, army, commander, games] = asked[..4] else { return };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                std::thread::Builder::new()
                    .stack_size(crate::server::ENGINE_STACK_BYTES)
                    .spawn_scoped(scope, || {
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= games {
                                break;
                            }
                            let mut state = if commander > 0 {
                                let decks: Vec<_> =
                                    (0..players).map(|seat| crate::pod::target_decks()[(i * 37 + seat * 11) % 200]).collect();
                                crate::pod::build_pod_template(&decks)
                            } else {
                                crate::cube::build_cube_state_for(players)
                            };
                            Variant::Horde.set_up(&mut state, army);
                            if let [library, waits, grows_every, ref fewer @ ..] = asked[4..] {
                                let horde = state.horde.as_mut().unwrap();
                                (horde.waits, horde.grows_every) = (waits as u32, grows_every as u32);
                                let (horde, mut n) = (horde.clone(), 0);
                                state.players[players].library.retain(|card| {
                                    n += usize::from(horde.is_token(card.id));
                                    !horde.is_token(card.id) || fewer.iter().all(|every| n % every > 0)
                                });
                                state.players[players].library.truncate(library);
                                state.count_horde();
                            }
                            let weights = if commander > 0 { EvalWeights::commander() } else { EvalWeights::default().with_fra_fixes() };
                            let pilots = vec![Pilot::Scored(weights); players + 1];
                            let seen = std::cell::Cell::new((0, 0));
                            let mut look = |g: &GameState| seen.set((g.horde.as_ref().unwrap().turns, g.players[players].library.len()));
                            let end = crate::pod::play_pod_game_observed(&state, &pilots, 8000, i as u64, None, None, Some(&mut look));
                            results.lock().unwrap().push((end.winner.map(|w| w != players), seen.get()));
                        }
                    })
                    .unwrap();
            }
        });
        let results = results.into_inner().unwrap();
        let won = results.iter().filter(|r| r.0 == Some(true)).count();
        let open = results.iter().filter(|r| r.0.is_none()).count();
        let turns: u32 = results.iter().map(|r| r.1.0).sum();
        println!("{} {players}: {won} of {} won, {open} open, {} turns", Army::ALL[army].label(), results.len(), turns as usize / results.len());
        println!("{:?}", results.iter().map(|r| r.1).collect::<Vec<_>>());
    }
}
