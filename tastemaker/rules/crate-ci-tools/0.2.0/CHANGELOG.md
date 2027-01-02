# crate-ci-tools 0.2.0

- Require every workspace crate containing `benches/allocations/main.rs` to wire an `output = "bmf"` allocation benchmark tool in `asymptote.toml` inside its single consistent `crate/<name>` shard with groups `memory` and `pr`, running `cargo bench ... --bench allocations` targeting `-p`/`--package <pkg>` under a closed argv allowlist.
