//! Fill a browser bundle's asset directory: the client's fonts and cardback,
//! then either a list of where Scryfall keeps every catalog card's art, for
//! the browser to show it from there (`crabomination_art::links`, a few
//! minutes and 1.5 MB):
//!
//!     cargo run -p crabomination_art --bin fill_art -- --links <assets dir>
//!
//! or the art itself, into `cards/`, for a page without such a list to load
//! from its own host. Run it before serving and again after a deploy:
//!
//!     cargo run -p crabomination_art --bin fill_art -- <assets dir>
//!
//! The browser draws a name placeholder for any it does not find.
//!
//! The native client downloads only the art its matches show; pointing this
//! at its asset dir (`crabomination_client/assets` by default) fetches the
//! whole catalog up front instead, e.g. for offline play. Existing files are
//! skipped and cards Scryfall has no art for are remembered in
//! `cards/.unavailable.txt`, so a rerun fetches only what is new or failed
//! transiently. Interrupting it is safe (each image is written whole).

use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (links, dir) = match args.as_slice() {
        [dir] => (false, dir),
        [flag, dir] if flag == "--links" => (true, dir),
        _ => {
            eprintln!("usage: fill_art [--links] <assets dir>   (the `assets/` a browser bundle is served from)");
            std::process::exit(2);
        }
    };
    let dir = PathBuf::from(dir);
    crabomination_art::materialize_core_assets(&dir);
    // The client's walk (`crabomination_art::SpecSet` says why all of it).
    let mut spec_set = crabomination_art::SpecSet::default();
    let demo = crabomination::demo::build_demo_state();
    for player in &demo.players {
        for card in player.library.iter().chain(&player.hand).chain(&player.graveyard) {
            spec_set.visit(&card.definition);
        }
    }
    for factory in crabomination::catalog::all_known_factories() {
        spec_set.visit(&factory());
    }
    let specs = spec_set.into_specs();
    if links {
        match crabomination_art::links::write_links(&specs, &dir) {
            Ok(done) => println!("{done}"),
            Err(why) => {
                eprintln!("no list of card art: {why}");
                std::process::exit(1);
            }
        }
        return;
    }
    crabomination_art::purge_type_matched_token_art(&dir, crabomination_art::TOKEN_NAMES);
    crabomination_art::purge_token_art_without_face(&dir, crabomination_art::TOKEN_NAMES);
    println!("Filling {} ({} images in the catalog)", dir.join("cards").display(), specs.len());

    // Downloads log a line each; the legacy-PNG conversion before them is
    // silent until its summary, so its counters are reported here.
    let progress = crabomination_art::Progress::default();
    let reporter = {
        let progress = progress.clone();
        std::thread::spawn(move || {
            while !progress.finished.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_secs(5));
                if progress.converting.load(Ordering::Relaxed) {
                    let (done, total) = (progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
                    println!("  converting PNG art to JPEG: {done}/{total}");
                }
            }
        })
    };
    crabomination_art::ensure_card_images_with_progress(&specs, &dir, &progress);
    let _ = reporter.join();
}
