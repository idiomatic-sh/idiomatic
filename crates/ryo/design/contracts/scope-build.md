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
with warnings denied for the 32 generated packages, including fit tests, SDK test wiring and composition probe,
and the separate benchmark tool/process probes. BUILD.md section 3 gives the harness.

## 2. Design and flow

Build 139 supplies the reference answers and speed. Take the fastest measured code for each component from its named
revision with all seven upgrades in the initial work. The domain owns measure, table, tree, symbols, relations,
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
