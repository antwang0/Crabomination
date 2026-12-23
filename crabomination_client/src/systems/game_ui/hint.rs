//! The prompt line under the action buttons: what the viewer can do right now.

use super::*;

pub fn update_hint(
    view: Res<CurrentView>,
    targeting: Res<TargetingState>,
    legal_targets: Res<crate::game::LegalTargets>,
    blocking: Res<BlockingState>,
    binds: Res<crate::keybinds::Keybinds>,
    mut q: Query<&mut crate::mana_text::ManaText, With<HintText>>,
) {
    let Ok(mut t) = q.single_mut() else { return };
    // The keys the hints name, as bound now. The hints said "P" to pass,
    // skip and proceed; nothing binds P to any of them (it rolls the
    // planar die), and Pass is Space.
    use crate::keybinds::Action as A;
    let pass = binds.label(A::Pass);
    let attack = binds.label(A::Attack);
    let (flip, alt, menu) = (binds.label(A::Flip), binds.label(A::AltCost), binds.label(A::AbilityMenu));
    let Some(cv) = &view.0 else { return };
    // Nor is there anything for someone watching to do.
    if cv.game_over.is_some() || crate::systems::watching::is_watching(cv) {
        apply_hint(&mut t, String::new(), theme::ACCENT_GOLD, 13.0);
        return;
    }
    if targeting.active {
        // Say where a player target is clicked: nothing on the table looks
        // like a player, so "click on a target" left them guessing.
        let opponent_legal = legal_targets.enumerated
            && legal_targets.players.iter().any(|s| *s != cv.your_seat);
        let player_tip = if opponent_legal {
            " To target a player, click their portrait or their hand."
        } else {
            ""
        };
        let (msg, hint_color, hint_size) = if targeting.pending_decision_target {
            let src = if legal_targets.source_name.is_empty() {
                "A triggered ability".to_string()
            } else {
                legal_targets.source_name.clone()
            };
            let body = if legal_targets.description.is_empty() {
                "needs a target".to_string()
            } else {
                legal_targets.description.clone()
            };
            let skip = if legal_targets.declinable { " Esc skips it." } else { "" };
            (
                format!("⚡ {src}: {body}. Click / Enter on a highlighted target.{player_tip}{skip}"),
                theme::ACCENT_BLUE,
                15.0_f32,
            )
        } else if legal_targets.description.is_empty() {
            (
                format!("Click / Enter on a target.{player_tip} Tab / ← →: select. Esc cancels."),
                theme::ACCENT_GOLD,
                13.0_f32,
            )
        } else {
            // Cast-time slot 0, named: "Together as One: draw cards" tells the
            // player which half of a multi-target spell they are aiming.
            (
                format!(
                    "🎯 {}: {}. Click / Enter on a target.{} Tab / ← →: select. Esc cancels.",
                    legal_targets.source_name, legal_targets.description, player_tip,
                ),
                theme::ACCENT_GOLD,
                13.0_f32,
            )
        };
        apply_hint(&mut t, msg, hint_color, hint_size);
        return;
    }
    if !cv.stack.is_empty() {
        let your_priority = cv.priority == cv.your_seat;
        use crabomination::net::StackItemKind;
        // Style the hint based on the top-of-stack kind so triggered
        // abilities visually stand out from spells (and from idle
        // status messages). Triggers are the most "surprising" event —
        // they can fire without the player initiating anything — so
        // they get the boldest treatment.
        let (style_text, style_color, style_size) = if your_priority {
            match cv.stack.last() {
                Some(StackItemView::Known(k)) => {
                    let ctrl = if k.controller == cv.your_seat {
                        "Your".to_string()
                    } else {
                        format!("{}'s", player_name(cv, k.controller))
                    };
                    let tgt = k
                        .target
                        .as_ref()
                        .map(|t| format!(" targeting {}", target_display(cv, t)))
                        .unwrap_or_default();
                    match k.kind {
                        StackItemKind::Trigger => (
                            format!(
                                "⚡ TRIGGER: {} {}{}. Respond from hand, or {pass} to let it resolve.",
                                ctrl, k.name, tgt
                            ),
                            theme::ACCENT_BLUE,
                            16.0_f32,
                        ),
                        StackItemKind::Spell => (
                            format!(
                                "↻ {} {} on stack{}. Respond from hand, or {pass} to let it resolve.",
                                ctrl, k.name, tgt
                            ),
                            theme::ACCENT_ORANGE,
                            14.0_f32,
                        ),
                    }
                }
                _ => (
                    format!("{} item(s) on stack. {pass} = let it resolve.", cv.stack.len()),
                    theme::ACCENT_GOLD,
                    13.0_f32,
                ),
            }
        } else {
            (
                format!("Waiting for {} to act on the stack.", player_name(cv, cv.priority)),
                theme::text_secondary(),
                13.0_f32,
            )
        };
        apply_hint(&mut t, style_text, style_color, style_size);
        return;
    }
    let your_seat = cv.your_seat;
    let viewer_is_defending = cv.step == TurnStep::DeclareBlockers
        && cv.declares_blocks(your_seat)
        && cv.priority == your_seat
        && !blocking.declared;
    if viewer_is_defending {
        let msg = if blocking.selected_blocker.is_some() {
            "Click / Enter on an attacker to assign the block. Esc cancels.".to_string()
        } else {
            format!("Click / Enter on a creature to block with it. Tab / ← →: select. {pass} skip.")
        };
        apply_hint(&mut t, msg, theme::ACCENT_GOLD, 13.0);
        return;
    }
    // Master Warcraft — someone took over this turn's declarations. Say who,
    // and (when it's the viewer) whose creatures they're picking from.
    if let Some(chooser) = cv.combat_chooser
        && matches!(cv.step, TurnStep::DeclareAttackers | TurnStep::DeclareBlockers)
    {
        let attacks = cv.step == TurnStep::DeclareAttackers;
        let what = if attacks { "attackers" } else { "blocks" };
        let msg = if chooser == your_seat {
            let whose = if attacks {
                cv.active_player
            } else {
                default_attack_target_seat(cv)
            };
            if whose == your_seat {
                format!("You choose this turn's {what}. {pass} = declare none.")
            } else {
                format!(
                    "You choose this turn's {what} — from {}'s creatures. {pass} = declare none.",
                    player_name(cv, whose)
                )
            }
        } else {
            format!("{} chooses this turn's {what}.", player_name(cv, chooser))
        };
        apply_hint(&mut t, msg, theme::ACCENT_GOLD, 13.0);
        return;
    }
    // Whose *move* it is is priority, not whose turn it is. Keying this on
    // the turn player told a viewer holding priority on the opponent's turn
    // — the whole window in which you respond to their spell — that the
    // opponent was "thinking", while the game sat waiting on the viewer.
    let you_have_priority = cv.priority == your_seat;
    let body = match (you_have_priority, cv.active_player == your_seat, cv.step) {
        (true, true, TurnStep::PreCombatMain) | (true, true, TurnStep::PostCombatMain) => {
            format!("Click / Enter to play. Tab / ← →: select. {flip} flip · {alt} alt · {menu} ability. {pass} pass.")
        }
        // Declared once a combat (CR 508.1): what is left is the window after.
        (true, true, TurnStep::DeclareAttackers) if cv.battlefield.iter().any(|c| c.attacking) => {
            format!("Your attack is in. {pass} = go on to blocks.")
        }
        (true, true, TurnStep::DeclareAttackers) if attack_all(cv).next().is_none() => {
            format!("No creature of yours can attack. {pass} to go on.")
        }
        (true, true, TurnStep::DeclareAttackers) => {
            format!("{attack} = Attack with all eligible creatures. {pass} = Pass (no attack).")
        }
        (true, true, TurnStep::DeclareBlockers) => {
            // The defenders act first here: with priority back, they have.
            format!("Blocks are in. {pass} = go on to combat damage.")
        }
        (true, true, _) => format!("You have priority. {pass} to pass."),
        // The opponent's turn, but the viewer holds priority: this is the
        // response window, and it is waiting on them.
        (true, false, _) => {
            format!("Your priority — respond, or {pass} to pass.")
        }
        // Someone else is to act: nothing for the viewer to do, and the
        // "Ana is thinking…" chip at the top of the table (`systems::thinking`)
        // says who — after a 0.6 s wait, so a quick pass doesn't flicker it,
        // and naming a pending decision's chooser rather than the priority
        // holder. This line said "Bot 1 is thinking…" too, so a long think
        // read it twice on one screen.
        (false, ..) => String::new(),
    };
    apply_hint(&mut t, body, theme::ACCENT_GOLD, 13.0);
}

/// Apply `(text, colour, size)` to the hint chip, skipping the write
/// when the field already matches. Avoids spurious change-detection
/// fanout from per-frame writes (this system runs every frame).
///
/// Takes the `Mut` itself: coercing a `Mut<ManaText>` to `&mut ManaText`
/// is a `DerefMut`, which marks the component changed before any
/// comparison here could skip the write. The chip is mana text so a target
/// prompt's cost ("Pay {2}") draws as pips.
fn apply_hint(text: &mut Mut<crate::mana_text::ManaText>, new_text: String, new_color: Color, new_size: f32) {
    if text.text() != new_text {
        text.set(&new_text);
    }
    if text.color != new_color {
        text.color = new_color;
    }
    if text.size != new_size {
        text.size = new_size;
    }
}

/// Sync the dark-tinted hint chip's visibility to the current
/// `HintText` content. Lives in its own system so every early-return
/// path in `update_hint` (game-over, targeting, stack, blocking, etc.)
/// is covered without per-branch ceremony.
pub fn sync_hint_chip_visibility(
    text_q: Query<&crate::mana_text::ManaText, With<HintText>>,
    lesson: Res<crate::lesson::Lesson>,
    mut chip_q: Query<&mut Node, With<HintChip>>,
) {
    let Ok(text) = text_q.single() else { return };
    let Ok(mut chip) = chip_q.single_mut() else { return };
    // The coach says it better, and once.
    let shown = !text.text().is_empty() && !lesson.is_coaching();
    let target = if shown { Display::Flex } else { Display::None };
    if chip.display != target {
        chip.display = target;
    }
}
