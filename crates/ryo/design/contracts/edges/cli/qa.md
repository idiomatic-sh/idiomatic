# QA: edges/cli

Current verdict: **PASS (ruled)**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.23`.

Reviewer items not counted, by the coordinator's ruling:

- an edge (SDK, command line, benchmarks) composes real crates; its end-to-end tests run them, which is its own job.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL | ` heading at `review4-cli/last.txt:3`. Lines 4 and 5 list exactly the two findings below. The count covers those findings and the crate-wide D8 check.; 2. **PASS — H3, TOML input.** `edges/cli/moves.tsv:172` excludes damage.rs and `edges/cli/tests.tsv:104` drops its UTF-16 TOML replay case. The related Rust workspace example at `edges/cli/moves.tsv:61` stages CLI-owned data from `edges/cli/replay-inputs.json:2`.; 3. **PASS — D8, Go input.** `edges/cli/moves.tsv:183` excludes manifests_go.rs and `edges/cli/tests.tsv:119` drops its workspace case. `edges/cli/spec.md:352` and `edges/cli/sheet.md:670` exclude SDK replay. QA still describes the TOML and Go fixtures as relocated at `edges/cli/qa.md:47`. That description is stale, but it prescribes no sibling checkout read.; 4. **FAIL — crate-wide D8.** `edges/cli/fit.rs:744` takes execute’s concrete ScanUseCaseImpl and `edges/cli/fit.rs:750` asserts that its worker successfully scans both files. The CLI could register and dispatch the correct provider and still fail this probe on an execute or language error. `edges/cli/tests.tsv:143` requires the same two-file reader behavior and `edges/cli/qa.md:57` credits the probe as proof. This crosses the local mock boundary specified at `edges/cli/sheet.md:657`. The export side passes at `edges/cli/api.txt:53`. |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/cli.md` of the evidence repository (lines re-checked since are in the table above).
