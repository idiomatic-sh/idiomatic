# QA: application/screen

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 14 blocking findings. Full review with every finding:
`build/codex/review3/screen.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.16`.

Counts: 60 PASS, 14 FAIL, 42 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (11): A4, C7, G1, G2, I3, I4, J3, K4, M5, N31, N36
- Failing lines checked at the build (3): A2, C5, N34

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | application/screen/api.txt:33,82,142,188 are the four section boundaries. |
| A2 | FAIL | at build | application/screen/moves.tsv:7,24,27 omit reusable cases for the offered use-case methods; finding 3. |
| A3 | PASS | before build | application/screen/api.txt:83-92 declares the four interfaces consumed here; execute implements the file (application/execute/spec.md:740). |
| A4 | FAIL | before build | application/screen/sheet.md:441 explicitly limits meaningful implementations to the defining crate; finding 2. |
| A5 | PASS | before build | application/screen/api.txt:188-247 records removed/hidden surfaces and their replacements, including private point and algebra; recorded stubs compile. |
| A6 | PASS | at build | application/screen/api.txt:150,153,176,180,184 lists five constructors; SDK composition at edges/sdk/fit.rs:481,490 and graph edges dataflow.dot:1482,1532. Production TM execution awaits the build. |
| A7 | PASS | before build | application/screen/brief.md:529-533,577-580 requires listing-diff plus unstripped paths, re-export origins, associated bounds and lifetime comparison with fixtures. Actual equality awaits the build. |
| B1 | PASS | before build | Recorded check-plain; application/screen/api.txt:115-140 enumerates the missing/unknown cases. |
| B2 | PASS | before build | Recorded check-plain; application/screen/api.txt:53-65,94-108 uses named values even for flags, bytes and column selection. |
| B3 | PASS | before build | Recorded check-types; application/screen/api.txt:58 re-exports tree's Presence; :35-38 uses other owners' ordinals and binding numbers. |
| B4 | PASS | before build | application/screen/api.txt:39-42,53-65,80,114-140 gives alternatives and public fields; private representations explicitly opaque at spec.md:141,283. Recorded stub compile. |
| B5 | PASS | before build | application/screen/api.txt:68-80 exposes logical emit columns and node positions; :94 selects a semantic relation column, :95 lends a generic reader. No bitset layout, storage-column vector or table slot crosses. |
| C1 | PASS | before build | application/screen/api.txt:143-153 injects the five preparation collaborators and three screen collaborators once; spec.md:570 puts per-load requirements with the loaded programs. |
| C2 | PASS | before build | check-di.py run clean; application/screen/api.txt:95-96 returns a Copy reader, never the worker's store. |
| C3 | PASS | before build | application/screen/api.txt:35,37-38 takes the current preparation inputs or file/bindings and their scratch/output buffers; mutable Intern is lent only for the owner call. |
| C4 | PASS | before build | application/screen/api.txt:143-154 has a single PrepareScreensEnv enclosing the external services; the other implementation has three directly generic collaborators. |
| C5 | FAIL | at build | application/screen/api.txt:54 reaches a per-word dyn classifier through SourceWords; finding 13. |
| C6 | PASS | at build | application/screen/spec.md:569-580 leaves concrete adapter selection to edges. Test wiring in fit.rs:415-419 is a composition probe. |
| C7 | FAIL | before build | application/screen/tests.tsv:12 specifies a counting file fake, but an independent fake of the other use case cannot cheaply make its result (api.txt:35,49); finding 4. |
| D1 | PASS | before build | application/screen/brief.md:89 uses nu-hex 0.4.0; tm-entries.md:149-151 places the crate and nu-hex entries at the application path. |
| D2 | PASS | before build | check-files.py run clean; application/screen/moves.tsv:7-8,129-130 uses module, role, test and value paths. |
| D3 | PASS | before build | application/screen/brief.md:165-166 and sheet.md:567-602 map domain behavior to concept interfaces/services; the two inbound traits use the application roles. |
| D4 | PASS | at build | application/screen/brief.md:170,416 imposes the 400-line limit on the deliverable and specifies the length check. The destination tree at :92-162 has no catch-all module. Actual line counts await written bodies. |
| D5 | PASS | before build | Recorded check-graph; application/screen/brief.md:71-75,331 and sheet.md section 9 (sheet.md:758) limit imports to eight named domain/outbound crates plus measure. |
| E1 | PASS | before build | tm-entries.md:953 marks screen's six violation entries FIXED. |
| E2 | PASS | before build | tm-entries.md:149-151 gives crate-screen, nu-hex-screen and the manifest allowlist at the new path. |
| E3 | PASS | before build | tm-entries.md:287-310 maps old layer/execution placements to new paths and entries. |
| E4 | PASS | before build | tm-entries.md:415,450,481,539 documents the environment, no-copy, fixtures and hot-interface rules; application/screen/brief.md:375-385 identifies applied rules. |
| F1 | PASS | before build | application/screen/spec.md:533-541 maps gains 11,19,21,28,29,35,49,12,24 to Verdict, shared preparation, binding, language offers, Price, plan summaries, requirements, facts and asked_first. |
| F2 | PASS | at build | application/screen/api.txt:94-96 and sheet.md:398-412 require a statically dispatched borrowed reader and in-place callback; the allowed first copy ends in execute's store (mechanisms.md:154). |
| F3 | PASS | before build | application/screen/tests.tsv:13-14,29 specifies allocation and crossing counters at two sizes. |
| F4 | PASS | at build | application/screen/brief.md:56-64 gives the floor, five G1 workloads, total, NF window/three medians and both upgrade figures; gate-outcome.md:617,620 assigns them. |
| G1 | FAIL | before build | benchmarks/spec.md:74 consumes the CHECK_SESSION keys; application/screen/spec.md:289 defines a different position count and execute cannot obtain exact_inputs[0]. Findings 7 and 9. |
| G2 | FAIL | before build | application/execute/spec.md:521 and application/screen/api.txt:51 do not provide build 139's two counter meanings together; findings 7 and 9. |
| H1 | PASS | before build | application/screen/sheet.md:13 identifies one responsibility, deciding which programs can produce a row for this file. |
| H2 | PASS | before build | levers.md:193 assigns the self-contained witness/ordering/cache lever L22 to screen. The separately assigned cross-crate L20 and L21 have explicit owners at levers.md:191-192. |
| I1 | PASS | before build | Recorded check-workorders; application/screen/brief.md:512-559 assigns builder and integrator commands, with no owner choice left open. I4 concerns their substance. |
| I2 | PASS | before build | 128 move rows, 67 pinned and 61 source-free. Read all 26 pinned blobs and checked every stated interval, including comma-separated extents, against its real revision. application/screen/moves.tsv:9-16,40,49,127-130; recorded coverage clean. |
| I3 | FAIL | before build | All seven old tests are present (application/screen/tests.tsv:3-9); the promised adapter contract test lacks the observable inputs for its assertions at :25. Finding 11. |
| I4 | FAIL | before build | application/screen/brief.md:550,557 contain two independently broken acceptance commands. Findings 8 and 10. |
| I5 | PASS | before build | Recorded whole workspace compile, including the joined SDK PrepareScreensEnv composition (edges/sdk/fit.rs:50). Real behavioral fit is addressed separately. |
| J1 | PASS | before build | Recorded check-quotes; e.g. application/screen/sheet.md:164 quotes the actual mutable program and omission mask at 2a207464c:X/pair_summary/cost.rs:207. |
| J2 | PASS | before build | Recorded check-ledger; application/screen/api.txt:224-236 follows former presence masks, compiler and evaluator to their destinations. |
| J3 | FAIL | before build | application/screen/spec.md:12-13 says Answered needs no run; the caller may still have to run after late named coverage, spec.md:423. Align the summary with the candidate/final distinction in finding 1. |
| K1 | PASS | before build | dataflow.dot:75-93,543,884-887,1115-1124,1209-1215,1482-1483,1532-1533 names the file, two use cases, three parts, environment and five factories and shows implementation, dependency and composition. |
| K2 | PASS | before build | Recorded clean dataflow.py; checks/dataflow_paths.py:134 describes the owner preparation crossing. Its graph test does not model temporal coverage or count indistinguishable verdicts. |
| K3 | PASS | before build | Recorded composition package 0/0 with warnings denied; checks/dataflow_paths.py:376-385,497-499 wires the actual associated services and constructors. |
| K4 | FAIL | before build | Recorded screen test target compiles; its proposed port implementation at application/screen/fit.rs:99-123,126 ignores the partial list on all three read paths. Finding 12. |
| L1 | PASS | at build | Recorded leaks check; application/screen/sheet.md:645-655 routes language-specific vocabulary through declarations and tree roles. |
| L2 | PASS | before build | Recorded leaks check; application/screen/moves.tsv:127-128 takes the general filter, removing the benchmark language reference from the implementation. |
| L3 | PASS | before build | application/screen/api.txt:54-65 supplies language words/offers; moves.tsv:37 dispatches on Catalog::tree_reading; catalog host facts at moves.tsv:16 are engine-owned. |
| L4 | PASS | before build | Recorded leaks/graph checks; application/screen/brief.md:71-75 lists no benchmark consumer dependency. The fork is a source of an algorithm, not a runtime rule pack. |
| M1 | PASS | before build | application/screen/api.txt:54,65,96 uses open declarations and generic facts. Unrecognized evidence may leave Run. |
| M2 | PASS | before build | application/screen/api.txt:95-101 requires a reader and coverage, independent of the library producing a relation. |
| M3 | PASS | before build | application/screen/spec.md:193-198,285-288 and api.txt:108 account for carried inputs and actual projection demand. |
| M4 | PASS | before build | application/screen/spec.md:22-26 and PATTERN.md section 6.10 allow a preceding whole-program phase to supply facts through the existing file view. |
| M5 | FAIL | before build | application/screen/spec.md:198,423 gives conflicting finality to a proof in the presence of late named uncertainty. A final Answered can discard semantic evidence; finding 1. |
| N1 | N/A | at build | application/screen/brief.md:450. Build evidence: wall time requires crate profile `P1-wall`. No such measurement or binary in the supplied record. |
| N2 | N/A | at build | application/screen/brief.md:451. Build evidence: CPU time requires crate profile `P2-cpu`. No such measurement or binary in the supplied record. |
| N3 | N/A | before build | application/screen/brief.md:452. Scope: execute owns the seven phase clocks. |
| N4 | N/A | at build | application/screen/brief.md:453. Scope: no start-up ownership. |
| N5 | N/A | at build | application/screen/brief.md:454. Scope: no warm/edit ownership. |
| N6 | N/A | at build | application/screen/brief.md:455. Build evidence: CPU samples requires `P6-samples` lists ryo_screen. No such measurement or binary in the supplied record. |
| N7 | N/A | at build | application/screen/brief.md:456. Build evidence: off-CPU per point requires clock rows carry `off_cpu_ns`. No such measurement or binary in the supplied record. |
| N8 | N/A | at build | application/screen/brief.md:457. Build evidence: call time per point requires clock rows carry `calls cpu_ns self_cpu_ns wall_ns`. No such measurement or binary in the supplied record. |
| N9 | N/A | at build | application/screen/brief.md:458. Build evidence: latency distribution requires clock rows carry `p50_ns p90_ns p99_ns max_ns`. No such measurement or binary in the supplied record. |
| N10 | N/A | at build | application/screen/brief.md:459. Scope: workers belong to the scheduler. |
| N11 | N/A | at build | application/screen/brief.md:460. Build evidence: start-up by crate requires `P12-startup-ir` lists ryo_screen. No such measurement or binary in the supplied record. |
| N12 | PASS | before build | application/screen/brief.md:461. G1 thresholds and the PRICE_BY_CRATE=1 workload loop are explicit at application/screen/brief.md:56-57,568-570; actual instruction counts await the gate. |
| N13 | N/A | at build | application/screen/brief.md:462. Build evidence: inclusive instructions and calls requires `P14-inclusive`; counts rows carry `calls`. No such measurement or binary in the supplied record. |
| N14 | N/A | at build | application/screen/brief.md:463. Build evidence: cache misses requires `P15-cache-misses`. No such measurement or binary in the supplied record. |
| N15 | N/A | at build | application/screen/brief.md:464. Build evidence: branch mispredictions requires `P16-branch-misses`. No such measurement or binary in the supplied record. |
| N16 | N/A | at build | application/screen/brief.md:465. Build evidence: hardware counters requires cycles and IPC, or `unsupported`. No such measurement or binary in the supplied record. |
| N17 | N/A | at build | application/screen/brief.md:466. Build evidence: peak RSS requires `P18-peak-rss`. No such measurement or binary in the supplied record. |
| N18 | N/A | at build | application/screen/brief.md:467. Build evidence: peak heap requires `P19-peak-heap`; G2. No such measurement or binary in the supplied record. |
| N19 | N/A | at build | application/screen/brief.md:468. Build evidence: heap at peak by crate requires `P20-heap-at-peak`. No such measurement or binary in the supplied record. |
| N20 | N/A | at build | application/screen/brief.md:469. Build evidence: allocator calls, G3 requires `P21-alloc-calls`; allocations rows carry `allocs`; check I6. No such measurement or binary in the supplied record. |
| N21 | N/A | at build | application/screen/brief.md:470. Build evidence: allocated bytes requires `P22-alloc-bytes`; rows carry `alloc_bytes`. No such measurement or binary in the supplied record. |
| N22 | PASS | before build | application/screen/brief.md:471. application/screen/tests.tsv:29 requires counts constant at N and 4N, for cells and files. |
| N23 | PASS | before build | application/screen/brief.md:472. application/screen/tests.tsv:14 requires owned_cell zero and in-place reads at two sizes. |
| N24 | N/A | before build | application/screen/brief.md:473. Scope: execute owns retained answers. |
| N25 | N/A | at build | application/screen/brief.md:474. Build evidence: page faults requires the crate's profile reports them. No such measurement or binary in the supplied record. |
| N26 | N/A | at build | application/screen/brief.md:475. Build evidence: context switches requires the crate's profile reports them. No such measurement or binary in the supplied record. |
| N27 | N/A | at build | application/screen/brief.md:476. Build evidence: CPU migrations requires the crate's profile reports them. No such measurement or binary in the supplied record. |
| N28 | N/A | at build | application/screen/brief.md:477. Build evidence: system calls by crate requires `P29-syscalls`: 0 (no I/O in the crate). No such measurement or binary in the supplied record. |
| N29 | N/A | at build | application/screen/brief.md:478. Build evidence: file bytes by crate requires `P30-io-bytes`: 0. No such measurement or binary in the supplied record. |
| N30 | N/A | at build | application/screen/brief.md:479. Scope: cache owns the kept store. |
| N31 | FAIL | before build | application/screen/brief.md:480. The output keys exist but their required values do not follow from this boundary, application/screen/spec.md:289 and api.txt:38,51. Findings 7 and 9. |
| N32 | N/A | before build | application/screen/brief.md:481. Scope: no node runs are counted here. |
| N33 | N/A | at build | application/screen/brief.md:482. Scope: no operator/fill rows produced; profiling.md:354 assigns screen n for P34; the two screen pass points do separately count rules. |
| N34 | FAIL | at build | application/screen/brief.md:483. Rules in and rules left Run fail to distinguish four outcomes, application/screen/brief.md:312-314. Finding 6. |
| N35 | PASS | before build | application/screen/brief.md:484. application/screen/brief.md:323,364 sets both sizes, all three keys and performance/screen lock entries; the runnable benchmark gap is N36. |
| N36 | FAIL | before build | application/screen/brief.md:485. The external price benchmark lacks a public fixture for WitnessProgram and the command omits fixtures, application/screen/brief.md:321,557. Findings 5 and 10. |
| N37 | N/A | before build | application/screen/brief.md:486. Scope: screen does not compile rules. |
| N38 | N/A | at build | application/screen/brief.md:487. Build evidence: binary size by crate requires `P39-binary-bytes`. No such measurement or binary in the supplied record. |
| N39 | N/A | at build | application/screen/brief.md:488. Build evidence: compile time by crate requires `P40-compile-s`. No such measurement or binary in the supplied record. |
| N40 | N/A | at build | application/screen/brief.md:489. Build evidence: tool: clock requires clock row per point in the metered run; none with InstrumentsOff. No such measurement or binary in the supplied record. |
| N41 | N/A | at build | application/screen/brief.md:490. Build evidence: tool: allocations requires allocations row per point. No such measurement or binary in the supplied record. |
| N42 | PASS | at build | application/screen/brief.md:491. application/screen/tests.tsv:28 requires RecordingInstruments, every enter and matching leave. Static check passed; metered count rows await the build. |
| N43 | N/A | at build | application/screen/brief.md:492. Build evidence: tool: trace requires a trace span per point. No such measurement or binary in the supplied record. |
| N44 | N/A | at build | application/screen/brief.md:493. Build evidence: tool: instructions requires Callgrind trace at the points holds only them. No such measurement or binary in the supplied record. |
| N45 | N/A | at build | application/screen/brief.md:494. Build evidence: tool: samples requires point markers in the perf run. No such measurement or binary in the supplied record. |
| N46 | N/A | at build | application/screen/brief.md:495. Build evidence: tool: heap requires heap row per point. No such measurement or binary in the supplied record. |
| N47 | N/A | at build | application/screen/brief.md:496. Build evidence: tool: hardware requires hardware row or `unsupported`. No such measurement or binary in the supplied record. |
| N48 | N/A | at build | application/screen/brief.md:497. Scope: execute brackets this work for the run counters (application/execute/api.txt:318); screen reads none. |
| N49 | PASS | at build | application/screen/brief.md:498. all five generic constructors take the kit (application/screen/api.txt:150,153,176,180,184); static passed. |
| N50 | PASS | before build | application/screen/brief.md:499. application/screen/api.txt:194-209 lists the private enum and From mapping; brief.md:297-303 names all 14 points. checks/profiling.py:244 expressly accepts SURFACE private. |
| N51 | PASS | before build | application/screen/brief.md:500. application/screen/brief.md:304-314 explicitly omits points at each per-element/token site; static passed. |
| N52 | PASS | before build | application/screen/brief.md:501. application/screen/spec.md:569-580 and api.txt:150,153 inject Price, Compare, Catalog, Description, Clauses and WitnessRun generically; external implementability is A4. |
| N53 | PASS | at build | application/screen/brief.md:502. application/screen/brief.md:71-75,595-606 limits production imports and bans local clocks, counters and tools; static passed. |
| N54 | N/A | before build | application/screen/brief.md:503. Build evidence: zero cost off requires gate images compose `InstrumentsOff`; G1, G4 and G5 at the gate. No such measurement or binary in the supplied record. |
| N55 | PASS | before build | application/screen/brief.md:504. application/screen/brief.md:324-330 sets the +0.2% landing limit on fastapi and dagster with InstrumentsOff, including both generic per-file seams. |
| N56 | PASS | before build | application/screen/brief.md:505. application/screen/brief.md:293-334 gives kit, points, omissions, swappable parts, owner, bench and check IDs; static/workorders passed; individual command failures are I4. |
| N57 | PASS | before build | application/screen/brief.md:506. application/screen/sheet.md:760 and brief.md:331 name measure; recorded graph and actual profiling static clean. |
| N58 | PASS | before build | application/screen/brief.md:507. application/screen/api.txt:143-154 has only the injected instruments and screen collaborators; static found no withdrawn design. |
| N59 | N/A | at build | application/screen/brief.md:508. Build evidence: the crate appears in every per-crate measure requires `profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen` prints no MISSING. No such measurement or binary in the supplied record. |
