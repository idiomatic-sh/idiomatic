# QA: domain/ryoql

Current verdict: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.7`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | ” heading at review4-ryoql/last.txt:4. Lines 5–7 give exactly the three findings requested in items 2–4.; 2. PASS — H3(d). fit.rs:166–174 wires LocalCatalog, LocalOperators and LocalInstruments into the checker. brief.md:78 specifies the same local mocks.; 3. PASS — D7. spec.md:517 assigns Execute one preparation per target and compatible load, including unclaimed targets. brief.md:334–338 and sheet.md:672 agree with upgrades.md:380. Programs prepares each rule’s plan at load.; 4. PASS — D8 probe wiring. fit.rs:124,150,363 implement the three dependency traits locally. fit.rs:172–174 passes those implementations to RyoQL’s own services, as spec.md:616 requires.; 5. FAIL — D8 across all eight pages. qa.md:44 says “Only the three contract runners ship under fixtures.” qa.md:26 likewise describes shared conformance cases. This contradicts the production-only API (api.txt:536), the featureless crate (sheet.md:841), and the private tests and mocks specified at brief.md:78, moves.tsv:172 and tests.tsv:41–43. The probe itself uses local mocks (fit.rs:174). |
| 4c | round 4b's remaining items (qa.md left out) | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/ryoql.md` of the evidence repository (lines re-checked since are in the table above).
