# QA: the build documents

Round 4 (owner, 4 Dec: "high level we just need to know we're abiding to the arhctiecutre and
deicsions we agreed on"): each document checked for the agreed tree and directions (Q1), the owner's decisions (Q2),
agreement with the crate pages (Q3), the agreed rules (Q4) and the build order (Q5), then re-checked on its failures.

## BUILD.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## builds/1-prep-branch.txt

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## builds/2-prep-tests.txt

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | PASS |  |
| 4b | FAIL | 1, builds/2-prep-tests.txt:7–9, the Tastemaker scaffold test must extract build 139's crates/ryo workspace and use it as its fixture. The document omits D8's requirement that each crate export and consume no test code and test or probe only itself using local mocks of other crates' traits. |
| 4c | PASS |  |

## builds/26-integrate.txt

Current verdict: **PASS (ruled)**. Not counted: a document need not restate D8 unless it states test rules.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | FAIL |  |

## builds/27-gate.txt

Current verdict: **PASS (ruled)**. Not counted: a document need not restate D8 unless it states test rules.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | FAIL |  |

## builds/28-profile.txt

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | PASS |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## builds/29-pin-tastemaker.txt

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | PASS |  |
| 4b | FAIL | 1, builds/29-pin-tastemaker.txt:31–33, the document ends with pin and validation criteria and omits D8’s requirement that each crate keep its test code private, use no other crate’s test code, and limit tests and probes to itself with local mocks of other crates’ traits. |
| 4c | PASS |  |

## tm-entries.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## PATTERN.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## REVIEW-CHECKLIST.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## templates/

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## upgrades.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## mechanisms.md

Current verdict: **PASS (ruled)**. Not counted: a document need not restate D8 unless it states test rules.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | FAIL |  |

## levers.md

Current verdict: **PASS (ruled)**. Not counted: a document need not restate D8 unless it states test rules.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | FAIL |  |

## gate-outcome.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## gate-nocopy.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | PASS |  |
| 4c | PASS |  |

## profiling.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## scope-build.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL |  |
| 4c | PASS |  |

## checks/

Current verdict: **PASS (ruled)**. Not counted: a check script that writes a probe crate is tooling, not a crate's tests.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | FAIL | 1, checks/stub-workspace.py:48–49, the stub generator prescribes a `fixtures` feature and `pub mod fixtures`, contradicting D8. Lines 1240 and 1255 generate both. The dataflow probe at checks/dataflow_paths.py:566 calls `ryo_python::fixtures::walk` and `ryo_python::fixtures::contracts::pip`, despite the local-mock rule in checks/index_pages.py:10–12. |
| 4c | FAIL |  |

## DECISIONS.md

Current verdict: **PASS**.

| Round | Reviewer verdict | Failing items |
|---|---|---|
| 4 | FAIL |  |
| 4b | PASS |  |
| 4c | PASS |  |

## Current review evidence

Append one dated round per reviewed shared document or successor tool. Preserve the rounds above. Record the scope,
revision and reviewer. Answer the [review questions](REVIEW-CHECKLIST.md#accepted-feedback-review) with the command or source that decided each answer. Link review
comments, fixes, failing controls and verified reruns. Identify obligations due at a later join with their owner and
bead. A result from an older revision does not certify the current one.

| Successor | Evidence owner |
| --- | --- |
| Standalone instrumentation (supersedes domain/measure) | The shared utility’s independent packaged-client, API, recorder and Off cost proofs in its [package checklist](../../../../tools/instrumentation/README.md#qa-checklist). |
| Ryo benchmark tool | The [typed replay runner](../../tools/benchmark/README.md#qa-checklist), capture verification, sample boundaries and package-owned real workloads. |
| Ryo profiler tool | The [profiler](../../tools/profiler/README.md#qa-checklist), worker attribution and reference invocation. Record full engine coverage at the linked-program join. |
