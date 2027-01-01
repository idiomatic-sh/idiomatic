# Repository instructions

Before changing code anywhere in this repository, read all relevant skills below (every skill lives in `.agents/skills/`). Follow their applicable workflows and the product specs.

- [architecture](.agents/skills/architecture/SKILL.md)
- [tastemaker](.agents/skills/tastemaker/SKILL.md)
- [asymptote](.agents/skills/asymptote/SKILL.md)
- [ryo](.agents/skills/ryo/SKILL.md)
- [enforce-with-tools](.agents/skills/enforce-with-tools/SKILL.md)
- [prior-art-first](.agents/skills/prior-art-first/SKILL.md)
- [fix-at-source](.agents/skills/fix-at-source/SKILL.md)
- [interface-ownership](.agents/skills/interface-ownership/SKILL.md)
- [ryo-structural-laws](.agents/skills/ryo-structural-laws/SKILL.md)
- [benchmark-correctness](.agents/skills/benchmark-correctness/SKILL.md)
- [testing-contracts](.agents/skills/testing-contracts/SKILL.md)
- [perf-iteration](.agents/skills/perf-iteration/SKILL.md)
- [ci-cd](.agents/skills/ci-cd/SKILL.md)
- [adversarial-review](.agents/skills/adversarial-review/SKILL.md)

Search proven algorithms, libraries, and tools before designing non-trivial systems. When existing code conflicts with a locked invariant, replace it cleanly from scratch instead of bolting on fallbacks or degraded modes.

## Hard Law: Mandatory Repo Skills, Tastemaker, and Profiling Discipline

- **Always load repo skills from the active worktree first.** Before editing code or delegating to any coding/review subagent, read the applicable `.agents/skills/*/SKILL.md` from the active worktree and require every delegated subagent to read them first.
- **Start from `tm scaffold`.** Before hand-writing a new crate, concept, port, adapter, or module, run `tm explain` on a sibling and generate the role with `tm scaffold` per [tastemaker](.agents/skills/tastemaker/SKILL.md) and [enforce-with-tools](.agents/skills/enforce-with-tools/SKILL.md#start-from-tastemaker).
- **Stay in the no-compile `tm check` loop until clear.** Never pile up Tastemaker violations while iterating or compiling. Keep `tm check <path>` / `asymptote check --tool tastemaker` at `0` errors continuously — fix violations immediately, never defer them to "later".
- **Use our profiling inner loop before outer-loop benchmarks.** Never guess at perf fixes or burn time on whole-repo fat-LTO builds during inner-loop tuning. Always:
  1. Prove `0` steady-state allocations AND bounded peak bytes via `dhat` (`tests/**/allocations.rs`) first.
  2. Profile hotspots in 1–3s via crate-local `benches/` (`ryo-replay`) and `ryo-profiler` / `Instruments` spans.
  3. Use thin-LTO parallel-CGU release overrides (`--config 'profile.release.lto="thin"' --config 'profile.release.codegen-units=16'`) for local outer-loop runs; reserve single-CGU fat-LTO strictly for the single final verification run.

## Hard Law: Zero Fallbacks, Ever

- **Never write, keep, or disguise a fallback path.** No slow-path fallbacks, no "conservative" `Check`/`Probe`/`verify_empty` escape hatches, no whole-file `residual` or catch-all `RelTable` re-evaluators behind a fast path, no prefilter-then-legacy-loop wrappers, and no "unsupported construct -> old engine" branches.
- **Make the canonical path the executor, not a prefilter.** Lower the full workload natively into the canonical representation so it executes and emits results directly.
- **Enforce zero fallbacks structurally.** Delete catch-all interpreters and fail loudly at compile or startup time (for example, panic on any unhandled construct) instead of relying on prose alone. When a construct is missing, extend the primary representation natively.
- **Propagate this law to every subagent.** Every delegated task and spike must treat zero fallbacks as a hard structural gate.

Follow the [Tastemaker scaffold workflow](.agents/skills/enforce-with-tools/SKILL.md#start-from-tastemaker) for new components and refactors. Generate the replacement first, port behavior and proofs, then remove the old path. When a pattern is missing or wrong, update its shared spec, template and rule first. Check a fresh scaffold and run the same checks as CI.
