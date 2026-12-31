//! What the menus and prompts say of the effects few cards have (`effect/words_rare.rs`).

use crabomination::card::CardDefinition;
use crabomination::catalog;
use crabomination::effect::Effect;

/// The words of the spell, or of the first ability that has any.
fn said(def: &CardDefinition) -> String {
    let abilities = def.activated_abilities.iter().map(|a| &a.effect).chain(def.triggered_abilities.iter().map(|t| &t.effect));
    std::iter::once(&def.effect)
        .chain(abilities)
        .chain(def.loyalty_abilities.iter().map(|l| &l.effect))
        .map(Effect::effect_short_text)
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

#[test]
fn rare_effects_speak_as_their_cards_do() {
    for (def, words) in [
        (catalog::moments_peace(), "prevent all combat damage this turn"),
        (catalog::time_stop(), "end the turn"),
        (catalog::sower_of_temptation(), "gain control of target creature for as long as this remains on the battlefield"),
        (catalog::traumatize(), "target player mills half their library, rounded down"),
        (catalog::silence(), "each opponent can't cast spells this turn"),
        (catalog::high_tide(), "whenever an Island is tapped for mana this turn, it adds an additional {U}"),
        (catalog::vampire_hexmage(), "remove all counters from target permanent"),
        (catalog::fact_or_fiction(), "an opponent separates the top 5 cards of your library into two piles; you choose the one for your hand"),
        (catalog::repopulate(), "shuffle all creature cards from a graveyard into its owner's library"),
        (catalog::tasigur_the_golden_fang(), "mill 2 cards, then return a nonland card of an opponent's choice from your graveyard to your hand"),
        (catalog::scroll_of_fate(), "manifest a card from hand"),
        (catalog::transmutation(), "switch target creature's power and toughness until end of turn"),
        (catalog::izzet_staticaster(), "deal 1 damage to target creature and each other creature with its name"),
        (catalog::aeon_engine(), "reverse the turn order"),
        (catalog::divine_reckoning(), "each player keeps a creature; destroy the rest"),
        (catalog::moment_of_silence(), "target player skips their next combat phase"),
        (catalog::yawgmoths_will(), "you may play lands and cast spells from your graveyard this turn, then cards that would go to your graveyard this turn are exiled instead"),
        (catalog::guild_summit(), "tap any number of Gates you control and draw a card for each"),
        // The effects one card has.
        (catalog::protean_hulk(), "search your library for creature cards with total mana value 6 or less and put them onto the battlefield"),
        (catalog::necrodominance(), "you may pay any amount of life and draw that many cards"),
        (catalog::brimaz_king_of_oreskos(), "create a Cat Soldier token, attacking"),
        (catalog::rakdos_the_showstopper(), "flip a coin for each creature that isn't a Demon or Devil or Imp; destroy those that come up tails"),
        (catalog::obzedat_ghost_council(), "target opponent loses 2 life, then you gain 2 life"),
        (catalog::doomsday(), "search your library and graveyard for five cards, exile the rest and put those on top; you lose half your life, rounded up"),
        (catalog::cabal_therapy(), "name a nonland card; target player discards all cards with that name"),
        (catalog::indomitable_creativity(), "destroy X target artifacts or creatures; for each, its controller reveals until an artifact or creature card and puts it onto the battlefield"),
        (catalog::restore_balance(), "each player keeps as many lands and creatures and cards in hand as the player with the fewest"),
        // A later clause says "it", or names a target of its own.
        (catalog::act_of_treason(), "gain control of target creature until end of turn, then untap it, then it gains haste until end of turn"),
        (catalog::arc_trail(), "deal 2 damage to any target, then deal 1 damage to target creature or player or planeswalker or battle"),
        (catalog::builders_bane(), "destroy target artifact (any number), then deal damage to that player"),
        (catalog::spider_food(), "destroy target artifact or enchantment or creature with flying (up to one), then create a Food"),
        (catalog::blinding_beam(), "choose one: tap target creature (2 targets), or creatures target player controls don't untap during their next untap step"),
        // Rules a keyword states aren't gained.
        (catalog::blaze_of_glory(), "target creature defending player controls can block any number of creatures this turn, then it must block each this turn"),
        (catalog::devoted_caretaker(), "target permanent you control gains protection from instants until end of turn, then it gains protection from sorceries until end of turn"),
        (catalog::silverquill_mandate(), "each opponent: sacrifice a creature"),
    ] {
        assert_eq!(said(&def), words, "{}", def.name);
    }
}

#[test]
fn every_activated_ability_has_words() {
    let mut kinds = std::collections::BTreeMap::<String, Vec<&str>>::new();
    for f in catalog::all_known_factories() {
        let def = f();
        for a in def.activated_abilities.iter().filter(|a| a.effect.effect_short_text().is_empty() && a.effect != Effect::Noop) {
            let kind = format!("{:?}", a.effect);
            kinds.entry(kind.split([' ', '(', '{']).next().unwrap().into()).or_default().push(def.name);
        }
    }
    let n: usize = kinds.values().map(Vec::len).sum();
    assert_eq!(n, 0, "{:#?}", kinds.iter().map(|(k, v)| format!("{} {k}: {:?}", v.len(), &v[..v.len().min(3)])).collect::<Vec<_>>());
}

/// The same of spells and their modes, triggered abilities, loyalty abilities and chapters: a prompt and the stack say it.
#[test]
fn every_effect_has_words() {
    let mut kinds = std::collections::BTreeMap::<String, Vec<&str>>::new();
    for f in catalog::all_known_factories() {
        let def = f();
        let modes = match &def.effect {
            Effect::ChooseMode(modes) => &modes[..],
            _ => &[],
        };
        let said = def
            .triggered_abilities
            .iter()
            .map(|t| &t.effect)
            .chain(def.loyalty_abilities.iter().map(|a| &a.effect))
            .chain(def.saga_chapters.iter().map(|c| &c.1))
            .chain(modes)
            .chain([&def.effect]);
        for e in said.filter(|e| e.effect_short_text().is_empty() && **e != Effect::Noop) {
            let kind = format!("{e:?}");
            kinds.entry(kind.split([' ', '(', '{']).next().unwrap().into()).or_default().push(def.name);
        }
    }
    let n: usize = kinds.values().map(Vec::len).sum();
    let mut rows: Vec<_> = kinds.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let list = rows.iter().map(|(k, v)| format!("{} {k}: {:?}", v.len(), &v[..v.len().min(3)])).collect::<Vec<_>>();
    assert_eq!(n, 0, "{list:#?}");
}
