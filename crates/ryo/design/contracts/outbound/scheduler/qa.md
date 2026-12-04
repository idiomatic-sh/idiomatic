# QA: outbound/scheduler

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 18 blocking findings. Full review with every finding:
`build/codex/review3/scheduler.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.14`.

Counts: 59 PASS, 34 FAIL, 23 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (9): G1, G2, I3, I4, J3, K4, N22, N55, N56
- Failing lines checked at the build (25): A2, N6, N7, N8, N9, N10, N11, N13, N16, N20, N21, N29, N34, N38, N39, N40,
  N41, N42, N43, N44, N45, N46, N47, N48, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:24,44,66,87 has all four headings in order. |
| A2 | FAIL | at build | brief.md:139-149 omits both use-case contract fixture files (#3). |
| A3 | PASS | before build | sheet.md:324-335 names unrelated consumers project and lint plus the SDK; scheduler also consumes its port in spread. |
| A4 | PASS | before build | api.txt:45-64 gives every signature type, incoming count conversions, reason constructor and error variants. fit.rs:180,210 implements both methods. Recorded stub pass. |
| A5 | PASS | before build | api.txt:87-134 explains withdrawn names and private internals; moves.tsv:31-32 restricts contract helper to crate tests. Recorded private/stub result, redundant line #19. |
| A6 | PASS | at build | api.txt:73-75 has exactly one factory per real adapter; dataflow.dot:1508,1559-1560 shows edge construction. Real Tastemaker pending. |
| A7 | PASS | before build | brief.md:504-510 specifies the fixtures-inclusive listing, normalized diff and manual full comparison. Real listing pending, separate probe failure #2. |
| B1 | PASS | before build | Recorded check-plain clean; api.txt:46-51 uses Result and named refusals. |
| B2 | PASS | before build | Recorded check-plain clean; api.txt:54-64 has named counts and a named reason; From conversions are the representation boundary. |
| B3 | PASS | before build | Recorded check-types clean; api.txt:60 is the one shared WorkerCount used in application/project/api.txt:156. |
| B4 | PASS | before build | api.txt:27,35-42,48-64,76-85 specifies public fields/variants, opaque counts with conversions and unit fixtures. Implementable with the indicated private representations; recorded compile clean. |
| B5 | PASS | before build | api.txt:26,46-47 exchanges jobs, callbacks and completed values, exposing no table layout. |
| C1 | PASS | before build | spec.md:354-360 and api.txt:68-75 inject pool/port, capacity and instruments once. |
| C2 | PASS | before build | api.txt:25-29,45-47 takes no worker store or store factory. check-di.py run, no diagnostics. |
| C3 | PASS | before build | api.txt:26,29,46-47 takes work and jobs, an ask, workers/count or one operation; no repeated collaborator. |
| C4 | PASS | before build | api.txt:68,71,74 uses generic I and P. Three inputs at most; the single erased scheduler is specifically Accepted at spec.md:412. No foreign service implementation held. |
| C5 | PASS | at build | spec.md:409,412 specifically accepts dispatch per job callback and once per set. No erased domain interface; sheet.md:546-553 records the measurement. |
| C6 | PASS | at build | api.txt:73-75 hides all three implementations; production construction at the edges, as dataflow.dot:1508,1559-1560 illustrates. |
| C7 | PASS | before build | tests.tsv:21-24 drives spread through recording and failing fakes. Sizing needs only the fixed machine and kit; api.txt:28-29. |
| D1 | PASS | before build | PATTERN.md:267, tm-entries.md:205-206 and brief.md:360 agree on outbound nu-hex 0.4.0. |
| D2 | PASS | before build | check-files.py run with zero diagnostics; sheet.md:370-395 and moves.tsv:36-43 show module and role files. Missing A2 files are a completeness issue. |
| D3 | PASS | before build | brief.md:110-119,139-149 uses interface/use_case and interface/adapter under the applicable outbound roles; no domain I/O. |
| D4 | N/A | at build | Real file lengths require built source and Tastemaker. Planned tree at brief.md:93-149 has no catch-all names. |
| D5 | PASS | before build | sheet.md:498 and brief.md:317 both name only measure. Recorded graph check clean. |
| E1 | PASS | before build | tm-entries.md:960,965 marks the scheduler violations fixed. |
| E2 | PASS | before build | tm-entries.md:205-207 registers crate, nu-hex and allowlist against the new directory. |
| E3 | PASS | before build | tm-entries.md:205-207,759 and brief.md:362-365 identify the new crate path and surviving interface glob. |
| E4 | PASS | before build | tm-entries.md:481,759,817,849 specifies feature, client/scheduling and measurement globs and intent. No cell/domain adapter here. |
| F1 | PASS | before build | perf-gains.tsv:14,55 mapped at brief.md:325-326 to borrowing and active worker count; spec.md:347-350 includes D7. |
| F2 | PASS | at build | api.txt:46 lends jobs, fit.rs:126-139 moves the input into work and the answer into its numbered slot. No store-cell read/copy. |
| F3 | PASS | before build | tests.tsv:21,27 covers number of dispatch calls and per-set allocations; no hot table cells to cross. Required sizes separately fail N22. |
| F4 | PASS | at build | brief.md:44-75,348 has same-window three-pass NF, eight ten-worker wall/heap pairs, total and exclusive G1 floor, G3 and “none of its own”, matching gate-outcome.md:628. |
| G1 | FAIL | before build | sheet.md:482 gives benchmark callers a different pool-construction path from benchmarks/sheet.md:845 (#21). Local divan variants themselves can all use api.txt:73-75. |
| G2 | FAIL | before build | sheet.md:676-677 directs a measured value into a live placeholder and attributes phase values to scheduler (#14). |
| H1 | PASS | before build | sheet.md:11 defines a single responsibility, running numbered jobs on workers. |
| H2 | PASS | before build | sheet.md:469 puts queue and slot changes behind the port. Cohort and session-location levers belong elsewhere (levers.md:181,213). |
| I1 | PASS | before build | Recorded check-workorders clean; brief.md:498-501,516-527 maps success criteria to commands. Their actual effect is I4. |
| I2 | PASS | before build | Recorded coverage clean and pinned reads independently confirmed for moves.tsv:3-59 including the harness at :5. |
| I3 | FAIL | before build | tests.tsv:10,26 places positive counting checks in a process without the specified allocation instrumentation (#17). tests.tsv:3-39 otherwise accounts for the original port, sizing, fork and divan cases. |
| I4 | FAIL | before build | brief.md:509,526-527,538: real probe warnings, unjoined build profile and a removal check matching its own evidence (#2, #4, #5). |
| I5 | PASS | before build | Recorded cross-crate stub compile: all 32 packages, all targets/features, zero errors and warnings. Port signatures implementable; see K4 for the real probe target. |
| J1 | PASS | before build | Recorded check-quotes clean, e.g. sheet.md:25-28 matches f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8,17-19. |
| J2 | PASS | before build | Recorded check-ledger clean; spec.md:406-412 names the retained/moved contracts and two foreign ports. |
| J3 | FAIL | before build | spec.md:207 expands worker-zero dispatch to all pooled calls instead of just on_owner (#13). |
| K1 | PASS | before build | dataflow.dot:134-147,818,1193,1270,1506-1508,1559-1560 shows both use cases, port, five factories, fakes, held collaborators and edge composition; no scheduler env. |
| K2 | PASS | before build | Recorded dataflow clean; dataflow.dot:1270 shows the ordered-collect implementation calls the port. |
| K3 | PASS | before build | Recorded idiomatic-sh-ryo-probe compile clean with warnings denied. See actual consumer types in inbound/lint/api.txt:274 and application/project/api.txt:156. |
| K4 | FAIL | before build | fit.rs:299,369,378,381 and brief.md:509; real probes include dead items, and several lack a pinned source in their doc (#2). Generated target's clean compile confirmed only under checks/stub-workspace.py:1054. |
| L1 | PASS | at build | Recorded leaks clean. api.txt:25-29,45-47 defines generic work without language vocabulary. |
| L2 | PASS | before build | Recorded leaks clean. spec.md:12-16 gives callers all job partitioning and rule policy. |
| L3 | PASS | before build | api.txt:26,46 conveys generic input/jobs; no named engine relation, kind or word. Recorded leaks clean. |
| L4 | PASS | before build | sheet.md:498 imports measure; moves.tsv:49-50 is the scheduler microbench, with no rule-pack reader. Recorded leaks/graph clean. |
| M1 | PASS | before build | api.txt:26 permits any Send input/output; new relation families need no scheduler change. |
| M2 | PASS | before build | api.txt:46 invokes a callback by JobNumber; no parser or backing-library dependency. |
| M3 | PASS | before build | application/project/api.txt:156 already uses this port for cross-file work. |
| M4 | PASS | before build | spec.md:90-98 joins one complete set; a caller may schedule a prerequisite repository phase before the file phase. |
| M5 | PASS | before build | fit.rs:153-160 returns every filled slot in order; the scheduler has no semantic projection or filter. |
| N1 | N/A | at build | Gate/outputs pending. brief.md:44-46,68-75,430 specifies wall output and ten-worker NF cells; no run profile supplied. |
| N2 | N/A | at build | Gate/outputs pending. brief.md:431 specifies P2; there is no candidate CPU measurement for either worker count. |
| N3 | N/A | before build | brief.md:306-308 owns P11. Scheduler feeds a worker reading; it does not own the phase clocks of outbound/profile/spec.md:343-351. |
| N4 | N/A | at build | brief.md:433 assigns process startup to the SDK, CLI and images. |
| N5 | N/A | at build | brief.md:434; no cached session or warm/edit lifecycle in the port. |
| N6 | FAIL | at build | brief.md:435 relies on outputs for sampled CPU, but checks/profiling.py:359 accepts zero and I11 selects only the bench (#5, #15). |
| N7 | FAIL | at build | brief.md:436 requires off_cpu_ns per point; an absent scheduler point or meter file passes the designated check (#16). |
| N8 | FAIL | at build | brief.md:437 requires clock calls/CPU/self/wall per point; checks/profiling.py:367-375 tests keys only on rows present (#16). |
| N9 | FAIL | at build | brief.md:438 relies on the same check for percentiles and max, allowing whole point rows to vanish (#16). |
| N10 | FAIL | at build | brief.md:439 names P11 and per-thread exits; checks/profiling.py:317-318 has no such measure in the verified list (#15). |
| N11 | FAIL | at build | brief.md:440 calls for the zero-file profile but I11/I12 at :526-527 take only the crate bench directory (#5). |
| N12 | PASS | before build | brief.md:55-56,541-543 specifies total and qualifying exclusive G1 with PRICE_BY_CRATE=1 for all five workloads. Recorded static clean; actual price pending. |
| N13 | FAIL | at build | brief.md:442 covers inclusive samples, but no per-point calls row is required by the output verifier when a point is missing (#16). |
| N14 | N/A | at build | Gate/outputs pending; brief.md:443 specifies P15, checks/profiling.py:317 includes it. No I1/D1/LL sample supplied. |
| N15 | N/A | at build | Gate/outputs pending; brief.md:444 and checks/profiling.py:317 cover P16. No branch observations supplied. |
| N16 | FAIL | at build | brief.md:445 and checks/profiling.py:357 allow unsupported PMU; the check still accepts missing hardware point rows on a supported host (#16). |
| N17 | N/A | at build | Gate/outputs pending; brief.md:446 specifies P18 RSS info; no bench/run measurements supplied. |
| N18 | N/A | at build | Gate/outputs pending; brief.md:68-75,447 specifies P19 and heap cells, with no candidate heap medians supplied. |
| N19 | N/A | at build | Gate/outputs pending; brief.md:448 specifies P20 attribution. No heap-at-peak output supplied. |
| N20 | FAIL | at build | brief.md:449,545-547 covers P21/G3; point allocations can be absent and the verifier still accepts them (#16). |
| N21 | FAIL | at build | brief.md:450 and checks/profiling.py:322 name P22 and alloc_bytes but need not see a row for each point (#16). |
| N22 | FAIL | before build | tests.tsv:27 and spec.md:291 compare N and 100N, omitting 4N (#6). |
| N23 | N/A | before build | brief.md:452; no table-cell ownership or access on api.txt:26,46. |
| N24 | N/A | before build | brief.md:453; the result is moved back to the caller at fit.rs:160. No retained production answer store. |
| N25 | N/A | at build | Gate/outputs pending; brief.md:454 specifies P26. No minor/major fault profile supplied. |
| N26 | N/A | at build | Gate/outputs pending; brief.md:455 specifies P27. No voluntary/involuntary context-switch measurements supplied. |
| N27 | N/A | at build | Gate/outputs pending; brief.md:456 specifies P28. No migration observations supplied. |
| N28 | N/A | at build | Gate/outputs pending; brief.md:457 specifies P29. Scheduler is outbound; its OS-thread activity is measurable. |
| N29 | FAIL | at build | brief.md:458 relies on P30 output. checks/profiling.py:319,361 excludes scheduler from NO_IO, accepting nonzero file bytes for this file-I/O-free crate (#15). |
| N30 | N/A | at build | brief.md:459; store-size cells belong to cache. |
| N31 | N/A | before build | profiling.md section 3 P32 marks sched n. Scheduler feeds the separate diagnostic CPU calculation, not a P32 session-counter family; misleading brief.md:460 addressed in #14. |
| N32 | N/A | before build | brief.md:461; counting jobs and closures is unrelated to rule node runs. |
| N33 | N/A | at build | profiling.md section 3 P34 marks sched n. The crate elects to report count-shaped telemetry anyway; spec.md:386,390 specifies the two nonzero-output points. |
| N34 | FAIL | at build | spec.md:396 uses constants.rs; REVIEW-CHECKLIST.md:267 literally requires types.rs (#11). Actual outcomes are named once and matched separately at fit.rs:145-151,159. |
| N35 | PASS | before build | brief.md:309-312,525 prescribes all three growth measures at N and 4N; :344 names performance/scheduler. Recorded profiling static clean; lock/bar measurements pending. |
| N36 | PASS | before build | brief.md:88,309-312 specifies harness=false and microbenches for both use cases and both port methods through public constructors with Off. Recorded static clean. |
| N37 | N/A | before build | brief.md:466; scheduler never compiles a rule or owns bench-verify. |
| N38 | FAIL | at build | brief.md:467,526-527 omits the build-profile input supplying P39 per linked image (#5). |
| N39 | FAIL | at build | brief.md:468,526-527 omits the build-profile input supplying P40 per library (#5). |
| N40 | FAIL | at build | brief.md:469; missing clock rows for individual points or the entire scheduler pass the prescribed output check (#16). |
| N41 | FAIL | at build | brief.md:470; an allocations row for one point can stand for all six in the verifier (#16). |
| N42 | FAIL | at build | tests.tsv:41 really does require all six names on a recorder; brief.md:471 and checks/profiling.py:363-372 do not prove the real counts output at each (#16). |
| N43 | FAIL | at build | brief.md:472; the outputs command opens JSON/measuring text at checks/profiling.py:387-394 and never checks the actual trace file for scheduler spans (#16). |
| N44 | FAIL | at build | brief.md:473; that command cannot distinguish a scoped instruction trace from one collected with the region permanently on (#16). |
| N45 | FAIL | at build | brief.md:474; the command does not read emitted perf markers or match them to the six points (#16). |
| N46 | FAIL | at build | brief.md:475; checks/profiling.py:321-323,370-376 does not require per-point heap bytes and blocks (#16). |
| N47 | FAIL | at build | brief.md:476; the verifier does not require per-point hardware readings or unsupported status (#16). |
| N48 | FAIL | at build | brief.md:477 gives the designated tool correctly but sheet.md:675-677 assigns calculated admission to the wrong record (#14). |
| N49 | PASS | at build | api.txt:68,71,73-75 supplies generic I to all five constructors. Recorded static clean. |
| N50 | PASS | before build | api.txt:35-42 and brief.md:289-296 specify all six enum values, stable spellings and From conversion. Recorded static clean. |
| N51 | PASS | before build | spec.md:399-400 and brief.md:301-303 exclude slot writes and claim bookkeeping; job and off-owner points surround a unit of dispatched work, never an inner cell/token. |
| N52 | PASS | before build | spec.md:354-369 and brief.md:304-305 give the pool adapter to the edge, generic measuring type everywhere, accepted Arc port per set (decision 7). |
| N53 | PASS | at build | brief.md:85-87,237-245; no engine tool or clock dependency. dhat is confined to the test feature; edge picks I. Recorded static clean. |
| N54 | N/A | before build | Real G1, symbol, image-link and silent-stderr gates pending. spec.md:337-342, brief.md:288,548-550 and gate-nocopy.md G4-G6 set obligations; no binary supplied. |
| N55 | FAIL | before build | brief.md:314-316 names just Job although fit.rs:200 opens OffOwnerJob per eligible job (#7). |
| N56 | FAIL | before build | brief.md:284-319 contains the required headings and static passed; its actual I11/I12 output procedure cannot finish with valid separate build/run records (#5). |
| N57 | PASS | before build | sheet.md:498 and brief.md:317 name measure, in agreement with api.txt:68. Recorded graph and static checks clean. |
| N58 | PASS | before build | api.txt:24-85 has only the generic Instruments design; api.txt:92-101 explicitly withdraws the old tool types. Recorded static clean. |
| N59 | FAIL | at build | brief.md:526-527 reads one run-only directory with a checker requiring separate build measures. No successful combined verification can result as written (#5). |
