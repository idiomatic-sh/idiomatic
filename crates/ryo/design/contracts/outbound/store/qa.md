# QA: outbound/store

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 17 blocking findings. Full review with every finding:
`build/codex/review3/store.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.11`.

Counts: 74 PASS, 29 FAIL, 13 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (10): A4, A7, B5, G1, I4, I5, K1, K4, M5, N23
- Failing lines checked at the build (19): N6, N7, N8, N9, N13, N16, N20, N21, N29, N34, N40, N41, N42, N43, N44, N45,
  N46, N47, N49

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | outbound/store/api.txt:51,86,188,199 delineate exactly the three sections and retirement list. |
| A2 | PASS | at build | outbound/store/api.txt:51–55 offers no independent use case. Store implements table's interface; the typed point vocabulary is expressly required by N50, all state types are reached by table/pool contracts or construction. |
| A3 | PASS | before build | outbound/store/api.txt:93 declares the pool locally. domain/table/api.txt:73,138 owns the shared vocabulary used by store, execute, project and operators (outbound/store/brief.md:15). |
| A4 | FAIL | before build | The injected pool and fixture types are public (outbound/store/api.txt:93–101), but the implemented table port cannot provide the validated, unmodified provider cells needed for bind or a validated fill before map creation (api.txt:116,183–186; findings 1–2). Stub adapter compilation does not discharge the real-implementation condition. |
| A5 | PASS | before build | outbound/store/api.txt:199 onward retires the earlier constructors, concrete internals and old facts/pool types with reasons; tests.tsv:13 and brief.md:307 specify negative access. |
| A6 | PASS | at build | outbound/store/api.txt:188–197 gives one pool constructor and one store factory constructor; production composition edges in dataflow.dot:1469,1472,1519,1522. Test construction is intentional. |
| A7 | FAIL | before build | outbound/store/api.txt:79–83,166–167 omit the required derivation convention; the comparer ignores untagged derivable impls. Finding 6. |
| B1 | PASS | before build | Recorded check-plain clean; outbound/store/api.txt:116,119,121 return typed Result and expose no Option. |
| B2 | PASS | before build | Recorded check-plain clean; outbound/store/api.txt:95–99,122–124 use named Count, RowCount, WorkerShare and CellWord. The layout issue is independent. |
| B3 | PASS | before build | Recorded check-types clean; outbound/store/api.txt:8,45,99 reuses table's cells, counts, index and key; only store defines PoolColumns. |
| B4 | PASS | before build | outbound/store/api.txt:55–77 enumerates every point, :99 specifies the public field; state-bearing structs hide private fields. Recorded stubs include the concrete adapters. |
| B5 | FAIL | before build | outbound/store/api.txt:99 exposes nested vectors of cells. Finding 7. |
| C1 | PASS | before build | outbound/store/api.txt:197 injects pool and instruments together; factory opens one worker with :90. No ambient choice of adapter. |
| C2 | PASS | before build | check-di.py returned 0. The store's own domain implementation is the explicit receiver exemption in checks/check-di.py:15; external callers use FileBuffers at domain/operators/api.txt:165. |
| C3 | PASS | before build | outbound/store/api.txt:109–130 acts on the table, shape, mapper, file or pieces for the call; no borrowed worker dependency needs to outlive it. |
| C4 | PASS | before build | outbound/store/api.txt:87,197 has two generic collaborators P and I. Neither dependency is another crate's concrete service. |
| C5 | PASS | at build | outbound/store/api.txt:103,119,155,173,184 use static dispatch. Language's one whole-fill sink is at outbound/language/api.txt:125. |
| C6 | PASS | at build | outbound/store/brief.md:15–18 and dataflow.dot:1469,1472 assign production choices to edges; domain and application consumers name traits and associated types. |
| C7 | PASS | before build | outbound/store/tests.tsv:36–37 exercises the store over a fake pool and recorder; fit.rs:48 provides share/list/take/give implementations. |
| D1 | PASS | before build | tm-entries.md:181–183 places crate-store/nu-hex-store and the import allowlist at the outbound path; brief.md:478 specifies 0.4.0. |
| D2 | PASS | before build | check-files.py returned 0 on moves and declared file tree (outbound/store/sheet.md:449); named module/value/service roles match that tree. |
| D3 | PASS | before build | outbound/store/moves.tsv:8,14,69 locates the domain-owned Tables behavior and local ColumnPool interface/service, with data types in concept directories. Memory access is in the outbound implementation. |
| D4 | PASS | at build | Store's planned production split at outbound/store/sheet.md:449 and TM check at brief.md:644 cover length and catch-all names. fit.rs is a separate design probe. Actual built file lengths remain a gate. |
| D5 | PASS | before build | Recorded check-graph clean. outbound/store/api.txt:27 and brief.md:413 name table and measure; external crates and dev features are distinguished at :76–79. |
| E1 | PASS | before build | tm-entries.md:957 marks V66 and V87 FIXED. |
| E2 | PASS | before build | tm-entries.md:181–183 declares both new-path entries and the allowed internal packages. |
| E3 | N/A | before build | outbound/store/brief.md:514 identifies a new package, with no former crate-specific store path to retarget. The new location is registered at tm-entries.md:181. |
| E4 | PASS | before build | tm-entries.md:480–481 gives copy and test-feature scopes; :817,849 includes store in the timing/instrumentation rule set. No environment trait is needed for its two parameters. |
| F1 | PASS | before build | outbound/store/spec.md:526–534 maps each of gains 9,18,22,23,25,32,37,39,54 to a listed owner (factory, shared tables, pack, answers, cursor, pool and translation). This is the gain-to-item mapping; see FIT for execution defects. |
| F2 | PASS | at build | outbound/store/api.txt:111,153–169 lends the table and Copy cursor; set-level moves/gather keep cells in store. The agreed ownership transfers are pack and finished answer rows; no virtual call per cell. |
| F3 | PASS | before build | outbound/store/tests.tsv:27–30 lists allocation, crossings and repeated translation tests; N23 separately judges what the crossing test demonstrates. |
| F4 | PASS | at build | outbound/store/brief.md:60–69 states G1, noise-floor origin, same-window three-pass medians, two observed Ir figures, lost-copy count and target cells. gate-outcome.md:626–627,715 qualifies S1. |
| G1 | FAIL | before build | outbound/store/moves.tsv:67 and tests.tsv:31 omit timed assembly/readback; benchmarks/sheet.md:449 assigns the facts bench here. Finding 8. |
| G2 | N/A | before build | outbound/store/sheet.md:695 and brief.md:471 give no product stderr keys or tracing events owned by the moved store. New meter outputs are reviewed under N. |
| H1 | PASS | before build | outbound/store/sheet.md:14 gives a single responsibility, “The run's tables in memory.” |
| H2 | PASS | before build | outbound/store/spec.md:581–588 keeps word-cache and private storage/index policy local; levers.md:196 and brief.md:393–399 assign pool policies to the injected pool. |
| I1 | PASS | before build | Recorded check-workorders clean; outbound/store/brief.md:608–647 assigns builder/integrator commands and outcomes. S1 has a gate, not a design choice. |
| I2 | PASS | before build | Recorded coverage clean, with an independent range/blob check of outbound/store/moves.tsv:3–75 summarized above. Missing semantics in an existing range are reviewed under FIT/MOVE. |
| I3 | PASS | before build | outbound/store/tests.tsv:3–38 maps former table, memory adapter, pool, packet and compact-codec tests or records new cases. sheet.md:614–618 explains old spill/proof cases. Store/factory shared suites and pool cases are assigned; N23 addresses their evidentiary limit. |
| I4 | FAIL | before build | outbound/store/brief.md:646–647 can succeed with no point measurements. Finding 12; absence of runtime data here is not the basis of the failure. |
| I5 | FAIL | before build | The frozen workspace compiled with zero errors and warnings. Taken together, outbound/store/api.txt:116, domain/operators/api.txt:167 and application/execute/api.txt:49–51 do not implement the prescribed bind/validation order and raw-origin check (findings 1–2). This is the requested real-body override, not a reported rustc failure. |
| J1 | PASS | before build | Recorded check-quotes clean. Example: outbound/store/sheet.md:174 matches 2a207464c:crates/ryo/crates/executor/src/finish.rs:227, including row hint. |
| J2 | PASS | before build | Recorded check-ledger clean. outbound/store/spec.md:636 and moves.tsv:33,73 map worker postings/index reuse; sheet.md:935–940 accounts for the old facts traits. |
| J3 | PASS | before build | outbound/store/sheet.md:14–18 and brief.md:9–18 describe the same worker-local, in-memory adapter and injected factory as api.txt:7–11,30–33. |
| K1 | FAIL | before build | dataflow.dot:149–162,1199 omits table-to-pool ownership/call and assigns activity to the borrowed reader. Finding 11. |
| K2 | PASS | before build | Recorded dataflow.py clean. Named writer, pack, population and answer paths are present at outbound/store/api.txt:113–130; the graph script passing does not establish K1 completeness. |
| K3 | PASS | before build | Recorded composition target type-checked at -D warnings with the full freeze (outbound/store/brief.md:534). Prior fix notes about an earlier failed composition do not describe this freeze. |
| K4 | FAIL | before build | The recorded store probe compiles, but outbound/store/fit.rs:456–470,485–493 bypasses the actual mapper and bind inputs. Findings 13,15. |
| L1 | PASS | at build | Recorded leaks check clean. outbound/store/api.txt:103–130 operates on generic shapes, column ordinals and cell words; no language branch in the moved table/pool operations. |
| L2 | PASS | before build | Recorded leaks check clean. outbound/store/api.txt:109–130,155–169 exposes no rule-specific relation, dispatch or operator. Parity names in brief.md:469 describe external gates. |
| L3 | PASS | before build | outbound/store/api.txt:110,161 reads caller-supplied Shape/CellKind. Source column/tag encoding implements these generic kinds; the store declares no language relation. |
| L4 | PASS | before build | Recorded leaks and graph checks clean. outbound/store/brief.md:75–80 gives no dependency or reader of rule packs. |
| M1 | PASS | before build | outbound/store/api.txt:110,115,121 accepts arbitrary declared shapes for a new family; domain/table/api.txt:171–174 provides the schema. |
| M2 | PASS | before build | outbound/store/api.txt:113–116 accepts computed, retained or filled data. There is no producer/parser identity in the signatures. |
| M3 | PASS | before build | outbound/store/api.txt:119–130 represents and combines cross-file pieces, accessible to the project caller; not restricted to file-local results. |
| M4 | PASS | before build | outbound/store/api.txt:119–130 and brief.md:542 permit production and consumption of a repository-wide population before file rules. Store has no fixed scheduler phase order. |
| M5 | FAIL | before build | outbound/store/spec.md:118,632 gives incompatible instructions for the unmentioned trailing column of a short source mask. A semantic value or its refusal can disappear. Finding 3. |
| N1 | PASS | at build | outbound/store/brief.md:544,646–647 assigns crate P1-wall; profiling.md:264 and gate-outcome.md:83,92 assign lint wall cells and same-window gate. |
| N2 | PASS | at build | outbound/store/brief.md:545,646–647 assigns P2-cpu; gate-outcome.md:83,92 covers cpu1/cpu10. |
| N3 | N/A | before build | profiling.md:324 shows n for store; brief.md:400 owns no phase clock. |
| N4 | N/A | at build | profiling.md:325 and outbound/store/brief.md:547 assign process start-up to the edges/images. |
| N5 | N/A | at build | profiling.md:326 and outbound/store/brief.md:548 assign warm/edit ownership outside the in-memory store. |
| N6 | FAIL | at build | outbound/store/brief.md:549,646–647 uses the wrong profile and accepts zero samples. Finding 19. |
| N7 | FAIL | at build | outbound/store/brief.md:550 relies on the optional meter file for off_cpu_ns; checks/profiling.py:363–369 skips it. Finding 12. |
| N8 | FAIL | at build | outbound/store/brief.md:551 cannot require even one store clock row for calls/CPU/self/wall. Finding 12. |
| N9 | FAIL | at build | outbound/store/brief.md:552 uses the same incomplete proof for p50/p90/p99/max. Finding 12. |
| N10 | N/A | at build | profiling.md:331 gives store n; a Store belongs to a worker, scheduler owns the workers. |
| N11 | PASS | at build | profiling.md:332 assigns the zero-file P12-startup-ir observer to store; brief.md:554,646–647 includes its numeric per-crate entry. Actual zero-file profile reserved for integration. |
| N12 | PASS | before build | outbound/store/brief.md:60,655–658 requires the five-workload PRICE_BY_CRATE=1 split and +0.2% instruction bar; recorded profiling static clean. |
| N13 | FAIL | at build | outbound/store/brief.md:556 covers per-crate inclusive Ir but its counts-row calls proof can pass without counts rows. Finding 12. |
| N14 | PASS | at build | outbound/store/brief.md:557 and profiling.md's P15 inventory/matrix require the store cache-miss observer, I1/D1/LL; the outputs collector is assigned at brief.md:646. |
| N15 | PASS | at build | outbound/store/brief.md:558,646–647 and checks/profiling.py:317 assign P16 branch misses by library. |
| N16 | FAIL | at build | outbound/store/brief.md:559 allows the numeric/unsupported crate measure but can pass without any metered hardware row. Finding 12. |
| N17 | PASS | at build | outbound/store/brief.md:560 assigns P18-peak-rss in the crate profile; gate-outcome.md:83–86 distinguishes the informational bar cells. |
| N18 | PASS | at build | outbound/store/brief.md:62–63,561,663–667 assigns P19 heap high water, one/ten-worker cells and same-window G2. |
| N19 | PASS | at build | outbound/store/brief.md:562,646–647 assigns P20-heap-at-peak; checks/profiling.py:317 includes P20 in numeric per-crate output. |
| N20 | FAIL | at build | outbound/store/brief.md:563,659–662 prices total allocator calls against G3, but an absent allocations row at a store point passes I13. Finding 12. |
| N21 | FAIL | at build | outbound/store/brief.md:564,646–647 can accept a P22 total without alloc_bytes at the store's points. Finding 12. |
| N22 | PASS | before build | outbound/store/tests.tsv:27–28 and brief.md:565 specify constant allocation count at N/4N and an isolated allocator process. |
| N23 | FAIL | before build | outbound/store/tests.tsv:29 expressly excludes cell/at and uses only set-call events; no independent observation of the real-store owned-cell path. Finding 9. |
| N24 | N/A | before build | profiling.md:345 assigns retained answer bytes to execute; outbound/store/brief.md:64 carries the shared target. |
| N25 | PASS | at build | outbound/store/brief.md:568,646 assigns P26 faults to the bench observer; profiling.md's P26 inventory covers minor and major. |
| N26 | PASS | at build | outbound/store/brief.md:569,646 assigns P27 switches to the bench observer, including voluntary/involuntary in the shared inventory. |
| N27 | PASS | at build | outbound/store/brief.md:570,646 assigns P28 CPU migrations; checks/profiling.py:318 includes the per-library output. |
| N28 | PASS | at build | outbound/store/brief.md:571,646 assigns P29 syscall attribution; profiling.md:349 marks this outbound crate for observation. |
| N29 | FAIL | at build | outbound/store/brief.md:572 can pass when the in-memory store does file I/O. Finding 20. |
| N30 | N/A | at build | profiling.md:351 gives store n for the kept disk-store size; cache owns those records. |
| N31 | N/A | before build | outbound/store/brief.md:471,574 and profiling.md:352 assign no CHECK_SESSION/UNANSWERED/epoch/round key to store. |
| N32 | N/A | before build | profiling.md:353 and outbound/store/brief.md:575 assign node-run counting outside store. |
| N33 | N/A | at build | profiling.md:354 marks store n for P34. Operators and fills upstream determine logical rows; this adapter receives the data. The generic counts schema still has the two fields. |
| N34 | FAIL | at build | outbound/store/brief.md:577 declares no outcomes despite the store's P35 assignment and fallible operations. Finding 14. |
| N35 | PASS | before build | outbound/store/brief.md:401–403,460,645 assigns N/4N and the three growth keys to performance/store; static profiling clean. |
| N36 | PASS | before build | outbound/store/brief.md:401–403 assigns the divan performance target, constructor with InstrumentsOff, tables/* and store_factory/worker; no independent store use case. Restored workload equivalence is G1. |
| N37 | N/A | before build | profiling.md:358 and outbound/store/brief.md:580 assign rule compile/case timing to the compiling crates. |
| N38 | PASS | at build | outbound/store/brief.md:581,646 assigns P39 binary bytes; profiling.md:359 specifies build attribution for linked libraries. |
| N39 | PASS | at build | outbound/store/brief.md:582,646 assigns P40 compile seconds to its package via the build observer. |
| N40 | FAIL | at build | outbound/store/brief.md:583 accepts success without the clock artifact or rows from every point. Finding 12. |
| N41 | FAIL | at build | outbound/store/brief.md:584 accepts success without per-point allocations records. Finding 12. |
| N42 | FAIL | at build | outbound/store/tests.tsv:36 requires balanced recording for all points, but brief.md:585,647 never requires actual per-point counts rows from the metered run. Finding 12. |
| N43 | FAIL | at build | outbound/store/brief.md:586,647 can succeed without a metered trace span for each point. Finding 12. |
| N44 | FAIL | at build | outbound/store/brief.md:587,647 can succeed without the instructions adapter's point-bounded Callgrind trace. Finding 12. |
| N45 | FAIL | at build | outbound/store/brief.md:588,647 does not require samples-adapter markers from the metered run. Finding 12. |
| N46 | FAIL | at build | outbound/store/brief.md:589,647 can succeed without the live-bytes/blocks heap records. Finding 12. |
| N47 | FAIL | at build | outbound/store/brief.md:590,647 can succeed without per-point hardware records or the supported/unsupported evidence. Finding 12. |
| N48 | N/A | at build | outbound/store/brief.md:400,591 assigns no build-139 run counter or phase clock to this crate. |
| N49 | FAIL | at build | outbound/store/api.txt:190 and brief.md:391 place a worker/batch service in the per-element constructor exception. Finding 10. |
| N50 | PASS | before build | outbound/store/api.txt:55–78 lists the typed enum, 22 variants and conversion. brief.md:369–379 lists the stable strings. The literal in fit.rs:529 is a test comparison, outside production. |
| N51 | PASS | before build | outbound/store/brief.md:383–390 excludes row, cursor, cell and per-element reads. :410–412 charges cold index/translation once and pool.take once per batch, not per source cell. |
| N52 | PASS | before build | outbound/store/spec.md:581–588 and brief.md:393–399 inject the replaceable factory, pool and kit; representation-specific indexing and packing work stay inside store. |
| N53 | PASS | at build | outbound/store/brief.md:76–80,280–281 assigns only table, measure and rustc-hash to production, real tools at edges. Recorded profiling static clean. |
| N54 | PASS | before build | outbound/store/brief.md:60,66,669–674 requires G1 and G4/G5; gate-nocopy.md:92 additionally assigns G6 to the CLI package. Default composition takes InstrumentsOff; symbol/cost outcomes remain integration evidence. |
| N55 | PASS | before build | outbound/store/brief.md:404–412 lists the prepare per-step +0.2% landing bar on fastapi/dagster with InstrumentsOff and extends it to other points. |
| N56 | PASS | before build | outbound/store/brief.md:365–415 has the PROFILE labels, ownership, bench and named DONE WHEN; :645–647 gives commands/results. I4 records the unsound verification those commands provide. |
| N57 | PASS | before build | outbound/store/brief.md:413 and api.txt:27 agree on table and measure, with fixture features in dev only. Recorded graph and profiling checks clean. |
| N58 | PASS | before build | outbound/store/api.txt:55–78,197 defines typed points and injects the generic Instruments kit; no old ledger, Meter port, timed wrapper or profile slot. Recorded profiling static clean. |
| N59 | PASS | at build | outbound/store/brief.md:646–647 assigns the collector and runs outputs scoped to ryo_store. checks/profiling.py:350–360 rejects a missing applicable numeric per-crate entry; that presence test does not certify point artifacts or measured values. |
