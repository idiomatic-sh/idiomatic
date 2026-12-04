# QA: languages

Current verdict: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.19`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | header at review4-languages/last.txt:3. The two findings on lines 4–5 are items 2 and 3.; \| Item \| Result \| Deciding evidence \|; \|---\|---\|---\|; \| 2. H3 walk cases \| FAIL \| outbound/language/api.txt:889–890 puts the case helper under NO LONGER PUBLIC. languages/brief.md:141–143 and :385 give all nine providers a direct walk test with local doubles. But languages/qa.md:44 still specifies the foreign language/fixtures dev dependency for those walk tests. \|; \| 3. D8 delivery of cases \| FAIL \| languages/spec.md:363 settles ownership in each provider, and :371 now concerns I001. languages/brief.md:387 assigns project coverage to all nine. languages/qa.md:44 still attributes foreign fixture delivery to D8 and assigns project cases only to the four manifest readers. \|; \| 4. Self-containment across languages/ \| FAIL \| In addition to the foreign test dependency at languages/qa.md:44, languages/fit.rs:844–845 compares TreeRead::ordinal_of with FileTree::ordinal_of. Both sides come from the dependency. The assertion exercises tree behavior without calling a provider. languages/api.txt:16 identifies ordinal_of as domain/tree behavior. \|; Reviewed all 11 files in the frozen languages/ directory, including both ledgers, the fit probe and the three verification scripts. |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |
| 4d | the last item | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/languages.md` of the evidence repository (lines re-checked since are in the table above).
