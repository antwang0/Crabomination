//! An activated ability's cost and its "activate only if" clause in a card's words, for the ability menu and tooltips.

use crate::card::{CardDefinition, CardType, Predicate, SelectionRequirement as R, Supertype};
use crate::effect::words::{much, plural, with_article};
use crate::effect::{ActivatedAbility, PlayerRef, Selector, Value};
use crate::game::types::TurnStep;
use crate::mana::ManaSymbol;

/// "two", "11".
fn number(n: u32) -> String {
    const WORDS: [&str; 11] =
        ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    WORDS.get(n as usize).map_or_else(|| n.to_string(), |w| (*w).to_string())
}

/// A filter as a noun and what follows it: ("creature", " with power 4 or greater"). Whose it is goes unsaid.
fn noun_of(req: &R) -> (String, String) {
    let said = match req {
        R::HasName(name) => return (String::new(), format!("named {name}")),
        R::HasSupertype(Supertype::Legendary) => return ("legendary".into(), String::new()),
        _ => req.target_noun().or_else(|| req.clone().and(R::Permanent).target_noun()).unwrap_or_default(),
    }
    .replace(" you control", "")
    .replace(" in your graveyard", "")
    .replace(" in a graveyard", "");
    // "Wizard creature" is a Wizard.
    let said = match said.split_once(" creature") {
        Some((kind, rest)) if rest.is_empty() && kind.rsplit(' ').next().is_some_and(|w| w.starts_with(char::is_uppercase)) => kind.to_string(),
        _ => said,
    };
    match said.find(" with ") {
        Some(at) => (said[..at].to_string(), said[at..].to_string()),
        None => (said, String::new()),
    }
}

/// `n` permanents a filter names: "a Treasure", "two other creatures".
fn permanents(req: &R, n: u32) -> String {
    if *req == R::IsHostOfSource {
        return "what this is attached to".into();
    }
    let (noun, tail) = match noun_of(req) {
        (noun, tail) if noun.is_empty() || noun == "legendary" => (format!("{noun} permanent").trim().to_string(), tail),
        said => said,
    };
    let tail = if tail.starts_with("named") { format!(" {tail}") } else { tail };
    if n == 1 { with_article(&noun) + &tail } else { format!("{} {}{tail}", number(n), plural(&noun)) }
}

/// One permanent that isn't the source: "another" where the source could have been it.
fn but_this(req: &R, of: Option<&CardDefinition>) -> String {
    let said = permanents(req, 1);
    let source_could = of.is_some_and(|d| could_be(req, d));
    match said.split_once(' ') {
        Some((article, noun)) if source_could && article != "another" => format!("another {noun}"),
        _ => said,
    }
}

/// Whether a card's printed face could match a filter's types.
fn could_be(req: &R, d: &CardDefinition) -> bool {
    match req {
        R::And(a, b) => could_be(a, d) && could_be(b, d),
        R::Or(a, b) => could_be(a, d) || could_be(b, d),
        R::Creature => d.card_types.contains(&CardType::Creature),
        R::Artifact => d.card_types.contains(&CardType::Artifact),
        R::Enchantment => d.card_types.contains(&CardType::Enchantment),
        R::Land => d.card_types.contains(&CardType::Land),
        R::IsToken => false,
        R::HasSupertype(t) => d.supertypes.contains(t),
        R::HasCreatureType(t) => d.subtypes.creature_types.contains(t),
        R::HasArtifactSubtype(t) => d.subtypes.artifact_subtypes.contains(t),
        R::HasLandType(t) => d.subtypes.land_types.contains(t),
        _ => true,
    }
}

/// `n` cards a filter names: "a creature card", "two cards", "a card named Forest".
pub(crate) fn cards(req: &R, n: u32) -> String {
    let (noun, tail) = noun_of(req);
    let noun = noun.replace(" permanent", "").replace("permanent", "").replace("spell", "");
    let noun = format!("{} card", noun.trim()).trim().to_string();
    let tail = if tail.starts_with("named") { format!(" {tail}") } else { tail };
    if n == 1 { with_article(&noun) + &tail } else { format!("{} {}{tail}", number(n), plural(&noun)) }
}

fn symbol(sym: &ManaSymbol) -> String {
    match sym {
        ManaSymbol::Colored(c) => format!("{{{c}}}"),
        ManaSymbol::Generic(n) => format!("{{{n}}}"),
        ManaSymbol::Colorless(n) => "{C}".repeat(*n as usize),
        ManaSymbol::Hybrid(a, b) => format!("{{{a}/{b}}}"),
        ManaSymbol::Phyrexian(c) => format!("{{{c}/P}}"),
        ManaSymbol::PhyrexianHybrid(a, b) => format!("{{{a}/{b}/P}}"),
        ManaSymbol::MonoHybrid(n, c) => format!("{{{n}/{c}}}"),
        ManaSymbol::ColorlessHybrid(c) => format!("{{C/{c}}}"),
        ManaSymbol::Snow => "{S}".into(),
        ManaSymbol::X => "{X}".into(),
    }
}

/// "{1}{R}, {T}, Sacrifice a Treasure". Every field is named, so a new cost can't go unsaid.
/// `of` is the card it is on: "sacrifice another creature" on a creature, "sacrifice a creature" on an artifact.
pub(crate) fn ability_cost_label(ability: &ActivatedAbility, of: Option<&CardDefinition>) -> String {
    let ActivatedAbility {
        tap_cost, untap_self_cost, mana_cost, effect: _, once_per_turn: _, max_activations_per_turn: _,
        sorcery_speed: _, sac_cost, return_permanent_cost, tap_others_cost, untap_others_cost, unattach_cost,
        unattach_equipment_cost, exile_attachment_cost, sac_attachment_cost, cost_reduction_per_equipped_power: _,
        from_command_zone: _, emblem_ability: _, condition: _, life_cost, half_life_cost, life_cost_value, x_life_cost,
        x_mana_color: _, spend_only_chosen_color: _, spend_color_as_any: _, from_graveyard, from_exile, exile_self_cost,
        exile_other_filter, exile_from_hand_cost, exile_other_x, exile_other_count, exile_other_top,
        exile_other_any_graveyard, exile_other_linked, exile_other_to_library_bottom, exile_other_total_mv,
        exile_other_total_pips, x_nonzero: _, self_counter_cost_reduction: _, mana_cost_per_self_counter: _,
        mana_cost_increase: _, host_mana_cost, cost_reduction_per: _, cost_reduction_if_control: _, cost_reduction_if: _,
        cost_reduction_if_mana: _, cost_reduction_value: _, cost_reduction_if_targets: _, cost_reduction_per_graveyard: _,
        sac_other_filter, sac_other_distinct_names, sac_other_mv: _, sac_other_may_be_source, sac_other_second,
        sac_other_each, sac_all_matching_cost, sac_any_number_filter, sac_any_number_max: _, sac_other_x,
        tap_other_filter, tap_other_may_be_source, remembers_tapped: _, tap_n_filter, tap_n_x, tap_n_share_creature_type,
        tap_total_power, bounce_other_filter, from_hand, energy_cost, energy_x_cost, discard_cost, mill_cost,
        discard_cost_same_name, discard_cost_distinct_names, discard_cost_random, discard_cost_x,
        discard_cost_matches_target_mv: _, discard_hand_cost, process_cost, exiled_with_self_to_graveyard_cost,
        cost_reduction_per_counter: _, remove_counter_cost, remove_keyword_counter_cost, remove_all_counters_cost,
        counters_from_attachment: _, tap_permanents_cost, bounce_self_cost, remove_counter_x, roll_die_cost,
        remove_counter_among_filter, remove_counter_among_x, remove_counter_among_x_one: _, remove_counter_among_kinds,
        remove_counter_among_or_suspended: _, return_self_cost, bottom_self_cost, opponents_only, any_player,
        discard_self_cost, put_hand_on_library_cost, exhaust, activate_once, power_up, craft_exile_cost, craft_or_more,
        craft_exile_each, craft_exile_sharing_type, waterbend, convoke: _, collect_evidence_cost, forage_cost,
        exile_spell_cost, add_counter_cost, blight_cost, blight_x, exert_cost, exile_top_cost, exile_permanent_cost,
        exile_permanent_cost_covers_target_mv: _, generic_cost_value,
    } = ability;
    let mut parts: Vec<String> = Vec::new();
    let mana: String = mana_cost.symbols.iter().map(symbol).collect();
    if generic_cost_value.is_some() && !mana.contains("{X}") {
        parts.push("{X}".into());
    }
    if !mana.is_empty() {
        parts.push(if *waterbend { format!("Waterbend {mana}") } else { mana });
    }
    if *host_mana_cost {
        parts.push("Its mana cost".into());
    }
    let mut also = |on: bool, words: &str| {
        if on {
            parts.push(words.into());
        }
    };
    also(*tap_cost, "{T}");
    also(*untap_self_cost, "{Q}");
    also(*energy_cost > 0, &"{E}".repeat(*energy_cost as usize));
    also(*energy_x_cost, "Pay X {E}");
    also(*exert_cost, "Exert this");
    also(*sac_cost, "Sacrifice this");
    also(*sac_attachment_cost, "Sacrifice what grants this");
    also(*exile_attachment_cost, "Exile what grants this");
    also(*unattach_cost, "Unattach this");
    also(*unattach_equipment_cost, "Unattach the Equipment");
    also(*half_life_cost, "Pay half your life, rounded up");
    also(life_cost_value.is_some(), &life_cost_value.as_ref().map_or_else(String::new, |v| format!("Pay {}", much(v, "life"))));
    also(*x_life_cost, "Pay X life");
    also(*life_cost > 0, &format!("Pay {life_cost} life"));
    also(*mill_cost == 1, "Mill a card");
    also(*mill_cost > 1, &format!("Mill {} cards", number(*mill_cost)));
    also(*exile_top_cost == 1, "Exile the top card of your library");
    also(*exile_top_cost > 1, &format!("Exile the top {} cards of your library", number(*exile_top_cost)));
    also(*exile_self_cost, "Exile this");
    also(*discard_self_cost, "Discard this");
    also(*return_self_cost || *bounce_self_cost, "Return this to hand");
    also(*bottom_self_cost, "Put this on the bottom of its owner's library");
    also(*discard_hand_cost, "Discard your hand");
    also(*put_hand_on_library_cost, "Put a card from your hand on top of your library");
    also(*forage_cost, "Forage");
    also(*blight_x, "Blight X");
    also(*blight_cost > 0, &format!("Blight {blight_cost}"));
    also(*roll_die_cost > 0, &format!("Roll a d{roll_die_cost}"));

    if let Some(total) = exile_other_total_mv {
        parts.push(format!("Exile cards with total mana value {total} or greater from your graveyard"));
    } else if let Some((color, total)) = exile_other_total_pips {
        parts.push(format!(
            "Exile cards with {total} or more {{{}}} symbols from your graveyard",
            crate::mana::color_pip_letter(*color)
        ));
    } else if let Some((req, n)) = exile_other_filter {
        let what = match n {
            _ if *exile_other_x || exile_other_count.is_some() => format!("X {}", plural(cards(req, 1).trim_start_matches("a "))),
            1 if *exile_other_top => format!("the top {}", cards(req, 1).trim_start_matches("a ")),
            n => cards(req, *n),
        };
        let from = match () {
            _ if *exile_other_any_graveyard => "a graveyard",
            _ if *exile_other_linked => "among those exiled with this",
            _ => "your graveyard",
        };
        parts.push(if *exile_other_to_library_bottom {
            format!("Put {what} from {from} on the bottom of your library")
        } else {
            format!("Exile {what} from {from}")
        });
    }
    if let Some(req) = exile_from_hand_cost {
        parts.push(format!("Exile {} from your hand", cards(req, 1)));
    }
    if let Some((req, n)) = exile_permanent_cost {
        parts.push(format!("Exile {} you control", permanents(req, *n)));
    }
    if let Some((req, n)) = sac_other_filter {
        let what = match n {
            _ if *sac_other_x => format!("X {}", plural(&noun_or_permanent(req))),
            1 if !sac_other_may_be_source => but_this(req, of),
            n => permanents(req, *n),
        };
        let how = if *sac_other_distinct_names { " with different names" } else { "" };
        parts.push(format!("Sacrifice {what}{how}"));
    }
    if let Some((req, n)) = sac_other_second {
        parts.push(format!("Sacrifice {}", permanents(req, *n)));
    }
    parts.extend(sac_other_each.iter().map(|req| format!("Sacrifice {}", permanents(req, 1))));
    if let Some(req) = sac_all_matching_cost {
        parts.push(format!("Sacrifice all {} you control", plural(&noun_or_permanent(req))));
    }
    if let Some(req) = sac_any_number_filter {
        parts.push(format!("Sacrifice any number of {}", plural(&noun_or_permanent(req))));
    }
    if let Some(req) = tap_other_filter {
        let what = if *tap_other_may_be_source { permanents(req, 1) } else { but_this(req, of) };
        parts.push(format!("Tap {}", what.replace("an untapped ", "a ").replace("another untapped ", "another ")));
    }
    if let Some((req, n)) = tap_n_filter {
        let noun = plural(&noun_or_permanent(req));
        parts.push(match (tap_total_power, tap_n_x) {
            (Some(p), _) => format!("Tap {noun} with total power {p} or greater"),
            (_, true) => format!("Tap X {noun}"),
            _ => format!("Tap {}", permanents(req, *n)),
        } + if *tap_n_share_creature_type { " that share a creature type" } else { "" });
    }
    for (req, n) in [tap_others_cost, tap_permanents_cost].into_iter().flatten() {
        parts.push(format!("Tap {}", permanents(req, *n)));
    }
    if let Some((req, n)) = untap_others_cost {
        parts.push(format!("Untap {} you control", permanents(req, *n)));
    }
    for (req, n) in [bounce_other_filter, return_permanent_cost].into_iter().flatten() {
        parts.push(format!("Return {} you control to hand", permanents(req, *n)));
    }
    if let Some((req, n)) = discard_cost {
        let what = if *discard_cost_x { format!("X {}", plural(cards(req, 1).trim_start_matches("a "))) } else { cards(req, *n) };
        let how = match () {
            _ if *discard_cost_random => " at random",
            _ if *discard_cost_same_name => " with the same name",
            _ if *discard_cost_distinct_names => " with different names",
            _ => "",
        };
        parts.push(format!("Discard {what}{how}"));
    }
    if let Some((kind, n)) = remove_counter_cost {
        parts.push(format!("Remove {}", kind.counted(*n)));
    }
    if let Some(keyword) = remove_keyword_counter_cost {
        parts.push(format!("Remove {} counter", with_article(&keyword.words())));
    }
    if let Some(kind) = remove_all_counters_cost {
        parts.push(format!("Remove all {} counters", kind.label().to_lowercase()));
    }
    if let Some(kind) = remove_counter_x {
        parts.push(format!("Remove X {} counters", kind.label().to_lowercase()));
    }
    if let Some((kind, n, req)) = remove_counter_among_filter {
        let what = kind.map_or_else(|| if *n == 1 { "a counter".into() } else { format!("{} counters", number(*n)) }, |k| k.counted(*n));
        parts.push(format!("Remove {what} from among {} you control", plural(&noun_or_permanent(req))));
    }
    if let Some((kinds, n, req)) = remove_counter_among_kinds {
        let what: Vec<String> = kinds.iter().map(|k| k.counted(*n)).collect();
        parts.push(format!("Remove {} from {} you control", what.join(" or "), permanents(req, 1)));
    }
    if let Some((kind, req)) = remove_counter_among_x {
        let kind = kind.map_or_else(String::new, |k| format!("{} ", k.label().to_lowercase()));
        parts.push(format!("Remove X {kind}counters from among {} you control", plural(&noun_or_permanent(req))));
    }
    if let Some((kind, n)) = add_counter_cost {
        parts.push(format!("Put {} on this", kind.counted(*n)));
    }
    if let Some(n) = collect_evidence_cost {
        parts.push(format!("Collect evidence {n}"));
    }
    if let Some(req) = exile_spell_cost {
        parts.push(format!("Exile {} spell you control", with_article(noun_of(req).0.trim_end_matches("spell").trim())));
    }
    if let Some((req, n)) = craft_exile_cost {
        parts.push(match n {
            0 => format!("Exile one or more {}", plural(&noun_or_permanent(req))),
            n if *craft_or_more => format!("Exile {} or more {}", number(*n), plural(&noun_or_permanent(req))),
            n => format!("Exile {}", permanents(req, *n)),
        });
    }
    if let Some(n) = craft_exile_sharing_type {
        parts.push(format!("Exile {} that share a card type", number(*n)));
    }
    if !craft_exile_each.is_empty() {
        let each: Vec<String> = craft_exile_each.iter().map(|req| permanents(req, 1)).collect();
        parts.push(format!("Exile {}", each.join(", ")));
    }
    match process_cost {
        Some(1) => parts.push("Put a card an opponent owns from exile into their graveyard".into()),
        Some(n) => parts.push(format!("Put {} cards an opponent owns from exile into their graveyard", number(*n))),
        None => {}
    }
    if let Some(req) = exiled_with_self_to_graveyard_cost {
        parts.push(format!("Put {} exiled with this into its owner's graveyard", cards(req, 1)));
    }

    let mut label = if parts.is_empty() { "{0}".into() } else { parts.join(", ") };
    for (on, rider) in [
        (*from_graveyard, " (from your graveyard)"),
        (*from_hand, " (from your hand)"),
        (*from_exile, " (from exile)"),
        (*exhaust, " (Exhaust — once only)"),
        (*power_up, " (Power-up — once only)"),
        (*activate_once && !*power_up && !*exhaust, " (once only)"),
        (*opponents_only, " (opponents only)"),
        (*any_player, " (any player)"),
    ] {
        if on {
            label.push_str(rider);
        }
    }
    label
}

fn noun_or_permanent(req: &R) -> String {
    match noun_of(req) {
        (noun, tail) if noun.is_empty() => format!("permanent {tail}").trim().to_string(),
        (noun, tail) => format!("{noun}{tail}"),
    }
}

/// Whose turn, life or board a clause is about.
fn whose(who: &PlayerRef) -> Option<&'static str> {
    match who {
        PlayerRef::You => Some("you"),
        PlayerRef::EachOpponent => Some("an opponent"),
        PlayerRef::EachPlayer | PlayerRef::Triggerer => Some("a player"),
        _ => None,
    }
}

/// "you control three Clerics", for a count of permanents or cards.
fn many(sel: &Selector, n: u32) -> Option<String> {
    let (whose_it_is, filter, zone) = match sel {
        Selector::EachMatching { zone: crate::effect::ZoneRef::Battlefield, filter } if filter.mentions_controlled_by_you() => ("you control", filter, None),
        Selector::EachPermanent(f) if f.mentions_controlled_by_you() => ("you control", f, None),
        Selector::EachPermanent(f) if f.mentions_controlled_by_opponent() => ("an opponent controls", f, None),
        Selector::EachPermanent(f) => ("", f, None),
        Selector::ControlledBy { who: PlayerRef::You, filter } => ("you control", filter, None),
        Selector::CardsInZone { who: PlayerRef::You, zone, filter } => ("", filter, Some(zone)),
        _ => return None,
    };
    if let Some(zone) = zone {
        let place = match zone {
            crate::card::Zone::Graveyard => "in your graveyard",
            crate::card::Zone::Hand => "in your hand",
            crate::card::Zone::Exile => "in exile",
            _ => return None,
        };
        let verb = if n > 1 { "are" } else { "is" };
        return Some(format!("{} {verb} {place}", at_least(n, |k| cards(filter, k))));
    }
    // A filter only half in words would say the wrong thing.
    if !filter.is_fully_named() {
        return None;
    }
    let named = if filter.target_noun().is_some() { filter.clone() } else { filter.clone().and(R::Permanent) };
    let what = at_least(n, |k| permanents(&named, k)).replace(" an opponent controls", "");
    Some(match whose_it_is {
        "" => format!("there {} {what}", if n == 1 { "is" } else { "are" }),
        who => format!("{who} {what}"),
    })
}

fn at_least(n: u32, words: impl Fn(u32) -> String) -> String {
    let said = words(n.max(1));
    match said.split_once(' ') {
        Some((num, rest)) if n > 1 => format!("{num} or more {rest}"),
        _ => said,
    }
}

/// What a number counts, with its bound: "you have seven or more cards in hand".
fn bounded(value: &Value, bound: &Value, least: bool) -> Option<String> {
    let Value::Const(n) = bound else { return None };
    let n = (*n).max(0) as u32;
    let or = |one: &str, many: &str| {
        let more = if least { "more" } else { "fewer" };
        match (n, least) {
            (1, true) => format!("{} {one}", if one.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }),
            (0, false) => format!("no {many}"),
            _ => format!("{} or {more} {many}", number(n)),
        }
    };
    let have = |who: &PlayerRef| Some(if *who == PlayerRef::You { "you have".to_string() } else { format!("{} has", whose(who)?) });
    Some(match value {
        Value::HandSizeOf(who) => format!("{} {} in hand", have(who)?, or("card", "cards")),
        Value::GraveyardSizeOf(who) => format!("{} {} in the graveyard", have(who)?, or("card", "cards")),
        Value::LifeOf(who) => format!("{} {n} or {} life", have(who)?, if least { "more" } else { "less" }),
        Value::SpellsCastThisTurn(who) if least => format!("{} cast {} this turn", whose(who)?, or("spell", "spells")),
        Value::CreaturesDiedThisTurnTotal if least => format!("{} died this turn", or("creature", "creatures")),
        Value::TokensCreatedThisTurn(who) if least => format!("{} created {} this turn", whose(who)?, or("token", "tokens")),
        Value::DungeonsCompleted if least => format!("you completed {}", or("dungeon", "dungeons")),
        Value::TurnsBegunBy(PlayerRef::You) if least => format!("it's your {n}th turn or later"),
        Value::PowerOf(of) if **of == Selector::This => format!("its power is {n} or {}", if least { "greater" } else { "less" }),
        Value::CountersOn { what, kind } if **what == Selector::This => {
            format!("it has {} on it", or(&format!("{} counter", kind.label().to_lowercase()), &format!("{} counters", kind.label().to_lowercase())))
        }
        Value::LibrarySizeOf(who) => format!("{} {} in the library", have(who)?, or("card", "cards")),
        Value::GreatestGraveyardSizeAmong(who) if least => format!("{} has {} in their graveyard", whose(who)?, or("card", "cards")),
        Value::CreaturesEnteredThisTurn(PlayerRef::You) if least => format!("{} entered under your control this turn", or("creature", "creatures")),
        Value::ArtifactsEnteredThisTurn(PlayerRef::You) if least => format!("{} entered under your control this turn", or("artifact", "artifacts")),
        Value::CreaturesAttackedWithThisTurn(PlayerRef::You) if least => format!("you attacked with {} this turn", or("creature", "creatures")),
        Value::InstantsOrSorceriesCastThisTurn(PlayerRef::You) if least => {
            format!("you cast {} this turn", or("instant or sorcery spell", "instant and/or sorcery spells"))
        }
        Value::LandsPlayedThisTurn(PlayerRef::You) => {
            format!("you played {} this turn", or("land", "lands"))
        }
        Value::CardsInGraveyardMatching { who: PlayerRef::You, filter } if least && filter.is_fully_named() => {
            format!("{} {} in your graveyard", at_least(n, |k| cards(filter, k)), if n > 1 { "are" } else { "is" })
        }
        Value::CardsInHandMatching { who: PlayerRef::You, filter } if least && filter.is_fully_named() => {
            format!("you have {} in hand", at_least(n, |k| cards(filter, k)))
        }
        Value::PermanentTypesInGraveyard(PlayerRef::You) if least => format!("there are {} among cards in your graveyard", or("permanent type", "permanent types")),
        Value::DistinctNamesControlledMatching(filter) if least => {
            format!("you control {} with different names", at_least(n, |k| permanents(filter, k)))
        }
        Value::RedNoncombatDamageDealtThisTurn(PlayerRef::You) if least => format!("your red sources dealt {n} or more noncombat damage this turn"),
        Value::DamageTakenThisTurn(who) if least => format!("{} was dealt {n} or more damage this turn", whose(who)?),
        Value::NoncombatDamageTakenThisTurn(who) if least => format!("{} was dealt noncombat damage this turn", whose(who)?),
        Value::LowestLifeTotal if !least => format!("a player has {n} or less life"),
        Value::DistinctColorsAmong(_) if least => format!("there are {} among your permanents", or("color", "colors")),
        Value::CountOf(sel) if least => many(sel, n)?,
        Value::CreatureDeathsThisTurnMatching { filter } if least => {
            format!("{} died this turn", at_least(n, |k| permanents(filter, k)))
        }
        _ => return None,
    })
}

/// The steps a condition names, `None` when it is about anything else too. Whose turn is the flag.
fn steps_of(p: &Predicate, steps: &mut Vec<TurnStep>, yours: &mut bool) -> Option<()> {
    match p {
        Predicate::All(all) => {
            for p in all {
                steps_of(p, steps, yours)?;
            }
        }
        Predicate::Any(any) => {
            for p in any {
                let Predicate::CurrentStepIs(step) = p else { return None };
                steps.push(*step);
            }
        }
        Predicate::CurrentStepIs(step) => steps.push(*step),
        Predicate::IsTurnOf(PlayerRef::You) => *yours = true,
        // The first combat of the turn is the one meant (CR 506.8d).
        Predicate::IsFirstCombatPhaseThisTurn => {}
        _ => return None,
    }
    Some(())
}

/// "it's your upkeep", "it's combat", "attackers haven't been declared".
fn when_words(p: &Predicate) -> Option<String> {
    let (mut steps, mut yours) = (vec![], false);
    steps_of(p, &mut steps, &mut yours)?;
    let has = |s: TurnStep| steps.contains(&s);
    let your = if yours { "your turn" } else { "the turn" };
    Some(match steps.as_slice() {
        [] => return yours.then(|| "it's your turn".into()),
        [TurnStep::PreCombatMain | TurnStep::PostCombatMain] | [TurnStep::PreCombatMain, TurnStep::PostCombatMain] => {
            format!("it's {} main phase", if yours { "your" } else { "a" })
        }
        [step] => match (yours, step_words(*step)) {
            (true, step) if *steps == [TurnStep::Upkeep] => format!("it's your {step}"),
            (true, step) => format!("it's your {step} step"),
            (false, step) => format!("it's the {step} step"),
        },
        _ if has(TurnStep::Upkeep) && has(TurnStep::BeginCombat) && !has(TurnStep::DeclareAttackers) => {
            format!("it's {your}, before attackers are declared")
        }
        _ if has(TurnStep::BeginCombat) && has(TurnStep::EndCombat) && !has(TurnStep::PreCombatMain) => "it's combat".into(),
        _ if has(TurnStep::Upkeep) && has(TurnStep::DeclareAttackers) && !has(TurnStep::CombatDamage) => {
            let point = if has(TurnStep::DeclareBlockers) { "the combat damage step" } else { "blockers are declared" };
            format!("it's {your}, before {point}")
        }
        _ if has(TurnStep::Upkeep) && has(TurnStep::DeclareAttackers) && !has(TurnStep::EndCombat) => {
            format!("it's {your}, before the end of combat")
        }
        steps => {
            let said: Vec<String> = steps.iter().map(|s| step_words(*s)).collect();
            format!("it's {your}, in the {} step", said.join(" or "))
        }
    })
}

/// "Activate only if …", without the "only if": "you control three or more artifacts". "" when it has no words.
pub(crate) fn condition_words(p: &Predicate) -> String {
    let constant = |v: &Value| if let Value::Const(n) = v { Some((*n).max(0) as u32) } else { None };
    let did = |who: &PlayerRef, what: &str| whose(who).map(|w| format!("{w} {what} this turn"));
    let holds = |who: &PlayerRef, what: &str| (*who == PlayerRef::You).then(|| what.to_string());
    if let Some(when) = when_words(p) {
        return when.into();
    }
    let said = match p {
        Predicate::All(all)
            if matches!(all.as_slice(), [Predicate::ValueAtLeast(a, n), Predicate::ValueAtMost(b, m)] if a == b && n == m) =>
        {
            let Predicate::ValueAtLeast(v, n) = &all[0] else { return String::new() };
            bounded(v, n, true).map(|said| said.replacen("have ", "have exactly ", 1).replace(" or more", ""))
        }
        Predicate::All(all) => {
            let said: Vec<String> = all.iter().map(condition_words).filter(|w| !w.is_empty()).collect();
            Some(said.join(" and "))
        }
        Predicate::Any(any) => {
            let said: Vec<String> = any.iter().map(condition_words).collect();
            said.iter().all(|w| !w.is_empty()).then(|| said.join(" or "))
        }
        Predicate::Not(inner) => match &**inner {
            Predicate::ValueAtLeast(v, Value::Const(n)) => bounded(v, &Value::Const(n - 1), false),
            Predicate::SourceHasCountersAtLeast { counter, n: 1 } => Some(format!("it has no {} counters on it", counter.label().to_lowercase())),
            Predicate::EntityMatches { what: Selector::This, filter: R::WithCounter(kind) } => {
                Some(format!("it has no {} counters on it", kind.label().to_lowercase()))
            }
            Predicate::EntityMatches { what: Selector::This, filter: R::HasKeyword(k) } => Some(format!("it doesn't have {}", k.words())),
            Predicate::EntityMatches { what: Selector::This, filter } if filter.is_fully_named() => {
                filter.target_noun().map(|n| format!("it isn't {}", with_article(&n)))
            }
            Predicate::SourceIsHarnessed => Some("it isn't harnessed".into()),
            Predicate::AnOpponentHasAtLeastAsManyCardsInHand => Some("you have more cards in hand than each opponent".into()),
            Predicate::Any(_) if when_words(inner).as_deref() == Some("it's combat") => Some("it isn't combat".into()),
            Predicate::IsTurnOf(PlayerRef::You) => Some("it isn't your turn".into()),
            Predicate::SelectorExists(Selector::EachPermanent(f)) if f.mentions_controlled_by_you() && f.target_noun().is_some() => {
                Some(format!("you control no {}", plural(&noun_or_permanent(f))))
            }
            _ => None,
        },
        Predicate::ValueAtLeast(v, n) => bounded(v, n, true),
        Predicate::ValueAtMost(v, n) => bounded(v, n, false),
        Predicate::ValueEquals(v, Value::Const(0)) => bounded(v, &Value::Const(0), false),
        Predicate::ValueEquals(Value::HandSizeOf(PlayerRef::You), Value::Const(n)) => {
            Some(format!("you have exactly {} cards in hand", number(*n as u32)))
        }
        Predicate::SelectorExists(Selector::AttachedTo(_)) => Some("it's attached".into()),
        Predicate::SelectorExists(Selector::CardExiledWithSource) => Some("it has exiled a card".into()),
        Predicate::SelectorExists(sel) => many(sel, 1),
        Predicate::SelectorCountAtLeast { sel, n } => constant(n).and_then(|n| many(sel, n)),
        Predicate::AnOpponentControlsAtLeast { filter, n } => {
            filter.target_noun().map(|_| format!("an opponent controls {}", at_least(*n, |k| permanents(filter, k))))
        }
        Predicate::EntityMatches { what: Selector::This, filter } => match filter {
            R::IsEquipped => Some("it's equipped".into()),
            R::IsEnchanted => Some("it's enchanted".into()),
            R::Tapped => Some("it's tapped".into()),
            R::Untapped => Some("it's untapped".into()),
            R::IsAttacking => Some("it's attacking".into()),
            R::IsBlocking => Some("it's blocking".into()),
            R::PowerAtLeast(n) => Some(format!("its power is {n} or greater")),
            R::ToughnessAtLeast(n) => Some(format!("its toughness is {n} or greater")),
            R::EnteredThisTurn => Some("it entered this turn".into()),
            R::IsModified => Some("it's modified".into()),
            R::WithAnyCounter => Some("it has a counter on it".into()),
            R::WithCounter(kind) => Some(format!("it has {} on it", kind.counted(1))),
            R::HasColor(c) => Some(format!("it's {}", format!("{c:?}").to_lowercase())),
            R::ControlledSinceYourTurnBegan => Some("you've controlled it since your turn began".into()),
            R::Or(a, b) if matches!((&**a, &**b), (R::IsAttacking, R::IsBlocking)) => Some("it's attacking or blocking".into()),
            _ => filter.target_noun().map(|n| format!("it's {}", with_article(&n))),
        },
        Predicate::IsTurnOf(PlayerRef::You) => Some("it's your turn".into()),
        Predicate::IsTurnOf(PlayerRef::EachOpponent) => Some("it's an opponent's turn".into()),
        Predicate::YourMainPhase => Some("it's your main phase".into()),
        Predicate::SourceClassLevelIs(n) => Some(format!("it's level {n}")),
        Predicate::SourceSaddled => Some("it's saddled".into()),
        Predicate::SourceIsRenowned => Some("it's renowned".into()),
        Predicate::SourceIsCreature => Some("it's a creature".into()),
        Predicate::SourceAttackedThisTurn => Some("it attacked this turn".into()),
        Predicate::SourceHasCountersAtLeast { counter, n } => {
            Some(format!("it has {} on it", at_least(*n, |k| if k == 1 { counter.counted(1) } else { counter.counted(k) })))
        }
        Predicate::SpeedAtLeast { who, speed } => holds(who, &if *speed >= 4 { "you have max speed".into() } else { format!("your speed is {speed} or more") }),
        Predicate::ThresholdActive { who } => holds(who, "seven or more cards are in your graveyard"),
        Predicate::HellbentActive { who } => holds(who, "you have no cards in hand"),
        Predicate::MetalcraftActive { who } => holds(who, "you control three or more artifacts"),
        Predicate::FormidableActive { who } => holds(who, "your creatures have total power 8 or greater"),
        Predicate::DeliriumActive { who } => holds(who, "four or more card types are in your graveyard"),
        Predicate::CovenActive { who } => holds(who, "you control three creatures with different powers"),
        Predicate::CorruptedActive { .. } => Some("an opponent has three or more poison counters".into()),
        Predicate::DescendActive { who, count } => holds(who, &format!("{} or more permanent cards are in your graveyard", number(*count))),
        Predicate::HasCityBlessing { who } => holds(who, "you have the city's blessing"),
        Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least } => constant(at_least).and_then(|n| bounded(&Value::CreaturesDiedThisTurnTotal, &Value::Const(n as i32), true)),
        Predicate::CreatureDiedThisTurnMatching { filter } => Some(format!("{} died this turn", permanents(filter, 1))),
        Predicate::CreatureEnteredThisTurnMatching { who: PlayerRef::You, filter } => {
            Some(format!("{} entered under your control this turn", permanents(filter, 1)))
        }
        Predicate::CreatureEnteredThisTurn { who: PlayerRef::You } => Some("a creature entered under your control this turn".into()),
        Predicate::ArtifactEnteredThisTurn { who: PlayerRef::You } => Some("an artifact entered under your control this turn".into()),
        Predicate::SacrificedArtifactThisTurn { who } => did(who, "sacrificed an artifact"),
        Predicate::SacrificedFoodThisTurn { who } => did(who, "sacrificed a Food"),
        Predicate::ControlsOwnCommander { who: PlayerRef::You } => Some("you control your commander".into()),
        Predicate::ControlsLandsWithSameNameAtLeast { who: PlayerRef::You, at_least } => {
            Some(format!("you control {} or more lands with the same name", number(*at_least)))
        }
        Predicate::PlayerLifeAtLeast { who: PlayerRef::You, life } => Some(format!("you have {life} or more life")),
        Predicate::PlayerLifeAtLeastAboveStarting { who: PlayerRef::You, delta } => {
            Some(format!("you have at least {delta} life more than your starting life total"))
        }
        Predicate::OpponentControlsAtLeastMoreLands(n) => Some(format!("an opponent controls at least {} more lands than you", number(*n as u32))),
        Predicate::ForAnyPlayer { who, pred } => whose(who).map(|w| condition_words(pred).replace("a player", w)),
        Predicate::PlayerLostLifeThisTurn { who } => did(who, "lost life"),
        Predicate::PlayerGainedLifeThisTurn { who } => did(who, "gained life"),
        Predicate::PlayerDamagedThisTurn { who } => did(who, "was dealt damage"),
        Predicate::PlayerAttackedThisTurn { who } => did(who, "attacked"),
        Predicate::DiscardedThisTurn { who } => did(who, "discarded a card"),
        Predicate::ScriedOrSurveiledThisTurn { who } => did(who, "scried or surveiled"),
        Predicate::FreerunningUnlocked { who } => did(who, "dealt combat damage with an Assassin or commander"),
        Predicate::CommittedCrimeThisTurn { who } => did(who, "committed a crime"),
        Predicate::SpellsCastThisTurnAtLeast { who, at_least } => {
            constant(at_least).and_then(|n| bounded(&Value::SpellsCastThisTurn(who.clone()), &Value::Const(n as i32), true))
        }
        Predicate::InstantsOrSorceriesCastThisTurnAtLeast { who, at_least } => cast_this_turn(who, at_least, "instant or sorcery spell"),
        Predicate::NoncreatureSpellsCastThisTurnAtLeast { who, at_least } => cast_this_turn(who, at_least, "noncreature spell"),
        Predicate::CreaturesCastThisTurnAtLeast { who, at_least } => cast_this_turn(who, at_least, "creature spell"),
        Predicate::LifeGainedThisTurnAtLeast { who, at_least: Value::Const(n) } => did(who, &format!("gained {n} or more life")),
        Predicate::CardsLeftGraveyardThisTurnAtLeast { at_least, .. } => {
            at_least_cards(at_least).map(|cards| format!("{cards} left your graveyard this turn"))
        }
        Predicate::CardsExiledThisTurnAtLeast { .. } => Some("a card was exiled this turn".into()),
        Predicate::ControlsOutlaw { .. } => Some("you control an outlaw".into()),
        Predicate::OpponentControlsMoreLandsThanYou => Some("an opponent controls more lands than you".into()),
        _ => None,
    };
    said.unwrap_or_default()
}

/// "a card", "three or more cards".
fn at_least_cards(n: &Value) -> Option<String> {
    let Value::Const(n) = n else { return None };
    Some(if *n == 1 { "a card".into() } else { format!("{} or more cards", number(*n as u32)) })
}

fn cast_this_turn(who: &PlayerRef, at_least: &Value, what: &str) -> Option<String> {
    let Value::Const(n) = at_least else { return None };
    let what = if *n == 1 { with_article(what) } else { format!("{} or more {what}s", number(*n as u32)) };
    Some(format!("{} cast {what} this turn", whose(who)?))
}

/// "declare blockers" for `TurnStep::DeclareBlockers`.
pub(super) fn step_words(step: TurnStep) -> String {
    let mut out = String::new();
    for ch in format!("{step:?}").chars() {
        if ch.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(ch.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::view::{ability_words, trigger_text};
    use crate::card::CardDefinition;
    use crate::catalog;

    /// Costs as the cards print them.
    #[test]
    fn a_cost_is_said_whole() {
        let said = |d: CardDefinition, i: usize| ability_words(&d.activated_abilities[i], &d)[0].clone();
        for (def, i, want) in [
            (catalog::oasis_ritualist(), 1, "{T}, Exert this"),
            (catalog::kellogg_dangerous_mind(), 0, "Sacrifice five Treasures"),
            (catalog::dread_defiler(), 0, "{3}{C}, Exile a creature card from your graveyard"),
            (catalog::kirol_attentive_first_year(), 0, "Tap two creatures"),
            (catalog::soratami_rainshaper(), 0, "{3}, Return a land you control to hand"),
            (catalog::ayli_eternal_pilgrim(), 0, "{1}, Sacrifice another creature"),
            (catalog::watery_grasp(), 0, "Waterbend {5}"),
        ] {
            assert_eq!(said(def.clone(), i), want, "{}", def.name);
        }
    }

    /// "Activate only if …", in words.
    #[test]
    fn a_condition_is_said() {
        let said = |d: CardDefinition, i: usize| ability_words(&d.activated_abilities[i], &d)[1].clone();
        for (def, i, want) in [
            (catalog::library_of_alexandria(), 1, "you have exactly seven cards in hand"),
            (catalog::heidar_rimewind_master(), 0, "you control four or more snow permanents"),
            (catalog::mirrex(), 1, "it entered this turn"),
            (catalog::ayli_eternal_pilgrim(), 1, "you have at least 10 life more than your starting life total"),
        ] {
            assert_eq!(said(def.clone(), i), want, "{}", def.name);
        }
    }

    /// A trigger reads as its card does.
    #[test]
    fn a_trigger_is_said() {
        for (def, want) in [
            (catalog::elvish_visionary(), "When this enters, draw a card"),
            (catalog::shambling_goblin(), "When this dies, target creature an opponent controls gets -1/-1 until end of turn"),
            (catalog::satyr_enchanter(), "Whenever you cast an enchantment spell, draw a card"),
            (catalog::kessig_flamebreather(), "Whenever you cast a noncreature spell, deal 1 damage to each opponent"),
            (catalog::mask_of_intolerance(), "At the beginning of each player's upkeep"),
        ] {
            let said = trigger_text(&def.triggered_abilities[0]);
            assert!(said.starts_with(want), "{}: {said}", def.name);
        }
    }
}
