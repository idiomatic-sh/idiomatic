# Ryo enforcement and performance plan

The stack stays open. Add a ready PR per independent change and check it against its parent. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Enforcement checkpoint

The [enforcement review](ENFORCEMENT.md) explains the gains, recurring checks and limits of each change.

**Performance experiments remain paused.** Exit requires verified replay coverage, shared behavior coverage, defect regressions, architectural checks, remote CI and benchmark parity. An unknown denominator keeps its workstream open.

At each integrated batch the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | #438 has 483 declarations across 770 placements, up from 402 at #373. The runner inventory finds 569 component selectors and 61 workflow selectors. `plan.lower` moved from workflow to component, with no old selector lost. | Continue with providers, plan, tree, tables and symbols. Independently verify production entry, dispatch count, clocks and expected answers for each operation. |
| Shared behavior tests | #240 enforces shared tests for 143 provider relation items. At #370, 51 concrete adapters across 37 outbound ports passed the compiled checker gate. Other families remain open. | Complete the family audit below. Require the same behavior suite on each discovered implementation. Show that omitting one implementation or changing its answer fails. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Architecture and DI | The full #435 scan found 288 missing replays, 156 ignored port parameters, 78 default fallbacks and a store suite file outside the benchmark spec. #437 moved the cases to the owning suite. #438 replaced a second hierarchy of plan markers with direct implementations of the shared replay trait. | Reconcile the complete scan with the placement inventory after each change. Keep the raw counts separate from ratchet results. Composition roots choose instruments. Keep languages, rules and benchmarks behind their respective boundaries. |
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

| Area | #373 gaps | #438 gaps | Next verification |
|---|---:|---:|---|
| Operators | 7 | 0 | Keep cache hit and rebuild paths distinguishable. |
| Language providers | 188 | 165 | Verify remaining nested operations and their exact rows. |
| Engine and query | 15 | 0 | Retain early decision checks where later guards mask errors. |
| Other kernel crates, language interface, workflows, SDK and CLI | 158 | 122 | Store and programs have no missing placements. Plan has 36. Verify production roles separately from compile-time declarations. |
| Total | 368 | 287 | The open roles are 265 services, nine adapters, six items, four entries, two commands and one use case. |

## Store and plan checkpoint

- [x] #419–427 check store creation, packing, materialization, postings, deduplication, translation, shape, answer access, file routing, encoding and matching. Opus caught an ambiguous pack expectation. Substituting the home file for the requested constant failed the row oracle on all four saved corpora even though operation counts still matched. The restored case passed.
- [x] #428–436 check plan stages including semijoin marking, reachability, query packs, lowering, expansion, partitioning, kind checks, scope and split cuts. A query with bound observations returns before the pack and reachability stages. The ordinary path must exercise them.
- [x] After #437 and #438, both affected packages passed strict all-target Clippy, 172 library tests, five contract tests and five isolated allocation tests. The store ran 18 component selectors and one workflow. The planner ran 13 component selectors and six workflows. The configured root CI test command passed 487 tests and seven subtests. TM validated 333 spec versions. These are local results.
- [ ] An unpublished integration at `151be2676` passed 578 independent component selections, 61 workflows, 51 compiled adapter checks and 703 library tests. Its full scan flagged the store file and a marker collection. Carry the placement fixes forward, review the resulting diffs again and rerun the combined gate before counting those improvements.

## Integration

- [x] Track the [linked PR index](https://github.com/idiomatic-sh/idiomatic/pull/374). Each new change gets its own ready PR after Claude Opus review. Do not merge. Keep the three Agy drafts separate until the enforcement checkpoint.
- [x] The integrated candidate `ebbce05c6` passed a workspace all-target check, strict all-target Clippy for 13 affected packages and 1,424 library tests on a pinned CPU. After review, #414 measures the full Oxc flow pass including parsing and CFG construction separately from graph projection. The revised provider passed 61 library tests and strict Clippy.
- [x] Wrong-answer trials failed on forced dispatch rebuilds, lost early refusals, a missing lowering error and forced predicate survival. #416 checks the exact shared-contract receipt with reporting enabled and disabled.
- [ ] At 19:00 UTC on 2026-12-12 all 239 heads from #197 through #437 had a run. Three passed, 70 failed, 152 queued, 13 ran and one was pending. Of the 70 failures, 68 reported a root CI test failure. Some runs had multiple failures. Reconcile failures against fixes. Check earlier heads separately.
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
- [ ] Check operator, scalar function, manifest reader and link collections. Keep declarative schema and vocabulary checks separate.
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
