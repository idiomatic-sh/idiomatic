# 0.5.1

- Wire `idiomatic.arch/no-process-globals@0.1.0` on `src/**/*.rs` (excluding tests, fixtures, and acceptance suites).
- Wire `idiomatic.arch/schema-shape@0.1.0` on `src/domain/*/schema.rs` and `src/domain/*/concepts/*/schema.rs`.
- Wire `idiomatic.arch/types-shape@0.1.0` on `src/**/types.rs` (excluding `**/*_test.rs`) to ban both inherent `impl` blocks and free functions in `types.rs`.
- Wire `idiomatic.arch/no-adapter-dependencies@0.1.0` on `Cargo.toml` parameterized by `adapter-packages`.
