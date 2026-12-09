# Ryo refactor handoff · 8 December 2026

Ship the refactored Ryo engine through its existing SDK and CLI, with the same findings and the fastest proven mechanism for each job. A builder must be able to restore real corpus inputs and measure one crate alone. The same recording implementation must also follow an entire metered execution from its composition root to the actual work. Start with the [contract index](START.md), [settled decisions](DECISIONS.md) and [build plan](BUILD.md). Trace three real callers in the [dataflow map](dataflow.md): CLI `ryo query run`, a ten-worker benchmark with a warm rerun, and Tastemaker `tm check` through the SDK.

## Build epic

**`ryo-fmx3.1.13.23.5` — Build the new Ryo tree to the agreed contracts (rip and replace).** The suffixes below identify its child Beads. From any linked worktree on the shared machine, this command shows the epic and its children, including closed work:

```sh
BEADS_DIR=/workspaces/idiomatic/.beads bd show ryo-fmx3.1.13.23.5
```

## Roadmap and approval points

1. **Foundation.** Repo-wide performance tooling lives under `tools/perf/`: `tools/perf/instrumentation/{interface, adapters}` (the zero-dependency `Instruments` trait + `Off` beside its concrete measuring adapters) and `tools/perf/runners/{replay, profiler}` (the generic replay harness and profiler CLI). Every tool under `tools/perf/` remains free of product-package dependencies, including dev dependencies, so `ryo`, `tastemaker`, and `asymptote` share one measurement stack. [Tooling ownership](tooling-ownership.md)
2. **Kernel building blocks (`crates/ryo/crates/kernel/`).** Eight pure `domain@0.2.8` crates (`table/interface`, `symbols`, `tree`, `relations`, `operators`, `ryoql`, `plan`, `programs`) plus the in-memory table implementation (`table/adapters/store` on `domain-adapter@0.1.0`). Audit **one Store** implementation end-to-end before proceeding to `languages/`, `engine/`, `core/`, and `edges/`.
3. **Languages, engine, and single-use-case cores.**
   - `crates/ryo/crates/languages/{interface, adapters/{css,go,html,json,markdown,python,rust,toml,typescript}}`: plugin contract beside its nine isolated parser adapters.
   - `crates/ryo/crates/engine/`: pure in-memory execution (`screen`, `scan`, `cross_file`) over `kernel/` + `languages/interface` — zero disk, cache, corpus, or CLI dependencies.
   - `crates/ryo/crates/core/{lint, query, validate}`: three independent **single-use-case** `nu-hex@0.5.0` cores with **zero `core -> core` imports** and localized `src/outbound/` ports (`lint` owns `cache`, `corpus`, `scheduler`, `memory`; `query` owns `corpus`, `scheduler`, `memory`; `validate` has zero I/O or execution deps).
4. **Delivery (`crates/ryo/crates/edges/{sdk, cli}`).** Composition roots wire `kernel/`, `languages/`, `engine/`, `core/`, and `tools/perf/instrumentation/`. Integration (.26) joins the packages and produces evidence on one clean SHA. Release judgment (.27) uses that SHA. Until it passes, the shipped workspace remains `crates/ryo/Cargo.toml`; refactor packages use `crates/ryo/tmp/Cargo.toml`. .26 owns the eventual release cutover. The owner controls the merge.

## Resume here

All eight `kernel/` domain crates and the single-word layout + spec restructure (`claude/ryo-layout-v2`) are published as open draft PRs and **paused for owner review** before starting `kernel/table/adapters/store` (`.16`).

| Crate / Milestone | Path | Published implementation | Bead | Review |
|---|---|---|---|---|
| Domain Standards | `tastemaker/specs/` | [#106](https://github.com/idiomatic-sh/idiomatic/pull/106) · `0863aa95d3` | foundation | `domain@0.2.8` · `subconcept@0.1.0` · 4-corpus harness |
| Table (`interface`) | `crates/ryo/crates/kernel/table/interface` | [#75](https://github.com/idiomatic-sh/idiomatic/pull/75) · `7c85b68e98` | .4 closed | [Spec](domain/table/spec.md) · [QA](domain/table/qa.md) |
| Symbols | `crates/ryo/crates/kernel/symbols` | [#76](https://github.com/idiomatic-sh/idiomatic/pull/76) · `80372753bf` | .6 closed | [Spec](domain/symbols/spec.md) · [QA](domain/symbols/qa.md) |
| Tree | `crates/ryo/crates/kernel/tree` | [#99](https://github.com/idiomatic-sh/idiomatic/pull/99) · `5a72106f43` | .5 closed | [Spec](domain/tree/spec.md) · [QA](domain/tree/qa.md) |
| Relations | `crates/ryo/crates/kernel/relations` | [#100](https://github.com/idiomatic-sh/idiomatic/pull/100) · `7cf44c0748` | .7 closed | [Spec](domain/relations/spec.md) · [QA](domain/relations/qa.md) |
| Operators | `crates/ryo/crates/kernel/operators` | [#102](https://github.com/idiomatic-sh/idiomatic/pull/102) · `7059c99dcc` | .8 closed | [Spec](domain/operators/spec.md) · [QA](domain/operators/qa.md) |
| RyoQL | `crates/ryo/crates/kernel/ryoql` | [#103](https://github.com/idiomatic-sh/idiomatic/pull/103) · `edc31d8a18` | .9 closed | [Spec](domain/ryoql/spec.md) · [QA](domain/ryoql/qa.md) |
| Plan | `crates/ryo/crates/kernel/plan` | [#104](https://github.com/idiomatic-sh/idiomatic/pull/104) · `17407b3783` | .10 closed | [Spec](domain/plan/spec.md) · [QA](domain/plan/qa.md) |
| Programs | `crates/ryo/crates/kernel/programs` | [#105](https://github.com/idiomatic-sh/idiomatic/pull/105) · `97cde9abfd` | .11 closed | [Spec](domain/programs/spec.md) · [QA](domain/programs/qa.md) |
| Layout & Standards | `tools/perf/`, `crates/ryo/crates/kernel/` | `claude/ryo-layout-v2` | architecture | `domain-adapter@0.1.0` · `nu-hex@0.5.0` · single-word rings |

All eight kernel crates run on `idiomatic.arch/domain@0.2.8` + `idiomatic.arch/concept@0.3.2` + `idiomatic.arch/subconcept@0.1.0` + `idiomatic.ryo/domain-benchmarks@0.3.2` (enforcing unbypassable `role-filenames` across `src/**` and single-level `src/<concept>/concepts/<subconcept>/` sub-concepts), while `tools/perf/{instrumentation/interface, runners/{replay, profiler}}` run under root `tastemaker.toml` (`global-instrumentation`, `replay-runner`, `profiler-tool`, `global-tool-dependencies`).

Multi-corpus replay (`django`, `dagster`, `vscode`, `ruff` via `tools/perf/runners/replay/corpora.toml` and `ryo_replay::Suite::run_corpus_matrix`) is verified green across **all eight** kernel crates: `table` (`108/108`), `symbols` (`88/88`), `tree` (`156/156`), `relations` (`124/124`), `operators` (`228/228`), `ryoql` (`1408/1408`), `plan` (`780/780`), and `programs` (`140/140`) — `3,032/3,032` checks passed, `0` failed. Independent Claude Code Opus reviews on `plan` and `programs` are resolved with regression tests and recorded in [Plan QA](domain/plan/qa.md) and [Programs QA](domain/programs/qa.md); canonicalizing local step operands in `plan` reduced `ruff` merged nodes by 34.5% (`275 -> 180`) and `vscode` from `213 -> 202`. [Operators QA](domain/operators/qa.md) · [RyoQL QA](domain/ryoql/qa.md) · [Traced store](../../crates/kernel/operators/tests/support/tables/fake.rs)

## Remaining crates (locked single-word ring architecture)

Dependencies flow strictly one way: **`edges → core → engine → kernel`** (with `languages/adapters → languages/interface → kernel`, zero `core → core` imports, and `tools/perf/` independent of all products). Every contract/implementation family uses **`interface/` + `adapters/`**.

| Target path | Spec | Contract reference | Child Bead |
|---|---|---|---|
| `crates/ryo/crates/kernel/table/adapters/store` | `domain-adapter@0.1.0` | [store](outbound/store/spec.md) | `.16` |
| `tools/perf/instrumentation/adapters/*` | `global-tool-dependencies` | [profile](outbound/profile/spec.md) | `.28` |
| `crates/ryo/crates/languages/interface` | `domain@0.2.8` / `domain-adapter` | [language](outbound/language/spec.md) | `.15` |
| `crates/ryo/crates/languages/adapters/{css..typescript}` | `provider-package` | [languages](languages/spec.md) | `.20` |
| `crates/ryo/crates/engine` | `domain-adapter` / `nu-hex` | [screen](application/screen/spec.md), [execute](application/execute/spec.md), [project](application/project/spec.md) | `.12`–`.14` |
| `crates/ryo/crates/core/validate` | `nu-hex@0.5.0` (1 use case) | [validate](inbound/validate/spec.md) | `.22` |
| `crates/ryo/crates/core/query` | `nu-hex@0.5.0` (1 use case: `rows`, localized `outbound/{corpus,scheduler,memory}`) | [lint](inbound/lint/spec.md) (`rows`) | `.18`, `.19`, `.21` |
| `crates/ryo/crates/core/lint` | `nu-hex@0.5.0` (1 use case: `lint`, localized `outbound/{cache,corpus,scheduler,memory}`) | [lint](inbound/lint/spec.md), [cache](outbound/cache/spec.md), [corpus](outbound/corpus/spec.md), [scheduler](outbound/scheduler/spec.md) | `.17`–`.19`, `.21` |
| `crates/ryo/crates/edges/{sdk, cli}` | `sdk`, `cli` | [SDK](edges/sdk/spec.md), [CLI](edges/cli/spec.md) | `.23`, `.24` |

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
