---
name: adversarial-review
description: Run before merging major PRs, CI changes, perf waves, or releases, and when presenting plans or benchmarks.
---

# Adversarial review

Green linters and `tm check == 0` aren't enough.

## 2-stage gate

1. **Self-review as you go:** Check your own diff against `interface-ownership`, `enforce-with-tools`, `tm check`, and `e2e-gate` for dependency inversion (DIP) and dependency injection (DI). Can the composition root swap an implementation without editing a consumer? Check for workarounds and missing proofs.
2. **Dual-harness review (required for CI, perf waves, and every release):** Run two independent read-only reviews with no shared author context:
   - **Driving harness:** fresh-context adversarial subagent.
   - **Another available CLI harness:** e.g. `claude -p "<prompt>" --allowedTools "Read,Grep,Glob,Bash(git:*)" < /dev/null`, `codex`, or `agy`.
   - Never merge a release PR until both return GO and all Blocking/Major findings are fixed.
   - Triage every Blocking/Major finding into a general rule/CI check or a contract test (tighten the rule first if a workaround slipped past Tastemaker).

## Pessimistic take & tables

- At every milestone, plan, or benchmark readout, include a brief **Pessimistic Take** (ceilings, drag, blind spots) with concrete mitigations baked into the plan.
- Use Markdown tables with consistent units (`s` vs `s`, `MB` vs `MB`) for comparisons, inventories, scorecards, and findings.
