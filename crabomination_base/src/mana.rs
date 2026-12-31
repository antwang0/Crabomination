use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl Color {
    /// The five colors in WUBRG order. Use this when iterating over all
    /// colors, rather than rebuilding the array at the call site.
    pub const ALL: [Color; 5] = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ];

    /// Single-letter MTG abbreviation (W/U/B/R/G). Used by the cost
    /// label formatter so `{R}` renders as `{R}` rather than `{Red}`,
    /// and by the cube format's color-pair helper.
    pub const fn short_name(self) -> char {
        match self {
            Color::White => 'W',
            Color::Blue => 'U',
            Color::Black => 'B',
            Color::Red => 'R',
            Color::Green => 'G',
        }
    }

    /// The colour as a word: "blue".
    pub const fn word(self) -> &'static str {
        match self {
            Color::White => "white",
            Color::Blue => "blue",
            Color::Black => "black",
            Color::Red => "red",
            Color::Green => "green",
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.short_name())
    }
}

/// A set of colors (subset of WUBRG). Bit-packed five-bit field with
/// `contains` / `insert` / `is_subset_of` helpers. Used by Phase K's
/// color-identity validator for Commander deckbuilding.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorSet(pub u8);

impl ColorSet {
    /// The empty set (colorless).
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All five colors set ("WUBRG").
    pub const fn all() -> Self {
        Self(0b11111)
    }

    pub const fn single(c: Color) -> Self {
        Self(Self::bit_for(c))
    }

    const fn bit_for(c: Color) -> u8 {
        1 << match c {
            Color::White => 0,
            Color::Blue => 1,
            Color::Black => 2,
            Color::Red => 3,
            Color::Green => 4,
        }
    }

    pub fn insert(&mut self, c: Color) {
        self.0 |= Self::bit_for(c);
    }

    /// Generic over `Color` / `&Color` so the `Vec<Color>` readers this
    /// replaced (`colors.contains(&c)`, `.iter().any(|k| set.contains(k))`)
    /// compile unchanged.
    pub fn contains<C: core::borrow::Borrow<Color>>(self, c: C) -> bool {
        self.0 & Self::bit_for(*c.borrow()) != 0
    }

    pub fn remove(&mut self, c: Color) {
        self.0 &= !Self::bit_for(c);
    }

    /// Drop every color (layer 5's `LoseAllColors`).
    pub fn clear(&mut self) {
        self.0 = 0;
    }

    /// Colors in WUBRG order. Deterministic regardless of insertion order,
    /// which is what makes this sound to serialize into a trace.
    pub fn iter(self) -> ColorSetIter {
        ColorSetIter { bits: self.0 }
    }

    pub fn to_vec(self) -> Vec<Color> {
        self.iter().collect()
    }

    /// True iff the two sets share at least one color (CR 702.16b's
    /// protection-from-a-shared-color family, damage-prevention shields).
    pub fn intersects(self, other: ColorSet) -> bool {
        self.0 & other.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }


    /// True iff every color in `self` is also in `other`. Used by
    /// Commander color-identity: a non-commander card is legal iff
    /// `card_identity.is_subset_of(commander_identity)`.
    pub fn is_subset_of(self, other: ColorSet) -> bool {
        self.0 & !other.0 == 0
    }

    /// Union of two sets.
    pub fn union(self, other: ColorSet) -> ColorSet {
        ColorSet(self.0 | other.0)
    }

    /// Number of colors in the set.
    pub fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// CR 105.2a — true iff this set is exactly one color. Used by
    /// effects that key on "monocolored objects" (e.g. Painter's
    /// Servant, monochrome charms).
    pub fn is_monocolored(self) -> bool {
        self.len() == 1
    }

    /// CR 105.2b — true iff this set is two or more colors. Used by
    /// "multicolored" matters effects (Naya Charm, Brokers Charm,
    /// Maelstrom Wanderer variants).
    pub fn is_multicolored(self) -> bool {
        self.len() >= 2
    }

    /// CR 105.2c — true iff this set has no colors. Note: "colorless"
    /// is not a color (CR 105.4) — this is just a tag for objects that
    /// are colored by nothing. Mirrors `is_empty()` with an explicit
    /// rules-anchored name; both are kept for readability at the call
    /// site.
    pub fn is_colorless(self) -> bool {
        self.0 == 0
    }
}

/// WUBRG letters ("UR", "WUBRG"), or "colorless" for the empty set — the
/// form a player reads a colour identity in (the derived `Debug` prints the
/// bit field, `ColorSet(10)`).
impl fmt::Display for ColorSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("colorless");
        }
        self.iter().try_for_each(|c| write!(f, "{c}"))
    }
}

impl FromIterator<Color> for ColorSet {
    fn from_iter<I: IntoIterator<Item = Color>>(iter: I) -> Self {
        let mut s = Self::empty();
        for c in iter {
            s.insert(c);
        }
        s
    }
}

impl<'a> FromIterator<&'a Color> for ColorSet {
    fn from_iter<I: IntoIterator<Item = &'a Color>>(iter: I) -> Self {
        iter.into_iter().copied().collect()
    }
}

impl Extend<Color> for ColorSet {
    fn extend<I: IntoIterator<Item = Color>>(&mut self, iter: I) {
        for c in iter {
            self.insert(c);
        }
    }
}

impl IntoIterator for ColorSet {
    type Item = Color;
    type IntoIter = ColorSetIter;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for &ColorSet {
    type Item = Color;
    type IntoIter = ColorSetIter;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Allocation-free WUBRG-order walk over a [`ColorSet`].
#[derive(Debug, Clone)]
pub struct ColorSetIter {
    bits: u8,
}

impl Iterator for ColorSetIter {
    type Item = Color;
    fn next(&mut self) -> Option<Color> {
        if self.bits == 0 {
            return None;
        }
        let idx = self.bits.trailing_zeros();
        self.bits &= self.bits - 1;
        Some(Color::ALL[idx as usize])
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.bits.count_ones() as usize;
        (n, Some(n))
    }
}

impl ExactSizeIterator for ColorSetIter {}

/// A single symbol in a mana cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaSymbol {
    /// One mana of a specific color.
    Colored(Color),
    /// {n} mana of any type.
    Generic(u32),
    /// {C}: must be paid with colorless mana specifically.
    Colorless(u32),
    /// {A/B}: pay with either color.
    Hybrid(Color, Color),
    /// {C/P}: pay the colored cost or 2 life.
    Phyrexian(Color),
    /// {A/B/P}: pay either color or 2 life (CR 107.4f — Lukka's {R/G/P},
    /// Nahiri's {R/W/P}). Mana value 1; counts as both colors for color
    /// identity.
    PhyrexianHybrid(Color, Color),
    /// {n/C}: monocolored hybrid — pay either {n} generic mana or one
    /// mana of the given color (e.g. {2/R}). Mana value is `n`
    /// (CR 202.3f). Used by the SOS "Archaic" Avatar cycle.
    MonoHybrid(u32, Color),
    /// {C/W}: colorless hybrid — pay one colorless mana ({C}) or one mana of
    /// the given color. Mana value 1 (Ulalek, Fused Atrocity).
    ColorlessHybrid(Color),
    /// {S}: pay with mana from a snow source.
    Snow,
    /// {X}: variable cost determined at cast time.
    X,
}

/// The full mana cost of a card or ability (e.g. {3}{W}{W} for Serra Angel).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaCost {
    pub symbols: Vec<ManaSymbol>,
}

/// What a card's text asks of the mana spent on it, which its payer meets when it can (CR 601.2g).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AskedMana {
    /// "If at least three red mana was spent" (CR 702.137), in WUBRG order.
    pub colors: [u8; 5],
    /// "… three mana of the same color", whichever it is.
    pub one_color: u8,
    /// "If {C} was spent".
    pub colorless: u8,
    /// "For each {S} spent" (CR 107.4h).
    pub snow: bool,
    /// "Unless two or more colors of mana were spent".
    pub few_colors: bool,
}

impl ManaCost {
    /// One {N} in front for all the generic there is: how a cost is written.
    pub fn gather_generic(&mut self) {
        let generic = self.symbols.iter().map(|s| if let ManaSymbol::Generic(n) = s { *n } else { 0 }).sum();
        self.symbols.retain(|s| !matches!(s, ManaSymbol::Generic(_)));
        if generic > 0 {
            self.symbols.insert(0, ManaSymbol::Generic(generic));
        }
    }

    /// This cost with `n` of its generic mana demanded as `pip`s.
    pub fn with_generic_as(&self, pip: ManaSymbol, n: u32) -> Option<ManaCost> {
        if n == 0 {
            return Some(self.clone());
        }
        let mut symbols = self.symbols.clone();
        let generic = symbols.iter_mut().find_map(|s| match s {
            ManaSymbol::Generic(g) if *g >= n => Some(g),
            _ => None,
        })?;
        *generic -= n;
        symbols.extend(std::iter::repeat_n(pip, n as usize));
        symbols.retain(|s| *s != ManaSymbol::Generic(0));
        Some(ManaCost { symbols })
    }

    /// This cost with `asked` mana of each color among what pays it: hybrid pips
    /// first, then generic. `None` when it already is, or can't be.
    pub fn with_colors_spent(&self, asked: [u8; 5]) -> Option<ManaCost> {
        let mut symbols = self.symbols.clone();
        let mut changed = false;
        for (i, c) in Color::ALL.into_iter().enumerate() {
            let has = symbols.iter().filter(|s| **s == ManaSymbol::Colored(c)).count();
            for _ in has..asked[i] as usize {
                changed = true;
                if let Some(pip) = symbols.iter_mut().find(|s| matches!(s, ManaSymbol::Hybrid(a, b) if *a == c || *b == c)) {
                    *pip = ManaSymbol::Colored(c);
                    continue;
                }
                let n = symbols.iter_mut().find_map(|s| match s {
                    ManaSymbol::Generic(n) if *n > 0 => Some(n),
                    _ => None,
                })?;
                *n -= 1;
                symbols.push(ManaSymbol::Colored(c));
            }
        }
        symbols.retain(|s| *s != ManaSymbol::Generic(0));
        changed.then_some(ManaCost { symbols })
    }

    pub fn new(symbols: Vec<ManaSymbol>) -> Self {
        Self { symbols }
    }

    /// CR 107.4 / 202.2 — how many of the cost's mana symbols are `color`
    /// (a hybrid or Phyrexian symbol of that color counts once): Baron Helmut
    /// Zemo's "fifteen or more black mana symbols among their mana costs".
    pub fn pips_of(&self, color: Color) -> u32 {
        self.symbols
            .iter()
            .filter(|s| match s {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::MonoHybrid(_, c)
                | ManaSymbol::ColorlessHybrid(c) => *c == color,
                ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => *a == color || *b == color,
                _ => false,
            })
            .count() as u32
    }

    /// CR 107.4 — how many colored mana symbols the cost has (hybrid and
    /// Phyrexian ones included, each counted once): Omnath, Locus of All's
    /// "three or more colored mana symbols".
    pub fn colored_symbol_count(&self) -> u32 {
        self.symbols
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    ManaSymbol::Colored(_)
                        | ManaSymbol::Hybrid(..)
                        | ManaSymbol::Phyrexian(_)
                        | ManaSymbol::PhyrexianHybrid(..)
                        | ManaSymbol::MonoHybrid(..)
                        | ManaSymbol::ColorlessHybrid(_)
                )
            })
            .count() as u32
    }

    /// Mana value (formerly converted mana cost): sum of all pip values.
    /// CR 107.4f — does this cost contain a Phyrexian mana symbol?
    /// ("a spell with {H} in its mana cost" — Rage Extractor.)
    /// CR 107.4e — a hybrid pip of any sort (Phyrexian hybrid ones too).
    pub fn has_hybrid(&self) -> bool {
        self.symbols.iter().any(|s| {
            matches!(s, ManaSymbol::Hybrid(..) | ManaSymbol::MonoHybrid(..) | ManaSymbol::PhyrexianHybrid(..))
        })
    }

    pub fn has_phyrexian(&self) -> bool {
        self.symbols.iter().any(|s| {
            matches!(s, ManaSymbol::Phyrexian(_) | ManaSymbol::PhyrexianHybrid(_, _))
        })
    }

    pub fn cmc(&self) -> u32 {
        self.symbols
            .iter()
            .map(|s| match s {
                ManaSymbol::Colored(_) => 1,
                ManaSymbol::Generic(n) => *n,
                ManaSymbol::Colorless(n) => *n,
                ManaSymbol::Hybrid(_, _) => 1,
                ManaSymbol::Phyrexian(_) => 1,
                ManaSymbol::PhyrexianHybrid(_, _) => 1,
                // CR 202.3f: monocolored hybrid MV is the generic amount.
                ManaSymbol::MonoHybrid(n, _) => *n,
                ManaSymbol::ColorlessHybrid(_) => 1,
                ManaSymbol::Snow => 1,
                ManaSymbol::X => 0, // X is 0 everywhere except on the stack
            })
            .sum()
    }

    /// True if this cost contains any X symbols.
    pub fn has_x(&self) -> bool {
        self.symbols.iter().any(|s| matches!(s, ManaSymbol::X))
    }

    /// Number of *distinct* colors referenced by this cost. Hybrid pips
    /// (`{W/B}`) contribute both halves; Phyrexian pips (`{B/P}`) contribute
    /// their colored half. Generic / Colorless / Snow / X return 0.
    /// Used by `SelectionRequirement::Multicolored` / `Colorless` and any
    /// Converge-style payoff that wants to peek at the printed pip set.
    pub fn distinct_colors(&self) -> u32 {
        let mut seen = [false; 5];
        let idx = |c: Color| match c {
            Color::White => 0,
            Color::Blue => 1,
            Color::Black => 2,
            Color::Red => 3,
            Color::Green => 4,
        };
        for s in &self.symbols {
            match s {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    seen[idx(*c)] = true;
                }
                ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                    seen[idx(*a)] = true;
                    seen[idx(*b)] = true;
                }
                ManaSymbol::MonoHybrid(_, c) | ManaSymbol::ColorlessHybrid(c) => {
                    seen[idx(*c)] = true;
                }
                _ => {}
            }
        }
        seen.iter().filter(|b| **b).count() as u32
    }

    /// Render this cost Oracle-style (`{2}{W}{B}`, `{X}{R}{R}`) for client cost
    /// labels and the server's `format_mana_cost_for_label`. A free cost
    /// renders as `{0}`, never the empty string.
    pub fn summary(&self) -> String {
        if self.symbols.is_empty() {
            return "{0}".into();
        }
        let mut s = String::new();
        for sym in &self.symbols {
            match sym {
                ManaSymbol::Generic(n) => s.push_str(&format!("{{{n}}}")),
                ManaSymbol::Colorless(n) => {
                    for _ in 0..*n {
                        s.push_str("{C}");
                    }
                }
                ManaSymbol::Colored(col) => {
                    s.push_str(&format!("{{{}}}", color_pip_letter(*col)));
                }
                ManaSymbol::Hybrid(a, b) => {
                    s.push_str(&format!(
                        "{{{}/{}}}",
                        color_pip_letter(*a),
                        color_pip_letter(*b),
                    ));
                }
                ManaSymbol::Phyrexian(c) => {
                    s.push_str(&format!("{{{}/P}}", color_pip_letter(*c)));
                }
                ManaSymbol::PhyrexianHybrid(a, b) => {
                    s.push_str(&format!(
                        "{{{}/{}/P}}",
                        color_pip_letter(*a),
                        color_pip_letter(*b),
                    ));
                }
                ManaSymbol::MonoHybrid(n, c) => {
                    s.push_str(&format!("{{{}/{}}}", n, color_pip_letter(*c)));
                }
                ManaSymbol::ColorlessHybrid(c) => {
                    s.push_str(&format!("{{C/{}}}", color_pip_letter(*c)));
                }
                ManaSymbol::Snow => s.push_str("{S}"),
                ManaSymbol::X => s.push_str("{X}"),
            }
        }
        s
    }

    /// One entry per coloured mana symbol, in printed order — `{3}{U}{U}{B}`
    /// yields `[U, U, B]` (Charmed Pendant). Hybrids count once, as their first
    /// colour; Phyrexian pips as their colour. An iterator, not a `Vec`,
    /// because most callers only count or accumulate and the allocation showed
    /// up in `encode_card_object` (0.58 % of an actor when changed) — the same
    /// device as [`color_set`](Self::color_set) over `colors()`.
    pub fn colored_symbols(&self) -> impl Iterator<Item = Color> + '_ {
        self.symbols.iter().filter_map(|s| match s {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => Some(*c),
            ManaSymbol::Hybrid(a, _) | ManaSymbol::PhyrexianHybrid(a, _) => Some(*a),
            ManaSymbol::MonoHybrid(_, c) | ManaSymbol::ColorlessHybrid(c) => Some(*c),
            _ => None,
        })
    }

    /// Returns the set of colors present in this mana cost.
    pub fn colors(&self) -> Vec<Color> {
        self.color_set().to_vec()
    }

    /// The same answer as [`colors`](Self::colors) without the allocation.
    /// Prefer it: the `Vec` form was the engine's fifth-largest source of
    /// `RawVec::grow_one`, and every consumer only ever asks `contains` or
    /// iterates.
    pub fn color_set(&self) -> ColorSet {
        let mut result = ColorSet::empty();
        for s in &self.symbols {
            match s {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => result.insert(*c),
                ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                    result.insert(*a);
                    result.insert(*b);
                }
                ManaSymbol::MonoHybrid(_, c) | ManaSymbol::ColorlessHybrid(c) => result.insert(*c),
                _ => {}
            }
        }
        result
    }

    /// Whether sources of `have`'s colours cover every coloured pip: a hybrid
    /// pip needs either half (CR 107.4e), not both as [`color_set`](Self::color_set) reads it.
    pub fn colors_coverable_by(&self, have: ColorSet) -> bool {
        self.symbols.iter().all(|s| match s {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => have.contains(*c),
            ManaSymbol::Hybrid(a, b) | ManaSymbol::PhyrexianHybrid(a, b) => {
                have.contains(*a) || have.contains(*b)
            }
            ManaSymbol::MonoHybrid(_, c) | ManaSymbol::ColorlessHybrid(c) => have.contains(*c),
            _ => true,
        })
    }

    /// Return a copy of this cost with X symbols replaced by Generic(x_value).
    pub fn with_x_value(&self, x_value: u32) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .map(|s| match s {
                    ManaSymbol::X => ManaSymbol::Generic(x_value),
                    other => *other,
                })
                .collect(),
        }
    }

    /// Return a copy of this cost with `n` more generic pips — the CR 601.2f
    /// cost increases (Exiled Doomsayer's morph tax). `n == 0` is a no-op.
    pub fn plus_generic(&self, n: u32) -> ManaCost {
        if n == 0 {
            return self.clone();
        }
        let mut symbols = self.symbols.clone();
        symbols.push(ManaSymbol::Generic(n));
        ManaCost { symbols }
    }

    /// Both costs together, generic first ("incorporates {R}").
    pub fn plus(&self, more: &ManaCost) -> ManaCost {
        let (mut generic, mut rest) = (0, Vec::new());
        for s in self.symbols.iter().chain(&more.symbols) {
            match s {
                ManaSymbol::Generic(n) => generic += n,
                other => rest.push(*other),
            }
        }
        let x = rest.iter().take_while(|s| **s == ManaSymbol::X).count();
        if generic > 0 {
            rest.insert(x, ManaSymbol::Generic(generic));
        }
        ManaCost { symbols: rest }
    }

    /// `with_x_value`, but each point of X becomes a coloured pip of `color`
    /// — CR 601.2g's "spend only [colour] mana on X" (Atalya, Samite Master).
    pub fn with_x_value_colored(&self, x_value: u32, color: Color) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .flat_map(|s| match s {
                    ManaSymbol::X => vec![ManaSymbol::Colored(color); x_value as usize],
                    other => vec![*other],
                })
                .collect(),
        }
    }

    /// Every `{color}` pip as `{color/P}`, and every hybrid pip one of whose
    /// halves is `color` as `{A/B/P}` — K'rrik's "for each {B} in a cost"
    /// (2019-08-23 ruling: a {B/R} paid as {B} may be paid with life).
    pub fn phyrexianize_all(&mut self, color: Color) {
        for s in &mut self.symbols {
            match *s {
                ManaSymbol::Colored(c) if c == color => *s = ManaSymbol::Phyrexian(c),
                ManaSymbol::Hybrid(a, b) if a == color || b == color => *s = ManaSymbol::PhyrexianHybrid(a, b),
                _ => {}
            }
        }
    }

    /// The first `{color}` pip as `{color/P}`; false when there is none.
    pub fn phyrexianize_one(&mut self, color: Color) -> bool {
        match self.symbols.iter_mut().find(|s| **s == ManaSymbol::Colored(color)) {
            Some(s) => {
                *s = ManaSymbol::Phyrexian(color);
                true
            }
            None => false,
        }
    }

    /// Every generic pip as that many pips of `color` — a cost that may be
    /// paid only with `color` mana (Throne of Eldraine's draw ability).
    pub fn generic_as(&self, color: Color) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .flat_map(|s| match s {
                    ManaSymbol::Generic(n) => vec![ManaSymbol::Colored(color); *n as usize],
                    other => vec![*other],
                })
                .collect(),
        }
    }

    /// CR 609.4b — "mana of any type can be spent": as [`Self::colored_as_generic`], and {C} too. {X} stays to be chosen.
    pub fn payable_with_any_type(&self) -> ManaCost {
        let mut out = self.colored_as_generic();
        for s in &mut out.symbols {
            if let ManaSymbol::Colorless(n) = *s {
                *s = ManaSymbol::Generic(n);
            }
        }
        out
    }

    /// CR 609.4b — any mana may be spent as though it were mana of any color:
    /// every pip a color would pay takes one mana of any kind. {C}, {S} and
    /// {X} keep their own demands (a color is not colorless or snow).
    pub fn colored_as_generic(&self) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .map(|s| match *s {
                    ManaSymbol::Colored(_)
                    | ManaSymbol::Hybrid(..)
                    | ManaSymbol::Phyrexian(_)
                    | ManaSymbol::PhyrexianHybrid(..)
                    | ManaSymbol::MonoHybrid(..)
                    | ManaSymbol::ColorlessHybrid(_) => ManaSymbol::Generic(1),
                    other => other,
                })
                .collect(),
        }
    }

    /// CR 609.4b — `color` mana may be spent as though it were mana of any
    /// color: each colored pip of another color also takes `color` (a hybrid
    /// pip with it), Phyrexian ones too. Generic pips already take it.
    pub fn colored_payable_by(&self, color: Color) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .map(|s| match *s {
                    ManaSymbol::Colored(c) if c != color => ManaSymbol::Hybrid(c, color),
                    ManaSymbol::Phyrexian(c) if c != color => ManaSymbol::PhyrexianHybrid(c, color),
                    other => other,
                })
                .collect(),
        }
    }

    /// CR 609.4b — `color` mana may be spent as though it were mana of any color and other
    /// mana only as though it were colorless (Celestial Dawn): every coloured pip is one of
    /// `color`'s, a hybrid pip's generic half staying open to anything.
    pub fn colored_only_by(&self, color: Color) -> ManaCost {
        ManaCost {
            symbols: self
                .symbols
                .iter()
                .map(|s| match *s {
                    ManaSymbol::Colored(_) | ManaSymbol::Hybrid(..) => ManaSymbol::Colored(color),
                    ManaSymbol::Phyrexian(_) | ManaSymbol::PhyrexianHybrid(..) => ManaSymbol::Phyrexian(color),
                    ManaSymbol::MonoHybrid(n, _) => ManaSymbol::MonoHybrid(n, color),
                    ManaSymbol::ColorlessHybrid(_) => ManaSymbol::ColorlessHybrid(color),
                    other => other,
                })
                .collect(),
        }
    }

    /// Total generic mana ({1}, {2}, …) in this cost — the portion Convoke /
    /// Improvise / Waterbend helpers may pay (CR 702.52 / 701.67).
    pub fn generic_total(&self) -> u32 {
        self.symbols
            .iter()
            .map(|s| match s {
                ManaSymbol::Generic(n) => *n,
                _ => 0,
            })
            .sum()
    }

    /// Add `amount` generic pips to this cost (a state-defined additional
    /// generic cost — `ActivatedAbility::generic_cost_value`).
    pub fn add_generic(&mut self, amount: u32) {
        if amount > 0 {
            self.symbols.push(ManaSymbol::Generic(amount));
        }
    }

    /// Subtract `amount` from this cost's Generic pips, in order, clamping at
    /// zero; other pips are untouched (CR 601.2f / 118.7a: a reduction can't
    /// reduce a coloured or X pip). Returns the reduction actually applied, so
    /// callers can stop once the cost is floored.
    pub fn reduce_generic(&mut self, amount: u32) -> u32 {
        let mut remaining = amount;
        let mut applied = 0u32;
        let mut new_syms = Vec::with_capacity(self.symbols.len());
        for sym in &self.symbols {
            match sym {
                ManaSymbol::Generic(n) if remaining > 0 => {
                    let drained = remaining.min(*n);
                    remaining -= drained;
                    applied += drained;
                    let kept = n - drained;
                    if kept > 0 {
                        new_syms.push(ManaSymbol::Generic(kept));
                    }
                }
                other => new_syms.push(*other),
            }
        }
        self.symbols = new_syms;
        applied
    }

    /// Reduce this cost by another whole mana cost, color included
    /// (CR 702.48 Offering — "paying the difference in mana costs … Mana cost
    /// includes color."). Each colored pip in `other` removes one matching
    /// colored pip here; everything else (generic/colorless/hybrid/Phyrexian/
    /// snow, plus colored pips with no match) folds into a generic reduction.
    pub fn reduce_by_cost(&mut self, other: &ManaCost) -> u32 {
        let mut generic_pool = 0u32;
        for sym in &other.symbols {
            match sym {
                ManaSymbol::Colored(c) => {
                    if let Some(pos) = self
                        .symbols
                        .iter()
                        .position(|s| matches!(s, ManaSymbol::Colored(sc) if sc == c))
                    {
                        self.symbols.remove(pos);
                    } else {
                        generic_pool += 1;
                    }
                }
                ManaSymbol::Generic(n) | ManaSymbol::Colorless(n) => generic_pool += *n,
                ManaSymbol::Hybrid(..)
                | ManaSymbol::Phyrexian(_)
                | ManaSymbol::PhyrexianHybrid(..)
                | ManaSymbol::MonoHybrid(..)
                | ManaSymbol::ColorlessHybrid(_)
                | ManaSymbol::Snow => generic_pool += 1,
                ManaSymbol::X => {}
            }
        }
        self.reduce_generic(generic_pool)
    }
}

/// A "spend this mana only to …" restriction on certain mana sources (the
/// Strixhaven school dorks and lands: Hydro-Channeler, Great Hall of the
/// Biblioplex). Such mana lives in a separate pool bucket and pays only for
/// what the restriction permits — see [`ManaPool::pay_for_spell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpendRestriction {
    /// "Spend this mana only to cast [color] creature spells" (Oyaminartok).
    CreatureSpellOfColor(Color),
    /// "… only to cast spells that weren't in your starting deck."
    NotFromStartingDeck,
    /// "Spend this mana only to cast instant and sorcery spells."
    InstantSorceryOnly,
    /// "Spend this mana only to cast an instant or sorcery spell or to gain
    /// a Class level" (Sorcerer Class). Reads `SpellKind::class_level`.
    InstantSorceryOrClassLevel,
    /// "Spend this mana only to cast an instant or sorcery spell or a kicked
    /// spell" (Volshe Tideturner). Reads `SpellKind::kicked`.
    InstantSorceryOrKicked,
    /// "Spend this mana only to cast artifact spells or activate
    /// abilities of artifacts." (Power Depot, Mishra's Workshop kin.)
    ArtifactOnly,
    /// "Spend this mana only to cast artifact spells" (Mishra's Workshop,
    /// Castle Doom) — not an artifact's ability.
    ArtifactSpellsOnly,
    /// "Spend this mana only to activate abilities of artifact sources"
    /// (Steelswarm Operator's {U}{U}).
    ArtifactAbilitiesOnly,
    /// "Spend this mana only to cast an artifact spell or activate an
    /// ability" (Guidelight Optimizer) — any source's ability.
    ArtifactSpellsOrAbilities,
    /// "Spend this mana only to cast a creature spell of the chosen
    /// type, and that spell can't be countered." (Cavern of Souls.)
    /// Spending it stamps the cast uncounterable via
    /// [`PaymentSideEffects::spent_restrictions`].
    CreatureOfTypeUncounterable(crate::card::CreatureType),
    /// "Spend this mana only to cast [type] spells" (Voldaren Estate, Giada,
    /// Eldrazi Temple): a Kindred spell of the type counts (CR 308.3).
    CreatureOfType(crate::card::CreatureType),
    /// "Spend this mana only to cast a creature spell of [type]" (The
    /// Seedcore; Unclaimed Territory and Secluded Courtyard's chosen type) —
    /// `CreatureOfType` limited to creature spells.
    CreatureSpellOfType(crate::card::CreatureType),
    /// "…a creature spell of [type] or activate an ability of a creature or
    /// creature card of [type]" (Secluded Courtyard's chosen type).
    CreatureOfTypeOrItsAbility(crate::card::CreatureType),
    /// "…a creature spell of the chosen type or a legendary creature spell"
    /// (The Ringhart Crest).
    CreatureOfTypeOrLegendaryCreature(crate::card::CreatureType),
    /// "Spend this mana only to cast [A], [B], and/or [C] spells" — the
    /// several-type sibling of `CreatureOfType` (Master of Dark Rites:
    /// Vampire, Cleric, and/or Demon). A shorter list repeats a type. Unlike
    /// `CreatureOfType` a Kindred noncreature spell of a listed type counts.
    CreatureOfAnyTypes([crate::card::CreatureType; 3]),
    /// "Spend this mana only to cast instant, sorcery, [A], and [B] spells"
    /// (Séance Board: Demon and Spirit). A Kindred spell of a listed type
    /// counts, as for `CreatureOfAnyTypes`.
    InstantSorceryOrTypes([crate::card::CreatureType; 2]),
    /// "Spend this mana only to activate abilities of land sources."
    /// (Sunken Citadel.)
    LandAbilitiesOnly,
    /// "Spend this mana only to cast a creature spell." (Ancient Ziggurat.)
    CreatureOnly,
    /// "Spend this mana only to cast creature or enchantment spells." (Open the Omenpaths.)
    CreatureOrEnchantment,
    /// A rider that marks the spell it funds — "whenever you cast [a spell]
    /// using mana produced by [this]" (Barracks of the Thousand). Freely
    /// spendable; read by `Predicate::CastWithMarkedMana` with the same mark
    /// index (0..8), so Barracks' mana never answers Gilanra's rider.
    MarksCast(u8),
    /// `CreatureOnly` made by a creature (Inga and Esika's granted ability):
    /// restricted mana skips the pool's creature provenance, so a payment's
    /// spent count of this one is added to the creature-mana tally instead.
    CreatureOnlyFromCreature,
    /// "Spend this mana only to cast creature spells or activate abilities
    /// of creatures." (Castle Garenbrig.)
    CreatureSpellsOrAbilities,
    /// "Spend this mana only to activate abilities of creature sources"
    /// (Shang-Chi, Master of Kung Fu).
    CreatureAbilitiesOnly,
    /// "This mana can't be spent to cast a nonartifact spell." (Powerstone
    /// tokens, CR 111.10q — abilities and artifact casts are fine.)
    NoNonartifactSpells,
    /// "Spend this mana only to activate abilities." (Omen Hawker.) Funds
    /// any ability activation regardless of the source's card type.
    AbilitiesOnly,
    /// "Spend this mana only to cast your commander" (Queen's Diamond):
    /// `SpellKind::commander`, spells only.
    CommanderSpellsOnly,
    /// "Only to cast spells with flashback from a graveyard" (Altar of the Lost).
    FlashbackSpellFromGraveyard,
    /// "Only to cast the last card exiled with this" (Ice Cauldron): `SpellKind::card`.
    OnlyCard(u32),
    /// "Spend this mana only to cast Lesson spells." (Hermitic Herbalist.)
    LessonSpellsOnly,
    /// "Spend this mana only to cast a Lesson or Shrine spell" (White Lotus
    /// Hideout).
    LessonOrShrineSpellsOnly,
    /// "Spend this mana only to cast a spell with devoid." (Corrupted
    /// Crossroads.)
    DevoidSpellsOnly,
    /// "Spend this mana only to foretell cards or cast spells that have
    /// foretell." (Niko Defies Destiny's chapter II.) Reads
    /// `SpellKind.foretell`, set for a spell with a foretell cost and on the
    /// foretell special action's {2}.
    ForetellOnly,
    /// "Spend this mana only to foretell a card from your hand or cast an
    /// instant or sorcery spell" (Karfell Harbinger): the foretell special
    /// action's {2} (`SpellKind.foretell_action`) or an instant/sorcery cast —
    /// not a foretold card cast later.
    ForetellActionOrInstantSorcery,
    /// "If that mana is spent on an instant or sorcery spell, that spell
    /// can't be countered." (Boseiju, Who Shelters All.) Unrestricted spend;
    /// funding an instant/sorcery stamps the cast uncounterable like
    /// `CreatureOfTypeUncounterable`.
    InstantSorceryUncounterable,
    /// "Spend this mana only to cast an Equipment spell or activate an equip
    /// ability." (Freya Crescent.) Approximated as any ability of an Equipment.
    EquipmentOnly,
    /// "Spend this mana only to cast a colorless spell or to activate an
    /// ability." (Sage of the Unknowable.)
    ColorlessSpellsOrAbilities,
    /// "Spend this mana only to cast colorless spells." (Shrine of the
    /// Forsaken Gods.) No abilities.
    ColorlessSpellsOnly,
    /// "Spend this mana only to cast spells with mana value 5 or greater or
    /// spells with {X} in their mana costs." (Troyan, Gutsy Explorer.)
    HighMvOrX,
    /// "Spend this mana only to cast spells with exactly three colors"
    /// (Meeting of the Five).
    ThreeColorSpells,
    /// "Spend this mana only to pay cumulative upkeep costs" (Snowfall,
    /// Adarkar Unicorn). Reads `SpellKind::cumulative_upkeep`.
    CumulativeUpkeepOnly,
    /// "Spend this mana only to cast spells with mana value 4 or greater"
    /// (Ashling, Rimebound). Reads `SpellKind::mana_value`.
    SpellManaValueAtLeast4,
    /// "Spend this mana only on costs that contain {X}." (Elementalist's
    /// Palette.) Reads `SpellKind::has_x`.
    XCostsOnly,
    /// "Spend this mana only to cast a Dragon spell or an Omen spell."
    /// (Maelstrom of the Spirit Dragon.)
    DragonOrOmenSpell,
    /// "Spend this mana only to cast Omen spells." (Tarkir Omenpath.)
    OmenSpell,
    /// "Spend this mana only to cast an enchantment spell, unlock a door, or
    /// turn a permanent face up." (Creeping Peeper.) Only the enchantment-spell
    /// half is enforced; the ability halves aren't gated.
    EnchantmentSpell,
    /// "Only to cast an enchantment spell, unlock a door, or turn a permanent
    /// face up" (Creeping Peeper).
    EnchantmentDoorOrFaceUp,
    /// "Only to pay a disturb cost or cast an instant or sorcery spell"
    /// (Unblinking Observer).
    InstantSorceryOrDisturb,
    /// "This mana can't be spent to pay generic mana costs." (Jegantha, the
    /// Wellspring.) Any payment may use it, but only for its own color's
    /// colored pips: `pay_for_spell` caps it at that pip count. `allows` is
    /// false — it never funds a payment as a whole.
    NotGeneric,
    /// "Spend this mana only to cast a multicolored spell." (Pillar of the
    /// Paruns.) Matches a spell with two or more colors.
    MulticoloredSpell,
    /// "Spend this mana only to cast a spell that's one or more colors
    /// without {X} in its mana cost." (Titans' Nest.) A colored spell always
    /// has a colored pip, so `mana_value > 0` is what tells a cast from the
    /// empty [`SpellKind::default`] no restricted mana may fund.
    ColoredSpellWithoutX,
    /// "Spend this mana only to cast planeswalker spells." (Interplanar Beacon.)
    PlaneswalkerSpellsOnly,
    /// "Spend this mana only to cast a noncreature spell." (The Emperor of
    /// Palamecia.) The complement of `CreatureOnly`; an ability activation
    /// isn't a spell, so it doesn't qualify either.
    NoncreatureSpellsOnly,
    /// "Spend this mana only to cast legendary spells." (Untaidake, the Cloud
    /// Keeper.)
    LegendarySpell,
    /// "Spend this mana only to cast a legendary spell, and that spell can't
    /// be countered." (Delighted Halfling.) The legendary twin of
    /// [`CreatureOfTypeUncounterable`](Self::CreatureOfTypeUncounterable):
    /// a real restriction *plus* the rider, so it carries a label and
    /// `note_cast_payment_riders` stamps the cast.
    LegendarySpellUncounterable,
    /// "Spend this mana only to cast Room spells and unlock doors." (Smoky
    /// Lounge.)
    RoomSpellsOrDoors,
    /// "Spend this mana only to cast face-down spells or to turn creatures
    /// face up." (Tin Street Gossip.)
    FaceDownSpellsOrTurnFaceUp,
    /// "Spend this mana only to turn permanents face up." (Overgrown Zealot.)
    /// `FaceDownSpellsOrTurnFaceUp` without the face-down cast.
    TurnFaceUpOnly,
    /// "If that mana is spent on a creature spell, it gains haste until end of
    /// turn." (Generator Servant.) Unrestricted spend; funding a creature
    /// stamps the pending-haste rider like `InstantSorceryUncounterable`.
    CreatureHaste,
    /// "When you spend this mana to cast a Dragon creature spell, it gains
    /// haste until end of turn." (Carnelian Orb of Dragonkind.) The
    /// Dragon-only `CreatureHaste`; unrestricted spend.
    DragonCreatureHaste,
    /// "When you spend this mana to cast a Dragon creature spell, it enters
    /// with an additional +1/+1 counter on it and gains hexproof until your
    /// next turn." (Jade Orb of Dragonkind.) Unrestricted spend.
    DragonCreatureCounterHexproof,
    /// "When you spend this mana to cast a Dragon creature spell, you gain 2
    /// life." (Scaled Nurturer.) Unrestricted spend; the trigger goes on the
    /// stack above the spell it funded.
    DragonCreatureGainTwo,
    /// "When you spend this mana to cast a Dragon creature spell, scry 2."
    /// (Lapis Orb of Dragonkind.) Unrestricted spend; the scry trigger goes
    /// on the stack above the spell it funded.
    DragonCreatureScryTwo,
    /// "Whenever you cast a permanent spell using mana produced by [this],
    /// discover X, where X is that spell's mana value." (Tecutlan, the Searing
    /// Rift.) Unrestricted spend; one discover trigger per funding pip.
    PermanentSpellDiscover,
    /// "When that mana is spent to cast a creature spell that shares a
    /// creature type with your commander, scry 1." (Path of Ancestry.)
    /// Unrestricted spend; the shared-type check and the trigger live in
    /// `GameState::note_commander_mana_riders`.
    CommanderTypeScry,
    /// "If you spend this mana to cast your commander, it enters with a
    /// number of additional +1/+1 counters on it equal to the number of
    /// times it's been cast from the command zone this game." (Opal Palace.)
    /// Unrestricted spend; the counters ride the cast card's
    /// `pending_etb_counters`.
    CommanderCastCounters,
    /// "When you spend this mana to cast your commander, scry X, where X is
    /// the number of times it's been cast from the command zone this game."
    /// (Study Hall.) Unrestricted spend; the scry trigger goes on the stack
    /// above the commander it funded, as Path of Ancestry's does.
    CommanderCastScry,
    /// "When you spend this mana to cast an instant or sorcery spell with mana
    /// value 3 or less, you may exile that spell instead of putting it into
    /// its owner's graveyard as it resolves." (Forger's Foundry.) Unrestricted
    /// spend; the funded spell is stamped `exile_with_on_resolve`.
    SmallInstantSorceryExileInstead,
    /// "When that mana is spent to cast a red instant or sorcery spell, copy
    /// that spell and you may choose new targets for the copy." (Pyromancer's
    /// Goggles.) Unrestricted spend; the copy trigger goes on the stack above
    /// the spell it funded, one per rider pip.
    RedInstantSorceryCopy,
    /// "When that mana is spent to cast an instant or sorcery spell, copy that
    /// spell and you may choose new targets for the copy." (Primal
    /// Wellspring.) The any-color sibling of `RedInstantSorceryCopy`.
    InstantSorceryCopy,
    /// Sunken Palace's rider: "When you spend this mana to cast a spell or
    /// activate an ability, copy that spell or ability. You may choose new
    /// targets for the copy." Permits every payment.
    SpellOrAbilityCopy,
    /// "Spend this mana only to cast a spell from your graveyard." (Lord of
    /// the Forsaken.) Reads [`SpellKind::from_graveyard`].
    SpellFromGraveyard,
    /// "Spend this mana only to cast spells from exile." (Interdimensional
    /// Web Watch.) Reads [`SpellKind::from_exile`].
    SpellFromExile,
    /// "Spend this mana only to cast monocolored spells of that color"
    /// (Throne of Eldraine). The color is the source's chosen one, bound when
    /// the mana is made (`ManaPayload::RestrictedToChosenColorMono`).
    MonocoloredSpellOf(Color),
    /// "Spend this mana only to cast outlaw spells or activate abilities of
    /// outlaw sources" (Discreet Retreat): an Assassin, Mercenary, Pirate,
    /// Rogue or Warlock spell, or an ability of a source with one of those
    /// types in any zone. `SpellKind::creature_types` is filled only for a
    /// creature or Kindred object, which is exactly what can carry one.
    OutlawSpellsOrAbilities,
    /// "Spend this mana only to cast a Cleric, Rogue, Warrior, or Wizard spell
    /// or to activate an ability of a Cleric, Rogue, Warrior, or Wizard" (Base
    /// Camp) — the party types (CR 700.8), read as `OutlawSpellsOrAbilities`.
    PartySpellsOrAbilities,
    /// "Spend this mana only to cast an Assassin spell or a spell that has
    /// freerunning, or to activate an ability of an Assassin source"
    /// (Brotherhood Headquarters).
    AssassinOrFreerunning,
    /// "Spend this mana only to cast spells you don't own" (Thieving
    /// Varmint) — `SpellKind::not_owned`, filled by `spell_kind_for`.
    SpellsYouDontOwn,
    /// "Spend this mana only to cast Aura and/or Equipment spells."
    /// (Codsworth, Handy Helper.) Spells only — an equip ability is not one.
    AuraOrEquipmentSpells,
    /// "Spend this mana only to cast a Knight or Equipment spell."
    /// (Tournament Grounds.) A Kindred Knight or a changeling counts.
    KnightOrEquipmentSpells,
    /// "Spend this mana only to cast Dwarf, Equipment, and Saga spells"
    /// (Fíli and Kíli, Joyous).
    DwarfEquipmentOrSagaSpells,
    /// "Spend this mana only to cast creature spells with no abilities"
    /// (Jasmine Boreal of the Seven). Read off the printed card.
    CreatureSpellWithNoAbilities,
    /// "Spend this mana only to cast Mount or Vehicle spells." (Intrepid
    /// Stablemaster.) Spells only; a changeling spell is a Mount.
    MountOrVehicleSpells,
    /// "Spend this mana only to cast a Pilot or Vehicle spell." (Mech
    /// Hangar.) Spells only; a changeling spell is a Pilot.
    PilotOrVehicleSpells,
    /// "If this mana is spent to cast a creature spell, that creature enters
    /// with an additional +1/+1 counter on it." (Biophagus.) Unrestricted
    /// spend; one counter per funding pip rides the cast card's
    /// `pending_etb_counters` (CR 106.6a).
    CreatureCastCounter,
    /// "If that mana is spent to cast a non-Human creature spell, that
    /// creature enters with an additional +1/+1 counter on it." (Animal
    /// Attendant.) `CreatureCastCounter` for a creature spell that isn't a
    /// Human (a changeling is one); unrestricted spend.
    NonHumanCreatureCastCounter,
    /// "If that mana is spent on a multicolored creature spell, that creature
    /// enters with an additional +1/+1 counter on it" (Guildmages' Forum).
    /// `CreatureCastCounter` gated on two or more colors; unrestricted spend.
    MulticoloredCreatureCastCounter,
    /// "If that mana is spent on a creature spell, it gains riot" (Domri,
    /// Chaos Bringer's +1). Unrestricted spend; each funding pip queues one
    /// riot instance on the cast card, read as it enters (CR 702.136a-b).
    CreatureGainsRiot,
    /// "Spend this mana only to cast a [type] spell or activate an ability of
    /// a [type]" for either of two types (Gallifrey Council Chamber: Time
    /// Lord or Alien). Changelings and Kindred spells and sources count.
    CreatureOfEitherTypeOrItsAbility(crate::card::CreatureType, crate::card::CreatureType),
    /// "Spend this mana only to cast spells" (Klauth, Troyan, Thieving
    /// Varmint, Rootcoil Creeper): any spell, no activated ability.
    SpellsOnly,
    /// "Spend this mana only to cast [type] spells or activate abilities of
    /// [type]s" (Flamebraider, Smokebraider, Primal Beyond: Elemental) — any
    /// spell or source with the type, a Kindred one included (CR 308.3);
    /// `CreatureOfTypeOrItsAbility` is the creature-only wording.
    TypeSpellOrItsAbility(crate::card::CreatureType),
    /// [`TypeSpellOrItsAbility`](Self::TypeSpellOrItsAbility) for colorless
    /// ones only — "colorless Eldrazi spells or … abilities of colorless
    /// Eldrazi" (Eldrazi Temple).
    ColorlessTypeSpellOrItsAbility(crate::card::CreatureType),
    /// "Spend this mana only to cast kicked spells" (Elfhame Druid). Reads
    /// `SpellKind::kicked`.
    KickedSpellsOnly,
    /// "Spend this mana only to activate power-up abilities" (Quinjet
    /// Technician, CR 702.193). Reads `SpellKind::power_up`.
    PowerUpOnly,
    /// "This mana can't be spent to cast spells from your hand" (Vhal,
    /// Candlekeep Researcher). Reads `SpellKind::from_hand`; abilities and
    /// casts from any other zone may spend it.
    NotSpellsFromHand,
    /// "Spend this mana only to cast a spell from anywhere other than your
    /// hand" (Mm'menon, the Right Hand): `NotSpellsFromHand` without abilities.
    SpellsNotFromHand,
    /// "Spend this mana only to cast artifact or creature spells" (Geosurge).
    ArtifactOrCreatureSpells,
    /// "…only to cast creature spells with mana value 4 or greater or creature
    /// spells with {X} in their mana costs" (Helga, Skittish Seer).
    CreatureSpellMv4OrX,
    /// "…only to cast an Elemental spell or a Chandra planeswalker spell"
    /// (Chandra's Embercat). Every Chandra planeswalker is named "Chandra…".
    ElementalOrChandraPlaneswalker,
}

impl SpendRestriction {
    /// "creature spells", what the mana may pay for; "" for a rare one.
    pub fn words(&self) -> &'static str {
        use SpendRestriction as S;
        match self {
            S::InstantSorceryOnly => "instants and sorceries",
            S::CreatureOnly | S::CreatureHaste => "creature spells",
            S::ArtifactOnly => "artifacts",
            S::ArtifactSpellsOnly => "artifact spells",
            S::ArtifactAbilitiesOnly => "abilities of artifacts",
            S::AbilitiesOnly => "abilities",
            S::NoncreatureSpellsOnly => "noncreature spells",
            S::XCostsOnly => "costs with {X}",
            S::PlaneswalkerSpellsOnly => "planeswalker spells",
            S::LegendarySpell => "legendary spells",
            S::CreatureSpellsOrAbilities => "creatures and their abilities",
            S::CreatureAbilitiesOnly => "abilities of creatures",
            S::TurnFaceUpOnly => "turning a permanent face up",
            S::SpellFromGraveyard => "spells from your graveyard",
            S::MulticoloredSpell => "multicolored spells",
            S::LandAbilitiesOnly => "abilities of lands",
            S::KickedSpellsOnly => "kicked spells",
            S::EquipmentOnly => "Equipment",
            S::CumulativeUpkeepOnly => "cumulative upkeep",
            S::CommanderSpellsOnly => "your commander",
            S::ColorlessSpellsOrAbilities => "colorless spells and their abilities",
            S::SpellsOnly => "spells",
            S::SpellFromExile => "spells from exile",
            S::NotSpellsFromHand | S::SpellsNotFromHand => "spells not from your hand",
            S::PowerUpOnly => "power-up abilities",
            _ => "",
        }
    }
}

impl SpendRestriction {
    /// Short human-readable clause for the client's floated-mana HUD
    /// ("only creature spells"). Riders that don't actually restrict spending
    /// return `None`.
    pub fn label(self) -> Option<&'static str> {
        Some(match self {
            SpendRestriction::InstantSorceryOnly => "only instants and sorceries",
            SpendRestriction::InstantSorceryOrClassLevel => "only instants, sorceries and Class levels",
            SpendRestriction::InstantSorceryOrKicked => "only instants, sorceries and kicked spells",
            SpendRestriction::KickedSpellsOnly => "only kicked spells",
            SpendRestriction::PowerUpOnly => "only power-up abilities",
            SpendRestriction::NotSpellsFromHand => "not spells cast from hand",
            SpendRestriction::SpellsNotFromHand => "only spells cast from outside your hand",
            SpendRestriction::ArtifactOrCreatureSpells => "only artifact or creature spells",
            SpendRestriction::CreatureSpellMv4OrX => "only creature spells with MV 4+ or {X}",
            SpendRestriction::ElementalOrChandraPlaneswalker => "only Elemental or Chandra planeswalker spells",
            SpendRestriction::ArtifactOnly => "only artifacts",
            SpendRestriction::ArtifactSpellsOnly => "only artifact spells",
            SpendRestriction::ArtifactAbilitiesOnly => "only abilities of artifacts",
            SpendRestriction::ArtifactSpellsOrAbilities => "only artifact spells or abilities",
            SpendRestriction::CreatureOfTypeUncounterable(_)
            | SpendRestriction::CreatureSpellOfType(_) => "only creatures of the chosen type",
            SpendRestriction::CreatureOfTypeOrItsAbility(_) => {
                "only creatures of the chosen type and their abilities"
            }
            SpendRestriction::CreatureOfTypeOrLegendaryCreature(_) => {
                "only creatures of the chosen type or legendary creatures"
            }
            SpendRestriction::OutlawSpellsOrAbilities => "only outlaws and their abilities",
            SpendRestriction::PartySpellsOrAbilities => {
                "only Clerics, Rogues, Warriors, Wizards and their abilities"
            }
            SpendRestriction::AssassinOrFreerunning => "only Assassins, freerunning spells and Assassin abilities",
            SpendRestriction::SpellsYouDontOwn => "only spells you don't own",
            SpendRestriction::CreatureOfType(_) => "only spells of the chosen type",
            SpendRestriction::CreatureOfAnyTypes(_) => "only spells of the listed creature types",
            SpendRestriction::InstantSorceryOrTypes(_) => {
                "only instants, sorceries and spells of the listed creature types"
            }
            SpendRestriction::LandAbilitiesOnly => "only abilities of lands",
            SpendRestriction::CreatureOnly | SpendRestriction::CreatureOnlyFromCreature => "only creature spells",
            SpendRestriction::CreatureSpellOfColor(_) => "only creature spells of one color",
            SpendRestriction::NotFromStartingDeck => "only spells from outside your starting deck",
            SpendRestriction::CreatureOrEnchantment => "only creature or enchantment spells",
            SpendRestriction::CreatureSpellsOrAbilities => "only creatures and their abilities",
            SpendRestriction::CreatureAbilitiesOnly => "only abilities of creatures",
            SpendRestriction::NoNonartifactSpells => "not on nonartifact spells",
            SpendRestriction::AbilitiesOnly => "only activated abilities",
            SpendRestriction::SpellsOnly => "only spells",
            SpendRestriction::FlashbackSpellFromGraveyard => "only spells with flashback cast from a graveyard",
            SpendRestriction::OnlyCard(_) => "only the card exiled with it",
            SpendRestriction::LessonSpellsOnly => "only Lesson spells",
            SpendRestriction::CommanderSpellsOnly => "only to cast your commander",
            SpendRestriction::LessonOrShrineSpellsOnly => "only Lesson or Shrine spells",
            SpendRestriction::DevoidSpellsOnly => "only devoid spells",
            SpendRestriction::ForetellOnly => "only to foretell or cast foretell spells",
            SpendRestriction::ForetellActionOrInstantSorcery => "only to foretell or cast instants and sorceries",
            SpendRestriction::EquipmentOnly => "only Equipment",
            SpendRestriction::AuraOrEquipmentSpells => "only Aura and Equipment spells",
            SpendRestriction::KnightOrEquipmentSpells => "only Knight and Equipment spells",
            SpendRestriction::DwarfEquipmentOrSagaSpells => "only Dwarf, Equipment, and Saga spells",
            SpendRestriction::CreatureSpellWithNoAbilities => "only creature spells with no abilities",
            SpendRestriction::MountOrVehicleSpells => "only Mount and Vehicle spells",
            SpendRestriction::PilotOrVehicleSpells => "only Pilot and Vehicle spells",
            SpendRestriction::CreatureOfEitherTypeOrItsAbility(..) => {
                "only spells and abilities of the two listed creature types"
            }
            SpendRestriction::TypeSpellOrItsAbility(_) => "only spells and abilities of the listed type",
            SpendRestriction::ColorlessTypeSpellOrItsAbility(_) => {
                "only colorless spells and abilities of the listed type"
            }
            SpendRestriction::ColorlessSpellsOrAbilities => "only colorless spells or abilities",
            SpendRestriction::ColorlessSpellsOnly => "only colorless spells",
            SpendRestriction::CumulativeUpkeepOnly => "only cumulative upkeep costs",
            SpendRestriction::ThreeColorSpells => "only spells with exactly three colors",
            SpendRestriction::HighMvOrX => "only mana value 5+ or {X} spells",
            SpendRestriction::SpellManaValueAtLeast4 => "only mana value 4+ spells",
            SpendRestriction::XCostsOnly => "only costs that contain {X}",
            SpendRestriction::DragonOrOmenSpell => "only Dragon or Omen spells",
            SpendRestriction::OmenSpell => "only Omen spells",
            SpendRestriction::EnchantmentSpell => "only enchantment spells",
            SpendRestriction::InstantSorceryOrDisturb => "only instants, sorceries and disturb costs",
            SpendRestriction::EnchantmentDoorOrFaceUp => "only enchantment spells, doors and turning face up",
            SpendRestriction::NotGeneric => "not generic mana costs",
            SpendRestriction::MulticoloredSpell => "only multicolored spells",
            SpendRestriction::ColoredSpellWithoutX => "only colored spells without {X}",
            SpendRestriction::PlaneswalkerSpellsOnly => "only planeswalker spells",
            SpendRestriction::NoncreatureSpellsOnly => "only noncreature spells",
            SpendRestriction::LegendarySpell => "only legendary spells",
            SpendRestriction::LegendarySpellUncounterable => {
                "only legendary spells, which can't be countered"
            }
            SpendRestriction::RoomSpellsOrDoors => "only Room spells and doors",
            SpendRestriction::FaceDownSpellsOrTurnFaceUp => {
                "only face-down casts or turning face up"
            }
            SpendRestriction::TurnFaceUpOnly => "only turning permanents face up",
            SpendRestriction::SpellFromGraveyard => "only spells cast from your graveyard",
            SpendRestriction::SpellFromExile => "only spells cast from exile",
            SpendRestriction::MonocoloredSpellOf(_) => "only monocolored spells of the chosen color",
            // Riders, not restrictions — the mana spends freely.
            SpendRestriction::InstantSorceryUncounterable
            | SpendRestriction::CreatureHaste
            | SpendRestriction::DragonCreatureHaste
            | SpendRestriction::DragonCreatureCounterHexproof
            | SpendRestriction::DragonCreatureGainTwo
            | SpendRestriction::DragonCreatureScryTwo
            | SpendRestriction::PermanentSpellDiscover
            | SpendRestriction::CommanderTypeScry
            | SpendRestriction::CommanderCastCounters
            | SpendRestriction::CreatureCastCounter
            | SpendRestriction::NonHumanCreatureCastCounter
            | SpendRestriction::MulticoloredCreatureCastCounter
            | SpendRestriction::CreatureGainsRiot
            | SpendRestriction::CommanderCastScry
            | SpendRestriction::SmallInstantSorceryExileInstead
            | SpendRestriction::RedInstantSorceryCopy
            | SpendRestriction::InstantSorceryCopy
            | SpendRestriction::SpellOrAbilityCopy
            | SpendRestriction::MarksCast(_) => {
                return None;
            }
        })
    }

    /// True for a rider — a "restriction" that permits every payment and only
    /// observes what it funded (Boseiju's uncounterable, Path of Ancestry's
    /// scry). Rider mana is freely spendable, so the auto-tapper may tap its
    /// source like any other; a real restriction is left for the controller to
    /// tap deliberately. Shares its source of truth with [`Self::label`], which
    /// shows nothing for exactly these.
    pub fn is_rider(self) -> bool {
        self.label().is_none()
    }

    /// True iff mana under this restriction may fund a payment of `kind`.
    /// Riders ([`Self::is_rider`]) permit everything, answered once here
    /// instead of one `=> true` arm per rider; `server::bot`'s `available_mana`
    /// reads the same predicate, so the estimate can't drift.
    pub fn allows(self, kind: &SpellKind) -> bool {
        if self.is_rider() {
            return true;
        }
        match self {
            SpendRestriction::InstantSorceryOnly => kind.instant_or_sorcery,
            SpendRestriction::InstantSorceryOrClassLevel => kind.instant_or_sorcery || kind.class_level,
            SpendRestriction::InstantSorceryOrKicked => kind.instant_or_sorcery || kind.kicked,
            SpendRestriction::KickedSpellsOnly => kind.kicked,
            SpendRestriction::PowerUpOnly => kind.power_up,
            SpendRestriction::NotSpellsFromHand => !kind.from_hand,
            SpendRestriction::SpellsNotFromHand => !kind.from_hand && kind.is_a_cast(),
            SpendRestriction::ArtifactOrCreatureSpells => {
                !kind.activating_ability && (kind.artifact || kind.creature)
            }
            SpendRestriction::CreatureSpellMv4OrX => {
                !kind.activating_ability && kind.creature && (kind.mana_value >= 4 || kind.has_x)
            }
            SpendRestriction::ElementalOrChandraPlaneswalker => {
                !kind.activating_ability
                    && (kind.changeling
                        || kind.creature_types.contains(&crate::card::CreatureType::Elemental)
                        || kind.planeswalker && kind.name.is_some_and(|n| n.starts_with("Chandra")))
            }
            SpendRestriction::ArtifactOnly => kind.artifact,
            SpendRestriction::ArtifactSpellsOnly => kind.artifact && !kind.activating_ability,
            SpendRestriction::ArtifactAbilitiesOnly => kind.artifact && kind.activating_ability,
            SpendRestriction::ArtifactSpellsOrAbilities => kind.artifact || kind.activating_ability,
            SpendRestriction::LandAbilitiesOnly => kind.land_ability,
            SpendRestriction::NoNonartifactSpells => !kind.casting_nonartifact_spell,
            SpendRestriction::CreatureOfTypeUncounterable(t)
            | SpendRestriction::CreatureSpellOfType(t) => {
                kind.creature && (kind.changeling || kind.creature_types.contains(&t))
            }
            SpendRestriction::CreatureOfTypeOrItsAbility(t) => {
                (kind.creature || kind.creature_ability)
                    && (kind.changeling || kind.creature_types.contains(&t))
            }
            SpendRestriction::CreatureOfTypeOrLegendaryCreature(t) => {
                kind.creature
                    && (kind.legendary || kind.changeling || kind.creature_types.contains(&t))
            }
            SpendRestriction::SpellsYouDontOwn => kind.not_owned && !kind.activating_ability,
            SpendRestriction::AssassinOrFreerunning => {
                kind.changeling
                    || kind.creature_types.contains(&crate::card::CreatureType::Assassin)
                    || (kind.freerunning && !kind.activating_ability)
            }
            SpendRestriction::PartySpellsOrAbilities => {
                use crate::card::CreatureType::*;
                kind.changeling
                    || [Cleric, Rogue, Warrior, Wizard]
                        .iter()
                        .any(|t| kind.creature_types.contains(t))
            }
            SpendRestriction::OutlawSpellsOrAbilities => {
                use crate::card::CreatureType::*;
                kind.changeling
                    || [Assassin, Mercenary, Pirate, Rogue, Warlock]
                        .iter()
                        .any(|t| kind.creature_types.contains(t))
            }
            // Spells only: an ability's `SpellKind` carries its source's types.
            SpendRestriction::CreatureOfType(t) => {
                !kind.activating_ability && (kind.changeling || kind.creature_types.contains(&t))
            }
            SpendRestriction::CreatureOfAnyTypes(ts) => {
                !kind.activating_ability
                    && (kind.changeling || ts.iter().any(|t| kind.creature_types.contains(t)))
            }
            SpendRestriction::InstantSorceryOrTypes(ts) => {
                !kind.activating_ability
                    && (kind.instant_or_sorcery
                        || kind.changeling
                        || ts.iter().any(|t| kind.creature_types.contains(t)))
            }
            SpendRestriction::CreatureOnly | SpendRestriction::CreatureOnlyFromCreature => kind.creature,
            SpendRestriction::CreatureSpellOfColor(c) => kind.creature && kind.colors.contains(c),
            SpendRestriction::NotFromStartingDeck => kind.not_from_starting_deck,
            SpendRestriction::NoncreatureSpellsOnly => !kind.creature && kind.is_a_cast(),
            SpendRestriction::CreatureSpellsOrAbilities => {
                kind.creature || kind.creature_ability
            }
            SpendRestriction::CreatureOrEnchantment => kind.creature || kind.enchantment,
            SpendRestriction::CreatureAbilitiesOnly => kind.creature_ability,
            SpendRestriction::AbilitiesOnly => kind.activating_ability,
            SpendRestriction::SpellsOnly => kind.is_a_cast(),
            SpendRestriction::FlashbackSpellFromGraveyard => kind.from_graveyard && kind.flashback,
            SpendRestriction::OnlyCard(id) => !kind.activating_ability && kind.card == Some(id),
            SpendRestriction::LessonSpellsOnly => kind.lesson,
            SpendRestriction::CommanderSpellsOnly => kind.commander && !kind.activating_ability,
            SpendRestriction::LessonOrShrineSpellsOnly => kind.lesson || kind.shrine,
            SpendRestriction::DevoidSpellsOnly => kind.devoid,
            SpendRestriction::ForetellOnly => kind.foretell,
            SpendRestriction::ForetellActionOrInstantSorcery => {
                kind.foretell_action || (kind.instant_or_sorcery && !kind.activating_ability)
            }
            SpendRestriction::EquipmentOnly => kind.equipment,
            SpendRestriction::AuraOrEquipmentSpells => {
                !kind.activating_ability && (kind.equipment || kind.aura)
            }
            SpendRestriction::KnightOrEquipmentSpells => {
                !kind.activating_ability
                    && (kind.equipment
                        || kind.changeling
                        || kind.creature_types.contains(&crate::card::CreatureType::Knight))
            }
            SpendRestriction::DwarfEquipmentOrSagaSpells => {
                !kind.activating_ability
                    && (kind.equipment
                        || kind.saga
                        || kind.changeling
                        || kind.creature_types.contains(&crate::card::CreatureType::Dwarf))
            }
            SpendRestriction::CreatureSpellWithNoAbilities => {
                !kind.activating_ability && kind.creature && kind.no_abilities
            }
            SpendRestriction::MountOrVehicleSpells => {
                !kind.activating_ability
                    && (kind.vehicle
                        || kind.changeling
                        || kind.creature_types.contains(&crate::card::CreatureType::Mount))
            }
            SpendRestriction::PilotOrVehicleSpells => {
                !kind.activating_ability
                    && (kind.vehicle
                        || kind.changeling
                        || kind.creature_types.contains(&crate::card::CreatureType::Pilot))
            }
            SpendRestriction::CreatureOfEitherTypeOrItsAbility(a, b) => {
                kind.changeling || kind.creature_types.contains(&a) || kind.creature_types.contains(&b)
            }
            SpendRestriction::TypeSpellOrItsAbility(t) => kind.changeling || kind.creature_types.contains(&t),
            SpendRestriction::ColorlessTypeSpellOrItsAbility(t) => {
                kind.colorless && (kind.changeling || kind.creature_types.contains(&t))
            }
            SpendRestriction::ColorlessSpellsOrAbilities => {
                kind.colorless || kind.activating_ability
            }
            SpendRestriction::ColorlessSpellsOnly => kind.colorless && !kind.activating_ability,
            SpendRestriction::CumulativeUpkeepOnly => kind.cumulative_upkeep,
            SpendRestriction::ThreeColorSpells => kind.colors.len() == 3 && !kind.activating_ability,
            SpendRestriction::HighMvOrX => kind.mana_value >= 5 || kind.has_x,
            SpendRestriction::SpellManaValueAtLeast4 => !kind.activating_ability && kind.mana_value >= 4,
            SpendRestriction::XCostsOnly => kind.has_x,
            SpendRestriction::OmenSpell => kind.omen,
            SpendRestriction::DragonOrOmenSpell => {
                kind.omen
                    || !kind.activating_ability
                        && (kind.changeling
                            || kind.creature_types.contains(&crate::card::CreatureType::Dragon))
            }
            SpendRestriction::EnchantmentSpell => kind.enchantment,
            SpendRestriction::InstantSorceryOrDisturb => kind.instant_or_sorcery || kind.disturb,
            SpendRestriction::EnchantmentDoorOrFaceUp => {
                kind.enchantment || kind.room_or_door || kind.turning_face_up
            }
            // Per pip, not per payment: never a whole payment's fund.
            // `pay_for_spell` and the auto-tapper's restricted fallback
            // take it by name, capped at the cost's colored pips.
            SpendRestriction::NotGeneric => false,
            SpendRestriction::MulticoloredSpell => kind.multicolored,
            SpendRestriction::ColoredSpellWithoutX => {
                !kind.colorless && !kind.has_x && !kind.activating_ability && kind.mana_value > 0
            }
            SpendRestriction::PlaneswalkerSpellsOnly => kind.planeswalker,
            SpendRestriction::LegendarySpell
            | SpendRestriction::LegendarySpellUncounterable => kind.legendary,
            SpendRestriction::RoomSpellsOrDoors => kind.room_or_door,
            SpendRestriction::FaceDownSpellsOrTurnFaceUp => {
                kind.face_down || kind.turning_face_up
            }
            SpendRestriction::TurnFaceUpOnly => kind.turning_face_up,
            SpendRestriction::SpellFromGraveyard => kind.from_graveyard,
            SpendRestriction::SpellFromExile => kind.from_exile,
            SpendRestriction::MonocoloredSpellOf(c) => {
                !kind.activating_ability && kind.colors == ColorSet::single(c)
            }
            // CR 106.6 names three shapes of mana-source rider: an additional
            // effect, a delayed triggered ability, and a restriction. Only the
            // last narrows what the mana may pay for; the first two are
            // `is_rider`'s.
            SpendRestriction::InstantSorceryUncounterable
            | SpendRestriction::CreatureHaste
            | SpendRestriction::DragonCreatureHaste
            | SpendRestriction::DragonCreatureCounterHexproof
            | SpendRestriction::DragonCreatureGainTwo
            | SpendRestriction::DragonCreatureScryTwo
            | SpendRestriction::PermanentSpellDiscover
            | SpendRestriction::CommanderTypeScry
            | SpendRestriction::CommanderCastCounters
            | SpendRestriction::CreatureCastCounter
            | SpendRestriction::NonHumanCreatureCastCounter
            | SpendRestriction::MulticoloredCreatureCastCounter
            | SpendRestriction::CreatureGainsRiot
            | SpendRestriction::CommanderCastScry
            | SpendRestriction::SmallInstantSorceryExileInstead
            | SpendRestriction::RedInstantSorceryCopy
            | SpendRestriction::InstantSorceryCopy
            | SpendRestriction::SpellOrAbilityCopy
            | SpendRestriction::MarksCast(_) => {
                debug_assert!(self.is_rider(), "rider arm reached through the match");
                true
            }
        }
    }
}

/// What a payment is funding, so spend-restricted mana can decide whether
/// it is allowed to contribute. Spell casts build this from the card being
/// cast ([`crate::card::CardDefinition::spell_kind`]); ability activations
/// describe their source ([`crate::card::CardDefinition::ability_spend_kind`]);
/// everything else pays with the empty [`SpellKind::default`], which no
/// restricted mana may fund.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpellKind {
    /// The card being cast (`GameState::spell_kind_for`), for `SpendRestriction::OnlyCard`.
    pub card: Option<u32>,
    /// The caster doesn't own the spell being cast (Thieving Varmint's mana;
    /// filled by `GameState::spell_kind_for`).
    pub not_owned: bool,
    /// The spell wasn't in the caster's starting deck (The Mystical Archive;
    /// filled by `GameState::spell_kind_for`).
    pub not_from_starting_deck: bool,
    /// Paying a cumulative upkeep (Snowfall's mana; CR 702.24a).
    pub cumulative_upkeep: bool,
    /// This payment is **not** the cost of casting a spell or activating an
    /// ability — a ward or other "unless [player] pays" cost paid as a
    /// trigger resolves. CR 119.4b's ban (Angel of Jubilation's "players
    /// can't pay life to cast spells or activate abilities") doesn't reach
    /// it, so a Phyrexian pip's 2 life stays payable; the life total itself
    /// and CR 119.8 ("can't lose life") still do.
    pub not_a_cast_or_activation: bool,
    /// The spell is being cast for its disturb cost (CR 702.146).
    pub disturb: bool,
    /// The spell has freerunning (CR 702.173) — Brotherhood Headquarters.
    pub freerunning: bool,
    /// The spell's rules text computes `ConvergedValue` (converge): the
    /// payment path spends the generic portion across distinct colors
    /// instead of conserving them, and the auto-tapper prefers sources
    /// of colors not already being spent. Which mana pays a cost is the
    /// caster's choice (CR 601.2g), so maximizing is rules-clean.
    pub wants_converge: bool,
    /// The mana the spell asks after ([`CardDefinition::asked_mana`](crate::card::CardDefinition::asked_mana)).
    pub asked: AskedMana,
    /// Casting an instant or sorcery spell.
    pub instant_or_sorcery: bool,
    /// Casting an artifact spell, or activating an ability of an artifact.
    pub artifact: bool,
    /// The creature types of a creature spell being cast (empty otherwise).
    /// Inline rather than heap: `spell_kind` fills it on every creature cast
    /// and only `SpendRestriction::allows` reads it, so the `Vec` was a malloc
    /// per cast (PERF `(-355)`). The widest catalog type line is 4, and
    /// `(-165)`'s inline-buffer rule holds because nothing stores a `SpellKind`
    /// beyond a stack frame.
    pub creature_types: smallvec::SmallVec<[crate::card::CreatureType; 4]>,
    /// The spell is a Changeling (every creature type, CR 702.73).
    pub changeling: bool,
    /// A Kindred spell (CR 308.3): `creature_types` / `changeling` describe it
    /// too, though it isn't a creature — "[type] spells" count it, "[type]
    /// creature spells" don't.
    pub kindred: bool,
    /// Activating an ability of a land source (Sunken Citadel).
    pub land_ability: bool,
    /// Casting a creature spell (Ancient Ziggurat).
    pub creature: bool,
    /// Activating an ability of a creature (Castle Garenbrig).
    pub creature_ability: bool,
    /// Casting a spell that isn't an artifact spell (Powerstone gate).
    pub casting_nonartifact_spell: bool,
    /// The payment is a Class's level-up activation (CR 717.2a) — Sorcerer
    /// Class's mana may fund it.
    pub class_level: bool,
    /// The payment is a power-up activation (CR 702.193) — Quinjet
    /// Technician's mana may fund it.
    pub power_up: bool,
    /// A spell cast from its caster's hand — stamped on the hand-cast path
    /// only (a graveyard or library hop and a prepared copy are not), so an
    /// unstamped path reads "not from hand".
    pub from_hand: bool,
    /// Activating an ability of any source (Omen Hawker's abilities-only mana).
    pub activating_ability: bool,
    /// CR 609.4b — the source lets its abilities be paid "as though it were
    /// mana of any color" (Drana and Linvala's, Scheming Fence's and Manascape
    /// Refractor's borrowed abilities — none has printed ones of its own).
    pub any_color: bool,
    /// Casting a Lesson spell (Hermitic Herbalist's Lesson-only mana).
    pub lesson: bool,
    /// CR 702.33 — the spell is being cast kicked (Volshe Tideturner's mana).
    pub kicked: bool,
    /// Casting a Shrine spell (White Lotus Hideout's "Lesson or Shrine").
    pub shrine: bool,
    /// Casting a spell with devoid (Corrupted Crossroads).
    pub devoid: bool,
    /// Casting a spell that has foretell, or paying the foretell action's
    /// {2} (Niko Defies Destiny's chapter II mana).
    pub foretell: bool,
    /// Paying the foretell special action itself (CR 702.143a), not a spell
    /// with foretell (Karfell Harbinger's mana).
    pub foretell_action: bool,
    /// Casting an Equipment spell, or activating an ability of an Equipment
    /// (Freya Crescent's "cast an Equipment spell or activate an equip ability").
    pub equipment: bool,
    /// Casting an Aura spell (Codsworth's "Aura and/or Equipment spells").
    pub aura: bool,
    /// Casting a Saga spell (Fíli and Kíli's "Dwarf, Equipment, and Saga").
    pub saga: bool,
    /// Casting a Vehicle spell (Intrepid Stablemaster's "Mount or Vehicle").
    pub vehicle: bool,
    /// Casting a colorless spell (Sage of the Unknowable's "spend this mana
    /// only to cast a colorless spell or to activate an ability").
    pub colorless: bool,
    /// Mana value of the spell being cast (0 for ability activations). Read by
    /// `HighMvOrX` restrictions (Troyan, Gutsy Explorer).
    pub mana_value: u32,
    /// The spell being cast has `{X}` in its mana cost (Troyan's restriction).
    pub has_x: bool,
    /// The spell is being cast as an Omen (CR 702.183 — Maelstrom of the Spirit
    /// Dragon's "Dragon spell or an Omen spell" restriction). Set only on the
    /// Omen-cast path; `spell_kind()` leaves it false.
    pub omen: bool,
    /// Casting an enchantment spell (Creeping Peeper's "enchantment spell" spend
    /// restriction). The "unlock a door / turn a permanent face up" halves of
    /// that restriction aren't captured (those are ability activations, not
    /// spells) — funding them is a minor approximation.
    pub enchantment: bool,
    /// Casting a multicolored spell — two or more colors (Pillar of the Paruns).
    pub multicolored: bool,
    /// Casting a planeswalker spell (Interplanar Beacon's "spend this mana only
    /// to cast planeswalker spells").
    pub planeswalker: bool,
    /// Casting a Case spell (Case File Auditor).
    pub case: bool,
    /// Casting a legendary spell (Untaidake, the Cloud Keeper).
    pub legendary: bool,
    /// A creature spell whose printed card has no abilities (Jasmine Boreal
    /// of the Seven's mana).
    pub no_abilities: bool,
    /// CR 106.6 — "spend only mana produced by creatures to cast this spell"
    /// (Myr Superion). Unlike every other field this *narrows* what may pay:
    /// [`ManaPool::pay_for_spell`] routes to [`ManaPool::pay_creature_only`].
    pub creature_mana_only: bool,
    /// CR 709.5 — casting a Room spell, or paying to unlock a locked door
    /// (Smoky Lounge's "spend this mana only to cast Room spells and unlock
    /// doors").
    pub room_or_door: bool,
    /// The name of the spell being cast, when there is one. Read by
    /// name-restricted spend permissions (Unexpected Potential).
    pub name: Option<&'static str>,
    /// CR 702.36b — casting a spell face down (morph / disguise / cloak).
    /// Set only on the face-down cast path (Tin Street Gossip).
    pub face_down: bool,
    /// CR 708.5 — paying to turn a face-down permanent face up (Tin Street
    /// Gossip's second half).
    pub turning_face_up: bool,
    /// CR 903.3 — the spell being cast is the payer's own commander, from
    /// whichever zone. `CardDefinition::spell_kind` can't see this (it is a
    /// property of the game, not of the card), so the cast paths set it via
    /// `GameState::spell_kind_for`. Read by Opal Palace's provenance rider.
    pub commander: bool,
    /// CR 601.2a — the spell is being cast from its caster's graveyard (any
    /// permission: flashback, escape, Muldrotha, …). Set by the cast paths,
    /// never by `CardDefinition::spell_kind`. Read by `SpellFromGraveyard`.
    pub from_graveyard: bool,
    /// The spell has flashback, printed or granted.
    pub flashback: bool,
    /// The spell is being cast from exile (CR 601.2a). Set by
    /// `GameState::spell_kind_for`; read by `SpellFromExile`.
    pub from_exile: bool,
    /// The spell's colors (empty for an ability). Read by
    /// `MonocoloredSpellOf`.
    pub colors: ColorSet,
}

impl SpellKind {
    /// The mana cost of a spell being cast, not an ability's or a tax's.
    pub fn is_a_cast(&self) -> bool {
        !self.activating_ability && !self.not_a_cast_or_activation && !self.cumulative_upkeep
    }

    /// Paying for a spell whose card is named here.
    pub fn is_spell(&self) -> bool {
        self.name.is_some() && self.is_a_cast()
    }
}

/// WUBRG index for a color — used to bucket restricted mana per color.
const fn color_index(c: Color) -> usize {
    match c {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}

/// Available mana in a player's pool during their turn.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManaPool {
    white: u32,
    blue: u32,
    black: u32,
    red: u32,
    green: u32,
    /// True colorless mana (from Wastes, Eldrazi sources, Sol Ring, etc.).
    colorless: u32,
    /// How many mana in the pool came from snow sources.
    snow: u32,
    /// Coloured mana with a "spend only on …" restriction, kept out of the flat
    /// buckets so the unrestricted [`pay`] / [`total`] paths never see it.
    /// [`pay_for_spell`] folds in the entries that permit the spell being cast,
    /// draining them before unrestricted mana of the same colour. Empty but for
    /// a handful of sources.
    #[serde(default)]
    restricted: Vec<(Color, u32, SpendRestriction)>,
    /// Spend-restricted **colorless** mana (Powerstone tokens). Held apart
    /// from `colorless` exactly like `restricted` is from the color slots.
    #[serde(default)]
    restricted_colorless: Vec<(u32, SpendRestriction)>,
    /// Provenance counter, WUBRG then colorless: how much of each bucket was
    /// produced by a *creature*. Freely spendable like any other mana (unlike
    /// `restricted`); only a "spend only mana produced by creatures" cost
    /// (Myr Superion) reads it. Clamped to its bucket after every spend, in
    /// the same conservative spirit as `snow`.
    #[serde(default)]
    creature: [u32; 6],
    /// Provenance counter: how much of the pool came from a Treasure's mana
    /// ability, read only for "mana from a Treasure was spent to cast" (Rain of
    /// Riches). Clamped to the pool's total after every spend like `snow`, so a
    /// pool still holding as much mana as it had Treasure mana reads as
    /// unspent. Skipped on the wire when zero, so Treasure-less snapshots are
    /// unchanged.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    treasure: u32,
    /// Provenance counter, WUBRG then colorless like `creature`: how much of
    /// each bucket came from an artifact's mana ability (a Treasure's
    /// included). Read only to count "mana from an artifact source spent to
    /// cast it" (Coin of Mastery); skipped on the wire when all zero.
    #[serde(default, skip_serializing_if = "is_zero_prov")]
    artifact: [u32; 6],
    /// Provenance counter, WUBRG then colorless like `artifact`: how much of
    /// each bucket came from a snow source. Read only to tell which colours
    /// of snow mana a payment spent (Boreal Outrider's "{S} of any of that
    /// spell's colors"); `snow` stays the pool-wide count `{S}` pips draw
    /// on. Skipped on the wire when all zero.
    #[serde(default, skip_serializing_if = "is_zero_prov")]
    snow_by: [u32; 6],
    /// Provenance counter: how much of the pool came from a Desert's mana
    /// ability. Read only to count "mana from a Desert spent to cast this
    /// spell" (Cataclysmic Prospecting); clamped and skipped on the wire
    /// exactly like `treasure`.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    desert: u16,
    /// `desert`'s twin for a Cave's mana (Bat Colony).
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    cave: u16,
}

fn is_zero_u16(n: &u16) -> bool {
    *n == 0
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

fn is_zero_prov(n: &[u32; 6]) -> bool {
    n.iter().all(|&x| x == 0)
}

/// Index into [`ManaPool::creature`] for a color (5 = colorless).
const fn prov_index(c: Option<Color>) -> usize {
    match c {
        Some(c) => color_index(c),
        None => 5,
    }
}

/// Side effects produced by paying a mana cost (e.g. Phyrexian mana life loss).
#[derive(Debug, Clone, Default)]
pub struct PaymentSideEffects {
    pub life_lost: u32,
    /// Restrictions of the spend-restricted mana that actually funded the
    /// payment, with pip counts, so the cast path can apply spend riders
    /// (Cavern of Souls' uncounterable). The count matters: CR 106.6a gives
    /// doubled mana "a separate delayed triggered ability … for each mana
    /// produced", so two Path of Ancestry pips on one spell scry twice;
    /// idempotent riders ignore it. Read via [`Self::spent`] /
    /// [`Self::spent_count`], not by indexing.
    pub spent_restrictions: Vec<(SpendRestriction, u32)>,
}

impl PaymentSideEffects {
    /// Record `n` more pips spent under `r`, merging into the existing entry.
    fn note_spent(&mut self, r: SpendRestriction, n: u32) {
        match self.spent_restrictions.iter_mut().find(|(k, _)| *k == r) {
            Some(e) => e.1 = e.1.saturating_add(n),
            None => self.spent_restrictions.push((r, n)),
        }
    }

    /// True iff any mana under `r` funded the payment — the question every
    /// idempotent rider asks.
    pub fn spent(&self, r: SpendRestriction) -> bool {
        self.spent_count(r) > 0
    }

    /// How many pips under `r` funded the payment. CR 106.6a's "for each mana
    /// produced" counts this, not the restriction.
    pub fn spent_count(&self, r: SpendRestriction) -> u32 {
        self.spent_restrictions.iter().find(|(k, _)| *k == r).map_or(0, |(_, n)| *n)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManaError {
    InsufficientColored { color: Color, needed: u32, have: u32 },
    InsufficientGeneric { needed: u32, have: u32 },
    InsufficientColorless { needed: u32, have: u32 },
    InsufficientSnow { needed: u32, have: u32 },
    CannotPayHybrid { color_a: Color, color_b: Color },
}

impl fmt::Display for ManaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManaError::InsufficientColored { color, needed, have } => {
                write!(f, "That needs {needed} {} mana, and you have {have}", color.word())
            }
            ManaError::InsufficientGeneric { needed, have } => {
                write!(f, "That needs {needed} generic mana, and you have {have}")
            }
            ManaError::InsufficientColorless { needed, have } => {
                write!(f, "That needs {needed} colorless mana, and you have {have}")
            }
            ManaError::InsufficientSnow { needed, have } => {
                write!(f, "That needs {needed} snow mana, and you have {have}")
            }
            ManaError::CannotPayHybrid { color_a, color_b } => {
                write!(f, "That needs {} or {} mana", color_a.word(), color_b.word())
            }
        }
    }
}

impl std::error::Error for ManaError {}

impl ManaPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, color: Color, amount: u32) {
        let slot = self.slot_mut(color);
        *slot = slot.saturating_add(amount);
    }

    pub fn add_colorless(&mut self, amount: u32) {
        self.colorless = self.colorless.saturating_add(amount);
    }

    /// "Double the amount of each type of unspent mana you have" (Doubling
    /// Cube): that much again of each colour and colorless. The new mana is the
    /// Cube's: no spending restriction, no snow or creature behind it.
    pub fn double_all(&mut self) {
        let mut more: Vec<(Color, u32)> = Color::ALL.iter().map(|&c| (c, self.amount(c))).collect();
        more.extend(self.restricted.iter().map(|(c, n, _)| (*c, *n)));
        let colorless = self.colorless + self.restricted_colorless.iter().map(|(n, _)| n).sum::<u32>();
        for (c, n) in more {
            self.add(c, n);
        }
        self.add_colorless(colorless);
    }

    /// Add mana that a creature produced (`None` color = colorless). Ordinary
    /// mana in every respect; the provenance is only consulted by a "spend
    /// only mana produced by creatures" cost.
    pub fn add_from_creature(&mut self, color: Option<Color>, amount: u32) {
        match color {
            Some(c) => *self.slot_mut(c) += amount,
            None => self.colorless += amount,
        }
        self.creature[prov_index(color)] += amount;
    }

    /// Tag `amount` mana already in `color`'s bucket as creature-produced.
    /// Used by the mana-ability activation path, which sees the pool delta
    /// after the payload resolved rather than at each individual add.
    pub fn mark_from_creature(&mut self, color: Option<Color>, amount: u32) {
        self.creature[prov_index(color)] += amount;
        self.clamp_creature();
    }

    /// Clamp each provenance counter to the bucket it describes. Spending
    /// paths don't know *which* mana of a color left the pool, so — exactly
    /// like `snow` — we never claim more provenance than the bucket holds.
    fn clamp_creature(&mut self) {
        for c in Color::ALL {
            let idx = color_index(c);
            self.creature[idx] = self.creature[idx].min(*self.slot(c));
        }
        self.creature[5] = self.creature[5].min(self.colorless);
        // Every spend path that re-clamps creature provenance re-clamps this
        // one too — one call site list for both.
        if self.treasure > 0 {
            self.treasure = self.treasure.min(self.total());
        }
        for c in Color::ALL {
            let idx = color_index(c);
            self.artifact[idx] = self.artifact[idx].min(*self.slot(c));
        }
        self.artifact[5] = self.artifact[5].min(self.colorless);
        if self.desert > 0 {
            self.desert = self.desert.min(self.total().min(u32::from(u16::MAX)) as u16);
        }
        if self.cave > 0 {
            self.cave = self.cave.min(self.total().min(u32::from(u16::MAX)) as u16);
        }
        self.clamp_snow_by();
    }

    /// Clamp the per-bucket snow provenance to its buckets (see `snow_by`).
    fn clamp_snow_by(&mut self) {
        if is_zero_prov(&self.snow_by) {
            return;
        }
        for c in Color::ALL {
            let idx = color_index(c);
            self.snow_by[idx] = self.snow_by[idx].min(*self.slot(c));
        }
        self.snow_by[5] = self.snow_by[5].min(self.colorless);
    }

    /// Tag `amount` mana just added as Treasure-produced (the mana-ability
    /// activation path, from the pool delta — the Treasure is gone by then).
    pub fn mark_from_treasure(&mut self, amount: u32) {
        self.treasure += amount;
        self.clamp_creature();
    }

    /// Tag `amount` mana just added as Desert-produced (the same
    /// activation-path delta as [`mark_from_treasure`](Self::mark_from_treasure)).
    pub fn mark_from_desert(&mut self, amount: u32) {
        self.desert = self.desert.saturating_add(amount.min(u32::from(u16::MAX)) as u16);
        self.clamp_creature();
    }

    /// [`mark_from_desert`](Self::mark_from_desert) for a Cave.
    pub fn mark_from_cave(&mut self, amount: u32) {
        self.cave = self.cave.saturating_add(amount.min(u32::from(u16::MAX)) as u16);
        self.clamp_creature();
    }

    /// Tag `amount` mana just added as snow (CR 106.3 — produced by a snow
    /// source), clamped to the pool like every provenance counter.
    pub fn mark_from_snow(&mut self, amount: u32) {
        self.snow = (self.snow + amount).min(self.total());
    }

    /// Tag `amount` mana just added to `color`'s bucket (`None` = colorless)
    /// as snow in the per-bucket provenance — the activation path's pool
    /// delta, beside [`mark_from_snow`](Self::mark_from_snow)'s total.
    pub fn mark_snow_bucket(&mut self, color: Option<Color>, amount: u32) {
        self.snow_by[prov_index(color)] += amount;
        self.clamp_snow_by();
    }

    /// The colours of snow mana `self` spent since `before` (a WUBRG
    /// bitmask, bit `i` for `Color::ALL[i]`), the payer spending snow mana
    /// ahead of other mana in each bucket (CR 601.2h: the payer picks which
    /// mana) — and the provenance left behind is debited to match.
    pub fn settle_snow_colors_spent(&mut self, before: &ManaPool) -> u8 {
        if is_zero_prov(&before.snow_by) {
            return 0;
        }
        let mut mask = 0;
        for i in 0..6 {
            let (was, now) = match i {
                5 => (before.colorless, self.colorless),
                _ => (*before.slot(Color::ALL[i]), *self.slot(Color::ALL[i])),
            };
            let n = before.snow_by[i].min(was.saturating_sub(now));
            self.snow_by[i] = self.snow_by[i].min(before.snow_by[i] - n);
            if n > 0 && i < 5 {
                mask |= 1 << i;
            }
        }
        mask
    }

    /// Desert-produced mana floating (see the field).
    pub fn desert_amount(&self) -> u32 {
        u32::from(self.desert)
    }

    /// Cave-produced mana floating (see the field).
    pub fn cave_amount(&self) -> u32 {
        u32::from(self.cave)
    }

    /// Tag `amount` mana just added to `color`'s bucket (`None` = colorless)
    /// as artifact-produced — the activation path's per-bucket pool delta.
    pub fn mark_from_artifact(&mut self, color: Option<Color>, amount: u32) {
        self.artifact[prov_index(color)] += amount;
        self.clamp_creature();
    }

    /// Artifact-produced mana floating (see the field).
    pub fn artifact_amount(&self) -> u32 {
        self.artifact.iter().sum()
    }

    /// Artifact mana `self` spent since `before`, the payer spending it ahead
    /// of other mana in each bucket (CR 601.2h: the payer picks which mana) —
    /// and the provenance left behind is debited to match.
    pub fn settle_artifact_spent(&mut self, before: &ManaPool) -> u32 {
        let mut spent = 0;
        for i in 0..6 {
            let (was, now) = match i {
                5 => (before.colorless, self.colorless),
                _ => (*before.slot(Color::ALL[i]), *self.slot(Color::ALL[i])),
            };
            let n = before.artifact[i].min(was.saturating_sub(now));
            self.artifact[i] = self.artifact[i].min(before.artifact[i] - n);
            spent += n;
        }
        spent
    }

    /// Creature mana `self` spent since `before` — `settle_artifact_spent`
    /// over the `creature` provenance (Inga and Esika).
    pub fn settle_creature_spent(&mut self, before: &ManaPool) -> u32 {
        let mut spent = 0;
        for i in 0..6 {
            let (was, now) = match i {
                5 => (before.colorless, self.colorless),
                _ => (*before.slot(Color::ALL[i]), *self.slot(Color::ALL[i])),
            };
            let n = before.creature[i].min(was.saturating_sub(now));
            self.creature[i] = self.creature[i].min(before.creature[i] - n);
            spent += n;
        }
        spent
    }

    /// Treasure-produced mana floating (see the field).
    pub fn treasure_amount(&self) -> u32 {
        self.treasure
    }

    /// Add mana from a snow source. The mana is both colored and snow.
    pub fn add_snow(&mut self, color: Color, amount: u32) {
        *self.slot_mut(color) += amount;
        self.snow += amount;
        self.snow_by[color_index(color)] += amount;
    }

    /// Add `amount` mana of `color` carrying a spend `restriction`. The
    /// mana is held apart from the flat color buckets and only becomes
    /// spendable through [`pay_for_spell`] when the restriction permits
    /// the spell being cast. Entries with the same (color, restriction)
    /// coalesce so the vec stays short.
    pub fn add_restricted(&mut self, color: Color, amount: u32, restriction: SpendRestriction) {
        if amount == 0 {
            return;
        }
        if let Some(entry) = self
            .restricted
            .iter_mut()
            .find(|(c, _, r)| *c == color && *r == restriction)
        {
            entry.1 = entry.1.saturating_add(amount);
        } else {
            self.restricted.push((color, amount, restriction));
        }
    }

    /// CR 614 — the mana added since `before` whose type `takes` (`None` is colorless) becomes `to` instead,
    /// amount and spend restriction kept.
    pub fn retype_since(&mut self, before: &ManaPool, takes: impl Fn(Option<Color>) -> bool, to: Option<Color>) {
        let mut moved = 0u32;
        for c in Color::ALL {
            let new = self.amount(c).saturating_sub(before.amount(c));
            if new > 0 && takes(Some(c)) {
                *self.slot_mut(c) -= new;
                moved = moved.saturating_add(new);
            }
        }
        let new = self.colorless.saturating_sub(before.colorless);
        if new > 0 && takes(None) {
            self.colorless -= new;
            moved = moved.saturating_add(new);
        }
        match to {
            Some(c) => self.add(c, moved),
            None => self.add_colorless(moved),
        }
        let mut bound: Vec<(u32, SpendRestriction)> = Vec::new();
        for (c, n, r) in &mut self.restricted {
            let had = before.restricted.iter().find(|(bc, _, br)| bc == c && br == r).map_or(0, |e| e.1);
            let new = n.saturating_sub(had);
            if new > 0 && takes(Some(*c)) {
                *n -= new;
                bound.push((new, *r));
            }
        }
        for (n, r) in &mut self.restricted_colorless {
            let had = before.restricted_colorless.iter().find(|(_, br)| br == r).map_or(0, |e| e.0);
            let new = n.saturating_sub(had);
            if new > 0 && takes(None) {
                *n -= new;
                bound.push((new, *r));
            }
        }
        if bound.is_empty() {
            return;
        }
        self.restricted.retain(|e| e.1 > 0);
        self.restricted_colorless.retain(|e| e.0 > 0);
        for (n, r) in bound {
            match to {
                Some(c) => self.add_restricted(c, n, r),
                None => self.add_restricted_colorless(n, r),
            }
        }
    }

    /// The plain mana added since `before` may be spent only as `restriction` permits (Piracy).
    pub fn restrict_since(&mut self, before: &ManaPool, restriction: SpendRestriction) {
        for c in Color::ALL {
            let new = self.amount(c).saturating_sub(before.amount(c));
            if new > 0 {
                *self.slot_mut(c) -= new;
                self.add_restricted(c, new, restriction);
            }
        }
        let new = self.colorless.saturating_sub(before.colorless);
        if new > 0 {
            self.colorless -= new;
            self.add_restricted_colorless(new, restriction);
        }
    }

    /// Colorless sibling of [`add_restricted`] (Powerstone tokens).
    pub fn add_restricted_colorless(&mut self, amount: u32, restriction: SpendRestriction) {
        if amount == 0 {
            return;
        }
        if let Some(entry) = self
            .restricted_colorless
            .iter_mut()
            .find(|(_, r)| *r == restriction)
        {
            entry.0 = entry.0.saturating_add(amount);
        } else {
            self.restricted_colorless.push((amount, restriction));
        }
    }

    /// Per-bucket breakdown of the restricted pool: `(pip label, amount,
    /// restriction)`, for the client's floated-mana HUD, which otherwise shows
    /// a bare count the player can neither spend nor explain.
    pub fn restricted_breakdown(&self) -> Vec<(String, u32, SpendRestriction)> {
        self.restricted
            .iter()
            .map(|(c, n, r)| (format!("{{{}}}", color_pip_letter(*c)), *n, *r))
            .chain(self.restricted_colorless.iter().map(|(n, r)| ("{C}".to_string(), *n, *r)))
            .collect()
    }

    /// Total spend-restricted mana floating in the pool, for UI / debug.
    /// `total()` deliberately excludes it, since it isn't freely spendable.
    pub fn restricted_total(&self) -> u32 {
        self.restricted.iter().map(|(_, n, _)| *n).sum::<u32>()
            + self.restricted_colorless.iter().map(|(n, _)| *n).sum::<u32>()
    }

    /// All the unspent mana here, the spend-restricted part included: what "mana spent" and "unspent mana" count.
    pub fn floating(&self) -> u32 {
        self.total() + self.restricted_total()
    }

    /// [`Self::floating`] of one color.
    pub fn floating_of(&self, color: Color) -> u32 {
        self.amount(color) + self.restricted.iter().filter(|(c, ..)| *c == color).map(|(_, n, _)| *n).sum::<u32>()
    }

    pub fn amount(&self, color: Color) -> u32 {
        *self.slot(color)
    }

    /// Floating rider mana of `color` — in the restricted bucket but spendable
    /// on anything ([`SpendRestriction::is_rider`]), so as good as
    /// `amount(color)`. `total` / `amount` exclude the whole restricted bucket,
    /// and an estimate that ignores riders errs low and hides a playable line
    /// (a floating green Path of Ancestry rider once read as no mana at all to
    /// the bot's gate).
    pub fn rider_amount(&self, color: Color) -> u32 {
        self.restricted
            .iter()
            .filter(|(c, _, r)| *c == color && r.is_rider())
            .map(|(_, n, _)| *n)
            .sum()
    }

    /// The colorless half of [`Self::rider_amount`].
    pub fn rider_colorless_amount(&self) -> u32 {
        self.restricted_colorless.iter().filter(|(_, r)| r.is_rider()).map(|(n, _)| *n).sum()
    }

    pub fn colorless_amount(&self) -> u32 {
        self.colorless
    }

    pub fn snow_amount(&self) -> u32 {
        self.snow
    }

    pub fn total(&self) -> u32 {
        self.white + self.blue + self.black + self.red + self.green + self.colorless
    }

    /// Render the floating mana as Oracle-style pips (`{R}{R}{U}{C}`) for UI
    /// prompts (e.g. the "spend floating mana?" confirmation). Empty pool →
    /// `{0}`. Spend-restricted mana isn't freely spendable, so it's omitted.
    pub fn summary(&self) -> String {
        let mut s = String::new();
        for (color, n) in [
            (Color::White, self.white),
            (Color::Blue, self.blue),
            (Color::Black, self.black),
            (Color::Red, self.red),
            (Color::Green, self.green),
        ] {
            for _ in 0..n {
                s.push('{');
                s.push(color_pip_letter(color));
                s.push('}');
            }
        }
        for _ in 0..self.colorless {
            s.push_str("{C}");
        }
        if s.is_empty() {
            "{0}".into()
        } else {
            s
        }
    }

    /// Pay a ManaCost atomically; on failure the pool is unchanged. Returns
    /// side effects (e.g. Phyrexian life loss) on success.
    ///
    /// Order:
    /// 1. `Colored` pips from the matching bucket.
    /// 2. `Colorless` pips from the colorless bucket only.
    /// 3. `Hybrid` pips from whichever half is available.
    /// 4. `Phyrexian` pips from colour if available, else 2 life.
    /// 5. `Snow` pips from the snow counter (any colour).
    /// 6. `Generic` pips from whatever remains.
    ///
    /// Replace X first (`ManaCost::with_x_value`).
    pub fn pay(&mut self, cost: &ManaCost) -> Result<PaymentSideEffects, ManaError> {
        self.pay_generic_order(cost, false)
    }

    /// [`Self::pay`] with the generic-drain order selectable. `diverse`
    /// spends the generic portion one-per-distinct-color first — for a
    /// converge spell every new color drained is card text, and the
    /// default order (colorless first, then WUBRG greedily) is exactly
    /// the one that minimizes it. Everything else is identical.
    pub(crate) fn pay_generic_order(
        &mut self,
        cost: &ManaCost,
        diverse: bool,
    ) -> Result<PaymentSideEffects, ManaError> {
        let mut tmp = self.clone();
        let mut side_effects = PaymentSideEffects::default();

        // Pass 1: colored pips
        for sym in &cost.symbols {
            if let ManaSymbol::Colored(c) = sym {
                let have = tmp.amount(*c);
                if have == 0 {
                    return Err(ManaError::InsufficientColored {
                        color: *c,
                        needed: 1,
                        have: 0,
                    });
                }
                *tmp.slot_mut(*c) -= 1;
            }
        }

        // Pass 2: colorless-specific pips ({C})
        let colorless_needed: u32 = cost
            .symbols
            .iter()
            .filter_map(|s| if let ManaSymbol::Colorless(n) = s { Some(*n) } else { None })
            .sum();
        if colorless_needed > 0 {
            if colorless_needed > tmp.colorless {
                return Err(ManaError::InsufficientColorless {
                    needed: colorless_needed,
                    have: tmp.colorless,
                });
            }
            tmp.colorless -= colorless_needed;
        }

        // Pass 3: hybrid ({a/b}) and mono-hybrid ({n/C}) pips, assigned jointly
        // by backtracking so a tight pool routes each to the half that keeps
        // the rest payable (CR 601.2g): `{W/U}{W/G}{W/G}` from {W,U,G},
        // `{W/U}{2/W}` from {W,U}. Few pips, so few branches. It also leaves
        // enough mana for the later generic / snow drains.
        enum HyPip {
            Hybrid(Color, Color),
            Mono(u32, Color),
            /// {C/X}: the colorless half is tried first, keeping colored
            /// mana for the pips that need it.
            ColorlessOr(Color),
        }
        let pips: Vec<HyPip> = cost
            .symbols
            .iter()
            .filter_map(|s| match s {
                ManaSymbol::Hybrid(a, b) => Some(HyPip::Hybrid(*a, *b)),
                ManaSymbol::MonoHybrid(n, c) => Some(HyPip::Mono(*n, *c)),
                ManaSymbol::ColorlessHybrid(c) => Some(HyPip::ColorlessOr(*c)),
                _ => None,
            })
            .collect();
        if !pips.is_empty() {
            let downstream: u32 = cost
                .symbols
                .iter()
                .map(|s| match s {
                    ManaSymbol::Generic(n) => *n,
                    ManaSymbol::Snow => 1,
                    _ => 0,
                })
                .sum();
            fn assign(
                pool: &ManaPool,
                pips: &[HyPip],
                deferred_generic: u32,
                downstream: u32,
            ) -> Option<ManaPool> {
                let Some((pip, rest)) = pips.split_first() else {
                    if pool.total() < deferred_generic + downstream {
                        return None;
                    }
                    // Deduct the mono-hybrid generic halves now (colors
                    // first, colorless last — same bucket order as the
                    // generic pass).
                    let mut done = pool.clone();
                    let mut rem = deferred_generic;
                    for color in Color::ALL {
                        if rem == 0 {
                            break;
                        }
                        let drain = rem.min(done.amount(color));
                        *done.slot_mut(color) -= drain;
                        rem -= drain;
                    }
                    let drain = rem.min(done.colorless);
                    done.colorless -= drain;
                    rem -= drain;
                    return (rem == 0).then_some(done);
                };
                if let HyPip::ColorlessOr(c) = pip {
                    for take_colorless in [true, false] {
                        let mut next = pool.clone();
                        if take_colorless {
                            if next.colorless == 0 {
                                continue;
                            }
                            next.colorless -= 1;
                        } else {
                            if next.amount(*c) == 0 {
                                continue;
                            }
                            *next.slot_mut(*c) -= 1;
                        }
                        if let Some(done) = assign(&next, rest, deferred_generic, downstream) {
                            return Some(done);
                        }
                    }
                    return None;
                }
                let options: Vec<(Option<Color>, u32)> = match pip {
                    HyPip::Hybrid(a, b) => vec![(Some(*a), 0), (Some(*b), 0)],
                    // Colored half first — it's 1 mana vs {n}.
                    HyPip::Mono(n, c) => vec![(Some(*c), 0), (None, *n)],
                    // Returned from above.
                    HyPip::ColorlessOr(_) => Vec::new(),
                };
                for (color, generic) in options {
                    let mut next = pool.clone();
                    if let Some(c) = color {
                        if next.amount(c) == 0 {
                            continue;
                        }
                        *next.slot_mut(c) -= 1;
                    }
                    if let Some(done) =
                        assign(&next, rest, deferred_generic + generic, downstream)
                    {
                        return Some(done);
                    }
                }
                None
            }
            match assign(&tmp, &pips, 0, downstream) {
                Some(done) => tmp = done,
                None => {
                    // Surface the most informative error for the pip mix.
                    if let Some(HyPip::Hybrid(a, b)) =
                        pips.iter().find(|p| matches!(p, HyPip::Hybrid(..)))
                    {
                        return Err(ManaError::CannotPayHybrid { color_a: *a, color_b: *b });
                    }
                    let needed = pips
                        .iter()
                        .map(|p| match p {
                            HyPip::Mono(n, _) => *n,
                            HyPip::ColorlessOr(_) => 1,
                            HyPip::Hybrid(..) => 0,
                        })
                        .sum();
                    return Err(ManaError::InsufficientGeneric { needed, have: tmp.total() });
                }
            }
        }

        // Pass 4: Phyrexian pips — colour if available, else 2 life. A pip
        // takes its colour only while enough mana remains for the generic and
        // snow pips still owed: the auto-tapper counts on Phyrexian pips going
        // to life, and a greedy {B} for {B/P} left Dismember's {1} unpaid off a
        // Swamp and an Island. Summed on the first Phyrexian pip only; most
        // payments have none.
        let later_mana_pips = || -> u32 {
            cost.symbols
                .iter()
                .map(|s| match s {
                    ManaSymbol::Generic(n) => *n,
                    ManaSymbol::Snow => 1,
                    _ => 0,
                })
                .sum()
        };
        let mut reserve: Option<u32> = None;
        for sym in &cost.symbols {
            if matches!(sym, ManaSymbol::Phyrexian(_) | ManaSymbol::PhyrexianHybrid(_, _))
                && reserve.is_none()
            {
                reserve = Some(later_mana_pips());
            }
            let reserve = reserve.unwrap_or(0);
            match sym {
                ManaSymbol::Phyrexian(c) => {
                    if tmp.amount(*c) > 0 && tmp.total() > reserve {
                        *tmp.slot_mut(*c) -= 1;
                    } else {
                        side_effects.life_lost += 2;
                    }
                }
                // {A/B/P}: either color, else 2 life (CR 107.4f).
                ManaSymbol::PhyrexianHybrid(a, b) => {
                    if tmp.amount(*a) > 0 && tmp.total() > reserve {
                        *tmp.slot_mut(*a) -= 1;
                    } else if tmp.amount(*b) > 0 && tmp.total() > reserve {
                        *tmp.slot_mut(*b) -= 1;
                    } else {
                        side_effects.life_lost += 2;
                    }
                }
                _ => {}
            }
        }


        // Pass 5: snow pips
        let snow_needed: u32 = cost
            .symbols
            .iter()
            .filter(|s| matches!(s, ManaSymbol::Snow))
            .count() as u32;
        if snow_needed > 0 {
            if snow_needed > tmp.snow {
                return Err(ManaError::InsufficientSnow {
                    needed: snow_needed,
                    have: tmp.snow,
                });
            }
            tmp.snow -= snow_needed;
            // Also drain one mana from any bucket per snow pip
            let mut rem = snow_needed;
            for color in Color::ALL {
                if rem == 0 { break; }
                let drain = rem.min(tmp.amount(color));
                *tmp.slot_mut(color) -= drain;
                rem -= drain;
            }
            if rem > 0 {
                let drain = rem.min(tmp.colorless);
                tmp.colorless -= drain;
                rem -= drain;
            }
            if rem > 0 {
                return Err(ManaError::InsufficientSnow {
                    needed: snow_needed,
                    have: self.snow,
                });
            }
        }

        // Pass 6: generic pips (drain from any bucket)
        let generic: u32 = cost
            .symbols
            .iter()
            .filter_map(|s| {
                if let ManaSymbol::Generic(n) = s {
                    Some(*n)
                } else {
                    None
                }
            })
            .sum();

        if generic > 0 {
            let have = tmp.total();
            if generic > have {
                return Err(ManaError::InsufficientGeneric {
                    needed: generic,
                    have,
                });
            }
            // Drain colorless first — generic pips shouldn't eat colored
            // mana a follow-up payment (splice cost, kicker, a second
            // spell) might need. Any {C} pips in THIS cost were already
            // taken in pass 2.
            let mut rem = generic;
            if diverse {
                // Converge: one mana from each distinct color before
                // anything else. Colors the cost's own pips already
                // drained count toward converge regardless, so new
                // colors go first; within that, the deepest bucket is
                // drained first so scarce colors survive for later pips.
                let mut pip_colors = [false; 5];
                for sym in &cost.symbols {
                    if let ManaSymbol::Colored(c) = sym {
                        pip_colors[color_index(*c)] = true;
                    }
                }
                let mut colors: Vec<Color> =
                    Color::ALL.into_iter().filter(|c| tmp.amount(*c) > 0).collect();
                colors.sort_by_key(|c| {
                    (pip_colors[color_index(*c)], std::cmp::Reverse(tmp.amount(*c)))
                });
                for c in colors {
                    if rem == 0 {
                        break;
                    }
                    *tmp.slot_mut(c) -= 1;
                    rem -= 1;
                }
            }
            let drain = rem.min(tmp.colorless);
            tmp.colorless -= drain;
            rem -= drain;
            for color in Color::ALL {
                if rem == 0 { break; }
                let drain = rem.min(tmp.amount(color));
                *tmp.slot_mut(color) -= drain;
                rem -= drain;
            }
        }

        // The snow counter counts how much of the pool came from snow sources,
        // but passes 1-4 and 6 drain buckets without knowing which mana was
        // snow, so it can exceed the remaining total. Cap it there.
        tmp.snow = tmp.snow.min(tmp.total());
        tmp.clamp_creature();

        *self = tmp;
        Ok(side_effects)
    }

    /// Pay `cost` using **only** mana a creature produced (CR 106.6 —
    /// Myr Superion). The creature-produced portion of the pool is lifted
    /// into a scratch pool, paid there with the ordinary [`pay`] rules, and
    /// the per-bucket difference is charged back to the real pool. On
    /// failure the pool is left unchanged.
    pub fn pay_creature_only(&mut self, cost: &ManaCost) -> Result<PaymentSideEffects, ManaError> {
        let mut work = ManaPool::default();
        for c in Color::ALL {
            work.add(c, self.creature[color_index(c)]);
        }
        work.colorless = self.creature[5];
        let side_effects = work.pay(cost)?;

        for c in Color::ALL {
            let idx = color_index(c);
            let spent = self.creature[idx] - work.amount(c);
            *self.slot_mut(c) -= spent;
            self.creature[idx] -= spent;
        }
        let spent = self.creature[5] - work.colorless;
        self.colorless -= spent;
        self.creature[5] -= spent;
        self.snow = self.snow.min(self.total());
        self.clamp_snow_by();
        Ok(side_effects)
    }

    /// Pay `cost` for a spell of `kind`, letting restricted mana that permits
    /// `kind` contribute. Restricted mana of a colour drains before
    /// unrestricted mana of that colour so it isn't wasted (CR 605 lets it be
    /// applied freely once the cost is covered). With no usable restricted mana
    /// — the usual case — this is exactly [`pay`]. On failure the pool is
    /// unchanged.
    pub fn pay_for_spell(
        &mut self,
        cost: &ManaCost,
        kind: &SpellKind,
    ) -> Result<PaymentSideEffects, ManaError> {
        // CR 106.6 — a creature-mana-only spell ignores the restricted
        // pools entirely; only tagged provenance can fund it.
        if kind.creature_mana_only {
            return self.pay_creature_only(cost);
        }
        // How much restricted mana, per color, may fund a spell of `kind`?
        // `NotGeneric` mana only pays its color's colored pips, so it counts
        // up to that pip count (`ng_cap`) and no further.
        let mut spendable = [0u32; 5];
        let mut ng_cap = [0u32; 5];
        for s in &cost.symbols {
            if let ManaSymbol::Colored(c) = s {
                ng_cap[color_index(*c)] += 1;
            }
        }
        for (c, n, r) in &self.restricted {
            if *r == SpendRestriction::NotGeneric {
                let i = color_index(*c);
                let k = (*n).min(ng_cap[i]);
                ng_cap[i] -= k;
                spendable[i] += k;
            } else if r.allows(kind) {
                spendable[color_index(*c)] += *n;
            }
        }
        // The drain below takes `NotGeneric` entries only up to what was
        // counted for them.
        let mut ng_left = [0u32; 5];
        for (c, n, r) in &self.restricted {
            if *r == SpendRestriction::NotGeneric {
                ng_left[color_index(*c)] += *n;
            }
        }
        for c in Color::ALL {
            let i = color_index(c);
            let pips = cost.symbols.iter().filter(|s| matches!(s, ManaSymbol::Colored(x) if *x == c)).count() as u32;
            ng_left[i] = ng_left[i].min(pips);
        }
        let spendable_colorless: u32 = self
            .restricted_colorless
            .iter()
            .filter(|(_, r)| r.allows(kind))
            .map(|(n, _)| *n)
            .sum();
        if spendable.iter().all(|n| *n == 0) && spendable_colorless == 0 {
            // No usable restricted mana — identical to the plain path,
            // which leaves the restricted bucket untouched.
            return self.pay_generic_order(cost, kind.wants_converge);
        }

        // Fold the spendable restricted mana into a working clone's flat
        // buckets and pay there. Within a color, restricted and
        // unrestricted mana are fungible for payment, so the total spent
        // per color is fixed by `pay`; we only have to split the drain
        // afterward (restricted first).
        let mut work = self.clone();
        work.restricted.clear();
        work.restricted_colorless.clear();
        for c in Color::ALL {
            work.add(c, spendable[color_index(c)]);
        }
        work.colorless += spendable_colorless;
        let mut side_effects = work.pay_generic_order(cost, kind.wants_converge)?;

        // Settle each color: restricted drains before unrestricted.
        let mut result = work.clone();
        result.restricted = self.restricted.clone();
        result.restricted_colorless = self.restricted_colorless.clone();
        {
            // Colorless settles the same way: restricted drains first.
            let before = self.colorless + spendable_colorless;
            let after = work.colorless;
            let spent = before - after;
            let from_restricted = spent.min(spendable_colorless);
            let from_unrestricted = spent - from_restricted;
            result.colorless = self.colorless - from_unrestricted;
            let mut rem = from_restricted;
            for entry in result.restricted_colorless.iter_mut() {
                if rem == 0 {
                    break;
                }
                if entry.1.allows(kind) {
                    let d = rem.min(entry.0);
                    entry.0 -= d;
                    rem -= d;
                    if d > 0 {
                        side_effects.note_spent(entry.1, d);
                    }
                }
            }
            result.restricted_colorless.retain(|(n, _)| *n > 0);
        }
        for c in Color::ALL {
            let idx = color_index(c);
            let before = self.amount(c) + spendable[idx];
            let after = work.amount(c);
            let spent = before - after;
            let from_restricted = spent.min(spendable[idx]);
            let from_unrestricted = spent - from_restricted;
            // Flat bucket keeps the unspent unrestricted mana.
            *result.slot_mut(c) = self.amount(c) - from_unrestricted;
            // Drain `from_restricted` from this color's permitting entries.
            let mut rem = from_restricted;
            for entry in result.restricted.iter_mut() {
                if rem == 0 {
                    break;
                }
                if entry.0 == c && (entry.2.allows(kind) || entry.2 == SpendRestriction::NotGeneric) {
                    let mut d = rem.min(entry.1);
                    if entry.2 == SpendRestriction::NotGeneric {
                        d = d.min(ng_left[idx]);
                        ng_left[idx] -= d;
                    }
                    entry.1 -= d;
                    rem -= d;
                    if d > 0 {
                        side_effects.note_spent(entry.2, d);
                    }
                }
            }
        }
        result.restricted.retain(|(_, n, _)| *n > 0);
        // Folding restricted mana into the flat buckets inflated `total()`
        // for the snow clamp in `pay`; re-clamp against the real total now
        // that the restricted remainder is back out of the buckets.
        result.snow = result.snow.min(result.total());
        result.clamp_creature();

        *self = result;
        Ok(side_effects)
    }

    /// Spend `n` generic mana from the pool, draining colorless first, then
    /// colors in WUBRG order. Panics if `total() < n`.
    pub fn spend_generic(&mut self, mut n: u32) {
        let drain = n.min(self.colorless);
        self.colorless -= drain;
        n -= drain;
        for color in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
            if n == 0 { break; }
            let have = self.slot_mut(color);
            let drain = n.min(*have);
            *have -= drain;
            n -= drain;
        }
        // See `pay()`: snow counter doesn't track which mana was snow.
        // Clamp conservatively so we never claim more snow than total.
        self.snow = self.snow.min(self.total());
        self.clamp_creature();
    }

    pub fn empty(&mut self) {
        *self = Self::default();
    }

    /// True iff the pool holds nothing at all. Stricter than `total() == 0`,
    /// which by design ignores the snow/creature provenance counters and both
    /// spend-restricted lists — `empty()` clears those too, so a caller
    /// skipping the call needs this.
    pub fn is_empty(&self) -> bool {
        self.total() == 0
            && self.snow == 0
            && self.restricted.is_empty()
            && self.restricted_colorless.is_empty()
            && self.creature.iter().all(|&n| n == 0)
            && self.treasure == 0
            && is_zero_prov(&self.artifact)
            && is_zero_prov(&self.snow_by)
            && self.desert == 0
            && self.cave == 0
    }

    /// The part of `self` — mana an effect keeps across steps (CR 500.4's
    /// exception) — still floating in `pool`: each colour and restricted entry
    /// capped by what `pool` holds, less `reserved_red` already claimed by
    /// firebending. What was spent is gone and must not be re-seeded.
    pub fn unspent_within(&self, pool: &ManaPool, reserved_red: u32) -> ManaPool {
        let mut out = ManaPool::default();
        for c in Color::ALL {
            let reserved = if c == Color::Red { reserved_red } else { 0 };
            let k = self.amount(c).min(pool.amount(c).saturating_sub(reserved));
            if k > 0 {
                out.add(c, k);
            }
        }
        let k = self.colorless.min(pool.colorless);
        if k > 0 {
            out.add_colorless(k);
        }
        for &(c, n, r) in &self.restricted {
            let have: u32 =
                pool.restricted.iter().filter(|(pc, _, pr)| *pc == c && *pr == r).map(|(_, m, _)| *m).sum();
            let k = n.min(have);
            if k > 0 {
                out.add_restricted(c, k, r);
            }
        }
        for &(n, r) in &self.restricted_colorless {
            let have: u32 = pool.restricted_colorless.iter().filter(|(_, pr)| *pr == r).map(|(m, _)| *m).sum();
            let k = n.min(have);
            if k > 0 {
                out.add_restricted_colorless(k, r);
            }
        }
        out
    }

    /// Take `part` (a sub-pool of `self`, as [`Self::unspent_within`] builds
    /// it) out of `self`: colors, colorless and restricted entries.
    pub fn remove_part(&mut self, part: &ManaPool) {
        for c in Color::ALL {
            let slot = self.slot_mut(c);
            *slot = slot.saturating_sub(part.amount(c));
        }
        self.colorless = self.colorless.saturating_sub(part.colorless);
        for &(c, n, r) in &part.restricted {
            let mut left = n;
            for entry in self.restricted.iter_mut().filter(|(pc, _, pr)| *pc == c && *pr == r) {
                let k = entry.1.min(left);
                entry.1 -= k;
                left -= k;
            }
        }
        self.restricted.retain(|(_, n, _)| *n > 0);
        for &(n, r) in &part.restricted_colorless {
            let mut left = n;
            for entry in self.restricted_colorless.iter_mut().filter(|(_, pr)| *pr == r) {
                let k = entry.0.min(left);
                entry.0 -= k;
                left -= k;
            }
        }
        self.restricted_colorless.retain(|(n, _)| *n > 0);
    }

    /// Fold every bucket of `other` (colours, colorless, snow, restricted) into
    /// this pool — restores protected floating mana after paying from freshly
    /// tapped sources (the "keep my floating mana" branch of the float-spend
    /// confirmation).
    pub fn absorb(&mut self, other: &ManaPool) {
        self.white += other.white;
        self.blue += other.blue;
        self.black += other.black;
        self.red += other.red;
        self.green += other.green;
        self.colorless += other.colorless;
        self.snow += other.snow;
        for (c, n, r) in &other.restricted {
            self.add_restricted(*c, *n, *r);
        }
        for (i, n) in other.creature.iter().enumerate() {
            self.creature[i] += *n;
        }
        self.treasure += other.treasure;
        for (i, n) in other.artifact.iter().enumerate() {
            self.artifact[i] += *n;
        }
        for (i, n) in other.snow_by.iter().enumerate() {
            self.snow_by[i] += *n;
        }
        self.desert = self.desert.saturating_add(other.desert);
        self.cave = self.cave.saturating_add(other.cave);
        for (n, r) in &other.restricted_colorless {
            self.add_restricted_colorless(*n, *r);
        }
    }

    /// Saturating inverse of [`absorb`](Self::absorb) over the plain colour /
    /// colorless buckets — used to lift out "protected" floating mana (the
    /// off-colour excess the player chose to keep) before paying a cost from
    /// freshly-tapped sources, then `absorb` it back afterward. Snow / restricted
    /// buckets are left untouched (protected pools only carry plain mana).
    pub fn remove_pool(&mut self, other: &ManaPool) {
        self.white = self.white.saturating_sub(other.white);
        self.blue = self.blue.saturating_sub(other.blue);
        self.black = self.black.saturating_sub(other.black);
        self.red = self.red.saturating_sub(other.red);
        self.green = self.green.saturating_sub(other.green);
        self.colorless = self.colorless.saturating_sub(other.colorless);
        self.snow = self.snow.min(self.total());
        self.clamp_creature();
    }

    fn slot(&self, color: Color) -> &u32 {
        match color {
            Color::White => &self.white,
            Color::Blue => &self.blue,
            Color::Black => &self.black,
            Color::Red => &self.red,
            Color::Green => &self.green,
        }
    }

    fn slot_mut(&mut self, color: Color) -> &mut u32 {
        match color {
            Color::White => &mut self.white,
            Color::Blue => &mut self.blue,
            Color::Black => &mut self.black,
            Color::Red => &mut self.red,
            Color::Green => &mut self.green,
        }
    }
}

/// Single-letter MTG color identifier — used by every mana-cost
/// label renderer (server view, client tooltip, debug dumps). Pulled
/// out so the four-or-five duplicated `match c { White → 'W', … }`
/// inlines in `view.rs` and `mana.rs` resolve to one definition.
pub fn color_pip_letter(c: Color) -> char {
    match c {
        Color::White => 'W',
        Color::Blue => 'U',
        Color::Black => 'B',
        Color::Red => 'R',
        Color::Green => 'G',
    }
}

// ── Convenience constructors ──────────────────────────────────────────────────

pub fn colored(color: Color) -> ManaSymbol {
    ManaSymbol::Colored(color)
}

pub fn generic(n: u32) -> ManaSymbol {
    ManaSymbol::Generic(n)
}

pub fn colorless(n: u32) -> ManaSymbol {
    ManaSymbol::Colorless(n)
}

pub fn hybrid(a: Color, b: Color) -> ManaSymbol {
    ManaSymbol::Hybrid(a, b)
}

pub fn phyrexian(color: Color) -> ManaSymbol {
    ManaSymbol::Phyrexian(color)
}

pub fn mono_hybrid(n: u32, color: Color) -> ManaSymbol {
    ManaSymbol::MonoHybrid(n, color)
}

/// {C/`color`} — colorless hybrid (Ulalek, Fused Atrocity).
pub fn colorless_hybrid(color: Color) -> ManaSymbol {
    ManaSymbol::ColorlessHybrid(color)
}

pub fn phyrexian_hybrid(a: Color, b: Color) -> ManaSymbol {
    ManaSymbol::PhyrexianHybrid(a, b)
}

pub fn snow_mana() -> ManaSymbol {
    ManaSymbol::Snow
}

pub fn x() -> ManaSymbol {
    ManaSymbol::X
}

pub fn w() -> ManaSymbol {
    ManaSymbol::Colored(Color::White)
}
pub fn u() -> ManaSymbol {
    ManaSymbol::Colored(Color::Blue)
}
pub fn b() -> ManaSymbol {
    ManaSymbol::Colored(Color::Black)
}
pub fn r() -> ManaSymbol {
    ManaSymbol::Colored(Color::Red)
}
pub fn g() -> ManaSymbol {
    ManaSymbol::Colored(Color::Green)
}

pub fn cost(symbols: &[ManaSymbol]) -> ManaCost {
    ManaCost::new(symbols.to_vec())
}

#[cfg(test)]
#[path = "tests/mana.rs"]
mod tests;

#[cfg(test)]
mod hybrid_solver_tests {
    use super::*;

    /// CR 107.4e — a hybrid pip is paid with either half: a Forest alone
    /// covers {G/W}{G/W}; it does not cover {G}{W}.
    #[test]
    fn a_hybrid_pip_is_covered_by_either_half() {
        let forest: ColorSet = [Color::Green].into_iter().collect();
        let hyb = ManaCost { symbols: vec![hybrid(Color::Green, Color::White), hybrid(Color::Green, Color::White)] };
        assert!(hyb.colors_coverable_by(forest));
        let gw = ManaCost { symbols: vec![ManaSymbol::Colored(Color::Green), ManaSymbol::Colored(Color::White)] };
        assert!(!gw.colors_coverable_by(forest));
    }

    fn pool(colors: &[Color]) -> ManaPool {
        let mut p = ManaPool::default();
        for &c in colors {
            p.add(c, 1);
        }
        p
    }

    #[test]
    fn hybrid_assignment_backtracks_across_pips() {
        // {W/U}{W/G}{W/G} from {W,U,G}: only U→{W/U}, W+G→{W/G}s works.
        let mut p = pool(&[Color::White, Color::Blue, Color::Green]);
        let c = ManaCost {
            symbols: vec![
                ManaSymbol::Hybrid(Color::White, Color::Blue),
                ManaSymbol::Hybrid(Color::White, Color::Green),
                ManaSymbol::Hybrid(Color::White, Color::Green),
            ],
        };
        p.pay(&c).expect("payable with the right routing");
        assert_eq!(p.total(), 0);
    }

    #[test]
    fn hybrid_and_mono_hybrid_assigned_jointly() {
        // {W/U}{2/W} from {W,U}: {W/U}→U and {2/W}→W.
        let mut p = pool(&[Color::White, Color::Blue]);
        let c = ManaCost {
            symbols: vec![
                ManaSymbol::Hybrid(Color::White, Color::Blue),
                ManaSymbol::MonoHybrid(2, Color::White),
            ],
        };
        p.pay(&c).expect("payable with the right routing");
        assert_eq!(p.total(), 0);
    }

    #[test]
    fn hybrid_choice_leaves_mana_for_generic() {
        // {1}{W/U} from {W,U}: the hybrid must not strand the generic.
        let mut p = pool(&[Color::White, Color::Blue]);
        let c = ManaCost {
            symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Hybrid(Color::White, Color::Blue)],
        };
        p.pay(&c).expect("payable");
        assert_eq!(p.total(), 0);
    }

    #[test]
    fn unpayable_hybrid_still_errors() {
        let mut p = pool(&[Color::Red]);
        let c = ManaCost {
            symbols: vec![ManaSymbol::Hybrid(Color::White, Color::Blue)],
        };
        assert!(p.pay(&c).is_err());
        assert_eq!(p.total(), 1, "failed payment must not drain the pool");
    }
}
