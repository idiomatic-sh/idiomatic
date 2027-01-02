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

## Hard Laws

- **Mandatory active-worktree skills:** Read the applicable `.agents/skills/*/SKILL.md` from the active worktree before editing or delegating, and require every delegated subagent to read them first.
- **Start from `tm scaffold` and keep `tm check == 0`:** Run `tm explain` on a sibling, generate new roles with `tm scaffold`, and stay in the no-compile `tm check <path>` / `asymptote check --tool tastemaker` loop at `0` errors continuously. When a shared pattern is missing or wrong, update its spec, template, and rule first. See [tastemaker](.agents/skills/tastemaker/SKILL.md) and [enforce-with-tools](.agents/skills/enforce-with-tools/SKILL.md#start-from-tastemaker).
- **Profiling inner loop first:** Prove `0` steady-state allocations and bounded peak bytes via `dhat` (`tests/**/allocations.rs`) and profile hotspots in 1–3 s via crate-local `benches/` (`ryo-replay` / `ryo-profiler`) before running outer-loop benchmarks. For local outer-loop builds, use `--profile dev-release` in `tools/perf/e2e-gate/runner` or `--config 'profile.release.lto="thin"' --config 'profile.release.codegen-units=16'` in workspace crates; reserve single-CGU fat-LTO strictly for final verification. See [perf-iteration](.agents/skills/perf-iteration/SKILL.md).
- **Zero fallbacks, ever:** Never write, keep, or disguise a fallback path (no slow-path fallbacks, no "conservative" `Check`/`Probe`/`verify_empty` escape hatches, no whole-file `residual` or catch-all re-evaluators behind a fast path, no prefilter-then-legacy-loop wrappers, and no "unsupported construct -> old engine" branches). Lower the full workload natively into the canonical executor, delete catch-all interpreters, fail loudly at compile or startup time on unhandled constructs, and propagate this law as a hard gate to every subagent.
