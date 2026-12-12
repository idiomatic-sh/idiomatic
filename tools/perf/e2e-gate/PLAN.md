# Ryo enforcement and performance plan

The stack stays open. Add a ready PR per independent change and check it against its parent. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Checkpoint at PR #340

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | 380 of 770 executable source placements have declarations. 390 remain. All 454 component and 62 workflow selectors passed locally across 897 samples. | Close the 390 gaps using composition-root instruments. Require actual production entry, attributable clocks and independent expected outputs. Remove remaining hand-maintained operator lists. Verify new placements are discovered automatically. |
| Shared behavior tests | #240 enforces shared tests for 143 provider relation items. The full implementation denominator remains unverified. | Complete the family audit below. Require the same behavior suite on each discovered implementation. Show that omitting one implementation or changing its answer fails. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Architecture and DI | The full scan also flagged a Rust collaborator parameter and a kernel fixture path. Fixes are in #341 and #342. | Verify the fixes in the integrated scan. Preserve composition-root choice, generic execution and provider independence from rules and benchmarks. Require zero unresolved TM findings and zero unknowns. |
| Remote CI and review | Drafts skipped real checks. #343 keeps test reporting active after lint failures. CI results are pending or failing across the stack. | Verify a current remote run for each PR. Record each failure and the fixing PR. Keep lint, tests, allocation and timing checks blocking. Resolve Claude review findings and rerun the affected checks. |
| Benchmark correctness | The benchmark includes all 418 Ruff queries. FastAPI matched 3,726 findings. Differences remain on Django, pandas, Dagster, TypeScript and VS Code. | Reduce each mismatch into a focused benchmark test. Require exact finding identities and spans against pinned tools on the same inputs. |
| Performance | Paused. Historical timings used different workloads and machine loads. | Complete enforcement and parity first. Then use the experiment sequence below. |

## Integration after the checkpoint

- [x] Start remote CI for each PR in the active chain. GitHub confirmed runs for #197 through #344. Auto-merge is off.
- [x] Pin the replay and timing commands in the repository workflow tests. All 462 CI tests and seven subtests passed locally at `c428da769`.
- [ ] Verify each remote verdict and link failures to fixes. A successful local run does not close this task.
- [ ] Reconcile the explicit trait and implementation census with the shared behavior suites. Count uncovered implementations separately from uncovered replay placements.

## Shared behavior tests

Track each family separately. At commit `3c80879f4` the source census found 415 explicit production traits in 24 crates. Of those, 399 declare methods. These numbers count declarations, not missing tests. Include macro-generated implementations in the discovery audit.

- [x] Provider relation collection items have a typed shared test requirement in the provider spec.
- [ ] Check workflow ports and 17 adapters, language ports and 31 adapters, plus four CLI render adapters. Test all methods and failure paths through their actual contracts.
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
