# crate-public-surface 0.1.8

- Add the `interface` role for pure interface crates (`idiomatic.arch/interface-crate@0.1.0`): allows `src/lib.rs` contract re-exports and concept modules (forbidding `factory`, `service`, `adapters`, `view`, and `fixtures`), and allows `src/<concept>.rs` to expose `{interface,types,errors,schema,constants,concepts}` while keeping `fixtures` test-gated and forbidding `factory`, `service`, and `view`.
