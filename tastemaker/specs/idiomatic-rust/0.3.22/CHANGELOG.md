## 0.3.22

Allow integration tests to import public views. Limit production structs and enums to two component parameters or three data parameters. Cap environments at six associated types, check witnesses and prevent inline modules in view roles.

### Adoption

Existing locks remain unchanged. The Ryo inventory at 1636aafdd includes 518 production structs with three or more type parameters. Three are still permitted for ordinary data, so this inventory is not a finding count.

1. In a disposable product checkout, select the new versions for the intended scope and inventory findings with `tm check --rule max-struct-type-params --rule env-beside-struct`. Keep the old lock on the main branch while the scope has findings.
2. Move collaborators into associated types on one `E: <Stem>Env`. Use concrete `ProdKit` and `TestKit` bindings at composition roots. Preserve static dispatch and the existing factory contract. Returning `impl Trait` alone still encodes generic inputs in the concrete type.
3. For Ryo, publish fresh parents for `workspace@0.4.0`, `kernel@0.1.42`, `language-contract@0.1.3` and `relations-crate@0.1.1` as their scopes clear. These pin older Rust, domain crate or domain structure versions internally. Select `idiomatic-rust@0.3.22`, `domain-crate@0.4.56`, `domain-structure@0.1.16` and `nu-hex@0.7.27` through their owners. Use `tm update` for the corresponding workspace entries and review the lock diff.
4. Tastemaker and Asymptote independently pin `idiomatic-rust@0.1.19` and `nu-hex@0.3.8`. Check their intervening migrations separately. Require full `tm validate` and `tm check` at each adoption with no added suppressions.

## 0.3.21

Audit only bracketed Tastemaker directives. Prove legacy comments leave the underlying finding visible.

## 0.3.20

- Bump `no-operation-dependency-params` to `0.1.9` to allow inherent consuming type-state builder methods (`self` by value) inside wiring files (`src/factory.rs`, etc.).

## 0.3.19

- Treat `{cli}/src/languages.rs` as edge wiring consistently in `no-collaborator-params`, `no-operation-dependency-params`, `no-dependencies-in-data`, and `no-concrete-collaborator-in-core` (matching `directions-root` and `factory-calls`).

## 0.3.18

- Bump `no-path-attribute` to `0.3.2` for `tests/support/provider/factory.rs`.

## 0.3.17

- Update pinned child rules and specs to structural, project-agnostic definitions.

## 0.3.16

Apply the test builder path check to nested provider benchmarks.

## 0.3.15

Check shared slice reader constructors alongside exclusive scratch loans.

## 0.3.14

Check operation inputs for behavior supplied through shared local interfaces. Recognize both `tastemaker-ignore[package/rule]: reason` and legacy ignores when guarding static dispatch and the suppression checks themselves.

# idiomatic-rust 0.3.13

Require canonical Rust imports while preserving lexical macro scope and opaque, allocation-preserving path transfer.

## 0.3.12

Check the placement of Rust imports, direct type names and module-qualified calls to imported functions.

# idiomatic-rust 0.3.11

Recognize standard hash accumulators in the operation dependency check.

# idiomatic-rust 0.3.10

Distinguish adapters implementing their own outbound port from duplicate records. A name alone does not establish behavior.

# idiomatic-rust 0.3.9

Distinguish a resolved local data enum from a same-named foreign collaborator. Keep gated, unresolved and collaborator-bearing arguments subject to the injection check.

# idiomatic-rust 0.3.8

Verify paired worker and scratch borrows in reader construction. Keep worker state off public operation parameters.

# idiomatic-rust 0.3.7

Resolve local Rust module imports before classifying calls to a client library. Keep external aliases and ambiguous imports visible.

## 0.3.6

Bind reusable scratch and worker state at construction. Keep per-call inputs and outputs on operations.

## 0.3.5

Require static dispatch across production roles and prevent local opt-outs.

## 0.3.4

Expose construction through src/factory.rs and keep implementation choices at the edge.

# idiomatic-rust 0.3.3

Classify behavior by architectural role and implementation. Check operation parameters and data records for dependencies, even when no service has stored them yet.

## 0.3.2

Use public reexports and production methods in composition and factory modules as evidence about types exposed to callers. Root functions remain free to select and wire collaborators.

Read Cargo manifests alongside Rust sources to resolve worker types by their library name or an explicit dependency alias.

Use `no-collaborator-params@0.1.6` to distinguish generic worker data from helper arguments that supply collaborators.

## 0.3.1

Check injected collaborator parameters on trait declarations and implementations with `no-collaborator-params@0.1.5`.

## 0.3.0

Forbid implicit concrete collaborator defaults in production code. Include provider crates and nested adapters in the concrete collaborator check. Require each workspace to configure dependency types, argument names and the resource entry directory. Apply the operation parameter check outside construction sites.

## 0.2.3

Use the module-aware collaborator parameter check.

## 0.2.2

- Place `no-unwrap-or-default@0.1.0`, `no-ignored-port-params@0.1.0`, and `no-conditional-contract-test@0.1.0` across production Rust code and contract fixtures.

## 0.2.1

- Replace RyoQL `in [...]` in no-string-literals and pin tm 0.1.4-compatible child versions.

# idiomatic-rust 0.2.0

- Upgrade to `test-imports@0.2.0` (structural crate-root exports, adding `**/src/lib.rs` to `include`), `no-reexports@0.7.0` (structural concept barrel forwarding), `no-path-attribute@0.3.0` and `module-declares@0.3.0` (structural same-crate test/bench `#[path]`), `parallel-members@0.3.0` (structural concept role directories), and `schema-confined@0.3.0` (structural domain vocabulary recognition).
- Make embedded `no-sync-in-public-api` and `no-bare-text` structural for opaque sibling `Arc<Path>` transfer wrappers and imported `winnow::stream::LocatingSlice<&str>` streams.
- Bake canonical `allowed-paths` (using `{cli}/src/**` and `{cli}/build.rs`) into the spec and strip all 14 obsolete/dead allowlist parameters (`test-contracts`, `signed-forwarders`, `native-suite-modules`, `concept-roles`, `domain-shapes`, `stream-parameters`, `immutable-path-files`, `immutable-path-inputs`, `allowed-paths`, `migration-peers`, `original-sources`, `replacement-sources`, `internal-crates`, `heap-accounting-owners`).

# idiomatic-rust 0.1.33

Pin `fixtures-only-in-tests@0.4.1`, `test-imports@0.1.0`, `no-reexports@0.6.1`, `no-path-attribute@0.2.0`, `module-declares@0.2.1`, `parallel-members@0.2.2`, `schema-confined@0.2.0`.
