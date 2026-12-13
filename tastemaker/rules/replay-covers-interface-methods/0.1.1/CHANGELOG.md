## 0.1.1

Keep caller-selected implementations behind the contracts owned by their consumers.

# replay-covers-interface-methods

## 0.1.0

New. In any crate that contains at least one `benches/**/*.rs` file, verifies that every method declared on a service trait in `src/**/interface.rs` that is implemented in the same crate's `src/**/service.rs` or `src/**/use_case.rs` is exercised in `benches/**/*.rs`. Pure handle/port traits not implemented by the crate's own services and crates without `benches/` are excluded.
