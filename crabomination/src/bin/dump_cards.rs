/// Dump every card definition from the catalog as JSON (or a scan-shaped TSV,
/// by flag) on stdout. Body: `crabomination::dump_cards`.
fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    crabomination::dump_cards::dump(&args, &mut std::io::stdout().lock())
}
