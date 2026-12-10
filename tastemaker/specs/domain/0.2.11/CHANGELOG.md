# domain 0.2.11

- Pin `idiomatic.arch/concept@0.3.3` and `idiomatic.arch/no-process-globals@0.2.0`.

# 0.2.10

- Update `domain-operations` so `composed-services` constructors (`new(...)`) also accept Form B `*Parts<E>` struct-pattern parameter destructuring (`pub fn new(Parts { a, b, ... }: Parts<E>) -> Self { Self { a, b, ... } }`) by extracting shorthand `record-pat-field` bindings from `param-list` of `composed-ctors` alongside top-level `"parameter"` bindings, while still rejecting renamed/swapped or extra destructured bindings.

# 0.2.9

- Wire `idiomatic.arch/schema-shape@0.1.0` on `src/*/schema.rs` and `src/*/concepts/*/schema.rs`.
- Wire `idiomatic.arch/types-shape@0.1.0` on `src/*/types.rs` and `src/*/concepts/*/types.rs` to ban inherent `impl` blocks, business-logic trait `impl`s, and functions outside standard trait `impl`s in `types.rs`.
- Wire `idiomatic.arch/no-process-globals@0.1.0` on `src/**/*.rs` (excluding `**/*_test.rs`, `**/fixtures.rs`, `**/fixtures/**`).
- Wire `idiomatic.arch/no-adapter-dependencies@0.1.0` on `Cargo.toml` parameterized by `adapter-packages`.
- Wire `idiomatic.arch/replay-covers-interface-methods@0.1.0` on `["src/**/*.rs", "benches/**/*.rs"]`.

# 0.2.8

- Add `role-filenames` on `src/**` querying `filesystem.file` directly so manual `[[templates]]` entries in `tastemaker.toml` cannot bypass `concept#closed` to smuggle domain-named files (`service/classify.rs`, `schema/row.rs`, `types/refusal.rs`, nested pseudo-concepts, non-role collection helpers, or non-canonical test files) into a domain crate's `src/`.
