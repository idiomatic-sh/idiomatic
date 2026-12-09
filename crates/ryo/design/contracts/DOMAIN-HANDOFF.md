# Ryo refactor handoff · 9 December 2026

Ship the refactored Ryo code query engine through its SDK and CLI, with identical findings and the fastest proven mechanism for each job. A builder must be able to restore real corpus inputs and measure one crate alone. The same recording implementation must also follow an entire metered execution from its composition root to the actual work. Start with the [contract index](START.md), [settled decisions](DECISIONS.md) and [build plan](BUILD.md). Trace three real callers in the [dataflow map](dataflow.md): CLI `ryo query run`, a ten-worker benchmark with a warm rerun, and Tastemaker `tm check` through the SDK.

## Build epic

**`ryo-fmx3.1.13.23.5` — Build the new Ryo tree to the agreed contracts (rip and replace).** The suffixes below identify its child Beads. From any linked worktree on the shared machine, this command shows the epic and its children, including closed work:

```sh
BEADS_DIR=/workspaces/idiomatic/.beads bd show ryo-fmx3.1.13.23.5
```

## Locked ring architecture

Dependencies flow strictly one way down five named rings — enforced on every `Cargo.toml` by `idiomatic.arch/layer-order` (`crate-layers`) and `idiomatic.arch/internal-package-allowlist` in `crates/ryo/tastemaker.toml`:

```text
edges ──▶ workflows ──▶ engine ──▶ languages ──▶ kernel
```

```text
tools/perf/                       # Zero product-crate deps (global-tool-dependencies; runners share crates/ryo/tmp workspace metadata until .26 cutover)
├── instrumentation/
│   ├── interface/                #   idiomatic-instrumentation (standalone 0-dep Instruments trait + Off)
│   └── adapters/                 #   clock, allocs, counts, trace, perf, callgrind (.28)
└── runners/
    ├── replay/                   #   idiomatic-sh-ryo-replay (4-corpus matrix harness; zero product deps)
    └── profiler/                 #   idiomatic-sh-ryo-profiler (zero product deps)

crates/ryo/crates/
├── edges/                        # Composition & delivery (`sdk`, `cli`)
│   ├── sdk/                      #   idiomatic-sh-ryo-sdk (lib `ryo`: Engine::query, validate)
│   └── cli/                      #   idiomatic-sh-ryo (bin `ryo`: `query run` + `--limit`/render, `query validate`)
├── workflows/                    # Two independent single-use-case nu-hex@0.5.0 crates (zero workflows -> workflows)
│   ├── query/                    #   idiomatic-sh-ryo-query (ONE execution use case + localized outbound/{cache,corpus,scheduler,memory,path_globs,session_report})
│   └── validate/                 #   idiomatic-sh-ryo-validate (check + judge a RyoQL query; zero I/O, zero engine dep)
├── engine/                       # ONE pure in-memory query VM crate (`domain-adapter@0.1.0` + `domain-benchmarks@0.3.2`)
│   └── src/{screen, scan, cross_file}/
├── languages/                    # Pluggable language parsers (`interface/` + `adapters/`)
│   ├── interface/                #   idiomatic-sh-ryo-language (`domain-adapter@0.1.0` + `domain-benchmarks@0.3.2`)
│   └── adapters/{css,go,html,json,markdown,python,rust,toml,typescript}/
└── kernel/                       # Pure relational building blocks (`domain@0.2.8` / `domain-adapter@0.1.0`)
    ├── table/
    │   ├── interface/            #   idiomatic-sh-ryo-table (`domain@0.2.8`)
    │   └── adapters/store/       #   idiomatic-sh-ryo-store (`domain-adapter@0.1.0` + `domain-benchmarks@0.3.2`)
    └── {symbols, tree, relations, operators, ryoql, plan, programs}/
```

Key settled architectural decisions:

1. **Pure query vocabulary (`workflows/query`, no `lint` vs `rows` split).** Ryo is a code query engine, not a linter (Tastemaker owns severities, messages, suppressions, and pass/fail policy and maps Ryo's emitted rows into lint findings). `workflows/query` owns the **single** query execution use case; `edges/cli` applies `--limit` and table/JSON/Markdown formatting at the CLI edge. No duplicate `RowsUseCase` or `core/lint` crate.
2. **One pure in-memory `engine/` crate.** `screen`, `scan`, and `cross_file` live together as concepts inside `crates/ryo/crates/engine/` (`idiomatic-sh-ryo-engine`) under `domain-adapter@0.1.0` + `domain-benchmarks@0.3.2` — zero disk, zero cache, zero threads, zero artificial boundary glue between stages, and one clean `cargo bench -p idiomatic-sh-ryo-engine` target for hot-loop profiling.
3. **Every crate is enforced by a Tastemaker spec.** `kernel/*` → `domain@0.2.8` / `domain-adapter@0.1.0`; `languages/interface` + `engine` → `domain-adapter@0.1.0` + `domain-benchmarks@0.3.2`; `languages/adapters/*` → `idiomatic.ryo/language` + `provider-package`; `workflows/{query, validate}` → `nu-hex@0.5.0`; `edges/{sdk, cli}` → `sdk` / `cli`; `tools/perf/*` → root `tastemaker.toml` (`global-instrumentation`, `replay-runner`, `profiler-tool`, `global-tool-dependencies`).
4. **Universal `interface/` + `adapters/` convention.** Applied identically across `tools/perf/instrumentation/`, `crates/ryo/crates/kernel/table/`, and `crates/ryo/crates/languages/`.
5. **Cutover & workspace.** Until integration (`.26`) and release judgment (`.27`) pass, the shipped workspace remains `crates/ryo/Cargo.toml`; refactor packages build in `crates/ryo/tmp/Cargo.toml`. Rebasing onto `origin/main`'s `crates/` → `projects/` layout (`#97`) waits until `.26` cutover.

## Resume here

All nine `kernel/` crates (all eight domain crates plus `kernel/table/adapters/store`, [#109](https://github.com/idiomatic-sh/idiomatic/pull/109)), the single-word layout + spec enforcement pass ([#108](https://github.com/idiomatic-sh/idiomatic/pull/108), `claude/ryo-layout-v2`), and `languages/interface` (`claude/ryo-tree-language`, `ryo_language`) are published on GitHub Stack #107. Next up: **`crates/engine`**, followed by the first `nu-hex@0.5.0` crate (**`crates/workflows/validate`**) before the hard owner review pause (`tools/perf/instrumentation/adapters/*` deferred until after the pause since `crabgrind`/`perf-event2` are not in the offline cache and no product crate depends on `ryo_profile`).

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
| Layout & Standards | `tools/perf/`, `crates/ryo/crates/`, `tastemaker/specs/` | [#108](https://github.com/idiomatic-sh/idiomatic/pull/108) · `claude/ryo-layout-v2` | architecture | `edges → workflows → engine → languages → kernel` · `domain-adapter@0.1.0` · `nu-hex@0.5.0` |
| Table (`store`) | `crates/ryo/crates/kernel/table/adapters/store` | [#109](https://github.com/idiomatic-sh/idiomatic/pull/109) · `claude/ryo-tree-store` | .16 | [Spec](outbound/store/spec.md) · [QA](outbound/store/qa.md) |
| Language (`interface`) | `crates/ryo/crates/languages/interface` | `claude/ryo-tree-language` | .15 | [Spec](outbound/language/spec.md) · [QA](outbound/language/qa.md) |

All eight kernel crates run on `idiomatic.arch/domain@0.2.8` + `idiomatic.arch/concept@0.3.2` + `idiomatic.arch/subconcept@0.1.0` + `idiomatic.ryo/domain-benchmarks@0.3.2` (enforcing unbypassable `role-filenames` across `src/**` and single-level `src/<concept>/concepts/<subconcept>/` sub-concepts), while `tools/perf/{instrumentation/interface, runners/{replay, profiler}}` run under root `tastemaker.toml` (`global-instrumentation`, `replay-runner`, `profiler-tool`, `global-tool-dependencies`).

Multi-corpus replay (`django`, `dagster`, `vscode`, `ruff` via `tools/perf/runners/replay/corpora.toml` and `ryo_replay::Suite::run_corpus_matrix`) is verified green across **all eight** kernel crates: `table` (`108/108`), `symbols` (`88/88`), `tree` (`156/156`), `relations` (`124/124`), `operators` (`228/228`), `ryoql` (`1408/1408`), `plan` (`780/780`), and `programs` (`140/140`) — `3,032/3,032` checks passed, `0` failed. Independent Claude Code Opus reviews on `plan` and `programs` are resolved with regression tests and recorded in [Plan QA](domain/plan/qa.md) and [Programs QA](domain/programs/qa.md); canonicalizing local step operands in `plan` reduced `ruff` merged nodes by 34.5% (`275 -> 180`) and `vscode` from `213 -> 202`. [Operators QA](domain/operators/qa.md) · [RyoQL QA](domain/ryoql/qa.md) · [Traced store](../../crates/kernel/operators/tests/support/tables/fake.rs)

## Remaining crates (execution order)

| Order | Target path | Package / lib | Tastemaker spec | Contract reference | Child Bead |
|---|---|---|---|---|---|
| **1 (next)** | `tools/perf/instrumentation/adapters/*` | `idiomatic-sh-ryo-profile` / `ryo_profile` | `global-tool-dependencies` | [profile](outbound/profile/spec.md) | `.28` |
| **3** | `crates/ryo/crates/languages/interface` | `idiomatic-sh-ryo-language` / `ryo_language` | `domain-adapter@0.1.0` + `domain-benchmarks@0.3.2` | [language](outbound/language/spec.md) | `.15` |
| **4** | `crates/ryo/crates/languages/adapters/{css..typescript}` | `idiomatic-sh-ryo-{lang}` | `idiomatic.ryo/language` + `provider-package` | [languages](languages/spec.md) | `.20` |
| **5** | `crates/ryo/crates/engine` | `idiomatic-sh-ryo-engine` / `ryo_engine` | `domain-adapter@0.1.0` + `domain-benchmarks@0.3.2` | [screen](application/screen/spec.md), [execute](application/execute/spec.md), [project](application/project/spec.md) | `.12`–`.14` |
| **6** | `crates/ryo/crates/workflows/validate` | `idiomatic-sh-ryo-validate` / `ryo_validate` | `nu-hex@0.5.0` (1 use case) | [validate](inbound/validate/spec.md) | `.22` |
| **7** | `crates/ryo/crates/workflows/query` | `idiomatic-sh-ryo-query` / `ryo_query` | `nu-hex@0.5.0` (1 use case; localized `outbound/{cache,corpus,scheduler,memory,path_globs,session_report}`) | [lint](inbound/lint/spec.md) (pure query rename), [cache](outbound/cache/spec.md), [corpus](outbound/corpus/spec.md), [scheduler](outbound/scheduler/spec.md) | `.17`–`.19`, `.21` |
| **8** | `crates/ryo/crates/edges/{sdk, cli}` | `idiomatic-sh-ryo-sdk` (`ryo`), `idiomatic-sh-ryo` (`ryo_cli`) | `idiomatic.arch/sdk`, `idiomatic.arch/cli` | [SDK](edges/sdk/spec.md), [CLI](edges/cli/spec.md) (`--limit`/table render at edge) | `.23`, `.24` |
| **9** | Integration, benchmarks, cutover & release judgment | — | — | [BUILD](BUILD.md) | `.25`–`.27` |

## How to land one crate

1. Read its `spec.md` directory tree, `brief.md`, `sheet.md`, signed `api.txt`, `moves.tsv` and `tests.tsv`. Follow each move to its actual caller and each original test to its executable replacement. Check `tests/fit.rs` as an external consumer and record evidence in `qa.md`. For a conflict or inherited failure, cite the caller, source and measured impact, take it to the contract owner and continue independent work. [BUILD §6](BUILD.md#6-if-the-work-order-is-wrong)
2. Keep records passive. Put decisions with the caller that needs them. Express required inputs with domain primitives and model absence only when meaningful. Have the composition root choose collaborators and inject them when constructing the service. [Architecture](PATTERN.md) · [Ryo ownership skill](../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
3. Restore independent captured inputs and expected outputs in the crate. D8 keeps fixtures, fakes and helpers private to their owning package. Drive real ports through a `ReplayCase`; for nu-hex, exercise each specified use case, service and concrete adapter independently. All domain, domain-adapter, and engine crates register their replay subjects through `ryo_replay::Suite::run_corpus_matrix`, which enforces the standard four-corpus matrix (`STANDARD_CORPORA = ["django", "dagster", "vscode", "ruff"]`) at replay time and is cross-checked by `crates/ryo/scripts/verify-domain-suites.py`. Use `crates/ryo/scripts/capture-corpus-fixtures.py` to inspect pinned revisions (`django` `36b5f39d93`, `dagster` `176cae912b`, `vscode` `1c26ea3347`, `ruff` `3ccbf96311`), extract build-139 (`2a207464ce`) rules/fragments, and write/verify hash-pinned `case.toml` manifests. Record points, counts, outcomes, allocations and paired timings as applicable. Preserve separate verdicts for correctness, historical costs and any signed absolute budget. Compare the winning fork **per mechanism**; `5e10c3cbdd` is a Python reference, and build 139 (`2a207464ce`) supplies the documented historical comparisons. [Replay contract](profiling.md#replaycase-and-the-shared-runner) · [Measured upgrades](upgrades.md)
4. Run the package gates, native Tastemaker, signed API comparison and affected callers. From the repository root with pinned tools and cached dependencies:

```sh
p=idiomatic-sh-ryo-store
m=crates/ryo/tmp/Cargo.toml
cargo +1.100.0 test --offline --locked --manifest-path "$m" -p "$p" --all-features --no-fail-fast
cargo +1.100.0 clippy --offline --locked --manifest-path "$m" -p "$p" --all-targets --all-features -- -D warnings
cargo +1.100.0 bench --offline --locked --manifest-path "$m" -p "$p" --bench performance
asymptote check --root crates/ryo --groups check
```

On this stack, compare the PR with its actual base using `asymptote check --root crates/ryo --since <base-ref>`. In CI, run the registered `joined-lints` and `joined-build` tools through their declared groups. Ask the owner before registering a new check or accepting a higher baseline. Commit and push code, specs and QA each turn. Restack consumers, verify remote PR heads and run independent review on the joined changes. Give each finding a disposition and regression proof before advancing. [Landing gates](scope-build.md#crate-pr-landing-gates) · [Review questions](REVIEW-CHECKLIST.md#accepted-feedback-review)

## Release signoff

.27 requires identical findings on twelve workloads and the frozen scored results of Ruff 12,770/13,167, Oxlint 2,644/2,687 and Clippy 1,015/1,015. Compare CPU with one worker, wall time with ten, peak heap, warm run, one-edit run and startup. Use the current BUILD targets and same-window reference comparisons. For Django the six targets are **4.61 s, 0.91 s, 271 MiB, 32 ms, 177 ms and 74 ms**. G1 checks instructions, G2 peak memory and G3 allocator calls. G4 excludes test code from release images. G5 proves real metering in the metered image and its absence from the plain one. G6 checks a default install. Keep SDK replay and the real process receipts distinct. [Targets and method](BUILD.md#2-success-criteria) · [G1–G6](gate-nocopy.md) · [Parity and gate evidence](gate-outcome.md)
