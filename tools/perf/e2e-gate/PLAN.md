# Ryo enforcement and performance plan

The stack stays open. Add a ready PR per independent change and check it against its parent. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Enforcement checkpoint

**Performance experiments remain paused.** Exit requires verified replay coverage, shared behavior coverage, defect regressions, architectural checks, remote CI and benchmark parity. An unknown denominator keeps its workstream open.

At each checkpoint the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | At #352, 388 of 770 executable source placements have declarations. TM and the file census agree on all 382 gaps. The #352 operator run verified 93 component and seven workflow selectors. Last full local run at #340 verified 454 component and 62 workflow selectors over 897 samples. | Close the remaining gaps using composition-root instruments. Require actual production entry, attributable clocks and independent expected outputs. Remove remaining hand-maintained operator lists. Verify new placements are discovered automatically. |
| Shared behavior tests | #240 enforces shared tests for 143 provider relation items. At #355, 48 outbound adapters have direct shared checker calls in passing tests. Runtime identity and the full implementation count remain open. | Complete the family audit below. Require the same behavior suite on each discovered implementation. Show that omitting one implementation or changing its answer fails. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Architecture and DI | The integrated scan confirms #341 and #342 closed a Rust collaborator parameter and a kernel fixture path finding. | Preserve composition-root choice, generic execution and provider independence from rules and benchmarks. Require zero unresolved TM findings and zero unknowns. |
| Remote CI and review | Drafts skipped real checks. #343 keeps test reporting active after lint failures. At 17:36 UTC on 2026-12-12, all 158 PRs from #197 through #354 had matching GitHub runs. Nine were running, six pending and 143 queued. No passing verdicts in that snapshot. | Verify a current remote run for each PR. Record each failure and the fixing PR. Keep lint, tests, allocation and timing checks blocking. Resolve Claude review findings and rerun the affected checks. |
| Benchmark correctness | The benchmark includes all 418 Ruff queries. FastAPI matched 3,726 findings. Differences remain on Django, pandas, Dagster, TypeScript and VS Code. | Reduce each mismatch into a focused benchmark test. Require exact finding identities and spans against pinned tools on the same inputs. |
| Performance | Paused. Historical timings used different workloads and machine loads. | Complete enforcement and parity first. Then use the experiment sequence below. |

## Replay ownership at #352

| Owner | Remaining placements | Next step |
|---|---:|---|
| Operator worker | 13 | Isolate outstanding prefix services. |
| Provider worker | 191 | Finish outbound adapters and check linked provider services. |
| Engine worker | 20 | Cover cross-file execution, then remaining engine services. |
| Coordinator | 158 | Cover the remaining kernel and language interfaces, workflows, SDK and CLI. |

The 382 gaps comprise 360 services, nine adapters, six collection items, four entries, two commands and one use case. Recount from the spec placements and compare paths to the complete TM findings after integration. Verify the selected production entry, measured interval and expected results separately.

## Integration

- [x] Start remote CI for each PR in the active chain. GitHub confirmed runs for #197 through #354. Auto-merge is off.
- [x] Pin the replay and timing commands in the repository workflow tests. All 462 CI tests and seven subtests passed locally at `c428da769`.
- [ ] Verify each remote verdict and link failures to fixes. A successful local run does not close this task.
- [ ] Reconcile the explicit trait and implementation census with the shared behavior suites. Count uncovered implementations separately from uncovered replay placements.

## Shared behavior tests

Track each family separately. At commit `3c80879f4` the source census found 415 explicit production traits in 24 crates. Of those, 399 declare methods. These numbers count declarations, not missing tests. Include macro-generated implementations in the discovery audit.

- [x] Provider relation collection items have a typed shared test requirement in the provider spec.
- [x] Discover all 17 workflow and 31 language outbound adapters by production path. The first scan found nine calls conditional on case selection plus a missing Python notes test. #353 and #354 address these. #355 requires a direct call in a test of the owning port. All 48 corresponding tests passed locally as part of 548 library tests. Altering the pinned Python import offset failed the adapter test. Restoring it passed.
- [ ] Prove the expected implementation actually enters its checker. A guarded call, a disabled test or the wrong adapter can escape static analysis. Require negative controls for each. Audit method and failure coverage in each port suite.
- [ ] Cover the four CLI render adapters under their own placement and contract.
- [ ] Check the nine walk and nine project implementations against shared language behavior. Verify ordinary and keyed paths separately.
- [ ] Check operator, scalar function, manifest reader and link collections. Keep declarative schema and vocabulary checks separate.
- [ ] Check table capabilities and store implementations, services and nested concepts, workflow use cases, SDK entries and CLI commands.
- [ ] Check instrumentation, replay and benchmark harnesses. Exercise missing, duplicate, misrouted and incorrect results.
- [ ] For each family, compare the production members discovered by the spec with the members that ran the suite. Record uncovered members and close the gap without a manual enrollment list.

## Performance experiments

1. Measure a quiet release baseline at one and ten workers. Record cold wall time, CPU, peak RSS, warm runs and a one-file edit. Compare equivalent work against native tools.
2. Resume #194 for syntax materialization, single-use indexes, select planning and worker memory. Measure each hypothesis separately.
3. Resume #195 for sound screening, then #196 for unnecessary reads and provider fixes. Verify refusal, fallback, incremental and cross-file behavior.
4. Reprofile before wider prefix fusion, tree probes, pipelining, split screening and worker storage sharing. Track the two B2 language changes separately.
5. For each change, reproduce the hotspot, check answers, compare matched local samples and rerun the full workload. Keep a result only with measured benefit and intact correctness. Verify warm ten-worker runs below 0.25 seconds and 50 MB, cold peak below 200 MB, and the native comparisons.

Tooling extras and the ORM SDK and Go comparison remain parked.
