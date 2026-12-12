# Ryo enforcement and performance plan

The stack stays open. Add a ready PR per independent change and check it against its parent. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Enforcement checkpoint

The [enforcement review](ENFORCEMENT.md) explains the gains, recurring checks and limits of each change.

**Performance experiments remain paused.** Exit requires verified replay coverage, shared behavior coverage, defect regressions, architectural checks, remote CI and benchmark parity. An unknown denominator keeps its workstream open.

At each integrated batch the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | Published #373 has 402 of 770 placements declared. The unpublished integration at `2490d72b1` has 440. Its counts remain separate from published progress. Both censuses agree with TM. The combined run detected three newly observed snapshot points on a query cache miss. | Integrate the exact counts with their respective changes and repeat the entire run. Verify independent selection, production entry, clocks and expected outputs. Declarations alone cannot close this row. |
| Shared behavior tests | #240 enforces shared tests for 143 provider relation items. At #370, 51 concrete adapters across 37 outbound ports passed the compiled checker gate. Other families remain open. | Complete the family audit below. Require the same behavior suite on each discovered implementation. Show that omitting one implementation or changing its answer fails. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Architecture and DI | The #373 scan found 368 missing replays, 156 ignored port parameter findings and 81 default fallback findings. The last two rules arrived with the upstream lock. | Compare raw findings to the ratchet separately. Fix the causes without hiding findings. Keep instrument choice at composition roots and languages, rules and benchmarks behind their respective boundaries. |
| Remote CI and review | [#373](https://github.com/idiomatic-sh/idiomatic/pull/373) brings the stack through main #181. Asymptote 0.2.3 runs the combined PR group with GitHub annotations and JUnit. Root CI tests, workflow audit and root TM passed locally. A deliberate lint and JUnit failure produced both errors. | Verify each PR head remotely, record the failure and its fixing PR, and close Claude review findings. Check that allocation, timing, replay and compiled contracts remain selected. |
| Benchmark correctness | Use the matrix below for local verification. The four saved replay corpora cover a different workload. | Reduce each mismatch to a regression at the owning layer. Require matching inputs, finding identities and spans. Keep corpus selection and native comparisons in benchmark tooling. |
| Performance | Paused. Historical timings used different workloads and machine loads. | Complete enforcement and parity first. Then use the experiment sequence below. |

## Local benchmark and replay matrix

Run `python3 tools/perf/e2e-gate/e2e-gate.py --full --build` from the root for each proposed win. Record the revision, worker counts, answers, wall time, CPU and peak RSS. Run the fast and incremental gates separately. The #373 full run started under load for correctness only. A quiet baseline is still due.

| Workload | Local full runs | Fast case | Evidence and outstanding checks |
|---|---|---|---|
| Python · Ruff 418 | Django, Dagster | FastAPI | FastAPI matched all 3,726 findings. Investigate Django, Dagster and the additional pandas case. The current Dagster gate permits two extras. |
| TypeScript · Oxlint 96 | VS Code, TypeScript | Vite | Resolve both large native comparison differences. |
| Rust · Clippy 70 | Ruff, Polars | ripgrep | The quick case has a saved reference. Neither large target currently compares against Clippy. Verify comparable inputs and add independent checks before claiming parity. |
| Tastemaker on Ryo · 366 | Saved nine-language Ryo workspace | Same workspace | The placed reference has 121 findings. Include the one-file edit. Track warm time below 0.25 s and peak RSS below 50 MB separately from the current regression ceilings. |

The [shared replay catalog](../runners/replay/corpora.toml) contains Django, Dagster, VS Code and Ruff. Grouping the tracked `projects/ryo/crates/**/<corpus>/case.toml` files by parent fixture directory gives 13 families with all four. The two Python captures originate from 413-rule runs. Regenerate and verify the affected captures for 418 before claiming the same coverage. Preserve the provenance of historical data. Provider fixtures and the local full gate have separate inventories.

## Replay ownership

| Area | Published #373 gaps | Local gaps at `2490d72b1` | Next verification |
|---|---:|---:|---|
| Operators | 7 | 0 | Run all selected operations together with query cache tests. |
| Language providers | 188 | 174 | Integrate provider batches and verify exact rows and negative controls. |
| Engine and query | 15 | 5 | Fold in the five engine owners. A forced incorrect screen decision must fail even if a second guard yields the correct final answer. |
| Other kernel crates, language interface, workflows, SDK and CLI | 158 | 151 | Integrate program snapshots, then close remaining services, collections and entries. |
| Total | 368 | 330 | Recount from spec paths and verify runtime evidence separately after every integration. |

## Integration

- [x] Confirm remote checks started. At 18:12 UTC on 2026-12-12, 152 of 177 current heads from #197 through #373 were queued, 13 running and 12 failed. Auto-merge was off.
- [ ] Triage #201–204, #212, #214, #225–226, #234, #333 and #341–342. The old #234 runner hid the test name. #240 addressed two placement failures. The #373 formatting check still flags query session reporting and replay rows.
- [x] Pin the replay and timing commands in the repository workflow tests. At #373 the combined PR plan selects all three component checks and the allocation check. The root CI tests passed locally using JUnit.
- [ ] Verify each remote verdict and link failures to fixes. A successful local run does not close this task.
- [ ] Reconcile the explicit trait and implementation census with the shared behavior suites. Count uncovered implementations separately from uncovered replay placements.

## Shared behavior tests

Track each family separately. At commit `3c80879f4` the source census found 415 explicit production traits in 24 crates. Of those, 399 declare methods. These numbers count declarations, not missing tests. Include macro-generated implementations in the discovery audit.

- [x] Provider relation collection items have a typed shared test requirement in the provider spec.
- [x] At #355 the first inventory contained 17 workflow and 31 language outbound adapters. #369 raised the language count to 34 and the total to 51. The first scan found nine calls conditional on case selection plus a missing Python notes test. #353 and #354 address these. #355 requires a direct call in a test of the owning port. The initial 48 corresponding tests passed locally as part of 548 library tests. Altering the pinned Python import offset failed the adapter test. Restoring it passed.
- [x] #367 and #368 verify the checker and concrete adapter in the passing test. Guarding away the checker, ignoring the test or substituting the memory cache for discard each failed the gate. #369 brought three Python grammar adapters into the same layout. #370 requires the port, interface and adapter files in the workflow and language specs.
- [ ] Audit method and failure coverage in each port suite. Confirm reference independence by introducing wrong answers.
- [ ] Stabilize the [100 to 400 rule planning growth check](../../../projects/ryo/crates/kernel/operators/src/prepare/service_test/growth/test.rs) without weakening its 8× limit. Under load the parent failed two of twelve runs and the candidate failed six. Both passed all twelve runs on an isolated CPU. Keep the wall and CPU measurements visible.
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
