# Build operators

BEAD: ryo-fmx3.1.13.23.5.8            WORKTREE: /workspaces/ryo-build/operators
BRANCH: claude/ryo-tree-operators            PR BASE: claude/ryo-tree-relations
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-operators  (library ryo_operators)

Names used on this page: `C` and `$SHEETS` = `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts` (the
contracts folder), `$E` = `/workspaces/ryo-poc-evidence/next` (the evidence repository), `IMG` =
`/workspaces/idiomatic-target/operators-landing-images` (the images the integrator builds for this crate). Paths in
moves.tsv are in `/workspaces/idiomatic-public-benchmark` at the named revision; read them with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`. In the tables `X/` = `crates/ryo/crates/executor/src/`
and `F/` = `X/finish/` at 2a207464c; `main:` = f4ae3bd802 and `ops/` = `crates/ryo/crates/operators/src/` there.

The crate says what every query operator means (its name, arguments, output columns and the code that computes it),
turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked. Six concepts:
`prepare/` (programs prepares each rule at load and each merged language plan on the call owner), `run/` (called
by execute once per emitted node per file, with its handles `PlanInputs<S>` and `Resources`), `operator_catalog/`
(`OperatorCatalog`: words and shapes, read by ryoql and plan), `compare/` (`Compare`: shared literal patterns and
worker-local search state), `kernels/` (`Kernels<S>` with its handle `KernelPrepare`: the 34 kernels, one
per operator, replacing build 139's text switch `Exec::step`) and `stops/` (`Stops<S>`: build 139's file-decided early
stop). One list of operators (34 items), one of functions (14 items); main's four plan-time rewrites are not built
(decision 17). `PrepareService::new(K, I)`, `KernelsService::new(C, I)` and `RunService::new(K, T, I)` are handed the
comparisons, the kernels and the stops, and the `I: Instruments` kit; the edges (`Linter::new`, `query::run`, the
command line's `resources::run`) compose them and hand `InstrumentsOff` in the product.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.8 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.9 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

| File | What it gives you |
|---|---|
| C/domain/operators/spec.md | what the crate is: contract, requirements, behaviour |
| C/domain/operators/api.txt | the exact public interface your built crate must equal: 493 public lines (385 USE CASES, 84 PORTS, 24 FACTORIES), then NO LONGER PUBLIC with its reasons |
| C/domain/operators/moves.tsv | every file or range to move, from where, and how it changes (883 rows) |
| C/domain/operators/tests.tsv | every test that must pass (291 rows: 270 in the crate, 21 in its checks crate) |
| C/domain/operators/sheet.md | the evidence: 5b (the two calls), 5c (`OperatorsItem`'s shape, crate-internal), 5d (types line by line), 5e (imports), 5t (Tastemaker and the Files tree), 5u (domain pattern), 5j (injection), 5x (grouping without copying cells), 6 (proof), 7 and 7a (perf gains, early stops measured), 8 (benchmarks), 9 (checks), 10 (decisions), Profiling |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 2, 4 and 6; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3). Ryo crates imported: `idiomatic-sh-ryo-table`,
`idiomatic-sh-ryo-tree`, `idiomatic-sh-ryo-symbols`, `idiomatic-sh-ryo-relations`, `idiomatic-sh-ryo-measure`. Outside
crates (build 139's workspace
pins): `regex` =1.13.1, `heck` =0.5.0, `hashbrown` =0.17.1, `rustc-hash` =2.1.3, `num-bigint` =0.4.8, `unicode-width`
=0.2.2, `thiserror` =2.0.20. Not `regex-automata` directly, not `globset`. Dev only: `divan` =0.1.21, dhat =0.3.3.
Tests and benches use private local mocks.

## 2. Success criteria

A miss on any performance row is a perf bead on this crate; an expected improvement that does not show is OWED.

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exit 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`, clippy `-D warnings` | Builder (section 5); against stubs |
| S2 | Public interface equals api.txt | prints nothing (493 public lines) | `cargo public-api -sss` through `checks/listing-diff.py ryo_operators` | Builder (section 5); against stubs |
| S3 | Every tests.tsv test passes | every row whose destination is in the crate passes by name, none ignored; the 11 compile_fail doctests fail to compile; against stubs a stub `todo!()` failure is listed STUB-GAP | the 270 rows of tests.tsv whose destination is the crate, `cargo test` | Builder; Integrator for the full run; stubs; at join |
| S4 | Checklist A to N all PASS | every applicable line PASS | section 4 | Builder and Integrator per row; before done; at join |
| S5 | Findings identical to build 139 | equal: Ruff 412/413 on three benches and 411/413 on dagster, Oxlint 2,644/2,687, Clippy 1,015/1,015 unchanged; cases 12,770/13,167 | I8 matched price-line workloads; BUILD.md section 2 full parity gate | Integrator (section 5), gate; at join, gate |
| S6 | Instructions in ryo_operators (G1) | no more than +0.2% at ≥1% non-std reference share against build 139 (gate-nocopy.md:13, :68) | Callgrind exclusive Ir by crate on fastapi, dagster, hono, ripgrep, root, median of 3 passes | Integrator (`PRICE_BY_CRATE=1`, section 5); gate |
| S7 | Program total instructions (G1) | no more than +0.2% | the `TOTAL` line, same five workloads | Integrator (section 5); gate |
| S8 | Allocator calls (G3) | no more than build 139 +0.5% per workload (gate-nocopy.md:15, :94) | Callgrind calls into the allocator, same five workloads | Integrator (`price-malloc-calls.py`); gate |
| S9 | G4/G5/G6 release isolation | Five clean symbol tables, zero plain METER, three metered positive controls; default install contains only ryo | I8 and I11, gate-nocopy sections 8.4–8.6 | Integrator |
| S10 | Peak (G2) and every bar cell: one-worker CPU, ten-worker wall, peak heap at one and ten workers, warm rerun, one edit, on the eight benches and the Tastemaker replay | `median(new) <= median(b139) x (1 + NF)` per cell (gate-outcome.md:40-41); values and floors in the tables below | gate-window.py / window-nine.sh, three passes per arm in one quiet window | Integrator (section 5 window line), gate; gate |
| S11 | Per-step landing gates | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | each per-step point of step 6 (`operators.prepare.<word>`, `operators.kernel.<word>`, `operators.run`, `operators.stop`, `operators.fill`, `operators.kernel.antijoin.probe`, `operators.kernel.select.band`, `operators.kernel.closure.adjacency`, `operators.render`) | Integrator; gate |
| S12 | Variant C table reads | Variant C dagster −0.294% G1 spike observation; S1 pending; compare equivalent G1 arms on fastapi and dagster, including repeated left keys with different payloads | gate-outcome.md section 8.9 | Integrator |
| S13 | Expected improvement: no column copies at the antijoin's keyed read | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go (gate-outcome.md:606); not timed | dagster total CPU and G3 allocator calls | Integrator; gate |
| S14 | Shared prepared set, upgrades.md sections 2, 4 and 6 | Fastapi lowering/admission 1,470,823,231 → 544,088,380 Ir; preparation 1.637 → 0.351 CPU-s; index build 548,984,111 → about 391 M Ir and retain the Tastemaker check’s 7.3% gain | gate-outcome.md section 8.4 | Integrator |

Bar cells this crate answers for (gate-outcome.md table :171-226 for build 139, "Noise floors measured" :279-345 for NF;
build 139 is re-measured in the gate's window, these figures are for orientation):

| Bench | cpu1 | NF | wall10 | NF | heap1 | NF | heap10 | NF |
|---|---|---|---|---|---|---|---|---|
| fastapi | 1.990 CPU-s | 1.67% | 807.1 ms | 3.95% | 240.0 MiB | 0.00% | 704.8 MiB | 0.52% |
| Django | 8.195 CPU-s | 1.30% | 1,898.9 ms | 1.90% | 386.1 MiB | 0.00% | 1,411.6 MiB | 1.18% |
| pandas | 10.260 CPU-s | 1.85% | 2,141.9 ms | 2.58% | 361.3 MiB | 0.00% | 1,337.6 MiB | 0.07% |
| dagster | 18.167 CPU-s | 0.75% | 4,385.3 ms | 1.15% | 419.3 MiB | 0.00% | 1,492.5 MiB | 0.19% |
| hono | 0.749 CPU-s | 1.55% | 189.6 ms | 5.32% | 94.2 MiB | 0.00% | 305.9 MiB | 1.98% |
| vite | 1.327 CPU-s | 0.49% | 328.7 ms | 10.55% | 97.6 MiB | 0.00% | 330.8 MiB | 1.24% |
| ripgrep | 0.394 CPU-s | 1.64% | 117.7 ms | 8.84% | 95.5 MiB | 0.00% | 285.4 MiB | 1.50% |
| clap | 0.462 CPU-s | 2.34% | 129.2 ms | 16.36% | 67.9 MiB | 0.00% | 249.5 MiB | 0.20% |
| Tastemaker replay (`tm --tm-batch`) | floor only | measured before the gate (gate-outcome.md:124-126) | floor only | same | floor only | same | floor only | same |

| Bench | Warm rerun wall (CPU) | NF wall (CPU) | One edit wall (CPU) | NF wall (CPU) |
|---|---|---|---|---|
| fastapi | 33.9 ms (33.6) | 21.43% (21.34%) | 835.8 ms (805.2) | 1.77% (1.35%) |
| Django | 85.8 ms (85.6) | 6.67% (7.20%) | 2,313.2 ms (2,280.3) | 6.05% (5.01%) |
| pandas | 77.5 ms (77.3) | 28.35% (28.32%) | 2,524.6 ms (2,489.0) | 9.25% (4.35%) |
| dagster | 225.2 ms (224.9) | 8.98% (8.98%) | 5,384.0 ms (5,352.2) | 5.16% (3.79%) |
| hono | 7.0 ms (6.9) | 12.61% (12.77%) | 55.9 ms (46.3) | 25.57% (5.35%) |
| vite | 14.0 ms (13.8) | 5.67% (5.62%) | 70.2 ms (61.4) | 8.94% (1.47%) |
| ripgrep | 4.9 ms (4.7) | 10.20% (10.63%) | 58.7 ms (40.9) | 25.49% (2.77%) |
| clap | 5.6 ms (5.5) | 4.33% (4.18%) | 55.4 ms (46.3) | 13.63% (2.61%) |

Rule for every cell: no cell worse than build 139 beyond that cell's measured noise floor; build 139 re-measured in the
   same
window, medians of three passes, NF from fresh matched reference self-windows (gate-outcome.md:40-55).

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv:3; main's Cargo.toml row moves.tsv:23 is superseded by it):
   - `[package]` name `idiomatic-sh-ryo-operators`, `autobenches = false`; `[lib]` name `ryo_operators`; an empty
     `[workspace]` table while you build against the stubs, build 139's lock beside it, resolved offline.
   - `[dependencies]`: the five Ryo crates (paths into the stub workspace) and the listed outside crates above, exactly.
   - Dev dependencies in stub and integration builds: `divan = "=0.1.21"` and `dhat = "=0.3.3"`. Run one case in the
     isolated allocation binary with dhat::Alloc
     installed.
   - Omit the Cargo features table. Tests use only private helpers and local mocks.
   - Build the checks crate `crates/ryo/crates/domain/idiomatic-sh-ryo-operators-test` (`Cargo.toml` with package
     `idiomatic-sh-ryo-operators-test`, library `ryo_operators_test`, `publish = false`, one dependency,
     `idiomatic-sh-ryo-operators`; `src/lib.rs`): one `pub fn` per check of spec section 5.5, and the macros
     `plan_inputs_cases!(<make>)` and `resources_cases!(<make>)`, each expanding to one `#[test]` per check of its
     trait, with the promises table of spec 5.5 as the list. It has no fake, mock or helper. Execute and cross_file
     depend on it as a dev-dependency only.
     No `profile` feature: per-operator CPU, calls and rows are `operators.kernel.<word>` at the injected kit.
   - `[[test]]` targets `allocation` (tests/allocation.rs), `bdd` (tests/bdd.rs, `harness = false`), `points`
     (tests/points.rs); `[[bench]] name = "performance"`, `harness = false`.
   The src tree to create (sheet.md 5t; every `<dir>.rs` module file holds `mod` lines only):

   ```text
   crates/ryo/crates/domain/idiomatic-sh-ryo-operators/
   ├── Cargo.toml                    # the manifest of step 1: exact dependencies, no Cargo features
   ├── README.md                     # what operators owns; the six concepts
   ├── LICENSE                       # the crate's licence, as main's
   ├── benches/                      # benchmarks only; never built into the product
   │   ├── performance.rs            # divan: `prepare/*`, `run/*`, one per kernel, at N and 4N (harness = false)
   │   └── performance/{kernels,graphs}/bench.rs   # both benches use the private store in tests/support/store.rs
   ├── tests/                        # the crate's integration tests
   │   ├── allocation.rs             # `allocations_independent_of_cell_count`
   │   ├── bdd.rs                    # runs the prepare and run features (harness = false)
   │   ├── support/                  # private run cases, literal graph, Tables counters and local Instruments
   │   ├── points.rs                 # `operators_enters_every_point` over `LocalInstruments`
   │   └── features/{prepare,run}.feature                      # the 2 prepare and 2 run scenarios
   └── src/                          # the crate's code, laid out by concept
       ├── lib.rs                    # mod lines of the six concepts; flat pub use of every listed item
       ├── cases.rs                  # the CaseName case-table runner, #[cfg(test)] mod cases
       ├── prepare.rs                # mod lines of the prepare concept
       ├── prepare/                  # logical graph and recipes shared on the owner
       │   ├── interface.rs          # `Prepare`
       │   ├── service.rs            # PrepareService<K, I> shares the configured kernel set with run
       │   ├── service_test.rs, service_test/{catalog,flows,growth}/test.rs   # prepare tests; each group declared by
       │   │                         # service_test/<group>.rs
       │   ├── types.rs              # PlanInput, StepScope, TreeForm, ... Gate, StepSummary, SubjectScope, InputSet, NodeTotal
       │   ├── logical_program.rs, logical_program/{value.rs, value_test.rs}     # `LogicalProgram` and its tests
       │   └── prepared_program.rs, prepared_program/{value.rs, value_test.rs}   # `PreparedProgram` and its tests;
       │                             # the first-ask records are the buffers' (decision 12)
       ├── run.rs                    # mod lines of the run concept
       ├── run/                      # the second call: one node for one file
       │   ├── interface.rs          # `Run`; its handles `PlanInputs`, `Resources`
       │   ├── service.rs            # `RunService<K, T, I>`, impl Run (build 139's driver, M7: stop asked of `Stops<S>`,
       │   │                         # kernel of `Kernels<S>`, a kernel's pulls through `KernelRun`)
       │   ├── service_test.rs, service_test/<group>/test.rs   # the 27 case-table groups of moves.tsv
       │   ├── types.rs              # NodeRows, RunPhase, AdmittedSubjects, RunCounts, StepCount, FactRows, HeldRows, ...
       │   │                         # OperatorsPoint
       │   ├── groups.rs, groups/{value.rs, value_test.rs}             # the grouping index, no cell copies (sheet 5x)
       │   └── file_buffers.rs, file_buffers/{value.rs, value_test.rs} # `FileBuffers<S>` and its tests
       ├── operator_catalog.rs       # mod lines of the catalog concept
       ├── operator_catalog/         # reads about the operators that execute nothing
       │   ├── interface.rs, service.rs, service_test.rs, types.rs     # `OperatorCatalog`, `OperatorCatalogService<I>`,
       │   │                         # `OperatorCall` and the arguments
       │   ├── shared_rows.rs, shared_rows/{value.rs, value_test.rs}   # `SharedRows` and its tests
       │   ├── shared_items.rs, shared_items/{value.rs, value_test.rs} # `SharedItems` and its tests
       │   └── collections.rs, collections/operators/   # `OperatorsItem` and the 34 item directories; constants.rs
       │                             # only in base and capture: collections/operators.rs, {interface.rs, <op>.rs,
       │                             # <op>/{item.rs, item_test.rs}}
       ├── kernels.rs                # mod lines of the kernels concept
       ├── kernels/                  # the 34 kernels, injected so one can be swapped
       │   ├── interface.rs          # `Kernels<S> { kernel }`, its handle `KernelPrepare { prepare }`
       │   ├── service.rs            # `KernelsService<I>`, new, with: the generated match over OperatorCall (build 139's
       │   │                         # Exec::step)
       │   ├── service_test.rs       # `swapped_kernel_answers_its_operator`
       │   └── {prepared_step, kernel_run, swapped}.rs and {..}/{value.rs, value_test.rs}   # `PreparedStep`,
       │                             # `KernelRun`, `Swapped<K, X>` and their tests
       ├── stops.rs, stops/{interface.rs, service.rs, service_test.rs, types.rs}   # `Stops<S>`, `StopsService<I>`, `StopAnswer`
       ├── compare.rs                # mod lines of the compare concept
       └── compare/                  # grouped globs, literal patterns and worker search state
           ├── interface.rs, service.rs, types.rs   # `Compare`, `CompareService<I>`, Comparator, PlanExpression, ...
           ├── service_test.rs, service_test/{comparators,matching,numbers}/test.rs   # comparison tests by topic
           ├── shared_expression.rs, shared_expression/{value.rs, value_test.rs}   # `SharedExpression` and its tests
           ├── bound_comparison.rs, bound_comparison/{value.rs, value_test.rs}     # `BoundComparison` and its tests
           └── collections.rs, collections/functions/   # `FunctionsItem` and the 14 function items:
                                     # collections/functions.rs, {interface.rs, <fn>.rs, <fn>/{item.rs, item_test.rs}}
   ```

   The 34 operators (`<op>`): antijoin as_of axis base capture closure cycles difference extend fits_rendered follow
   group_count group_digest group_max group_min group_ordinal intersection order ordered_dfs ordered_match prefixes
      project
   rank render_syntax replace rows select source_matches span_between span_bounds subtree_class union words worklist.
   The 14 functions (`<fn>`): float_text_gte glob_any integer_successor matches natural_lt numeric_gte pascal camel
      snake
   kebab lower concat starts_with ends_with.
   No `inbound/`, `outbound/`, `application/`, `domain/` folder; no acceptance.rs or .feature under src/.

2. MOVE THE CODE (moves.tsv, 883 rows)
   Counts by kind: 404 rewritten + 180 restored-main + 15 signature + 6 path-only + 2 dropped + 272 left-behind = 879
   (40 rows have no source: new files). By concept: operator items 303, operator_catalog 27, prepare 38,
   run 133, compare 51, functions 20, kernels 12, stops 5, crate root, module files, benches and tests 17, left behind
      272.

   The operator items: `src/operator_catalog/collections/operators/` (303 rows: 244 rewritten, 58 restored-main, 1
      path-only)
   Each item gets its `Exec::schema` arm as `shape` and its `Exec::step` arm as its kernel (one row per operator per arm
      of
   X/finish.rs), its kernel file from F/, and main's domain module and tests where main had the operator.

   | Item | Rows (kinds) | Sources |
   |---|---|---|
   | interface.rs | 12 rewritten | main:ops/domain/physical_plan/collections/kernels/interface.rs and derived's interface, payload, prepared and dispatch: `OperatorsItem` (crate-private) and its doctests |
   | select | 41 (36 rw, 5 rm) | F/{select_kernel, band, cold_bucket, cold_entries, cold_list, cold_pred, cold_test, cold_text, cold_word, empty_sel, filter_order, lazy_view, leaf_scan, plan_select, view_choice, view_cols, view_entry, view_input, view_key, view_pair, ...}.rs, X/finish.rs arms; main select, equality_join |
   | closure | 29 (21 rw, 8 rm) | X/finish.rs; main closure; main derived's compact_graph, forest_parents, constants, service, types, value (DECISIONS.md 5.4) |
   | cycles | 16 (12 rw, 4 rm) | F/populations.rs, values cycles, X/finish.rs; main cycles and derived |
   | ordered_match | 16 (11 rw, 5 rm) | X/finish.rs; main ordered_match and derived |
   | ordered_dfs | 13 (10 rw, 3 rm) | F/ordered_dfs.rs, execution_domain constants, X/pair_summary.rs, X/finish.rs; main ordered_dfs and derived |
   | base | 11 (8 rw, 3 rm) | X/finish.rs; main tree_cells, scan_facts, scan_node (constants.rs here) |
   | axis | 10 (8 rw, 2 rm) | F/walk.rs, X/finish.rs; main axis, directed_walk |
   | words | 9 (8 rw, 1 rm) | F/words.rs, values words, X/finish.rs; main words |
   | rank | 8 (6 rw, 1 rm, 1 path-only) | F/populations.rs, values rank (its service_test path-only), X/finish.rs; main rank |
   | capture | 7 (6 rw, 1 rm) | F/capture.rs, X/finish.rs; main capture (constants.rs here) |
   | extend, group_count, project, render_syntax, rows, span_bounds, union, worklist | 7 or 8 each (5-6 rw, 2 rm) | their F/ kernel file where build 139 has one (union_kernel, worklist), X/finish.rs; main's module and kernel item |
   | source_matches | 8 (5 rw, 3 rm) | X/finish.rs; main source_matches with absolute_span |
   | fits_rendered, group_digest, span_between, replace | 5 or 6 each (4-5 rw, 1 rm) | X/finish.rs (group_digest also F/set_ops.rs); main's module |
   | antijoin | 5 (4 rw, 1 rm) | F/antijoin_kernel.rs, X/finish.rs; main probe_right |
   | intersection | 4 (3 rw, 1 rm) | X/finish.rs; main probe |
   | as_of, difference, order, prefixes, subtree_class | 4 each, rewritten | tip-only: X/finish.rs and its F/ file (set_ops, ordering, prefixes, tree_class); a new case table each |
   | follow, group_max, group_min, group_ordinal | 3 each, rewritten | tip-only: X/finish.rs arms; a new case table each |

   X/pair_summary.rs:1335-1621 (`Builder::step`) goes to each item's summary and gate; the rest of that file goes to
   application/screen.

   `src/operator_catalog/` (27 rows besides the items)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | 2a207464c:execution/src/inbound/use_cases/metadata/interface.rs | interface.rs | rewritten | `OperatorCatalog` (`operators`, `shape`, `find`, `name`, `word`); `describe` dropped |
   | metadata use_case.rs; values descriptions/constants.rs, finish_plans/{constants, service}.rs (2), query_operators/constants.rs | service.rs | rewritten (6) | `OperatorCatalogService<I>` over the static tables |
   | (describe's service rows) | service.rs, service_test.rs | dropped (2) | describe is dropped |
   | metadata use_case_test.rs; metadata fixtures/contract.rs | service_test.rs | path-only, rewritten | the metadata count and contract cases |
   | execution_domain operator/types.rs; values finish_plans/types.rs, query_operators/types.rs; main derived fault/types.rs, ops/domain/contract/{errors, types}.rs | types.rs | rewritten (6) | `OperatorCall` (the closed list), `OperatorName` (35 variants: one per `OperatorCall` variant plus `Join`), `OperatorLookup`, `OperatorWord`, `ParameterName`, `OperatorFault` (its `InvalidPattern { pattern, reason: RegexReason }`), `RenderRefusal` |
   | values finish_plans/arguments/{groups, joins, literals, texts, walks}/types.rs, arguments/types.rs; plan_parts/types.rs:15-18 | types.rs | signature (7) | the 30 `*Arguments` with the tip's fields and the types they name |
   | (new) | shared_rows/value.rs, value_test.rs; shared_items/value.rs | rewritten (3) | `SharedRows` (the tip's `Arc<RowsArguments>` behind a private field), `SharedItems` |

   `src/prepare/` (36 rows); main's four plan-time rewrites (14 rows) are left behind (decision 17)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | main:ops/inbound/use_cases/plan.rs | prepare.rs | rewritten | mod lines |
   | main:ops/inbound/use_cases/plan/interface.rs | interface.rs | signature | `Prepare::prepare(&self, &LogicalProgram, &mut impl Intern) -> Result<PreparedProgram, OperatorFault>` |
   | main plan use_case.rs; X/finish.rs (Exec state) | service.rs | rewritten (2) | `PrepareService<K, I>`; Extent/Native become `TreeInput` |
   | main:ops/domain/physical_plan/service.rs | prepare/service.rs and run/service.rs | rewritten | split between the two calls |
   | main physical_plan/types.rs | prepare/types.rs, run/types.rs, run/interface.rs | rewritten | split by concept |
   | X/finish.rs; main bound_observation_place, frontier_place, rule_ordinal values | types.rs | rewritten (4) | ids and places as prepare types |
   | values plan_parts/types.rs :36-39, :148-151, :298-301, :313-335 | types.rs | signature (4) | the plan parts |
   | main logical_program/value.rs, value_test.rs | logical_program/ | restored-main (2) | `LogicalProgram: new, node, input, emit, subject; private hold and nodes` |
   | main physical_plan/value.rs; F/frame.rs:24-70; F/subject_scope.rs | prepared_program/value.rs | rewritten (3) | `PreparedProgram`: `gate`, `shape`, `summary`, `subject_scope`; the frame and `empty_when` are made at first ask and kept in `FileBuffers` (decision 12) |
   | X/finish.rs | run/service.rs and prepared_program/value.rs | rewritten | the per-node data read by both |
   | main physical_plan/value_test.rs | prepared_program/value_test.rs | rewritten | |
   | main derived's tests (12 files: payload, prepared, dispatch, prepare_derived acceptance and use_case_test, ...) | service_test.rs | restored-main (12) | derived's three promises as prepare tests |
   | X/finish.rs (extent tests) | service_test.rs | rewritten | |
   | main physical_plan/service_test/{catalog, flows, growth}_test.rs | service_test/{catalog, flows, growth}/test.rs | restored-main (3) | test groups by the one rule |

   `src/run/` (133 rows: 82 restored-main, 50 rewritten, 1 signature)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | main:ops/inbound/use_cases/run.rs | run.rs | rewritten | mod lines |
   | main run/interface.rs; X/finish.rs | interface.rs | signature, rewritten | `Run<S>::run(plan, node, buffers, inputs, resources)`; `PlanInputs<S>` (`facts`, `fill(.., &mut FileBuffers<S>, &mut Dictionary)`, `frontier`, `hosted`, `observation`, `tree`, `phase`), `Resources` (`path`, `capture_path`, `absent_word`, `renderer`, `source`, `symbols`), `RenderRows::render` |
   | X/finish.rs:1685-2046 (build 139's driver) and three more ranges; main run use_case.rs, kernels/service.rs, run/{minted, pipeline, pipeline/sources}/service.rs | service.rs | rewritten (12) | `RunService<K, T, I>`: `run` evaluates as `Exec::eval` (M7: `make_`'s order; a kernel pulls a producer when it reads it through `KernelRun`; the keyed antijoin probes by its keys; F/keyed.rs is the driver's keyed read); F/known.rs and F/emptyprop.rs reach it through `Stops` |
   | X/finish.rs (two ranges); main fact_rows, held_rows values; (new) | types.rs | rewritten (5) | `NodeRows`, `FactRows`, `HeldRows`, `RunCounts`, `StepCount`, the render types, `OperatorsPoint` (the `KernelRun` that was here is public in kernels/) |
   | X/finish.rs File, Index (2 ranges); F/keyed.rs; main indexes, counting, file_buffers, keyed_rows, node_counters and 9 more | file_buffers/value.rs | rewritten (17) | `FileBuffers<S>`: `open`, `rows`, `table`, `protect`, `seed` (M17), `counts`, `ended`, and `prepare`, `write`, crate-private `write_retained`, `write_filled` (a `Filler`), `filled`, `read`, `write_answers`, `pack`, `population`, `release` doing the store's work for their callers (`filled`, `pack`, `population` answer `Result<_, TableError>`, never unwrapped); prep resolves column names through `Shape::column_number` (`OperatorFault::NoColumnNamed`); `store` is `pub(crate)` |
   | main file_buffers, keyed_rows, node_counters, row_set, shared_index, stream_scratch, ... value_test.rs (9); table_scratch service_test (4) | file_buffers/value_test.rs | rewritten (9), restored-main (4) | the counters' rows keep counts only; stream scratch becomes build 139's row-number pool |
   | F/inline_key.rs | groups/value.rs | rewritten | the grouping index with no cell copies (sheet 5x); plus `groups.rs` and `value_test.rs` new |
   | main run fixtures.rs and fixtures/{allocating, cases, counting, demands, edges, graph_workloads, held, kernel_programs, relational, stream_programs, streams, texts, trees, unshared}.rs; physical_plan fixtures.rs (as plans.rs), fixtures/ordered.rs | tests/support/run.rs, tests/support/run/ | restored-main (17) | private test and bench inputs |
   | main derived build and view acceptance and use_case_test, ops run use_case_test.rs (9) | service_test.rs | restored-main (9) | |
   | main ops run use_case_test/<group>.rs and <group>/test.rs (axis, axis_layout, closure, cross_kind, fed, fed/counters, graphs, graphs/worklist, graphs/worklist/cycles, held_rows, held_rows/engine_uses, held_rows/retained, kinds, ordered_match, relational, render, shared_index, shared_index/rows_index, streaming and its five, text_map, tree_rows) | service_test/<group>.rs, service_test/<group>/test.rs | restored-main (52) | the case tables, restated generic over `S: Tables`; the streaming, feeds and retained groups restated over the whole run (no stream, no `kept_room`) |

   `src/compare/` (51 rows) and `src/compare/collections/functions/` (20 rows)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | (new) | interface.rs, shared_expression/value.rs | rewritten (2) | `Compare::bind(Function, TextBytes)`: binding a text maker (pascal, camel, snake, kebab, lower, concat) answers `OperatorFault::WrongTest`; only the eight tests bind; `SharedExpression` |
   | X/finish.rs (3 ranges: `E`, `eval`, `call`); main comparing service, equality and membership items, numeric_values service and constants, operands service | service.rs | rewritten (9) | `CompareService<I>`; build 139's `compare` and `member_eq` govern, main's `evaluate_comparison` gives the shape (decision 14); build 139's `E` is the crate-private `compare::types::Expression`, evaluated to a crate-private `Value` |
   | values functions/types.rs, plan_parts/types.rs (2), X/finish.rs (2); main comparing errors, types, numeric_values types, operands errors | types.rs | rewritten (9) | `Comparator`, `PlanExpression`, `Function`, `FunctionCall`, `LiteralText`, ..., `PredicateOutcome` |
   | values finish_plans/expressions/types.rs; plan_parts/types.rs:72-75 | types.rs | signature (2) | |
   | F/symbol_predicate.rs, X/glob_pattern.rs, X/finish.rs; matching globbing {constants, service, types}, matching {service, types}; main patterns {errors, service, ...} | bound_comparison/value.rs | rewritten (13) | `BoundComparison::holds`; the bound glob holds build 139's `glob_pattern::translate` byte regex; matching's text-glob interpreter (`matches`, `matches_plain`) is private here; its `compile` through `globset` does not move |
   | matching globbing and matching service_test.rs; main patterns service_test, prepared value_test; (new) | bound_comparison/value_test.rs | path-only (2), restored-main (2), rewritten (1) | |
   | main comparing equality/membership item_test, service_test, names_test, numeric_values and operands service_test (6) | service_test.rs, service_test/{comparators, numbers}/test.rs | restored-main (6) | test groups by topic |
   | matching inbound use_cases matching acceptance.feature, acceptance.rs, use_case_test.rs | service_test/matching/test.rs | rewritten (3) | the matching cases against `Compare` |
   | main comparing collections.rs, comparisons.rs, interface.rs | collections.rs, collections/functions.rs, functions/interface.rs | rewritten (3) | `FunctionsItem { const NAME: Function; const KIND: FunctionKind (MakesText or Tests); apply }` |
   | main comparisons float_text, glob, ordering (+ X/finish.rs), numeric, affix, and the six text makers' sources | float_text_gte, glob_any, natural_lt, numeric_gte, starts_with/ends_with, pascal/camel/snake/kebab/lower/concat item.rs | rewritten (8 rows) | one `FunctionsItem` each, moving build 139's arm of `call` (decision 14); the per-row text dispatch is gone |
   | their item_test.rs; values functions/service_test.rs (path-only) | item_test.rs | restored-main (6), path-only (1) | main's six `integer_successor` rows go to integer_successor/item_test.rs; ordinary-order rows to compare/service_test/comparators |
   | (new) | integer_successor/item_test.rs, matches/item_test.rs | rewritten (2) | new case tables |

   `src/kernels/` (12 rows) and `src/stops/` (5 rows)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | X/finish.rs:2041-2046 (`Exec::step` head) | kernels/service.rs | rewritten | `KernelsService<I>`: the text switch replaced by the generated match over `OperatorCall`; `with(OperatorName, X)` swaps one operator |
   | (new) | kernels/interface.rs, service_test.rs, {prepared_step, kernel_run, swapped}.rs and their value.rs, value_test.rs | rewritten (11) | `Kernels<S>` and `KernelPrepare`; `PreparedStep` (holds item columns once as `ColumnNumber`, no column name); `KernelRun` (public); `Swapped<K, X>` |
   | F/known.rs; F/emptyprop.rs | stops/service.rs | rewritten (2) | `StopsService<I>`: build 139's file-decided stop over `PreparedProgram::empty_when` (rows 38, 41) |
   | (new) | stops/interface.rs, types.rs, service_test.rs | rewritten (3) | `Stops<S> { stopped }`, `StopAnswer { Proceed, Empty }` |

   Crate root, module files, benches and tests (17 rows)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | (new); main lib.rs | src/lib.rs | rewritten (2) | the six concepts' mod lines; flat pub use |
   | (new) | every `<dir>.rs` module file | rewritten (1 row) | mod lines only |
   | (new); main Cargo.toml (superseded) | Cargo.toml | rewritten (2) | as step 1 |
   | main README.md; LICENSE | README.md, LICENSE | rewritten, path-only | |
   | main:ops/cases.rs | src/cases.rs | restored-main | the case-table runner (cfg test) |
   | main benches/performance.rs, performance/{graphs, kernels}/bench.rs | benches/ | restored-main (3) | inputs through the operators-local Tables mock; exercise the original graphs and kernels plus the public service bench |
   | main tests/allocation.rs | tests/allocation.rs | restored-main | against `FileBuffers<S>` with a test store: equal warm dhat counts at N and 4N plus the original larger cases |
   | main tests/bdd.rs; run acceptance.rs; plan acceptance.rs | tests/bdd.rs | restored-main (2), rewritten (1) | runs the prepare and run features at their new paths |
   | main plan and run acceptance.feature | tests/features/{prepare, run}.feature | restored-main (2) | 2 plan scenarios as they are; 2 run scenarios restated over a test store |

   LEFT BEHIND (272 rows; none of it is written here)

   | Source | Rows | Why |
   |---|---|---|
   | main derived crate shell (manifest, module files, markers) | 38 | derived is folded into closure, cycles, ordered_dfs, ordered_match (DECISIONS.md 5.4) |
   | main operators module files (comparing collections, domain modules, kernel module files, the kernels and rewrites collection files) | 94 | the new tree's module files are written new |
   | matching crate at 2a207464c | 18 | broken apart: text globs and regex private to compare, path globs to outbound/corpus |
   | main `MatchingPort` (application/ and outbound/matching) | 15 | gone: regex and text globs are private to compare |
   | values module files at 2a207464c | 15 | values is dissolved |
   | values descriptions/types.rs (description types) | 1 | dropped with describe |
   | values profile.rs (the step ledger) | 1 | dropped (profiling.md section 7, O2); the kit's points replace it |
   | execution crate shell; its metadata fixture | 10, 1 | the seam crates are gone; callers hold `OperatorCatalogService` itself |
   | execution_domain shell; features (`FeatureRows`, `StepWork`); describing module file and constants | 6, 3, 1, 1 | not carried; describe dropped |
   | main kept_room | 7 | restated crate-internal in outbound/store |
   | main nu-hex module files | 6 | a domain crate has no inbound/outbound/application/domain folders |
   | main table_texts | 6 | replaced by `Resources::symbols()` over ryo_symbols |
   | main consumers_done, touched_nodes | 4 | release after the last reader is room only (row 47) |
   | main lowering service and types | 2, 2 | replaced by the one generated match over `OperatorCall` |
   | main push and stages pipeline | 2 | build 139 has no stages: a kernel pulls a producer when it reads it (M7) |
   | main plan-time rewrites (module file, interface, four items with their tests) | 14 | build 139 rewrites nothing at prepare (decision 17) |
   | main distinct_rows | 2 | dedup is the store's `distinct` |
   | main scan_roots; candidates | 2, 2 | replaced by `PlanInput::Tree` read through `TreeRead` (decision 6) |
   | main derived row_cells | 1 | `TableRead` and `Resources::symbols()` |
   | X/finish.rs:1-35 (`sw!` switches), :36-41 (`step_clock`, `VEC_STEP_TIME`), :293-296, :297-298/:355-356/:382-385, :409-489/:498-519, :805-1058/:1069-1117, :1153-1159, :2433-2437, :2491-2544 (old antijoin, `VEC_OLD_ANTIJOIN`), :3757 (row distinct), :4279-4283 | 11 | one path; the store, table, tree, plan, programs and symbols take the rest |
   | F/select_kernel.rs:444-446 (`VEC_OLD_SELECT`), F/frame.rs:1-23 (text `Op`), F/plan_load.rs:96-213 (`visit_slots`), :214-274 (`PNode` op/args), :275-558 (`parameters`), F/plan_args.rs, F/empty_why.rs (`VEC_EMPTY_WHY`) | 7 | text dispatch and switches go; typed arguments replace them |

   The extend kernel calls write_prefix(shape, source.rows(), source.width()) for the known prefix.
   Warm constant and computed tails separately. Validate filled dimensions first, lend raw words in catalog order,
   install bind_words on the first eligible nonempty whole Symbol column, and obtain bound only after success.
   Use backing identity for the ordinary and fixed base prefix. request_ended retains the group's prepared records.
   The private test helper takes RowsArguments and a rule; make one Rows node at zero with its own emit.
   Dense refused and demand ordinals equal the exact ordinal supplied to emit. TreeRead supplies ordinal_of.

3. MATCH THE INTERFACE (api.txt, 493 lines)

   | Section | Lines | What |
   |---|---|---|
   | USE CASES | 385 | traits `Prepare`, `Run<S>`, `OperatorCatalog` (with `inputs` and `StepInputs`), `Compare`, `KernelPrepare`, `Kernels<S>`, `Stops<S>`; `LogicalProgram`, `PreparedProgram` (its reads), `FileBuffers<S>`, `BoundComparison`, `SharedRows`, `SharedItems`, `SharedExpression`; `OperatorCall` and every argument struct with the tip's fields; the screening summary and expression types; `RegexReason` |
   | PORTS | 84 | `PlanInputs<S>` (with `Tree: TreeRead`, `kind_words`, `field_words`), `Resources`, and the types an implementer builds (`FactRows`, `HeldRows`, `RunPhase`, `AdmittedSubjects`, `Demand`, `ColumnSet`, `CapturePath`, `RenderRows`, the render types, the input numbers and places) |
   | FACTORIES | 24 | `PrepareService<K, I>`, `RunService<K, T, I>`, `OperatorCatalogService<I>`, `CompareService<I>`, `KernelsService<C, I>` (with `with`), `Swapped<K, X>` (with `with`), `StopsService<I>`, their trait impls and their Clone derives |

   Behaviour the listing does not show (the trial's findings, applied to api.txt, moves.tsv, tests.tsv and the sheet):
   - Derives are written once per type as `[derives: ..]` tags; derive them, do not write the impls by hand
      (listing-diff
     skips derive-generated impls; the service declarations carry their Clone derives).
   - Define opaque scalar values in their concept’s value directories and re-export from the listed types path.
     Implement reciprocal From conversions, integer byte-array constructors and the checked UTF-8 literal constructor.
   - `OperatorName` has 35 variants (one per `OperatorCall` variant, `Base` included, plus `Join`).
   - `KernelRun` is public in kernels/kernel_run/value.rs; run/types.rs holds private `OperatorsPoint`.
   - `FunctionsItem { const NAME: Function; const KIND: FunctionKind (MakesText | Tests); fn apply }` (sheet 5c);
     `OperatorsItem`'s shape is sheet 5c's: `prepare(arguments, inputs: &[&Shape], compare: &C, symbols)`, called by
     the owner for a shareable recipe or the driver at first ask, `compare` the comparisons `KernelsService` was built
     with.
   - `OperatorFault::InvalidPattern` carries `RegexReason`, the `regex` crate's reason (build 139 already prints it).
   - Prepare each rule in the load dictionary. Prepare the merged graph once per compatible load and target on the
     owner.
     After binding, seed each worker dictionary from the frozen call-level dictionary.
     Share
     shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal patterns.
   - KernelPrepare reads the immutable graph, written sources, shapes, kind words and dictionary.
     The owner freezes views, filters, kinds, entries and the equijoin view_key in each successful matcher-free recipe.
     Workers read the shared recipe and bind locally on a miss.
   - Workers clone literal patterns at first use. Regex selects and context-dependent records bind at first ask across
     files. Discard failed speculative recipes. Admission schema faults retain step and sources even with zero files.
   - Before closed evaluation protect all carried node IDs, invalidate dependent keyed/union forms and seed the request
     populations. On rule fault call ended() then request_ended(); discard file memo, known and indexes; retain visit
     counters, records and answer pages.
     For local coverage, execute calls `FileBuffers::with_restricted_frame`. Preserve the shared node results,
     evaluate in fresh file results in the same store, release them and restore the shared frame before returning.
     On a returned fault, execute clears the restored frame and request memo. Unrestricted bindings share file results.
   - Use relation, form and physical ordinals; per-file overrides select Filled, Own or Whole. Text depends on
     text_kinds (missing means Omitted). TokenLinks uses provider enumeration in link order through facts/fill.
   - Fixed field words compile to a code bitmap; File retains wanted words and consults each file’s current code table.
   - Match buffers.table(node): Absent, Empty or Materialized(table). Publish or pack &table with the same mutable
     buffers; clone only the handle.
   - Plan supplies emit(rule,node,column) and subject(frontier,crossing.subject); merge backwards, using AllRows for
     conflicting or non-File subjects.
   - Screen borrows SharedItems::items, SharedExpression::expression and SharedRows::arguments for projection, tested
     choices and empty literal rows.
   - Borrow the sole run dictionary from resources.symbols() for first fill. Propagate the original FillMessage on
     demand; retain stop-leaf absence fallback.
   - Resolve slot columns and enumerate all UTF-8 splits in order, matching intervening text literally and respecting
     separators. Keep the checked subject at a stable address during interning.
     Reuse worker scratch for just the active UTF-8 subject while interning into the live dictionary.
   - Hold the owned CapturePath across slot interning. For a symbol, check its width, absent identity and count,
     then lend the checked subject from scratch while the live run interns the slots.
   - Acquire Resources::renderer once before the loop. Call RenderRows::render once with ordered requests and a fallible
     sink.
     Borrow context; preserve earlier assignments
     and stop on first error.
   - Require keyed_ok: one consumer, unprotected, nonconstant, nonview, unmemoized; a select needs a mapped output, one
     or two distinct nonclosure sources, kernel coverage and no counted flag.
   - The frame gate skips group-count’s input only for a nondistinct count with a present counted producer and active
     semi optimization.
   - SetArguments and WorklistArguments retain written_inputs: first position, last value for duplicates; graph slots
     are sorted separately.
     by the bound record and reused per subject (no allocation per subject; gate G3).
   Must NOT be public: the 34 operator items and the 14 function items (`OperatorsItem`,
      `FunctionsItem`,
   `RewritesItem` crate-private); `FileBuffers::store`; the crate-private `Expression` and `Value` of compare;
      everything
   under NO LONGER PUBLIC (the dropped `Profile` ledger and `ProfileService`, the describe types).
   Decisions this build follows:
   - DECISIONS.md 5.1 (sheet decision 1): `Run<S>` generic over the store, the store opened in `FileBuffers` from the
     injected factory.
   - DECISIONS.md 5.2 (sheet decision 2): the two calls are the contract; shape, gate, screening are `PreparedProgram`
     reads; `OperatorCatalog` and `Compare` beside them.
   - DECISIONS.md 5.4 (sheet decision 4): derived folded into closure, cycles, ordered_dfs, ordered_match with its three
     promises as tests (the 103 derived rows).
   - DECISIONS.md 5.7 and 5.17: `RewritesItem` at prepare/collections/rewrites/ when built; not built in this build.
   - Sheet decisions 3 (`Prepare`/`PreparedProgram` names), 5 (physical ordinals plus stable relation identity and
     catalog slot) and 6
     (roots replaced by `PlanInput::Tree`) are made. The seven new argument structs' fields are on api.txt: build them
        as
     listed (main's `Operation` fields in the tip's convention; `Order` with `OrderComparison`, `OrderKind`,
     `SortDirection`).
   - Pick 7 and operators 5.10: no file I/O in this crate; the buffers do the store's work for their callers.
   - describe is dropped: `OperatorCatalog::describe` and the description types go; the `dropped` rows are the
      instruction.

4. WIRE ITS DEPENDENCIES
   a) Constructors and factories

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `PrepareService::new(K, I)` | K: KernelPrepare, I: Instruments | the edges (`Linter::new`, `query::run`, `resources::run`); programs Load and Bind hold Prepare |
   | `RunService::new(K, T, I)` | `K` the kernel set (`Kernels<S>` for the run), `T` the stops (`Stops<S>`), `I: Instruments` | the edges; execute holds `Run<S>` |
   | `OperatorCatalogService::new(I)` | `I: Instruments` | the edges; ryoql and plan hold `OperatorCatalog` |
   | `CompareService::new(I)` | `I: Instruments` | the edges; screen caches grouped globs per linter; plan holds `Compare`; handed to `KernelsService::new` |
   | `KernelsService::new(C, I)` | `C: Compare + Clone + Send + Sync` (the comparisons each item binds with), `I: Instruments` (the standard 34 kernels) | the edges; handed to `RunService` |
   | `KernelsService::with(OperatorName, X)`, `Swapped::with(OperatorName, Y)` | the operator and the kernel set that answers it | a test or an edge that swaps one kernel |
   | `StopsService::new(I)` | `I: Instruments` | the edges; handed to `RunService::new` |

   Every collaborator is a generic parameter, never `dyn` (only `&mut dyn TableFill`, the fill sink, is allowed). The
   default compositions pass `ryo_measure::InstrumentsOff`.
   b) This crate never builds or reaches for: a store (the store is opened in `FileBuffers` from the injected factory;
      `FileBuffers::store` is `pub(crate)`), the kernel set, the comparisons, the stops, a clock, a scheduler, another
      crate's service, a global or `static` mutable, a `OnceLock`, a file. `PrepareService` and `RunService` never build
      the parts they are handed.
   c) No configuration flags, Cargo features or environment reads. No
      mode or boolean argument that picks an algorithm; no `cfg` switch outside tests. Build 139's
         switches
      in this code are left behind (spec.md section 9): the `sw!` macro and `VEC_OLD_UNION`, `VEC_OLD_ANTIJOIN`,
      `VEC_OLD_SELECT` (one path); `VEC_STEP_TIME` (the clock is the kit at `operators.kernel.<word>`); `VEC_EMPTY_WHY`;
      `VEC_NO_KNOWN` and the other run-time ablation switches (the file-decided stop is the injected `Stops`: a stops
         value
      that always answers `Proceed` reproduces sheet 7a's ablation by swap). No F1-F17 row of spec.md section 9 names
      operators beyond F15. Swappable parts instead: the 34
         kernels
      (`Kernels<S>`, swap one with `with`), the early stop (`Stops<S>`), the binding of functions and patterns
         (`Compare`).
   d) Measuring: twelve points (below), each `OperatorsPoint` in run/types.rs with its stable name; no point inside a
      per-cell, per-row, per-element or per-token loop. Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 291 rows)
   Counts: 54 carried + 167 restated + 69 new + 1 dropped = 291; 21 of the new rows have the checks crate as destination.
   Tests whose source is left behind are not carried;
      moves.tsv
   gives each file's reason. Test groups follow the one rule `<x>_test/<group>/test.rs`.

   | What it proves | Tests (destination under src/ unless stated) | Fate |
   |---|---|---|
   | Each operator's kernel and shape | the item tests in `operator_catalog/collections/operators/<op>/item_test.rs`: main's domain-module rows (`domain::<op>::service_test::succeeds`, ...), main's kernel item rows (`..::kernels::<kernel>::item_test::succeeds`), the case tables (`<op>::succeeds`, `<op>::refuses`), build 139's scenarios for as_of, follow, group_max, group_ordinal; `domain::cycles::types::*` in cycles/item.rs | 31 carried, 76 restated |
   | The tip-only operators and difference | one case table each for group_min, group_max, follow, as_of, group_ordinal, subtree_class, prefixes, order; `difference case table` | new (2 rows) |
   | Sealing and derived's promises | compile_fail doctests of plan, run, build, prepare_derived, view interfaces (prepare/interface.rs, run/interface.rs, operators/interface.rs); build, prepare_derived, view doctests; derived payload and prepared values | carried, restated |
   | Functions | float_text_gte, glob_any, natural_lt, numeric_gte (and integer_successor), starts_with/ends_with, the six text makers (`domain::functions::service_test::*`): main's family rows; `integer_successor case table`, `matches case table` | 7 carried, 2 new |
   | Comparison semantics | compare/service_test/comparators (equality, membership, comparing service, names, operands), numbers (numeric_values), matching (`inbound::use_cases::matching::use_case_test::*`, matching contract cases); bound_comparison/value_test.rs (globbing, matching, patterns, prepared value) | 9 carried, 4 restated |
   | The operator catalog | `inbound::use_cases::metadata::use_case_test::*`, metadata contract cases, `schema::succeeds`, `schema::refuses`, `every_name_round_trips`, `shape_from_inputs_only` (operator_catalog/service_test.rs); `domain::descriptions::service_test::*` | 1 carried, 3 restated, 2 new, 1 dropped |
   | Prepare | prepare/service_test.rs (17 restated: admission order, the physical plan, preparation, dispatch, the places, the extent test, plan use case, two request rows) and service_test/{catalog, flows, growth}; logical_program and prepared_program value tests; `prepared_program_is_send_sync` (the four rewrites' item tests are restated against build 139's semijoin, keyed read, marked axis and view read, in the select and axis items and run/service_test.rs, decision 17) | restated (21), new (1) |
   | Run | run/service_test.rs (19 restated: binding schema, conformance, contract timing, kinds, provider, fact and held rows, build/run/view use cases, payload rows) and the `service_test/<group>/test.rs` case tables (main's streaming, feeds and `kept_room` rows restated over the whole run); run/file_buffers value tests (the counters' rows counts only) | carried, restated |
   | The run's promises | `stop_and_gate_answer_before_the_kernel`, `producer_not_read_is_absent`, `keyed_antijoin_does_not_make_its_right_whole`, `keyed_read_matches_whole`, `view_lent_unmade_then_made_once`, `closure_read_through_its_adjacency`, `fill_once_per_relation_per_file`, `file_buffers_keep_their_tables_on_the_worker`, `crossings_per_kernel_run`, `one_path`, `run_enters_its_points` (run/service_test.rs); `groups_answer_as_the_tip`, `groups_hold_no_cell`, `groups_read_each_key_cell_once_per_insert_and_compare` (run/groups/value_test.rs); the stops leaves (`stops_kinds_absent`, `stops_file_test_fails`, `stops_no_rows_leaf`, `stops_literal_absent_leaf`, `stops_leaf_order`, stops/service_test.rs); `kernel_refuses_a_step_it_did_not_prepare` (kernels/service_test.rs); `inputs_in_written_order` (operator_catalog/service_test.rs), `text_maker_refused_as_a_test` (compare/service_test.rs), `first_ask_records_as_build_139`, `binds_once_per_worker_at_first_ask`, `bad_pattern_faults_in_the_files_that_reach_the_node`, `cross_file_phase_makes_no_view_and_marks_constants`, `kind_and_field_words_come_from_plan_inputs` (run/service_test.rs), `request_ended_clears_the_constant_memo` (run/file_buffers/value_test.rs), `empty_prepared_program_reads_empty` (prepare/prepared_program/value_test.rs), `unsupported_render_keeps_its_reason` (render_syntax/item_test.rs) | new (30) |
   | Run with local inputs and resources | `run_reads_input_rows`, `run_renders_in_order` (run/service_test.rs) | new (2) |
   | Swapped parts | `swapped_kernel_answers_its_operator` (kernels/service_test.rs), `proceeding_stops_keep_findings` (stops/service_test.rs) | new (2) |
   | Points | `operators_enters_every_point` (tests/points.rs, the services over `LocalInstruments`) | new |
   | Allocations independent of N | `allocations_independent_of_cell_count` (tests/allocation.rs) | new |
   | Behaviour scenarios | tests/features/prepare.feature (2 carried), tests/features/run.feature (2 restated), run by tests/bdd.rs | carried, restated |
   | Case harness | `cases::*` (src/cases.rs) | restated |
   | The contract checks | the 21 checks of spec 5.5 in the checks crate's `src/lib.rs` | new (21) |

   Tests and probes inject local instruments, tree and store mocks. Tests cover operator behavior directly.
   A test reaching an unfinished operator stub records STUB-GAP; the item tests verify the bind in the built crate.

6. PROFILE
   TAKES INSTRUMENTS: `PrepareService::new`, `RunService::new`, `OperatorCatalogService::new`, `CompareService::new`,
      `KernelsService::new`, `StopsService::new`   each `I: ryo_measure::instruments::interface::Instruments` (generic,
      never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit
      (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `operators.prepare` (`Prepare`); `operators.prepare.<word>` (`PrepareStep`) (per prepared step);
      `operators.compare.bind.<function>` (`Bind`); `operators.catalog.shape` (`Shape`); `operators.run` (`Run`) (per
      step); `operators.stop` (`Stop`) (per step); `operators.fill` (`Fill`) (per step); `operators.kernel.<word>`
      (`Kernel`) (per step); `operators.kernel.antijoin.probe` (`Probe`) (per step); `operators.kernel.select.band`
      (`Band`) (per step); `operators.kernel.closure.adjacency` (`Adjacency`) (per step); `operators.render` (`Render`)
      (per step)
   WHERE EACH SITS: `operators.prepare` around one `prepare` call (in: logical nodes; out: prepared nodes);
      `operators.prepare.<word>` around each owner recipe or worker first-ask preparation;
         `operators.compare.bind.<function>`
      in `CompareService::bind`; `operators.catalog.shape` in `OperatorCatalogService::shape`; `operators.run` around a
      node asked of `run` (out: the node's rows; the input gate is counted inside it); `operators.stop` around one
      `Stops::stopped` (`StopsService` reports each `Empty` and `Proceed` through `Instruments::outcome`);
      `operators.fill` around
      `PlanInputs::fill` (out: the filled relation's rows); `operators.kernel.<word>` around `Kernels::kernel` in the
         run
      driver (in: each input's row count, read once per input per run; out: the node's rows);
         `operators.kernel.antijoin.probe`,
      `operators.kernel.select.band`, `operators.kernel.closure.adjacency`, `operators.render` inside `KernelsService`.
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token; measured out of process by
      crate
      Operator word lookup (`find`, `word`): none: per-token
      Expression evaluation: none: per-row
      Function call (14 functions): none: per-row
      A bound test's answer, cached per interned word: none: per-element
      Select row filter: none: per-row
      Antijoin knock-out: none: per-row
      Interning a word inside a kernel: none: per-token
   SWAPPABLE PARTS: The 34 kernels, one item per operator (build 139's text switch `Exec::step`, plus union, antijoin
      and select dispatched before it) -> trait `ryo_operators::kernels::interface::Kernels<S>` with its handle
      `KernelPrepare`; collection item = one `OperatorsItem` per `OperatorCall` variant; `KernelsService::new(C, I)` is
      the standard 34, and `.with(OperatorName::Select, other)` swaps one; The file-decided early stop (`empty_when`:
      kinds absent, path test fails, no-row and literal leaves) -> trait `ryo_operators::stops::interface::Stops<S>`;
      `StopsService::new(I)` is build 139's check; a stops value that always answers `Proceed` reproduces sheet 7a's
      ablation by swap; Function and pattern binding at a node's first ask (regex compile, glob compile, word sets) ->
      `ryo_operators::compare::interface::Compare`
   OWNS: P34 (rows in and out per kernel run, at its points)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with local no-op instruments
      and local bench inputs: main's `kernels`, `graphs` restored, plus `prepare/*`, `run/*`, one per kernel of
      `KernelsService`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
      Price Prepare::prepare, Run::{run, as_of_excluding}, Stops::stopped, KernelPrepare::prepare, Kernels::kernel,
      Compare::{bind, bind_globs}, BoundComparison::holds, OperatorCatalog::{operators, name, word, find, inputs,
      shape},
      six service constructors and both with methods. The restored graphs drive prepare/run and use FileBuffers
      to read the produced rows. Run as_of_excluding on the two-partition projection fixture and read its stored result.
      Use each listed word for catalog word/find/name/inputs/shape and consume operators(); bind and evaluate the
      literal and grouped-glob fixtures. Use the swapped-kernel and empty/proceed fixtures for both kernel calls
      and stopped. Consume each result and record a separate operation at both sizes.
   LANDING GATE:
      `operators.prepare.<word>` (per prepared step): +0.2% instructions or less against build 139 on fastapi and
      dagster, InstrumentsOff.
      `operators.kernel.<word>` and the `Kernels::kernel` call that replaces `Exec::step` (per step): +0.2% instructions
         or less against build 139 on fastapi and dagster, with InstrumentsOff.
      `operators.run` (per emitted node per file): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
      `Stops::stopped` and `operators.stop` (per node per file): +0.2% instructions or less against build 139 on fastapi
         and dagster, with InstrumentsOff.
      `operators.fill` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
      `operators.kernel.antijoin.probe` (per antijoin run): +0.2% instructions or less against build 139 on fastapi and
         dagster, with InstrumentsOff.
      `operators.kernel.select.band` (per select run with a probed side): +0.2% instructions or less against build 139
         on fastapi and dagster, with InstrumentsOff.
      `operators.kernel.closure.adjacency` (per closure node per file): +0.2% instructions or less against build 139 on
         fastapi and dagster, with InstrumentsOff.
      `operators.render` (per render-syntax run): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, measure; dev: divan and dhat.
   DONE WHEN: B7, I13, I14, I15, I16

7. HOLD THE PERFORMANCE

   PERF TO HOLD: fastapi lowering/admission 1,470,823,231 → 544,088,380 Ir; ten-worker prep 1.637 → 0.351 CPU-s;
   412 requirement bindings at one and six workers. Fastapi from_keys 548,984,111 → about 391 M Ir.
   Variant C dagster −0.294% Ir is a spike observation. Reprice both keyed paths on dagster and fastapi, with
   zero cell copies, G1 +0.2%, fresh per-cell floors and the 7.3% Tastemaker check gain.
   Preps hold item columns once as `ColumnNumber`, copy no column name, and a kernel that never writes holds no
      `Prepared`;
   the step's schema is the table's shared `Shape` (a clone is a reference count). No `TableRead::cell` in a row loop or
   comparator, one reader per input per kernel run, one `Tables::prepare` per node per worker.

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 16 (live): scalar test pushed into the scan | select item | `SelectArguments` keeps a condition per source; `prepare` binds it |
   | 21 (live): literal glob compiled once, answer reused per interned subject (57.226 -> 36.237) | compare/bound_comparison; the answer pages in `FileBuffers`, kept by `ended()` | owner compiles the literal glob, worker clones at first use and retains answer pages |
   | 22 (live): columns and indexes set up once per file version; symbol tests bound once | `FileBuffers` per-file indexes, reset by `ended()` | `PlanInputs::facts -> FactRows<S::Table>`, `tree()` |
   | 30 (live): equijoin bound once per shared matcher-free recipe, otherwise at worker first ask; joins read base views | select item | owner completion for matcher-free recipes; worker first ask for local misses; `PlanInputs` readers in place |
   | 32 (live): static filters compiled once per shared recipe; file-local filters at worker first ask; row-id lists borrow the provider's index | select item (cold_* code) | owner completion for matcher-free recipes; worker first ask for local misses; the table's `TableRead::rows_of` |
   | 36: conditional keyed pull | `run/service.rs`, `FileBuffers` until `ended()` | `Run::run`; `fill` once per relation per file |
   | 41 (live): known-empty before the step bracket; flat per-node data | private frame gate and StopsService | frame.rs:56–66; screen reads PreparedProgram::gate |
   | 42 (live): union and antijoin kernels; no system call per step | union, antijoin items; scratch in `FileBuffers`; the kit at `operators.kernel.<word>`, `InstrumentsOff` in product | `KernelPrepare::prepare`, `Kernels::kernel` |
   | 43 (live): two select kernels | select item | owner recipe where shareable; complete the live record at first ask |
   | 23 (live): subject scope | `PreparedProgram::subject_scope` | `subject_scope`, `AdmittedSubjects` |
   | 12, 20, 25, 37, 38 (live, shared with execute, plan, programs, store, screen): fill on first use, one shared plan, typed plan, pools, empty-run propagation | `PlanInputs::fill` is a pull; constant nodes kept in `FileBuffers`; typed `LogicalProgram`; store opened in `FileBuffers`, released at `ended()`; `Gate` per node | `PlanInputs::fill`, `FileBuffers::seed`, `LogicalProgram`, `NodeRows::Empty` |
   | 13 (shared preparation): frozen prepared set | `PreparedProgram: Send + Sync` (`prepared_program_is_send_sync`) | `PreparedProgram` |
   | 47 (lost, room only): release after last reader | released at `ended()` as the tip | `FileBuffers::ended` |
   | 34 (lost) | nothing to carry | - |

   Mechanisms it must not change (mechanisms.md): M6 is REMOVED (no `column_into`: the keyed antijoin reads its probe
      keys
   through one store-owned Tables::each_key traversal passed whole to a single recursive probe); M7 (`run` evaluates as
   `Exec::eval`: producers
      pulled
   inside a kernel, keyed probes); M8 (per-call shared preparation); M17 (`FileBuffers::seed`). M46's step ledger
      is
   dropped (profiling.md O2): the kit's points replace it.
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | Findings, traces | `bash $E/build/ports/images.sh $(git rev-parse HEAD) IMG && PRICE_COMPARE_TAG=gate-operators python3 $E/build/one-engine/scripts/price-line-run.py $(git rev-parse HEAD) IMG cg fastapi dagster hono ripgrep root` | Integrator |
   | G1 per crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $E/build/one-engine/scripts/price-root-split.py gate-operators` per project | Integrator |
   | G3 allocator calls | `python3 $E/build/one-engine/scripts/price-malloc-calls.py gate-operators $p` per project | Integrator |
   | G4, G5, G6 | I8 and I11: five plain images, three metered twins and the default install | Integrator |
   | G2 and the bar cells | `window-nine.sh gate-operators ... cold` then `window-table.py gate-operators-new` (section 5, I12) | Integrator, gate |
   | Landing gates | the per-crate price line on fastapi and dagster with InstrumentsOff | Integrator |
   | Allocations independent of N | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --test allocation` | Integrator |
   | Growth per method | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --bench performance -- --sample-count 3` | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's `benches/performance.rs` (divan: main's `kernels`, `graphs`, plus `prepare/*`, `run/*`, one per kernel, at N and 4N; Asymptote lock `performance/operators`) | each kernel and call grows no worse than linearly | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --bench performance --no-run`, then `-- --sample-count 3` | builds; exits 0 with three growth measures per bench; the lock holds | Builder compiles it; Integrator runs it |
   | Ruff, Oxlint, Clippy parity | every rule gives the reference linter's answers (operators compute every rule) | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `three-scores.py gate<rev>` (benchmarks/brief.md) | same PASS, FAIL, DEFERRED counts as build 139; SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | Integrator, gate |
   | 12-workload findings | findings identical to build 139 | `bash $E/build/ports/short-check.sh <rev>` | every step PASS, exit 0 | Integrator after the domain layer, gate |
   | Price line (findings on five workloads, Callgrind by crate) | findings equal; G1, G3, landing gates | section 5, I8 to I10 | exit 0 within +0.2% / +0.5% | Integrator |
   | Bar-table window (`window-nine.sh`: quiet-nine, startup-nine, window-warm) | every cpu1, wall10, heap1, heap10, warm and one-edit cell above | section 5, I12 | every cell at build 139 or better beyond NF | Integrator, gate |
   | Release images (`nm`) | no test-only code or real tool shipped | section 5, I11 | 0 four times | Integrator |
   | Allocation test | equal warm dhat counts at N and 4N plus the original larger cases | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --test allocation -- --test-threads=1` | exact warm dhat counts equal at N and 4N; 1,000 and 100,000 cases pass | Integrator |
   | Crossing test | `crossings_per_kernel_run`: one reader per input per kernel run, no `owned_cell` | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators` | passes | Integrator |

   The lint images (`vec`, `vec_ts`, `vec_rust`) and the `tm` check reach the crate through the SDK only; the
      per-operator
   CPU split that STEP-COSTS read is now the `operators.kernel.<word>` rows of a metered run.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-operators` | `idiomatic.arch/crate`, package idiomatic-sh-ryo-operators, library ryo_operators; tm-entries.md:116 |
   | `domain-operators` | `idiomatic.arch/domain@0.1.0`; tm-entries.md:117 |
   | `internal-package-allowlist` | for operators' Cargo.toml, `allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-measure"]` (tm-entries.md:60) |
   | `operator-meaning-once` | re-point of line 69: calls `OperatorCall::*`; tm-entries.md:61 |
   | `item-fixtures` | re-point of line 62 |
   | `no-default-trait-methods` | line 42), `static-domain-interfaces`, `no-cell-copies`, `test-only-features` (zero crate features) |
   | `crate-layers` | operators above relations, below ryoql; line 35 |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | the profiling rules (tm-entries.md:679-681) |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | `grep -n '^# \(USE CASES\|PORTS\|FACTORIES\|NO LONGER PUBLIC\)' $SHEETS/domain/operators/api.txt` shows the four section boundaries in order | Builder |
| A2 | one trait per concept, named for its directory | `Prepare`, `Run`, `OperatorCatalog`, `Compare`, `Kernels` (with its handle `KernelPrepare`), `Stops` in their interface.rs | Builder |
| A3 | each port declared by its user | `PlanInputs<S>`, `Resources` declared here because `Run` uses them | Builder (read) |
| A4 | everything to implement a port is public | listing-diff clean; fit.rs implements both ports locally | Builder |
| A5 | everything else private, with a reason | the three item collections and `FileBuffers::store` are `pub(crate)` | Builder |
| A6 | one factory per adapter, only edges call factories | one `new` per service; `with` is the kernels adapter's swap builder; Integrator's `tm check` (`factory-calls`) | Builder; Integrator |
| A7 | built public API equals api.txt line for line | section 5 B2 prints nothing | Builder |
| B1 | no public `Option` | listing-diff clean (api.txt passes check-plain.py) | Builder |
| B2 | no bare primitives in public signatures | listing-diff clean | Builder |
| B3 | one definition per concept | listing-diff clean; `StepCount` defined here only | Builder |
| B4 | every enum lists its variants, every struct its fields | listing-diff clean; every argument struct with its fields; `OperatorName`'s 35 variants | Builder |
| B5 | no layout word in a signature | `NodeRows`, `FactRows`, `HeldRows` name store handles; no `Table`, `Value`, `Vec<Vec<u64>>` | Builder |
| C1 | long-lived dependencies injected through `new` | comparisons through `KernelsService::new`; kernels, stops and the kit through `RunService::new`; the kit through `PrepareService::new` | Builder |
| C2 | no method takes or returns a store type | `PlanInputs::fill` takes `&mut FileBuffers<S>`; `FileBuffers::store` `pub(crate)` | Builder |
| C3 | methods take only what they act on | `prepare(&LogicalProgram, &mut impl Intern)`, `run(plan, node, buffers, inputs, resources)`: lent within one call | Builder |
| C4 | injected types generic; one environment trait past three dependencies | `RunService<K, T, I>` three, `KernelsService<C, I>` two; the others one | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | section 5 I6 prints nothing; only `&mut dyn TableFill` | Builder; Integrator |
| C6 | only edges name concrete implementations | services named only by compositions | Integrator (`tm check`) |
| C7 | a fixture can implement each use case in a few lines; a test drives the crate | run/service_test.rs; `swapped_kernel_answers_its_operator`, `proceeding_stops_keep_findings` | Builder |
| D1 | spec matches namespace (`domain`) | tm-entries.md:117 `domain-operators` | Integrator (`tm check`) |
| D2 | every file a concept directory plus a primitive name | `find src -name '*.rs'` equals step 1's tree; kernels/ and stops/ present, no profile/ | Builder |
| D3 | each concept one trait in interface.rs, implemented in service.rs, no I/O | six concepts each interface.rs + service.rs; `grep -rn 'std::fs' src` prints nothing | Builder |
| D4 | no file over the length rule, no catch-all names | 34 item directories; Integrator's `tm check` | Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | `[dependencies]`: table, tree, symbols, relations, measure and the listed outside crates; sheet IMPORTS: table, tree, symbols, relations, measure | Builder; Integrator `cargo tree` |
| E1 | no open row in tm-entries.md section 5.15 | V4, V18, V29, V34, V35, V62, V80 FIXED | Builder (read) |
| E2 | `crate-operators` and its spec entry exist at the new path | tm-entries.md:116-117 | Builder (read) |
| E3 | any rule hard-coding an old path has its new version | `operator-meaning-once` (line 69) and `item-fixtures` (line 62) re-pointed | Builder (read) |
| E4 | new rules relied on are drafted | `static-domain-interfaces`, `no-cell-copies`, `test-only-features` drafted (tm-entries.md 5c, 6a-6c) | Builder (read) |
| F1 | every live gain names a listing item that keeps it | step 7 table | Builder |
| F2 | hot data stays in the store; no per-cell crossing or `dyn` | readers borrow (`NodeRows<'b, S>`), no owned cell list (M6 removed) | Builder |
| F3 | allocation and crossing tests where the crate touches hot data | `crossings_per_kernel_run`, `allocations_independent_of_cell_count` | Builder writes, Integrator runs |
| F4 | PERF names the gate cells, the bar-cell rule, G1 +0.2%, every improvement | Success table and the bar tables above | Builder (read) |
| G1 | every benchmark reaching this crate still builds and measures the same | `kernels`, `graphs` restored (`cargo bench --no-run`); lint images unchanged | Builder; Integrator |
| G2 | stderr keys and tracing events the gate reads still produced | `RunCounts` kept (execute prints the node counters); STEP-COSTS reads `operators.kernel.<word>` rows | Integrator |
| H1 | "Owns" is one thing | sheet.md:16-23 "what an operator call means" | Builder (read) |
| H2 | each perf lever changeable inside this crate alone | L12-L15, L17, L23 one-crate (levers.md); L7 delivered (row 13) | Builder (read) |
| H3 | Self-contained tests and benches | No Cargo features and no test code imported from another crate. The local store counts reader, cell and prepare calls; local instruments capture each span and outcome. | Builder |
| H4 | Minimal surface | Check the signature and moved-consumer inventory in qa.md against api.txt. Each retained declaration has a caller or forms part of a used signature or port case. | Builder |
| I1 | no open choice; every DONE WHEN line a command | `python3 $SHEETS/checks/check-workorders.py $SHEETS \| grep domain/operators` prints nothing | Builder |
| I2 | moves.tsv covers every file; sources real | every one of the 883 rows done as step 2 | Builder |
| I3 | tests.tsv carries every old test or says why; direct tests for this crate's implementations | step 5: 291 rows; `run_reads_input_rows`, `run_renders_in_order` | Builder |
| I4 | every DONE WHEN command runs as written with its expected result | section 5: values and absolute paths, no `REV` or `OUTDIR` | Builder |
| I5 | contracts still compile together | the crate builds against the stub workspace with `-Dwarnings` | Builder |
| J1 | quoted signatures match the code at their revision | read each moves.tsv source at its revision before moving | Builder |
| J2 | ledger has no trait without a fate | ledger.tsv operators rows (check-ledger.py passes) | Builder (read) |
| J3 | the summary matches the listing | spec.md section 5: no `Profile`; `Kernels<S>`/`KernelPrepare`, `Stops<S>`, `OperatorsPoint`; factories with the kit | Builder (read) |
| K1 | dataflow.dot nodes match the listing | dataflow.dot: Swapped calls KernelPrepare and Kernels; `builds` edges from `resources::run`, `Linter::new`, `query::run` | Builder (read) |
| K2 | dataflow.py passes | `python3 $SHEETS/checks/dataflow.py $SHEETS` prints no line for operators | Integrator |
| K3 | the composition probe type-checks | `idiomatic-sh-ryo-probe` cold check, 0 errors 0 warnings | Integrator |
| K4 | compile every fit probe and run the corresponding behavior cases | B1; I1 includes every mapped case | Builder; Integrator |
| L1 | no language concept | `python3 $SHEETS/checks/leaks.py $SHEETS` prints no line for operators (`StopAnswer::Proceed`; the neutral glob fixtures) | Builder |
| L2 | no linter or rule concept | same `leaks.py` run | Builder |
| L3 | every relation, kind, word named comes from a language | relations are `RelationInput` numbers the plan gives | Builder |
| L4 | benchmark packs only under tools/ and languages/*/benchmarks/ | `leaks.py`, `check-graph.py` | Builder |
| M1 | a new semantic relation family needs no contract change | relations are numbers filled by `PlanInputs::fill` | Builder (read) |
| M2 | nothing assumes a parser fills a relation | `fill` is the implementer's | Builder (read) |
| M3 | repository-wide answers can reach rules | `RunPhase::AfterLastFile(AdmittedSubjects)` | Builder (read) |
| M4 | a whole-program phase first could be added | `Prepare` and `Run` are separate calls | Builder (read) |
| M5 | nothing semantic folded or dropped | every argument carried | Builder (read) |
| N1 | wall time (P1) | I14/I15 matrix-set uses the matched crate bench and workload profiles | Integrator |
| N2 | CPU time (P2) | same commands | Integrator |
| N3 | phase clocks | n/a: produces no phase clock (profiling.md section 3 P3 `n`) | - |
| N4 | start-up | n/a: not a start-up owner | - |
| N5 | warm and one edit | n/a: does not own them (the cells are held in the Success table) | - |
| N6 | CPU samples (P6) | I14/I15; positive P6 and attributable stacks on each exercising lint workload | Integrator |
| N7 | off-CPU per point | every point's clock row has `off_cpu_ns` (I14/I15 matrix and I16 point captures) | Integrator |
| N8 | call time per point | clock rows with `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency distribution per point | clock rows with `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: runs no workers | - |
| N11 | start-up by crate (P12) | I14/I15; P12 only from matched zero-file capture | Integrator |
| N12 | instructions (P13) within +0.2% (G1); `PRICE_BY_CRATE=1` carried | section 5 I9 | Integrator |
| N13 | inclusive instructions (P14); counts rows carry `calls` | I14/I15 matrix and I16 point captures | Integrator |
| N14 | simulated cache misses (P15) | I14/I15 matrix and I16 point captures | Integrator |
| N15 | branch mispredictions (P16) | I14/I15 matrix and I16 point captures | Integrator |
| N16 | hardware counters (P17), or `unsupported` | I14/I15 matrix and I16 point captures | Integrator |
| N17 | peak RSS (P18) | I14/I15 matrix and I16 point captures | Integrator |
| N18 | peak heap (P19) | I14/I15 matrix and I16 point captures | Integrator |
| N19 | heap at peak by crate (P20) | I14/I15 matrix and I16 point captures | Integrator |
| N20 | allocator calls (P21), G3 +0.5% | I14/I15 P21-alloc-calls, I16 isolated allocator rows and paired I10 G3 | Integrator |
| N21 | allocated bytes (P22) | I14/I15 matrix and I16 point captures | Integrator |
| N22 | allocations independent of N (P23) | `allocations_independent_of_cell_count`; `cargo test --test allocation` | Builder writes, Integrator runs |
| N23 | cell crossings (P24) | `crossings_per_kernel_run` (`owned_cell` 0, reads in place) | Builder writes, Integrator runs |
| N24 | retained bytes | n/a: keeps no answers past the run | - |
| N25 | page faults (P26) | I14/I15 matrix and I16 point captures (bench) | Integrator |
| N26 | context switches (P27) | I14/I15 matrix and I16 point captures (bench) | Integrator |
| N27 | CPU migrations (P28) | I14/I15 matrix and I16 point captures (bench) | Integrator |
| N28 | system calls by crate, 0 for domain | I14/I15 matrix and I16 point captures (0) | Integrator |
| N29 | file bytes by crate, 0 for no I/O | I14/I15 matrix and I16 point captures (0) | Integrator |
| N30 | kept-store size | n/a: keeps no records | - |
| N31 | session counters | `RunCounts` fed to execute, printed with build 139's names | Integrator |
| N32 | node counters | n/a: execute emits `ryo::node_counters` from `RunCounts` | - |
| N33 | rows in and out per point | OWNS P34: the kernel points' counts rows carry `rows_in`, `rows_out` | Integrator |
| N34 | outcomes per point | I16; exact fixture Empty and Proceed counts at operators.stop | Integrator |
| N35 | growth: N and 4N, three measures, Asymptote lock | BENCH line; `cargo bench ... --sample-count 3` | Builder writes, Integrator runs |
| N36 | micro-bench covers every public use case and service method | I13 with fixtures; all BENCH entries, N and 4N, three Asymptote lock measures | Builder |
| N37 | per-rule compile and case times | n/a: compiles no rules | - |
| N38 | binary size by crate (P39) | I14/I15 P39 bytes per linked image and symbol sizes | Integrator |
| N39 | compile time by crate (P40) | I14/I15 P40 seconds for actual operators Cargo unit | Integrator |
| N40 | tool: clock | a clock row per point in the metered run | Integrator |
| N41 | tool: allocations | an allocations row per point | Integrator |
| N42 | tool: counts; `operators_enters_every_point` | tests/points.rs over its own `LocalInstruments` | Builder writes, Integrator runs |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind collection at the points holds only them | Integrator |
| N45 | tool: samples | I16 dedicated samples adapter under controlled perf, with raw attributed samples | Integrator |
| N46 | tool: heap | a heap row per point | Integrator |
| N47 | tool: hardware | a hardware row per point, `unsupported` elsewhere | Integrator |
| N48 | run counters only through the kit | n/a: reads no run-counter clock (`RunCounts` are counts) | - |
| N49 | every crossed constructor takes the kit | the six `new` lines (api.txt FACTORIES) each `I: Instruments` | Builder |
| N50 | typed points enum | `OperatorsPoint` (run/types.rs) and its `From` for `PointName`; no `PointName(` outside types.rs | Builder |
| N51 | no point in a per-cell, per-row, per-element or per-token loop | the seven NOT MEASURED lines; points only where step 6 places them | Builder |
| N52 | every part worth swapping injected | SWAPPABLE PARTS equals spec.md section 9 (kernels, stops, compare) | Builder (read) |
| N53 | only edges pick the tools | `grep -rn 'ryo_profile\|profile_tools' .` in the crate prints nothing; `step_clock` left behind | Builder |
| N54 | zero cost off | I8/I11 complete G4–G6 and Off with zero METER | Integrator |
| N55 | per-step point landing-gate line | LANDING GATE lines in step 6 | Builder (read); Integrator measures |
| N56 | brief has its PROFILE item with every label and DONE WHEN | B7 and check-workorders.py plus I13–I16; all commands exit 0 with specified evidence | Builder |
| N57 | a crate taking the kit names `measure` in IMPORTS and MAY IMPORT | sheet IMPORTS and step 6 MAY IMPORT name measure | Builder |
| N58 | no withdrawn profiling design | no `Profile` ledger on the listing; `profiling.py static` silent | Builder |
| N59 | the crate appears in every per-crate measure | I14–I16; exact workload, library, unit, components and raw artifacts per profiling.md §9.2 | Integrator |

## 5. Done when

Run Bash in the candidate root. Run package commands there with the manifest below. I8 requires the verified SDK
replay configuration in REPLAY_GATE_CONFIG (gate-nocopy section 8.1). Keep the same shell for these checks.

```bash
set -euo pipefail
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
SHEETS=$C
CAP=$(mktemp -d)
export C CAP
```

Step 5 builds tests/fixtures/profile/inventory, listing one case directory per run. Each directory contains
query.ryoql, files/, the asserted emitting point names in points, and exact Empty/Proceed counts in stops.json.
Use the restored graphs and kernel fixtures to exercise every reachable prepared word, kernel and bind function,
including the conditional probe, band, adjacency, render and both stop outcomes. The recording test compares their
union with the typed inventory before the profiler reads these files.

The test ledger names each destination runner and its expected case labels or compiler errors. After each successful
table assertion, the test fixture prints OP_CASE, its source path and its case name separated by tabs. The BDD
runner prints OP_SCENARIO and the scenario text after success.

The price, nm and window checks of the Integrator table run at the gate from the crate's worktree against build 139's
images (gate-nocopy.md). `IMG` is `/workspaces/idiomatic-target/operators-landing-images`.

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check --manifest-path crates/ryo/crates/domain/idiomatic-sh-ryo-operators/Cargo.toml -p idiomatic-sh-ryo-operators --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | normalized item inventory agrees; B1, fit.rs and integrated callers check full signatures and bounds | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | every test that reaches no stub body passes | `cargo test --manifest-path crates/ryo/crates/domain/idiomatic-sh-ryo-operators/Cargo.toml -p idiomatic-sh-ryo-operators --no-fail-fast` | none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | clippy is clean | `cargo clippy --manifest-path crates/ryo/crates/domain/idiomatic-sh-ryo-operators/Cargo.toml -p idiomatic-sh-ryo-operators --all-targets -- -D warnings` | passes |
| B5 | one item directory per operator | `find crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators -name item.rs \| wc -l` | prints 34 |
| B6 | one item directory per function | `find crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/collections/functions -name item.rs \| wc -l` | prints 14 |
| B7 | the PROFILE and numbered checks agree | `python3 $C/checks/profiling.py static domain/operators && python3 "$C/checks/check-workorders.py" "$C"` | prints nothing |
| B8 | the 21 contract checks exist and the macros expand to them | `cargo test --manifest-path crates/ryo/crates/domain/idiomatic-sh-ryo-operators-test/Cargo.toml -- --list` | lists all 21 checks; `plan_inputs_cases!` and `resources_cases!` pass for every implementer named in spec 5.5 (each implementer's done-when) |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api --manifest-path crates/ryo/crates/domain/idiomatic-sh-ryo-operators/Cargo.toml -p idiomatic-sh-ryo-operators -sss > /tmp/ryo_operators.api && \
  python3 $C/checks/listing-diff.py ryo_operators /tmp/ryo_operators.api
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row whose destination is in the crate passes against the real crates | see I1 below | reconcile cargo test -- --list with each destination and case table in tests.tsv; fail on a missing case before running every row by name (270 rows: 54 carried, 167 restated, 48 new, 1 dropped); none ignored; the 11 compile_fail doctests fail to compile |
| I2 | allocations do not grow with the cell count N | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --test allocation -- --test-threads=1` | exact warm dhat counts equal at N and 4N; 1,000 and 100,000 cases pass |
| I3 | the bench builds against the listing | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --bench performance --no-run` | exits 0 |
| I4 | the crate imports exactly what its sheet says | `cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --edges normal --depth 1 \| grep -o 'idiomatic-sh-ryo-[a-z_-]*' \| sort -u` | prints the six package names prefixed with idiomatic-sh-ryo- in sorted order |
| I5 | no switch, text dispatch or old fallback is left | see I5 below | prints nothing |
| I6 | no domain trait is held as `dyn` | see I6 below | prints nothing |
| I7 | Tastemaker passes on the crate | `tm check crates/ryo` | passes the step 8 entries with no new violation |
| I8 | paired identity and G1–G6 gates | see I8 below | exits 0; identical receipts and six successful gate rows |
| I9 | G1 instructions | see I9 below | exits 0; total and qualifying shares within +0.2% |
| I10 | G3 allocator calls | see I10 below | exits 0; positive counts within +0.5% |
| I11 | G4/G5/G6 release isolation | see I11 below | exits 0; five plain symbol tables, three twin runs and default install pass |
| I12 | paired window | see I12 below | exits 0; fresh reference floors hold |
| I13 | the crate bench runs at N and 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I14 | capture build and execution evidence | see I14 below | exits 0; each target writes original JSON and raw artifacts |
| I15 | per-library matrix | see I15 below | exits 0; matched images, compilation unit and positive workload samples |
| I16 | real point/tool pairs | see I16 below | exit 0; exact fixture counts and matching raw artifacts |

```bash
# I1: compare qualified names before running, then check exact pass receipts.
test -f crates/ryo/Cargo.toml
ops=(--manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-operators)
cargo test "${ops[@]}" --lib --test allocation --test points -- --list > "$CAP/tests"
python3 "$C/domain/operators/verify-tests.py" "$C/domain/operators/tests.tsv" "$CAP/tests"
# Silent exit 0; destination names and compile-failure fences exist.
cargo test "${ops[@]}" --lib --test allocation --test points -- --show-output --test-threads=1 > "$CAP/results"
cargo test "${ops[@]}" --doc >> "$CAP/results"
cargo test "${ops[@]}" --test bdd >> "$CAP/results"
python3 "$C/domain/operators/verify-tests.py" "$C/domain/operators/tests.tsv" "$CAP/tests" "$CAP/results"
# Silent exit 0; every runner, case, scenario and negative doctest passed, none ignored.
# I5: no VEC_* switch, sw! macro, text slot walk, parameter text pass or text dispatch fallback anywhere.
if git grep -n -E \
  'VEC_OLD_|sw!\(|visit_slots|fn parameters\(|"operator \{other\} not in the step set"|unimplemented functions' -- crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src; then exit 1; else test $? -eq 1; fi
# I6: no reader, store or domain trait held as dyn.
if git grep -n -E 'dyn (PlanInputs|Resources|Prepare|Run|OperatorCatalog|Compare|Kernels|KernelPrepare|Stops)\b' -- crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src; then exit 1; else test $? -eq 1; fi
# I8: shared locked identity, pricing, release, twin and install checks.
bash "$C/domain/operators/price-gates.sh" "$CAP/gate-dir"
# Exit 0 with identical receipts including SDK replay and six passing gate rows.
# I9: inspect the instruction receipt from PRICE_BY_CRATE=1 on the five paired files-mode workloads.
test -s "$CAP/gate-dir"
gate=$(cat "$CAP/gate-dir")
awk -F '\t' '$1=="G1" && $2==0 {ok++} END {exit ok!=1}' "$gate/nocopy.tsv"
# Exit 0. Zero unplaced Ir; total and every non-std share >=1% within +0.2%.
# I10: check the price-malloc-calls.py receipt on those same five workloads.
awk -F '\t' '$1=="G3" && $2==0 {ok++} END {exit ok!=1}' "$gate/nocopy.tsv"
# Exit 0; positive reference/candidate MALLOC totals within +0.5%.
# I11: verify the G4/G5/G6 symbols, clocks and install_g6 receipts from I8.
for row in G4 G5 G6; do
  awk -F '\t' -v row="$row" '$1==row && $2==0 {ok++} END {exit ok!=1}' "$gate/nocopy.tsv"
done
# Exit 0. Five nonempty nm tables (tm, vec, vec_ts, vec_rust, ryo); forbidden G4/G5 sets absent.
# Three metered twins depend on profile, emit METER/clocks and match plain answers. Zero plain METER.
# Default install contains only ryo and has no profiling dependency. Missing binary or nm failure fails.
# I12: verify matched reference and candidate windows with fresh floors.
awk -F '\t' '$1=="G2" && $2==0 {ok++} END {exit ok!=1}' "$gate/nocopy.tsv"
# Exit 0, GATE-COMPARE PASS on all judged cells.
# I14: collect build, crate bench, workload and zero-file profiles separately.
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile crate:ryo_operators --by-crate --observers all --out "$CAP/bench"
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-zero"
done
# Exit 0; each capture has its own by-crate.json and raw artifacts.
# I15: join one workload at a time with its original source receipts.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/$work-zero" ryo_operators
  jq -e '.kinds["P6-samples"].ryo_operators | .unit=="samples" and (.value | type=="number" and .>0)' \
    "$CAP/$work/by-crate.json" > /dev/null
done
# Silent exit 0; positive attributed samples and stacks on each workload; P12 only from its zero-file capture.
# Match P39 bytes to symbols in every linked image, P40 seconds to its actual Cargo compilation unit.
# Reconcile P21 allocator counts, P14 inclusive Ir and calls, zero-I/O P29/P30 and PMU rows to raw artifacts.
# I16: compare original point captures with independent recording-fixture expectations.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
bash "$C/domain/operators/point-captures.sh"
# Exit 0 with exact point/tool triples, closed trace, controlled collection, and byte-identical Off answers.
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `C/domain/operators/build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item that is not in api.txt |
| remove a contract (`Prepare`, `Run`, `OperatorCatalog`, `Compare`, `PlanInputs`, `Resources`, `Kernels`, `Stops`) |
| add a second path or an environment switch; carry any `VEC_*` switch or `sw!` |
| add any Cargo feature |
| dispatch on an operator's name as text |
| hold a reader, a store or a dictionary layer as a `dyn`; make any domain trait `dyn` |
| copy cells out of the store: no owned cell list in a type, no `column_into`, no exception (not even the keyed antijoin's probe keys) |
| import ryoql, plan, language or matching; depend on `globset` or `regex-automata` directly |
| build the kernels, the comparisons, the stops or a store inside `PrepareService` or `RunService` |
| time, count or trace anything outside the injected kit; import `ryo_profile`; build a kit or a tool; keep a step ledger |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| write the derived impls by hand where api.txt tags `[derives: ..]` |
| carry `#[cfg(any())]` or `#[allow(dead_code)]` from a stub-gap step into the real build |
| touch any file outside this crate's folder and the files moves.tsv names |
| use `Option` in a public signature or a bare primitive |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
