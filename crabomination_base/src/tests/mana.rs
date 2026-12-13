use super::*;

/// Spend context for an instant/sorcery cast.
fn is_kind() -> SpellKind {
    SpellKind { instant_or_sorcery: true, ..Default::default() }
}

/// Spend context that no restricted mana may fund.
fn other_kind() -> SpellKind {
    SpellKind::default()
}

#[test]
fn cmc_sums_pip_values() {
    assert_eq!(cost(&[r()]).cmc(), 1, "Lightning Bolt {{R}}");
    assert_eq!(cost(&[generic(3), w(), w()]).cmc(), 5, "Serra Angel {{3}}{{W}}{{W}}");
    assert_eq!(ManaCost::default().cmc(), 0, "free spell");
}

#[test]
fn pay_drains_matching_color() {
    let mut pool = ManaPool::new();
    pool.add(Color::Red, 1);
    pool.pay(&cost(&[r()])).unwrap();
    assert_eq!(pool.amount(Color::Red), 0);
}

#[test]
fn pay_drains_any_color_for_generic_pips() {
    let mut pool = ManaPool::new();
    pool.add(Color::Green, 2);
    pool.pay(&cost(&[generic(1), g()])).unwrap();
    assert_eq!(pool.total(), 0);
}

#[test]
fn pay_fails_atomically_when_short_on_color() {
    // {W}{U} against a WW pool: must fail without consuming any white.
    let mut pool = ManaPool::new();
    pool.add(Color::White, 2);
    assert!(pool.pay(&cost(&[w(), u()])).is_err());
    assert_eq!(pool.amount(Color::White), 2);
}

#[test]
fn pay_fails_atomically_when_short_on_generic() {
    let mut pool = ManaPool::new();
    pool.add(Color::Red, 1);
    assert!(pool.pay(&cost(&[generic(3)])).is_err());
    assert_eq!(pool.amount(Color::Red), 1);
}

#[test]
fn pay_fails_on_wrong_color() {
    let mut pool = ManaPool::new();
    pool.add(Color::Green, 1);
    assert!(pool.pay(&cost(&[r()])).is_err());
    assert_eq!(pool.amount(Color::Green), 1);
}

#[test]
fn empty_drains_all_mana() {
    let mut pool = ManaPool::new();
    pool.add(Color::Red, 2);
    pool.add(Color::Green, 3);
    pool.empty();
    assert_eq!(pool.total(), 0);
}

#[test]
fn pay_clamps_snow_counter_after_draining_non_snow_buckets() {
    // Regression: `ManaPool.snow` used to drift above `total()` because
    // non-{S} payments drained the colored buckets without decrementing
    // the snow tally. A subsequent {S} payment then succeeded against
    // non-snow mana.
    let mut pool = ManaPool::new();
    pool.add_snow(Color::Red, 1);    // red=1, snow=1
    pool.pay(&cost(&[r()])).unwrap(); // red=0, snow should clamp to 0
    assert_eq!(pool.snow_amount(), 0,
        "snow counter must not exceed total mana after a non-snow payment");

    // Same check via spend_generic.
    let mut pool = ManaPool::new();
    pool.add_snow(Color::Red, 2);
    pool.spend_generic(2);
    assert_eq!(pool.snow_amount(), 0);
}

#[test]
fn color_short_name_and_display_render_wubrg() {
    assert_eq!(Color::White.short_name(), 'W');
    assert_eq!(Color::Blue.short_name(),  'U');
    assert_eq!(Color::Black.short_name(), 'B');
    assert_eq!(Color::Red.short_name(),   'R');
    assert_eq!(Color::Green.short_name(), 'G');
    // Display matches short_name and inlines into format!().
    assert_eq!(format!("{{{}}}", Color::Red), "{R}");
}

#[test]
fn distinct_colors_counts_unique_colored_pips() {
    use crate::mana::{hybrid, phyrexian, snow_mana, x};
    assert_eq!(cost(&[r()]).distinct_colors(), 1, "mono");
    assert_eq!(cost(&[r(), w()]).distinct_colors(), 2, "two colors");
    assert_eq!(cost(&[w(), w(), b(), r()]).distinct_colors(), 3, "duplicates collapse");
    assert_eq!(cost(&[generic(3)]).distinct_colors(), 0, "generic doesn't count");
    assert_eq!(ManaCost::default().distinct_colors(), 0, "free spell");
    // Hybrid contributes both halves; Phyrexian contributes its colored half.
    assert_eq!(cost(&[hybrid(Color::White, Color::Black)]).distinct_colors(), 2);
    assert_eq!(cost(&[phyrexian(Color::Black)]).distinct_colors(), 1);
    // X, Snow, Colorless pips don't count.
    assert_eq!(cost(&[x(), x(), u()]).distinct_colors(), 1);
    assert_eq!(cost(&[snow_mana()]).distinct_colors(), 0);
    assert_eq!(cost(&[crate::mana::colorless(2)]).distinct_colors(), 0);
}

// ── Cost reduction (CR 601.2f / 118.7a) ─────────────────────────────────────

#[test]
fn reduce_generic_drains_a_single_generic_pip() {
    // {2}{R}{R} → reduce_generic(2) → {R}{R}.
    let mut c = cost(&[generic(2), r(), r()]);
    let applied = c.reduce_generic(2);
    assert_eq!(applied, 2);
    assert_eq!(c.cmc(), 2);
}

#[test]
fn reduce_generic_clamps_at_available_pips() {
    // {1}{B}{B} with reduce(5): only 1 generic exists; clamp at 1.
    let mut c = cost(&[generic(1), b(), b()]);
    assert_eq!(c.reduce_generic(5), 1);
    assert_eq!(c.cmc(), 2, "{{1}}{{B}}{{B}} → {{B}}{{B}}");
}

#[test]
fn reduce_generic_splits_multiple_generic_pips() {
    // {2}{1}{G}: drain {2}, leave {1} intact.
    let mut c = cost(&[generic(2), generic(1), g()]);
    assert_eq!(c.reduce_generic(2), 2);
    assert_eq!(c.cmc(), 2, "{{2}}{{1}}{{G}} → {{1}}{{G}}");
}

#[test]
fn reduce_generic_preserves_colored_colorless_and_x_pips() {
    // CR 601.2f / 118.7a — only Generic pips are reducible.
    use crate::mana::{colorless, x};
    let mut c = cost(&[w(), r(), colorless(1), x()]);
    let before = c.symbols.clone();
    assert_eq!(c.reduce_generic(99), 0);
    assert_eq!(c.symbols, before, "colored / {{C}} / X pips preserved");
}

// ── CR 105 — Colors: ColorSet predicate helpers ─────────────────────────────

#[test]
fn color_set_predicates_match_cr_105_2() {
    use crate::mana::ColorSet;

    let mono = ColorSet::single(Color::White);
    assert!(mono.is_monocolored());
    assert!(!mono.is_multicolored());
    assert!(!mono.is_colorless());

    let mut multi = ColorSet::empty();
    multi.insert(Color::Red);
    multi.insert(Color::Green);
    assert!(multi.is_multicolored());
    assert!(!multi.is_monocolored());

    let colorless = ColorSet::empty();
    assert!(colorless.is_colorless());
    assert!(colorless.is_empty());

    let all = ColorSet::all();
    assert_eq!(all.len(), 5);
    assert!(all.is_multicolored());
}

/// The bitmask's walk order is WUBRG and independent of insertion order —
/// `ComputedPermanent.colors` is a `ColorSet`, so this is what pins the
/// colour order every trace and view sees.
#[test]
fn color_set_iterates_in_wubrg_order_whatever_the_insertion_order() {
    use crate::mana::ColorSet;

    let mut s = ColorSet::empty();
    for c in [Color::Green, Color::White, Color::Black] {
        s.insert(c);
    }
    assert_eq!(s.to_vec(), vec![Color::White, Color::Black, Color::Green]);
    assert_eq!(ColorSet::all().to_vec(), Color::ALL.to_vec());
    assert_eq!(s.iter().count(), 3);

    // `contains` is `Borrow<Color>`-generic so the `Vec<Color>` readers it
    // replaced — which hand it a `&Color` out of an iterator — compile
    // unchanged.
    assert!(s.contains(Color::White) && s.contains(Color::Green));
    assert!(!s.contains(Color::Red));
    assert!([Color::Red, Color::Black].iter().any(|c| s.contains(c)));

    let mut t = ColorSet::single(Color::Red);
    assert!(!s.intersects(t));
    t.insert(Color::White);
    assert!(s.intersects(t));
    t.remove(Color::White);
    assert!(!s.intersects(t));
    t.clear();
    assert!(t.is_empty());

    let collected: ColorSet = [Color::Blue, Color::Blue, Color::Red].into_iter().collect();
    assert_eq!(collected.len(), 2, "a set dedupes");
}

/// CR 105.2 — printed colour comes from the colour indicator plus the cost's
/// coloured pips, with Devoid (CR 702.114) forcing colourless. The bitmask
/// form is the layer pass's; the `Vec` form is derived from it.
#[test]
fn printed_color_set_folds_indicator_pips_and_devoid() {
    use crate::card::{CardDefinition, Keyword};
    use crate::mana::{hybrid, phyrexian, ColorSet};

    let gold = CardDefinition {
        cost: cost(&[generic(1), hybrid(Color::Green, Color::White), phyrexian(Color::Black)]),
        ..Default::default()
    };
    assert_eq!(
        gold.printed_color_set().to_vec(),
        vec![Color::White, Color::Black, Color::Green],
    );
    assert_eq!(gold.printed_colors(), gold.printed_color_set().to_vec());

    let indicated = CardDefinition {
        color_indicator: vec![Color::Red],
        ..Default::default()
    };
    assert_eq!(indicated.printed_color_set(), ColorSet::single(Color::Red));

    let devoid = CardDefinition {
        cost: cost(&[generic(1), b()]),
        keywords: vec![Keyword::Devoid],
        ..Default::default()
    };
    assert!(devoid.printed_color_set().is_colorless());
}

// ── ManaCost::summary() printed-Oracle rendering ────────────────────────────

#[test]
fn mana_cost_summary_renders_each_pip_kind() {
    use crate::mana::{colorless, hybrid, phyrexian, snow_mana, x, ManaCost};
    assert_eq!(cost(&[generic(2), w(), b()]).summary(), "{2}{W}{B}");
    assert_eq!(cost(&[x(), x(), r()]).summary(), "{X}{X}{R}");
    assert_eq!(cost(&[hybrid(Color::White, Color::Black)]).summary(), "{W/B}");
    assert_eq!(cost(&[phyrexian(Color::Black)]).summary(), "{B/P}");
    assert_eq!(cost(&[snow_mana(), u()]).summary(), "{S}{U}");
    assert_eq!(cost(&[generic(1), colorless(2)]).summary(), "{1}{C}{C}");
    assert_eq!(ManaCost::new(vec![]).summary(), "{0}", "free spell renders as {{0}}");
}

// ── Monocolored hybrid pips ({n/C}) — CR 202.3f / CR 107.4f ─────────────────

#[test]
fn mono_hybrid_mana_value_uses_generic_side() {
    use crate::mana::mono_hybrid;
    // CR 202.3f: a monocolored hybrid pip {2/R} contributes 2 to mana value.
    assert_eq!(cost(&[mono_hybrid(2, Color::Red)]).cmc(), 2);
    assert_eq!(
        cost(&[mono_hybrid(2, Color::Red), mono_hybrid(2, Color::Red), mono_hybrid(2, Color::Red)]).cmc(),
        6,
        "Magmablood Archaic mono-hybrid cost has mana value 6",
    );
}

#[test]
fn mono_hybrid_summary_renders_n_over_color() {
    use crate::mana::mono_hybrid;
    assert_eq!(cost(&[mono_hybrid(2, Color::Red)]).summary(), "{2/R}");
    assert_eq!(cost(&[mono_hybrid(2, Color::Green)]).summary(), "{2/G}");
}

#[test]
fn mono_hybrid_pays_colored_side_when_available() {
    use crate::mana::mono_hybrid;
    let mut pool = ManaPool::new();
    pool.add(Color::Red, 1);
    // One red pays the colored side of {2/R} (1 mana, not 2).
    assert!(pool.pay(&cost(&[mono_hybrid(2, Color::Red)])).is_ok());
    assert_eq!(pool.total(), 0, "exactly the one red was spent");
}

#[test]
fn mono_hybrid_pays_generic_side_when_no_color() {
    use crate::mana::mono_hybrid;
    let mut pool = ManaPool::new();
    pool.add_colorless(2);
    // No red — pay {2} generic for the {2/R} pip.
    assert!(pool.pay(&cost(&[mono_hybrid(2, Color::Red)])).is_ok());
    assert_eq!(pool.total(), 0);
}

#[test]
fn mono_hybrid_one_generic_is_insufficient() {
    use crate::mana::mono_hybrid;
    let mut pool = ManaPool::new();
    pool.add_colorless(1);
    // One colorless can't pay {2/R} (needs {2} or one red).
    assert!(pool.pay(&cost(&[mono_hybrid(2, Color::Red)])).is_err());
    assert_eq!(pool.total(), 1, "pool unchanged on failed payment");
}

#[test]
fn mono_hybrid_contributes_color_identity() {
    use crate::mana::mono_hybrid;
    assert_eq!(cost(&[mono_hybrid(2, Color::Red)]).colors(), vec![Color::Red]);
    assert_eq!(cost(&[mono_hybrid(2, Color::Green)]).distinct_colors(), 1);
}

// ── Two-color hybrid pips ({a/b}) — flexible payment ────────────────────────

#[test]
fn pay_hybrid_uses_either_available_color() {
    use crate::mana::hybrid;
    // {W/B} paid from a black-only pool must succeed, draining the black.
    let mut pool = ManaPool::new();
    pool.add(Color::Black, 1);
    pool.pay(&cost(&[hybrid(Color::White, Color::Black)])).unwrap();
    assert_eq!(pool.amount(Color::Black), 0);

    // …and from a white-only pool, draining the white.
    let mut pool = ManaPool::new();
    pool.add(Color::White, 1);
    pool.pay(&cost(&[hybrid(Color::White, Color::Black)])).unwrap();
    assert_eq!(pool.amount(Color::White), 0);
}

#[test]
fn pay_hybrid_pair_splits_one_of_each_color() {
    use crate::mana::hybrid;
    // {W/B}{W/B} from a {W, B} pool must consume both (one each), not
    // double-spend a single color.
    let mut pool = ManaPool::new();
    pool.add(Color::White, 1);
    pool.add(Color::Black, 1);
    pool.pay(&cost(&[
        hybrid(Color::White, Color::Black),
        hybrid(Color::White, Color::Black),
    ]))
    .unwrap();
    assert_eq!(pool.total(), 0, "both hybrid pips paid from the two-mana pool");
}

#[test]
fn pay_hybrid_forced_assignment_beats_greedy() {
    use crate::mana::hybrid;
    // {W/R}{W/G} from a {W, R} pool. A naive "always try the first color"
    // pays W for {W/R} and then can't cover {W/G}; the constraint-aware
    // resolver must pay R for {W/R} and W for {W/G}.
    let mut pool = ManaPool::new();
    pool.add(Color::White, 1);
    pool.add(Color::Red, 1);
    pool.pay(&cost(&[
        hybrid(Color::White, Color::Red),
        hybrid(Color::White, Color::Green),
    ]))
    .expect("forced-color-first must find the valid W+R assignment");
    assert_eq!(pool.total(), 0);
}

#[test]
fn pay_hybrid_fails_atomically_when_unaffordable() {
    use crate::mana::hybrid;
    // {W/B}{W/B} with only one matching mana → fail, pool untouched.
    let mut pool = ManaPool::new();
    pool.add(Color::Black, 1);
    assert!(pool
        .pay(&cost(&[
            hybrid(Color::White, Color::Black),
            hybrid(Color::White, Color::Black),
        ]))
        .is_err());
    assert_eq!(pool.amount(Color::Black), 1, "failed payment leaves the pool unchanged");
}

// ── Spend-restricted mana (Strixhaven school sources) ────────────────────────

#[test]
fn restricted_mana_kept_out_of_total_and_amount() {
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Red, 2, SpendRestriction::InstantSorceryOnly);
    assert_eq!(pool.amount(Color::Red), 0, "restricted mana isn't in the color bucket");
    assert_eq!(pool.total(), 0, "restricted mana isn't freely spendable");
    assert_eq!(pool.restricted_total(), 2);
}

#[test]
fn restricted_mana_pays_an_instant_or_sorcery() {
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Red, 1, SpendRestriction::InstantSorceryOnly);
    pool.pay_for_spell(&cost(&[r()]), &is_kind())
        .expect("I/S spell may use instants-only mana");
    assert_eq!(pool.restricted_total(), 0, "the restricted {{R}} was consumed");
    assert_eq!(pool.total(), 0);
}

#[test]
fn restricted_mana_cannot_pay_a_creature() {
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Red, 1, SpendRestriction::InstantSorceryOnly);
    assert!(
        pool.pay_for_spell(&cost(&[r()]), &other_kind()).is_err(),
        "instants-only mana can't fund a creature spell"
    );
    assert_eq!(pool.restricted_total(), 1, "failed pay leaves restricted mana untouched");
}

#[test]
fn restricted_mana_drains_before_unrestricted_of_same_color() {
    // 1 restricted R + 1 unrestricted R, pay {R} for an instant: the
    // restricted copy should be spent first, leaving the free R floating.
    let mut pool = ManaPool::new();
    pool.add(Color::Red, 1);
    pool.add_restricted(Color::Red, 1, SpendRestriction::InstantSorceryOnly);
    pool.pay_for_spell(&cost(&[r()]), &is_kind()).unwrap();
    assert_eq!(pool.restricted_total(), 0, "restricted R spent first");
    assert_eq!(pool.amount(Color::Red), 1, "unrestricted R remains");
}

#[test]
fn restricted_mana_funds_generic_pips_for_instants() {
    // {1}{U} for an instant: restricted U pays {U}, restricted R pays {1}.
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Blue, 1, SpendRestriction::InstantSorceryOnly);
    pool.add_restricted(Color::Red, 1, SpendRestriction::InstantSorceryOnly);
    pool.pay_for_spell(&cost(&[generic(1), u()]), &is_kind())
        .expect("restricted mana covers colored + generic of an I/S spell");
    assert_eq!(pool.restricted_total(), 0);
}

#[test]
fn restricted_mana_falls_back_to_plain_pay_for_other_spells() {
    // A creature paid entirely from unrestricted mana succeeds even with
    // unrelated restricted mana floating, which stays untouched.
    let mut pool = ManaPool::new();
    pool.add(Color::Green, 1);
    pool.add_restricted(Color::Red, 2, SpendRestriction::InstantSorceryOnly);
    pool.pay_for_spell(&cost(&[g()]), &other_kind()).unwrap();
    assert_eq!(pool.amount(Color::Green), 0);
    assert_eq!(pool.restricted_total(), 2, "restricted mana not consumed by a non-I/S cast");
}

#[test]
fn restricted_pay_is_atomic_on_failure() {
    // {R}{R} for an instant with only 1 restricted R + 1 unrestricted U:
    // unpayable, and nothing is consumed.
    let mut pool = ManaPool::new();
    pool.add(Color::Blue, 1);
    pool.add_restricted(Color::Red, 1, SpendRestriction::InstantSorceryOnly);
    assert!(pool
        .pay_for_spell(&cost(&[r(), r()]), &is_kind())
        .is_err());
    assert_eq!(pool.amount(Color::Blue), 1);
    assert_eq!(pool.restricted_total(), 1);
}

#[test]
fn dragon_or_omen_mana_funds_a_dragon_but_not_a_bear() {
    use crate::card::CreatureType;
    // "Add one mana of any color, spend only on a Dragon or Omen spell."
    let dragon_kind = SpellKind {
        creature: true,
        creature_types: smallvec::smallvec![CreatureType::Dragon],
        ..Default::default()
    };
    let bear_kind = SpellKind { creature: true, ..Default::default() };
    let omen_kind = SpellKind { instant_or_sorcery: true, omen: true, ..Default::default() };

    assert!(SpendRestriction::DragonOrOmenSpell.allows(&dragon_kind), "funds a Dragon spell");
    assert!(SpendRestriction::DragonOrOmenSpell.allows(&omen_kind), "funds an Omen spell");
    assert!(!SpendRestriction::DragonOrOmenSpell.allows(&bear_kind), "not a plain creature");

    // A pool of one Dragon/Omen-restricted red pays a {R} Dragon, not a {R} bear.
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Red, 1, SpendRestriction::DragonOrOmenSpell);
    assert!(pool.clone().pay_for_spell(&cost(&[r()]), &dragon_kind).is_ok());
    assert!(pool.pay_for_spell(&cost(&[r()]), &bear_kind).is_err());
}

#[test]
fn planeswalker_restricted_mana_funds_only_walkers() {
    let walker_kind = SpellKind { planeswalker: true, ..Default::default() };
    let bear_kind = SpellKind { creature: true, ..Default::default() };
    assert!(SpendRestriction::PlaneswalkerSpellsOnly.allows(&walker_kind));
    assert!(!SpendRestriction::PlaneswalkerSpellsOnly.allows(&bear_kind));
    // A restricted pip pays a {G} planeswalker but not a {G} creature.
    let mut pool = ManaPool::new();
    pool.add_restricted(Color::Green, 1, SpendRestriction::PlaneswalkerSpellsOnly);
    assert!(pool.clone().pay_for_spell(&cost(&[g()]), &walker_kind).is_ok());
    assert!(pool.pay_for_spell(&cost(&[g()]), &bear_kind).is_err());
}

/// Chandra's Embercat: "only to cast an Elemental spell or a Chandra
/// planeswalker spell" (bug fix 2026-12-13: Chandra walkers were refused).
#[test]
fn embercat_mana_funds_elementals_and_chandra_walkers() {
    let r = SpendRestriction::ElementalOrChandraPlaneswalker;
    let elemental = SpellKind { creature: true, creature_types: smallvec::smallvec![crate::card::CreatureType::Elemental], ..Default::default() };
    let chandra = SpellKind { planeswalker: true, name: Some("Chandra, Torch of Defiance"), ..Default::default() };
    let jace = SpellKind { planeswalker: true, name: Some("Jace, the Mind Sculptor"), ..Default::default() };
    let bear = SpellKind { creature: true, name: Some("Grizzly Bears"), ..Default::default() };
    assert!(r.allows(&elemental) && r.allows(&chandra));
    assert!(!r.allows(&jace) && !r.allows(&bear));
}

/// Converge (`SpellKind::wants_converge`): the generic drain spreads
/// one-per-distinct-color before going deep into any bucket, so a
/// converge cast counts every color the pool can give it. The default
/// drain (colorless first, then WUBRG greedily) conserves colors on
/// purpose and here counts only three.
#[test]
fn converge_generic_drain_maximizes_distinct_colors() {
    let five = cost(&[ManaSymbol::Generic(5)]);
    let fill = |pool: &mut ManaPool| {
        pool.add(Color::White, 3);
        pool.add(Color::Blue, 1);
        pool.add(Color::Black, 1);
        pool.add(Color::Green, 1);
    };
    let drained = |before: &ManaPool, after: &ManaPool| {
        Color::ALL.into_iter().filter(|c| after.amount(*c) < before.amount(*c)).count()
    };

    // Default order: {5} out of {WWWUBG} goes W,W,W,U,B — three colors.
    let mut plain = ManaPool::new();
    fill(&mut plain);
    let before = plain.clone();
    plain.pay_for_spell(&five, &other_kind()).expect("payable");
    assert_eq!(drained(&before, &plain), 3, "default drain is WUBRG-greedy");

    // Converge: one from each of W,U,B,G first, then the leftover W —
    // four colors from the same pool and cost.
    let converge = SpellKind { wants_converge: true, ..Default::default() };
    let mut div = ManaPool::new();
    fill(&mut div);
    let before = div.clone();
    div.pay_for_spell(&five, &converge).expect("payable");
    assert_eq!(drained(&before, &div), 4, "converge drain spreads across colors");
}

/// Thieving Varmint's mana funds only a spell its caster doesn't own (CR
/// 106.6), and never an ability.
#[test]
fn spells_you_dont_own_restriction() {
    let r = SpendRestriction::SpellsYouDontOwn;
    assert!(r.allows(&SpellKind { not_owned: true, ..Default::default() }));
    assert!(!r.allows(&SpellKind::default()));
    assert!(!r.allows(&SpellKind { not_owned: true, activating_ability: true, ..Default::default() }));
}

/// CR 106.3 / 601.2h — the pool remembers which colours of its mana are snow;
/// a payment that spends a bucket spends its snow mana first, so paying {G}
/// from a snow Forest's green reports green snow, and paying {R} from a
/// non-snow Mountain beside it reports none.
#[test]
fn snow_colours_spent_follow_the_bucket_that_paid() {
    let mut pool = ManaPool::default();
    pool.add_snow(Color::Green, 1);
    pool.add(Color::Red, 1);
    let before = pool.clone();
    pool.pay(&cost(&[r()])).unwrap();
    assert_eq!(pool.settle_snow_colors_spent(&before), 0, "the red wasn't snow");
    let before = pool.clone();
    pool.pay(&cost(&[g()])).unwrap();
    assert_eq!(pool.settle_snow_colors_spent(&before), 1 << 4, "green snow");
    assert!(pool.is_empty());
}
