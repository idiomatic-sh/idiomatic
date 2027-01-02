# idiomatic-project 0.5.2

- Updated to `crate-ci-tools@0.2.0` requiring an `output = "bmf"` `cargo bench ... --bench allocations` tool in `asymptote.toml` for every workspace crate containing `benches/allocations/main.rs`.
- Updated to `dhat-leak-and-scale@0.2.0` covering `**/benches/**/*.rs` alongside `**/tests/**/*.rs`.
- Added `no-hardcoded-alloc-ceilings@0.1.0` forbidding hardcoded non-zero `< N` / `<= N` allocation ceilings in allocation benchmarks and tests.
