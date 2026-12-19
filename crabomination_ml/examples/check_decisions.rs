//! Decode and batch a complete dataset without training or loading a checkpoint.
use crabomination_ml::counterfactual::{Decision, batch};
use std::io::BufRead;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let vocab = crabomination::server::net_eval::vocab().size();
    for path in std::env::args().skip(1) {
        let mut rows = Vec::new();
        let mut roots = 0;
        let mut actions = 0;
        for line in std::io::BufReader::new(std::fs::File::open(&path)?).lines() {
            rows.push(Decision::parse(&line?, vocab)?);
            roots += 1;
            if rows.len() == 64 {
                actions += batch(&rows, &candle_core::Device::Cpu)?.values.elem_count();
                rows.clear();
            }
        }
        if !rows.is_empty() {
            actions += batch(&rows, &candle_core::Device::Cpu)?.values.elem_count();
        }
        assert!(roots > 0);
        println!("{path} {roots} roots {actions} actions");
    }
    Ok(())
}
