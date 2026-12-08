# QA: domain/plan

Current verdict: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.8`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |
| 4d | the last item | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/plan.md` of the evidence repository (lines re-checked since are in the table above).

## Implementation review, 8 December

Independent build review conducted via Claude Code CLI (`claude -p --model opus --effort medium --no-session-persistence`) against commit `9559abe587` (`origin/claude/ryo-tree-ryoql..HEAD`) and `domain/plan/{spec.md,api.txt,tests.tsv}`:

- **P0 blockers:** 0 (initial `columns_read` finding downgraded to P1 after confirming build 139 had the same `skip(1)`, and fixed anyway).
- **P1 findings fixed:**
  1. Producer alias numbering in `lower/service/intern.rs`: pre-assigned `producer {i}` in first-seen order across `pack.rules` (matching build 139 `executor/src/lower.rs:94-101`) instead of numbering by failure order.
  2. Observing-pack refusal scoping in `lower/service.rs` and `lower/service/intern.rs`: restricted observing-pack refusal to rules with observations so independent `Emits` rules in the same pack survive.
  3. `group-digest` output type in `typing/service/groups.rs`: corrected digest column kind from `CellKind::Symbol` to `CellKind::Number` (matching `group_digest/item.rs` and build 139).
  4. `ordered-dfs` output headings in `typing/service/graph.rs`: removed extraneous `order` heading so `judge` headings match runtime output `[keys..., root, source, destination, edge, output]`.
  5. Bound observations on deferred rules in `expansion/service/relations.rs`: checked `bound_observations` on both expansion passes instead of only when `ObservationVisibility::Closed`.
  6. Missing `scope_only` (`ProjectOnly` / `Unsliced`) partition check in `partition/service/{anchors,crossings,slice}.rs`: resolved `filesystem.file` through the injected `Catalog` (preserving `fact-reads-through-lookup` compliance) and returned `RuleCut::ProjectOnly` + `RuleSlice::Unsliced` whenever every base is project-held, hosted, or `filesystem.file` (matching spec §5 / build 139).
  7. `columns_read` skipping first argument of `Call` / `List` in `passes/service/expressions.rs`: removed `.skip(1)` so `concat(r.text, l.kind)` preserves right-input reads and does not falsely mark probe-only semijoins.
  8. Logical merge operand canonicalization in `lower/service/logical.rs`: canonicalized local step operands in `MergedNodeKey` via `remap_call` so identical steps at different local indices merge to one `PlanNodeId`.
  9. Single-emitter pack split condition in `lower/service.rs`: changed to `emitting_count == 1` per spec §7 (`spec.md:866-869`).
  10. `typing/service_test.rs`: replaced all 13 empty expected substrings in `assert_refused` with exact refusal wording assertions, plus added regression tests for `group-digest`, `ordered-dfs`, producer alias ordering, independent emitter survival, `scope_only` `ProjectOnly`, logical merge across different local step indices, and `concat` arg 0 reads.
  11. `tastemaker/rules/schema-confined/0.2.0/rule.toml`: updated `why` documentation and added negative refusal scenarios proving downstream internal/foreign paths and unimported/foreign-qualified enums/variants remain rejected (`tm validate schema-confined` green).
- **P2 findings fixed:** `lower::service::node()` now panics cleanly on missing binding/step (matching its doc comment), `type_axis` checks `id`/`parent`/`child` columns and `related` uniqueness, `type_edge_walk` checks `DuplicateOutput` on keys, fragment memoization in `expansion/service/lowering.rs` skips cross-rule sharing when a rule carries custom tables or observations, and `partition/service/anchors.rs` renamed private `HostFiles` -> `HostedFileColumns` to prevent a cross-crate name collision with `ryo_programs::HostFiles`.
- **4-corpus replay & gates:** `django`, `dagster`, `vscode`, and `ruff` verified green (`CHECK-SUMMARY passed=780 failed=0`), `verify-domain-suites.py` green (42 lib, 1 contract, doc), B2 `listing-diff.py ryo_plan` zero diff, D2 `check-files.py` clean, strict `clippy --all-targets --all-features -- -D warnings` clean, and workspace `tm` returns `findings: [], suppressed: []`.
