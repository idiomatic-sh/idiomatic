# QA: domain/table

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 18 blocking findings. Full review with every finding:
`build/codex/review3/table.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.2`.

Counts: 72 PASS, 14 FAIL, 30 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (8): A4, I2, I3, I4, K4, N22, N23, N51
- Failing lines checked at the build (6): A2, N6, N11, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | domain/table/api.txt:41,71,259,307 delimit exactly the specified sections. |
| A2 | FAIL | at build | tm-entries.md:84 names the two concepts correctly. Three methods lack their required contract cases (finding 10, domain/table/moves.tsv:38). |
| A3 | PASS | before build | domain/table/spec.md:59 identifies independent consumers. outbound/store/api.txt:109 and application/execute/api.txt:225 show implementations on opposite sides of the shared contract. |
| A4 | FAIL | before build | All associated types are public and the recorded adapters compile, but the moved fill implementer cannot request and acquire the one valid snapshot through domain/table/api.txt:84,128 (1,12). |
| A5 | PASS | before build | domain/table/api.txt:307–351 gives replacement or privacy reasons for removed surfaces; layout is unreachable in tests.tsv:40. |
| A6 | N/A | at build | domain/table/api.txt:259–270 has no production adapter factory. StoreFactory::worker is a port method. |
| A7 | PASS | before build | domain/table/brief.md:544–546 compares the fixtures-enabled export. Manual InlineKey impls are tagged at api.txt:159–162. Actual export awaits the build. |
| B1 | PASS | before build | domain/table/api.txt:113,116,188–194 use borrowed matches and named outcomes. Recorded check-plain clean. |
| B2 | PASS | before build | domain/table/api.txt:44–59,202–222 has opaque scalars with the paired conversions and const constructors checked at checks/check-plain.py:135–159. Recorded check clean. |
| B3 | PASS | before build | domain/table/api.txt:228–257 re-exports the single definitions; outbound/store/api.txt:119 reuses them. Recorded check-types clean. |
| B4 | PASS | before build | domain/table/api.txt:175–206,223–227 lists public variants and fields; owned representations are expressly private (spec.md:279,350,360). Recorded all-targets compile. |
| B5 | PASS | before build | domain/table/api.txt:73–78,103–130 exposes logical ordinals, counts and owned transfers; storage layout stays private, including the implementation of cells(), a charge. |
| C1 | PASS | before build | domain/table/spec.md:686 and brief.md:28–30 place the factory in the two environments and open each worker once. |
| C2 | PASS | before build | checks/check-di.py ran clean. domain/table/api.txt:138–141 is the designated store factory itself (checks/check-di.py:15). |
| C3 | PASS | before build | domain/table/api.txt:79–102 operates on the named shape, handles, mapping or call-local visitor; pack borrows its mapper only for the call (fit.rs:634–638). |
| C4 | N/A | before build | domain/table/spec.md:267–269 declares two contract concepts with no service holding dependencies. |
| C5 | PASS | at build | domain/table/api.txt:132,265 identifies the per-column fill exception. All other hot traits use generic/associated types; tm-entries.md:393. |
| C6 | PASS | at build | domain/table/brief.md:28–30 places Stores composition at the edge; domain/table/api.txt:268 gates the concrete fixture. |
| C7 | PASS | before build | domain/table/tests.tsv:18,39,41 uses one CountingStore in caller tests and the same contract suite on the store. PATTERN.md:282 permits a supplied fixture. |
| D1 | PASS | before build | tm-entries.md:83–84 binds the exact domain package and both contract directories. |
| D2 | PASS | before build | checks/check-files.py ran clean on moves and sheet destinations. domain/table/brief.md:97–130 shows the primitive and module roles. |
| D3 | PASS | before build | tm-entries.md:84 explicitly defines contract-only concepts; implementations are in outbound/store, pure values in domain/table/brief.md:100–118. |
| D4 | PASS | at build | domain/table/brief.md:93–166 splits by concept and primitive; length and naming on implementation are gated at :559. |
| D5 | PASS | before build | domain/table/brief.md:341 and spec.md:59 agree on no Ryo imports. Recorded graph check clean. |
| E1 | PASS | before build | tm-entries.md:945 marks V10, V55 and V60 FIXED. |
| E2 | PASS | before build | tm-entries.md:83–84 gives crate-table and domain-table the new path. |
| E3 | PASS | before build | tm-entries.md:293,296 re-points layer order and the trait-method rule to the new tree. |
| E4 | PASS | before build | tm-entries.md:393,480–481 supplies static interfaces, hot cell scope and fixture-feature globs; no service environment in this crate. |
| F1 | PASS | before build | domain/table/brief.md:350–361 maps gains 18,22,23,25,30,32,37,39,42,43,54 and shape sharing to public items; D7 index line at :596–599. Mechanism defects are listed separately. |
| F2 | PASS | at build | domain/table/api.txt:74,95,105,113,117 and :128–132 specify borrowed/Copy readers and cursors, in-place postings and per-column transfer. |
| F3 | PASS | before build | domain/table/tests.tsv:13–18,24,34 lists allocation, crossing and translated-read tests. Findings 7–8 concern their specific N22/N23 assertions. |
| F4 | PASS | at build | domain/table/brief.md:61–71,596–599 specifies the same-window medians and NF, G1, the dagster-only valid C result, no-copy counts and D7’s fastapi control target (upgrades.md:473–477). |
| G1 | PASS | before build | benchmarks/sheet.md:5 uses no direct table type. domain/table/brief.md:387–394 preserves the SDK/image route and both crate/adapter benches. |
| G2 | N/A | before build | domain/table/brief.md:332 assigns this crate no stderr key or tracing event. |
| H1 | PASS | before build | domain/table/spec.md:12–18 owns the logical table contract. |
| H2 | PASS | before build | domain/table/sheet.md:865–868 separates storage and kernel internals. upgrades.md:466–469 leaves the index body in table and counts calls at integration. Future cross-crate lever L39 is explicitly deferred (levers.md:210). |
| I1 | PASS | before build | Recorded check-workorders clean. domain/table/brief.md:541–549,569–589 specifies commands; S1 is a measurement, not an owner design choice. |
| I2 | FAIL | before build | All 38 source-backed rows resolve, but moves.tsv:48,50,57 omits a required destination and breaks the licence link at its destination (5,14). |
| I3 | FAIL | before build | Old fixtures accounted for at domain/table/tests.tsv:3–11,41, but three new port methods and the answer-place read lack adapter assertions (10,11). |
| I4 | FAIL | before build | domain/table/brief.md:586–589 checks the wrong input for P39/P40 (6). |
| I5 | PASS | before build | Recorded 32-package cold compile, all targets and features, 0 errors and warnings; the public declarations type-check together. See A4 for behavioral fit and finding 4 for the separate move recipe. |
| J1 | PASS | before build | Recorded check-quotes clean; e.g. domain/table/sheet.md:164–175 gives source signatures and revisions. |
| J2 | PASS | before build | Recorded check-ledger clean; domain/table/api.txt:317–351 assigns the old row/table/layout/index surfaces their fates. |
| J3 | PASS | before build | domain/table/spec.md:12–18 explains the logical contract, store ownership and shared key/index types matching api.txt:11–26. |
| K1 | PASS | before build | dataflow.dot:370–388,516,763–764,823,1037–1045 shows both concepts, their handles, the private mapper and the implementations/supertrait. No production factory here. |
| K2 | PASS | before build | Frozen dataflow check clean, including the project mapper attributed at application/project/api.txt:57 and dataflow.dot:516. |
| K3 | PASS | before build | Recorded composition package compiled with warnings denied. domain/table/api.txt:138–140 and dataflow.dot:823 connect its worker factory. |
| K4 | FAIL | before build | Recorded fit target type-checks. The count-to-ordinal probes at domain/table/fit.rs:179,350,389 truncate a representable row (9); :516 does not exercise first-bind gating (1). |
| L1 | PASS | at build | Recorded leaks clean. domain/table/api.txt:195–201 lists generic cell kinds only. |
| L2 | PASS | before build | domain/table/api.txt:103–130 speaks in logical reads, writes and matches; recorded leaks clean. |
| L3 | PASS | before build | domain/table/api.txt:171–174,227 takes supplied column names and kinds; contains no engine-owned relation name. |
| L4 | PASS | before build | domain/table/brief.md:47–49 permits no Ryo or benchmark dependency; recorded leaks and graph clean. |
| M1 | PASS | before build | domain/table/api.txt:171–174,227 accepts new supplied shapes. The existing kind vocabulary can describe new semantic relations (PATTERN.md:422). |
| M2 | PASS | before build | domain/table/api.txt:128–130 accepts a fill from any provider and has no parser requirement. |
| M3 | PASS | before build | domain/table/api.txt:78,88–99 transports blocks and joins ordered providers across files. |
| M4 | PASS | before build | domain/table/api.txt:79–92 has no traversal phase prerequisite for prepared, packed or population input. |
| M5 | PASS | before build | domain/table/spec.md:139–155 preserves schema ordinals and retained typed payloads; only explicitly unneeded columns are masked, per M3. |
| N1 | PASS | at build | domain/table/brief.md:473. P1-wall on the isolated value bench; shared same-window wall bar. |
| N2 | PASS | at build | domain/table/brief.md:474. P2-cpu on the isolated value bench; shared CPU bars. |
| N3 | N/A | before build | domain/table/brief.md:475. No phase clock owner. |
| N4 | N/A | at build | domain/table/brief.md:476. No start-up owner. |
| N5 | N/A | at build | domain/table/brief.md:477. No cache/warm/edit owner. |
| N6 | FAIL | at build | domain/table/brief.md:478. Only the value bench is profiled by domain/table/brief.md:586, and checks/profiling.py:359 accepts numeric zero for samples. The required nonzero lint-image sample is untested (6). |
| N7 | N/A | at build | domain/table/brief.md:479. No local off-CPU point. |
| N8 | N/A | at build | domain/table/brief.md:480. No local call-time point. |
| N9 | N/A | at build | domain/table/brief.md:481. No local latency point. |
| N10 | N/A | at build | domain/table/brief.md:482. Factory contract declares a worker store; the scheduler runs workers. |
| N11 | FAIL | at build | domain/table/brief.md:483. P12 must come from the zero-file run (profiling.md:275); domain/table/brief.md:586 selects only crate:ryo_table (6). |
| N12 | PASS | before build | domain/table/brief.md:484. G1 and PRICE_BY_CRATE=1 across five workloads at domain/table/brief.md:579–581. |
| N13 | PASS | at build | domain/table/brief.md:485. P14-inclusive is externally attributed; no local calls point. |
| N14 | PASS | at build | domain/table/brief.md:486. P15-cache-misses from the external cache simulator. |
| N15 | PASS | at build | domain/table/brief.md:487. P16-branch-misses from the external branch simulator. |
| N16 | PASS | at build | domain/table/brief.md:488. Cycles and IPC or explicit unsupported (profiling.md:391). |
| N17 | PASS | at build | domain/table/brief.md:489. P18 peak RSS and informational image RSS, profiling.md:206. |
| N18 | PASS | at build | domain/table/brief.md:490. P19 peak heap plus run G2, domain/table/brief.md:67–68. |
| N19 | PASS | at build | domain/table/brief.md:491. P20 heap-at-peak attributed by source, profiling.md:405. |
| N20 | PASS | at build | domain/table/brief.md:492. P21 allocator entries; domain/table/brief.md:583–584 adds G3. |
| N21 | PASS | at build | domain/table/brief.md:493. P22 allocated bytes from external attribution, profiling.md:405. |
| N22 | FAIL | before build | domain/table/brief.md:494. domain/table/tests.tsv:9,16 lacks N and 4N comparison (7). |
| N23 | FAIL | before build | domain/table/brief.md:495. domain/table/tests.tsv:13,17 omits the zero-owned-read assertion (8). |
| N24 | N/A | before build | domain/table/brief.md:496. Execute owns retained answer bytes; table carries the interface (domain/table/brief.md:69). |
| N25 | PASS | at build | domain/table/brief.md:497. P26 minor and major faults from the external bench profile, profiling.md:406. |
| N26 | PASS | at build | domain/table/brief.md:498. P27 voluntary and involuntary context switches, profiling.md:290. |
| N27 | PASS | at build | domain/table/brief.md:499. P28 CPU migrations, profiling.md:291. |
| N28 | PASS | at build | domain/table/brief.md:500. P29 requires zero domain syscalls; checks/profiling.py:362–363. |
| N29 | PASS | at build | domain/table/brief.md:501. P30 requires zero domain file bytes; checks/profiling.py:362–363. |
| N30 | N/A | at build | domain/table/brief.md:502. No kept-record store. |
| N31 | N/A | before build | domain/table/brief.md:503. No session counter producer. |
| N32 | N/A | before build | domain/table/brief.md:504. No node-run counter producer. |
| N33 | N/A | at build | domain/table/brief.md:505. Store/execute own row-producing points, table has none. |
| N34 | N/A | at build | domain/table/brief.md:506. Callers count outcomes; table returns typed errors. |
| N35 | PASS | before build | domain/table/brief.md:507. Nine public-value benches at N and 4N with all three growth measures (domain/table/moves.tsv:40). |
| N36 | PASS | before build | domain/table/brief.md:508. Value benches local and port methods on actual Stores at outbound/store/brief.md:402–403. |
| N37 | N/A | before build | domain/table/brief.md:509. No rule compiler or rule cases. |
| N38 | FAIL | at build | domain/table/brief.md:510. P39 linked-image build result absent from the input to the only local gate (6). |
| N39 | FAIL | at build | domain/table/brief.md:511. P40 compile-time build result absent from the input to the only local gate (6). |
| N40 | N/A | at build | domain/table/brief.md:512. No table clock point. |
| N41 | N/A | at build | domain/table/brief.md:512. No table allocation point. |
| N42 | N/A | at build | domain/table/brief.md:512. No table counts point to enter or stop. |
| N43 | N/A | at build | domain/table/brief.md:512. No local trace span. |
| N44 | N/A | at build | domain/table/brief.md:512. No local instructions point. |
| N45 | N/A | at build | domain/table/brief.md:512. No local sample marker. |
| N46 | N/A | at build | domain/table/brief.md:512. No local heap-snapshot point. |
| N47 | N/A | at build | domain/table/brief.md:512. No local hardware point. |
| N48 | N/A | at build | domain/table/brief.md:513. No run clock or counter read here. |
| N49 | N/A | at build | domain/table/brief.md:514. No production service constructor. |
| N50 | N/A | before build | domain/table/brief.md:515. No local typed point to declare. |
| N51 | FAIL | before build | domain/table/brief.md:516. domain/table/brief.md:317–328 omits AnswerWrite::answer per kept row and CarryNumbers::word/file while packing typed cells (18). |
| N52 | PASS | before build | domain/table/brief.md:517. StoreFactory, supplied at composition, swaps the store; domain/table/spec.md:686–701 assigns the private per-element parts. |
| N53 | PASS | at build | domain/table/brief.md:518. Only test binary counts dhat allocations; no engine tool or clock, domain/table/moves.tsv:36,42. |
| N54 | PASS | before build | domain/table/brief.md:519. No production timing; G1/G4 in domain/table/brief.md:61–63 and global image symbol gates in gate-nocopy.md. |
| N55 | N/A | before build | domain/table/brief.md:520. No per-step instrumentation point. |
| N56 | PASS | before build | domain/table/brief.md:521. Profile block at domain/table/brief.md:312–343 and static freeze clean; execution defect at I4. |
| N57 | N/A | before build | domain/table/brief.md:522. No Instruments dependency in domain/table/spec.md:59. |
| N58 | PASS | before build | domain/table/brief.md:523. No retired profiling surface on domain/table/api.txt:41–305; frozen profiling static clean. |
| N59 | FAIL | at build | domain/table/brief.md:524. Run-only outputs cannot satisfy the matrix; no per-crate check joining the separate evidence (6). |
