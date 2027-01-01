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
    let Some(cv) = &view.0 else { return };
    let touch = binds.fingers();
    // A finger has the button's own words to look for, and no way to go from
    // card to card.
    let does = super::buttons::pass_does(cv, (!blocking.declared).then_some(&blocking.assignments));
    let pass = if touch { does.to_string() } else { binds.label(A::Pass) };
    let attack = if touch { "Attack All".into() } else { binds.label(A::Attack) };
    let (choose, esc) = (binds.choose(), binds.esc());
    let select = if touch { String::new() } else { format!(" {}: select.", binds.steps()) };
    // The button for it is there while it can be.
    let cancels = if touch { String::new() } else { format!(" {esc} cancels.") };
    let resolves = if touch { "Resolve.".to_string() } else { format!("{pass} to let it resolve.") };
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
            if touch { " A player is aimed at by their portrait." } else { " To target a player, click their portrait or their hand." }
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
            let skip = if legal_targets.declinable { if touch { " Or skip it.".into() } else { format!(" {esc} skips it.") } } else { String::new() };
            (
                format!("⚡ {src}: {body}. {choose} on a highlighted target.{player_tip}{skip}"),
                theme::ACCENT_BLUE,
                15.0_f32,
            )
        } else if legal_targets.description.is_empty() {
            (
                format!("{choose} on a target.{player_tip}{select}{cancels}"),
                theme::ACCENT_GOLD,
                13.0_f32,
            )
        } else {
            // Cast-time slot 0, named: "Together as One: draw cards" tells the
            // player which half of a multi-target spell they are aiming.
            (
                format!(
                    "🎯 {}: {}. {choose} on a target.{}{select}{cancels}",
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
        let your_priority = cv.you_act();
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
                                "⚡ TRIGGER: {} {}{}. Respond from hand, or {resolves}",
                                ctrl, k.name, tgt
                            ),
                            theme::ACCENT_BLUE,
                            16.0_f32,
                        ),
                        StackItemKind::Spell => (
                            format!(
                                "↻ {} {} on stack{}. Respond from hand, or {resolves}",
                                ctrl, k.name, tgt
                            ),
                            theme::ACCENT_ORANGE,
                            14.0_f32,
                        ),
                    }
                }
                _ => (
                    format!("{} on the stack. {pass} = let it resolve.", crate::ui_kit::count(cv.stack.len(), "item")),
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
        && cv.you_act()
        && !blocking.declared;
    if viewer_is_defending {
        let msg = if blocking.selected_blocker.is_some() {
            format!("{choose} on an attacker to assign the block.{cancels}")
        } else {
            let skip = if blocking.assignments.is_empty() { "skips" } else { "confirms" };
            format!("{choose} on a creature to block with it.{select} {pass} {skip}.")
        };
        apply_hint(&mut t, msg, theme::ACCENT_GOLD, 13.0);
        return;
    }
    // Master Warcraft — someone took over this turn's declarations. Say who,
    // and (when it's the viewer) whose creatures they're picking from.
    if let Some(chooser) = cv.combat_chooser
        && matches!(cv.step, TurnStep::DeclareAttackers | TurnStep::DeclareBlockers)
        && !combat_choice_made(cv, &blocking)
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
    let you_have_priority = cv.you_act();
    let body = match (you_have_priority, cv.has_turn(your_seat), cv.step) {
        // How to play at all, for each player's first two turns; it is on the
        // "?" sheet from then on.
        (true, true, TurnStep::PreCombatMain | TurnStep::PostCombatMain) => {
            if cv.turn as usize > 2 * cv.players.len() {
                return apply_hint(&mut t, String::new(), theme::ACCENT_GOLD, 13.0);
            }
            if touch {
                let words = "Tap a card to read it, and again to play it. Two fingers: its other uses.";
                return apply_hint(&mut t, words.into(), theme::ACCENT_GOLD, 13.0);
            }
            let menu = binds.label(A::AbilityMenu);
            let ways = match binds.pad() {
                // A right click has them all.
                Some(make) => format!("{} other uses", make.name(GamepadButton::RightTrigger2)),
                None => format!("{} flip · {} alt", binds.label(A::Flip), binds.label(A::AltCost)),
            };
            format!("{choose} to play.{select} {ways} · {menu} ability. {pass} pass.")
        }
        // Declared once a combat (CR 508.1): what is left is the window after.
        (true, true, TurnStep::DeclareAttackers) if !super::table_awareness::planning_attack(cv) => {
            format!("Your attack is in. {pass} = go on to blocks.")
        }
        (true, true, TurnStep::DeclareAttackers) if attack_all(cv).next().is_none() => {
            format!("No creature of yours can attack. {pass} = go on.")
        }
        (true, true, TurnStep::DeclareAttackers) => {
            let of_theirs = |id: &CardId| cv.battlefield.iter().any(|c| c.id == *id && c.controller != your_seat);
            let team = if cv.legal_attackers.iter().any(of_theirs) { " Your team attacks together." } else { "" };
            if touch {
                let words = format!("Tap the creatures that attack, then whom they attack. Or Attack All.{team}");
                return apply_hint(&mut t, words, theme::ACCENT_GOLD, 13.0);
            }
            format!("{attack} = Attack with all eligible creatures. {pass} = Pass (no attack).{team}")
        }
        // The active player gets priority here only once blocks are in
        // (CR 509.4).
        (true, true, TurnStep::DeclareBlockers) => {
            format!("Blocks are in. {pass} = go on to combat damage.")
        }
        (true, true, _) if touch => "You have priority: respond, or Pass.".into(),
        (true, true, _) => format!("You have priority. {pass} to pass."),
        // The opponent's turn, but the viewer holds priority: this is the
        // response window, and it is waiting on them.
        (true, false, _) => {
            if touch {
                return apply_hint(&mut t, "Your priority: respond, or Pass.".into(), theme::ACCENT_GOLD, 13.0);
            }
            format!("Your priority — respond, or {pass} to pass.")
        }
        // Someone else is to act: nothing for the viewer to do, and the
        // "Ana is thinking…" line over this one (`systems::thinking`) says who — after a 0.6 s wait, so a quick pass doesn't flicker it,
        // and naming a pending decision's chooser rather than the priority
        // holder. This line said "Bot 1 is thinking…" too, so a long think
        // read it twice on one screen.
        (false, ..) => String::new(),
    };
    apply_hint(&mut t, body, theme::ACCENT_GOLD, 13.0);
}

/// Are this step's attackers (or blocks) declared already? What is left of
/// the step is for responses.
fn combat_choice_made(cv: &crabomination::net::ClientView, blocking: &BlockingState) -> bool {
    match cv.step {
        TurnStep::DeclareAttackers => cv.battlefield.iter().any(|c| c.attacking),
        _ => blocking.declared || cv.battlefield.iter().any(|c| !c.blocking_attackers.is_empty()),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The hint line for `cv`, with nothing being picked.
    fn hint(cv: crabomination::net::ClientView) -> String {
        let mut app = App::new();
        app.insert_resource(CurrentView(Some(cv)))
            .init_resource::<TargetingState>()
            .init_resource::<crate::game::LegalTargets>()
            .init_resource::<BlockingState>()
            .init_resource::<crate::keybinds::Keybinds>()
            .add_systems(Update, update_hint);
        let line = app.world_mut().spawn((crate::mana_text::ManaText::new("", 13.0, theme::ACCENT_GOLD), HintText)).id();
        app.update();
        app.world().get::<crate::mana_text::ManaText>(line).unwrap().text().to_string()
    }

    /// The combat hints follow the declaration: "Attack with all" went on
    /// showing after the attack, "Opponent is assigning blocks" after the
    /// blocks.
    #[test]
    fn combat_hints_move_on_once_declared() {
        let mut state = crabomination::demo::build_demo_state_seeded(7);
        state.add_card_to_battlefield(0, crabomination::catalog::grizzly_bears());
        let mut cv = crabomination::server::view::project(&state, 0);
        (cv.active_player, cv.priority, cv.step) = (0, 0, TurnStep::DeclareAttackers);
        cv.pending_decision = None;
        cv.legal_attackers.clear();
        assert!(hint(cv.clone()).starts_with("No creature of yours can attack."));
        cv.legal_attackers = vec![cv.battlefield[0].id];
        assert!(hint(cv.clone()).contains("Attack with all") && !hint(cv.clone()).contains("team"));
        // CR 805: a teammate declares for the team whose turn it is.
        let mut team = cv.clone();
        team.shared_team_turns = true;
        for p in &mut team.players {
            p.team = 0;
        }
        (team.your_seat, team.priority) = (1, 1);
        assert!(team.has_turn(1) && hint(team).ends_with("Your team attacks together."));
        cv.battlefield[0].attacking = true;
        assert!(hint(cv.clone()).starts_with("Your attack is in."), "{}", hint(cv.clone()));
        cv.step = TurnStep::DeclareBlockers;
        assert!(hint(cv).starts_with("Blocks are in."));
    }

    /// A counterspell's target is named: it is on the stack, not the table.
    #[test]
    fn a_spell_target_is_named() {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        let id = CardId(4242);
        cv.stack = vec![StackItemView::Known(crabomination::net::KnownStackItem {
            target_label: None,
            source: id,
            controller: 1,
            name: "Lightning Bolt".into(),
            target: None,
            additional_targets: vec![],
            kind: crabomination::net::StackItemKind::Spell,
        })];
        assert_eq!(super::super::stack_panel::target_display(&cv, &Target::Permanent(id)), "Lightning Bolt");
        assert_eq!(super::super::stack_panel::target_display(&cv, &Target::Permanent(CardId(4243))), "a card you can't see");
    }
}
