# Ownership of instrumentation, project tools and product crates

The first consumer of the shared instrumentation library is Ryo. A second project must be able to measure its own operations with the same library, choose its own counter names and run every library test without checking out Ryo. Ryo still needs two kinds of evidence: a reproducible performance comparison for one crate and a profile of a real program that passes the same instrument through the entire call path.

## Choose the owner

| Repository path | Responsibility | Example |
| --- | --- | --- |
| `tools/<utility>/` | A utility with an independent manifest, dependency graph, tests and benchmarks. Its contract makes sense outside every product. | `tools/instrumentation/` defines points, outcomes, named counts, Off and optional generic recorders. |
| `crates/<project>/tools/<tool>/` | Tooling that understands one project's execution, workload format, image, or performance report. | `crates/ryo/tools/benchmark/` owns Ryo's typed replay runner, capture loader and paired reports. `crates/ryo/tools/profiler/` owns Ryo's profiler composition, native-tool integration and whole-program evidence. |
| `crates/<project>/crates/<crate>/` | A shipped library or edge, its contract, production calls, local tests and real-data replays. | Table owns row indexing, its point names, its immutable Django capture and the expected answers for its own cases. |

Code moves upward only when the proposed owner can exercise every supported target without the product. Keep the Cargo package and library names of existing release consumers stable unless an explicit change to the public contract requires a migration. Choose a product-neutral package and import name for the new utility before publishing its API. Its directory does not imply a crates.io release.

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

Points, outcomes and count names carry static names. `CountAmount` converts losslessly to and from `u64`. A caller supplies a borrowed slice at the close of a span. An empty slice reports no counts. A named zero is an observed zero and must survive recording and replay. A recorder matches names independently of slice order, rejects duplicate names in one call, and checks missing, extra and wrong-valued counts against the expected observation. Separate calls to the same point can accumulate by name. Define overflow handling explicitly in the recording implementation and test it. A span closes on its originating thread, innermost first.

Ryo table measures one index build. Table declares `rows_in` and `rows_out` and obtains their values from the rows processed. The caller chooses those units. A file scanner could instead pass `files_scanned` and `files_skipped`. Nothing in the utility recognizes a predefined list of names. Product code owns point placement and passes the instrument supplied by its caller, including across a lazy index build. A warm lookup reuses that index.

Off is the default, has zero-sized start state, and does no recording, allocation, locking or clock reading. The caller can pass a stack slice of counts. Gate concrete generic recorders and their dependencies behind explicit, additive Cargo features, with an empty default feature set. Test default, each supported recorder feature and all features. A production composition chooses one concrete instrument at the edge and shares it with workers according to the interface. A feature makes a recorder available to a composition; enabling one must leave default Off behavior intact.

## Where the evidence lives

**Shared library.** Own its signed API, recorder tests and generic bare-versus-Off microbenchmarks. An unrelated local client exercises different counts, a named zero and an empty slice. Compare the observable result and instruction cost of identical useful work in bare and Off release variants. A duration rounded to zero cannot establish zero overhead. No shared test, doctest, build script, example or benchmark reads Ryo source, Ryo captures or a Ryo-owned helper. External dev dependencies used by these tests are valid.

**One Ryo crate.** Use the Ryo benchmark tool as a development dependency. Each covered service implements the typed `ReplayCase<I: Instruments>` with `prepare`, `run` and `verify`. Restore from the package's digested input before every sample. Time the completed production operation and verify its output and point counts against separately captured expectations. Fixtures used exclusively to demonstrate Ryo's integration with the former measure package move with the Ryo replay tool. Ordinary table and symbols workload captures stay with their respective crates. Run one selected package and its dependencies, without assembling the CLI. Keep the existing rules for matching source roles, replay impls and the `Replay` suffix. [Replay contract](profiling.md)

**Whole program.** The Ryo profiler selects the kit at the composition root, carries it through actual calls, and joins native observations with the stable point IDs. Wall and thread CPU can be timed for a single case. Heap, hardware counters, syscalls and process resources require their specified collectors and attribution scopes. Mark unavailable or process-wide evidence explicitly. The linked engine must independently pass its reference workload and perf budgets. An isolated replay and Off microbenchmark each answer a narrower question. [Performance targets and landing gates](BUILD.md)

## Enforce ownership in CI

1. Validate the registered directory and manifest ownership in Tastemaker. Check dependency edges against their **resolved package identity and source** across the shared workspace, including renamed, inherited, optional, build, dev and target-specific edges. Reject any internal dependency whose package is owned by a product, including indirect paths. Inspect manifests as well as resolved graphs so an inactive feature or target cannot hide a declaration. Check local paths after canonicalization. A registry or Git dependency can also be a product package. Compare resolved source identities against the repository's inventory and explicitly mapped published sources. A package-name prefix is insufficient.
2. Build a package archive and extract it into a clean, read-only source tree. Build offline with a pinned toolchain, a locked external dependency cache and a separate writable target directory. Remove product sources, their previously compiled artifacts and their environment paths; disable network access. Run all applicable targets, library tests, doctests, public API verification and benchmarks there. Static source checks can identify a committed fixture or known path. A dynamic or generated filesystem access only fails this test if the relevant code executes, so exercise every declared target and supported feature configuration.
3. Plant an aliased product dev edge, a conditional build edge, a transitive product dependency, an ordinary source path that escapes into Ryo, and a test that reads a Ryo fixture. Each must fail the applicable check. A product-neutral direct dev dependency and a non-Ryo consumer must pass. Enforce the reverse edge too: the shipped product's default dependency graph excludes benchmark tools, profiler binaries and enabled recording backends. Check that an optional backend appears only in the requested feature graph. Run the released workspace checks against its existing manifest and the migrated package gates against the joined manifest.

The prototype demonstrated the isolation test on the packaged default library with the network disabled and product files absent. Its graph contained 21 external dependency packages, with Divan the sole direct dev dependency and zero Ryo edges. All targets compiled, five native tests, the public API test and a doctest passed, and the bare/Off/outcome benchmarks ran at both sizes. The original Django manifest and payload digests remained unchanged on the Ryo side. This is evidence for the extraction. The final paths, every feature configuration and the negative controls above still require receipts at the landing commit.

## Small PRs and cutover

| Order | Diff to review | Acceptance before the next dependent PR |
| --- | --- | --- |
| 0 | This decision, submitted independently against prep PR #72. | Claude Code reviews the design. Record its findings and resolutions, then pause for owner review. |
| 1 | Shared `tools/instrumentation/` with Off, named counts and its own manifest, tests, benchmarks and ownership gates. Re-scope the shared part of draft #73 here. | The isolated package and non-Ryo consumer pass. Prove the named-count controls, public listing and zero-cost Off. |
| 2 | Generic recording implementation under its feature in that utility. | Default remains Off. The feature, thread behavior, point totals and dependency graphs pass. |
| 3 | Ryo's `tools/benchmark/` imports the shared interface. Move the project capture reader, typed runner, paired reports and the Ryo-specific integration proof out of the old #73 diff. | Run the real frozen capture and prove an uninstrumented case fails typed registration. Neither the shared library nor a production package needs a development edge back to this runner. |
| 4 | Establish `crates/ryo/tools/profiler/` ownership and wire the first available Ryo composition to the shared instrument. Preserve the remaining epic's explicit integration checkpoints. | A real supported smoke path records the caller's counts, preserves program output and identifies which metrics are available. Run the engine grade when its product components have joined. |
| 5 | Restack table (#75), then symbols (#76) as separate product PRs. Change their calls and fixture readers at the consumer, retaining historical capture bytes and verifying their source digests. | Run each package's format, strict all-target/all-feature compile and Clippy, full scoped Tastemaker, tests, signed API and real replays; compile affected joined consumers on that head. Resume tree only after its prerequisites pass. |

The existing GitHub stack **#74** starts at `claude/tm-one-path` and contains prep **#72**, combined measure/replay **#73**, table **#75** and symbols **#76**. Review branches and recorded evidence stay reachable. Avoid deploying, publishing packages or merging to main during the split. Keep the currently released workspace and its release jobs intact until the explicit product cutover. Give the standalone tool and Ryo development tools their own CI input roots; changes to the shared interface must also trigger their downstream consumer checks. Verify actual per-PR three-dot diffs after restacking.

The installed native stack workflow accepts an existing stack prefix plus appended PRs. It cannot insert new foundations between #73 and #75 while retaining stack number #74. Reordering via modify/submit removes and re-creates a stack, which assigns a new number. The individual PR URLs, branches and review discussions can be preserved by updating bases and fast-forwarding the reviewed branches. Leave #74 untouched for this design review. Before executing the split, present the replacement order and its new-stack consequence for owner approval. If the numeric stack identity must survive, review the foundation chain separately and bring its approved commits into the existing stack in dependency order. [Existing-prefix check](https://github.com/github/gh-stack/blob/v0.2.1/cmd/link.go#L841-L884) · [Stack recreation in submit](https://github.com/github/gh-stack/blob/v0.2.1/cmd/submit.go#L682-L745)
