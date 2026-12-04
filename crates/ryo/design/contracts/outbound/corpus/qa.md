# QA: outbound/corpus

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 13 blocking findings. Full review with every finding:
`build/codex/review3/corpus.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.13`.

Counts: 74 PASS, 28 FAIL, 14 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (7): A4, A7, I4, J3, K4, N52, N56
- Failing lines checked at the build (21): C5, N6, N7, N8, N9, N13, N16, N20, N21, N34, N38, N39, N40, N41, N42, N43,
  N44, N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:26,45,117,160 give the three sections and the withdrawal ledger in order. |
| A2 | PASS | at build | spec.md:55-60,81-87,122-124. This outbound crate has no inbound use case; the shared port, its data, point type and fixtures are its reachable interface. |
| A3 | PASS | before build | sheet.md:940-950 and api.txt:14-16 name the shared-port users. The distinct consumers include lint and project (application/project/api.txt:67). |
| A4 | FAIL | before build | api.txt:118-121 cannot supply the memory failure promised at spec.md:131. Compiling the fixture signatures does not supply a source for that value. Finding 4. |
| A5 | PASS | before build | api.txt:160-189,210-211 account for withdrawn helpers, relocated globs, hidden adapters and private fixture cases. Factories return opaque port impls; frozen stub check clean. |
| A6 | PASS | at build | api.txt:120-121, edges/sdk/fit.rs:533-545 and dataflow.dot:1491-1492,1541-1542,1595-1596 give one factory for each private adapter at composition. |
| A7 | FAIL | before build | api.txt:38-42 violates the derive notation; the B2 comparison at brief.md:525-527 ignores those lines. Finding 5. |
| B1 | PASS | before build | api.txt:54-56,79-81,90-97 use named alternatives rather than public Option. Recorded check-plain clean. |
| B2 | PASS | before build | api.txt:72-89,100-113 use named numbers, permissions, reason and byte views; scalar conversions are at their defining newtype. Recorded check-plain clean. |
| B3 | PASS | before build | api.txt:7-9 and outbound/language/api.txt:259-266 share one vocabulary. Frozen check-types clean. |
| B4 | PASS | before build | api.txt:54-110,118-119 specify variants, payloads and public fields. Opaque FileBytes has a private Arc backing, spec.md:226. Frozen stubs compiled. |
| B5 | PASS | before build | api.txt:46-53 gives file, root and observation operations; no store layout in the signatures. |
| C1 | PASS | before build | api.txt:120-121 and brief.md:246-252 pass kit, root/files, exclusions or inventory at construction. |
| C2 | PASS | before build | api.txt:46-53 has no store parameter, return or associated type. check-di.py ran clean. |
| C3 | PASS | before build | api.txt:47-53 takes listing, entry, path or call-scoped visitor; root is already held. |
| C4 | PASS | before build | api.txt:120-121, spec.md:451-463. Instruments is the generic collaborator; files, root and exclusions are data. No held imported service. |
| C5 | FAIL | at build | fit.rs:236-242 calls the dyn visitor once per memo entry. Finding 3. Generic lookup through both lint bridges separately passes. |
| C6 | PASS | at build | brief.md:197-198, edges/sdk/fit.rs:533-545. Engine callers hold CorpusPort bounds; implementation selection is at the edge. |
| C7 | PASS | before build | tests.tsv:19-20 require a fake running the common cases and a planted unstable read. api.txt:122-123 makes a default external fake available. |
| D1 | PASS | before build | tm-entries.md:197-198 and brief.md:413 bind the outbound path to nu-hex 0.4.0. |
| D2 | PASS | before build | brief.md:140-153, sheet.md:572-590; check-files.py ran clean over the frozen moves and file lists. |
| D3 | PASS | before build | brief.md:143-152,162; one port in interface.rs, its two implementations in outbound adapter roles. No domain service here. |
| D4 | PASS | at build | sheet.md:590 and brief.md:162 specify the 400-line budget and extraction; no catch-all destination in moves.tsv:3-62. Actual built file lengths await Tastemaker. |
| D5 | PASS | before build | sheet.md:720 equals brief.md:331, language and measure only. Frozen check-graph clean. |
| E1 | PASS | before build | tm-entries.md:959 closes V13,V26,V41,V63,V64,V75 for corpus. |
| E2 | PASS | before build | tm-entries.md:197-198 binds crate-corpus and nu-hex-corpus to crates/outbound/idiomatic-sh-ryo-corpus. |
| E3 | PASS | before build | tm-entries.md:293,699-700 and tests.tsv:28 place the path/ownership changes; io-at-boundary already matches adapter directories. |
| E4 | PASS | before build | tm-entries.md:393,415,480-481,817,849 gives workspace globs, feature rule and measurement rules used by this crate. |
| F1 | PASS | before build | brief.md:339-348 map rows 50,51,4,10 respectively to FileBytes/FileIdentity, inventory/read, observe_entry and no content key. Row 55 belongs to lint. |
| F2 | PASS | at build | api.txt:111-114, spec.md:226. No cells or store payloads cross here; FileBytes lends data and clones its handle. Finding 2 is about pathname allocations. |
| F3 | PASS | before build | tests.tsv:10,12,21-22,30 name borrowed-key, pointer-sharing, memo-hit and per-file allocation tests; no cell crossing to count. |
| F4 | PASS | at build | brief.md:76-80,87-98,323-330 give same-window NF, median of three, G1 and the D7 CPU/physical-Ir target assigned at gate-outcome.md:621. Stale table gloss in note 14. |
| G1 | PASS | before build | benchmarks/sheet.md:425 maps the same tree inventory/read workload to current factories; tests.tsv:24 adds the restored adapter and covers the remaining methods. Bench binary pending. |
| G2 | N/A | before build | brief.md:318,427; corpus owns the stat-family gate and point records, not the product's session stderr keys or tracing-event producer. The TM answer oracle is assessed under I4. |
| H1 | PASS | before build | spec.md:12 and brief.md:17 define one responsibility: the files a request covers. |
| H2 | PASS | before build | sheet.md:658-664, upgrades.md:413-424. Inventory syscalls, delivery of shared bytes and choice of physical memo can change within corpus. Grouping and the language's namespace probes are separate levers. |
| I1 | PASS | before build | Frozen check-workorders clean; brief.md:512-545 gives the builder and integrator commands. Their semantics fail separately at I4. |
| I2 | PASS | before build | moves.tsv:3-62; every pinned path/range resolved, including the five-file wildcard at :30 and pre-join input at :62. Frozen coverage clean. |
| I3 | PASS | before build | tests.tsv:3-36 records old common cases, two adapter suites, fake, separators, benchmark and external placements; the four stability cases and old large-file case have explicit restatements at :14-16. |
| I4 | FAIL | before build | brief.md:544-545 lacks the build-profile input, and :568-570 loses TM refusal text. Findings 7 and 12. |
| I5 | PASS | before build | Recorded whole-stub build, 32 packages, all targets/features and probes, zero warnings/errors. brief.md:518 is the real-build successor, not proof of the missing behavior. |
| J1 | PASS | before build | Frozen check-quotes clean; e.g. sheet.md:818-821 and build 139 SDK session/entry.rs:375,439. A correct quotation does not settle its inference. |
| J2 | PASS | before build | Frozen check-ledger clean; sheet.md:940-950 records the surviving shared authority and fate of the forwarding port. |
| J3 | FAIL | before build | spec.md:131 promises an input unavailable at api.txt:118-121. Finding 4. |
| K1 | PASS | before build | dataflow.dot:244-248,883,1290-1293,1491-1492,1541-1542,1595-1596 shows port, fake, both factory products, Instruments calls and composition edges; no corpus Env or use case. |
| K2 | PASS | before build | Frozen dataflow.py clean; dataflow.dot:634,1149,1159 shows consumers of CorpusPort. |
| K3 | PASS | before build | Recorded composition-probe check passed under -D warnings; api.txt:120-121, inbound/lint/api.txt:269-270 and edges/sdk/fit.rs:533-545 connect the typed products. |
| K4 | FAIL | before build | Recorded fit.rs compiled; fit.rs:554-560 does not identify a mirrored line or prove the named corpus point. Finding 10. |
| L1 | PASS | at build | Recorded leaks clean; api.txt:46-53 takes generic file and observation types. The pre-join move at moves.tsv:62 imports the memo mechanism only. |
| L2 | PASS | before build | api.txt:54-114 and spec.md:344-348 have no linter IDs, rule-specific columns or operator. Recorded leaks clean. |
| L3 | PASS | before build | spec.md:344 and api.txt:48 delegate project facts to language; no relation, kind or catalog word is hard-coded in the corpus API. |
| L4 | PASS | before build | sheet.md:720 and moves.tsv:62. No runtime dependency on a pack or benchmark module. Recorded leaks and graph clean. |
| M1 | PASS | before build | spec.md:344 deals in files and consulted paths. New relation families need no corpus signature change. |
| M2 | PASS | before build | spec.md:344 permits the project reader below the root and does not require the parser to provide relations. |
| M3 | PASS | before build | api.txt:47-52 supplies inventory and root-wide project observations; outbound/language/api.txt:281-286 represents repository-wide requests/answers. |
| M4 | PASS | before build | spec.md:88-112,344 permits a project phase before per-file reads without moving a phase into corpus. |
| M5 | PASS | before build | api.txt:48 and outbound/language/api.txt:288-293 retain the observation distinctions. No semantic relation values flow through this crate. The given-request sharing bug is separately blocking. |
| N1 | PASS | at build | profiling.md:322 specifies bench and workload P1-wall, brief.md:450,544 requires the crate profile, gate-outcome.md sets same-window wall bars. |
| N2 | PASS | at build | profiling.md:323 and brief.md:76-80,91-96,451 specify P2-cpu, gate CPU bars and the stronger Python one-worker improvement. |
| N3 | N/A | before build | profiling.md:266,324. Corpus supplies no prep/read_parse/first/second/project/assembly/admission clock. |
| N4 | N/A | at build | profiling.md:325, brief.md:453. SDK/CLI/images own startup keys. |
| N5 | N/A | at build | profiling.md:326, brief.md:328-330. Stat must protect warm cells, but corpus does not own the warm/edit workload. |
| N6 | FAIL | at build | brief.md:455 relies on a checker accepting zero samples. Finding 13. |
| N7 | FAIL | at build | brief.md:456 requires off_cpu_ns per point but I12 can pass absent corpus clock rows, checks/profiling.py:363-377. Finding 8. |
| N8 | FAIL | at build | brief.md:457 has the clock-row requirement; checking keys on existing rows cannot prove a row for each point. Finding 8. |
| N9 | FAIL | at build | brief.md:458 requires p50/p90/p99/max per point; checks/profiling.py:373-377 skips missing points. Finding 8. |
| N10 | N/A | at build | profiling.md:331 and brief.md:459. Scheduler owns the profiled worker pool; the ignore library runs its own traversal callbacks. |
| N11 | N/A | at build | profiling.md:332 marks corp n for P12: no inventory/read on zero-file startup. |
| N12 | PASS | before build | brief.md:87-89,589-592 requires exclusive PRICE_BY_CRATE instructions on five workloads, +0.2% bar with the small-crate rule at gate-nocopy.md:87. |
| N13 | FAIL | at build | brief.md:462 specifies P14; its per-point calls evidence can be missing at I12. checks/profiling.py:363-377, finding 8. |
| N14 | PASS | at build | profiling.md:335 and brief.md:463 require P15 cache misses attributed to ryo_corpus; the all-observer target is specified at :544. |
| N15 | PASS | at build | profiling.md:336 and brief.md:464 require P16 simulated branch misses by crate. |
| N16 | FAIL | at build | brief.md:465 and checks/profiling.py:357 accept unsupported hardware as required, but the per-point metered hardware rows go unchecked when absent. Finding 8. |
| N17 | PASS | at build | profiling.md:338, brief.md:466,544. P18 peak RSS comes from the bench/run profile; gate rss1/rss10 informational. |
| N18 | PASS | at build | profiling.md:339 and brief.md:91,98-110,467. P19 is measured on bench and run, with workload peaks held by G2, gate-nocopy.md:88. |
| N19 | PASS | at build | profiling.md:340, brief.md:468. P20 asks for lib-attributed heap at peak. |
| N20 | FAIL | at build | brief.md:469,593-596 covers P21 and G3, but per-point allocation evidence can disappear unnoticed. Finding 8. |
| N21 | FAIL | at build | brief.md:470 requires P22; the check at checks/profiling.py:363-377 does not require an alloc_bytes row for each point. Finding 8. |
| N22 | PASS | before build | tests.tsv:30 snapshots after fixture construction at N and 4N and compares phase-specific controls. The separate decision to budget listed deep copies is finding 2. |
| N23 | N/A | before build | profiling.md:344 and api.txt:46-53; corpus touches file bytes and metadata, no table cells. |
| N24 | N/A | before build | profiling.md:345. The executor retains answers; file versions and per-call memo here are not retained answer rows. |
| N25 | PASS | at build | profiling.md:346 and brief.md:474,544 require P26 minor and major faults in the crate bench profile. |
| N26 | PASS | at build | profiling.md:347 and brief.md:475,544 require P27 voluntary and involuntary context switches. |
| N27 | PASS | at build | profiling.md:348 and brief.md:476,544 require P28 migrations. |
| N28 | PASS | at build | profiling.md:292,393 and brief.md:318,548-586 cover P29 call kinds by crate and the independent stat-family syscall budget. |
| N29 | PASS | at build | profiling.md:350,405 and brief.md:478,544 require P30 I/O bytes by library. Corpus performs actual file reads. |
| N30 | N/A | at build | profiling.md:351; cache owns the kept-store bytes/files, not corpus. |
| N31 | N/A | before build | profiling.md:352, brief.md:480. Corpus operations feed the caller but do not own a CHECK_SESSION/UNANSWERED/ADMISSION_EPOCH/TM_ROUND_COUNTS emitter. |
| N32 | N/A | before build | profiling.md:353. No execution node is run or counted here. |
| N33 | N/A | at build | profiling.md:354 marks corp n; no operator, stage or fill here. Corpus voluntarily counts inventory outputs under spec.md:477 and tests.tsv:31. |
| N34 | FAIL | at build | spec.md:481-482 and brief.md:308-311 omit meaningful outcomes. Finding 6. |
| N35 | PASS | before build | brief.md:319-322,364,543 requires N and 4N, all three named growth measures and performance/corpus lock; profiling.md:407 gives paired controls. |
| N36 | PASS | before build | tests.tsv:24 and brief.md:319-322 cover all seven calls via both factories with InstrumentsOff and fixtures; frozen profiling static clean. |
| N37 | N/A | before build | profiling.md:358, brief.md:486. Corpus compiles no rules or case packs. |
| N38 | FAIL | at build | brief.md:487,544-545 omits the build profile for P39. Finding 7. |
| N39 | FAIL | at build | brief.md:488,544-545 omits the build profile for P40. Finding 7. |
| N40 | FAIL | at build | brief.md:489 names per-point clock rows but accepts a run lacking all of them. Finding 8. |
| N41 | FAIL | at build | brief.md:490 names per-point allocation rows but the verifier never enumerates the required corpus points. Finding 8. |
| N42 | FAIL | at build | tests.tsv:32 requires balanced entry and exit on RecordingInstruments. The counts adapter output check at brief.md:491,545 can pass without counts. Finding 8. |
| N43 | FAIL | at build | brief.md:492 requires spans per point. I12 inspects by-crate.json and optional meter.txt, not the corpus spans in the trace. Finding 8. |
| N44 | FAIL | at build | brief.md:493 supplies no check that the Callgrind trace collected with collection initially off contains only the selected points. Finding 8. |
| N45 | FAIL | at build | brief.md:494 supplies no marker-by-point comparison of the sampled metered image. Finding 8. |
| N46 | FAIL | at build | brief.md:495 relies on outputs; checks/profiling.py:373-377 does not require a live-bytes/blocks row at each point. Finding 8. |
| N47 | FAIL | at build | brief.md:496 describes the hardware/unsupported policy but I12 need not see a hardware row at any corpus point. Finding 8. |
| N48 | N/A | at build | brief.md:497 and profiling.md:324,352. No build-139 phase clocks or run counters are read by the corpus adapter. |
| N49 | PASS | at build | api.txt:120-121 and brief.md:300-303 give both adapter factories generic I: Instruments; frozen profiling static clean. |
| N50 | PASS | before build | api.txt:30-43,126-128 and brief.md:303-307 give current CorpusPoint variants, conversion and stable names; the missing outcome coverage is N34. |
| N51 | PASS | before build | brief.md:312-316 excludes per-entry metadata, per-path visitation, byte lending and stability checks. Points wrap operations, not each item of their internal loops. |
| N52 | FAIL | before build | brief.md:317 names a private walker without a qualifying per-entry responsibility. Finding 11. |
| N53 | PASS | at build | sheet.md:720 and brief.md:300-303,623 give engine-only generic injection and forbid a real local profiler or clock. Default composition passes the off adapter. |
| N54 | PASS | before build | brief.md:87-90,274-275, gate-nocopy.md:87-92 and profiling.md:445 specify G1/G4/G5/G6 and no default METER output; binary evidence remains a landing check. |
| N55 | PASS | before build | brief.md:323-330 names read, observe_entry and stat and the +0.2% fastapi/dagster InstrumentsOff lines. |
| N56 | FAIL | before build | brief.md:299-322 contains all PROFILE labels and passes static, but its DONE WHEN command at :544-545 cannot produce the expected clean matrix. Finding 7. |
| N57 | PASS | before build | sheet.md:720 and brief.md:331 both declare language and measure. Recorded graph and profiling static clean. |
| N58 | PASS | before build | api.txt:26-123 contains generic Instruments, value points and no ledger, metered attribute, wrapper, Meter port or Env Profile slot. Frozen profiling static clean. |
| N59 | FAIL | at build | brief.md:544-545 validates the crate bench alone; per-crate run and build kinds have distinct producers. Finding 7. |
