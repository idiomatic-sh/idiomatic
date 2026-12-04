# QA: domain/operators

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 15 blocking findings. Full review with every finding:
`build/codex/review3/operators.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.6`.

Counts: 72 PASS, 35 FAIL, 9 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (11): A4, A7, F1, I4, I5, K1, K4, N22, N36, N54, N55
- Failing lines checked at the build (24): A2, F2, F4, N6, N7, N8, N9, N11, N13, N16, N20, N21, N33, N38, N39, N40,
  N41, N42, N43, N44, N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:31,677,800,905 delimit exactly the four required parts. |
| A2 | FAIL | at build | spec.md:85 and fit.rs:532; restricted as-of has no operator contract case (7). |
| A3 | PASS | before build | api.txt:720,763,772 locates PlanInputs, Resources and the renderer handle with their consumer; spec.md:30 identifies implementers. |
| A4 | FAIL | before build | api.txt:644,725,778; the implementation lacks a mutable resource lend (1). |
| A5 | PASS | before build | api.txt:905 onward records the private and retired items; :992 explains store visibility. Recorded stub compile clean. |
| A6 | PASS | at build | api.txt:804–886 has one constructor per service; with configures a swap. checks/dataflow_paths.py:327–331,498 shows edge wiring; compile-time compositions recorded clean. |
| A7 | FAIL | before build | api.txt:248,404,429,563,894–903; real Arc derives and explicit derived service impls contradict the exact listing convention (6). |
| B1 | PASS | before build | api.txt:141–144,754–761 replace absence/refusal with named cases; recorded check-plain clean. |
| B2 | PASS | before build | api.txt:72–75,787–794 use opaque scalars and approved paired conversions; recorded check-plain clean, including fields. |
| B3 | PASS | before build | api.txt:125–131 defines StepCount here; :749 defines TextCarriage. Recorded check-types clean. |
| B4 | PASS | before build | api.txt:215–251,297,563 gives public variants and fields; private representation intentionally opaque at :248. Real trait bounds separately fail A7. |
| B5 | PASS | before build | api.txt:139–151,723–725 expose store handles/readers. Declared relation schemas and typed argument columns describe query semantics, with no raw store column vector in these signatures. |
| C1 | PASS | before build | api.txt:804,810,865,886 wires kernel set, stops, comparisons and kit at construction; :148 obtains storage through the supplied factory. |
| C2 | PASS | before build | api.txt:117,725 and :992 hide the worker store behind FileBuffers. check-di.py returned no findings. |
| C3 | PASS | before build | api.txt:34,117,725 acts on the program/node/file and reborrows the dictionary within a call. Missing mutability on a different call is finding 1. |
| C4 | PASS | before build | api.txt:810,865 shows generic dependencies, at most three, with kit and local-domain collaborators. |
| C5 | PASS | at build | api.txt:14,117,628 uses generic Run/Prepare/kernel methods; compile-time holder types at application/execute/api.txt:263. The allowed TableFill sink is separate. |
| C6 | PASS | at build | application/execute/api.txt:263, application/project/api.txt:113 hold Run as a bound; the composition at checks/dataflow_paths.py:327–331 names service types. |
| C7 | PASS | before build | tests.tsv:247–248 drives a swapped kernel and fake Proceed stop; :177–178 give port fixture cases. |
| D1 | PASS | before build | spec.md:20–31 and tm-entries.md:116–119 put the evaluation concepts in the domain namespace. |
| D2 | PASS | before build | moves.tsv:3–8; check-files.py returned no findings for the destination inventory and module layout. |
| D3 | PASS | before build | api.txt:7–11 and spec.md:776–785 separate interfaces, services and private items; the old ledger I/O is dropped. |
| D4 | PASS | at build | brief.md:658,787 requires the length and naming checks on the built crate; moves.tsv:14 shows the individual item-test destination. Implementation gate outstanding. |
| D5 | PASS | before build | sheet.md:1104 = brief.md:547 (table, tree, symbols, measure). Recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md:949 marks the operators violation row FIXED. |
| E2 | PASS | before build | tm-entries.md:116–119 places the crate and domain spec at the new path. |
| E3 | PASS | before build | tm-entries.md:266,300,310 repoints item-fixtures, operator-meaning-once and old-crate entries. |
| E4 | PASS | before build | tm-entries.md:393,415,480–481 drafts static dispatch, environment placement, no cell copies and fixture features with globs. |
| F1 | FAIL | before build | spec.md:686–689 names the gains but api.txt:621–635 cannot carry all the shared matcher-free kernel work (5). |
| F2 | FAIL | at build | brief.md:584 and fit.rs:382–384 hold distinct store cells in an operator vector (2). |
| F3 | PASS | before build | tests.tsv:175,179 require crossings and allocation checks on the kernel path; :250 covers the keyed example. |
| F4 | FAIL | at build | brief.md:63–71, spec.md:687–689, gate-outcome.md:618–627. Assigned effects are not all stated in the work order (4). |
| G1 | PASS | before build | moves.tsv:26–28 restores main's kernel and graph benches; benchmarks/sheet.md:73,449 keeps their workloads. main kernels/bench.rs:203–210 times execution/release. Prepare, Run and buffer release are listed; actual bench build pending. |
| G2 | PASS | before build | api.txt:125–131 supplies run/made counts to execute; brief.md:669 and mechanisms.md:184 assign per-step ledger measurements to kernel points. Live process output pending. |
| H1 | PASS | before build | spec.md:12 says “Operators owns operator evaluation”; :13 names the callers responsible for publishing and assembly. |
| H2 | PASS | before build | levers.md:183–187,194 locates select, antijoin, keyed reads, release, comparisons and stops behind the local driver and the existing table/store boundary. The proposed implementation of the key-copy lever fails F2. |
| I1 | PASS | before build | brief.md:759–795 gives builder/integrator commands; recorded check-workorders clean. Their effectiveness is I4. |
| I2 | PASS | before build | moves.tsv:3–881; 839 sourced rows verified at their revisions, including each component of multi-range rows; recorded coverage clean. |
| I3 | PASS | before build | tests.tsv:3–267 records 54 carried, 166 restated, 44 new, one dropped, with PlanInputs and Resources/renderer adapter cases at :177–178; recorded tests-coverage clean. New use-case case gap at A2. |
| I4 | FAIL | before build | brief.md:803–809 silently accepts deletion of carried/restated cases from the implementation (9); I11 and the profile commands also undercheck their stated success (11–13). |
| I5 | FAIL | before build | Recorded all-target/all-feature stub compile passed; api.txt:644,778 and :248,563 cannot implement the required real stop and real wrappers as listed (1,6). |
| J1 | PASS | before build | sheet.md:41–44 identifies the revisions of the quoted signatures; recorded check-quotes clean. |
| J2 | PASS | before build | api.txt:1066–1093 records retirements/replacements of matching, row and execution traits. Recorded check-ledger clean. |
| J3 | PASS | before build | spec.md:12–30 and sheet.md:6–17 summarize the six concepts, typed inputs and division of ownership consistent with api.txt:7–17. The detailed recipe split is wrong in both (5). |
| K1 | FAIL | before build | dataflow.dot:808,1252 omits the runtime dispatch call to Kernels from Swapped (8). |
| K2 | PASS | before build | Recorded dataflow.py clean; checks/dataflow_paths.py:131,142 traces the worker buffer and run entry. |
| K3 | PASS | before build | Recorded cold composition probe clean. checks/dataflow_paths.py:327–331 wires the generic types; it does not execute Stops::stopped. |
| K4 | FAIL | before build | fit.rs:366 takes mutable Resources outside the disputed stop, so a compiler-provable implementation defect escaped the probe (1). Some doc comments also omit their source mirror (18). |
| L1 | PASS | at build | api.txt:738–753 deals in provider field/kind codes and policies; recorded leaks check clean. |
| L2 | PASS | before build | api.txt:214–265 names general relational/text/graph operations; recorded leaks check clean. |
| L3 | PASS | before build | api.txt:692–696,738–753 obtains relation numbers and provider vocabularies from the binding, including file-varying fields. |
| L4 | PASS | before build | sheet.md:1104 and brief.md:547 carry no rule-pack dependency. Recorded leaks and check-graph clean. |
| M1 | PASS | before build | api.txt:47,62,723 accepts new numbered relation inputs and shapes without adding an operator type. |
| M2 | PASS | before build | api.txt:725 accepts filled data from the implementer; :731–733 also admits host and supplied tables. |
| M3 | PASS | before build | api.txt:52,715,729–733 exposes cross-file scope, admitted subjects, frontier and observation populations. |
| M4 | PASS | before build | api.txt:34,117 and :713–717 separate prepare, supplied context and per-file execution; a prior semantic pass can feed those inputs. |
| M5 | PASS | before build | api.txt:59–62,105–108 and :740–744 preserve subject columns, typed shape/demand and live field identities. The operator refusal gap is finding 3. |
| N1 | PASS | at build | brief.md:692; wall time (P1). PROFILE DONE WHEN: `benchmark-collector profile` then `profiling.py outputs` prints nothing; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N2 | PASS | at build | brief.md:693; CPU time (P2). same commands; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N3 | N/A | before build | brief.md:694; produces no phase clock. |
| N4 | N/A | at build | brief.md:695; owns no start-up. |
| N5 | N/A | at build | brief.md:696; owns no warm-cache or edit cell. |
| N6 | FAIL | at build | brief.md:697; CPU samples (P6). the required non-zero run sample is not enforced (11). |
| N7 | FAIL | at build | brief.md:698; off-CPU per point. the required per-point tool row can be absent (12). |
| N8 | FAIL | at build | brief.md:699; call time per point. the required per-point tool row can be absent (12). |
| N9 | FAIL | at build | brief.md:700; latency distribution per point. the required per-point tool row can be absent (12). |
| N10 | N/A | at build | brief.md:701; does not run the worker pool. |
| N11 | FAIL | at build | brief.md:702; start-up by crate (P12). zero-file startup profile is missing from the evidence recipe (11). |
| N12 | PASS | before build | brief.md:703; instructions (P13) within +0.2% (G1); `PRICE_BY_CRATE=1` carried — section 5 I9; brief.md:819–822 supplies PRICE_BY_CRATE and the G1 threshold. Actual cost pending. |
| N13 | FAIL | at build | brief.md:704; inclusive instructions (P14); counts rows carry `calls`. the required per-point tool row can be absent (12). |
| N14 | PASS | at build | brief.md:705; simulated cache misses (P15). `profiling.py outputs`; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N15 | PASS | at build | brief.md:706; branch mispredictions (P16). `profiling.py outputs`; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N16 | FAIL | at build | brief.md:707; hardware counters (P17), or `unsupported`. the required per-point tool row can be absent (12). |
| N17 | PASS | at build | brief.md:708; peak RSS (P18). `profiling.py outputs`; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N18 | PASS | at build | brief.md:709; peak heap (P19). `profiling.py outputs`; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N19 | PASS | at build | brief.md:710; heap at peak by crate (P20). `profiling.py outputs`; profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N20 | FAIL | at build | brief.md:711; allocator calls (P21), G3 +0.5%. the required per-point tool row can be absent (12). |
| N21 | FAIL | at build | brief.md:712; allocated bytes (P22). the required per-point tool row can be absent (12). |
| N22 | FAIL | before build | tests.tsv:179 omits the prescribed 4N count comparison; see finding 15. |
| N23 | PASS | before build | brief.md:714; cell crossings (P24) — `crossings_per_kernel_run` (`owned_cell` 0, reads in place); tests.tsv:175 names the owned_cell and in-place reader checks. |
| N24 | N/A | before build | brief.md:715; retained answers belong to execute. |
| N25 | PASS | at build | brief.md:716; page faults (P26). `profiling.py outputs` (bench); profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N26 | PASS | at build | brief.md:717; context switches (P27). `profiling.py outputs` (bench); profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N27 | PASS | at build | brief.md:718; CPU migrations (P28). `profiling.py outputs` (bench); profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N28 | PASS | at build | brief.md:719; system calls by crate, 0 for domain. `profiling.py outputs` (0); profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N29 | PASS | at build | brief.md:720; file bytes by crate, 0 for no I/O. `profiling.py outputs` (0); profiling.md:309–361 assigns the measure to ops. Integration output pending. |
| N30 | N/A | at build | brief.md:721; owns no persistent record store. |
| N31 | PASS | before build | brief.md:722; session counters — `RunCounts` fed to execute, printed with build 139's names; api.txt:125–131 supplies both counters. Process output pending. |
| N32 | N/A | before build | brief.md:723; execute/lint/SDK emit the event from RunCounts. |
| N33 | FAIL | at build | brief.md:724; rows in and out per point. the required per-point tool row can be absent (12). |
| N34 | PASS | at build | brief.md:725; outcomes per point — `StopsService` reports each `Empty` through `Instruments::outcome` at `operators.stop`; `StopAnswer`; spec.md:757 places the Empty outcome on the Stop point; total calls give the complementary count. |
| N35 | PASS | before build | brief.md:726; growth: N and 4N, three measures, Asymptote lock — BENCH line; `cargo bench ... --sample-count 3`; brief.md:527–529 specifies all three measurements; recorded profiling static clean, live lock measurement pending. |
| N36 | FAIL | before build | brief.md:727; micro-bench covers every public use case and service method; see finding 10. |
| N37 | N/A | before build | brief.md:728; rule compilation timings belong to ryoql/plan/programs. |
| N38 | FAIL | at build | brief.md:729; binary size by crate (P39); see finding 11. |
| N39 | FAIL | at build | brief.md:730; compile time by crate (P40); see finding 11. |
| N40 | FAIL | at build | brief.md:731; tool: clock; see finding 12. |
| N41 | FAIL | at build | brief.md:732; tool: allocations; see finding 12. |
| N42 | FAIL | at build | brief.md:733; tool: counts; `operators_enters_every_point`; see finding 12. |
| N43 | FAIL | at build | brief.md:734; tool: trace; see finding 12. |
| N44 | FAIL | at build | brief.md:735; tool: instructions; see finding 12. |
| N45 | FAIL | at build | brief.md:736; tool: samples; see finding 12. |
| N46 | FAIL | at build | brief.md:737; tool: heap; see finding 12. |
| N47 | FAIL | at build | brief.md:738; tool: hardware; see finding 12. |
| N48 | N/A | at build | brief.md:739; reads no run-counter clocks. |
| N49 | PASS | at build | brief.md:740; every crossed constructor takes the kit — the six `new` lines (api.txt FACTORIES) each `I: Instruments`; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N50 | PASS | before build | brief.md:741; typed points enum — `OperatorsPoint` (run/types.rs) and its `From` for `PointName`; no `PointName(` outside types.rs; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N51 | PASS | before build | brief.md:742; no point in a per-cell, per-row, per-element or per-token loop — the seven NOT MEASURED lines; points only where step 6 places them; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N52 | PASS | before build | brief.md:743; every part worth swapping injected — SWAPPABLE PARTS equals spec.md section 9 (kernels, stops, compare); see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N53 | PASS | at build | brief.md:744; only edges pick the tools — `grep -rn 'ryo_profile\; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N54 | FAIL | before build | brief.md:745; zero cost off; see finding 13. |
| N55 | FAIL | before build | brief.md:746; per-step point landing-gate line; see finding 14. |
| N56 | PASS | before build | brief.md:747; brief has its PROFILE item with every label and DONE WHEN — `python3 $SHEETS/checks/profiling.py static domain/operators` prints nothing; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N57 | PASS | before build | brief.md:748; a crate taking the kit names `measure` in IMPORTS and MAY IMPORT — sheet IMPORTS and step 6 MAY IMPORT name measure; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N58 | PASS | before build | brief.md:749; no withdrawn profiling design — no `Profile` ledger on the listing; `profiling.py static` silent; see api.txt:653–675, brief.md:488–556 and the recorded clean profiling static check. |
| N59 | FAIL | at build | brief.md:750; the crate appears in every per-crate measure; see finding 11. |
