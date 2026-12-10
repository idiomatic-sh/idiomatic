# domain-adapter 0.2.1

- Upgrade `idiomatic.arch/no-process-globals` from `0.1.0` to `0.2.0`.

# domain-adapter 0.2.0

- Wire `idiomatic.arch/types-shape@0.1.0` on `src/*/types.rs` and `src/*/concepts/*/types.rs` (banning inherent `impl` blocks, business-logic trait `impl`s, and free/nested functions; updated fixture to use `From<usize> for Batch`).
- Wire `idiomatic.arch/schema-shape@0.1.0` on `src/*/schema.rs` and `src/*/concepts/*/schema.rs`.
- Wire `idiomatic.arch/no-process-globals@0.1.0` on `src/**/*.rs` (excluding `**/*_test.rs`, `**/fixtures.rs`, `**/fixtures/**`).
- Wire `idiomatic.arch/no-adapter-dependencies@0.1.0` on `Cargo.toml` parameterized by `adapter-packages`.
- Wire `idiomatic.arch/replay-covers-interface-methods@0.1.0` on `["src/**/*.rs", "benches/**/*.rs"]`.

# domain-adapter 0.1.0

Initial release: pure domain concept layout for opaque domain implementations (such as `domain/table/adapters/store`).
