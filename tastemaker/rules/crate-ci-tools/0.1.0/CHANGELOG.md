# crate-ci-tools 0.1.0

Initial release of `idiomatic.arch/crate-ci-tools`: every workspace crate must have complete CI coverage in `asymptote.toml` — `clippy`, `test`, `doc` (for library crates with `src/lib.rs`), and `replay` (for crates with `benches/performance.rs`), via per-crate tools or workspace-wide `--workspace` tools in the required CI groups.
