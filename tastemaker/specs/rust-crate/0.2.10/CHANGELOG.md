# rust-crate 0.2.10

- Support the 2-zone SDK edge layout (`src/public/` + `src/internal/`): `crate-root` declares `mod internal;` and `mod public;` when `entries` is present, `tested-by-cases` and `domain-unit-cases` recognize `src/public.rs`, and `thin-command` covers `src/internal/*/*/entry.rs` and `src/public/*/client.rs`.
- Allow `cargo-manifest-shape` to accept either `[lints] workspace = true` or a full workspace-mirror lint override (`[lints.rust]`, `[lints.clippy]`, `[lints.rustdoc]` denying `dead_code`, `private_interfaces`, `unnameable_types`, `unwrap_used`, `expect_used`, `as_conversions`, `wildcard_enum_match_arm`, `missing_crate_level_docs`), paired with `idiomatic.arch/no-unsafe-source@0.1.0` forbidding any handwritten `unsafe` syntax tokens in production `src/**/*.rs`.

# rust-crate 0.2.9

- Zero-mirror Cargo manifest, README, lib root, and standard test/bench layout.
