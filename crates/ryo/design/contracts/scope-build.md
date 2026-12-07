DEFER
BEADS: ryo-fmx3.1.13.23.5.1 ryo-fmx3.1.13.23.5.2 ryo-fmx3.1.13.23.5.3 ryo-fmx3.1.13.23.5.4 ryo-fmx3.1.13.23.5.5 ryo-fmx3.1.13.23.5.6 ryo-fmx3.1.13.23.5.7 ryo-fmx3.1.13.23.5.8 ryo-fmx3.1.13.23.5.9 ryo-fmx3.1.13.23.5.10 ryo-fmx3.1.13.23.5.11 ryo-fmx3.1.13.23.5.12 ryo-fmx3.1.13.23.5.13 ryo-fmx3.1.13.23.5.14 ryo-fmx3.1.13.23.5.15 ryo-fmx3.1.13.23.5.16 ryo-fmx3.1.13.23.5.17 ryo-fmx3.1.13.23.5.18 ryo-fmx3.1.13.23.5.19 ryo-fmx3.1.13.23.5.20 ryo-fmx3.1.13.23.5.21 ryo-fmx3.1.13.23.5.22 ryo-fmx3.1.13.23.5.23 ryo-fmx3.1.13.23.5.24 ryo-fmx3.1.13.23.5.25 ryo-fmx3.1.13.23.5.26 ryo-fmx3.1.13.23.5.27 ryo-fmx3.1.13.23.5.28 ryo-fmx3.1.13.23.5.29

# Scope of the Ryo build

## 1. Release to build

The coordinator keeps launch closed until the owner lifts the freeze and the inputs pass review. For the
exact contracts revision use the review inventory in SPEC-REVIEW.md and QA-DOCS.md, epic ryo-fmx3.1.13.23.4.178.28.
Children 1-24 review the 24 work orders. Children 25-31 review BUILD and the six launch instructions, 32 the
Tastemaker placements and assets, 33-38 PATTERN, checklist, templates, upgrades, mechanisms and levers, 39-41 the two
gate pages and profiling, 42 this scope, 43 checks and 44 DECISIONS and START. Require the passing review of each
consumed revision before releasing its consumer. scope-review-build.json covers a different snapshot.
Refresh S1-S10 only in the new scope review, using its exact snapshot and receipts.

For all 24 specs, verify each applicable REVIEW-CHECKLIST section 6 line checked by reading, script or stub compile.
Record evidence for each PASS and reasons for inapplicable lines. Build and Tastemaker-on-code rows belong to the
builder and integrator. Every build page must pass Q1-Q7. Require a fresh all-targets, all-features offline compile
with warnings denied for the generated packages, fit tests, SDK wiring and composition probe identified in [BUILD §3](BUILD.md#step-3-build-in-dependency-waves),
and the separate benchmark tool/process probes. BUILD.md section 3 gives the harness.

## 2. Design and flow

Build 139 supplies the reference answers and speed. Take the fastest measured code for each component from its named
revision with all seven upgrades in the initial work. The domain owns table, tree, symbols, relations,
operators, ryoql, plan and programs. Application owns screen, execute and project. Outbound owns language, store,
cache, corpus, scheduler and profile. Nine languages implement the language contract. Inbound owns lint and validate.
The SDK and command line compose the dependencies. The product package installs only ryo. Bead .28 owns the separate
tools/profiler binaries ryo-profile and ryo-profile-alloc. The four-member tools workspace also contains benchmark,
benchmark_contracts and profile_tools. Use PATTERN.md section 6 and the import graph for all placements.

Every crate's api.txt owns its public paths, re-exports, bounds, arguments and results. Items marked SURFACE private
stay behind the crate boundary. benchmarks/api.txt owns the process and tool contracts, and benchmarks/sheet.md
section 5(e) names the product items they consume. Review both in .25. Use the spec, sheet, listing, brief, move and
test inventories,
and the crate's build notes. Each sheet names the files by role.

For injection use the signed shared interface at tools/instrumentation/checks/api.txt (Instruments is Clone + Send + Sync + 'static), domain/table/api.txt
(Tables::Reader is TableRead + Copy where Self outlives the loan, Packed is StoredRead + Send + Sync + 'static).
Stores<P,I> implements StoreFactory; its worker Store<P,I> implements Tables. Preserve both contracts on a store
replacement. The cache and scheduler adapters likewise change in their own crate behind their injected ports.
The complete port methods are in outbound/corpus/api.txt and outbound/language/api.txt. For worker open, scan,
project answers and the fallible kept-call token use application/execute/api.txt, application/project/api.txt and
inbound/lint/api.txt respectively. SDK signatures are in edges/sdk/api.txt. CachePort::keeps is retired
(outbound/cache/api.txt, NO LONGER PUBLIC).

1. The edge composes WorkerPool::over with an Arc of the scheduler port and WorkerCount, or constructs the pool
   from Workers. SDK cache factories return impl KeptRun. Pass at(path) for persistent checks, warm/edit and retained
   batch replay; memory() for reusable SDK, dry-run and ordinary batch replay; off() for one-call and mixed replay.
   Metered reusable and retained callers inject the session kit through memory_with(kit) and at_with(path, kit).
   Linter::instrumented takes languages, pool, kept run, instruments and the session report as its fifth argument.
2. Lint inventories the corpus and unconditionally calls lookup and keep. Preserve M19's answered file-version and
   binding pairs, project populations, admissions, host tables and selection memo between calls. Kept records use the
   cache store; remaining state lives beside Programs in the lint session. Lint parses and lowers each rule. Full
   typed checks explain a lowering refusal. Explicit query validate always checks.
3. Before spread, lint calls share once with all loads. Within that call execute binds and prepares separately
   for each compatible load and language target, keeping its programs and host schema together. Share the records in
   upgrades.md section 4. Remaining worker-local records bind once at first ask and survive across files in FileBuffers.
   Only files reaching a bad pattern fault. Open worker scratch with the job rules, locator and factory-supplied store.
4. For each file walk, screen, fill catalog rows and run the surviving programs. Python declares indent-region and
   Rust declares mention. Supply each through the named-relation path to surviving programs, with partials separate.
   Pack handovers and run project with mutable closed populations. Lint validates the reuse proof at storage,
   reports the round and returns findings. See dataflow.md sections 7.1 (query), 7.2 (lint) and 7.3 (replay).
5. A tenth language adds its own crate, language placement and CLI dependency. The generated private connections
   list calls each provider's register(kit.clone(), &mut registration). The CLI registrar pairs provider metadata
   and its typed worker opener before erasure, indexed by LanguageNumber. CLI replay owns its registration locally.
   Each crate's tests and probes cover only itself, with local mocks of other crates' production traits. No crate
   exports test code, declares a test-only feature or consumes another crate's test code or test inputs.

## 3. Delivery and evidence

Use the [ordered PR table and replay checkpoints](BUILD.md#pull-requests-one-per-work-order-stacked)
for each of the 29 work orders. The shared [replay contract](profiling.md#replaycase-and-the-shared-runner)
defines the crate-only, real-input run and its matching whole-program profile. Record the isolated proof with
the owning PR and the integrated proof with .26.

1. Prep .1 and .29 merge pinned main into claude/ryo-tree, prove the full product pin and deliver the released
   placements and contract CI, and open draft PR 0. The steward supplies fresh merged versions, roles fixtures and
   the three profile template changes first. Validate both complete manifests and record actual totals and individual
   rule plants, including the allowlist. The benchmark root entries and lock land with .25. See
   builds/1-prep-branch.txt.
2. .2 updates the same PR with its four named test fixes. Require exactly one passing test per invocation and the
   scaffold isolation and pinning checks in builds/2-prep-tests.txt. Empty the failure allowance when all four pass.
3. Apply the [crate PR landing gate](BUILD.md#22-landing-a-crate-pr) on the actual head before stacking a dependent implementation.
   Use BUILD.md's waves and PR stack. One builder owns each crate, with one work order covering the nine languages.
   At most five builders work at once. Start a wave only after the preceding wave passes. Only the coordinator
   changes shared contracts through the ledger. Resolve the S1 table proof before releasing affected builders.
4. One integrator joins PRs 1-24 on claude/ryo-tree-integration in /workspaces/ryo-build/integration. Review changed
   paths against the union of moves.tsv, coordinated workspace moves and the applicable upgrade rows. Coverage spans
   13,717 build-139 Ryo paths and eight Tastemaker paths (13,725 total). Check real dependencies, tests, listings
   and crate benches at every wave. Queue every later-input row with its producer. Before the first image require
   planted, revision-aware gate repairs on both layouts. Run short-check on the committed integration worktree once
   all four images exist. Require identity and twelve equal workloads. Retire old roots only after all moves and
   consumers join. Check tracked paths and workspace membership using builds/26-integrate.txt I6. At handoff the
   queue of .26 checks is empty, including the collector, CLI, profiler, image, replay and full-workspace checks.
5. Gate .27 measures the same SHA, records its six replay cells, G1-G6, D2, S1/S6/S7 and the seven upgrade results.
   Keep the 7.3% live Root hold pending until the paired candidate-linked product check at the original worker count
   returns equal SARIF and at most 35,393,101,848 Ir. Require G6's default install, dependency, feature, source and
   positive
   controls. Only the passing integrated SHA goes in PR 25 into claude/tm-one-path. The owner merges.

### Behaviour checked at integration

- For the README query in outbound/profile/tests.tsv rows 17-19, the profiler writes its own miniature Rust packages.
  Compare piped stdout (header and four tab-separated rows including final LF) and status 0 across ryo, ryo-profile
  and the allocator profiler. Meter and clock diagnostics go to stderr after completion. Check the default product
  under gate-nocopy G6 and edges/cli/brief.md. Verify removed commands in edges/cli/tests.tsv row 94.
- Check host scheduler, active worker count and injected recording kit in edges/sdk/tests.tsv rows 69-71.
- Run each metered main directly with its fixed factory::on(TraceFile(..)) composition. The reader takes counts from
  CHECK_SESSION live and timings from CHECK_SESSION clocks. Compare prep, read_parse, first, second, project, assembly
  and signed admission with build 139 on the same input. Retain bound_proofs and worker_cpu. Reject missing, duplicate
  or malformed fields. Plain images use InstrumentsOff, zero legacy timing fields and no clocks line. Before gate
  measurement plant live zeros plus positive clocks and negative admission. Require both to parse with the right
  signs and sources (benchmarks/tests.tsv rows 405, 408 and 443).

From the integrated repository root run the profiler's own three process cases. Each creates its local scene at the
relative path used in the public README example and checks stdout, exit status and profiler diagnostics.

```bash
# The profiler owns the query inputs and expected output.
cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --locked --offline --release --test profile
```

Require the three named cases in outbound/profile/tests.tsv rows 17-19 to execute and pass.

## Domain package test acceptance

At each domain build step select the current domain role placement and compare the whole
package with its [closed inventory](PATTERN.md#closed-domain-package-inventory). Use the
target paths in its first tree and its explicit test-migration table. Source revision,
path and range columns retain their historical meaning. A mixed source range can appear
twice when its state and its operations go to different roles; carry each part once.


For every domain PR, place package-level contract and allocation cases under `tests/suites/<subject>/`
and replay cases under `benches/suites/<concept>.rs`. The Cargo entry points remain in `tests/` and
`benches/`. The [domain test suites](PATTERN.md#domain-test-suites) define the roles for tests, support
and fixture manifests. Keep source-local unit tests and native UI or BDD harnesses with their existing
assertions. When migrating an older work order, carry its named cases, inputs, expected answers and bounds
to the new locations. The migration crosswalk at the top of each linked domain spec governs the target
paths and command names wherever an older brief, sheet or inventory still uses the previous destination.
Keep the original revisions, source paths, predicate names and expected results for traceability. Update
the destination columns and command consumers when implementing the migration.

1. **Prep (PR 0).** Resolve the domain TM placement and prove the layout against clean and deliberately
   broken examples. Use the [domain test placement](tm-entries.md#domain-test-placement) for the controls.
2. **First shipped domain package (table, PR 2).** Compile and run the applicable contract and allocation targets
   separately. These contain ordinary Rust `#[test]` functions. Run the shared runner's report/parser
   regression in its own dev-tooling package. Table only depends on that tooling for development.
3. **Remaining domain PRs (3–9 in [the build order](BUILD.md#step-4-integrate-and-gate-each-wave)).** Apply the same placement to symbols, tree, relations, operators, ryoql, plan and programs, in that order.
   The work order determines which subjects have contract cases and which have allocation guarantees.
   Use the existing PR table for each package's concrete workload. Exercise each native harness separately.
4. **Integration (.26).** For each domain join, compare Cargo's discovered tests and actual passing names
   against the required cases in the crate's tests.tsv. Reject an empty run or a suite Cargo never reached.
   Run each profiled allocator case in a fresh process, or serialize with a verified fresh counter per case.
   When validating an individual invocation, use the exact libtest name and require one test to pass.
   Keep the existing checks on measured blocks, bytes, growth and final product performance.

The Ryo CI `check` group runs `domain-layout` and `domain-suites`. To reproduce the runtime
check from this workspace, run `python3 scripts/verify-domain-suites.py`; add
`--package idiomatic-sh-ryo-table` for one joined crate. It reads the package’s independent
`tests.tsv`, checks Cargo discovery and verifies passing case names, including the subject and
role in each native module path. Each allocation case gets a fresh process. Ordinary unit tests,
named rows of a case table, compile-fail doctests, BDD scenarios and UI diagnostics retain their
respective runners. For a restated unit predicate whose source name differs, record its Cargo
name in the inventory’s `cargo_case` column. The fixture check compares the work-order paths,
manifest roles and SHA-256 digests before running a suite.

From `crates/ryo/tmp`, the table owner runs both integration targets and the performance target.

```bash
cargo test --locked -p idiomatic-sh-ryo-table --test contracts
cargo test --locked -p idiomatic-sh-ryo-table --test allocations -- --test-threads=1
cargo bench --locked -p idiomatic-sh-ryo-table --bench performance
```

## Crate PR landing gates

Verify the exact crate PR head before stacking a dependent implementation. From the package directory (or `crates/ryo/tmp`), run the package checks below with each work order’s applicable toolchain and lockfile.

```sh
cargo fmt -p "$pkg" -- --check
RUSTFLAGS=-Dwarnings cargo check --locked --offline --all-targets --all-features -p "$pkg"
cargo clippy --locked --offline --all-targets --all-features -p "$pkg" -- -D warnings
cargo test --locked --offline --all-features --no-fail-fast -p "$pkg"
```

Run the applicable unit, integration, doc, native UI/BDD and isolated allocation tests. Run the package's
real-data replays and compare the checked answers and costs on the same capture. Run the full Tastemaker
check scoped to the package and all other applicable lints from [BUILD §5](BUILD.md#5-done-when). Record commands, revision,
results and remaining findings.

When a Rust declaration uses `#[must_use]`, put the reason at the declaration, for example
`#[must_use = "Dropping the guard releases the lock."]`. The compiler shows this message to
the caller. Tastemaker's `idiomatic.ryo/must-use-reason` checks the built-in attribute on
all Ryo package source and test targets, including attributes inside `cfg_attr`. It requires a
string literal containing a non-whitespace character after Rust decodes it. A raw string is
valid. Macro expressions such as `concat!(…)` and `include_str!(…)` must be replaced by the
literal reason. Tastemaker checks written attributes before macro expansion. Review checks that
the reason explains the consequence of ignoring this particular result.

Every ignored test states why it is skipped. Clippy's `ignore_without_reason` checks bare
`#[ignore]`. Tastemaker's `idiomatic.ryo/nonblank-ignore-reason` rejects an explicit empty
or whitespace-only string, including one inside `cfg_attr`.

When a public contract changes, compile every already migrated consumer affected by that contract
against the same stack head. Run the affected contract tests. Apply fixes and repeat the gates on
the new revision. A package passes when all applicable checks pass and findings are resolved.
An unchanged baseline count or a passing replay accounts for only the check it measures.

At the first stack head that links the whole engine, run the integrated program on the pinned
real corpus. Verify its outputs and that the profiling kit reaches the declared component
points. The package gates provide feedback as each crate lands; the integrated run verifies
the linked path across crate boundaries.
