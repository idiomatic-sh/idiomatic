# QA: inbound/validate

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 17 blocking findings. Full review with every finding:
`build/codex/review3/validate.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.21`.

Counts: 65 PASS, 31 FAIL, 20 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (10): A5, A7, C4, I3, I4, I5, K1, K4, M5, N51
- Failing lines checked at the build (21): A2, C5, N6, N7, N8, N9, N13, N16, N20, N21, N29, N34, N40, N41, N42, N43,
  N44, N45, N46, N47, N49

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | inbound/validate/api.txt:23,53,61,71 has the four headings in order. |
| A2 | FAIL | at build | inbound/validate/sheet.md:334–339 gives validate one correctly named trait but no use-case fixtures/contract.rs (3). |
| A3 | PASS | before build | inbound/validate/api.txt:54,58 declares both consumed ports locally; outbound/language/api.txt:779–780 supplies the shared language operations. |
| A4 | PASS | before build | inbound/validate/api.txt:54–59 uses public request, checked bundle, attribution, judgment and errors; the fakes at fit.rs:189,233 implement every method, and fit.rs:427 constructs real check inputs. Frozen stub compile clean. |
| A5 | FAIL | before build | inbound/validate/api.txt:71–86 omits the surviving private adapters and their reasons, contrary to its legend at line 21 (20). |
| A6 | PASS | at build | inbound/validate/api.txt:68–69 has one factory per wrapper; dataflow.dot:1496–1498,1610–1612 assigns product construction to edges. |
| A7 | FAIL | before build | inbound/validate/api.txt:47–51 and spec.md:173 disagree with the required derive notation despite the listing-diff command at brief.md:474 (4). |
| B1 | PASS | before build | Frozen check-plain clean; inbound/validate/api.txt:35 uses Attribution. |
| B2 | PASS | before build | Frozen check-plain clean; inbound/validate/api.txt:25–35,54–59 uses named query, message, count and name types. |
| B3 | PASS | before build | Frozen check-types clean; inbound/validate/api.txt:26,28 owns report/request, edges/sdk/api.txt:216 re-exports request. |
| B4 | PASS | before build | inbound/validate/api.txt:26–35,40–45,66 specifies the public fields and variants; the service at line 62 has opaque private state. Frozen stubs compile. |
| B5 | PASS | before build | inbound/validate/api.txt:24–69 exposes query vocabulary, with no store, column layout or allocation unit in a public signature. |
| C1 | PASS | before build | inbound/validate/api.txt:63,66 injects every held collaborator through new. |
| C2 | PASS | before build | check-di.py ran clean; inbound/validate/api.txt:25,55–59 has no worker-store parameter or return. |
| C3 | PASS | before build | inbound/validate/api.txt:55–59 acts on one query, the word to locate, or vocabularies for that judgment. |
| C4 | FAIL | before build | inbound/validate/api.txt:66 injects four dependencies with no environment trait (5). |
| C5 | FAIL | at build | inbound/validate/tests.tsv:9 requires repeated language and check trait-object crossings within one request (6). |
| C6 | PASS | at build | inbound/validate/api.txt:68–69 accepts generic Check/Lower; the concrete assembly at fit.rs:427 is a fixture. Product callers are in brief.md:202–204. |
| C7 | PASS | before build | inbound/validate/tests.tsv:8–13 drives the use case over fakes and commissions both real and fake port contract runs. |
| D1 | PASS | before build | tm-entries.md:222–224 assigns inbound/validate its crate entry and nu-hex; inbound/validate/sheet.md:315–339 places the roles. |
| D2 | PASS | before build | check-files.py ran clean over moves/tests and sheet.md:330–339, including the adapter and fixture paths. |
| D3 | PASS | before build | inbound/validate/moves.tsv:9,13,20,24,30,34 pairs the inbound interface with its use_case implementation and port interfaces with adapters under nu-hex. It has no domain concept. |
| D4 | PASS | at build | inbound/validate/brief.md:97–147,361 splits the destinations by role and requires the length check; historical tests are restated at moves.tsv:15. Built file sizes await Tastemaker. |
| D5 | PASS | before build | inbound/validate/sheet.md:424 matches brief.md:255; all seven imports point to domain or outbound. Frozen check-graph clean. |
| E1 | PASS | before build | tm-entries.md:962 closes V25 and V51 for validate. |
| E2 | PASS | before build | tm-entries.md:222–224 includes the new crate directory, crate and nu-hex spec entries, and package allowlist. |
| E3 | PASS | before build | tm-entries.md:298,902 documents replacement globs; inbound/validate/sheet.md:518–520 identifies no other validate-specific Tastemaker path requiring a rewrite. |
| E4 | PASS | before build | tm-entries.md:438,481,814,850 gives rule scope, test-feature handling and the measurement rules applying to this crate. |
| F1 | N/A | before build | inbound/validate/spec.md:281 and brief.md:289–292 assign no live performance gain directly to validate; 52 is edge teardown. |
| F2 | N/A | at build | inbound/validate/api.txt:26–28,55–59 crosses query metadata and owned report words; no hot cells cross. |
| F3 | N/A | before build | inbound/validate/brief.md:248–252 gives the no-table-data reason; tests.tsv:9 separately checks request crossings. |
| F4 | PASS | at build | inbound/validate/brief.md:78–84,301–304 identifies the workloads, applies the G1 floor, same-window three-pass NF and additive store-byte bar, and states no assigned improvement. gate-outcome.md:92; gate-nocopy.md:87. |
| G1 | PASS | before build | inbound/validate/brief.md:313–321 preserves the CLI success workload, authored queries and SDK oracle. benchmarks/fit.rs:76–96 composes the explicit-schema fixture and SDK word lookup; 2a207464c:crates/ryo/cli/benches/performance/query/validate/bench.rs:13–24 measures the CLI call. |
| G2 | N/A | before build | inbound/validate/brief.md:271,372 assigns no process stderr or legacy trace key to validate; the edges produce them. |
| H1 | PASS | before build | inbound/validate/sheet.md:7–11 owns the verdict on one query. |
| H2 | N/A | before build | levers.md:176–177 assigns the relevant lowering and parsing levers to plan and ryoql; brief.md:374 identifies no local lever. |
| I1 | PASS | before build | Recorded check-workorders clean; inbound/validate/brief.md:465–500 supplies commands or named shell blocks. Its syntactic check does not resolve finding 8 or enforce command status. |
| I2 | PASS | before build | Frozen coverage clean; inbound/validate/moves.tsv:5,7–17,39–41 has verified source blobs and ranges, detailed under FIT. |
| I3 | FAIL | before build | inbound/validate/tests.tsv:4 drops the old whole-text unknown-kind assertion (7); the two port contracts themselves are covered at lines 10–13. |
| I4 | FAIL | before build | inbound/validate/brief.md:498,500 turns pricing failures into successful shell commands (21). |
| I5 | FAIL | before build | Frozen 32-package compile clean. The real SDK re-export cannot implement its retained span semantics with inbound/validate/api.txt:35 and edges/sdk/api.txt:181 (2); the required body also conflicts with brief.md:518 (8). |
| J1 | PASS | before build | Frozen check-quotes clean; e.g. inbound/validate/sheet.md:280 matches the build-139 deferred-observation return at typecheck/use_case.rs:159. |
| J2 | PASS | before build | Frozen check-ledger clean; DECISIONS.md:384–394 and inbound/validate/api.txt:83–86 give the moved and replaced traits' fates. |
| J3 | PASS | before build | inbound/validate/spec.md:54–94,99–120 summarizes the method, both ports, language input and factories in the listing. Brief count correction in note 15. |
| K1 | FAIL | before build | dataflow.dot:760,920 gives validate a second direct route to Lower despite api.txt:59,66 (9). |
| K2 | PASS | before build | Recorded dataflow.py clean. Connections, ports and upstream data are present at dataflow.dot:1346–1353; the surplus call is a separate graph-reading failure. |
| K3 | PASS | before build | Frozen idiomatic-sh-ryo-probe compiled cold with warnings denied. The SDK entry and validate construction also type-check at benchmarks/fit.rs:96 and inbound/validate/fit.rs:336. |
| K4 | FAIL | before build | inbound/validate/fit.rs:402,425,506 omits or misattributes historical proof lines (10); the frozen all-target/all-feature probe compile itself was clean. |
| L1 | PASS | at build | Recorded leaks clean; inbound/validate/api.txt:66 consumes a generic LanguagePort; descriptions of historical benchmark inputs do not introduce language-specific product behavior. |
| L2 | PASS | before build | Recorded leaks clean; inbound/validate/fit.rs:94–109 processes supplied declarations without testing any rule ID or linter. |
| L3 | PASS | before build | outbound/language/api.txt:96,110 and inbound/validate/fit.rs:94–109 carry declared names and kinds; the client can also provide explicit declarations as at benchmarks/fit.rs:90. |
| L4 | PASS | before build | inbound/validate/tests.tsv:14–16 sends the pack-reading oracle to tools and neutral fixtures to SDK; recorded leaks/check-graph clean. |
| M1 | PASS | before build | inbound/validate/api.txt:28 accepts named schemas, hosted and observation declarations; the checks and judgment remain reusable for a further family. |
| M2 | PASS | before build | inbound/validate/spec.md:189–194 requires declarations and column kinds, without assuming a parser supplies their eventual values. |
| M3 | PASS | before build | inbound/validate/api.txt:25–28 takes a query and observation declarations without a file-only scope; benchmarks/fit.rs:115–118 supplies CrossFile. |
| M4 | PASS | before build | inbound/validate/brief.md:220–221 holds no per-file or scheduler state; a whole-program producer can supply declarations before the request. |
| M5 | FAIL | before build | inbound/validate/api.txt:35 discards the effective diagnostic range on an unlocated unknown kind (2). |
| N1 | PASS | at build | inbound/validate/brief.md:395; profiling.md:322. Crate bench and collector cover P1 wall, including workload and output path. |
| N2 | PASS | at build | inbound/validate/brief.md:396; profiling.md:323. P2 CPU comes from the same scripted crate workload; no validate-specific lint-path bar. |
| N3 | N/A | before build | inbound/validate/brief.md:397; profiling.md:324. Produces none of the seven phase clocks. |
| N4 | N/A | at build | inbound/validate/brief.md:398; profiling.md:325. The edges and images own startup. |
| N5 | N/A | at build | inbound/validate/brief.md:399; profiling.md:326. Cache, lint and the edges own warm and one-edit sessions. |
| N6 | FAIL | at build | inbound/validate/brief.md:400; profiling.md:327. The output predicate accepts zero CPU samples (19). |
| N7 | FAIL | at build | inbound/validate/brief.md:401; profiling.md:328. The Off workload supplies no off_cpu_ns row and the check skips absent meter data (13). |
| N8 | FAIL | at build | inbound/validate/brief.md:402; profiling.md:329. No all-points real clock workload checks calls, exclusive CPU and wall time (13). |
| N9 | FAIL | at build | inbound/validate/brief.md:403; profiling.md:330. No required evidence for the per-point p50/p90/p99/max latency distribution (13). |
| N10 | N/A | at build | inbound/validate/brief.md:404; profiling.md:331. No validate-owned worker threads. |
| N11 | N/A | at build | inbound/validate/brief.md:405; profiling.md:332. The val column excludes zero-file startup attribution. |
| N12 | PASS | before build | inbound/validate/brief.md:406; profiling.md:333. The crate profile supplies Ir; the five-workload PRICE_BY_CRATE command and one-percent floor are specified at brief.md:491,498. Command failure propagation is separately graded I4. |
| N13 | FAIL | at build | inbound/validate/brief.md:407; profiling.md:334. Inclusive instruction attribution is specified, but individual points' calls can be wholly absent (13). |
| N14 | PASS | at build | inbound/validate/brief.md:408; profiling.md:335. Simulated I1/D1/LL from the by-crate observer. |
| N15 | PASS | at build | inbound/validate/brief.md:409; profiling.md:336. Simulated branch mispredictions from the by-crate observer. |
| N16 | FAIL | at build | inbound/validate/brief.md:410; profiling.md:337. The out-of-process measurement permits unsupported PMU hosts, but the required per-point hardware rows can be absent on supported hosts (13). |
| N17 | PASS | at build | inbound/validate/brief.md:411; profiling.md:338. The crate bench profile commissions peak RSS. |
| N18 | PASS | at build | inbound/validate/brief.md:412; profiling.md:339. The crate bench profile commissions peak heap. |
| N19 | PASS | at build | inbound/validate/brief.md:413; profiling.md:340. Heap-at-peak is attributed to ryo_validate. |
| N20 | FAIL | at build | inbound/validate/brief.md:414; profiling.md:341. The external allocator count and G3 budget exist, but the per-point allocs evidence can be absent (13). |
| N21 | FAIL | at build | inbound/validate/brief.md:415; profiling.md:342. P22 is commissioned, but no required artifact establishes alloc_bytes for each point (13). |
| N22 | N/A | before build | inbound/validate/brief.md:416; profiling.md:343. No per-file allocation path. |
| N23 | N/A | before build | inbound/validate/brief.md:417; profiling.md:344. No cell crossings. |
| N24 | N/A | before build | inbound/validate/brief.md:418; profiling.md:345. No answers retained across runs. |
| N25 | PASS | at build | inbound/validate/brief.md:419; profiling.md:346. Minor and major faults are assigned to the crate profile. |
| N26 | PASS | at build | inbound/validate/brief.md:420; profiling.md:347. The bench profile specifies context switches; profiling.md:347 covers P27. |
| N27 | PASS | at build | inbound/validate/brief.md:421; profiling.md:348. The bench profile specifies migrations. |
| N28 | PASS | at build | inbound/validate/brief.md:422; profiling.md:349. P29 attributes syscalls by kind; this crate is inbound. |
| N29 | FAIL | at build | inbound/validate/brief.md:423; profiling.md:350. Zero file bytes are promised but the prescribed gate accepts a nonzero value for this library (19). |
| N30 | N/A | at build | inbound/validate/brief.md:424; profiling.md:351. No kept store. |
| N31 | N/A | before build | inbound/validate/brief.md:425; profiling.md:352. Feeds no build-139 session counter. |
| N32 | N/A | before build | inbound/validate/brief.md:426; profiling.md:353. Does not run or count plan nodes. |
| N33 | N/A | at build | inbound/validate/brief.md:427; profiling.md:354. P34 is n for validate; judge returns plan size. See note 17 on the misleading rows-out reading. |
| N34 | FAIL | at build | inbound/validate/brief.md:428; profiling.md:355. Outcome names bypass the typed constants in the supplied implementation (11); the real outcome observations are also missing (13). |
| N35 | PASS | before build | inbound/validate/brief.md:429; profiling.md:356. N and 4N use the same input; both rates, percent growth and the operation lock are explicit at brief.md:306–310. |
| N36 | PASS | before build | inbound/validate/brief.md:430; profiling.md:357. moves.tsv:42–43 and tests.tsv:19 commission the divan bench through new, fixtures and InstrumentsOff on the single public use case. |
| N37 | N/A | before build | inbound/validate/brief.md:431; profiling.md:358. Does not compile rule packs. |
| N38 | PASS | at build | inbound/validate/brief.md:432; profiling.md:359. Per-image linked binary size is assigned to build-profile (benchmarks/moves.tsv:1221). |
| N39 | PASS | at build | inbound/validate/brief.md:433; profiling.md:360. Per-package compile time is assigned to build-profile (benchmarks/moves.tsv:1221). |
| N40 | FAIL | at build | inbound/validate/brief.md:434. No measured workload requires a real clock row for each point (13). |
| N41 | FAIL | at build | inbound/validate/brief.md:435. No measured workload requires a real allocations row for each point (13). |
| N42 | FAIL | at build | inbound/validate/brief.md:436. The recorder test is specified at tests.tsv:18; real counts output for every point is still unverified by the commissioned gate (13). |
| N43 | FAIL | at build | inbound/validate/brief.md:437. No commissioned validate workload requires a trace span at every point (13). |
| N44 | FAIL | at build | inbound/validate/brief.md:438. No commissioned validate workload collects and checks the Callgrind regions at every point (13). |
| N45 | FAIL | at build | inbound/validate/brief.md:439. No commissioned validate workload requires matching perf point markers (13). |
| N46 | FAIL | at build | inbound/validate/brief.md:440. No commissioned validate workload requires live-block and byte snapshots at each point (13). |
| N47 | FAIL | at build | inbound/validate/brief.md:441. No commissioned validate workload requires hardware rows at each point on supported hosts (13). |
| N48 | N/A | at build | inbound/validate/brief.md:442. Owns no build-139 run counters or phase keys. |
| N49 | FAIL | at build | inbound/validate/brief.md:443. The service takes I, but both request-scale adapter factories omit the kit (12). |
| N50 | PASS | before build | inbound/validate/brief.md:444. api.txt:40–46 lists all five typed points and their conversion; brief.md:259–260 maps the names. |
| N51 | FAIL | before build | inbound/validate/brief.md:445. The NOT MEASURED list omits the schema traversal loops (18). |
| N52 | PASS | before build | inbound/validate/brief.md:446. spec.md:299–305 and api.txt:63–69 inject check, judge, language and measuring tool; each can be replaced. |
| N53 | PASS | at build | inbound/validate/brief.md:447. Only generic Instruments appears in the implementation contract; brief.md:276 prohibits local timing and real-tool imports. Frozen profiling static clean. |
| N54 | PASS | before build | inbound/validate/brief.md:448. Product/gate composition uses Off at brief.md:257–258; gate-nocopy.md:87–92 commissions instructions, test-symbol and real-tool checks. Built image evidence pending. |
| N55 | N/A | before build | inbound/validate/brief.md:449. No per-step seam. |
| N56 | PASS | before build | inbound/validate/brief.md:450. The labeled PROFILE item at brief.md:254–285 includes inputs, stable names, swaps, owns, bench and commands. Separate substantive failures affect those checks. |
| N57 | PASS | before build | inbound/validate/brief.md:451. sheet.md:424 and brief.md:255 list measure; recorded graph and static checks clean. |
| N58 | PASS | before build | inbound/validate/brief.md:452. api.txt:40–69 uses the shared instruments interface with no ledger, Timed wrapper or old meter port; frozen static check clean. |
| N59 | PASS | at build | inbound/validate/brief.md:453. brief.md:489–490,496 commissions crate-attributed by-crate.json and the MISSING check over the applicable matrix measures. Per-point omissions are graded separately. |
