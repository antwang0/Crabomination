//! Audit: find cards that are implemented but **incomplete** — a printed
//! capability is missing or approximated.
//!
//! Companion to `core_rules::structural_audit`'s
//! `no_shipped_card_is_a_blank_stub` (which gates *blank* cards). Two
//! independent passes at the "looks done, isn't" class:
//!
//!   1. STRUCTURAL (comment-free, authoritative). Walks every card's
//!      serialized effect tree and flags:
//!        - **Dead modes**: a `ChooseMode` / `ChooseN` / `Escalate` arm that
//!          resolves to nothing (Sublime Epiphany's missing "counter target
//!          ability"). NOTE: needs human triage — a `Noop` mode is also the
//!          idiom for a deliberate "you may … (or decline)" (Elite
//!          Interceptor).
//!        - **Dead abilities**: a triggered / activated / loyalty ability
//!          whose `effect` is entirely empty.
//!
//!      An empty arm/ability is a bug by construction; no printed text needed.
//!
//!   2. COMMENT SCAN. Greps catalog `pub fn … -> CardDefinition` factories
//!      whose doc flags an approximation ("approximation", "modeled as",
//!      "omitted", "stub", "body only", "collapsed", …), regenerating a
//!      diffable incomplete-card inventory, cross-referenced with pass 1 to
//!      surface **stale comments** (says "omitted", but the code wires it, or
//!      vice versa).
//!
//!   3. INLINE SCAN (`--inline`, add `--seated` for pod-deck cards only).
//!      The same markers in `//` comments *inside* a factory body — where a
//!      back face's or one ability's approximation lives (Ral, Leyline
//!      Prodigy hid four that pass 2 never read). Historical notes ("was
//!      dropped until …") hit too: triage, not a gate.
//!
//! Run: `cargo run -p crabomination --bin audit_incomplete`
//!      `cargo run -p crabomination --bin audit_incomplete -- --comments-only`
//!      `cargo run -p crabomination --bin audit_incomplete -- --structural-only`

use crabomination::fxhash::HashSet;
use std::path::{Path, PathBuf};

use crabomination::audit::{DeadCapability, dead_capabilities};
use crabomination::catalog::all_known_factories;

// ── Pass 1: structural (serde-walk the effect tree) ──────────────────────────
//
// The walker lives in `crabomination::audit`, shared with the
// `core_rules::structural_audit` tests.

fn run_structural() {
    let mut seen: HashSet<String> = HashSet::default();
    let mut flagged: Vec<(String, Vec<DeadCapability>)> = Vec::new();
    let mut total = 0usize;

    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name.to_string()) {
            continue;
        }
        total += 1;
        let findings = dead_capabilities(&def);
        if !findings.is_empty() {
            flagged.push((def.name.to_string(), findings));
        }
    }

    flagged.sort_by(|a, b| a.0.cmp(&b.0));
    // Split reviewed cards from unreviewed so the headline number is the one
    // that needs work (a standing reviewed entry used to hide new findings).
    // The suite gates both halves — see `core_rules::structural_audit`.
    let reviewed: HashSet<&str> =
        crabomination::audit::REVIEWED_DEAD_MODES.iter().map(|(n, _)| *n).collect();
    let (known, fresh): (Vec<_>, Vec<_>) =
        flagged.iter().partition(|(name, _)| reviewed.contains(name.as_str()));
    eprintln!("── STRUCTURAL ──────────────────────────────────────────────");
    eprintln!(
        "Scanned {total} unique cards; {} need review ({} already reviewed).\n",
        fresh.len(),
        known.len(),
    );
    for (name, findings) in &fresh {
        for f in findings {
            eprintln!("  {name}  — {f}");
        }
    }
    for (name, _) in &known {
        let why = crabomination::audit::REVIEWED_DEAD_MODES
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, w)| *w)
            .unwrap_or("");
        eprintln!("  (reviewed) {name}  — {why}");
    }
    eprintln!();
}

// ── Pass 2: comment scan over the catalog source ─────────────────────────────

/// Substrings that flag a documented approximation / missing capability.
/// Lower-cased before matching.
const MARKERS: &[&str] = &[
    "approximat",
    "modeled as",
    "modelled as",
    "simplif",
    "stub",
    "todo",
    "fixme",
    "omit",
    "placeholder",
    "collapsed",
    "folded into",
    "body only",
    "not yet implement",
    "not implemented",
    "not modeled",
    "not wired",
    "can't model",
    "cannot model",
    "dropped",
];

fn catalog_src_dir() -> PathBuf {
    // CARGO_MANIFEST_DIR = .../crabomination; the catalog lives beside it.
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .expect("crate has a parent dir")
        .join("crabomination_catalog/src")
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// A marker counts only at the start of a word: "omit" inside Indomitable,
/// "todo" inside Brontodon and "simplif" inside Oversimplify are card names.
fn marker_hit(line_lc: &str) -> bool {
    let b = line_lc.as_bytes();
    MARKERS.iter().any(|m| {
        line_lc.match_indices(m).any(|(i, _)| i == 0 || !b[i - 1].is_ascii_alphanumeric())
    })
}

fn run_comment_scan() {
    let root = catalog_src_dir();
    let mut files = Vec::new();
    collect_rs_files(&root, &mut files);
    files.sort();

    let mut findings: Vec<(String, u32, String, String)> = Vec::new(); // (rel_path, line, fn, snippet)
    let mut factory_count = 0usize;

    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        let rel = file.strip_prefix(&root).unwrap_or(file).display().to_string();

        for (i, line) in lines.iter().enumerate() {
            if !line.contains("-> CardDefinition") {
                continue;
            }
            factory_count += 1;
            // Find the fn name on this line (or just above).
            let fn_name = (i.saturating_sub(2)..=i)
                .rev()
                .find_map(|j| extract_fn_name(lines[j]))
                .unwrap_or_else(|| "<unknown>".to_string());

            // Walk the contiguous doc-comment block immediately above the fn.
            let fn_line = (i.saturating_sub(2)..=i)
                .rev()
                .find(|&j| lines[j].trim_start().starts_with("pub fn"))
                .unwrap_or(i);
            let mut snippet: Option<String> = None;
            let mut j = fn_line;
            while j > 0 {
                j -= 1;
                let t = lines[j].trim_start();
                if t.starts_with("///") || t.starts_with("//!") || t.starts_with("//") {
                    if marker_hit(&t.to_lowercase()) && snippet.is_none() {
                        snippet = Some(t.trim_start_matches('/').trim().to_string());
                    }
                } else if t.is_empty() {
                    continue;
                } else {
                    break;
                }
            }
            if let Some(s) = snippet {
                findings.push((rel.clone(), (fn_line + 1) as u32, fn_name, s));
            }
        }
    }

    findings.sort();
    eprintln!("── COMMENT SCAN ────────────────────────────────────────────");
    eprintln!(
        "Scanned {} catalog files, {factory_count} factory fns; {} carry an approximation note.\n",
        files.len(),
        findings.len()
    );
    let mut last_file = String::new();
    for (file, line, fn_name, snippet) in &findings {
        if *file != last_file {
            eprintln!("\n=== {file} ===");
            last_file = file.clone();
        }
        let snip = if snippet.chars().count() > 100 {
            format!("{}…", snippet.chars().take(100).collect::<String>())
        } else {
            snippet.clone()
        };
        eprintln!("  {file}:{line}  {fn_name}()  — {snip}");
    }
    eprintln!();
}

/// Pass 3: marker comments inside each factory's brace-matched body.
fn run_inline_scan(seated_only: bool) {
    let root = catalog_src_dir();
    let mut files = Vec::new();
    collect_rs_files(&root, &mut files);
    files.sort();
    let seated: Option<String> = seated_only.then(|| {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pod/decks.rs"))
            .expect("pod/decks.rs")
    });
    let is_seated = |name: &str| {
        seated.as_ref().is_none_or(|src| {
            src.match_indices(name).any(|(i, _)| {
                let b = src.as_bytes();
                let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
                (i == 0 || !word(b[i - 1])) && b.get(i + name.len()).is_none_or(|&c| !word(c))
            })
        })
    };
    let mut hits = 0usize;
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        let rel = file.strip_prefix(&root).unwrap_or(file).display().to_string();
        let mut i = 0;
        while i < lines.len() {
            let Some(name) = lines[i].contains("-> CardDefinition").then(|| extract_fn_name(lines[i])).flatten()
            else {
                i += 1;
                continue;
            };
            let mut depth = 0i32;
            let mut opened = false;
            let mut notes = Vec::new();
            let mut j = i;
            while j < lines.len() {
                let t = lines[j].trim_start();
                if t.starts_with("//") && !t.starts_with("///") && marker_hit(&t.to_lowercase()) {
                    notes.push((j + 1, t.trim_start_matches('/').trim().to_string()));
                }
                let code = lines[j].split("//").next().unwrap_or("");
                depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
                opened |= code.contains('{');
                j += 1;
                if opened && depth <= 0 {
                    break;
                }
            }
            if !notes.is_empty() && is_seated(&name) {
                for (line, note) in notes {
                    hits += 1;
                    let note: String = note.chars().take(110).collect();
                    eprintln!("  {rel}:{line}  {name}()  — {note}");
                }
            }
            i = j.max(i + 1);
        }
    }
    eprintln!("\n{hits} inline marker comments{}.", if seated_only { " in seated cards" } else { "" });
}

/// Pull the function name out of a `pub fn name(...)` line, if present.
fn extract_fn_name(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("pub fn ")?;
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    (!name.is_empty()).then_some(name)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let comments_only = args.iter().any(|a| a == "--comments-only");
    let structural_only = args.iter().any(|a| a == "--structural-only");
    if args.iter().any(|a| a == "--inline") {
        run_inline_scan(args.iter().any(|a| a == "--seated"));
        return;
    }

    // The serialized-tree walk recurses as deep as the catalog's deepest
    // effect: a debug build overflowed the 8 MiB main thread. `bot_ladder`'s
    // worker stack size.
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            if !comments_only {
                run_structural();
            }
            if !structural_only {
                run_comment_scan();
            }
        })
        .expect("spawn the audit thread")
        .join()
        .expect("audit thread");
}
