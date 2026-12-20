//! One frozen V9 probability per counterfactual decision, in file order.
// Same allocator swap as `bot_ladder` (on by default, `--no-default-features`
// restores the system allocator): this tool's time is engine simulation, and
// the suite's `every_simulating_binary_sets_mimalloc` keeps the list whole.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination_ml::counterfactual::Decision;
use crabomination_nn::PlayNet;
use std::io::BufRead;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let weights = args.next().expect("expected V9 safetensors path");
    let net = PlayNet::load(&std::fs::read(weights)?).map_err(|e| format!("{e:?}"))?;
    for path in args {
        for line in std::io::BufReader::new(std::fs::File::open(path)?).lines() {
            let row = Decision::parse(&line?, net.vocab_size())?;
            println!("{}", net.forward(&row.root));
        }
    }
    Ok(())
}
