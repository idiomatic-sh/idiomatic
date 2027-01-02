# rust-crate 0.2.11

- Added optional `allocation-bench` placement at `benches/allocations/main.rs`.
- Extended `cargo-manifest-shape` to require `[[bench]] name = "allocations"`, `path = "benches/allocations/main.rs"`, `harness = false` whenever `benches/allocations/main.rs` is present.
