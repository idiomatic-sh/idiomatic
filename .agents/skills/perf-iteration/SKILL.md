---
name: perf-iteration
description: Profile, run crate-local replay loops with Asymptote BMF ratchets, and benchmark across symmetric multi-language corpora.
---

# Perf iteration

Make measurement part of the executable role’s Tastemaker spec. Require an independently selectable replay, a checked answer and identifiable production measurements. Inject the recorder at the composition root. Exercise the real path and prove a disconnected recorder fails. Use the same timing and allocation checks locally and in CI. Document gaps in coverage before relying on a profile.

Bounce between an **outer loop** (whole program) and an **inner loop** (captured cut of a hot crate), ratcheting wins with Asymptote BMF.

## Outer loop (whole program)

Follow this exact 5-step cycle on every performance iteration:

1. **Measure broad + local across all 10 repos** (3 massive repos × 3 languages + TM `projects/ryo`: TypeScript `typescript`/`vscode`/`kibana`, Rust `zed`/`servo`/`rust`, Python `airflow`/`pytorch`/`core`, plus Tastemaker `projects/ryo`). Pick the **single largest real wall/CPU/RSS issue** across all 10 — never wormhole locally on a single repo, and **never use tiny subset proxies** (e.g., 50-file slices) that hide quadratic or RSS blowups.
2. **Consider RyoQL / `ryo-plan` first.** Before touching the engine, ask whether the bottleneck is a missing RyoQL primitive or compile-time structural law. Any new concept must be added cleanly via a typed interface and compile-time law (zero language or rule leakage).
3. **Update RyoQL (and rules) if applicable.**
4. **Fix the engine behind a granular, profiled `*ServicePort` interface.** Decompose hot paths into isolated single-concept ports with forced `Instruments` profiling and delete fragile heuristics rather than stacking them.
5. **Repeat across all 10 repos** until we beat live upstream `1w` cold wall time, CPU time, and peak RSS across the board with exact parity.

Core invariants:

- **Single-worker (`1w`) first.** Optimize and report `1w` cold wall time, CPU time, and peak RSS before scaling to multi-worker (`10w`). Multi-core parallelism must never mask single-thread waste.
- **Zero-materialization default.** Do not eagerly materialize full per-file syntax or semantic tables or intern every symbol when rules can evaluate directly over the parsed AST and source bytes. Store compact summaries only when a rule genuinely requires cross-file or project-scope facts (such as comparing directories, files, modules, or classes across file boundaries).
- **Zero fallbacks in performance paths.** Never treat a fast path or trie as a prefilter in front of a whole-file fallback evaluator, and never leave silent pushdown/screening denylists that punt work to post-walk evaluators. Every rule executes and emits natively through the primary engine, enforced by deleting catch-all interpreters and panicking at compile or startup time on any unhandled construct.
- **Standalone proof before workspace wiring.** For major engine or algorithmic overhauls, prove the pure new algorithm in an isolated standalone binary (without linking legacy engine or store crates) at exact `0/0` parity and target `1w` speed and RSS before replacing production workspace crates behind the engine port.
- **Fast iteration builds.** Use a thin-LTO parallel-CGU release profile (`dev-release`) during local perf iteration; reserve single-CGU fat-LTO release builds strictly for final verification and release gates.
- Run `e2e-shootout --profile-stages --profile-self-time self.tsv` and `--profile-ryoql` with the full corpus arguments. Rank stages, AST kinds, rules, and clauses by real time/RSS, then inspect rule, operator and point rows separately.
- Run `e2e-shootout floor --repo-root ROOT --mode LANGUAGE --screen-kinds RULES.json --verify-oracle FINDINGS.jsonl` on the same files. Require zero missed findings when screening by the native syntax kinds listed for each rule.
- Repeat the uninstrumented gate for wall time, CPU, peak RSS and parity across all 10 repos.
- **Symmetric corpora:** Always run all 3 massive repos per language (`typescript`/`vscode`/`kibana`, `zed`/`servo`/`rust`, `airflow`/`pytorch`/`core`) plus Tastemaker `projects/ryo`.
- **Capture a cut:** Run the full program once to capture real boundary inputs/outputs for the hottest crate(s).

## Inner loop (hot crate cut)

- Iterate in 1–3s inside the hot crate using `benches/` replay (`tools/perf/runners/replay`) and `dhat` `allocations` tests instead of full-repo runs on every edit. Prefer captured real-corpus replays over synthetic microbenches so inner-loop wins translate to the outer loop.
- Emit **Asymptote BMF** (`output = "bmf"`) and ratchet floors down (`asymptote check` / `asymptote down`), separating deterministic allocation/count locks from noisy wall timers.

## When to bounce

- **Outer loop** drives step-change architectural leaps across crates; **inner loop** extracts proven local headroom inside one hot crate.
- Exit the inner loop as soon as returns diminish or the bottleneck moves — don't micro-polish a crate that's no longer a top outer-loop cost.
- Bounce back to the outer loop to verify macro Wall/CPU/RSS + parity, ratchet floors, and re-profile for the next bottleneck.
