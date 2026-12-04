# QA: domain/plan

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 15 blocking findings. Full review with every finding:
`build/codex/review3/plan.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.8`.

Counts: 89 PASS, 12 FAIL, 15 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (9): A4, C7, I2, I3, I4, I5, J3, K4, N36
- Failing lines checked at the build (3): A2, F4, N34

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | domain/plan/api.txt:31,219,222,245 contains the four headings in order. |
| A2 | FAIL | at build | domain/plan/moves.tsv:7–9 has no Lower contract-case file; finding 5. |
| A3 | PASS | before build | domain/plan/api.txt:193–196 declares the two consumed plan-specific seams locally; :219 declares no additional port. |
| A4 | FAIL | before build | domain/plan/api.txt:198–201 hides emit-use and base provenance from seam implementers; finding 3. |
| A5 | PASS | before build | domain/plan/api.txt:245–251 records private stages and values and their reasons; frozen stub compile clean. |
| A6 | PASS | at build | domain/plan/api.txt:225,239,242 one new per service; edge builds in dataflow.dot:1462–1479,1512–1529,1566–1583. |
| A7 | PASS | before build | domain/plan/brief.md:573–575 requires the normalized listing diff to be empty. Actual product diff pending. |
| B1 | PASS | before build | domain/plan/api.txt:74–88 uses named alternatives; recorded check-plain clean. |
| B2 | PASS | before build | domain/plan/api.txt:107–110 makes the payload private; paired scalar conversions and byte constructor are the specific forms checks/check-plain.py:133–160 accepts. |
| B3 | PASS | before build | domain/plan/api.txt:15–22 reuses foreign vocabulary; recorded check-types clean. |
| B4 | PASS | before build | domain/plan/api.txt:36–45,63–92,118–128 lists exposed fields and variants; opaque representations are private; frozen stub compile clean. |
| B5 | PASS | before build | domain/plan/api.txt:80–84 describes logical crossings by column identity, scope, keys and schema. |
| C1 | PASS | before build | domain/plan/api.txt:225–237 takes all eight long-lived collaborators in new. |
| C2 | PASS | before build | domain/plan/api.txt:33–35,194,196 have no worker store; check-di run from the freeze produced no output. |
| C3 | PASS | before build | domain/plan/api.txt:33–35 takes the current request, checked query/vocabularies or plan/bindings and consumer. |
| C4 | PASS | before build | domain/plan/api.txt:224–243 has one LowerEnv and two one-parameter instrumented services. |
| C5 | PASS | at build | domain/plan/spec.md:88–90 and api.txt:193–196 specify static calls, including the continuation. |
| C6 | PASS | at build | domain/plan/spec.md:895–897 assigns concrete composition to edges; programs receives Lower. |
| C7 | FAIL | before build | domain/plan/tests.tsv:95 does drive LowerService over fakes, but the separate Lower fixture in domain/programs/brief.md:153 cannot construct slots; finding 4. |
| D1 | PASS | before build | tm-entries.md:133–134 places idiomatic.arch/domain on the plan crate. |
| D2 | PASS | before build | domain/plan/sheet.md:734 gives the concept tree; check-files run from the freeze produced no output. |
| D3 | PASS | before build | domain/plan/brief.md:126–181 lays out interface/service pairs and private values; the operations consume in-memory inputs (api.txt:33–35). |
| D4 | PASS | at build | domain/plan/brief.md:465 requires the length/naming rule, :589 runs tm. File lengths of the built crate remain unmeasured. |
| D5 | PASS | before build | domain/plan/sheet.md:891 matches brief.md:48 on seven earlier domain imports; frozen check-graph clean. The separate Tastemaker allowlist fails finding 11. |
| E1 | PASS | before build | tm-entries.md:951 explicitly marks all six plan violation rows FIXED. |
| E2 | PASS | before build | tm-entries.md:133–134 has crate-plan and domain-plan at the new path. |
| E3 | PASS | before build | tm-entries.md:301 and domain/plan/brief.md:469 identify the replacement lookup and relation-column paths. |
| E4 | PASS | before build | tm-entries.md:575–580,597–607 identifies the four rule drafts, their cases and placement. |
| F1 | PASS | before build | domain/plan/brief.md:377–385 assigns rows 1,7,8,16,20,23,35 to lower, cut, SelectArguments, logical, subject and StepNodes. |
| F2 | N/A | at build | domain/plan/sheet.md:903–909 uses load-time schema and addresses; no runtime cell crosses here. |
| F3 | N/A | before build | domain/plan/brief.md:341–343 explains the absence of hot-cell or per-file allocation tests. |
| F4 | FAIL | at build | domain/plan/brief.md:89–98 sets the bars, but :402 omits specific upgrade cells/figures in gate-outcome.md:618–619; finding 10. |
| G1 | PASS | before build | domain/plan/sheet.md:871–881 identifies image and attribution coverage; benchmarks/sheet.md:654–655 preserves verify timings through the consuming edge. Real benches pending. |
| G2 | N/A | before build | domain/plan/sheet.md:885–887 assigns stderr keys to the harness and lint; plan contributes no direct event. |
| H1 | PASS | before build | domain/plan/sheet.md:21–24 names one owned thing, the plan. Lowering, marking and cutting are operations on it. |
| H2 | PASS | before build | domain/plan/brief.md:363–367 and levers.md:275–278 put mark and cut implementation changes in this crate. External replacement has finding 3. |
| I1 | PASS | before build | domain/plan/brief.md:561–569 introduces the executable checks; recorded check-workorders clean. Conflicting instructions found by reading are identified separately. |
| I2 | FAIL | before build | Recorded coverage was clean and all revisioned ranges exist; domain/plan/spec.md:827 nevertheless requires code explicitly left behind in domain/ryoql/moves.tsv:122; finding 7. |
| I3 | FAIL | before build | domain/plan/tests.tsv:95 imposes a false expected call count (finding 13); reusable adapter cases are missing at domain/plan/moves.tsv:7–9 (finding 5). Historical inventory and explicit drops appear at spec.md:939 and tests.tsv:112–184. |
| I4 | FAIL | before build | domain/plan/brief.md:589,594 sets completion commands incompatible with the allowlist and fixture feature; findings 11 and 17. |
| I5 | FAIL | before build | The supplied 32-package type-check passed, but the real required contracts cannot preserve the promised admission data through domain/plan/api.txt:120–123 or construct slots from a caller-side fixture (:93–94); findings 2 and 4. |
| J1 | PASS | before build | domain/plan/sheet.md:378–395 gives pinned signature/source evidence; recorded check-quotes clean. |
| J2 | PASS | before build | domain/plan/api.txt:253–292 assigns the old traits/items fates; recorded check-ledger clean. |
| J3 | FAIL | before build | domain/plan/sheet.md:349,744 says lower shares/runs typed checks; api.txt:10–14 and spec.md:682 separate the lint and judge paths. Finding 6. |
| K1 | PASS | before build | dataflow.dot:470–479,813–815,1067–1074,1188–1190,1258–1260 and the edge builds account for Lower, two seams, three implementations, factories and all eight held collaborators. |
| K2 | PASS | before build | Recorded dataflow.py clean; domain/plan/api.txt:33–35 and dataflow.dot:1067–1074 contain the structural call path. See findings 1–4 for payload semantics. |
| K3 | PASS | before build | Recorded composition probe compiled cold with warnings denied; domain/plan/api.txt:34 is the composition seam. |
| K4 | FAIL | before build | Frozen fit.rs compiled; domain/plan/fit.rs:25 models a quadratic rule lookup and :234 does not prove the promised admission context. Findings 2 and 12. |
| L1 | PASS | at build | domain/plan/moves.tsv:37,112 neutralizes old fixture language names; frozen leaks clean. |
| L2 | PASS | before build | domain/plan/tests.tsv:109 uses generic kind/pattern behavior; recorded leaks clean; D2 routes the two formerly engine-owned names through declarations (spec.md:98–101). |
| L3 | PASS | before build | domain/plan/spec.md:98–106 obtains declared relations and linked syntax words from LowerRequest/Catalog. Tree column ordinals in fit.rs:38–48 mirror the engine's native schemas. |
| L4 | PASS | before build | domain/plan/sheet.md:891 limits imports to domain dependencies; recorded leaks and graph checks clean. |
| M1 | PASS | before build | domain/plan/api.txt:40–41,95–100 accepts additional named declarations and shapes. |
| M2 | PASS | before build | domain/plan/spec.md:98–101 requires shape/source declarations, with no parser-specific implementation. |
| M3 | PASS | before build | domain/plan/api.txt:80–88 retains split and project-only answers and crossing demands. |
| M4 | PASS | before build | domain/plan/spec.md:120–138 and api.txt:83–88 separate phase scopes and logical planning from execution; upstream whole-program facts may be inputs. |
| M5 | PASS | before build | domain/plan/api.txt:68–73,80–88 preserves recursive demands and scope; the contract imposes no semantic-family pruning. |
| N1 | PASS | at build | domain/plan/brief.md:499. wall time: crate profile `P1-wall`. Specified output; runtime verification pending. |
| N2 | PASS | at build | domain/plan/brief.md:500. CPU time: crate profile `P2-cpu`; the one-worker CPU cells. Specified output; runtime verification pending. |
| N3 | N/A | before build | domain/plan/brief.md:501. Plan produces none of the P3 clocks (profiling.md:266). |
| N4 | N/A | at build | domain/plan/brief.md:502. Startup keys belong to the edges/images. |
| N5 | N/A | at build | domain/plan/brief.md:503. Plan does not own warm/edit keys. |
| N6 | PASS | at build | domain/plan/brief.md:504. CPU samples: `P6-samples` lists ryo_plan. Specified output; runtime verification pending. |
| N7 | PASS | at build | domain/plan/brief.md:505. off-CPU per point: clock rows carry `off_cpu_ns`. Specified output; runtime verification pending. |
| N8 | PASS | at build | domain/plan/brief.md:506. call time per point: clock rows carry `calls cpu_ns self_cpu_ns wall_ns`. Specified output; runtime verification pending. |
| N9 | PASS | at build | domain/plan/brief.md:507. latency distribution: clock rows carry `p50_ns p90_ns p99_ns max_ns`. Specified output; runtime verification pending. |
| N10 | N/A | at build | domain/plan/brief.md:508. Owner-thread planning does not run a worker pool. |
| N11 | PASS | at build | domain/plan/brief.md:509. start-up by crate: `P12-startup-ir` lists ryo_plan. Specified output; runtime verification pending. |
| N12 | PASS | before build | domain/plan/brief.md:510. The G1 thresholds are in domain/plan/brief.md:89–90 and PRICE_BY_CRATE=1 is at :614; frozen profiling static passed. Actual Ir pending. |
| N13 | PASS | at build | domain/plan/brief.md:511. inclusive instructions and calls: `P14-inclusive`; counts rows carry `calls`. Specified output; runtime verification pending. |
| N14 | PASS | at build | domain/plan/brief.md:512. cache misses: `P15-cache-misses`. Specified output; runtime verification pending. |
| N15 | PASS | at build | domain/plan/brief.md:513. branch mispredictions: `P16-branch-misses`. Specified output; runtime verification pending. |
| N16 | PASS | at build | domain/plan/brief.md:514. hardware counters: cycles and IPC, or `unsupported`. Specified output; runtime verification pending. |
| N17 | PASS | at build | domain/plan/brief.md:515. peak RSS: `P18-peak-rss`. Specified output; runtime verification pending. |
| N18 | PASS | at build | domain/plan/brief.md:516. peak heap: `P19-peak-heap`; the dagster and fastapi peak cells. Specified output; runtime verification pending. |
| N19 | PASS | at build | domain/plan/brief.md:517. heap at peak by crate: `P20-heap-at-peak`. Specified output; runtime verification pending. |
| N20 | PASS | at build | domain/plan/brief.md:518. allocator calls, G3: `P21-alloc-calls`; allocations rows carry `allocs`; the malloc loop of section 5. Specified output; runtime verification pending. |
| N21 | PASS | at build | domain/plan/brief.md:519. allocated bytes: `P22-alloc-bytes`; rows carry `alloc_bytes`. Specified output; runtime verification pending. |
| N22 | N/A | before build | domain/plan/brief.md:520. No per-file call (domain/plan/sheet.md:905). |
| N23 | N/A | before build | domain/plan/brief.md:521. Plan touches schema, not runtime cells. |
| N24 | N/A | before build | domain/plan/brief.md:522. Plan does not retain answers past the run. |
| N25 | PASS | at build | domain/plan/brief.md:523. page faults: the crate's profile reports them. Specified output; runtime verification pending. |
| N26 | PASS | at build | domain/plan/brief.md:524. context switches: the crate's profile reports them. Specified output; runtime verification pending. |
| N27 | PASS | at build | domain/plan/brief.md:525. CPU migrations: the crate's profile reports them. Specified output; runtime verification pending. |
| N28 | PASS | at build | domain/plan/brief.md:526. system calls by crate: `P29-syscalls`: 0 (domain). Specified output; runtime verification pending. |
| N29 | PASS | at build | domain/plan/brief.md:527. file bytes by crate: `P30-io-bytes`: 0 (no I/O). Specified output; runtime verification pending. |
| N30 | N/A | at build | domain/plan/brief.md:528. No kept-record store. |
| N31 | N/A | before build | domain/plan/brief.md:529. No direct CHECK_SESSION key (domain/plan/sheet.md:885). |
| N32 | N/A | before build | domain/plan/brief.md:530. Plan constructs nodes and never runs them. |
| N33 | PASS | at build | domain/plan/brief.md:531. domain/plan/spec.md:914–924 defines the counts of plan-stage inputs and outputs; no operator rows are produced here. |
| N34 | FAIL | at build | domain/plan/brief.md:532. Aggregate subtraction cannot supply method outcomes; finding 9. |
| N35 | PASS | before build | domain/plan/brief.md:533. domain/plan/brief.md:369–371 specifies N and 4N and all three growth metrics. Static configuration verified; execution depends on finding 17. |
| N36 | FAIL | before build | domain/plan/brief.md:534. Bench fixture creation/activation is missing at domain/plan/brief.md:113,594; finding 17. |
| N37 | PASS | before build | domain/plan/brief.md:535. benchmarks/sheet.md:654–655 keeps all three per-rule measures. Benchmarks owns P38 (domain/plan/brief.md:368). |
| N38 | PASS | at build | domain/plan/brief.md:536. binary size by crate: `P39-binary-bytes`. Specified output; runtime verification pending. |
| N39 | PASS | at build | domain/plan/brief.md:537. compile time by crate: `P40-compile-s`. Specified output; runtime verification pending. |
| N40 | PASS | at build | domain/plan/brief.md:538. tool: clock: clock row per point in the metered run; none with InstrumentsOff. Specified output; runtime verification pending. |
| N41 | PASS | at build | domain/plan/brief.md:539. tool: allocations: allocations row per point. Specified output; runtime verification pending. |
| N42 | PASS | at build | domain/plan/brief.md:540. domain/plan/tests.tsv:97 requires the named all-points recording test; domain/measure/api.txt:103 supplies its assertion. Frozen static clean; runtime pending. |
| N43 | PASS | at build | domain/plan/brief.md:541. tool: trace: a trace span per point. Specified output; runtime verification pending. |
| N44 | PASS | at build | domain/plan/brief.md:542. tool: instructions: Callgrind trace at the points holds only them. Specified output; runtime verification pending. |
| N45 | PASS | at build | domain/plan/brief.md:543. tool: samples: point markers in the perf run. Specified output; runtime verification pending. |
| N46 | PASS | at build | domain/plan/brief.md:544. tool: heap: heap row per point. Specified output; runtime verification pending. |
| N47 | PASS | at build | domain/plan/brief.md:545. tool: hardware: hardware row or `unsupported`. Specified output; runtime verification pending. |
| N48 | N/A | at build | domain/plan/brief.md:546. No local run counter; the shared policy assigns reads to the measuring adapter. |
| N49 | PASS | at build | domain/plan/brief.md:547. domain/plan/api.txt:225,239,242 injects Instruments at all three factories. |
| N50 | PASS | before build | domain/plan/brief.md:548. domain/plan/api.txt:204–217 lists the twelve variants and From, mapped to stable names at brief.md:352–357. |
| N51 | PASS | before build | domain/plan/brief.md:549. domain/plan/brief.md:358–362 explicitly excludes numbering, column use, words and single-step merges. |
| N52 | PASS | before build | domain/plan/brief.md:550. domain/plan/spec.md:895–897 and api.txt:235–242 inject marking and partition. Built-in implementation can be replaced; available outside data is limited by finding 3. |
| N53 | PASS | at build | domain/plan/brief.md:551. domain/plan/brief.md:303–306,351 forbids local tools and assigns composition to edges; recorded static check clean. |
| N54 | PASS | before build | domain/plan/brief.md:552. domain/plan/brief.md:89–94,351 binds the zero-sized off adapter and G1/G4; gate-nocopy.md:92 adds the linkage gate. Binary evidence pending. |
| N55 | N/A | before build | domain/plan/brief.md:553. No kernel or per-step point (domain/plan/brief.md:372). |
| N56 | PASS | before build | domain/plan/brief.md:554. domain/plan/brief.md:345–373,594–596 contains the required PROFILE fields and commands/results. Their usability is reviewed at I4/N36. |
| N57 | PASS | before build | domain/plan/brief.md:555. domain/plan/sheet.md:891, brief.md:48,346 names measure; frozen graph/static checks clean. |
| N58 | PASS | before build | domain/plan/brief.md:556. domain/plan/api.txt:204–243 uses typed points and Instruments only; frozen static clean. |
| N59 | PASS | at build | domain/plan/brief.md:557. domain/plan/brief.md:595–596 requires the per-library profile and missing-output check. Output files were not supplied. |
