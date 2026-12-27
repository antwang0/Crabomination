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
    ] {
        assert_eq!(said(&def), words, "{}", def.name);
    }
}

/// How many activated abilities still go by their effect's name in the code: lower it, never raise it.
const MUTE: usize = 24;

#[test]
fn few_abilities_have_no_words() {
    let mut kinds = std::collections::BTreeMap::<String, Vec<&str>>::new();
    for f in catalog::all_known_factories() {
        let def = f();
        for a in def.activated_abilities.iter().filter(|a| a.effect.effect_short_text().is_empty() && a.effect != Effect::Noop) {
            let kind = format!("{:?}", a.effect);
            kinds.entry(kind.split([' ', '(', '{']).next().unwrap().into()).or_default().push(def.name);
        }
    }
    let n: usize = kinds.values().map(Vec::len).sum();
    assert_eq!(n, MUTE, "{:#?}", kinds.iter().map(|(k, v)| format!("{} {k}: {:?}", v.len(), &v[..v.len().min(3)])).collect::<Vec<_>>());
}
