# Repository instructions

Before changing code, read [.agents/skills/architecture/SKILL.md](.agents/skills/architecture/SKILL.md), [.agents/skills/prior-art-first/SKILL.md](.agents/skills/prior-art-first/SKILL.md), and [.agents/skills/fix-at-source/SKILL.md](.agents/skills/fix-at-source/SKILL.md), and follow the relevant product specs.

Search proven algorithms, libraries, and tools before designing non-trivial systems. When existing code conflicts with a locked invariant, replace it cleanly from scratch instead of bolting on fallbacks or degraded modes.

## Hard Law: Zero Fallbacks, Ever

- **Never write, keep, or disguise a fallback path.** No slow-path fallbacks, no "conservative" `Check`/`Probe`/`verify_empty` escape hatches, no whole-file `residual` or catch-all `RelTable` re-evaluators behind a fast path, no prefilter-then-legacy-loop wrappers, and no "unsupported construct -> old engine" branches.
- **Make the canonical path the executor, not a prefilter.** Lower the full workload natively into the canonical representation so it executes and emits results directly.
- **Enforce zero fallbacks structurally.** Delete catch-all interpreters and fail loudly at compile or startup time (for example, panic on any unhandled construct) instead of relying on prose alone. When a construct is missing, extend the primary representation natively.
- **Propagate this law to every subagent.** Every delegated task and spike must treat zero fallbacks as a hard structural gate.

Follow the [Tastemaker scaffold workflow](.agents/skills/enforce-with-tools/SKILL.md#start-from-tastemaker) for new components and refactors. Generate the replacement first, port behavior and proofs, then remove the old path. When a pattern is missing or wrong, update its shared spec, template and rule first. Check a fresh scaffold and run the same checks as CI.
