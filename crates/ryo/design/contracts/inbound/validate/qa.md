# QA: inbound/validate

Current verdict: **PASS (ruled)**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.21`.

Reviewer items not counted, by the coordinator's ruling:

- items about qa.md: qa.md is this generated record, not a page builders follow.
- a probe asserting what its own local mock returns uses no other crate's test code (D8 is met).

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | ” heading at review4-validate/last.txt:4. Lines 5–8 list the four findings supplied as items 2–5. The count covers those four and item 6. Crate references below are relative to the frozen inbound/validate directory.; \| Item \| Verdict \| Evidence \|; \|---\|---\|---\|; \| 2. MOVE 1 \| PASS \| spec.md:213–216 gives the first matching declaration authority even when later columns differ. brief.md:204–205 and tests.tsv:10 require reversing the declarations and checking that the result follows the new first schema. Build 139 at 2a207464c, crates/ryo/crates/executor/src/check_session.rs:620–622, selects and uses that first match. \|; \| 3. H3 probe construction \| PASS \| fit.rs:475 implements Check on the local CheckFake and fit.rs:491 implements Lower on the local JudgeFake. fit.rs:506–508 passes both and the local ScriptedLanguage through validate’s factories. \|; \| 4. D2 named lookup \| PASS \| spec.md:229 assigns first-match resolution to Check. fit.rs:137–150 appends the linked declarations after the explicit schemas, preserving column names and kinds. sheet.md:274, moves.tsv:13 and qa.md:61 agree on order and lookup. \|; \| 5. D8 adapter tests \| PASS \| brief.md:202–203 requires local Check and Lower mocks and scripted results for both adapter factories. moves.tsv:25 and :32 and tests.tsv:10 and :12 assign those same local collaborators to the adapter tests. \|; \| 6. Self-containment across all nine files \| FAIL \| qa.md:45 still says contract cases are shared, and qa.md:10 names validate/fixtures/contract.rs as their source. This contradicts spec.md:220–221 and sheet.md:355. fit.rs:582–585 independently constructs a ryoql query and asserts ryoql’s root-ID behavior without calling validate. tests.tsv:4 also assigns assertions on SDK exports to validate’s use_case_test.rs. point-evidence.py:55–62 and :88–90 require ryoql’s own check counts and outcomes in the validate profiling probe. \| |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/validate.md` of the evidence repository (lines re-checked since are in the table above).
