# 0.2.0

- Wire `idiomatic.arch/types-shape@0.1.0` on `src/*/types.rs` and `src/*/concepts/*/types.rs` (banning both inherent `impl` blocks and free functions; updated fixture to use `From<usize> for Batch`).
- Wire `idiomatic.arch/schema-shape@0.1.0` on `src/*/schema.rs` and `src/*/concepts/*/schema.rs`.
- Wire `idiomatic.arch/no-process-globals@0.1.0` on `src/**/*.rs` (excluding `**/*_test.rs`, `**/fixtures.rs`, `**/fixtures/**`).
- Wire `idiomatic.arch/no-adapter-dependencies@0.1.0` on `Cargo.toml` parameterized by `adapter-packages`.
