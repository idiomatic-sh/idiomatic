# QA: domain/tree

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 15 blocking findings. Full review with every finding:
`build/codex/review3/tree.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.3`.

Counts: 73 PASS, 27 FAIL, 16 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (5): A7, I4, I5, K4, N22
- Failing lines checked at the build (22): A2, F4, N6, N7, N8, N9, N11, N13, N16, N20, N21, N38, N39, N40, N41, N42,
  N43, N44, N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:51,317,320,330 has the three sections and the retired-item list in order. |
| A2 | FAIL | at build | spec.md:60,77,123,153 has the named traits, but the work order lacks their shared contract cases. Finding 9. |
| A3 | N/A | before build | api.txt:317–318 declares no local port. The imported shared Instruments is owned by domain/measure/api.txt:17. |
| A4 | N/A | before build | api.txt:318. No local port to implement; callers can implement the four offered traits through the flat names and public result types. |
| A5 | PASS | before build | api.txt:330–340 retires the engines, raw getters and diagnostics helpers with reasons; tests.tsv:16 retains the private constructor probe. |
| A6 | PASS | at build | api.txt:320–325 has the one Locate factory. dataflow.dot:1244,1470,1520,1574 traces edge composition; default and writer are value operations. |
| A7 | FAIL | before build | api.txt:93,102–104 misrepresents the FileTree derive, which the prescribed comparator omits. Finding 17; brief.md:549–551 supplies the command. |
| B1 | PASS | before build | api.txt:75–78,292–294 models missing text/place with variants. Frozen check-plain clean. |
| B2 | PASS | before build | api.txt:156–169,295–305 uses named payloads and the permitted wrapper conversion boundaries. Frozen check-plain clean. |
| B3 | PASS | before build | api.txt:15–17 and moves.tsv:15 reuse table's span, position and count. Frozen check-types clean. |
| B4 | PASS | before build | api.txt:156–239,284–309 gives public fields and variants, including all ten NodeColumn arms. Opaque storage stays private. Frozen all-feature stubs compile. |
| B5 | PASS | before build | api.txt:53–71 describes tree positions, offsets and children; child_rows is a parent relation iterator, LineColumn a source coordinate. The specifically retained kind_codes lends named kinds (spec.md:168–169). |
| C1 | PASS | before build | spec.md:525 and api.txt:324 take the only long-lived collaborator once, at construction. |
| C2 | PASS | before build | check-di.py rerun clean; api.txt:52–92 takes no worker store or store factory. |
| C3 | PASS | before build | api.txt:81–92,289–291 takes the write input or file bytes and offset. The writer exclusively borrows the tree; Locate retains line starts only. |
| C4 | PASS | before build | api.txt:322–324 has a single generic kit. No held foreign service requiring an environment. |
| C5 | PASS | at build | api.txt:52,73,80,289 declares static domain interfaces. sheet.md:335–350 assigns static calls to hot loops. |
| C6 | PASS | at build | brief.md:265 and dataflow.dot:1470,1520,1574 give the edge the production choice of Locate adapter; FileTree is the agreed shared value (spec.md:554). |
| C7 | PASS | before build | tests.tsv:20,27 exercises generic traversal with RecordingWriter and Locate through RecordingInstruments. The pure tree can be populated in a few calls (PATTERN.md:282). |
| D1 | PASS | before build | sheet.md:346–352 and tm-entries.md:91–93 place the domain spec on the correct path. |
| D2 | PASS | before build | check-files.py rerun clean; sheet.md:400–405 and moves.tsv:71–92 use concept directories and primitive filenames. |
| D3 | PASS | before build | brief.md:95–115,195–216 splits read/text/write/locate/numbering interfaces and implementations. memchr and formatting into an in-memory buffer perform no external I/O. |
| D4 | PASS | at build | sheet.md:342–348 splits the old oversized file, brief.md:543,577,633 sets the length check and bans ignores; no catch-all in its file inventory. Actual lengths await the build. |
| D5 | PASS | before build | sheet.md:525 and brief.md:354 agree on table and measure; frozen check-graph clean. |
| E1 | PASS | before build | tm-entries.md:946 marks V61 and V84 FIXED. |
| E2 | PASS | before build | tm-entries.md:91–93 places crate-tree and domain-tree at crates/domain/idiomatic-sh-ryo-tree. Description count is note 13. |
| E3 | PASS | before build | tm-entries.md:293,296 replaces old layer and no-default-trait paths, including tree. |
| E4 | PASS | before build | tm-entries.md:393,415,480–481,815 and :846 give globs and intent for static interfaces, environment placement, no copies, fixtures and instruments. |
| F1 | PASS | before build | perf-gains.tsv:23,34 maps to spec.md:503–504 and api.txt:54–55,65,70,82–87. D7 adds the separate obligation in finding 1. |
| F2 | PASS | at build | api.txt:53–71,75–78 returns borrowed slices, iterators and scalar values. No owned cell list or dynamic hot call. sheet.md:336–339 specifies inline static access. |
| F3 | PASS | before build | tests.tsv:15,26 names isolated allocation and crossing tests, including warmed probes. N22 judges their exact growth condition. |
| F4 | FAIL | at build | brief.md:58–66,163–165,444 gives NF and G1, but its authoritative success row disclaims the assigned shared gain. Finding 10. |
| G1 | PASS | before build | sheet.md:519–521 preserves the image route and the provider's tree creation/count; outbound/language/api.txt:415,434 exports both. The original fillers/bench.rs:72–79 times the fill before reading the count. |
| G2 | N/A | before build | brief.md:341,446 assigns no gate stderr key or legacy event to tree. Meter output belongs to the adapters. |
| H1 | PASS | before build | sheet.md:17 defines the responsibility as “One file's syntax tree.” Coordinate ownership is explicitly accepted at spec.md:560. |
| H2 | PASS | before build | levers.md:197 and spec.md:503–510 keep the tree layout, numbering and probe storage local. Other crates implement their parts of joint gains. |
| I1 | PASS | before build | brief.md:529–551,588–613 supplies commands and outcomes; frozen check-workorders clean. Command correctness is I4. |
| I2 | PASS | before build | moves.tsv:3–120 accounts for carried, new and left-behind inputs. Read every revision/path with git show and checked all explicit ranges against the file length; frozen coverage clean. |
| I3 | PASS | before build | tests.tsv:3–25 carries the ten source case records, parent test, privacy and method doctests, and coordinate test. outbound/language/tests.tsv:50 owns both parser-allocation controls. No local port adapter. |
| I4 | FAIL | before build | brief.md:548,554,581 and :610–613 give contradictory working directories, an unavoidable lint match and an unjoined profile. Findings 6,7,16. |
| I5 | FAIL | before build | Recorded stub compile is clean for all 32 packages, but the exact live re-export at outbound/language/api.txt:1116 crosses the private module prescribed by moves.tsv:83. Finding 14. |
| J1 | PASS | before build | Frozen check-quotes clean; examples checked directly include sheet.md:98,100,362–366 against the named source declarations. |
| J2 | PASS | before build | Frozen check-ledger clean; api.txt:330–340 and spec.md:553–564 record the old surfaces and their destinations. |
| J3 | PASS | before build | spec.md:60–198 and sheet.md:71–75 identify the four traits, values, imported kit and service factory. Count-only discrepancies are notes. |
| K1 | PASS | before build | dataflow.dot:390–399,771–775,1046,1169,1244,1470 represents all four traits, the real implementations, recorder, supertrait, kit call and edge-built factory. |
| K2 | PASS | before build | Frozen dataflow check clean. Listed data steps include application/screen/api.txt:93,103 and domain/operators/api.txt:721. Finding 1 concerns the missing operation within a step. |
| K3 | PASS | before build | Recorded cold composition probe, one of 32 packages, zero errors/warnings; BUILD.md:172–184 describes the transcription. |
| K4 | FAIL | before build | Frozen tree probe compiles, but fit.rs:43,105,189–203 exercises a different data layout and reads, and :316 counts kinds without exercising the D7 wordwise operation. Findings 1,3. |
| L1 | PASS | at build | Frozen leaks clean; api.txt:56–60,82–92 uses caller-supplied kind/field codes and generic diagnostics, with no language vocabulary. |
| L2 | PASS | before build | Frozen leaks clean; api.txt:164–172 supplies provider metadata without any rule identifier. |
| L3 | PASS | before build | spec.md:24–26 leaves catalog meaning and grammar declarations outside tree. Lookup keys and property IDs come from writers. |
| L4 | PASS | before build | Frozen leaks and graph clean; sheet.md:525–530 lists dependencies. No pack reader or case/reference dependency. |
| M1 | PASS | before build | spec.md:24–26 leaves new relation families to the catalog and language declarations; node vocabulary is typed data. |
| M2 | PASS | before build | spec.md:121–147 accepts writes from any producer; no relation-population contract requires parser ownership. |
| M3 | PASS | before build | spec.md:28 and application/project/api.txt:112 allow a cross-file consumer of per-file positions; tree never scopes the rule's available facts. |
| M4 | PASS | before build | api.txt:102–106,289–291 imposes only a file value lifetime, with no global pipeline phase or ordering constraint. |
| M5 | PASS | before build | api.txt:164–188,228–238 preserves diagnostics, metadata, origins and acceptance states; spec.md:26 leaves semantic facts to their own relation paths. |
| N1 | PASS | at build | brief.md:469 requires P1-wall; :62 applies the same-window per-cell NF to wall1/wall10. |
| N2 | PASS | at build | brief.md:470 requires P2-cpu; :60–62 specifies the CPU baseline and NF rule for the judged cells. |
| N3 | N/A | before build | brief.md:341,471; tree owns neither scan phase clocks nor their stderr keys. |
| N4 | N/A | at build | brief.md:472; SDK, CLI and images own startup totals (profiling.md:267). |
| N5 | N/A | at build | brief.md:473; no cache or edit orchestration in tree. |
| N6 | FAIL | at build | brief.md:474,610 validates neither nonzero samples nor their gate-run origin. Finding 15. |
| N7 | FAIL | at build | brief.md:475 requires off_cpu_ns for both points but I11 accepts absent meter data. Finding 8. |
| N8 | FAIL | at build | brief.md:476 specifies calls/cpu/self/wall; checks/profiling.py:363–371 skips missing tree rows. Finding 8. |
| N9 | FAIL | at build | brief.md:477 requires the latency quantiles and maximum for each point; no per-point clock coverage check. Finding 8. |
| N10 | N/A | at build | brief.md:478; tree runs on a worker but creates and schedules none. |
| N11 | FAIL | at build | brief.md:479 names P12; :610 profiles the bench without the required zero-file run (profiling.md:275). Finding 7. |
| N12 | PASS | before build | brief.md:58,593,603–605 specifies PRICE_BY_CRATE=1 for five workloads with +0.2%/below-floor acceptance; PERF matrix profiling.md:333. |
| N13 | FAIL | at build | brief.md:481 requires inclusive instructions plus calls per point. I11 does not require either point's counts row. Finding 8. |
| N14 | PASS | at build | brief.md:482 and profiling.md:335 assign simulated cache misses by crate to the observer profile. |
| N15 | PASS | at build | brief.md:483 and profiling.md:336 name simulated branch misses in the same profile. |
| N16 | FAIL | at build | brief.md:484,515 specifies cycles/IPC or unsupported, but the hardware reading for each named point may be absent. Finding 8. |
| N17 | PASS | at build | brief.md:485 and profiling.md:338 assign the crate's peak RSS; gate RSS is informational. |
| N18 | PASS | at build | brief.md:61,486 names peak heap and judges the heap cells against the contemporaneous NF. |
| N19 | PASS | at build | brief.md:487 requires P20 heap attributed to the library at peak. |
| N20 | FAIL | at build | brief.md:488,606–608 specifies P21 and G3, but I11 does not require allocs at both points. Finding 8. |
| N21 | FAIL | at build | brief.md:489 requires P22; the alloc_bytes row can be absent at either point. Finding 8. |
| N22 | FAIL | before build | tests.tsv:15 explicitly accepts growth below a factor of two. Finding 2. |
| N23 | PASS | before build | tests.tsv:26 names seven read-in-place calls, zero allocations/owned cells, both sizes and separately warmed keyed reads. |
| N24 | N/A | before build | brief.md:492; no retained answer beyond a run. |
| N25 | PASS | at build | brief.md:493,610 and profiling.md:289 specify the minor/major page-fault observer for the bench. |
| N26 | PASS | at build | brief.md:494,610 and profiling.md:290 specify voluntary/involuntary context switches. |
| N27 | PASS | at build | brief.md:495,610 and profiling.md:291 require CPU migrations. |
| N28 | PASS | at build | brief.md:496 expects zero P29 syscalls; checks/profiling.py:361–362 tests zero for no-I/O crates. |
| N29 | PASS | at build | brief.md:497 expects zero P30 file bytes; same zero check at checks/profiling.py:361–362. |
| N30 | N/A | at build | brief.md:498; no kept-record store or store-byte seed belongs to tree. |
| N31 | N/A | before build | brief.md:341,499; no session keys fed by tree. |
| N32 | N/A | before build | brief.md:500; syntax positions are not executor node-run counters. |
| N33 | N/A | at build | spec.md:540–541; reset and fill produce no relation rows. |
| N34 | N/A | at build | brief.md:325–337; placement outcomes are per finding row. The two measured points have no outcome branch (profiling.md P35 tree cell). |
| N35 | PASS | before build | brief.md:342–352,383 identifies performance/tree, both sizes and three growth measures; profiling.md:407 specifies paired references and lock family. |
| N36 | PASS | before build | moves.tsv:77 enumerates 19+6 reads, 12 writes and two Locate methods, with aggregate benches; brief.md:342–352 uses the public values and Off constructor. |
| N37 | N/A | before build | brief.md:505; tree does not compile or verify rules. |
| N38 | FAIL | at build | brief.md:506 expects build P39 but I10 collects run data only. Finding 7. |
| N39 | FAIL | at build | brief.md:507 expects build P40 but I11 never joins the build profile. Finding 7. |
| N40 | FAIL | at build | brief.md:508,612 requires clock rows and Off silence; the checker can skip every tree row. Finding 8. |
| N41 | FAIL | at build | brief.md:509,612 requires two allocations rows; absent metered evidence is accepted. Finding 8. |
| N42 | FAIL | at build | tests.tsv:27 exercises both points on a recorder; brief.md:510,612 lacks the check of actual counts rows at both points. Finding 8. |
| N43 | FAIL | at build | brief.md:511 requires a span per point; :610–613 never checks those named spans. Finding 8. |
| N44 | FAIL | at build | brief.md:512 requires point-limited instruction traces; :610–613 never verifies their boundaries. Finding 8. |
| N45 | FAIL | at build | brief.md:513 requires point markers in a metered perf run; :610–613 checks only the Off crate profile. Finding 8. |
| N46 | FAIL | at build | brief.md:514 requires live bytes/blocks at both points; omitted heap rows pass the tool check. Finding 8. |
| N47 | FAIL | at build | brief.md:515 requires per-point hardware or unsupported; absence can pass. Finding 8. |
| N48 | N/A | at build | brief.md:341,516; no old run counter read or printed here. Image composition is tested at its owner. |
| N49 | PASS | at build | api.txt:322–324 injects generic Instruments; brief.md:319–324 covers the per-element values. |
| N50 | PASS | before build | api.txt:306–310 and brief.md:325–328 name the two typed points, stable names and conversion. |
| N51 | PASS | before build | brief.md:329–337 excludes per-element reads, writes, probes and per-row placing. The fill's point encloses the scan. |
| N52 | PASS | before build | brief.md:338–340 and spec.md:523–527 correspond to generic TreeRead/Locate consumers and injected Instruments; private numbering is per element. |
| N53 | PASS | at build | brief.md:634 forbids local timers/tools; sheet.md:525–530 has only measure/table and memchr in production. |
| N54 | PASS | before build | brief.md:522,593–595 specifies Off and G1; gate-nocopy.md:87,90–92 and benchmarks/brief.md:787–792 specify image checks. |
| N55 | N/A | before build | brief.md:353; no per-step measuring point. |
| N56 | PASS | before build | brief.md:319–358,596–598 has each PROFILE field and expected command outcome. Frozen profiling static/workorders clean; findings 7–8 judge the commands' substance. |
| N57 | PASS | before build | sheet.md:525 equals brief.md:354 for measure and table. Frozen graph and profiling static clean. |
| N58 | PASS | before build | api.txt:306–325 lists typed points and generic Instruments without a ledger, Meter, Timed wrapper or Env Profile slot. Frozen profiling static clean. |
| N59 | FAIL | at build | brief.md:610–613 has no build-profile join or run profile input. Finding 7. |
