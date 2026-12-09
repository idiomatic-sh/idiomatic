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
Each built refactor package sets `package.workspace` to `crates/ryo/tmp`. That virtual manifest
lists the work orders integrated so far and their local development dependencies. Cargo commands
run from a package directory automatically use its owning lock. For a whole refactor-project
check, run from `crates/ryo/tmp` or pass `--manifest-path crates/ryo/tmp/Cargo.toml`.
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

Apply the [domain package test acceptance](scope-build.md#domain-package-test-acceptance) at every domain PR. It specifies the native suite and fixture inventory, independent process execution, serialized allocation runs and package replay commands.

### 2.2 Landing a crate PR

Before stacking the next crate, apply the [crate PR landing gates](scope-build.md#crate-pr-landing-gates) to the current SHA and its migrated consumers. The [integrated replay check](#isolated-replay-and-the-whole-program-run) runs once the whole engine joins.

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
D8: Each crate's tests and tests/fit.rs probes cover only that crate, using local mocks of other crates' production traits.
A fit probe checks the crate's own listing composes. No crate exports test code or has a Cargo feature for tests,
including fixtures. No crate consumes another crate's test code or test inputs. Keep cases, fakes and helpers private.
One coordinator releases the next wave only after the integrator's wave gate passes. No builder negotiates changes
directly with another. Within the last wave CLI joins before the benchmark and profiler tool assembly.

| Wave | Work orders | Beads |
|---|---|---|
| Foundation | reviewed design, repository ownership, instrumentation, recorder, Ryo benchmark, Ryo profiler | .30.1–.30.6 |
| 1 | `kernel/table/interface`, `kernel/symbols`, `kernel/tree`, `kernel/relations`, `kernel/operators`, `kernel/ryoql`, `kernel/plan`, `kernel/programs`, one green PR each + PR #108 ring layout & Tastemaker enforcement | .4, .6, .5, .7, .8, .9, .10, .11 |
| 2 | `kernel/table/adapters/store` (pause for owner audit), `tools/perf/instrumentation/adapters/*` | .16, .28 |
| 3 | `languages/interface`, `languages/adapters/{css..typescript}` (nine packages) | .15, .20 |
| 4 | `engine/` (single pure in-memory VM crate: `screen`, `scan`, `cross_file`) | .12, .13, .14 |
| 5 | `workflows/validate`, `workflows/query` (single pure query execution use case with localized `outbound/{cache,corpus,scheduler,memory,path_globs,session_report}`; retires old `inbound/lint` + `RowsUseCase` split), `edges/sdk` and `edges/cli` | .17–.19, .21, .22, .23, .24 |
| 6 | integrated benchmark images, collector wiring, Tastemaker SDK adapter rename, and the release gate | .25, .26, .27 |

> **Architecture revision (PR #108, Stack #107):** Dependencies follow the strict one-way ring DAG **`edges → workflows → engine → languages → kernel`** enforced by `idiomatic.arch/layer-order` and `idiomatic.arch/internal-package-allowlist` in `crates/ryo/tastemaker.toml`. `screen`, `scan`, and `cross_file` consolidate into one pure in-memory `crates/engine` crate (`domain-adapter@0.1.0`); `cache`, `corpus`, and `scheduler` localize as `src/outbound/` ports inside `crates/workflows/query` (`nu-hex@0.5.0`); and Ryo adopts pure query vocabulary (`workflows/query` + `workflows/validate`, with CLI `--limit` / table rendering in `edges/cli` and lint policy in Tastemaker). See [DOMAIN-HANDOFF.md](DOMAIN-HANDOFF.md) for the live crate-by-crate status table.

### Step 4. Integrate and gate each wave

One integrator runs builds/26-integrate.txt. Start the integration branch at prep. Use the PR order below inside
each wave. In wave 3 stage outbound/language (PR 14), outbound/corpus (PR 15), then the nine language providers
(PR 16). Integrate outbound/language and all nine providers together at the wave gate after PR 16. Before rebasing, review the branch scope against its moves, applicable workspace rows
and upgrade rows.
A future brief’s `performance/<crate>` entry describes a proposed measurement. Check the actual Asymptote
manifest and lock before calling it a gate. New tool registrations require approval. For table and symbols, the owner
approved the reviewed reference code as a comparison arm. Record an initial baseline only for a verified target.
A prior revision alone cannot establish that the target was met.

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
positive and negative plants in .26. Run short-check only after all four images exist. Assemble tools/perf/runners/profiler with
benchmark, benchmark_contracts and profile_tools after CLI and benchmarks. Keep standalone images separate.
At final join perform I6, all queued image, CLI, profile and collector checks, and full workspace checks.
Hand off the exact clean integration SHA, receipts and manifests with zero pending .26 rows.

### Step 5. Judge the integrated revision

Run builds/27-gate.txt from /workspaces/ryo-build/integration. Measure benchmark I8 and judge I9 on
claude/ryo-tree-integration.
Record the cell evidence. A failed cell returns to its owning PR and .26. Only the passing commit becomes PR 25.

### Pull requests: one per work order, stacked

The work-order numbers below are relative to the build epic in §0. Native GitHub stack [#79](https://api.github.com/repos/idiomatic-sh/idiomatic/stacks/79) retains the existing PR URLs. Each draft PR gives its brief, results, checklist, neighboring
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
| 1g | Temporary product workspace | .30.7 | `claude/ryo-temporary-workspace` | `claude/ryo-profiler-foundation` | Stage rebuilt packages under `tmp/` until the verified integration cutover. |
| 1h | Shared product conformance and fit support | .30.9 | `claude/ryo-consumer-contracts` | `claude/ryo-temporary-workspace` | Keep product dossiers, declared dependencies, per-domain suites and aggregate profiling requirements consistent. Verify the independent library and both Ryo tools retain their isolated gates before integrating table. |
| 2 | [domain/table](domain/table/spec.md) | .4 | `claude/ryo-tree-table` | `claude/ryo-consumer-contracts` | .4 captures a real Django index build on the pinned reference and delivers the crate-owned fixture. From a clean checkout, build table and its dependencies only. Reproduce row IDs and compare reference/candidate cost for the same keys. Run the table contract and allocation binaries independently, including the four/five-cell row-key check. Retain the typed build point for the integrated check. |
| 3 | [domain/symbols](domain/symbols/spec.md) | .6 | `claude/ryo-tree-symbols` | `claude/ryo-tree-table` | .6 replays a captured token sequence through the symbol service and verifies the resulting word IDs. Time per-token calls in batches. |
| 4 | [domain/tree](domain/tree/spec.md) | .5 | `claude/ryo-tree-tree` | `claude/ryo-tree-symbols` | .5 restores real file contents and location requests. Verify the tree service returns the captured locations. |
| 5 | [domain/relations](domain/relations/spec.md) | .7 | `claude/ryo-tree-relations` | `claude/ryo-tree-tree` | .7 restores catalog requests and verifies their relation descriptors. Measure hot scalar requests in a batch. |
| 6 | [domain/operators](domain/operators/spec.md) | .8 | `claude/ryo-tree-operators` | `claude/ryo-tree-relations` | .8 restores a real operator input and worker scratch, verifies result rows, and proves the same kit reaches table index construction. |
| 7 | [domain/ryoql](domain/ryoql/spec.md) | .9 | `claude/ryo-tree-ryoql` | `claude/ryo-tree-operators` | .9 replays parsing and checking on captured rule text and verifies the results or diagnostics. |
| 8 | [domain/plan](domain/plan/spec.md) | .10 | `claude/ryo-tree-plan` | `claude/ryo-tree-ryoql` | .10 replays lowering and planning from captured inputs and checks the resulting plan against the recorded result. |
| 9 | [domain/programs](domain/programs/spec.md) | .11 | `claude/ryo-tree-programs` | `claude/ryo-tree-plan` | .11 restores the actual rule load and binding inputs and verifies the prepared result. |
| 9a | [Layout & standards](https://github.com/idiomatic-sh/idiomatic/pull/108) | architecture | `claude/ryo-layout-v2` | `claude/ryo-tree-programs` | Locks `edges → workflows → engine → languages → kernel` and `tools/perf/` with Tastemaker `layer-order`, `internal-package-allowlist`, `domain-adapter@0.1.0`, and `nu-hex@0.5.0`. |
| 10 | `kernel/table/adapters/store` | .16 | `claude/ryo-tree-store` | `claude/ryo-layout-v2` | .16 replays store services with the captured worker share and table state across all 4 corpora. Verify results, allocations, and that a measured index build receives the store kit. **Hard owner review pause.** |
| 11 | `tools/perf/instrumentation/adapters/*` | .28 | `claude/ryo-tree-profile` | `claude/ryo-tree-store` | .28 supplies real collector adapters under `tools/perf/instrumentation/adapters/`. Run an isolated case with the applicable tools and validate outputs and documented host refusals. |
| 12 | `languages/interface` | .15 | `claude/ryo-tree-language` | `claude/ryo-tree-profile` | .15 replays the applicable linked-language roles and verifies the ordered observations at the provider boundary under `domain-adapter@0.1.0`. |
| 13 | `languages/adapters/{css..typescript}` | .20 | `claude/ryo-tree-languages` | `claude/ryo-tree-language` | .20 runs each of the nine providers against its own pinned real source input through its language placement and existing provider target. Preserve production forwarding through the language contract. |
| 14 | `engine` (`screen` + `scan` + `cross_file`) | .12–.14 | `claude/ryo-tree-engine` | `claude/ryo-tree-languages` | Single pure in-memory VM crate (`domain-adapter@0.1.0` + `domain-benchmarks@0.3.2`) replaying screening, per-file scan, and cross-file joins on captured inputs with zero I/O. |
| 15 | `workflows/validate` | .22 | `claude/ryo-tree-validate` | `claude/ryo-tree-engine` | .22 drives the `nu-hex@0.5.0` validate use case with its recorded inputs and verifies diagnostics, including their order. |
| 16 | `workflows/query` (localized `outbound/{cache,corpus,scheduler,memory,path_globs,session_report}`) | .17–.19, .21 | `claude/ryo-tree-query` | `claude/ryo-tree-validate` | Single pure query execution use case (`nu-hex@0.5.0`), retiring the `lint` vs `rows` split. Replays orchestration, cache hit/miss, corpus reads, and worker scheduling; verifies the kit flows down the real pipeline. |
| 17 | `edges/sdk` | .23 | `claude/ryo-tree-sdk` | `claude/ryo-tree-query` | .23 tests default and instrumented `Engine::query` + `validate` SDK compositions with a recorder verifying forwarding through a real session. |
| 18 | `edges/cli` | .24 | `claude/ryo-tree-cli` | `claude/ryo-tree-sdk` | .24 runs plain and metered `ryo query run` (`--limit` and rendering owned at the edge) and `ryo query validate` on the pinned workloads. |
| 19 | benchmarks & collector wiring | .25 | `claude/ryo-tree-benchmarks` | `claude/ryo-tree-cli` | .25 joins the shared collector to the metered process and crate runner. Link runs by corpus revision, fixture digest and expected production point. |
| 20 | integration & cutover | .26–.27 | `claude/ryo-tree-integration` | `claude/tm-one-path` | .26 reruns crate proofs at each join, migrates Tastemaker's single Ryo boundary adapter to `Engine::query`, and rebases onto `projects/` (`#97`). .27 judges that SHA against the bar and identity gates. |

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

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
