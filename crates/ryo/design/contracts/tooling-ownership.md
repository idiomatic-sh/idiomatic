# Ownership of instrumentation, project tools and product crates

The first consumer of the shared instrumentation library is Ryo. A second project must be able to measure its own
operations with the same library, choose its own counter names and run every library test without checking out Ryo. Ryo
still needs two kinds of evidence: a reproducible performance comparison for one crate and a profile of a real program
whose composition root injects the same instrument into its measured workers and services.

## Choose the owner

```text
tools/
└── instrumentation/           shared Rust library and its own tests and benches
crates/ryo/
├── tools/
│   ├── benchmark/             Ryo capture, replay and comparisons
│   └── profiler/              Ryo profiler composition and native-tool evidence
└── crates/
    ├── domain/                shipped domain packages, each with its own fixtures
    └── edges/                 shipped CLI and SDK composition in the target layout
```

![Ryo dependency graph showing the shared instrumentation library, project tools and shipped domain crates](ryo-dependencies.png)

Arrows point toward the dependency. Table and symbols are staged in the refactor stack.

| Repository path | Responsibility | Example |
| --- | --- | --- |
| `tools/<utility>/` | A utility with an independent manifest, dependency graph, tests and benchmarks. Its contract makes sense outside every product. | `tools/instrumentation/` defines points, outcomes, named counts, Off and optional generic recorders. |
| `crates/<project>/tools/<tool>/` | Tooling that understands one project's execution, workload format, image, or performance report. | `crates/ryo/tools/benchmark/` owns Ryo's typed replay runner, capture loader and paired reports. `crates/ryo/tools/profiler/` owns Ryo's profiler composition, native-tool integration and whole-program evidence. |
| `crates/<project>/crates/<crate>/` | A shipped library or edge, its contract, production calls, local tests and real-data replays. | Table owns row indexing, its point names, its immutable Django capture and the expected answers for its own cases. |

Code moves upward only when the proposed owner can exercise every supported target without the product. Keep the Cargo
package and library names of existing release consumers stable unless an explicit change to the public contract
requires a migration. Choose a product-neutral package and import name for the new utility before publishing its API.
Its directory does not imply a crates.io release.

## What crosses the shared interface

```rust
pub trait Instruments: Clone + Send + Sync + 'static {
    type Start;
    fn enter(&self, point: PointName) -> Self::Start;
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]);
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}

pub struct MeasurementCount {
    pub name: CountName,
    pub value: CountAmount,
}
```

Points, outcomes and count names carry static names. `CountAmount` converts losslessly to and from `u64`. A caller
supplies a borrowed slice at the close of a span. An empty slice reports no counts. A named zero is an observed zero
and must survive recording and replay. A recorder matches names independently of slice order. Because `leave` returns
unit, a duplicate marks the recording invalid. Reading or verifying that report returns a diagnostic instead of
accepting partial counts. Separate calls accumulate by name using checked addition. Overflow also invalidates the
report. Test both errors, named zero, and missing, extra or wrong-valued counts. A span closes on its originating
thread, innermost first.

Ryo table measures one index build. Table declares `rows_in` and `rows_out` and obtains their values from the rows
processed. The caller chooses those units. A file scanner could instead pass `files_scanned` and `files_skipped`.
Nothing in the utility recognizes a predefined list of names. Product code owns point placement. Each worker receives its instrument at construction, including the service
that builds its lazy indexes. If concurrent callers race, the initializer that wins the `OnceLock` records the single
build on its worker’s instrument. Warm lookups produce no additional build
observation.

Off is the default, has zero-sized start state, and does no recording, allocation, locking or clock reading. The caller
can pass a stack slice of counts. Gate concrete generic recorders and their dependencies behind explicit, additive
Cargo features, with an empty default feature set. Test default, each supported recorder feature and all features. A
production composition chooses one concrete instrument at the edge and shares it with workers according to the
interface. A feature makes a recorder available to a composition. Enabling one must leave default Off behavior intact.

## Where the evidence lives

**Shared library.** Own its signed API, recorder tests and generic bare-versus-Off microbenchmarks. An unrelated local
client exercises different counts, a named zero and an empty slice. Match outputs for identical useful work in bare and
Off release variants. Pin Callgrind in the proof environment and collect `Ir` only inside the same non-inlined probe
region for each variant. Require positive, exactly equal counts as in the existing
[I11 instruction gate](domain/measure/brief.md). A counting allocator must report zero additional allocations in that
region. Inspect release code for the Off calls: no instructions invoking a recorder, locking or reading a clock may
remain. Calibrate the checks with a real counting/recording control and an allocating control. Divan timings are
supplementary. No shared test, doctest, build script, example or benchmark reads Ryo source, Ryo captures or a
Ryo-owned helper. External dev dependencies used by these tests are valid.

**One Ryo crate.** Use the Ryo benchmark tool as a development dependency. Each covered service implements the typed
`ReplayCase<I: Instruments>` with `prepare`, `run` and `verify`. Restore from the package's digested input before
every sample. Time the completed production operation and verify its output and point counts against separately
captured expectations. Fixtures used exclusively to demonstrate Ryo's integration with the former measure package move
with the Ryo replay tool. Ordinary table and symbols workload captures stay with their respective crates. Run one
selected package and its dependencies, without assembling the CLI. Keep the existing rules for matching source roles,
replay impls and the `Replay` suffix. [Replay contract](profiling.md)

**Whole program.** The Ryo profiler selects the kit at the composition root, injects it when constructing measured services and
workers, and joins their observations with the stable point IDs. Wall and thread CPU can be timed for a single case. Heap, hardware
counters, syscalls and process resources require their specified collectors and attribution scopes. Mark unavailable or
process-wide evidence explicitly. The linked engine must independently pass its reference workload and perf budgets. An
isolated replay and Off microbenchmark each answer a narrower question.
[Performance targets and landing gates](BUILD.md)

## Enforce ownership in CI

1. Tastemaker owns the positive directory/manifest placements and validates local package ownership. Include a
   canonical-path check for local dependencies and symlinks. The pinned native `package-dependency` facts give local
   paths for repository packages. They cannot identify the publisher of a fetched crate.
2. A separate Cargo provenance gate reads `cargo metadata --locked --offline --all-features` without a platform filter,
   plus workspace/member declarations. Walk the entire dependency closure across normal, build, dev, optional and
   target-specific edges, resolving aliases to the underlying package. Compare canonical local paths, registry URL and
   published package name, or canonical Git source URL and package name against the registered first-party source map.
   Record the resolved version, checksum or Git revision in the receipt. An unpublished dependency cannot be assumed
   independent solely because its name differs. The manifest's self-declared `repository` field is a hint, never the
   identity check. Unknown mirrors or vendored rewrites need an explicit provenance mapping before the gate can certify
   them.
3. Build a package archive and extract it into a clean, read-only source tree. Build offline with a pinned toolchain, a
   locked external dependency cache and a separate writable target directory. Remove product sources, their previously
   compiled artifacts and their environment paths. Disable network access. Run all applicable targets, library tests,
   doctests, public API verification and benchmarks there. Static source checks can identify a committed fixture or
   known path. A dynamic or generated filesystem access only fails this test if the relevant code executes, so exercise
   every declared target and supported feature configuration.
4. Plant an aliased product dev edge, a conditional build edge, a transitive product dependency, an ordinary source
   path that escapes into Ryo, and a test that reads a Ryo fixture. Each must fail the applicable check. A
   product-neutral direct dev dependency and a non-Ryo consumer must pass. Enforce the reverse edge too. The shipped
   product's default dependency graph excludes benchmark tools, profiler binaries and enabled recording backends.
   Inspect the actual shipping invocation per root with `cargo tree -p <product> -e normal,features` and its resolved
   build edges, then build that package with its release features. Workspace-wide feature unification can enable
   recording while testing a profiler. Also exercise the product configuration that requests the optional recorder. The
   released workspace is `crates/ryo/Cargo.toml`. The joined workspace is `crates/ryo/tmp/Cargo.toml`. Joined
   consumers are the packages already registered there.

The prototype demonstrated the isolation test on the packaged default library with the network disabled and product
files absent. Its graph contained 21 external dependency packages, with Divan the sole direct dev dependency and zero
Ryo edges. All targets compiled, five native tests, the public API test and a doctest passed, and the bare/Off/outcome
benchmarks ran at both sizes. The original Django manifest and payload digests remained unchanged on the Ryo side. This
is evidence for the extraction. The final paths, every feature configuration and the negative controls above still
require receipts at the landing commit.

## Small PRs and cutover

| Order | Diff to review | Acceptance before the next dependent PR |
| --- | --- | --- |
| 0 | This decision, submitted independently against prep PR #72. | Claude Code reviews the design. Record its findings and resolutions, then pause for owner review. |
| 1 | Add repository-level Tastemaker placements, the Cargo source-identity gate and planted independent/cross-owner fixtures. | The positive fixtures pass and the local, renamed, optional, target, transitive and external-source controls fail for their intended reason. |
| 2 | Re-scope draft #73 to the shared `tools/instrumentation/` interface, named counts, Off, tests and benchmarks. | Pack and test the actual independent library and an unrelated consumer. Prove the public listing, named-count controls and exact bare/Off instruction parity. |
| 3 | Add a concrete generic recorder behind its opt-in feature. | Default remains Off. Record feature dependencies, thread behavior, invalid-recording diagnostics, totals and their controls. |
| 4 | Move Ryo's typed replay, capture handling, paired reports and Django integration proof into `crates/ryo/tools/benchmark/`. | Run the real frozen capture and prove typed registration rejects a case without `Instruments`. The runner depends on the shared utility and external libraries. Product packages use the runner through dev edges only, with case implementations in dev targets. The runner has no dependency back to a shipped product package. |
| 5 | Establish `crates/ryo/tools/profiler/`, collect through its first available Ryo integration fixture and compare application output. | The fixture moved in step 4 supplies a known span and caller counts; the profiler records and explains its attribution. This gate can run without table. |
| 6 | Restack table (#75), then symbols (#76), as separate product PRs. Adapt consumer calls and fixture readers and preserve the frozen source payloads. | Run each package's format, warnings-denied all-target/all-feature check and strict Clippy, full scoped Tastemaker, tests, signed API and real replays. Verify the profiler against a real table call in #75, including a cold and warm index use where applicable. Compile affected joined consumers on each head. Resume tree once these prerequisites pass. The full-image gate stays at the engine join. |

The existing GitHub stack **#74** starts at `claude/tm-one-path` and contains prep **#72**, combined measure/replay
**#73**, table **#75** and symbols **#76**. Review branches and recorded evidence stay reachable. Avoid deploying,
publishing packages or merging to main during the split. Keep the currently released workspace and its release jobs
intact until the explicit product cutover. Give the standalone tool and Ryo development tools their own CI input roots;
changes to the shared interface must also trigger their downstream consumer checks. Verify actual per-PR three-dot
diffs after restacking.

The installed native stack workflow accepts an existing stack prefix plus appended PRs. It cannot insert new
foundations between #73 and #75 while retaining stack number #74. Reordering via modify/submit removes and re-creates a
stack, which assigns a new number. Keep individual PR URLs and review discussions by merging each new base into the
existing child branch, resolving the net diff for its assigned purpose, then pushing the resulting descendant to the
same branch without force. Retarget the PR base to the intended predecessor. Inspect both Git ancestry and the
three-dot diff. Leave #74 untouched for this design review. Before executing the split, present the replacement order
and its new-stack consequence for owner approval. If the numeric stack identity must survive, review each new
foundation on a separate ordered chain and bring its approved commits into the existing stack in dependency order.
Draft #73 then shows the difference between its own approved global-tool scope and its actual base; disclose any
inherited changes in that review.
[Existing-prefix check](https://github.com/github/gh-stack/blob/v0.2.1/cmd/link.go#L841-L884) ·
[Stack recreation in submit](https://github.com/github/gh-stack/blob/v0.2.1/cmd/submit.go#L682-L745)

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
