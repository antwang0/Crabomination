// Same allocator swap as `bot_ladder` (on by default, `--no-default-features`
// restores the system allocator): this tool's time is engine simulation, and
// the suite's `every_simulating_binary_sets_mimalloc` keeps the list whole.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination::server::{net_eval, posterior};
use crabomination::table_selfplay::Mode;
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 3, "native|rated|client seed games");
    let decks = posterior::CensusDecks::parse(&args[0]).unwrap();
    let seed = args[1].parse::<u64>().unwrap();
    let n = args[2].parse::<u64>().unwrap();
    posterior::pin_universe(Some(Mode::SealedFra));
    net_eval::load_slot(
        net_eval::SLOT_BEST,
        std::path::Path::new("nets/fra-v9-s43.safetensors"),
    )
    .unwrap();
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(move || {
            for i in 0..n {
                posterior::value::export(seed + i * 16, decks);
            }
        })
        .unwrap()
        .join()
        .unwrap();
    let stats = posterior::stats();
    eprintln!("posterior stats {stats:?}");
    assert_eq!(stats.1, 0);
}
