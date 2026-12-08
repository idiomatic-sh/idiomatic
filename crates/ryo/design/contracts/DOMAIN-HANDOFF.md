# Ryo refactor handoff · 8 December 2026

Ship the refactored Ryo engine through its existing SDK and CLI, with the same findings and the fastest proven mechanism for each job. A builder must be able to restore real corpus inputs and measure one crate alone. The same recording implementation must also follow an entire metered execution from its composition root to the actual work. Start with the [contract index](START.md), [settled decisions](DECISIONS.md) and [build plan](BUILD.md). Trace three real callers in the [dataflow map](dataflow.md): CLI `ryo query run`, a ten-worker benchmark with a warm rerun, and Tastemaker `tm check` through the SDK.

## Build epic

**`ryo-fmx3.1.13.23.5` — Build the new Ryo tree to the agreed contracts (rip and replace).** The suffixes below identify its child Beads. From any linked worktree on the shared machine, this command shows the epic and its children, including closed work:

```sh
BEADS_DIR=/workspaces/idiomatic/.beads bd show ryo-fmx3.1.13.23.5
```

## Roadmap and approval points

1. **Foundation.** The independent instrumentation library supplies the generic Off/recording capability. It must remain free of project-package dependencies, including dev dependencies. Ryo’s benchmark and profiler own captures, clocks and process orchestration. Product crates own algorithms and production measurement points. [Tooling ownership](tooling-ownership.md)
2. **Eight domains.** Finish Operators and RyoQL, then build Plan above RyoQL and Programs above Plan, one qualified draft per crate. After all eight, pause for owner review and approval. When released, audit **one Store** implementation end to end before scaling the nu-hex pattern.
3. **Adapters and application.** Store, cache, scheduler and profile precede language and corpus adapters and the nine language providers. Then build inbound validate, application screen/execute/project, and inbound lint. Each step has its own consumers and acceptance work. [Dependency waves](BUILD.md#step-3-build-in-dependency-waves)
4. **Delivery.** SDK and CLI precede benchmark images and profiler assembly. Integration (.26) joins the packages and produces evidence on one clean SHA. Release judgment (.27) uses that SHA. Until it passes, the shipped workspace remains `crates/ryo/Cargo.toml`; refactor packages use `crates/ryo/tmp/Cargo.toml`. .26 owns the eventual release cutover. The owner controls the merge.

## Resume here

All eight domain crates are published as open draft PRs and **paused for owner review** before starting `outbound/store` (`.16`).

| Crate | Published implementation | Bead | Review |
|---|---|---|---|
| Standards | [#106](https://github.com/idiomatic-sh/idiomatic/pull/106) · `0863aa95d3` | foundation | `domain@0.2.8` · `subconcept@0.1.0` · 4-corpus harness |
| Table | [#75](https://github.com/idiomatic-sh/idiomatic/pull/75) · `7c85b68e98` | .4 closed | [Spec](domain/table/spec.md) · [QA](domain/table/qa.md) |
| Symbols | [#76](https://github.com/idiomatic-sh/idiomatic/pull/76) · `80372753bf` | .6 closed | [Spec](domain/symbols/spec.md) · [QA](domain/symbols/qa.md) |
| Tree | [#99](https://github.com/idiomatic-sh/idiomatic/pull/99) · `5a72106f43` | .5 closed | [Spec](domain/tree/spec.md) · [QA](domain/tree/qa.md) |
| Relations | [#100](https://github.com/idiomatic-sh/idiomatic/pull/100) · `7cf44c0748` | .7 closed | [Spec](domain/relations/spec.md) · [QA](domain/relations/qa.md) |
| Operators | [#102](https://github.com/idiomatic-sh/idiomatic/pull/102) · `7059c99dcc` | .8 closed | [Spec](domain/operators/spec.md) · [QA](domain/operators/qa.md) |
| RyoQL | [#103](https://github.com/idiomatic-sh/idiomatic/pull/103) · `edc31d8a18` | .9 closed | [Spec](domain/ryoql/spec.md) · [QA](domain/ryoql/qa.md) |
| Plan | [#104](https://github.com/idiomatic-sh/idiomatic/pull/104) · `17407b3783` | .10 closed | [Spec](domain/plan/spec.md) · [QA](domain/plan/qa.md) |
| Programs | [#105](https://github.com/idiomatic-sh/idiomatic/pull/105) · `claude/ryo-tree-programs` | .11 closed | [Spec](domain/programs/spec.md) · [QA](domain/programs/qa.md) |

All eight domain crates now run on `idiomatic.arch/domain@0.2.8` + `idiomatic.arch/concept@0.3.2` + `idiomatic.arch/subconcept@0.1.0` + `idiomatic.ryo/domain-benchmarks@0.3.2` (enforcing unbypassable `role-filenames` across `src/**` and single-level `src/<concept>/concepts/<subconcept>/` sub-concepts) and pass the joined workspace gates on `#105`: `cargo fmt --check`, strict all-targets Clippy (`-D warnings`, 0 warnings), full workspace unit/contract/doc tests, `verify-domain-suites.py` (8/8), B2 signed API zero-diff across all 8 domain crates, D2 `check-files.py`, and zero joined Tastemaker findings or suppressions (`findings: [], suppressed: []`).

Multi-corpus replay (`django`, `dagster`, `vscode`, `ruff` via `crates/ryo/tools/benchmark/corpora.toml` and `ryo_replay::Suite::run_corpus_matrix`) is verified green across **all eight** domain crates: `table` (`108/108`), `symbols` (`88/88`), `tree` (`156/156`), `relations` (`124/124`), `operators` (`228/228`), `ryoql` (`1408/1408`), `plan` (`780/780`), and `programs` (`140/140`) — `3,032/3,032` checks passed, `0` failed. Independent Claude Code Opus reviews on `plan` and `programs` are resolved with regression tests and recorded in [Plan QA](domain/plan/qa.md) and [Programs QA](domain/programs/qa.md); canonicalizing local step operands in `plan` reduced `ruff` merged nodes by 34.5% (`275 -> 180`) and `vscode` from `213 -> 202`. [Operators QA](domain/operators/qa.md) · [RyoQL QA](domain/ryoql/qa.md) · [Traced store](../../crates/domain/idiomatic-sh-ryo-operators/tests/support/tables/fake.rs)

## Nu-hex crates

All eleven Beads below are open, in build order. Once the eight domains qualify, pause for owner approval and audit Store before proceeding to the other ten.

| Crate and signed spec | Child Bead |
|---|---|
| [outbound/store](outbound/store/spec.md) | `.16` |
| [outbound/cache](outbound/cache/spec.md) | `.17` |
| [outbound/scheduler](outbound/scheduler/spec.md) | `.19` |
| [outbound/profile](outbound/profile/spec.md) | `.28` |
| [outbound/language](outbound/language/spec.md) | `.15` |
| [outbound/corpus](outbound/corpus/spec.md) | `.18` |
| [inbound/validate](inbound/validate/spec.md) | `.22` |
| [application/screen](application/screen/spec.md) | `.12` |
| [application/execute](application/execute/spec.md) | `.13` |
| [application/project](application/project/spec.md) | `.14` |
| [inbound/lint](inbound/lint/spec.md) | `.21` |

The 30 target product crates comprise eight domains, these eleven nu-hex crates, nine language providers and two delivery crates. After outbound/corpus, the nine providers share the [language spec](languages/spec.md) under `.20`. The [SDK](edges/sdk/spec.md) and [CLI](edges/cli/spec.md) each have a signed spec under `.23` and `.24`. Foundation instrumentation, recording, benchmark and profiler tooling have [separate work orders](tooling-ownership.md).

## How to land one crate

1. Read its `spec.md` directory tree, `brief.md`, `sheet.md`, signed `api.txt`, `moves.tsv` and `tests.tsv`. Follow each move to its actual caller and each original test to its executable replacement. Check `tests/fit.rs` as an external consumer and record evidence in `qa.md`. For a conflict or inherited failure, cite the caller, source and measured impact, take it to the contract owner and continue independent work. [BUILD §6](BUILD.md#6-if-the-work-order-is-wrong)
2. Keep records passive. Put decisions with the caller that needs them. Express required inputs with domain primitives and model absence only when meaningful. Have the composition root choose collaborators and inject them when constructing the service. [Architecture](PATTERN.md) · [Ryo ownership skill](../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
3. Restore independent captured inputs and expected outputs in the crate. D8 keeps fixtures, fakes and helpers private to their owning package. Drive real ports through a `ReplayCase`; for nu-hex, exercise each specified use case, service and concrete adapter independently. All eight domain crates (`table`, `symbols`, `tree`, `relations`, `operators`, `ryoql`, `plan`, `programs`) register their replay subjects through `ryo_replay::Suite::run_corpus_matrix`, which enforces the standard four-corpus matrix (`STANDARD_CORPORA = ["django", "dagster", "vscode", "ruff"]`) at replay time and is cross-checked by `crates/ryo/scripts/verify-domain-suites.py`. Use `crates/ryo/scripts/capture-corpus-fixtures.py` to inspect pinned revisions (`django` `36b5f39d93`, `dagster` `176cae912b`, `vscode` `1c26ea3347`, `ruff` `3ccbf96311`), extract build-139 (`2a207464ce`) rules/fragments, and write/verify hash-pinned `case.toml` manifests. Record points, counts, outcomes, allocations and paired timings as applicable. Preserve separate verdicts for correctness, historical costs and any signed absolute budget. Compare the winning fork **per mechanism**; `5e10c3cbdd` is a Python reference, and build 139 (`2a207464ce`) supplies the documented historical comparisons. [Replay contract](profiling.md#replaycase-and-the-shared-runner) · [Measured upgrades](upgrades.md)
4. Run the package gates, native Tastemaker, signed API comparison and affected callers. From the repository root with pinned tools and cached dependencies:

```sh
p=idiomatic-sh-ryo-operators  # or idiomatic-sh-ryo-ryoql
m=crates/ryo/tmp/Cargo.toml
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --all-features --no-fail-fast
cargo +1.100.0 clippy --offline --locked --manifest-path "$m" -p "$p" --all-targets --all-features -- -D warnings
cargo +1.100.0 bench --offline --locked --manifest-path "$m" -p "$p" --bench performance
asymptote check --root crates/ryo --groups check
```


On this stack, compare the PR with its actual base using `asymptote check --root crates/ryo --since <base-ref>`. In CI, run the registered `joined-lints` and `joined-build` tools through their declared groups. Ask the owner before registering a new check or accepting a higher baseline. Commit and push code, specs and QA each turn. Restack consumers, verify remote PR heads and run independent Claude review on the joined changes. Give each finding a disposition and regression proof before advancing. [Landing gates](scope-build.md#crate-pr-landing-gates) · [Review questions](REVIEW-CHECKLIST.md#accepted-feedback-review)

## Release signoff

.27 requires identical findings on twelve workloads and the frozen scored results of Ruff 12,770/13,167, Oxlint 2,644/2,687 and Clippy 1,015/1,015. Compare CPU with one worker, wall time with ten, peak heap, warm run, one-edit run and startup. Use the current BUILD targets and same-window reference comparisons. For Django the six targets are **4.61 s, 0.91 s, 271 MiB, 32 ms, 177 ms and 74 ms**. G1 checks instructions, G2 peak memory and G3 allocator calls. G4 excludes test code from release images. G5 proves real metering in the metered image and its absence from the plain one. G6 checks a default install. Keep SDK replay and the real process receipts distinct. [Targets and method](BUILD.md#2-success-criteria) · [G1–G6](gate-nocopy.md) · [Parity and gate evidence](gate-outcome.md)
