//! Who the bots are. Each has a name, a face, a way to attack and something to say
//! about how the game goes.
//!
//! A bot is the character its seat is named after ([`by_label`]): that comes along
//! where the game does, into a file, over the network and into the next game. The
//! opponents of an adventure are characters too, with a name of their own.
//!
//! [`crate::server`] seats a bot in character (its `in_character`).

use rand::SeedableRng;
use rand::seq::SliceRandom;

use crate::adventure::{self, Likes};
use crate::game::GameState;
use crate::player::Player;

/// How one plays, beyond how well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Attacks with whatever wouldn't die for nothing, and never minds what comes back.
    Reckless,
    /// Keeps enough at home to block with.
    Careful,
    /// Goes for whoever hurt them last.
    Vengeful,
}

impl Style {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reckless => "Reckless",
            Self::Careful => "Careful",
            Self::Vengeful => "Vengeful",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Reckless => "Attacks whenever it isn't for nothing, and thinks of defense later.",
            Self::Careful => "Keeps something at home to block with.",
            Self::Vengeful => "Goes for whoever hurt them last.",
        }
    }
}

/// Something in a game that one may have a word to say about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Hello,
    /// They took a lot of life off somebody.
    Hits,
    /// Somebody took a lot off them.
    Hurt,
    /// They have a big creature now.
    Big,
    /// Somebody else has.
    TheirBig,
    /// Much of what they had is gone at once.
    Wiped,
    /// They are almost out.
    Low,
    /// Somebody else is.
    TheirLow,
    Won,
    Lost,
}

#[derive(Debug)]
pub struct Character {
    pub name: &'static str,
    /// The card whose art they look like.
    pub face: &'static str,
    pub style: Style,
    pub about: &'static str,
    hello: &'static str,
    won: &'static str,
    lost: &'static str,
}

/// Who somebody is at a table: one of [`CHARACTERS`], or of the adventure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manner {
    pub style: Style,
    /// Their own words, for when it begins and ends.
    own: Option<[&'static str; 3]>,
}

macro_rules! characters {
    ($($name:literal, $face:literal, $style:ident, $about:literal, $hello:literal, $won:literal, $lost:literal;)*) => {
        &[$(Character {
            name: $name, face: $face, style: Style::$style, about: $about, hello: $hello, won: $won, lost: $lost,
        }),*]
    };
}

pub static CHARACTERS: &[Character] = characters![
    "Brakka", "Goblin Guide", Reckless, "First through every door, open or not.",
        "Go go go!", "That was fast. Again?", "Worth it!";
    "Marn", "Wall of Omens", Careful, "Has never lost a game she didn't see coming.",
        "Let's not rush this.", "Patience pays.", "I did not see that coming.";
    "Old Grudge", "Scavenging Ooze", Vengeful, "Remembers what you did in the last game, too.",
        "I remember you.", "Now we're even.", "I will remember this.";
    "Zara Quickstep", "Monastery Swiftspear", Reckless, "Can't sit still, and neither can her cards.",
        "Ready? I've been ready for hours.", "Told you I was quick!", "Too slow this once.";
    "Odette", "Serra Angel", Careful, "Polite, punctual, and hard to get past.",
        "Good luck to you.", "Thank you for the game.", "Beautifully played.";
    "Vesna", "Vengevine", Vengeful, "You can beat her. She comes back.",
        "Be nice, and I'll be nice.", "I always come back.", "I'll be back.";
    "Pip", "Raging Goblin", Reckless, "Small, loud, and running at you.",
        "Hi! Hi! Let's fight!", "Did you see that?! I won!", "Aww. One more!";
    "The Archivist", "Snapcaster Mage", Careful, "Writes down every game. Reads them, too.",
        "I have prepared for this.", "As expected.", "I shall make a note of that.";
    "Count Ilyan", "Vampire Nighthawk", Vengeful, "Charming, until somebody steps on his cape.",
        "Good evening.", "Delicious.", "You have made an enemy tonight.";
    "Torvin", "Hellrider", Reckless, "Knows one plan. It has been working so far.",
        "I attack. That's the plan.", "The plan worked.", "The plan needs work.";
    "Grandma Fern", "Courser of Kruphix", Careful, "Tea first, then the game. Then more tea.",
        "Sit down, dear. Tea?", "Never mind, dear, you did well.", "Well done, dear.";
    "Sable", "Bloodghast", Vengeful, "Says little and forgets nothing.",
        "…", "As it should be.", "This isn't over.";
    "Ruk", "Boros Reckoner", Reckless, "Hits things. Things that hit back are the best.",
        "Hit me. I'll hit back.", "Good hit!", "Good hits. Yours.";
    "Bastian", "Siege Rhino", Careful, "Would rather win late than lose early.",
        "Slow and steady.", "Steady wins it.", "Hm. Too slow.";
    "Morrow", "Gravecrawler", Vengeful, "Has died before, and wasn't pleased.",
        "You look alive. For now.", "Rest in peace.", "Dead again. Typical.";
    "Tock", "Stuffy Doll", Careful, "Wound up this morning. Runs until evening.",
        "Tick.", "Tock.", "Crack.";
];

/// Different ones for a table: the first so many of all of them, in an order that `seed` tells.
pub fn cast(seed: u64) -> Vec<&'static Character> {
    let mut all: Vec<&Character> = CHARACTERS.iter().collect();
    all.shuffle(&mut rand::rngs::StdRng::seed_from_u64(seed ^ 0x0B07));
    all
}

/// A seat's name without what follows it: "Marn: Sigarda (GW)" is "Marn", and "Marn (GW)" too.
fn without_deck(label: &str) -> &str {
    let end = [label.find(": "), label.find(" (")].into_iter().flatten().min();
    &label[..end.unwrap_or(label.len())]
}

/// The one a seat is named after.
pub fn by_label(label: &str) -> Option<&'static Character> {
    let name = without_deck(label);
    CHARACTERS.iter().find(|one| one.name == name)
}

/// How whoever a seat is named after plays: one of these, or of the adventure.
pub fn style_of(label: &str) -> Option<Style> {
    manner(label).map(|manner| manner.style)
}

/// How whoever a bot's seat is named after goes about it.
pub(crate) fn manner(label: &str) -> Option<Manner> {
    if let Some(one) = by_label(label) {
        return Some(Manner { style: one.style, own: Some([one.hello, one.won, one.lost]) });
    }
    let foe = adventure::PLACES.iter().flat_map(|place| &place.foes).find(|foe| foe.name == label)?;
    let style = match foe.likes {
        Likes::Small | Likes::Kin(_) => Style::Reckless,
        Likes::Flying | Likes::Spells => Style::Careful,
        Likes::Big => Style::Vengeful,
    };
    // How it ended for them is on the page of the adventure.
    Some(Manner { style, own: None })
}

/// Turn "Bot", "Bot 2" and "Bot 2: Sigarda (GW)" into one of `cast` each, in their order.
/// Whoever has a name of their own keeps it. All of them get their face.
pub fn sit_down(state: &mut GameState, bots: std::ops::Range<usize>, cast: &[&'static Character]) {
    let mut cast = cast.iter();
    for player in &mut state.players[bots] {
        if let Some(rest) = after_bot(&player.name)
            && let Some(one) = cast.next()
        {
            player.name = format!("{}{rest}", one.name);
        }
        dress(player);
    }
}

/// Give a bot the face of whoever it is, if it has none.
pub(crate) fn dress(player: &mut Player) {
    if let Some(one) = by_label(&player.name)
        && player.look.portrait.is_empty()
    {
        player.look.portrait = one.face.into();
    }
}

/// What comes after a bot's name, if it has none of its own.
fn after_bot(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("Bot")?;
    let rest = match rest.strip_prefix(' ') {
        Some(n) => n.trim_start_matches(|c: char| c.is_ascii_digit()),
        None => rest,
    };
    match rest.chars().next() {
        // "Bot (GW)": the space went with the number that isn't there.
        Some('(') => name.strip_prefix("Bot"),
        None | Some(' ' | ':') => Some(rest),
        _ => None,
    }
}

/// Whom a game against these decks is with: the same ones again in the next game with
/// them, whatever was swapped in between.
pub fn seed_of(state: &GameState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut names: Vec<&str> = state
        .players
        .iter()
        .skip(1)
        .flat_map(|p| p.library.iter().chain(&p.hand).chain(p.command.iter()).chain(p.sideboard.iter()))
        .map(|card| card.definition.name)
        .collect();
    names.sort_unstable();
    let mut hasher = std::hash::DefaultHasher::new();
    names.hash(&mut hasher);
    hasher.finish()
}

impl Manner {
    /// What they say of it, one of a few things that `pick` tells.
    pub(crate) fn line(self, moment: Moment, pick: usize) -> Option<&'static str> {
        use Moment as M;
        use Style::{Careful, Reckless, Vengeful};
        let lines: &[&str] = match (moment, self.own) {
            (M::Hello, Some([hello, ..])) => return Some(hello),
            (M::Won, Some([_, won, _])) => return Some(won),
            (M::Lost, Some([.., lost])) => return Some(lost),
            (M::Won | M::Lost, None) => return None,
            _ => match (moment, self.style) {
                (M::Hello, Reckless) => &["Let's go!"],
                (M::Hello, Careful) => &["Good luck."],
                (M::Hello, Vengeful) => &["Careful what you start."],
                (M::Hits, Reckless) => &["Ha! And there's more!", "Did that hurt?", "Again! Again!"],
                (M::Hits, Careful) => &["That worked out.", "There was an opening.", "I waited for that."],
                (M::Hits, Vengeful) => &["You had that coming.", "Payback.", "Remember this?"],
                (M::Hurt, Reckless) => &["Ow! My turn!", "Is that all?", "Nice hit!"],
                (M::Hurt, Careful) => &["I should have blocked that.", "Noted.", "Ouch. More blockers, then."],
                (M::Hurt, Vengeful) => &["You'll regret that.", "I'll remember that.", "Oh, now it's personal."],
                (M::Big, Reckless) => &["Look at the size of that!", "This one goes first!"],
                (M::Big, Careful) => &["That should hold.", "Now I feel safer."],
                (M::Big, Vengeful) => &["Meet my friend.", "Guess who this is for."],
                (M::TheirBig, Reckless) => &["Big! I'll go around it.", "I want one too!"],
                (M::TheirBig, Careful) => &["That could be a problem.", "I had better be careful now."],
                (M::TheirBig, Vengeful) => &["Don't even think about it.", "Point that somewhere else."],
                (M::Wiped, Reckless) => &["Hey! I was using those!", "More where they came from!"],
                (M::Wiped, Careful) => &["All that work…", "I should have kept some back."],
                (M::Wiped, Vengeful) => &["You will pay for every one of them.", "Big mistake."],
                (M::Low, Reckless) => &["Still standing!", "One more turn is all I need!"],
                (M::Low, Careful) => &["This is getting tight.", "I need to hold on."],
                (M::Low, Vengeful) => &["If I go, you're coming with me.", "Not yet."],
                (M::TheirLow, Reckless) => &["Almost got you!", "One more push!"],
                (M::TheirLow, Careful) => &["Nearly there. No mistakes now.", "It's looking good."],
                (M::TheirLow, Vengeful) => &["Any last words?", "Soon."],
                (M::Won | M::Lost, _) => return None,
            },
        };
        Some(lines[pick % lines.len()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_has_a_name_and_a_face() {
        let foes: Vec<&str> = adventure::PLACES.iter().flat_map(|p| &p.foes).map(|foe| foe.name).collect();
        for (i, one) in CHARACTERS.iter().enumerate() {
            assert!(crate::decklist::find_card(one.face).is_some(), "{}'s face, {}", one.name, one.face);
            // Whole in the narrowest strip, and nobody else's.
            assert!(one.name.chars().count() <= 14 && without_deck(one.name) == one.name, "{}", one.name);
            assert!(!foes.contains(&one.name) && CHARACTERS[..i].iter().all(|other| other.name != one.name), "{}", one.name);
            assert!(!one.name.starts_with("Bot"));
        }
        for style in [Style::Reckless, Style::Careful, Style::Vengeful] {
            assert!(CHARACTERS.iter().filter(|one| one.style == style).count() >= 5, "{style:?}");
        }
    }

    #[test]
    fn bots_become_someone_and_others_stay_who_they_are() {
        let names = ["Ann", "Bot 1: Sigarda (GW)", "Bot 2", "The Horde", "Bot (WU)", "Botho"];
        let players = names.iter().enumerate().map(|(i, name)| Player::new(i, *name)).collect();
        let mut state = GameState::new(players);
        let cast = cast(7);
        assert_eq!(cast.len(), CHARACTERS.len());
        sit_down(&mut state, 1..6, &cast);
        let [a, b, c] = [0, 1, 2].map(|i| cast[i].name);
        let named: Vec<&str> = state.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(named, ["Ann", &format!("{a}: Sigarda (GW)"), b, "The Horde", &format!("{c} (WU)"), "Botho"]);
        assert_eq!(by_label(&state.players[1].name).map(|one| one.name), Some(a));
        assert_eq!(state.players[4].look.portrait, cast[2].face);
        assert!(state.players[0].look.portrait.is_empty() && state.players[5].look.portrait.is_empty());
        // Again, in the next game.
        sit_down(&mut state, 1..6, &cast[5..]);
        assert_eq!(state.players[2].name, b);
        assert!(manner(&state.players[1].name).is_some() && manner("Ann").is_none());
        assert_eq!(manner("Cog").map(|m| m.style), Some(Style::Reckless));
    }
}
