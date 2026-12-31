//! The draft of the day: a set and packs that are the same for everyone, by the
//! date alone. Who has drafted it can give their picks, their deck and how they
//! did as a short code ([`Report`]), and a friend's game reads that by drafting
//! the same packs again. Nothing goes over a server.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;

use crate::boosters::{self, SetCode};
use crate::cube::{CardFactory, card_def};
use crate::draft::{DraftPod, DraftPool, PACK_SIZE, PACKS_PER_SEAT, POD_SIZE, PickAction, basic_land_factory};
use crate::mana::Color;

/// How many cards everyone picks.
pub const PICKS: usize = PACK_SIZE * PACKS_PER_SEAT as usize;
/// How many there are to play.
pub const OPPONENTS: usize = POD_SIZE - 1;
/// What a code begins with. Another number: another way to write it.
const MARK: &str = "D1-";
const LONGEST_NAME: usize = 16;
/// Their cards do things in the draft itself, which picks alone don't tell.
const NOT: [&str; 2] = ["cns", "cn2"];

/// The set of `day`, counted from the first of January 1970. All of them have
/// their turn before one comes again.
pub fn set_of(day: u32) -> SetCode {
    let mut sets: Vec<SetCode> = boosters::sets().iter().map(|one| one.code()).filter(|code| !NOT.contains(&code.as_str())).collect();
    let many = sets.len() as u32;
    sets.shuffle(&mut StdRng::seed_from_u64(u64::from(day / many)));
    sets[(day % many) as usize]
}

/// The draft of `day`, with its first packs open.
pub fn pod(day: u32) -> DraftPod {
    // Far enough apart that one day's second packs aren't another's first.
    DraftPod::seeded(DraftPool::Set(set_of(day)), u64::from(day) << 8)
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

/// "31 December 2026".
pub fn date(day: u32) -> String {
    let leap = |year: u32| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let (mut year, mut left) = (1970, day);
    while left >= 365 + u32::from(leap(year)) {
        left -= 365 + u32::from(leap(year));
        year += 1;
    }
    let days = [31, 28 + u32::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let month = days.iter().position(|days| {
        let here = left < *days;
        left -= if here { 0 } else { *days };
        here
    });
    format!("{} {} {year}", left + 1, MONTHS[month.unwrap_or(0)])
}

/// How the match against one of the others went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Met {
    #[default]
    NotYet,
    Won,
    Lost,
    Drawn,
}

/// What someone made of a day's draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub day: u32,
    pub name: String,
    /// By their places in each pack.
    pub picks: Vec<usize>,
    /// Which of the picks are in the deck, and the basic lands with them.
    pub main: Vec<bool>,
    pub basics: [u8; 5],
    pub record: [Met; OPPONENTS],
}

/// What a [`Report`] is about: the draft again, pick by pick.
#[derive(Debug, Clone)]
pub struct Drafted {
    /// Each pack as it was before the pick.
    pub packs: Vec<Vec<CardFactory>>,
    pub picks: Vec<CardFactory>,
}

impl Report {
    /// `picks` by their places, and the deck by the names of its cards.
    pub fn of(day: u32, name: &str, picks: Vec<usize>, deck: &[CardFactory], record: [Met; OPPONENTS]) -> Option<Self> {
        let name = name.trim().chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        let mut report = Report { day, name, picks, main: Vec::new(), basics: [0; 5], record };
        let mut left: Vec<&str> = deck.iter().map(|make| card_def(*make).name).collect();
        for (count, color) in report.basics.iter_mut().zip(Color::ALL) {
            let basic = card_def(basic_land_factory(color)).name;
            let had = left.len();
            left.retain(|name| *name != basic);
            *count = (had - left.len()).min(31) as u8;
        }
        let drafted = report.draft_again()?;
        report.main = drafted
            .picks
            .iter()
            .map(|pick| left.iter().position(|name| *name == card_def(*pick).name).map(|at| left.swap_remove(at)).is_some())
            .collect();
        Some(report)
    }

    /// The day's draft with these picks. `None`: it isn't one that could be.
    pub fn draft_again(&self) -> Option<Drafted> {
        let mut pod = pod(self.day);
        let mut packs = Vec::with_capacity(PICKS);
        for (at, pick) in self.picks.iter().enumerate() {
            let pack = pod.pack(0).to_vec();
            if *pick >= pack.len() {
                return None;
            }
            packs.push(pack);
            if !pod.advance(0, PickAction::Take(*pick)) && at + 1 < self.picks.len() {
                return None;
            }
        }
        (packs.len() == PICKS).then(|| Drafted { packs, picks: pod.picks.swap_remove(0) })
    }

    /// The deck they built, basic lands last.
    pub fn deck(&self, drafted: &Drafted) -> Vec<CardFactory> {
        let spells = drafted.picks.iter().zip(&self.main).filter(|(_, main)| **main).map(|(pick, _)| *pick);
        let basics = Color::ALL.into_iter().zip(self.basics).flat_map(|(color, n)| vec![basic_land_factory(color); usize::from(n)]);
        spells.chain(basics).collect()
    }

    pub fn times(&self, met: Met) -> usize {
        self.record.iter().filter(|one| **one == met).count()
    }

    /// To give to a friend.
    pub fn code(&self) -> Option<String> {
        let drafted = self.draft_again()?;
        let mut bytes = self.day.to_be_bytes()[1..].to_vec();
        bytes.extend(check(&drafted.picks).to_be_bytes());
        bytes.extend(self.picks.chunks(2).map(|two| (two[0] << 4 | two.get(1).copied().unwrap_or(0)) as u8));
        bytes.extend(self.main.chunks(8).map(|some| some.iter().rev().fold(0u8, |byte, main| byte << 1 | u8::from(*main))));
        let basics = self.basics.iter().fold(0u32, |all, n| all << 5 | u32::from(*n));
        bytes.extend(basics.to_be_bytes());
        let record = self.record.iter().fold(0u16, |all, met| all << 2 | *met as u16);
        bytes.extend(record.to_be_bytes());
        bytes.extend(self.name.as_bytes());
        Some(format!("{MARK}{}", to_text(&bytes)))
    }

    /// `text` has a code in it. `Err`: what is wrong with it.
    pub fn read(text: &str) -> Result<Report, &'static str> {
        const BROKEN: &str = "that isn't a whole code";
        let code = text.split_whitespace().find_map(|word| Some(&word[word.find(MARK)? + MARK.len()..])).ok_or("there is no code in it")?;
        let bytes = from_text(code).ok_or(BROKEN)?;
        let (picks, main) = (PICKS.div_ceil(2), PICKS.div_ceil(8));
        if bytes.len() < 5 + picks + main + 6 {
            return Err(BROKEN);
        }
        let (head, rest) = bytes.split_at(5);
        let (picks, rest) = rest.split_at(picks);
        let (main, rest) = rest.split_at(main);
        let (basics, rest) = rest.split_at(4);
        let (record, name) = rest.split_at(2);
        let basics = u32::from_be_bytes(basics.try_into().unwrap());
        let record = u16::from_be_bytes(record.try_into().unwrap());
        let report = Report {
            day: u32::from_be_bytes([0, head[0], head[1], head[2]]),
            name: String::from_utf8(name.to_vec()).map_err(|_| BROKEN)?.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect(),
            picks: picks.iter().flat_map(|two| [two >> 4, two & 15]).map(usize::from).take(PICKS).collect(),
            main: main.iter().flat_map(|byte| (0..8).map(move |bit| byte >> bit & 1 == 1)).take(PICKS).collect(),
            basics: std::array::from_fn(|i| (basics >> (5 * (4 - i)) & 31) as u8),
            record: std::array::from_fn(|i| match record >> (2 * (OPPONENTS - 1 - i)) & 3 {
                0 => Met::NotYet,
                1 => Met::Won,
                2 => Met::Lost,
                _ => Met::Drawn,
            }),
        };
        let same = report.draft_again().is_some_and(|drafted| check(&drafted.picks).to_be_bytes() == head[3..]);
        if same { Ok(report) } else { Err("it is from another version of the game, which had other packs") }
    }
}

/// Tells other cards apart, or a code that lost a letter.
fn check(cards: &[CardFactory]) -> u16 {
    let names = cards.iter().flat_map(|make| card_def(*make).name.bytes());
    let sum = names.fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    (sum ^ sum >> 16 ^ sum >> 32 ^ sum >> 48) as u16
}

/// Six bits a letter, all of which go in a link or a message.
const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn to_text(bytes: &[u8]) -> String {
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let bits = (0..3).fold(0u32, |bits, i| bits << 8 | u32::from(three.get(i).copied().unwrap_or(0)));
        for i in 0..=three.len() {
            text.push(LETTERS[(bits >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    text
}

pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for four in text.as_bytes().chunks(4) {
        let mut bits = 0u32;
        for i in 0..4 {
            let six = four.get(i).map_or(Some(0), |letter| LETTERS.iter().position(|one| one == letter))?;
            bits = bits << 6 | six as u32;
        }
        let whole = four.len().checked_sub(1).filter(|whole| *whole > 0)?;
        bytes.extend(&bits.to_be_bytes()[1..=whole]);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_has_its_date_and_every_set_its_day() {
        assert_eq!([0, 59, 11_016, 20_818].map(date), ["1 January 1970", "1 March 1970", "29 February 2000", "31 December 2026"]);
        let many = boosters::sets().len() as u32 - NOT.iter().filter(|code| boosters::of(SetCode::new(code).unwrap()).is_some()).count() as u32;
        let first = many * 300;
        let of: std::collections::HashSet<String> = (first..first + many).map(|day| set_of(day).as_str().to_string()).collect();
        assert_eq!(of.len() as u32, many, "each once before one comes again");
    }

    /// Everyone's packs are the same, and a friend sees from the code what was
    /// drafted and how it went.
    #[test]
    fn a_code_tells_the_whole_draft() {
        let names = |cards: &[CardFactory]| cards.iter().map(|make| card_def(*make).name).collect::<Vec<_>>();
        let day = 20_818;
        assert_eq!(names(pod(day).pack(0)), names(pod(day).pack(0)));
        assert_ne!(names(pod(day).pack(0)), names(pod(day + 1).pack(0)));
        let mut mine = pod(day);
        let mut picks = Vec::new();
        loop {
            let pick = crate::draft::bot_pick(mine.pack(0), &mine.picks[0]).unwrap();
            picks.push(pick);
            // Put aside for another day in between.
            if picks.len() == 20 {
                mine = DraftPod::restore(mine.pool_kind, mine.pool.clone(), &mine.save()).unwrap();
            }
            if !mine.advance(0, PickAction::Take(pick)) {
                break;
            }
        }
        let deck = crate::selfplay::draft_deck_build(&mine.picks[0], 1).deck();
        let mut record = [Met::NotYet; OPPONENTS];
        (record[0], record[1], record[6]) = (Met::Won, Met::Lost, Met::Drawn);
        let report = Report::of(day, " Ann\n", picks, &deck, record).unwrap();
        let code = report.code().unwrap();
        assert!(code.len() < 70, "{code}");
        let read = Report::read(&format!("Look: {code} beat that!")).unwrap();
        assert_eq!((&read, read.name.as_str(), read.times(Met::Won)), (&report, "Ann", 1));
        let drafted = read.draft_again().unwrap();
        assert_eq!(names(&drafted.picks), names(&mine.picks[0]));
        let sorted = |cards: &[CardFactory]| {
            let mut names = names(cards);
            names.sort_unstable();
            names
        };
        assert_eq!(sorted(&read.deck(&drafted)), sorted(&deck));
        for (wrong, why) in [
            ("nothing", "there is no code in it"),
            (&code[..40], "that isn't a whole code"),
            (&code.replacen(&code[8..12], "AAAA", 1), "it is from another version of the game, which had other packs"),
        ] {
            assert_eq!(Report::read(wrong), Err(why), "{wrong}");
        }
    }
}
