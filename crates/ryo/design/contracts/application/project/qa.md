# QA: application/project

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 19 blocking findings. Full review with every finding:
`build/codex/review3/project.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.18`.

Counts: 55 PASS, 25 FAIL, 36 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (16): A4, C1, C7, G1, G2, I2, I3, I4, J3, K1, K4, M5, N22, N31, N36, N56
- Failing lines checked at the build (9): A2, C5, C6, N34, N38, N39, N42, N49, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:45,97,105,164 delimit the four sections in order. |
| A2 | FAIL | at build | api.txt:46–52 has three correctly named traits, but moves.tsv:8,12,31 and brief.md:380–381 provide adjacent contract cases for only one. Finding 8. |
| A3 | PASS | before build | api.txt:100,153,154,157 declares both consumed policies in project; execute declares its scan-facing interfaces at application/execute/api.txt:221,224. |
| A4 | FAIL | before build | api.txt:99–103 prevents a fresh spread backend from reading jobs or making successful answers. Finding 1 overrides the green stub. |
| A5 | PASS | before build | api.txt:164–195 marks the point type private and gives the reason, then lists withdrawn constructors and historical surfaces. Recorded stub visibility check. |
| A6 | PASS | at build | api.txt:106,115,118,156,160 gives each implementation one new; dataflow.dot:1468,1485–1487,1550 records edge composition. Runtime TM deferred. |
| A7 | PASS | before build | brief.md:810,824 specifies the exact public-api/listing-diff check and empty diff; the product diff remains a build check. |
| B1 | PASS | before build | api.txt:61–73 replaces optional inputs with named cases; recorded check-plain clean. |
| B2 | PASS | before build | api.txt:58–67,77–93 uses named places, paths, counts and cases; recorded check-plain clean. |
| B3 | PASS | before build | api.txt:82 re-exports execute's request position; program, relation, host and corpus vocabulary are imported at :59–67. Recorded check-types clean. |
| B4 | PASS | before build | api.txt:58–73,77–95 lists public fields and enum cases. Encapsulated service/state types have private representation; recorded stubs compiled. Their construction defect for the port is A4. |
| B5 | PASS | before build | api.txt:47,49,52,101 expresses the operations in terms of populations, handovers, jobs and answers. RowKeeping is publication policy at :58, not a column layout. |
| C1 | FAIL | before build | api.txt:115 has no catalog for layout_relations at fit.rs:723. The observer and corpus in api.txt:67 are scoped to this request/root and can legitimately vary. Finding 2. |
| C2 | PASS | before build | api.txt:47–52 passes handovers and packed populations, not the mutable worker store. check-di.py ran with no output. |
| C3 | PASS | before build | api.txt:47,49,52,101,158 scopes ordinary method arguments to the selected programs/project, the shard, the run, the job or the rule. |
| C4 | PASS | before build | api.txt:106–116,152–156 uses one CrossFileEnv for the composed run; population and spread use the smaller constructor form. The allowed erased language/scheduler seams are documented at sheet.md:960. Missing collaborator in C1. |
| C5 | FAIL | at build | sheet.md:961 says “once per entry looked up” for the erased observer; fit.rs:531–534 loops within one visit. Finding 16. |
| C6 | FAIL | at build | api.txt:144–145 explicitly constructs a concrete relations service in project; the owning crate exports the service, which does not satisfy the edge-only composition rule. Finding 2. |
| C7 | FAIL | before build | tests.tsv:90,92 specifies real and recording spread, but an independent successful fake cannot make JobAnswers with api.txt:103. Finding 1. |
| D1 | PASS | before build | tm-entries.md:162–167 assigns crate-cross_file and nu-hex-cross_file; sheet.md:677 places the application crate's roles accordingly. |
| D2 | PASS | before build | moves.tsv:3–8,66–81 uses modules and primitive roles; check-files.py ran with no output. |
| D3 | PASS | before build | moves.tsv:32–35,63–81 and sheet.md:738 place each private concept behind its interface and service; inbound entry behavior uses the nu-hex use_case role. |
| D4 | PASS | at build | sheet.md:738 gives file budgets within 400; brief.md:707,873 assigns the built-file length/name check to TM. |
| D5 | PASS | before build | brief.md:605 lists the 12 allowed dependencies; recorded check-graph clean; spec.md:606 explicitly accepts the execute import. |
| E1 | PASS | before build | tm-entries.md:955 lists this crate's V2, V16, V32, V43 and V78 as FIXED. |
| E2 | PASS | before build | tm-entries.md:165–166 names both entries and the new application package path. |
| E3 | PASS | before build | tm-entries.md:310,694 replaces the execution/core rules and renames the project entry. |
| E4 | PASS | before build | tm-entries.md:480–481,575–580,597–607 documents globs, intent and cases for static interfaces, fixture features, env placement and cell copies. |
| F1 | PASS | before build | perf-gains.tsv:5,8,24 assigns the environment, last-reader and shared population gains; spec.md:519–521 connects them to FileProject, handover and population. The separate stale row-1 field name is note 18. |
| F2 | PASS | at build | api.txt:125–130 specifies lazy whole tables and keyed packed pieces; fit.rs:761–768 reads each piece in place. No external cell list or per-cell dynamic table dispatch in this contract. |
| F3 | PASS | before build | tests.tsv:76–80 names allocation, crossing, and peak-live tests including zero owned cells and one renumber per block. Exact N22 sizes are a separate failure. |
| F4 | PASS | at build | brief.md:126–137 gives G1 +0.2%, named workloads/cells, “none of its own”, same-window nf139 and three-pass medians; gate-outcome.md:604 assigns the retained replay improvement to cache/lint. |
| G1 | FAIL | before build | benchmarks/sheet.md:389,638 tracks SDK/image consumers. The crate's own required external performance target cannot exercise spread as specified at brief.md:590,882. Findings 1 and 12. |
| G2 | FAIL | before build | brief.md:138 preserves the project clock's owner, registration and off-owner shares, matching benchmarks/sheet.md:389. spec.md:489 changes the visit_projects count that reaches stderr. Finding 21. |
| H1 | PASS | before build | spec.md:12–16 owns the cross-file phase of a lint call. |
| H2 | PASS | before build | levers.md:181–182,249 puts ready waves and the threshold in project; spec.md:108–115 and api.txt:156 keep scheduling there. Store piece indexing remains its owner's lever. |
| I1 | PASS | before build | brief.md:803–888 defines concrete builder/integrator commands; frozen check-workorders clean. Command correctness is I4. |
| I2 | FAIL | before build | moves.tsv:45,59 cites existing but unrelated bodies in place of the required work; recorded coverage verifies ranges, not their meaning. Finding 7. |
| I3 | FAIL | before build | tests.tsv:3–95 identifies 93 rows; all 44 distinct pinned test blobs resolve. execute suites are at :83–84. Missing local conformance suites at moves.tsv:8,12 and a spread contract file promised only in brief.md:381. Finding 8. |
| I4 | FAIL | before build | brief.md:882 omits the fixtures feature its external benchmark requires at :153,590. Finding 12. |
| I5 | PASS | before build | Recorded 32-package all-target/all-feature stub workspace including these signatures compiled with 0 errors and 0 warnings (brief.md:725). Real implementations fail FIT. |
| J1 | PASS | before build | Recorded check-quotes clean for the source-signature inventory at sheet.md:52 onward; this checks quoted signatures, not move assignment. |
| J2 | PASS | before build | Recorded check-ledger clean; api.txt:202 onward explains the retired interfaces and spec.md:600–623 records the decisions. |
| J3 | FAIL | before build | spec.md:15 promises evaluation against each request’s host bindings; api.txt:58–60 carries the host providers but omits the binding-to-supplier/table mapping. Finding 3. |
| K1 | FAIL | before build | dataflow.dot:111–130,903–912,1152–1157,1305–1310 has the named nodes, impls and most collaborators, but :1227 gives receive a Tables call and the layout catalog dependency is missing. Finding 13. |
| K2 | PASS | before build | Recorded dataflow.py clean; brief.md:730 names this scripted check. The hand audit of actual calls is K1. |
| K3 | PASS | before build | Recorded composition probe type-checks with warnings denied. The constructors in checks/dataflow_paths.py:403–411 bind real type signatures to stub bodies. |
| K4 | FAIL | before build | fit.rs:96,571,606,657,723 introduces data absent from the actual entry point and :451 releases buffers before publication. Findings 2–5,15,17. Recorded compilation succeeds. |
| L1 | PASS | at build | Recorded leaks clean; api.txt:59–67 and spec.md:487–491 use generic readers, notes and observers without a language-specific kind or name. |
| L2 | PASS | before build | Recorded leaks clean; api.txt:58–60 and spec.md:472–485 handle rule positions and general inventory/coverage operations without a linter-dependent case. |
| L3 | PASS | before build | fit.rs:726–730 resolves base names against relation vocabulary; spec.md:472 refers to the existing inventory concept as X/check_session/replay/closed_workers.rs:25 does. No new hard-coded language-provided relation; recorded leaks clean. |
| L4 | PASS | before build | brief.md:49–53,605 has no rule-pack or benchmark dependency. Recorded leaks and graph checks clean. |
| M1 | PASS | before build | api.txt:47 uses selected rules and a language port; domain/programs/api.txt:72–73 and domain/relations/api.txt:53,55 allow catalog evolution without changing the call shape. |
| M2 | PASS | before build | api.txt:67 lends a project observer and separate inventory; outbound/language/api.txt:137,782 supports arbitrary project engines. No parser parameter required. |
| M3 | PASS | before build | api.txt:52,60,85 provides whole-project evaluation after all file visits. |
| M4 | PASS | before build | spec.md:74–84,233 puts the retained layout before scan and application/execute/api.txt:222 supplies it to the visit. |
| M5 | FAIL | before build | fit.rs:548–550 drops the Unsupported/no-rows distinction and admits a mismatched successful receipt. Finding 5. |
| N1 | N/A | at build | Gate. P1 wall and wall1/wall10 require a paired run. brief.md:741, profiling.md:322. |
| N2 | N/A | at build | Gate. P2 CPU and cpu1/cpu10 require a paired run. brief.md:742, profiling.md:323. |
| N3 | PASS | before build | brief.md:138 assigns project to owner finish, registration and off-owner jobs. spec.md:579,587 names both measurement points; benchmarks/sheet.md:389 sums the two CPU figures. |
| N4 | N/A | at build | Scope. Project owns no process startup; brief.md:744. |
| N5 | N/A | at build | Scope. Cache/lint/SDK/images own warm/edit; brief.md:136,745 still imposes the integration bar. |
| N6 | N/A | at build | Gate. Nonzero P6 samples require the lint-path workload profile, brief.md:746. |
| N7 | N/A | at build | Gate. An actual clock row is needed for off_cpu_ns, brief.md:747, profiling.md:442. |
| N8 | N/A | at build | Gate. Per-point calls, CPU, self CPU and wall fields require metered clocks, brief.md:748. |
| N9 | N/A | at build | Gate. Percentiles and maximum require clock rows from the run, brief.md:749. |
| N10 | N/A | at build | Scope. Scheduler owns worker exit/utilisation, brief.md:750; spread receives SchedulerPort. |
| N11 | N/A | at build | Scope. No project startup work in the zero-file row, brief.md:751, profiling.md:332. |
| N12 | PASS | before build | brief.md:126,857,879 specifies the five-workload exclusive Ir bar and PRICE_BY_CRATE=1. Static check recorded clean; actual Ir deferred. |
| N13 | N/A | at build | Gate. Inclusive Ir and counts.calls need sampled job output, brief.md:753. |
| N14 | N/A | at build | Gate. P15 cache-miss counters require the out-of-process simulator, brief.md:754. |
| N15 | N/A | at build | Gate. P16 branch-miss attribution requires the built library, brief.md:755. |
| N16 | N/A | at build | Gate. Hardware IPC/cycles or unsupported must come from the host, brief.md:756, checks/profiling.py:357. |
| N17 | N/A | at build | Gate. Peak RSS and informational rss1/rss10 are measured values, brief.md:757. |
| N18 | N/A | at build | Gate. Peak heap and heap1/heap10 require the three-pass windows, brief.md:129,758. |
| N19 | N/A | at build | Gate. The library's P20 contribution at peak requires live heap evidence, brief.md:759. |
| N20 | N/A | at build | Gate. Allocation rows and the G3 +0.5% bar need a built workload; brief.md:128,760. |
| N21 | N/A | at build | Gate. Attributed bytes and alloc_bytes in a metered row require actual allocations, brief.md:761. |
| N22 | FAIL | before build | tests.tsv:76,80 omits the required N-to-4N equal-count pair. Finding 9. |
| N23 | PASS | before build | tests.tsv:77 explicitly requires zero owned_cell, reads in place, pack and renumber counts. |
| N24 | N/A | before build | Scope. Execute owns retained answer bytes; this crate returns answers to lint and can retain validated populations, brief.md:764, api.txt:89–92. |
| N25 | N/A | at build | Gate. Minor/major faults need a bench observation, brief.md:765. |
| N26 | N/A | at build | Gate. Voluntary/involuntary context switches need a bench observation, brief.md:766. |
| N27 | N/A | at build | Gate. CPU migrations need a bench observation, brief.md:767. |
| N28 | N/A | at build | Gate. Application syscall attribution must be zero. checks/profiling.py:319,361; brief.md:768. |
| N29 | N/A | at build | Gate. Physical reads are behind corpus; I/O bytes must be zero for project. spec.md:603, brief.md:769. |
| N30 | N/A | at build | Scope. Cache owns stored records and their size, brief.md:770, spec.md:602. |
| N31 | FAIL | before build | spec.md:489 directs a different visit_projects count on the no-reader branch from X/check_session.rs:1403–1405. Finding 21. |
| N32 | N/A | before build | Scope. Project runs closed work but the node-run counter emitters are execute/lint/SDK, brief.md:772. |
| N33 | PASS | at build | spec.md:575–587 assigns output rows to the population, visit and publish points and input blocks to join. Actual rows_in/out and clock counts deferred. |
| N34 | FAIL | at build | brief.md:580–581 covers memo/repeat results but not the three budget results that affect rule execution, api.txt:158. Finding 10. |
| N35 | PASS | before build | brief.md:590–593 specifies N and 4N and the three growth values; profiling.md:407 requires paired reference comparisons. Static pass; locks deferred. |
| N36 | FAIL | before build | brief.md:590–593 omits the budget method and the external spread target lacks usable job construction. Findings 1, 10 and 12. |
| N37 | N/A | before build | Scope. No rule compiler here; Programs supplies the already lowered plan. domain/programs/api.txt:67, brief.md:777. |
| N38 | FAIL | at build | brief.md:778,888 points to the run-only directory for P39. benchmarks/verify.py:129 requires the separate build output. Finding 22. |
| N39 | FAIL | at build | brief.md:779,888 makes the same error for P40 compile times, benchmarks/verify.py:129. Finding 22. |
| N40 | N/A | at build | Gate. Clock tool rows and their absence with InstrumentsOff require both image compositions, brief.md:780, profiling.md:253–254. |
| N41 | N/A | at build | Gate. An allocation row per point requires metered execution, brief.md:781. |
| N42 | FAIL | at build | tests.tsv:89 names the balanced-point recording test, but brief.md:566–570 assigns visit and closed population points to the wrong invocation. Finding 14. |
| N43 | N/A | at build | Gate. A trace span per point requires an actual trace file, brief.md:783. |
| N44 | N/A | at build | Gate. Point-bounded instruction collection requires Callgrind on the metered image, brief.md:784. |
| N45 | N/A | at build | Gate. Samples point markers require a perf run, brief.md:785. |
| N46 | N/A | at build | Gate. Live bytes and blocks per point require heap snapshots, brief.md:786. |
| N47 | N/A | at build | Gate. Hardware rows or unsupported must be reported by the actual host, brief.md:787. |
| N48 | PASS | at build | api.txt:175,191 and brief.md:138,548–551,788 specify adapter-only owner/job readings, Off in product and the metered comparison. Actual phase comparison deferred. |
| N49 | FAIL | at build | api.txt:160 constructs the per-rule budget service without instruments. brief.md:572–579 gives no per-element reason for it. Finding 10. |
| N50 | PASS | before build | api.txt:166–194 declares the typed point enum, stable names and From; brief.md:552–565 lists the matching points. The type is private as its callers only require the trait. |
| N51 | PASS | before build | brief.md:572–577 and spec.md:586,590–592 exclude per-row location, per-cell decode and keyed iterations; locate measures a report, next_file a file. |
| N52 | PASS | before build | spec.md:554,568 and api.txt:152–158 inject spread and budget. Finding 1 concerns implementing the declared replacement, independently of the injection site. |
| N53 | PASS | at build | brief.md:548–551,607–608 prohibits local clocks and real tools; api.txt:152 takes generic instruments. Recorded static check clean; real TM/gate deferred. |
| N54 | N/A | before build | Gate. Off composition specified at brief.md:550–551. G1 and G4–G6 require actual instructions, symbols and stderr (gate-nocopy.md:87–92). |
| N55 | PASS | before build | brief.md:594–604 sets the fastapi/dagster +0.2% bar with InstrumentsOff for the per-step points. Recorded static check clean. |
| N56 | FAIL | before build | brief.md:548–610 contains all PROFILE labels, but the referenced I9 result at :860 cannot follow from :885–888. Finding 22. |
| N57 | PASS | before build | brief.md:605–606 names measure; recorded graph/profiling static checks reconcile sheet imports and the work order. |
| N58 | PASS | before build | api.txt:152 uses Instruments; the old Profile slot at :201 is explicitly withdrawn. Recorded profiling static clean. |
| N59 | FAIL | at build | brief.md:888 checks the single run directory without the required joined build evidence. Finding 22; no observed MISSING results claimed. |
