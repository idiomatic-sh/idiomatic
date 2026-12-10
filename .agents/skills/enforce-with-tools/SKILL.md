---
name: enforce-with-tools
description: Turn any missed convention, manual verification gap, or review finding into a permanent, general automated check instead of relying on memory or manual inspection.
---

# Enforce conventions with tools

Whenever the user has to ask whether an agreed design choice or convention was followed, a pattern drifts, or something has to be checked by hand to gain confidence, do not stop at fixing the one instance or promising to remember next time. Propose and employ a permanent automated check so the entire class of mistake cannot recur and confidence comes from tooling rather than manual verification.

## Choose the right enforcement layer

1. **General `idiomatic.arch` Tastemaker rule (default for structural, syntactic, dependency, or layout invariants):**
   - Author the rule under top-level `tastemaker/rules/` and wire it into the shared specs (`idiomatic-rust`, `idiomatic-project`, `domain`, `domain-adapter`, `nu-hex`) so every project in the repository inherits it.
   - **A great rule prevents any instance of the class.** Derive collaborators, contracts, and roles structurally from the AST, types, manifests, or clean rule parameters. Never hardcode a specific crate name, trait name, single-letter generic convention (`T`, `P`, `I`), or legacy string inside a general rule query.
   - **Test adversarially against workarounds.** Before declaring a rule done, try to defeat it: renaming functions, smuggling collaborators via `&impl Fn` closures or renamed facade traits, hiding free functions inside nested `mod`/`const _` blocks, using `#[cfg_attr(..., allow(...))]`, or using alternate Cargo target layouts (`tests/<name>/main.rs`). Write both pass and fail `[[scenarios]]` and run `tm validate` until zero versions fail.
   - **Separate hard invariants from soft guidelines.** Keep diagnostic messages accurate: an architectural invariant must be fixed; a soft guideline (such as `file-length` on production source) must state clearly that cohesive hot kernels and services may stay whole with a documented `// ignore: <rule> - <reason>` rather than being shredded or worked around. Test files are exempt from `file-length` so suites are never artificially split.
   - **Strict at crate/concept seams, lean inside private hot algorithms.** Enforce full `nu-hex`, `domain`, and `port` discipline at every crate and domain-concept boundary (`interface.rs`, DI via `*Env`/`Service::new`, passive `types.rs`/`schema.rs`), without forcing artificial trait/factory boilerplate or file shredding inside private leaf execution algorithms (such as `kernels/concepts/band` or `flat_eval`).
   - **Never mutate published rule/spec versions in place.** Bump to a new version and preserve full historical `CHANGELOG.md` entries.
   - **Never add per-file or per-symbol allowlist params to `tastemaker.toml` as a workaround.** Fix the code or fix the rule's structural predicate instead.
   - **Never bucket core DI/architecture rule failures as template/spec drift.** Failures on core rules (`no-collaborator-params`, `no-packed-strings`, `edges-apart`, `no-process-globals`, etc.) must always be triaged as real findings, never dismissed alongside noisy template drift.

2. **Shared test-harness helper or CI check (for semantic guarantees static AST rules cannot prove):**
   - Use a shared harness helper (for example, scaling row/cell count N vs 4N in allocation tests) or a CI verification script beside existing contract checks (for example, scanning unparsed snapshot formats like `.stderr`/`.snap` or cross-checking spec prose against compiled enums).

## Mandatory 2-stage review gate on every PR

Do not rely on `tm check == 0` alone to declare work clean:

1. **Stage 1 — Adversarial self-review (proactive, as you go):** Audit the change yourself against our living tools and skills (`interface-ownership`, `tm check`, `e2e-gate.py` — DI discipline, passive `types.rs`/`schema.rs`, local test fakes, real crossing & N/4N allocation proofs, measuring-point completeness, replay coverage, and zero sneaky workarounds). Fix what you catch and report candid feedback immediately.
2. **Stage 2 — Independent adversarial review:** Run an independent read-only adversarial review with a **fresh-context independent adversarial reviewer** (for example, Claude, Codex, or a fresh read-only adversarial subagent with no shared author context). When an adversarial reviewer exposes a workaround that slipped past Tastemaker, tighten the rule first, re-run `tm validate`, and then redo the code fix against the stricter rule.

## Proactively check progress and propose rule or spec improvements

Make this an explicit step at the end of every PR or milestone — never wait to be asked:

- Inspect your own diff and review cycle for:
  - **Sneaky workarounds or blind spots** that got past existing checks -> propose a general `idiomatic.arch` rule or CI check to close the class permanently.
  - **Recurring mechanical boilerplate or lint/spec collisions** (for example, a restriction lint fighting a role-file convention, or a spec rule forcing a suppression on a valid pattern) -> propose the cleanest rule or spec improvement before it spreads across more crates.
  - **Post-review rule triage (mandatory after every independent adversarial review):** triage every Blocking and Major finding into either (a) **codify** as a general `idiomatic.arch` rule, spec upgrade, or shared harness/CI check, or (b) **keep as a semantic/contract test** (when the guarantee cannot be proven statically), and report that verdict automatically alongside the fix summary.
- Include a brief **Rule & Spec Improvement Check** section in every PR handoff/review summary (either concrete proposals for the user to approve, or an explicit note that nothing new surfaced).

## Proactively surface the adversarial / pessimistic take

Never wait for the user to ask "what's the pessimistic take?" or "are we confident?". At every milestone, architectural proposal, benchmark readout, or roadmap decision, proactively include a concise **Pessimistic / Adversarial Take** covering:

- **Structural ceilings & architectural tensions:** where the current design could plateau (perf, memory, complexity, migration cost) and what paradigm shift would be needed to break past it.
- **Velocity & tooling drag:** where process, ceremony, noisy lint/rule baselines, or unmerged PR stack debt are actively slowing progress.
- **Blind spots & ungated regressions:** what is *not* yet automatically enforced or measured end-to-end and could silently regress.
- **Concrete mitigations baked into the plan:** whenever you identify a risk and its mitigation, bake the mitigation directly into the execution plan and deliverables upfront — never leave it as a passive footnote or afterthought.

## Structured reporting

- Present structured comparisons, repeatable points, inventories, scorecards, and review findings as clean Markdown tables whenever possible.
- Keep units consistent across columns (for example, seconds vs seconds, MB vs MB) so rows can be scanned and compared directly without mental conversion.
