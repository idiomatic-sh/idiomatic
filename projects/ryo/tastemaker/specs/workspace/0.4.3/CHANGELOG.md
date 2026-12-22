## 0.4.3

Bump ryo workspace version to 0.4.0.

## 0.4.2

Reject the retired scalar evaluator, projection callback variant, and retired P2 projection paths across Ryo crates. The operator rule also rejects scalar callbacks declared with `FnOnce` or a function pointer.

Preserve authored fault order when pruning selections. An invalid dynamic `Matches` pattern now raises `InvalidPattern` if the row reaches it before an absent-kind, empty-fact, or index-key check. Those checks previously could silently prune the row. Earlier rejecting conjuncts still short-circuit later fallible calls.

## 0.4.1

Use the shared CI commands for the SDK workspace.

## 0.4.0

Use the SDK as the sole edge. Require caller-selected provider registration and keep adapters out of the SDK.

## 0.3.67

Use rust-product 0.2.9 and idiomatic-project 0.4.3 for the renamed checks and manual releases.

## 0.3.66

Use `idiomatic-project@0.4.2`, `idiomatic-rust@0.3.21` and `no-language-names@0.4.3` for bracketed directives. Use `role-construction-at-root@0.3.17` to check scoped handles that implement multiple traits.

## 0.3.65

Use rust-product 0.2.8 for cross-platform testing.

## 0.3.64

Bump ryo workspace version to 0.3.4.

## 0.3.63

Use rust-product 0.2.7 for crate coverage and scoped feature checks.

## 0.3.62

Use rust-product 0.2.6 for scoped checks and optimized test dependencies.

## 0.3.61

Use rust-product 0.2.5 for the parallel merge gate.

## 0.3.60

Use rust-product 0.2.4 for the merge gate and bump Ryo product workspace version to 0.3.3.

## 0.3.59

Bump Ryo product workspace version to 0.3.2.

## 0.3.58

Bump Ryo workspace version parameter to `0.3.1`.

## 0.3.57

Bump Ryo workspace version parameter to `0.3.0`.

## 0.3.56

Bump `rust-product` to `0.2.3` (`asymptote-config@0.13.0`) for per-crate test and doctest tools.

## 0.3.55

- Bump `idiomatic-rust` to `0.3.20` (`no-operation-dependency-params@0.1.9` consuming wiring builder methods in `src/factory.rs`).

## 0.3.54

- Bump `idiomatic-rust` to `0.3.19` (`{cli}/src/languages.rs` edge wiring consistency) and `role-construction-at-root` to `0.3.16` (closed edge `cli`/`sdk` root and render factories).

## 0.3.53

Reorganize Ryo workspace composition across `idiomatic.arch`, `idiomatic.ryo.kernel`, `idiomatic.ryo.engine`, and `idiomatic.ryo.language` using `idiomatic.arch/idiomatic-rust@0.3.18` (no `inbound/use_cases/*` exemptions in `mirrored-types` or `one-type-per-name`).
