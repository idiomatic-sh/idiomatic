# Build the new Ryo tree

BEAD: ryo-fmx3.1.13.23.5            WORKTREE: /workspaces/ryo-build/integration
BRANCH: claude/ryo-tree-integration            PR BASE: claude/tm-one-path
CRATE: crates/ryo (every crate of the new tree; contracts folder C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts, published at `crates/ryo/design/contracts/` on branch
`claude/ryo-contract-sheets`, draft PR #71)

This page is the brief for the whole build: what the builders and the integrator do, in order, and the rules they share.
The coordinator releases reviewed work orders before construction. Each crate's own brief
(`<folder>/<crate>/brief.md`) holds that crate's specifics.

**What the build is for.** The build moves the Ryo code that exists into the agreed tree: small crates that each own
one thing behind a contract, with every dependency handed in. It has three goals:

- Keep the performance gains. Take the fastest measured way from each build or fork from the first implementation.
- Keep the Python Ruff, TypeScript Oxlint and Rust Clippy benchmarks and their scored answers.
- Make performance work local to one crate behind its contract, with measurement injected.

**How a difference from build 139 is judged.** Structure, names, named types and injected dependencies are the move.
A changed mechanism needs a non-REVERT fate in mechanisms.md, an Accepted, Settled or Measured decision in the crate's
spec.md section 10, owner words or a cited measurement. A Made row can settle structure or describe the code's way.
Preserve answers and performance. D7 overrides a prior mechanism only for the parts named in upgrades.md.
A contract that cannot carry the moved code returns to its owner through section 6.

## 0. Beads and release

Build epic ryo-fmx3.1.13.23.5 assigns its children in the PR table below. .26 integrates and .27 judges PR 25.
Before prep or launch the coordinator verifies the exact input revision against [scope-build.md](scope-build.md)
and [SPEC-REVIEW.md](SPEC-REVIEW.md). Review epic ryo-fmx3.1.13.23.4.178.28 includes children 1-24 for crates, 25 for
this brief, 26-31 for launch instructions and 32-44 for assets and shared documents. Require owner freeze release,
a PASS for all applicable before-build checklist lines and Q1-Q7 for each build document. Record why any line is
inapplicable. Code and Tastemaker-on-code lines remain in each builder's or integrator's done-when.

### Cargo selection during the refactor

The released CLI, SDK, language providers and their release jobs use `crates/ryo/Cargo.toml`.
Each built refactor package sets `package.workspace` to `crates/ryo/joined`. That virtual manifest
lists the work orders integrated so far and their local development dependencies. Cargo commands
run from a package directory automatically use its owning lock. For a whole refactor-project
check, run from `crates/ryo/joined` or pass `--manifest-path crates/ryo/joined/Cargo.toml`.
The two Asymptote entries `joined-build` and `joined-lints` run these workspace gates.
The domain suite gate checks actual membership, local dependency ownership, shared package metadata,
lint levels, shared dependency pins and compiler profiles. Each workspace owns its version until
cutover, so release-plz can publish the existing product independently. Work order .26 changes the release entry point
once the CLI, SDK and all remaining product packages are integrated and the final gate passes.

## 1. Inputs

Read the assigned spec, sheet, api.txt, brief, moves.tsv, tests.tsv, PATTERN.md section 6, this page and the
applicable upgrade sections. Use REVIEW-CHECKLIST.md section 6 for A-N. DECISIONS.md gives the generated state
summary. Binding decisions D1-D8 govern first-ask binding, language-owned relations, lint lowering, caching,
profiler packaging, the SDK session report, upgrades and crate-local tests respectively. See scope-build.md for
their composition.
tm-entries.md section 5.15 records 90 fixes and two retained decisions. Before prep, reconcile both retained cases
against the resolved rule versions, including execute's hot-path generic and lint's environment bound. Require
clean checks and refusal plants on the actual placements. A decision cannot excuse a rule violation.

Run shell blocks in Bash. Use the work order's checkout unless another root is named. Bind these paths in each shell:

```bash
# Evidence inputs shared by builder, integration and gate commands.
P=/workspaces/ryo-poc-evidence/next/build/ports
C=$P/stage2/contracts
S=$P/../one-engine/scripts
G=$P/../tm-int/scripts
```

## 2. Success criteria

- **Identity and parity.** .27 requires identical findings on twelve workloads. Separately assert Ruff 12770/13167,
  Oxlint 2644/2687 and Clippy 1015/1015 against frozen expectations. These are 16,869 scored cases. Keep the pack
  inventory separate until the benchmark owner reconciles it to those populations.
- **Bar table.** Follow builds/27-gate.txt for gate-window.py and gate-compare.py, fresh self floors and both arms.
  Compare medians of three alternating passes in the same quiet window. Relative cells allow reference times
  (1 + NF). Store allows reference bytes plus the workload's byte spread. Peak heap is measured in MiB.
  Each cell also passes only at or under its target in the table below; build 139 is the floor, not the target.
  One worker runs on CPU 4 and ten on CPUs 0-9. Reject unmatched masks; the window harness uses CPUs 4-9.
- **Instructions and allocations.** G1 allows +0.2% total and individually for non-std crates contributing at least
  1% of that workload's reference Ir. Smaller crates count in total. G3 allows +0.5% allocator calls. Run both on
  fastapi, dagster, hono, ripgrep and Root. See .26 for the pricing commands and .27 for Root retention.
- **Default binaries.** G4 and G5 check each named artifact's nonempty symbol table with metered positive controls.
  G6 checks default install, normal dependency graph, sources, features, single binary and separate profiler.
- **Crate work.** All applicable checklist IDs pass with evidence. Every inapplicable ID has a cited reason, and
  zero IDs fail or lack a disposition. Run the brief's builder and integration rows at their specified checkpoints.
- **Upgrades.** Each of upgrades.md sections 1-7 lands from the start with its established gain. The integrator records
  both arms and the effect on each target cell. Only sections 2.6, 5.6, 6.6 and 7.6 permit a measured remainder.
  Record section 3.6 diagnostic figures separately from any shortfall against a target.
  Keep the 7.3% live Root hold pending until a paired candidate-linked Tastemaker product check at the original
  worker count yields identical SARIF and at most 35,393,101,848 candidate Ir. SDK replay supplies its own gate cells.
- **Open measurements.** Use the full open-items table and section 8.9 of gate-outcome.md. S1 belongs to table proof
  bead .4.121 before affected work. Each crate's landing report owns S6. The integrator measures S7 on its lane.
  The coordinator supplies replay self-floors before .27. Figures with no measured target receive no performance credit.
- **Tastemaker.** Run the pinned product suite including scaffold. Use the SDK replay for the six judged replay cells;
  the live product's warm, one-edit and kept-store cells require its subsequent SDK migration.

Targets: the fastest figures on record, cold, start-up included (the owner's bar, bead ryo-fmx3.1.16; CPU, wall and
peak from `build/workers/one-shard/runs/window-1795529141708301339.md` in the evidence repository). The gate passes a
cell only at or under its target, as the median of three passes in its quiet window.

| Workload | CPU 1 (s) | Wall 10 (s) | Peak heap MiB | Warm ms | Edit ms | Startup ms |
|---|---|---|---|---|---|---|
| dagster | 9.53 | 1.73 | 288 | 50 | 228 | 74 |
| Django | 4.61 | 0.91 | 271 | 32 | 177 | 74 |
| pandas | 6.14 | 1.16 | 268 | 30 | 177 | 74 |
| fastapi | 0.86 | 0.28 | 179 | 19 | 122 | 74 |

### 2.1 Domain package test acceptance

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
2. **Measure and table (PRs 1 and 2).** Compile and run the applicable contract and allocation targets
   separately. These contain ordinary Rust `#[test]` functions. Run the shared runner's report/parser
   regression in its own dev-tooling package. Table only depends on that tooling for development.
3. **Remaining domain PRs (3, 4, 9, 10, 11, 13 and 16).** Apply the same placement to each package.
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

From `crates/ryo/joined`, the table owner runs both integration targets and the performance target.

```bash
cargo test --locked -p idiomatic-sh-ryo-table --test contracts
cargo test --locked -p idiomatic-sh-ryo-table --test allocations -- --test-threads=1
cargo bench --locked -p idiomatic-sh-ryo-table --bench performance
```

### 2.2 Landing a crate PR

Verify the exact crate PR head before stacking a dependent implementation. From the package directory (or `crates/ryo/joined`), run the package checks below with each work order’s applicable toolchain and lockfile.

```sh
cargo fmt -p "$pkg" -- --check
RUSTFLAGS=-Dwarnings cargo check --locked --offline --all-targets --all-features -p "$pkg"
cargo clippy --locked --offline --all-targets --all-features -p "$pkg" -- -D warnings
cargo test --locked --offline --all-features --no-fail-fast -p "$pkg"
```

Run the applicable unit, integration, doc, native UI/BDD and isolated allocation tests. Run the package's
real-data replays and compare the checked answers and costs on the same capture. Run the full Tastemaker
check scoped to the package and all other applicable lints from section 5. Record commands, revision,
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

## 3. Steps

### Step 1. Prepare the branch

Follow builds/1-prep-branch.txt P1-P4 and builds/29-pin-tastemaker.txt. Merge f4ae3bd802 into the build-139 prep
branch. Verify both parents, all fourteen pin entries, the graph and locked builds. Consume reviewed merged assets in
fresh project 0.3.7 and rust 0.1.18. Keep the occupied versions. Resolve both manifests with complete definitions,
roles fixtures and version-specific plants. The steward supplies the three profile template changes before acceptance.
Install the complete reviewed contracts, root Vale assets, tools and CI history before checking the clean checkout.
Before shipping a measured domain consumer, validate the three idiomatic.ryo injection, composition and purity rule assets and
their clean and refusal cases, including renamed, inherited and target-specific normal declarations. Resolve
both manifests and verify the selected versions in the lock.
Prep owns the Ryo placements and lock; benchmarks owns the repository-root benchmark entries. Workspace move rows:

```tsv
2a207464c	crates/ryo/tastemaker.toml		crates/ryo/tastemaker.toml	rewritten	Ryo placements (tm-entries.md 5.4-5.13)
2a207464c	crates/ryo/tastemaker.lock		crates/ryo/tastemaker.lock	rewritten	resolve all placements after asset delivery
```

### Step 2. Repair the four tests

Use builds/2-prep-tests.txt P5-P6 in the same checkout. Require each exact test to execute once and pass. Prove
the Tastemaker scaffold builds and checks its generated language from a Tastemaker-owned scene in an empty directory.
Use only that test's locks and inputs. Update PR 0 with the tested SHA. Empty the allowance before the first gate image.

### Step 3. Build in dependency waves

Complete the tooling foundations and shared consumer-contract checks in the stack table, then build the eight engine domains in their recorded order. Each green package supplies the real predecessor. Assign each crate one builder; the languages order covers nine packages. Cap active
builders at five. Start from .2's tested prep SHA in the worktree and branch named by the brief. Carry its measured
upgrades in the first implementation. Require the S1 receipt (gate-outcome.md section 8.9) before releasing work
whose listing names a ryo_table type. On failure return the exact interface and measurement to the coordinator.

Use the migrated dependencies on the actual PR base for package acceptance under [§2.2](#22-landing-a-crate-pr).
Generate stubs of pending interfaces separately to verify that the frozen listings compose. From the builder
checkout use a private scratch directory:

```bash
# Generate 30 product stubs and the composition probe; instrumentation is a real external package from this contracts revision.
set -euo pipefail
scratch=$(mktemp -d)
git show 2a207464c:crates/ryo/Cargo.lock > "$scratch/Cargo.lock"
STUB_LOCK="$scratch/Cargo.lock" python3 "$C/checks/stub-workspace.py" "$C" "$scratch/out"
(
  cd "$scratch/out"
  cargo metadata --offline --no-deps --format-version 1 > "$scratch/meta.json"
  # Compare the signed package identities, including the nine concrete language providers.
  {
    for listing in "$C"/{domain,application,inbound,outbound,edges}/*/api.txt; do
      awk '/^# [^ ]+  *library / { print $2; exit }' "$listing"
    done
    sed -n '1s/.*(one listing for the nine: \(.*\))/\1/p' "$C/languages/api.txt" |
      tr ',' '\n' | sed 's/^ *\(.*\)/idiomatic-sh-ryo-\1/'
    echo idiomatic-sh-ryo-probe
  } | sort > "$scratch/expected-members"
  jq -r '.workspace_members as $members | .packages[] |
    select(.id as $id | $members | index($id)) | .name' "$scratch/meta.json" |
    sort | diff - "$scratch/expected-members"
  mapfile -t packages < <(jq -r '.packages[].name' "$scratch/meta.json")
  for pkg in "${packages[@]}"; do
    RUSTFLAGS=-Dwarnings cargo check -p "$pkg" --offline --all-targets --all-features --target-dir "$scratch/target"
  done
)
```

Require 31 workspace members including the probe, all fit targets, SDK test composition, no errors or warnings.
Benchmark process/tool probes run separately as benchmarks/brief.md specifies. In the isolated builder harness
use absolute paths to generated dependencies, the pinned lock, build-139 toolchain and inherited Rust/Clippy lints.
D8: Each crate's tests and fit.rs probes cover only that crate, using local mocks of other crates' production traits.
A fit probe checks the crate's own listing composes. No crate exports test code or has a Cargo feature for tests,
including fixtures. No crate consumes another crate's test code or test inputs. Keep cases, fakes and helpers private.
One coordinator releases the next wave only after the integrator's wave gate passes. No builder negotiates changes
directly with another. Within the last wave CLI joins before the benchmark and profiler tool assembly.

| Wave | Work orders | Beads |
|---|---|---|
| Foundation | reviewed design, repository ownership, instrumentation, recorder, Ryo benchmark, Ryo profiler | .30.1–.30.6 |
| 1 | domain/table, domain/symbols, domain/tree, domain/relations, domain/operators, domain/ryoql, domain/plan, domain/programs, one green PR each | .4, .6, .5, .7, .8, .9, .10, .11 |
| 2 | outbound/store, outbound/cache, outbound/scheduler, outbound/profile | .16, .17, .19, .28 |
| 3 | outbound/language, outbound/corpus, languages (nine packages) | .15, .18, .20 |
| 4 | inbound/validate, application/screen, application/execute, application/project | .22, .12, .13, .14 |
| 5 | inbound/lint, edges/sdk and edges/cli | .21, .23, .24 |
| 6 | integrated benchmark images, collector wiring and the release gate | .25, .26, .27, .28 |

### Step 4. Integrate and gate each wave

One integrator runs builds/26-integrate.txt. Start the integration branch at prep. Use the PR order below inside
each wave. In wave 5 stage outbound/language first for its consumers. Land it and all nine providers together
at the wave gate after PR 15. Before rebasing, review the branch scope against its moves, applicable workspace rows
and upgrade rows.
At each wave join, repeat the [crate PR gates](#22-landing-a-crate-pr) for affected packages and compiled consumers
on the joined revision. Restack dependent PRs after each lower fix. Explicitly enumerate only joined product members. Keep unconverted
source available until every staged move is reconciled. Run available real-dependency tests, listing, BENCH and
workspace checks at each wave. Track deferred IDs with their required artifact and producing join. Close the wave
only when all currently runnable rows pass and later-input rows have an assigned checkpoint.

```tsv
2a207464c	crates/ryo/Cargo.toml		crates/ryo/Cargo.toml	rewritten	joined product members and linter bench members
2a207464c	crates/ryo/Cargo.lock		crates/ryo/Cargo.lock	rewritten	resolve for joined members offline
2a207464c	crates/ryo/release-plz.toml		crates/ryo/release-plz.toml	rewritten	published product crates only
```

Set the SDK workspace listing to crates/edges/idiomatic-sh-ryo-sdk/api.txt. Update the merged Tastemaker inputs,
release workflow and both CI expectations. Before the first image the coordinator assigns gate preparation to the
gate-script owner: repair the two layouts, locks, identity, replay cells, Root pricing and diagnostics; require the
positive and negative plants in .26. Run short-check only after all four images exist. Assemble tools/profiler with
benchmark, benchmark_contracts and profile_tools after CLI and benchmarks. Keep standalone images separate.
At final join perform I6, all queued image, CLI, profile and collector checks, and full workspace checks.
Hand off the exact clean integration SHA, receipts and manifests with zero pending .26 rows.

### Step 5. Judge the integrated revision

Run builds/27-gate.txt from /workspaces/ryo-build/integration. Measure benchmark I8 and judge I9 on
claude/ryo-tree-integration.
Record the cell evidence. A failed cell returns to its owning PR and .26. Only the passing commit becomes PR 25.

### Pull requests: one per work order, stacked

Bead suffixes refer to build epic ryo-fmx3.1.13.23.5. Native GitHub stack [#79](https://api.github.com/repos/idiomatic-sh/idiomatic/stacks/79) retains the existing PR URLs. Each draft PR gives its brief, results, checklist, neighboring
PRs and joined SHA. .26 maintains the stack. The owner alone merges PR 25 into claude/tm-one-path.

| PR | Assignment | Bead | Head | Base | Replay and profiling proof |
|---|---|---|---|---|---|
| 0 | prep | .1, .2, .29 | `claude/ryo-tree` | `claude/tm-one-path` | .1 fixes both source-role mappings and stages the reference capture procedure. .29 pins the TM release that checks them. .2 runs the three replay refusal plants and the separate domain suite placement and wiring controls, then restores the passing fixtures. |
| 1a | [Ownership design](https://github.com/idiomatic-sh/idiomatic/pull/77) | .30.1 | `claude/ryo-tooling-ownership-design` | `claude/ryo-tree` | Review the dependency directions and staged gates. |
| 1b | [Global Cargo ownership policy](https://github.com/idiomatic-sh/idiomatic/pull/78) | .30.2 | `claude/ryo-tooling-ownership-policy` | `claude/ryo-tooling-ownership-design` | Exercise aliases, local edges, registry/Git provenance and cold-cache controls. |
| 1c | [Independent instrumentation](https://github.com/idiomatic-sh/idiomatic/pull/73) | .30.3 | `claude/ryo-tree-measure` | `claude/ryo-tooling-ownership-policy` | Package the real archive, compile the external scanner, sign the interface and compare bare/Off instructions and allocations. |
| 1d | [Optional generic recording](https://github.com/idiomatic-sh/idiomatic/pull/80) | .30.4 | `claude/ryo-global-recorder` | `claude/ryo-tree-measure` | Verify thread nesting, logical counters, outcome totals and abandoned spans under the opt-in feature. |
| 1e | [Ryo benchmark tooling](https://github.com/idiomatic-sh/idiomatic/pull/81) | .30.5 | `claude/ryo-benchmark-foundation` | `claude/ryo-global-recorder` | Verify typed replay and the independent Django span in the Ryo joined workspace. |
| 1f | [Ryo profiler tooling](https://github.com/idiomatic-sh/idiomatic/pull/82) | .30.6 | `claude/ryo-profiler-foundation` | `claude/ryo-benchmark-foundation` | Verify the CLI, worker handoff, digest, count values and isolated clocks on the same capture. |
| 1g | Shared product conformance and fit support | .30.9 | `claude/ryo-consumer-contracts` | `claude/ryo-profiler-foundation` | Keep product dossiers, declared dependencies, per-domain suites and aggregate profiling requirements consistent. Verify the independent library and both Ryo tools retain their isolated gates before integrating table. |
| 2 | [domain/table](domain/table/spec.md) | .4 | `claude/ryo-tree-table` | `claude/ryo-consumer-contracts` | .4 captures a real Django index build on the pinned reference and delivers the crate-owned fixture. From a clean checkout, build table and its dependencies only. Reproduce row IDs and compare reference/candidate cost for the same keys. Run the table contract and allocation binaries independently, including the four/five-cell row-key check. Retain the typed build point for the integrated check. |
| 3 | [domain/symbols](domain/symbols/spec.md) | .6 | `claude/ryo-tree-symbols` | `claude/ryo-tree-table` | .6 replays a captured token sequence through the symbol service and verifies the resulting word IDs. Time per-token calls in batches. |
| 4 | [domain/tree](domain/tree/spec.md) | .5 | `claude/ryo-tree-tree` | `claude/ryo-tree-symbols` | .5 restores real file contents and location requests. Verify the tree service returns the captured locations. |
| 5 | [domain/relations](domain/relations/spec.md) | .7 | `claude/ryo-tree-relations` | `claude/ryo-tree-tree` | .7 restores catalog requests and verifies their relation descriptors. Measure hot scalar requests in a batch. |
| 6 | [domain/operators](domain/operators/spec.md) | .8 | `claude/ryo-tree-operators` | `claude/ryo-tree-relations` | .8 restores a real operator input and worker scratch, verifies result rows, and proves the same kit reaches table index construction. |
| 7 | [domain/ryoql](domain/ryoql/spec.md) | .9 | `claude/ryo-tree-ryoql` | `claude/ryo-tree-operators` | .9 replays parsing and checking on captured rule text and verifies the results or diagnostics. |
| 8 | [domain/plan](domain/plan/spec.md) | .10 | `claude/ryo-tree-plan` | `claude/ryo-tree-ryoql` | .10 replays lowering and planning from captured inputs and checks the resulting plan against the recorded result. |
| 9 | [domain/programs](domain/programs/spec.md) | .11 | `claude/ryo-tree-programs` | `claude/ryo-tree-plan` | .11 restores the actual rule load and binding inputs and verifies the prepared result. |
| 10 | outbound/store | .16 | `claude/ryo-tree-store` | `claude/ryo-tree-programs` | .16 replays store services with the captured worker share and table state. Verify results and that a measured index build receives the store kit. |
| 11 | outbound/cache | .17 | `claude/ryo-tree-cache` | `claude/ryo-tree-store` | .17 exercises each concrete cache adapter with recorded keys and starting state. Verify hit/miss and retained data. |
| 12 | outbound/scheduler | .19 | `claude/ryo-tree-scheduler` | `claude/ryo-tree-cache` | .19 exercises each scheduler implementation with a recorded job set and worker configuration. Verify jobs and outcomes and retain the worker count with the reading. |
| 13 | outbound/profile | .28 | `claude/ryo-tree-profile` | `claude/ryo-tree-scheduler` | .28 supplies real collector adapters. Run an isolated case with the applicable tools and validate outputs and documented host refusals. Queue process checks until profiler assembly after CLI. |
| 14 | outbound/language | .15 | `claude/ryo-tree-language` | `claude/ryo-tree-profile` | .15 replays the applicable linked-language roles and verifies the ordered observations at the provider boundary. |
| 15 | outbound/corpus | .18 | `claude/ryo-tree-corpus` | `claude/ryo-tree-language` | .18 replays inventory and corpus reads through their concrete adapters and verifies files and bytes for the pinned corpus. |
| 16 | languages | .20 | `claude/ryo-tree-languages` | `claude/ryo-tree-corpus` | .20 runs each of the nine providers against its own pinned real source input through its language placement and existing provider target. Preserve production forwarding through the language contract. |
| 17 | inbound/validate | .22 | `claude/ryo-tree-validate` | `claude/ryo-tree-languages` | .22 drives the validate use case with its recorded inputs and verifies diagnostics, including their order. |
| 18 | application/screen | .12 | `claude/ryo-tree-screen` | `claude/ryo-tree-validate` | .12 exercises the screen use case and its service separately. Compare recorded decisions for the same file and rules. |
| 19 | application/execute | .13 | `claude/ryo-tree-execute` | `claude/ryo-tree-screen` | .13 runs scan and each covered service independently, including private roles through the optimized package test harness. Demonstrate scan orchestration and the screening pass on the captured file. |
| 20 | application/project | .14 | `claude/ryo-tree-project` | `claude/ryo-tree-execute` | .14 replays the cross-file use cases with recorded handovers and verifies project results. |
| 21 | inbound/lint | .21 | `claude/ryo-tree-lint` | `claude/ryo-tree-project` | .21 replays lint orchestration with recorded session state. Check the kit handed down the real lint pipeline at integration. |
| 22 | edges/sdk | .23 | `claude/ryo-tree-sdk` | `claude/ryo-tree-lint` | .23 tests the default and instrumented SDK compositions. Use a recorder to verify forwarding through a real session. |
| 23 | edges/cli | .24 | `claude/ryo-tree-cli` | `claude/ryo-tree-sdk` | .24 runs the plain CLI and metered command composition on the same pinned workload. Compare findings and check which root selected the kit. |
| 24 | benchmarks | .25 | `claude/ryo-tree-benchmarks` | `claude/ryo-tree-cli` | .25 joins the shared collector to the metered process and crate runner. Link runs by corpus revision, fixture digest and expected production point. Reuse the distinct allocator and hardware evidence procedures. |
| 25 | integration | .26 | `claude/ryo-tree-integration` | `claude/tm-one-path` | .26 reruns crate proofs at each join and the pinned metered Django run on the final SHA. .27 judges that same SHA against the existing bar and identity gates. |

### The benchmarks that prove the code

Use the BENCH target and lock in each brief. Languages use the provider target in benchmarks/provider/bench.rs.
Run the crate's measured operations with fixtures at matched N and 4N, check both sizes against the lock and compare
growth. The integrated images supply the release verdict on cross-revision cost. The parity, twelve-workload identity, allocator,
instruction, bar-table and retention checks have distinct receipts in .26 and .27.

### Isolated replay and the whole-program run

Follow the [shared replay contract](profiling.md#replaycase-and-the-shared-runner) at each stack checkpoint above.
Domain and nu-hex builders apply the [three TM checks](tm-entries.md#10e-component-replays) to each covered
implementation file. Domain replays use `benches/suites/<concept>.rs` under [§2.1](#21-domain-package-test-acceptance).
The provider, SDK, CLI and tool packages retain their own placements, workloads and process checks.

1. The package owner captures a production boundary on the pinned reference engine before its implementation moves.
   Commit the fixture or its reproducible pinned artifact reference and digest with the owning package. Record the engine
   and corpus revisions, settings, ordered inputs, initial state and expected results. A clean package checkout with
   those artifacts can replay the case independently of the capture producer and the full engine.
2. The package's performance target invokes the shared runner. At PR 2, run the following from the Ryo
   workspace in a clean checkout. Inspect all normal, build and dev dependencies that Cargo resolves for table.

   ```bash
   cargo tree --locked -p idiomatic-sh-ryo-table -e normal,build,dev
   cargo bench --locked -p idiomatic-sh-ryo-table --bench performance
   ```

   Require the comparison and checked rows using just the table package, its production dependencies and
   lightweight dev tooling. Refuse SDK, execute and the engine executable anywhere in this closure, including
   transitive dependencies of the runner. The existing benchmark contracts package depends on the SDK.
   Attaching it as a table dev dependency would defeat this check.
3. Keep replay support in development dependencies.
   Record the selected case, fixture digest, results and applicable tool readings on both revisions under matched
   settings. Continue to run the existing N/4N growth and allocation checks. Package results become due at the
   owning PR. The integrated production check becomes due when its actual callers and metered root join.
4. CI profiles the pinned real workload through the metered composition. Verify findings, the expected production
   boundaries and the applicable tool readings. For the table example match the selected Django index build and
   its row counts to the crate fixture. A reference/candidate timing comparison requires two passing correctness
   runs with the same input and collector settings. The first table PR proves package isolation and names the
   remaining integration check. The final integration receipt supplies the matching whole-program run.

## 4. Checklist

Use every applicable ID of REVIEW-CHECKLIST.md section 6. Include its evidence, the executor and the integrated SHA.
A-N cover API, types, injection, layout, Tastemaker, performance, benchmarks, ownership, work order, source proof,
data flow, leaks, semantic analysis and profiling. Use each brief's exact acceptance condition. No unclassified rows.

## 5. Done when

**Builder B1-B4 and integrator I1-I3.** For a product library use its actual manifest directory in the isolated
harness or the joined checkout. Run this Bash block from that package directory. Package and library names come
from its manifest: normal packages idiomatic-sh-ryo-NAME map to ryo_NAME, SDK to ryo, CLI to ryo_cli, and each
of the nine language packages to its own ryo_NAME. Benchmark tools and images use the process probes in .25.

```bash
# Resolve the current package and its library target from Cargo metadata.
set -euo pipefail
C="$(git rev-parse --show-toplevel)/crates/ryo/design/contracts"
manifest="$PWD/Cargo.toml"
meta=$(cargo metadata --offline --no-deps --format-version 1)
pkg=$(jq -er --arg m "$manifest" '.packages[] | select(.manifest_path==$m).name' <<< "$meta")
lib=$(jq -er --arg p "$pkg" '.packages[] | select(.name==$p).targets[] | select(.kind|index("lib")).name' <<< "$meta")
dump=$(mktemp)
cargo fmt -p "$pkg" -- --check
RUSTFLAGS=-Dwarnings cargo check -p "$pkg" --offline --locked --all-features --all-targets
cargo clippy -p "$pkg" --offline --locked --all-targets --all-features -- -D warnings
cargo public-api -p "$pkg" --all-features -sss > "$dump"
python3 "$C/checks/listing-diff.py" "$lib" "$dump" "$C"
cargo test -p "$pkg" --offline --locked --all-features --no-fail-fast
```

B1/B3 require zero warnings and successful exits. B2 requires an empty normalized diff plus comparison of every
public path, re-export, lifetime, generic parameter and bound against the listing. Retain listing-diff's documented
derive/blanket exclusions. B4 requires every crate-local test to pass against its local mocks. At I1-I3 rerun the
crate tests on the joined build and check production composition. Use crate-owned fixtures for benches and allocation
checks. Run the full Tastemaker check scoped to each changed package, including both workspace and package-specific rules.
Use the product toolchain (1.100.0, MSRV 1.97), build-139 rust-toolchain.toml and workspace.lints.rust and
workspace.lints.clippy on every real member. Run cargo-machete, cargo-deny bans/licenses/sources, formatting, Clippy
and the scoped product CI groups. Stage the workspace checks with their joined inputs.
P1-P4, P5-P6, I4 (identity and twelve workloads), I5 (pinned suite) and final I6 (all retired roots and members)
have their commands and required results in steps 1, 2 and 4. Final gate acceptance is step 5 and section 2.

## 6. If the work order is wrong

Stop the affected item. Record the exact file, line, replacement and caller in build-notes.md. Continue independent
work. One coordinator adjudicates cross-crate contracts through one ledger and updates every affected owner before
releasing dependent work. A wrong Tastemaker rule goes through the steward in a fresh version. Recheck the changed
inputs and dependent PRs.

## 7. Do not

Change mechanisms only under the authority at the top of this page. Follow each crate's spec section 9 for injection
and flag replacements. Every dependency comes through the constructor. Plain compositions pass InstrumentsOff.
Use off() for one-call processes including mixed replay, memory() for reusable linters and ordinary batch replay,
and at(path) for retained batch replay and persistent warm/edit/check runs. Metered keeping callers pass their
session kit through memory_with(kit) or at_with(path, kit) so cache work is measured.
Lint follows one unconditional lookup/keep path. Keep real profiling tools in the measuring packages.

Use role filenames, named public types, static dispatch on hot paths and the single agreed contract. No public
Option or bare primitives, feature switches, engine clocks, algorithm flags, exemptions, allow/expect, baselines
or lint suppression. No crate has a test-only feature. Builders touch their assigned paths only. Rename
whole-file moves, extract pinned ranges for splits and rewrites, create new destinations and leave retired sources
for coordinated cleanup. Compare changes with the union in step 4. No builder edits shared manifests, other crates,
contracts, CI or main. No builder merges a PR or deletes with a glob.
