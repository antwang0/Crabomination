//! CR 702.15b / 119.3 — lifelink damage is life gained, so while an
//! opponent's "gain becomes loss" applies (Tainted Remedy) a lifelinker's hit
//! costs its controller that much life instead.

use crate::card::Keyword;
use crate::game::GameState;
use crate::game::types::Attack;

/// `attacks` less its lifelink attackers, the biggest hit first, until their
/// combined hit no longer reaches `seat`'s life while its life gain becomes
/// loss: a 4-life seat swung 13 lifelink power into the defender's Tainted
/// Remedy and drew the game (CR 104.4a, 8 seats 32755 game 28). Pods only.
pub(crate) fn drop_lethal_lifelink(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    if !state.commander_game() || !state.life_gain_becomes_loss_now(seat) {
        return attacks;
    }
    let hit = |a: &Attack| -> i32 {
        state.computed_permanent(a.attacker).filter(|c| c.keywords().contains(&Keyword::Lifelink)).map_or(0, |c| {
            let strikes = if c.keywords().contains(&Keyword::DoubleStrike) { 2 } else { 1 };
            c.power.max(0).saturating_mul(strikes)
        })
    };
    let life = state.effective_life(seat);
    let mut attacks = attacks;
    while attacks.iter().map(hit).fold(0i32, i32::saturating_add) >= life {
        let Some(i) = (0..attacks.len()).filter(|&i| hit(&attacks[i]) > 0).max_by_key(|&i| hit(&attacks[i])) else {
            break;
        };
        attacks.remove(i);
    }
    attacks
}

#[cfg(test)]
mod tests {
    use crate::game::types::{Attack, AttackTarget};

    /// CR 702.15b / 104.4a — at 4 life under the defender's Tainted Remedy a
    /// pod seat keeps its lifelinker home; at 40 it swings.
    #[test]
    fn a_lifelink_hit_that_would_kill_its_controller_stays_home() {
        let mut g = crate::game::multi_player_game(3);
        let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        g.add_card_to_battlefield(1, crate::catalog::tainted_remedy());
        let mut def = crate::catalog::grizzly_bears();
        def.keywords.push(crate::card::Keyword::Lifelink);
        def.power = 5;
        let lifelinker = g.add_card_to_battlefield(0, def);
        let attacks = vec![
            Attack { attacker: lifelinker, target: AttackTarget::Player(1) },
            Attack { attacker: cmdr, target: AttackTarget::Player(1) },
        ];
        g.players[0].life = 4;
        let kept = super::drop_lethal_lifelink(&g, 0, attacks.clone());
        assert_eq!(kept.iter().map(|a| a.attacker).collect::<Vec<_>>(), vec![cmdr]);
        g.players[0].life = 40;
        assert_eq!(super::drop_lethal_lifelink(&g, 0, attacks).len(), 2);
    }
}
