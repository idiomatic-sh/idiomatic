# Ryo public contracts and performance

This is the boundary design for the 24 library crates in the [78cb72a76 snapshot](https://github.com/idiomatic-sh/idiomatic/commit/78cb72a76). The inventory follows every spec in that snapshot's Ryo lock. Two versions each of `concept` and `rust-crate` account for 46 versions of 44 names. The draft consolidates the crate-root templates. The design below describes the target. The evidence section distinguishes draft checks from work still needed.

## Decide what a consumer can name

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
| `cli` | Expose only the command surface the binary needs. | Stream output and avoid extra document construction. |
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
| `language-crate` | Export provider registration, linking and necessary settings. | Construct once and exercise both entry paths for each provider. |
| `language` | Hide provider-specific parser, syntax and semantic detail. | Defer work until requested and reuse the same parsed representation. |
| `contract` | Implement the common walk and project interfaces without provider-only public types. | Bind writers, visitors and scratch to workers. Replay real request data. |
| `file-recognition` | Keep recognition behind the provider contract. | Borrow paths and avoid allocating normalized strings per file. |
| `provider-imports` | Restrict dependencies used by provider implementations and tests. | Prevent benchmark paths from entering production providers. |
| `provider-item-units` | Discover item proofs without exporting test-only constructors. | Verify per-item attribution without changing the production hot loop. |
| `relation-catalog` | Expose needed relation vocabulary, keep encoders private. | Check borrowed words, row layout and repeated packing. |
| `injected-components` | Require consumer-owned contracts, constructor injection and root-selected instruments. | Compare enabled and disabled instrumentation and avoid per-call resolution. |
| `cli-crate` | Compose concrete implementations behind command resources. | Isolate startup and output costs from the worker loop. |
| `sdk-crate` | Own the stable embedding surface and composition path. | Check cold construction and warm calls separately. |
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

The all-features library sweep used the pinned nightly and included hidden items. Twenty crates produced documentation. Query, engine, programs and operators failed on 61 broken or private documentation links. Their compiled totals remain unknown. No setting or check was relaxed.

### External consumer check

Run the same three checks as the Ryo PR plan from the repository root.

```sh
asymptote check --root projects/ryo --groups pr --tool boundary-tests --tool boundary-consumer --tool boundary-consumer-all-features
```

The first check runs the checker fixtures and reports JUnit results. Each of the other two builds all production libraries and fails if any forbidden import compiles. A failed build also fails the check.

From the repository root run both feature configurations.

```sh
uv run tools/perf/e2e-gate/boundaries/consumer.py projects/ryo
uv run tools/perf/e2e-gate/boundaries/consumer.py projects/ryo --all-features
cd tools/perf/e2e-gate/boundaries
uv run --with tree-sitter==0.27.0 --with tree-sitter-rust==0.24.2 python -m unittest test_consumer test_surface
```

The probe joins Cargo libraries to the six crate roles in Ryo’s Tastemaker placements. It compiles a separate consumer against each library’s metadata, follows public module aliases, and prints reachable paths outside the proposed contract to stdout. Each stderr row gives the role, crate, candidate paths, compiled paths and paths outside the contract. The check exits unsuccessfully if any such path compiles. Only a Rust privacy error (`E0603`) can remove a candidate from a batch. The remaining imports must compile together. A missing name, unclassified crate, absent artifact or failed build invalidates the check.

At [7da11b590](https://github.com/idiomatic-sh/idiomatic/commit/7da11b590), the default and all-feature runs produced identical sorted lists of paths on Linux ARM64.

| Producing role | Libraries | Compiled imports | Outside the proposed contract |
|---|---:|---:|---:|
| Domain | 8 | 2,028 | 1,554 |
| Domain adapter | 3 | 1,621 | 1,446 |
| Workflow | 2 | 534 | 508 |
| Language provider | 9 | 31 | 5 |
| SDK | 1 | 158 | 4 |
| CLI | 1 | 4 | 0 |
| **Total** | **24** | **4,376** | **3,517** |

The table consumer can import both `ryo_table::IndexBuilder` and `ryo_table::row_lookup::service::IndexBuilder`. The store consumer can import `ryo_store::WorkerWriter` and its nested implementation path. Each route counts once. Moving a declaration behind a private module while retaining a public alias leaves an accessible route. Keep the concept’s interface, caller data and errors public. Publish adapter construction through that interface and keep the implementation private.

The list covers named paths discovered by the source inventory. It does not enumerate the members of external crates re-exported as modules, every generated name, inferred types, fields, methods or trait implementations. A compiled signature audit still has to check public data and failures recursively. Retain positive caller tests for the intended public API so closing everything cannot count as success. These results overlap the TM inventory and must be tracked separately.
