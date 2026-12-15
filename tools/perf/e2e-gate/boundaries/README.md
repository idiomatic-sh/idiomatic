# Ryo public contracts and performance

This is the boundary design for the 24 library crates in the [78cb72a76 snapshot](https://github.com/idiomatic-sh/idiomatic/commit/78cb72a76). The inventory follows every spec in that snapshot's Ryo lock. Two versions each of `concept` and `rust-crate` account for 46 versions of 44 names. The draft consolidates the crate-root templates. The design below describes the target. The evidence section distinguishes draft checks from work still needed.

## Decide what a consumer can name

Every Ryo crate declares `pub mod factory;` in `src/lib.rs`. The sole public item in `src/factory.rs` is `pub fn new`. Callers use `factory::new` directly. Keep aliases and composition helpers private. Nested adapter factories remain private to the crate.

A workflow publishes a use-case interface, the input, report and failures it owns, plus a narrow construction path. CLI and SDK roots select policy, dependencies, lifecycle and instruments. Construction functions in the supplying crate can assemble private types from those choices and return opaque implementations. A private layer must stay private through nested fields, variants, aliases, bounds, associated types and re-exports.

A flat domain has no workflow layer. Its immediate concept contracts serve as its inbound API. In the table example consumers can name the read and write contracts, the row and column vocabulary and the precise failures they handle. A store adapter implements those contracts. Keep its allocation pools, indexes, worker buffers and concrete readers hidden. Return a bound implementation from construction. An adapter that also owns a distinct consumer-facing responsibility (engine or language interface) may publish that concept's own contract. It does not acquire permission to expose every internal concept.

The public result can own a buffer produced directly by the implementation. Borrow input slices, use typed views on existing storage or move ownership. A vector can move as a unit only when the element types already agree. A wrapper around each element followed by a collect can rebuild the vector. Keep data layout changes measurable, avoid exposing a private representation through a public accessor and avoid holding an entire arena alive for one short result.

Map failures at the boundary. Keep machine-readable categories, spans, path and source context needed by callers. Move owned messages and preserve numeric fields directly. Keep internal error payloads, library errors and conversion helpers private. Avoid success-path error formatting. Panics are outside the normal caller error contract.

## Shared specs

| Spec | Public contract and private work | Performance check or design constraint |
|---|---|---|
| `idiomatic-project` | Apply mandatory project checks once. No runtime API. | Keep product policy in tooling. |
| `idiomatic-rust` | Enforce shared language and visibility rules. Close any public forwarding exceptions at the crate role. | Use Rust ownership and static dispatch. Check object size and dispatch overhead where hot. |
| `rust-product` | Own workspace manifests and build profiles. No runtime API. | Compare builds with identical feature sets and profiles. |
| `rust-crate` | Declare only the public routes chosen by the role. Keep cases and support private. | One implementation per feature set, no harness in release builds. |
| `nu-hex` | Expose inbound operations and construction. Hide application, domain and outbound. | Reuse inbound storage at the final producer and measure conversion cost. |
| `use-case` | Own the public method, request, report and error. An implementation of another contract uses its vocabulary. | Borrow for the call or move owned data. Avoid another request or result collection. |
| `application-service` | Internal orchestration over injected collaborators. | Bind the worker once and reuse scratch. |
| `port` | Private outbound capability owned by its consumer. | Use narrow borrowed views and batch I/O when appropriate. |
| `adapter` | Private implementation of one port. Translate external errors at the adapter. | Decode once and avoid intermediate buffers. |
| `domain` | Publish immediate concept interfaces and caller data. Hide implementation modules. | Dispatch through generics and operate on slices or compact keys. |
| `domain-adapter` | Return implementations of consumer contracts. Keep concrete storage and helpers private. | Borrow storage in place and measure allocation lifetime. |
| `concept` | Expose only a direct public contract, keep internal concepts private. Both historical versions have this policy. | Preserve compact domain values. Avoid wrapper allocation. |
| `concept-checks` | Apply the same checks to specialized concepts. | Keep checks structural and outside production paths. |
| `subconcept` | Keep nested contracts and workers inside the parent. | Reuse parent-owned storage and injected instrumentation. |
| `collection` | Publish the consumer operation only where needed. Keep discovery and registration private. | Prefer a static collection over an allocation per item. |
| `domain-collection` | Keep member implementations and dispatch internals private. | Reuse the catalog and measure iteration and dispatch. |
| `item` | Implement the shared item contract and keep the concrete item private. | Replay each hot item with the same inputs and oracle. |
| `pipeline` | Verify orchestration and lifecycle through the enclosing operation. | Measure stage handoffs, fan-out and retained buffers. |
| `provider-package` | Keep the provider's registration boundary small. Hide parsing libraries. | Test parse, fill and combined work separately. |
| `cli` | Expose the command surface the binary needs alongside the factory. | Stream output and avoid extra document construction. |
| `command` | Translate flags to the consumer request at the edge. | Parse once per invocation and move values into the request. |
| `sdk` | Present stable resources and approved contracts. Audit forwarded dependencies. | Reuse a configured session across operations. |
| `entry` | Expose the SDK operation and its public request, response and error. | Avoid copies between SDK and workflow. Benchmark the complete call. |
| `distribution` | Publish artifacts and entry points only. | Compare the installed artifact and intended feature set. |

## Ryo specs

| Spec | Public contract and private work | Performance check or design constraint |
|---|---|---|
| `workspace` | Discover the six crate roles and enforce their dependency directions. | Keep the same gate across variants and workers. |
| `domain-crate` | Apply the flat concept contract to eight kernel crates. | Check zero-copy reads and allocation growth on large inputs. |
| `domain-adapter-crate` | Apply the adapter contract to store, engine and language interface. | Check construction, reuse and retained memory per worker. |
| `workflow-crate` | Apply the workflow boundary to query and validate. | Compare full entry to internal replay for conversion and routing costs. |
| `language-crate` | Expose provider construction through `factory::new` and publish necessary settings. | Construct once and exercise each provider through the registrar. |
| `language` | Hide provider-specific parser, syntax and semantic detail. | Defer work until requested and reuse the same parsed representation. |
| `contract` | Implement the common walk and project interfaces without provider-only public types. | Bind writers, visitors and scratch to workers. Replay real request data. |
| `file-recognition` | Keep recognition behind the provider contract. | Borrow paths and avoid allocating normalized strings per file. |
| `provider-imports` | Restrict dependencies used by provider implementations and tests. | Prevent benchmark paths from entering production providers. |
| `provider-item-units` | Discover item proofs without exporting test-only constructors. | Verify per-item attribution without changing the production hot loop. |
| `relation-catalog` | Expose needed relation vocabulary, keep encoders private. | Check borrowed words, row layout and repeated packing. |
| `injected-components` | Require consumer-owned contracts, constructor injection and root-selected instruments. | Compare enabled and disabled instrumentation and avoid per-call resolution. |
| `cli-crate` | Compose concrete implementations behind command resources. | Isolate startup and output costs from the worker loop. |
| `sdk-crate` | Own the stable embedding surface and factory. | Check cold construction and warm calls separately. |
| `compile-fail-suite` | Test forbidden imports, implementation types and valid consumer code. | Compile-only protections add no runtime work. |
| `collection-contracts` | Require the same behavioral proof for each item. | Use identical inputs and independent expected results across candidates. |
| `hex-replays` | Capture real service, use-case and adapter operations without exposing a debug API. | Record time and allocations separately for the boundary and component. |
| `domain-benchmarks` | Keep fixtures, allocation harnesses and replay entry points in tests and benches. | Check data movement and memory growth as inputs scale. |
| `benchmark` | Share workload inputs outside production code. | Keep cold, warm and edit comparisons on identical corpora. |
| `benchmark-linter` | Own reference invocation and rule selection in the benchmark. | Verify exact findings and spans before comparing resource use. |

The repository also places `global-instrumentation`, `replay-runner` and `profiler-tool` outside the Ryo lock. Keep the injected instrumentation contract small. The runner owns replay selection and answer checks. The profiler owns reporting. Production code must never take a dependency on the runners.

## Evidence and limits

Run the scanner at the repository root with the desired checkout's crates directory. The second path receives every counted declaration and forwarding binding.

```sh
uv run tools/perf/e2e-gate/boundaries/surface.py projects/ryo/crates /tmp/ryo-public-paths.tsv
uv run --with tree-sitter==0.27.0 --with tree-sitter-rust==0.24.2 tools/perf/e2e-gate/boundaries/test_surface.py
```

Count explicit reachable definitions once per crate, including modules. Count re-export bindings separately. The projection closes disallowed paths without inventing replacement declarations. It treats surviving SDK forwards to other crates as unresolved until checked against the compiled API. SDK and CLI resources have separate path policies. The scanner derives crate roles from the Ryo manifest, reports skipped libraries and rejects inline public module routes where the spec requires placed files. The 95 exported macros stay separate. The scanner does not expand macros, enumerate methods, fully resolve conditional compilation or replace compiler checks. Thirteen unresolved local export targets count only as bindings. An item losing its last route might need to move to an approved module.

The projection removes all existing routes to **1,858 of 2,594 declarations** (71.6%). The remaining 736 comprise 151 modules, 482 types, 70 traits and 33 free functions. Separately, 1,927 of 2,079 forwarding bindings lose their current route. These are estimates of migration scope. Relocating a necessary contract can preserve its API, and a single change to module visibility can hide many items.

### Scaffolding and checks

Use the owning spec for a new placement. A local use case receives interface, types and errors. An implementation of a different crate's use case imports its contract. The sample implementation composes an application operation and a publication port. Generate those placements and supply the operation's request, report and error details. The demo uses owned text, lends its normalized buffer to the publisher and moves the same buffer into the reply. A specialized operation may borrow the original input or normalize in place. No caller needs a copy of a storage representation.

Validate definitions and run the full product check separately. A passing definition suite proves the rule scenarios, not product conformance. The CLI replay tests exercise generation and module visibility. The local behavioral smoke test used supplied application and publisher contracts. Standalone generation of a complete workflow and all providers still needs verification.

Before declaring the API closed, verify external callers can use the intended entry and cannot import internals. Check the compiled reachable API across feature sets, including methods, associated types, inferred public bounds and macros. Compare the actual public surface after migration. Check DTO conversion costs independently at the public entry and at the internal operation. Confirm correct findings, spans and diagnostics on full workloads.

## Snapshot measurements

On unchanged [78cb72a76](https://github.com/idiomatic-sh/idiomatic/commit/78cb72a76), the installed source build of TM 0.1.5 reported 5,398 findings before the draft and 6,302 after it. 907 findings appeared and 3 disappeared. The comparison uses the path, rule and diagnostic text with multiplicity. Suppression counts were 97 and 97. The public path counts are a separate source projection.

| New diagnostic | Findings |
|---|---:|
| `idiomatic.arch/crate-public-surface` | 676 |
| `idiomatic.arch/contract-type-ownership` | 225 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 5 |
| `idiomatic.arch/rust-crate/crate-root#template` | 1 |

| Crate | Before TM | Added | Removed | After TM | Visible declarations | Losing all current routes | Reexports | Routes closed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| edges/cli | 50 | 0 | 0 | 50 | 4 | 0 | 0 | 0 |
| edges/sdk | 77 | 15 | 0 | 92 | 35 | 4 | 156 | 4 |
| engine | 645 | 88 | 0 | 733 | 313 | 225 | 169 | 169 |
| kernel/operators | 1051 | 180 | 0 | 1231 | 336 | 239 | 349 | 349 |
| kernel/plan | 247 | 44 | 0 | 291 | 127 | 50 | 90 | 90 |
| kernel/programs | 84 | 12 | 0 | 96 | 85 | 44 | 77 | 77 |
| kernel/relations | 57 | 213 | 0 | 270 | 387 | 297 | 190 | 190 |
| kernel/ryoql | 115 | 22 | 0 | 137 | 148 | 108 | 170 | 170 |
| kernel/symbols | 48 | 7 | 0 | 55 | 31 | 11 | 12 | 12 |
| kernel/table/adapters/store | 95 | 14 | 0 | 109 | 82 | 73 | 14 | 14 |
| kernel/table/interface | 46 | 48 | 0 | 94 | 76 | 23 | 46 | 46 |
| kernel/tree | 49 | 16 | 0 | 65 | 84 | 28 | 52 | 52 |
| languages/adapters/css | 104 | 0 | 0 | 104 | 2 | 0 | 0 | 0 |
| languages/adapters/go | 221 | 1 | 0 | 222 | 3 | 1 | 1 | 1 |
| languages/adapters/html | 104 | 0 | 0 | 104 | 2 | 0 | 0 | 0 |
| languages/adapters/json | 87 | 1 | 0 | 88 | 3 | 1 | 1 | 1 |
| languages/adapters/markdown | 119 | 0 | 0 | 119 | 2 | 0 | 0 | 0 |
| languages/adapters/python | 554 | 1 | 0 | 555 | 11 | 1 | 1 | 1 |
| languages/adapters/rust | 291 | 1 | 0 | 292 | 3 | 1 | 1 | 1 |
| languages/adapters/toml | 132 | 0 | 0 | 132 | 2 | 0 | 0 | 0 |
| languages/adapters/typescript | 259 | 1 | 0 | 260 | 3 | 1 | 1 | 1 |
| languages/interface | 368 | 161 | 2 | 527 | 433 | 355 | 634 | 634 |
| workflows/query | 572 | 72 | 1 | 643 | 389 | 373 | 110 | 110 |
| workflows/validate | 23 | 10 | 0 | 33 | 33 | 23 | 5 | 5 |
| Total | 5398 | 907 | 3 | 6302 | 2594 | 1858 | 2079 | 1927 |

### Compiler evidence

The SDK gate in `ci/scripts/checks/sdk_api.py` exits early when the workspace does not select a package. At this revision Ryo selects only a nightly. Running the existing leak analysis directly on the all-features SDK rustdoc output with an empty allowlist reported 172 distinct caller-to-dependency pairs, including 87 to the query crate. These are review candidates. They overlap the source findings and include intentional contract sharing.

The initial all-features sweep stopped on 61 documentation links in four libraries. The [link repairs](https://github.com/idiomatic-sh/idiomatic/commit/fad7afd48) kept the lint settings intact. All 24 libraries now produce rustdoc JSON in both modes.

### External consumer check

Run the five checks selected by the Ryo PR and full check plans from the repository root.

```sh
asymptote check --root projects/ryo --groups pr --tool boundary-tests --tool boundary-consumer --tool boundary-consumer-all-features --tool boundary-signatures --tool boundary-signatures-all-features
```

The checker tests report through JUnit. The two consumer checks verify external imports and publication requirements. The two signature checks require the producer’s own contract to permit each referenced workspace type. A build failure fails the check. For full finding lists, run the individual scripts with the default feature set and again with `--all-features`.

```sh
uv run tools/perf/e2e-gate/boundaries/consumer.py projects/ryo
uv run tools/perf/e2e-gate/boundaries/signatures.py projects/ryo
```

The probe joins Cargo libraries to the six crate roles in Ryo’s Tastemaker placements. It compiles a separate consumer against each library’s metadata, follows public module aliases, and prints reachable paths outside the proposed contract to stdout. Each stderr row gives the role, crate, candidate paths, compiled paths, paths outside the contract and missing publications. A forbidden import or a missing publication fails the probe. Missing obligations appear on stdout beside the offending crate. Only Rust’s `E0603` establishes privacy. The remaining imports must compile together. A missing name, unclassified crate, absent artifact or failed build invalidates the check.

In the default build, the checker defers an unresolved import or path segment (`E0432` or `E0433`) only when rustc points to a feature predicate on a configured-out declaration. It rebuilds that Cargo library with all features and requires a successful external import of every deferred path, including descendants. A feature-only route cannot satisfy a default publication requirement. The all-features check applies the normal boundary rules to those routes and treats every unresolved import as an error.

Run both modes together. They are separate required checks in the Ryo PR group. The checker relies on rustc to decide whether the configured route exists. A predicate such as `not(feature = "inspect")` or a compound condition that still hides the route in the enabled build cannot prove a deferred import. The probe fails if the enabled consumer cannot import it.

The default and all-feature runs against the [production snapshot](https://github.com/idiomatic-sh/idiomatic/commit/fad7afd48) produced identical sorted lists on Linux ARM64. Requiring the provider factory moves 20 existing entry points off crate roots. Restricting SDK forwarding to resource contracts closes seven other routes in the proposed policy.

| Producing role | Libraries | Compiled imports | Outside the proposed contract |
|---|---:|---:|---:|
| Domain | 8 | 2,028 | 1,554 |
| Domain adapter | 3 | 1,621 | 1,446 |
| Workflow | 2 | 534 | 508 |
| Language provider | 9 | 31 | 25 |
| SDK | 1 | 158 | 11 |
| CLI | 1 | 4 | 0 |
| **Total** | **24** | **4,376** | **3,544** |

The table consumer can import both `ryo_table::IndexBuilder` and `ryo_table::row_lookup::service::IndexBuilder`. The store consumer can import `ryo_store::WorkerWriter` and its nested implementation path. Each route counts once. Moving a declaration behind a private module while retaining a public alias leaves an accessible route. Keep the concept’s interface, caller data and errors public. Publish adapter construction through that interface and keep the implementation private.

### Minimum public API

The probe joins source declarations to admitted imports that Rust accepted. A private declaration or an unrelated public module cannot satisfy a role. Every role requires exactly one public constructor, `factory::new`, returning an opaque contract such as `impl Read` or `Result<impl Read, Error>`. A provider may also return `Result<R::Registered, ryo_language::FixedNamesError>` for a caller-supplied `R: LanguageRegistration<I>`. The following obligations apply alongside this shared requirement.

| Role | Required publication |
|---|---|
| Domain | Each public immediate concept with a service or interface exposes a callable trait. Private concepts are excluded. A data-only domain can publish concept types, failures or schemas. |
| Domain adapter | The factory supplies implementations of consumer contracts. |
| Workflow | A callable trait, caller data and failures for each locally owned inbound interface. The probe does not prescribe type names. |
| Language | The provider uses the shared constructor. The optional `settings` module stays at the crate root. |
| SDK | Each resource exports its own `<Verb>EntryServicePort` from the entry’s `interface.rs`. The trait declares the matching receiver method. A free function, concrete handle or sibling contract cannot satisfy the check. |
| CLI | A public command tree and a typed `CommandLine`. The factory returns `impl FnOnce(CommandLine) -> ExitCode`. |

The historical import counts above exclude missing-publication diagnostics.

Rust confirms the import paths. Role discovery uses conventional files and directory modules. Method presence and factory return syntax come from the syntax tree, so inline or remapped modules, conditional compilation, macros and indirect type aliases can limit this evidence. The check does not call methods, verify complete signatures, prove that a constructor builds the right type or preserve an exact historical API. Keep explicit caller tests for those guarantees.

The snapshot lacks 27 required publications. All 24 library crates lack `factory::new`. Query lacks public types in the inbound types module. The table’s `row_key` and `row_lookup` concepts lack callable public interfaces.

### Compiled signatures

The pinned nightly emits private and hidden items. The compiled check reports a missing constructor, other public factory items, factory aliases and invalid returns separately from signature references. It resolves the provider’s associated type and error against the language contract crate. The checker starts at each library root and follows public declarations and re-exports. It inspects fields, variant payloads, aliases, nested arguments, bounds, associated items and methods, including macro-generated declarations. It follows concrete implementations on reachable structs, unions and enums. A public implementation of an external trait can expose storage even when a field is private. For example, the table crate’s `InlineKey` exposes `Storage` in both its `AsRef` implementation and `as_ref` method. Storing it privately by itself is allowed.

Both modes reported 4,666 distinct source-to-target pairs involving 1,172 workspace targets outside their producing contracts. A single type can contribute to many pairs and to the import and TM inventories. Never sum these counts. The check considers Rust paths across the classified workspace libraries. The checker follows borrowed receivers and implementations of public local traits for foreign and generic types. Third-party API stability, arbitrary feature combinations, synthetic and compiler-provided blanket implementations remain outside this measurement. The two modes use separate Cargo artifact directories and verify every selected library produced a document. A missing artifact, unresolved public use or unsupported rustdoc format fails the check.
