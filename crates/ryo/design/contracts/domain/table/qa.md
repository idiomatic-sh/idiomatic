# QA: domain/table

Verdict for the 4 December review: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.2`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |
| 4d | the last item | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/table.md` of the evidence repository (lines re-checked since are in the table above).

## 7 December 2026 · worker construction and cross-file transfer

**Package and staged transfer evidence recorded; concrete store and engine proofs remain open.** This round covers the published table build
`35e54a419e` and the integrated transfer revisions `90b589bfdd` (compact storage controls) and `1911d3e7e5` (lazy source stream). It distinguishes the tested table and cross-file
sources from the future product build. Reviewers are the stack integrator (package gates) and Claude Code Opus
(independent review). Apply the [common review rubric](../../REVIEW-CHECKLIST.md#accepted-feedback-review).

| ID | Result for this round | Deciding evidence or outstanding work |
| --- | --- | --- |
| QA1 | Package fit passed; concrete storage cost due at .16. | The [signed table interface](api.txt) gives cross_file sequential columns and representation packing. Cross_file privately resolves source identifiers; the store owns the compact layout. Actual table/store/tree fit consumers compiled. The native [transfer cases](../../application/project/tests/worker_transfer_cases.rs) exercised retained and omitted columns and mapping errors. One sink call consumes the source stream through its bound worker and mapper. |
| QA2 | Construction and recorder proof passed. | The worker constructs `IndexBuilder::new(instruments)`. Cold construction emits one build; a warm probe reuses the cached index. In the [DI review and rerun](https://github.com/idiomatic-sh/idiomatic/pull/75#issuecomment-7487638503), two builds on one recorder preserved independent counts. Transfer binds the packing capability and private mapper at construction. |
| QA3 | Transfer refusals and publication order verified. | `handoff_errors` and `worker_translates_only_the_retained_cells` verify NULL preservation, source-to-destination identities, missing identifiers and refusal before block publication. The [stream case](../../application/project/tests/streaming_transfer.rs) observes each accepted block before the next poll; a later unbound word preserves earlier blocks and leaves the tail unpolled. A raw column cursor cannot issue a keyed lookup. See the [native transfer target](../../application/project/Cargo.toml) and the table interface’s compile-fail controls. |
| QA4 | Table checks passed. | The signed rustdoc listing, native Tastemaker and domain layout checks passed. The first directory tree and test inventory agree with the package. Staged cross-file source must be promoted and verified by its own build, `ryo-fmx3.1.13.23.5.14`. |
| QA5 | Package proof passed. | The package run passed 23 unit tests, 21 contracts, 17 isolated allocation cases and 5 doctests. The capture verifier matched 1,043 real Django keys to 1,043 postings. At `35e54a419e`, 1,080 replay samples and nine N/4N subjects ran. See the [package receipt](https://github.com/idiomatic-sh/idiomatic/pull/75) and [capture/build notes](build-notes.md). |
| QA6 | Index cost verified; transfer retention and engine budgets open. | Warm streaming and vector-fed index builds allocated zero bytes inside the builder at `35e54a419e`. The table fixture’s allocation case verifies exact decoded words and compact widths for constants, sequences and 1/2/4-byte deltas. The [store work order](../../outbound/store/tests.tsv) requires the actual store to prove encoded widths including the full-width case, sharing of compatible Original backing, transient allocations and retained bytes before and after coordinator renumbering (.16). Engine thresholds remain due at .27. |
| QA7 | Package and signed handover gates passed at `72a3814935` (table package tree `f820ebae5380fafd98282710493946d14481c2a6`). | Formatting, strict Clippy, all 66 table tests, signed API, native layout and rubric checks passed. The project adapter and its two-block caller compile through the registered consumer gate against the signed execute and operator interfaces. Eight future generated packages had 117 diagnostics versus 126 on the base, with no new identities. The two inherited full-design reachability gaps remain in outbound/profile. |
| QA8 | The independent reviewer closed the source-stream and compaction findings at this stage. | On `1c2ae6a62e`, the two-block execute and project witnesses each make one signed source call. The project constructs its mapper and worker once. Four native cases verified the worker, and an eager-collection mutation failed. Concrete project, store and engine checks remain at .14/.16/.26/.27. [Review findings, fixes and verification](https://github.com/idiomatic-sh/idiomatic/pull/75#issuecomment-7489484832). |

To reproduce the two native boundaries from `crates/ryo`, run `cargo test --locked --manifest-path tmp/Cargo.toml
-p idiomatic-sh-ryo-table` and `cargo test --locked --manifest-path design/contracts/application/project/Cargo.toml
--test worker_transfer`. Work orders .26 (integration) and .27 (release gate) own the linked engine profile and
the [approved performance targets](../../BUILD.md#2-success-criteria). This round does not certify either.


### Empty-source handoff follow-up, 7 December 2026

Table package tree `4cdefe514fbebe32485191fbd14873c4d0d3fcc7` passed 23 unit tests, 21 contracts, 17 allocation tests and five doctests. The production library also built in a fresh target directory with the instrumentation recording feature disabled. The signed packing port accepts an exact-size iterable so a zero-row table can supply a descriptor per column without allocating a vector.

The isolated [worker allocation case](../../application/project/tests/worker_transfer_cases.rs) ran 64 handoffs each at widths 2 and 256. It measured zero allocated bytes and blocks, including the counting receiver, preserved each empty schema and packed home zero, and rejected an invalid source home before packing. Supplying the old owned descriptor vector to the same receiver allocated at both widths. Reintroducing the vector in the worker itself made the isolated case fail with 64 allocations. The [real store test](../../outbound/store/tests.tsv#L38) still owes per-schema empty-block sharing at .16. The Django timings in QA5 predate this packing change.

### Package qualification after the schema and sparse-index changes

The mandatory joined check at `26ce303b95` returned 1. Four of nine subjects demonstrated the N-to-4N target. The results for `shape/clone`, `word_map/run_word`, `column_index/build`, `column_index/get` and `inline_key/of` were inconclusive. The repeat on the symbols layer demonstrated six of nine on the same table source. Neither checked run found a reference regression. Package acceptance and its first numerical baseline are open. The [replay and memory evidence](replay.md) records the 720 matching Django samples and the additional 256 retained bytes across the 32 captured schemas.

### Wide schema lookup

At `3fcc2099f8` the ordinary joined package, all 68 table tests and doctests, Clippy, the signed API, real consumers and the native placement checks passed locally. The four unchanged Django replay cases passed. They exercise small schemas. The wider proposal uses the original linear scan until an accumulated search cost justifies indexing. The [replay receipt](replay.md) records the activation cost, additional storage and separate wide-name controls.

The historical 0% qualification against `72a3814935` found no reference regressions or confirmed scaling misses. Seven of nine subjects demonstrated the growth target. `shape/clone` and `inline_key/of` were inconclusive, so qualification returned 1. The earlier run also found `column_index/build` inconclusive. The public draft remains below the acceptance gate.

## Named replay verdicts

The default run exercised all four captured Django operations for three samples each. Every sample reported two independent oracle checks. It then collected both sizes for all nine Divan subjects. Paired growth qualification remains a separate requirement.

Under the original 0% limit, the run at `8c11b88a02` qualified eight of nine operations. Re-evaluating its same 126 measurements under the 2% limit qualifies all nine. Only `shape/clone` changes, from 10/14 to 14/14 within the limit (maximum +1.614%). All 27 original frozen-reference checks passed. This reclassification uses the original timings.

The first fresh run of the registered comparison with the approved 2% rule used candidate `8a52a67484` and frozen reference `72a3814935`. All nine operations qualified and all 27 frozen-reference checks passed. For `shape/clone`, the change in cost per element ranged from −0.84% to +0.46% in the first block and −0.84% to +0.44% in confirmation. The command exited 0. This receipt establishes package qualification for the measured workloads; the joined-engine release budgets remain due at integration.

## 8 December 2026 · native workload order and paired sampling

The registered local comparison at `03bac3faca` passed all nine per-operation scaling checks and all 27 frozen comparisons. It retains each frozen operation’s resident input count, alternates the two input sizes, and keeps the reference’s operation order. An earlier candidate at `e1d0197396` had placed operations in the manifest’s required-list order. That run failed both frozen latency comparisons for `word_map/own`. The underlying append operation was identical in both versions. Independent disassembly of the two canonical arms matched all 301 instructions of the executed task after relocation. The preceding red result remains part of the evidence.

The stricter native caller-position check at `b34751a73f` also passed 9/9 scaling and 27/27 frozen comparisons. These package results do not establish whole-engine budgets. The registered comparison reads the immutable Git reference. It does not write an Asymptote numerical baseline.
