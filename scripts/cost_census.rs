//! Census: every spell and every activated ability with a mana cost, paid twice: off a pool filled by
//! hand and off lands that make the same. A row is a cost tapping can't pay (`PART=k/12`, a minute
//! in all). Built and run as `payer_census.rs`. 2026-12-24: 16 rows, all the board's five lands a
//! colour, after Ulalek's {C/W} pips.
use crabomination::card::*; use crabomination::catalog; use crabomination::game::types::*; use crabomination::game::*; use crabomination::mana::Color;
fn board(lands: bool) -> GameState {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0; g.step = TurnStep::PreCombatMain; g.priority.player_with_priority = 0; g.turn_number = 7;
    let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda()); g.players[0].commanders.push(c);
    for seat in 0..3 {
        for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::hill_giant, catalog::serra_angel, catalog::ornithopter, catalog::glorious_anthem, catalog::bonesplitter] {
            for _ in 0..2 { let id = g.add_card_to_battlefield(seat, f()); g.clear_sickness(id); }
        }
        for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::lightning_bolt, catalog::island, catalog::sol_ring, catalog::divination, catalog::glorious_anthem] {
            for _ in 0..2 { g.add_card_to_graveyard(seat, f()); g.add_card_to_library(seat, f()); g.add_card_to_library(seat, f()); }
            g.add_card_to_hand(seat, f());
        }
        g.players[seat].energy = 9;
    }
    for f in [catalog::snow_covered_plains as fn() -> CardDefinition, catalog::snow_covered_island, catalog::snow_covered_swamp, catalog::snow_covered_mountain, catalog::snow_covered_forest, catalog::wastes] {
        for _ in 0..5 { let id = g.add_card_to_battlefield(0, f()); if !lands { g.battlefield_find_mut(id).unwrap().tapped = true; } }
    }
    if !lands { for c in Color::ALL { g.players[0].mana_pool.add(c, 10); } g.players[0].mana_pool.add_colorless(10); }
    g
}
fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let (part, of) = std::env::var("PART").ok().and_then(|s| { let (a, b) = s.split_once('/')?; Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)) }).unwrap_or((0, 1));
    std::panic::set_hook(Box::new(|_| {}));
    let mut seen = std::collections::HashSet::new(); let (mut n, mut rows) = (0, 0);
    let (pool, taps) = (board(false), board(true));
    for (k, f) in catalog::all_known_factories().into_iter().enumerate() {
        if k % of != part { continue; }
        let d = f();
        if !seen.insert(d.name) || (!names.is_empty() && !names.iter().any(|x| x == d.name)) || d.is_land() && d.activated_abilities.is_empty() { continue; }
        n += 1;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut bad = vec![];
            let both = |act: &dyn Fn(&mut GameState) -> Option<GameAction>| -> Option<String> {
                let mut a = pool.clone(); let act_a = act(&mut a)?;
                a.perform_action(act_a).ok()?;
                let mut b = taps.clone(); let act_b = act(&mut b)?;
                b.perform_action(act_b).err().map(|e| format!("{e:?}"))
            };
            let aim = |g: &GameState, e: &crabomination::effect::Effect, id| g.auto_targets_for_effect_all_slots_kicked(e, 0, None, false, Some(id));
            if !d.is_land() && let Some(e) = both(&|g| {
                let id = g.add_card_to_hand(0, d.clone()); let (t, rest) = aim(g, &d.effect, id);
                Some(GameAction::CastSpell { card_id: id, target: t, additional_targets: rest, mode: None, x_value: d.cost.has_x().then_some(2) })
            }) { bad.push(format!("cast {e}")); }
            let text = format!("{d:?}");
            macro_rules! alt { ($($v:ident $needle:literal $kicked:literal $gy:literal $($k:ident: $e:expr),*);* $(;)?) => {$(
                if text.contains($needle) && let Some(e) = both(&|g| {
                    let id = if $gy { g.add_card_to_graveyard(0, d.clone()) } else { g.add_card_to_hand(0, d.clone()) };
                    let (t, rest) = g.auto_targets_for_effect_all_slots_kicked(&d.effect, 0, None, $kicked, Some(id));
                    Some(GameAction::$v { card_id: id, target: t, additional_targets: rest, mode: None, x_value: d.cost.has_x().then_some(2), $($k: $e),* })
                }) { bad.push(format!("{} {e}", stringify!($v))); }
            )*} }
            macro_rules! bare { ($($v:ident $needle:literal)*) => {$(
                if text.contains($needle) && let Some(e) = both(&|g| Some(GameAction::$v { card_id: g.add_card_to_hand(0, d.clone()) })) { bad.push(format!("{} {e}", stringify!($v))); }
            )*} }
            alt!(CastSpellKicked "Kicker" true false; CastSpellBuyback "buyback: Some" false false; CastSpellEntwine "ntwine" false false; CastAdventure "adventure: Some" false false;
                CastPrototype "prototype: Some" false false; CastSpellBack "back_face: Some" false false; CastGift "gift: Some" false false; CastOmen "omen: Some" false false;
                CastSpellAlternative "alternative_cost: Some" false false pitch_card: None; CastSpellSquad "Squad" false false times: 2; CastSpellMultikicked "ultikick" true false times: 2;
                CastSpellReplicate "Replicate" false false times: 2; CastFlashback "Flashback" false true; CastEscape "Escape" false true exile_cards: vec![];
                CastHarmonize "Harmonize" false true tap_creature: None; CastMayhem "Mayhem" false true);
            bare!(Suspend "Suspend" Foretell "Foretell" Plot "Plot" CastFaceDown "Morph" CastFaceDown "Disguise" ActivateDiscardAbility "discard" Landcycle "cycling");
            if text.contains("Cycling") && let Some(e) = both(&|g| Some(GameAction::Cycle { card_id: g.add_card_to_hand(0, d.clone()), x_value: None })) { bad.push(format!("Cycle {e}")); }
            if text.contains("Equip(") && let Some(e) = both(&|g| {
                let id = g.add_card_to_battlefield(0, d.clone());
                Some(GameAction::Equip { equipment: id, target: g.battlefield.iter().find(|c| c.controller == 0 && c.definition.is_creature())?.id })
            }) { bad.push(format!("Equip {e}")); }
            for (i, a) in d.activated_abilities.iter().enumerate() {
                if a.mana_cost.symbols.is_empty() || a.from_hand || a.from_graveyard { continue; }
                if let Some(e) = both(&|g| {
                    let id = g.add_card_to_battlefield(0, d.clone()); g.clear_sickness(id);
                    if let Some(c) = g.battlefield_find_mut(id) { if let Some((k, n)) = a.remove_counter_cost { c.add_counters(k, n); } }
                    let (t, rest) = aim(g, &a.effect, id);
                    Some(GameAction::ActivateAbility { card_id: id, ability_index: i, target: t, additional_targets: rest, x_value: a.mana_cost.has_x().then_some(2), mode: None })
                }) { bad.push(format!("[{i}] {e}")); }
            }
            bad
        }));
        match r { Ok(b) if b.is_empty() => {}, Ok(b) => { rows += 1; println!("{}: {}", d.name, b.join("; ")); }, Err(_) => println!("PANIC {}", d.name) }
    }
    eprintln!("{n} cards, {rows} rows");
}
