## 0.3.54

- Bump `idiomatic-rust` to `0.3.19` (`{cli}/src/languages.rs` edge wiring consistency) and `role-construction-at-root` to `0.3.16` (closed edge `cli`/`sdk` root and render factories).

## 0.3.53

Reorganize Ryo workspace composition across `idiomatic.arch`, `idiomatic.ryo.kernel`, `idiomatic.ryo.engine`, and `idiomatic.ryo.language` using `idiomatic.arch/idiomatic-rust@0.3.18` (no `inbound/use_cases/*` exemptions in `mirrored-types` or `one-type-per-name`).
