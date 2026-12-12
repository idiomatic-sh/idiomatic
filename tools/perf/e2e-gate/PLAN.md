# Ryo enforcement and performance plan

The stack stays open. Add a ready PR per independent change and check it against its parent. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Enforcement checkpoint

The [enforcement review](ENFORCEMENT.md) explains the gains, recurring checks and limits of each change.

**Performance experiments remain paused.** Exit requires verified replay coverage, shared behavior coverage, defect regressions, architectural checks, remote CI and benchmark parity. An unknown denominator keeps its workstream open.

At each integrated batch the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | At #588, 618 of 770 discovered placements have replay declarations. That is 30 more than #560. The last complete run at #559 verified 676 component selectors and 60 workflows. Later batches ran selected packages. | Continue with providers, relations, RyoQL and the language interface. Independently verify production entry, dispatch count, clocks and expected answers for each operation. |
| Shared behavior tests | #240 enforces shared tests for 143 provider relation items. At #370, 51 concrete adapters across 37 outbound ports passed the compiled checker gate. Other families remain open. | Complete the family audit below. Require the same behavior suite on each discovered implementation. Show that omitting one implementation or changing its answer fails. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Architecture and DI | The full local scan at #588 found 152 missing replays, 141 ignored port parameters and 12 default fallbacks. The source inventory agrees on every missing replay path. #562 checks borrowed instruments against the owning implementation. | Reconcile the complete scan with the placement inventory after each change. Keep the raw counts separate from ratchet results. Composition roots choose instruments. Keep languages, rules and benchmarks behind their respective boundaries. |
| Remote CI and review | [#373](https://github.com/idiomatic-sh/idiomatic/pull/373) brings the stack through main #181. Asymptote 0.2.3 runs the combined PR group with GitHub annotations and JUnit. Root CI tests, workflow audit and root TM passed locally. A deliberate lint and JUnit failure produced both errors. | Verify each PR head remotely, record the failure and its fixing PR, and close Claude review findings. Check that allocation, timing, replay and compiled contracts remain selected. |
| Benchmark correctness | Use the matrix below for local verification. The four saved replay corpora cover a different workload. | Reduce each mismatch to a regression at the owning layer. Require matching inputs, finding identities and spans. Keep corpus selection and native comparisons in benchmark tooling. |
| Performance | Paused. Historical timings used different workloads and machine loads. | Complete enforcement and parity first. Then use the experiment sequence below. |

## Local benchmark and replay matrix

Run `python3 tools/perf/e2e-gate/e2e-gate.py --full --build` from the root for each proposed win. Record the revision, worker counts, answers, wall time, CPU and peak RSS. Run the fast and incremental gates separately. The #373 run completed under load. All seven targets returned the same answers at one and ten workers. Four reference comparisons failed. Worker agreement cannot establish correctness. A quiet baseline and fresh fast and incremental checks are still due.

| Workload | Local full runs | Fast case | Evidence and outstanding checks |
|---|---|---|---|
| Python · Ruff 418 | Django, Dagster | FastAPI | Django missed 178 and added 100 ERA001 findings. Dagster missed 183 ERA001 findings and added 98 ERA001, one F821 and one RUF100. Its warm peak was 105.4 MB against 100. FastAPI previously matched 3,726. The two-extra allowance on Dagster cannot establish parity. |
| TypeScript · Oxlint 96 | VS Code, TypeScript | Vite | VS Code missed 55 and added 97. Start with unused variables and unused expressions. TypeScript missed one and added three. Compare exact spans. |
| Rust · Clippy 70 | Ruff, Polars | ripgrep | Ruff returned 227 rows and Polars 19. Both still lack a comparable native oracle. Polars cold ten-worker time was 2.235 s against 1.95 s. |
| Tastemaker on Ryo · 366 | Saved nine-language Ryo workspace | Same workspace | Matched 121 of 121. Warm ten-worker time was 0.278 s with 90.4 MB peak RSS. Targets remain below 0.25 s and 50 MB. Include the one-file edit. |

The [shared replay catalog](../runners/replay/corpora.toml) contains Django, Dagster, VS Code and Ruff. Grouping the tracked `projects/ryo/crates/**/<corpus>/case.toml` files by parent fixture directory gives 13 families with all four. The two Python captures originate from 413-rule runs. Regenerate and verify the affected captures for 418 before claiming the same coverage. Preserve the provenance of historical data. Provider fixtures and the local full gate have separate inventories.

## Replay ownership

| Area | #373 gaps | #560 gaps | #577 gaps | #588 gaps | Next verification |
|---|---:|---:|---:|---:|---|
| Operators | 7 | 0 | 0 | 0 | Keep cache hit and rebuild paths distinguishable. |
| Language providers | 188 | 130 | 130 | 121 | Python 43, Rust 24, TypeScript 19, Go 16, CSS 5, Markdown 5, TOML 5, HTML 2 and JSON 2. |
| Engine and query | 15 | 0 | 0 | 0 | Retain early decision checks where later guards mask errors. |
| Other kernel crates, language interface, workflows, SDK and CLI | 158 | 52 | 37 | 31 | Relations has one gap, RyoQL seven and the language interface 23. |
| Total | 368 | 182 | 167 | 152 | The open roles are 149 services and three adapters. |

## Latest verification

| Published changes | Local evidence | Remaining limit |
|---|---|---|
| #562 checks borrowed instruments in three crate specs. #563–568 and #570–577 cover parsing, attribution, rule admission, typing and language registration. | At `657cac046`, the three affected packages passed strict all-target Clippy. The runner verified 66 individually selected component operations and 28 workflows. #564 adds owner tests distinguishing an omitted filter from an incomplete or malformed `where` clause. | Borrowing still relies on the composition root choosing the correct instruments. The check recognizes the bound on the same implementation. |
| #579–588 add seven Python, six RyoQL and two Go replay placements. | At `9d7e49887`, formatting, strict all-target Clippy and 269 tests passed across those three packages. The runner verified 191 individually selected component operations and 19 workflows. | Counts overlap earlier runs. Repeat the workspace run before treating local coverage as verified end to end. |
| [Asymptote #578](https://github.com/idiomatic-sh/idiomatic/pull/578) targets main separately. | The original GitHub annotation contained only Cargo progress. The new regression checks both streams, escaping and the combined limit. | Ryo still runs Asymptote 0.2.3. #549 provides the timing summary on stderr there. |

## Store, plan and provider checkpoints

- [x] #419–427 check store creation, packing, materialization, postings, deduplication, translation, shape, answer access, file routing, encoding and matching. Opus caught an ambiguous pack expectation. Substituting the home file for the requested constant failed the row oracle on all four saved corpora even though operation counts still matched. The restored case passed.
- [x] #428–436 check plan stages including semijoin marking, reachability, query packs, lowering, expansion, partitioning, kind checks, scope and split cuts. A query with bound observations returns before the pack and reachability stages. The ordinary path must exercise them.
- [x] After #437 and #438, both affected packages passed strict all-target Clippy, 172 library tests, five contract tests and five isolated allocation tests. The store ran 18 component selectors and one workflow. The planner ran 13 component selectors and six workflows. The configured root CI test command passed 487 tests and seven subtests. TM validated 333 spec versions. These are local results.
- [x] #440–464 added nine declared placements and addressed provider defaults and unused inputs. The integrated revision `c8b7879ff` passed strict all-target Clippy and 703 library tests across 11 packages, 51 compiled adapter checks, 578 independent component selections and 61 workflow selections locally. The added plan checks cover projection keys, node demand and recursive origin.
- [x] #465 moved shared store builders into test support. The suite now fits the 800-line guideline. The changed package passed strict all-target Clippy, 63 library tests, four contract tests, five allocation tests, 18 component selectors and one workflow locally. These checks retain both store growth workloads and the column pool workload in the benchmark target. The workspace replay run above precedes this refactor.
- [x] #467 and #469–485 added 20 declarations and 21 selectors. Tree indexing, publication and property lookup passed their own revision checks. The first symbol insertion includes cold suffix storage setup. Dictionary hits have a separate selector. The partition owner now supplies the classifier without passing instruments down a helper call. The planner checks include the identity of both shared projections and predicates.
- [x] The integrated #485 revision `516f4a5fb` passed 565 library tests and strict all-target Clippy across eight packages, 11 contract tests, the compiled adapter gate, 599 component selections and 61 workflow selections locally. The independent inventory and TM agree on the 258 missing paths.
- [x] #486–489 cover dictionary translation, reusable grouping buffers, row key length and compact dictionary IDs. The local table and store checks passed 93 library tests, 29 contracts, 23 allocation tests, 21 component selectors and four workflows.
- [x] #491–494 cover all four validation placements. The check and judge adapters use the closed CheckPoint and JudgePoint types. The local run passed 23 library tests, an allocation test, a points test, behavior scenarios, two compiled adapter checks, four component selectors and three workflows. Reversing first-declaration precedence failed the merge comparison on every saved corpus. Restoring it passed all 32 checks for that operation.
- [x] #495–510 exercise native relation keys, logical merging and projection widening, lazy JSON, Markdown and TOML work, and Python package merging. The planner keeps injected fields private behind constructors on BaseInputs, LogicalMerge and ScanWidening. The remaining changes address test doubles, typed fill instruments, missing values, invalid ranges and diagnostic locations. Opus requested more precise Rust binding and attribute tests. The revised Rust package passed 101 library tests and strict Clippy.
- [x] At `c660be482` the local batch passed strict all-target Clippy and 967 library tests across 15 packages, 32 table, store and relation contracts, 24 allocation tests in those crates, validation tests, 51 compiled adapter checks, 613 component selections and 60 workflows. The full TM scan and independent source inventory agreed on every missing path.
- [x] #512–515 check table budget and offset representability, including a dense span before taking reusable buffers. They also verify all six vocabulary blocks, catalog lookup and ordered column descriptions.
- [x] #516–529 cover select normalization, multiplicity, axis use, filter translation, pack output, parameter substitution, typed calls, repeated arguments, relation inputs, predicates, join keys, text operations and constant tables. Opus questioned the Ruff call counts. Independently judging the two rules builds 60 and 42 operators. The combined pack shares 37 calls, so the expected totals are 102 and 65. Both paths passed. #525 keeps shared test support independent of benchmark modules.
- [x] #530 and #536 exercise Rust expression shape and Python parsing, tree writes and recovery. #531 proves that both edges reject production imports of the replay runner under a renamed dependency while permitting development use.
- [x] #532–535 select all four SDK entries. Altering the round report, validation result, cache replacement order or file path and recomputing the respective digest failed the named comparison. The original answers passed. The cache clock covers construction. Snapshot checks happen afterward.
- [x] The local integration at `b2ae36452` before the #525 helper correction passed strict all-target Clippy and 562 library tests across seven packages, 51 compiled adapter checks, 643 component selectors and 60 workflows. Only planner test support and imports changed afterward. At the revised tip `924797ded`, the planner passed strict Clippy, 119 library tests, one contract, 41 component selectors and five workflows. The full TM scan agreed with the independent inventory on all 215 missing paths.
- [x] #538–548 reuse the language port in SDK validation and cover typed project rows, six planner operations, Python semantics and annotation batches, and Rust named mentions. At `2841a7e8a` the six packages passed strict all-target Clippy, 719 library tests, 48 contract tests, eight allocation tests, 269 component selectors and 11 workflows. The frozen Python route suite was outside this run. See #557.
- [x] #549 keeps confirmed timing regressions in Asymptote’s GitHub error summary. In a controlled slowdown followed by a noisy Cargo build, both versions exited 2. Only the revised summary identified the component, clock and both sample windows. Seven failing assertions passed after the change. The local CI test command passed 487 tests and seven subtests.
- [x] #550–553 complete all 47 planner placements. The planner passed 121 library tests, its contract, 51 component selectors and five workflows. #554–556 cover four renderers and two commands and preserve panic details. Opus identified a bypass of the pager decision. The styled answer and stream regression failed before the fix and passed afterward. All 63 CLI tests passed. Each selector rejected an altered answer even with a matching digest.
- [x] #546 accidentally added a replay file to the frozen route corpus. #557 adds a focused inventory test that caught the extra path and restores the 83 expected samples. Its rename still violated the TM relation fixture template. #560 separates the diagnostic capture from the catalog relation directories. Preserve all frozen records and verify both the full provider suite and TM before publishing further fixture changes.
- [x] #558 and #559 cover two Python layout operations and seven lazy model stages. All 35 negative controls on the model passes failed as intended. At `333e49706`, strict all-target Clippy for Python, the complete provider suite, 51 compiled adapter checks and the workspace replay run passed. The #560 provider retest included all 120 Python selections, the inventory test and frozen routes. The scan of the move before rustfmt cleared the missing input finding.
- [ ] Continue with RyoQL, the language interface and remaining provider operations. Keep the open shared behavior families and raw TM findings separate from replay totals.

## Integration

- [x] Track the [linked PR index](https://github.com/idiomatic-sh/idiomatic/pull/374). Each new change gets its own ready PR after Claude Opus review. Do not merge. Keep the three Agy drafts separate until the enforcement checkpoint.
- [x] The integrated candidate `ebbce05c6` passed a workspace all-target check, strict all-target Clippy for 13 affected packages and 1,424 library tests on a pinned CPU. After review, #414 measures the full Oxc flow pass including parsing and CFG construction separately from graph projection. The revised provider passed 61 library tests and strict Clippy.
- [x] Wrong-answer trials failed on forced dispatch rebuilds, lost early refusals, a missing lowering error and forced predicate survival. #416 checks the exact shared-contract receipt with reporting enabled and disabled.
- [ ] At 20:54 UTC on 2026-12-12, all 420 ready Ryo heads through #588 had matching GitHub runs. 36 passed, 159 failed, 208 queued, 16 were running and one was pending. The [index](https://github.com/idiomatic-sh/idiomatic/pull/374) follows five linked segments. Claude Opus reviewed each new Ryo change at its published revision. The standalone Asymptote fix and the three Agy drafts are outside these counts.
- [ ] Of the 159 failures, 137 reported `ci-tests` with the stale assertion present. 109 reported `cargo-fmt`, six Taplo, one YAML lint, 14 `test-affected` and 13 `component-timings`. Counts overlap. Investigate timing exits on #345–352, #354, #357, #359, #361 and #363. An exit status alone cannot distinguish a setup failure from a measured regression.
- [ ] The root workflow test at #234 still expected only `test-main` after replay and timing checks joined the group. The local reproduction failed that assertion with 446 tests passing. The same test passed locally at #343. Earlier remote failures remain recorded. Check each failed job for additional causes, including formatting.
- [ ] #343 failed while nextest tried to list CSS conformance tests. The replay parser rejected `--format terse`. Reproduced from the stack. With #417 nextest discovered and ran all nine providers locally. All nine passed, as did the 49 replay library tests. Confirm the remote job.
- [x] Pin the replay and timing commands in the repository workflow tests. At #373 the combined PR plan selects all three component checks and the allocation check. The root CI tests passed locally using JUnit.
- [ ] Verify each remote verdict and link failures to fixes. A successful local run does not close this task.
- [ ] Reconcile the explicit trait and implementation census with the shared behavior suites. Count uncovered implementations separately from uncovered replay placements.

## Shared behavior tests

Track each family separately. At commit `3c80879f4` the source census found 415 explicit production traits in 24 crates. Of those, 399 declare methods. These numbers count declarations, not missing tests. Include macro-generated implementations in the discovery audit.

- [x] Provider relation collection items have a typed shared test requirement in the provider spec.
- [x] At #355 the first inventory contained 17 workflow and 31 language outbound adapters. #369 raised the language count to 34 and the total to 51. The first scan found nine calls conditional on case selection plus a missing Python notes test. #353 and #354 address these. #355 requires a direct call in a test of the owning port. The initial 48 corresponding tests passed locally as part of 548 library tests. Altering the pinned Python import offset failed the adapter test. Restoring it passed.
- [x] #367 and #368 verify the checker and concrete adapter in the passing test. Guarding away the checker, ignoring the test or substituting the memory cache for discard each failed the gate. #369 brought three Python grammar adapters into the same layout. #370 requires the port, interface and adapter files in the workflow and language specs.
- [ ] Audit method and failure coverage in each port suite. Confirm reference independence by introducing wrong answers.
- [ ] Verify [planning growth](../../../projects/ryo/crates/kernel/operators/src/prepare/service_test/growth/test.rs) under CI load. #415 compares four 100-rule preparations against one 400-rule preparation and retains the strict per-plan 8× bound on wall time. CPU must pass independently. A boundary regression rejects equality. Both versions passed 25 pinned and 25 unpinned local trials each. Those runs did not reproduce the earlier load failures.
- [ ] Cover the four CLI render adapters under their own placement and contract.
- [ ] Check the nine walk and nine project implementations against shared language behavior. Verify ordinary and keyed paths separately.
- [ ] All 34 operator items and 14 scalar function items have local tests at #577. Require proof that the matching shared checker ran on each concrete member. Test wrong dispatch, skipped checks and substituted types. Audit manifest readers and link collections separately.
- [ ] Check native, CLI and SDK implementations of `Syntax`, `Check`, `Lower` and `Screen` for exact forwarding, errors, order and single dispatch. Exercise paired file and cross-file implementations of `PlanInputs`, `Resources` and `RenderRows`. A source audit across the engine, plan, RyoQL and operators found 24 repeated families and 102 candidate implementations. Resolve generic and macro identities before using these as a denominator.
- [ ] Check table capabilities and store implementations, services and nested concepts, workflow use cases, SDK entries and CLI commands.
- [ ] Check instrumentation, replay and benchmark harnesses. Exercise missing, duplicate, misrouted and incorrect results.
- [ ] For each family, compare the production members discovered by the spec with the members that ran the suite. Record uncovered members and close the gap without a manual enrollment list.

## Performance experiments

1. Record time from hypothesis to verified result on the first experiments. Measure a quiet release baseline at one and ten workers. Record cold wall time, CPU, peak RSS, warm runs and a one-file edit. Compare equivalent work against native tools.
2. Resume #194 for syntax materialization, single-use indexes, select planning and worker memory. Measure each hypothesis separately.
3. Resume #195 for sound screening, then #196 for unnecessary reads and provider fixes. Verify refusal, fallback, incremental and cross-file behavior.
4. Reprofile before wider prefix fusion, tree probes, pipelining, split screening and worker storage sharing. Track the two B2 language changes separately.
5. For each change, reproduce the hotspot, check answers, compare matched local samples and rerun the full workload. Keep a result only with measured benefit and intact correctness. Verify warm ten-worker runs below 0.25 seconds and 50 MB, cold peak below 200 MB, and the native comparisons.

Tooling extras and the ORM SDK and Go comparison remain parked.
