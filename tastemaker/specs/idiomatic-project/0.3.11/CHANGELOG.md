## 0.3.11

Wire `idiomatic.arch/crate-ci-tools@0.2.0` (requiring BMF `allocations` tools for crates with `benches/allocations/main.rs`), `idiomatic.arch/dhat-leak-and-scale@0.2.0`, and `idiomatic.arch/no-hardcoded-alloc-ceilings@0.1.0` (forbidding hardcoded non-zero allocation ceilings in allocation benchmarks/tests). Everything else is as in 0.3.10, which is removed with this version once no lock reads it.

## 0.3.10

Wire `idiomatic.arch/crate-publish-metadata@0.1.0` to enforce crates.io manifest metadata limits on all publishable workspace crates at PR time. Everything else is as in 0.3.9, which is removed with this version: no lock reads it.

## 0.3.9

Use distribution-tools 0.3.1 to require smoke in workspace-tests.

## 0.3.8

Use `file-length@0.3.1` for Tastemaker 0.3.0.

## 0.3.7

- Bump `idiomatic.arch/distribution-tools` to `0.3.0` for Asymptote 0.2.0 plural `groups = [...]` support.

# idiomatic-project

## 0.3.6

Places three rules on every product: `target-paths-inside` (no Cargo target path leaves its package), `distribution-wiring` 0.2.0 (the distribution crate is a workspace member and unpublished) and `distribution-tools` (the smoke and memory tools, read from the files its include reaches). Everything else is as in 0.3.5.

### Moving up from 0.3.5

- Move every Cargo target whose path leaves its package into the package, join the distribution crate to the workspace with `publish = false`, and replace the distribution's asymptote tools with `smoke` (and `memory` where the bench is).

## 0.3.5

Pins `crate-dependency-cycles@0.1.1`, which adds a scenario of three cycles and a self-dependency; its query is unchanged. Everything
else is as in 0.3.4, which is removed with this version: no lock reads it.

## 0.3.4

`manifest-placements`' `config-roles` and `manifest-roles` no longer name `idiomatic.ryo/provider-allowances`: ryo deleted that
template (its language spec 0.4.13 places `src/tastemaker.toml` with `language-source-allowances`, which holds only `imports-allow`,
no manifest entry), so the name matched nothing. Everything else is as in 0.3.3, which is removed with this version: no lock reads it.

## 0.3.3

Places the two carve-out rules on every `tastemaker.toml` of the product, beyond its test inputs and Tastemaker's examples: `manifest-placements@0.1.0` (no one-file placement but a config role; entries and `closed = false` only in the workspace manifest or a manifest a role places, a language's own) and `manifest-excludes@0.1.0` (every exclude and allowlist path lies in a role; a test contract starts at the product's public API), with the role sets the cleanup settled. Scenarios `a-one-file-placement-in-a-side-manifest-is-reported` and `an-exclude-of-a-crate-is-reported`. Everything else is as in 0.3.2.

Edited in place: 0.3.2 is removed with this version (unreleased, and ryo, its only reader, locks 0.3.3). `manifest-excludes` takes no `rule-roles`; `key-roles` pairs `allowed-paths` with `**/constants.rs`, `**/errors.rs` and `**/schemas.rs`, the files whose literals that allowlist admits, now that those globs are no shared role.

Edited in place: `manifest-excludes`'s role set no longer holds `**/factory.rs` and `**/composition.rs`: a port's factory and an edge's composition are production code, so an exclude of either is a carve-out (manifest-excludes scenarios `exclude-of-a-factory`, `exclude-of-a-composition`).

## 0.3.2

`no-tracker-text-shipped` also reports a tracker id with no digit and no child number when it stands in parentheses (`(ryo-abcd)`, `(ryo-abcd census)`) or after "bead" (`bead ryo-abcd`, `bead_ryo-abcd`, `bead-ryo-abcd`): agents write ids that way, and a bare digitless id stays out because it reads like a package name (`idiomatic-sh-ryo-sdk`). Everything else is as in 0.3.1.

## 0.3.1

`crate-dependency-depth` allows a package to reach fourteen local packages, not nine, and only the ryo workspace places this version: ryo's decomposition of its engine into a stack of crates (the domain, the store and the runtime below execution) adds internal packages behind the sdk, and every language provider reaches the packages the sdk reaches plus the sdk. Everything else is as in 0.3.0, which stays as published.
