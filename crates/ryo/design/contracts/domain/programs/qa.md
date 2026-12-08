# QA: domain/programs

Current verdict: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.9`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |
| 4d | the last item | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/programs.md` of the evidence repository (lines re-checked since are in the table above).

## Implementation review, 8 December

Independent build review conducted via Claude Code CLI (`claude -p --model opus --effort medium --no-session-persistence`) against commit `3724905835` (`origin/claude/ryo-tree-plan..HEAD`) and `domain/programs/{spec.md,api.txt,tests.tsv}`:

- **P0 blockers:** 0.
- **P1 findings fixed:**
  1. `bind::service::input` returning `Absent` for project-scope catalog inputs read only in the closed half (and leaking `Project` from refused bindings): updated `fill_remaining_ordinary_inputs` to classify all `RowScope::Project` catalog relations deterministically and removed mutation from the `ProjectFacts` refusal branch; updated `dagster/expected.capture` (`BIND_INPUT 7 project:manifest-diagnostic`) and added regression coverage.
  2. `classify_catalog_base` dropping `FactForm::Filled` relations for `BindLanguage::Unclaimed` and `Supply::{Tree,Unavailable}` instead of retaining them in `filled` (matching build 139 `check_session.rs:658-665` and spec §7): now consults `Catalog::fact_form` for `Unclaimed` and non-`Embedded` claimed supplies so optional/unavailable relations report unknown rather than absent; updated `reads_unclaimed` and added regression coverage for both `FactForm::Filled` and `FactForm::NodeTable`.
- **P2 findings fixed:**
  - Enforced `pre_refused` precedence before `plan.indices` in `load/service/assemble.rs` and updated `tests/support/instruments/fixtures.rs` to use real parsed `RuleText::Written` inputs.
  - Restricted `RuleCoverage.{reads,negative_file,negative_project}` in `load/service/admission.rs` to catalog relations (matching build 139 `completeness.rs:51-56`) and updated `django`/`dagster` expected captures.
  - Made `partial_faults` in `bind/service/merge.rs` keep the first fault per dense ordinal (consistent with `load`), refused unresolvable emit keys against non-empty prepared shapes, handled short parser outputs in `load/service/parse.rs`, removed the dead `request_index` field and synthetic zero fallback in `merge.rs`, and refused `BindingSlice::FileSlice` bindings on unsliced rules.
- **4-corpus replay & gates:** `django`, `dagster`, `vscode`, and `ruff` verified green (`CHECK-SUMMARY passed=140 failed=0`), `verify-domain-suites.py` green (49 lib, 1 contract, 2 doctests), B2 `listing-diff.py ryo_programs` zero diff, strict `clippy --all-targets --all-features -- -D warnings` clean, and obsolete `legacy-domain@0.1.0` / `domain@0.1.4` / `concept@0.2.5` removed as all 8 domain crates now run on `idiomatic.arch/domain@0.2.7`.
