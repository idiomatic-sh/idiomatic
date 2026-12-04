# QA: edges/sdk

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 17 blocking findings. Full review with every finding:
`build/codex/review3/sdk.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.22`.

Counts: 78 PASS, 30 FAIL, 8 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (11): A7, C1, E3, I3, I4, K1, K4, M5, N36, N54, N56
- Failing lines checked at the build (19): N6, N7, N8, N9, N13, N16, N20, N21, N38, N39, N40, N41, N42, N43, N44, N45,
  N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | edges/sdk/api.txt:76,218,226,282 separate the entries, single port, and empty factory section. |
| A2 | PASS | at build | edges/sdk/api.txt:77-95,180-194 and edges/sdk/spec.md:75-77 give the entries, their construction choices and the operator spelling used to render a validated report. The aliases name the caller vocabulary. |
| A3 | PASS | before build | edges/sdk/api.txt:219-224 declares the SDK’s extra cache requirements locally; lint declares the inherited lookup/keep at inbound/lint/api.txt:204-206. |
| A4 | PASS | before build | edges/sdk/fit.rs:972-998 implements both public storage traits for an external wrapper and hands it to new. Recorded stub compile passed. |
| A5 | PASS | before build | edges/sdk/api.txt:50-53 hides the measured wrapper, edges/sdk/brief.md:148,171-175 keeps the field and wiring crate-local, and edges/sdk/tests.tsv:72 probes withdrawn prepare. |
| A6 | PASS | at build | edges/sdk/moves.tsv:39-41 and edges/sdk/sheet.md:494-512 place concrete store/report/engine creation at the edge; the public selectors are caller inputs (api.txt:227). |
| A7 | FAIL | before build | edges/sdk/check-aliases.py:59-84 does not establish the full paths of SDK-owned free entries. Finding 13. |
| B1 | PASS | before build | edges/sdk/api.txt:76-224 contains no public Option; frozen check-plain clean. |
| B2 | PASS | before build | edges/sdk/api.txt:84-95 uses WorkerCount, NonZeroUsize and PathBuf; no bare primitive signature flagged by frozen check-plain. |
| B3 | PASS | before build | edges/sdk/api.txt:96-179,182-216 identifies the alias owners; frozen check-types clean. |
| B4 | PASS | before build | edges/sdk/spec.md:134-140 explains the two opaque handles and the one visible Workers field. No SDK-owned public enum; re-export fields/variants live on their defining listings. Recorded stub compile passed. |
| B5 | PASS | before build | edges/sdk/api.txt:78-94,180-181,222-224 crosses with requests, finished reports, scheduler and store choices. The public answer’s heading/row vocabulary describes the result. |
| C1 | FAIL | before build | inbound/lint/api.txt:275 and edges/sdk/fit.rs:631-650 hide the needed listing dependency behind a later budget-dependent construction. Finding 2. |
| C2 | PASS | before build | edges/sdk/api.txt:78-80,223-224 takes no worker store on a method. check-di.py run against S, no output. |
| C3 | PASS | before build | edges/sdk/api.txt:78,180-181,223-224 acts on the batch, query, root or worker count; no per-element worker state escapes. |
| C4 | PASS | before build | edges/sdk/fit.rs:59-147 gives each composed form-B service its environment, with the kit, budget and concrete corpus parameters. Long-lived handles erased at the edge are crossed per call. |
| C5 | PASS | at build | edges/sdk/fit.rs:180-195 crosses the boxed lint implementation once for a nonempty list. edges/sdk/fit.rs:534-550 returns concrete corpus adapters. |
| C6 | PASS | at build | edges/sdk/api.txt:229-270 and PATTERN.md:341 identify the edge as the concrete composition site. |
| C7 | PASS | before build | edges/sdk/tests.tsv:71,74 drives the scheduler and batch forwarding through fakes; edges/sdk/fit.rs:972-986 demonstrates a small caller store. |
| D1 | PASS | before build | PATTERN.md:269 and tm-entries.md:242-243 assign the SDK resource pattern at the new edge path. |
| D2 | PASS | before build | edges/sdk/sheet.md:418-442 gives the resource tree and crate-private wiring modules. check-files.py run on S, no output; its edge resource exception is at checks/check-files.py:31. |
| D3 | N/A | before build | edges/sdk/spec.md:92-95 describes private implementations for other crates’ ports; PATTERN.md:269 assigns the edge resource pattern. |
| D4 | PASS | at build | edges/sdk/brief.md:130-190 names specific resource roles and files; Tastemaker is required on the built tree at :656. Source-file lengths await implementation. |
| D5 | PASS | before build | edges/sdk/sheet.md:725 and edges/sdk/brief.md:395 explicitly include measure and the same composing dependencies. Frozen check-graph clean. |
| E1 | PASS | before build | tm-entries.md:963 closes both SDK violations V69 and V88. |
| E2 | PASS | before build | tm-entries.md:242-245 places crate-sdk, the sdk spec, allowlist and public-api template on the new path. |
| E3 | FAIL | before build | tm-entries.md:314 still requires two withdrawn SDK paths. Finding 7. |
| E4 | PASS | before build | tm-entries.md:438,470,480-481,760,815-817 gives placement and intent for environment, static dispatch, copy, test-feature and SDK/tool rules. |
| F1 | PASS | before build | edges/sdk/brief.md:447-455 maps live rows 2,17,52,54 to the kept-run choice, batch, synchronous publication and worker-store composition. Rows 6/10 are relocated; 13 parked. |
| F2 | PASS | at build | edges/sdk/fit.rs:188-196 forwards the owned request and finished answer once; no cell reader, cursor materialization or per-cell dispatch in the SDK path. |
| F3 | PASS | before build | edges/sdk/tests.tsv:74 requires one lint crossing and no request/report copy. edges/sdk/brief.md:391 assigns hot-path allocation proof to lint. |
| F4 | PASS | at build | edges/sdk/brief.md:81-96,336-338 identifies cell floors, same-window medians, G1 and the shared Root gain; gate-nocopy.md:87 applies the below-1% exception per workload. |
| G1 | PASS | before build | benchmarks/sheet.md:410-421 and benchmarks/moves.tsv:532,1074 consume the listed query, store, pool, language and report APIs. The exact store calls there fit edges/sdk/api.txt:85-94; the stale summary is note 16. |
| G2 | PASS | before build | edges/sdk/moves.tsv:41 and inbound/lint/api.txt:254-258 provide the shared tally writer and node-event adapter. benchmarks/brief.md:356,442 assigns the actual image and process test. |
| H1 | PASS | before build | edges/sdk/sheet.md:27 says “The composed calls a user of Ryo makes.” |
| H2 | PASS | before build | edges/sdk/brief.md:447-455 assigns admission, hash, worker memory and store algorithms to their owners; the SDK controls only composition. |
| I1 | PASS | before build | Frozen check-workorders clean. edges/sdk/brief.md:625-632,654-663 names the operator and expected result for each gate. Executability is checked separately below. |
| I2 | PASS | before build | edges/sdk/moves.tsv:3-122 has 120 rows. Read all 104 distinct non-placeholder revision/path pairs with git show; every listed range is in bounds. Frozen coverage clean. |
| I3 | FAIL | before build | edges/sdk/tests.tsv:85-88 substitutes changing a build for changing provider behavior under one build, and :69,73 require unavailable fixture wiring. Findings 1,6,17. |
| I4 | FAIL | before build | edges/sdk/brief.md:660-661 cannot meet the stated outputs postcondition from the artifacts it generates; :670 permits an empty symbol table. Findings 9,10. |
| I5 | PASS | before build | The recorded all-target/all-feature workspace compile passed for all 32 packages with zero warnings. The missing operations in the composed behavior are findings 1-6 and 17. |
| J1 | PASS | before build | Frozen check-quotes clean; e.g. edges/sdk/sheet.md:107 matches the Linter::new declaration in build 139’s SDK lint/entry.rs:18. |
| J2 | PASS | before build | Frozen check-ledger clean. edges/sdk/api.txt:45-48,262-269 trace the moved rows error, store and scheduler interfaces. |
| J3 | PASS | before build | edges/sdk/spec.md:52-95,100-143 summarizes the actual entry arguments, report selections, port methods and opaque handles of edges/sdk/api.txt:77-95,180-224. |
| K1 | FAIL | before build | dataflow.dot:964-966 omits the report factory builds in edges/sdk/moves.tsv:41. Finding 8. |
| K2 | PASS | before build | Frozen dataflow.py clean on its checked graph properties; edges/sdk/api.txt:234-242 names the rows, validation and grouped-load steps. K1 compares the graph to the actual composition independently. |
| K3 | PASS | before build | Recorded 32-package cold composition check 0/0; checks/dataflow_paths.py:194-202 connects the store, SDK constructor and cold/warm batch calls. |
| K4 | FAIL | before build | edges/sdk/fit.rs:866-871 compiles conversions but skips the prescribed From<Workers> body that uses a private constructor; :631-650 type-checks wiring without exercising the required walk-before-budget sequence. Findings 2,5. |
| L1 | PASS | at build | Frozen leaks clean; edges/sdk/brief.md:625-630 and edges/sdk/sheet.md:623-625 distinguish production composition from a dev-only test language. |
| L2 | PASS | before build | edges/sdk/tests.tsv:110-111 requires neutral construct examples; frozen leaks clean. |
| L3 | PASS | before build | edges/sdk/fit.rs:797-813 reads named declarations from the registered walk and preserves their column kinds. No language relation literal is selected by the SDK. |
| L4 | PASS | before build | edges/sdk/moves.tsv:114 transfers the pack-reading oracle to tools/benchmark. Frozen leaks and check-graph clean. |
| M1 | PASS | before build | edges/sdk/fit.rs:797-813 consumes open-ended named schemas through each connection, including user-defined shapes. |
| M2 | PASS | before build | edges/sdk/spec.md:80-95 delegates providers and validation; SDK accepts language connections without making the source of their facts part of its signature. |
| M3 | PASS | before build | edges/sdk/api.txt:96-103,170 and edges/sdk/fit.rs:499-521 carry project authority, inventory and cross-file population/spread. |
| M4 | PASS | before build | edges/sdk/api.txt:78 passes a whole list of whole requests behind one trait; an earlier project pass fits behind this boundary. |
| M5 | FAIL | before build | edges/sdk/fit.rs:447-454 drops a semantic input to replay, the provider’s configuration. Finding 1. |
| N1 | PASS | at build | P1-wall is in the SDK matrix, with the same-window wall gate at edges/sdk/brief.md:88-96. |
| N2 | PASS | at build | P2-cpu is attributed to the SDK and CPU cells are held to the reference medians at edges/sdk/brief.md:88-96. |
| N3 | PASS | before build | edges/sdk/brief.md:415,438-441 and profiling.md:253 assign phase clocks to the measuring adapter and measuring images. |
| N4 | PASS | at build | edges/sdk/brief.md:86,94-96 and benchmarks/brief.md:356 cover the startup window and HARNESS_STARTUP keys. |
| N5 | PASS | at build | edges/sdk/brief.md:87,94-96 specifies warm and one-edit CPU/wall cells, including the edit reference. |
| N6 | FAIL | at build | edges/sdk/brief.md:560 only requires presence; checks/profiling.py:357-362 accepts zero samples. Require a positive SDK sample count for the run. See finding 20. |
| N7 | FAIL | at build | edges/sdk/brief.md:561 requires off_cpu_ns. Finding 12 shows why the acceptance command cannot establish it for both points. |
| N8 | FAIL | at build | edges/sdk/brief.md:562 requires calls, CPU, self and wall clocks per point; absent clock rows pass the point check (finding 12). |
| N9 | FAIL | at build | edges/sdk/brief.md:563 names p50/p90/p99/max. A missing point with no latency row escapes the check (finding 12). |
| N10 | N/A | at build | profiling.md:331 assigns worker utilisation elsewhere; the SDK holds the scheduler handle and does not run the worker pool. |
| N11 | PASS | at build | edges/sdk/brief.md:565 and profiling.md:332 require the zero-file P12-startup-ir series. |
| N12 | PASS | before build | edges/sdk/brief.md:677 runs PRICE_BY_CRATE for fastapi, dagster, hono, ripgrep and root; gate-nocopy.md:87 defines the small-crate floor. |
| N13 | FAIL | at build | edges/sdk/brief.md:567 names P14 and checks/profiling.py:322 defines the counts keys. No evidence is required for a missing point’s calls (finding 12). |
| N14 | PASS | at build | edges/sdk/brief.md:568 and profiling.md:335 require per-library P15 instruction/data/last-level cache misses. |
| N15 | PASS | at build | edges/sdk/brief.md:569 and profiling.md:336 require SDK P16 branch misses. |
| N16 | FAIL | at build | edges/sdk/brief.md:570 and checks/profiling.py:357-359 allow unsupported. The point half of the hardware evidence can be absent (finding 12). |
| N17 | PASS | at build | edges/sdk/brief.md:571 and profiling.md:338 specify peak RSS and the informational run cells. |
| N18 | PASS | at build | edges/sdk/brief.md:572,88 requires P19-peak-heap and same-window heap cells. |
| N19 | PASS | at build | edges/sdk/brief.md:573 and profiling.md:340 assign P20 heap-at-peak by library. |
| N20 | FAIL | at build | edges/sdk/brief.md:679 covers G3, but SDK allocs per point are unchecked when meter rows are absent (finding 12). |
| N21 | FAIL | at build | edges/sdk/brief.md:575 requires P22-alloc-bytes; the point allocation byte records can be missing (finding 12). |
| N22 | N/A | before build | edges/sdk/brief.md:391,576 and profiling.md:343 assign per-file N/4N allocation to the implementation below the batch boundary. |
| N23 | N/A | before build | edges/sdk/brief.md:577 and profiling.md:344 exclude the SDK from raw cell crossings. |
| N24 | N/A | before build | edges/sdk/brief.md:578 and profiling.md:345 put retained-answer bytes in execute. |
| N25 | PASS | at build | edges/sdk/brief.md:579 and profiling.md:286 require the native bench’s minor and major faults. |
| N26 | PASS | at build | edges/sdk/brief.md:580 and profiling.md:287 assign voluntary and involuntary context switches to the bench observer. |
| N27 | PASS | at build | edges/sdk/brief.md:581 and profiling.md:288 assign CPU migrations to the bench observer. |
| N28 | PASS | at build | edges/sdk/brief.md:582 specifies the P29 syscall profile by library; the SDK is an edge. |
| N29 | PASS | at build | edges/sdk/brief.md:583 requires P30 file bytes attributed by library. |
| N30 | N/A | at build | edges/sdk/brief.md:584 and profiling.md:351 assign physical kept-store size to cache, not the SDK selecting it. |
| N31 | PASS | before build | edges/sdk/brief.md:585, inbound/lint/moves.tsv:18 and benchmarks/brief.md:442 retain tally production, shared writer and process-contract verification. |
| N32 | PASS | before build | edges/sdk/brief.md:586 and inbound/lint/api.txt:258 preserve the node report choice for the benchmark subscriber and the run event. |
| N33 | PASS | at build | edges/sdk/fit.rs:188-195 and edges/sdk/tests.tsv:70 supply and test requests in and answers out; raw row-making belongs below the SDK. |
| N34 | PASS | at build | edges/sdk/brief.md:588 assigns refusal/run outcomes to lint; the edge forwards them and has no distinct domain outcome. |
| N35 | PASS | before build | edges/sdk/brief.md:418-421 specifies N/4N and all three growth figures; profiling.md:407 assigns the lock family. |
| N36 | FAIL | before build | edges/sdk/brief.md:418 enumerates only four operations, omitting query::operator_word. Finding 11. |
| N37 | N/A | before build | edges/sdk/brief.md:591 and profiling.md:358 assign rule compilation and case timings to lower crates and benchmarks. |
| N38 | FAIL | at build | edges/sdk/brief.md:660-661 cannot supply build-only P39; profiling.md:408 and benchmarks/verify.py:125 name its source. Finding 9. |
| N39 | FAIL | at build | edges/sdk/brief.md:660-661 likewise lacks the build-only P40 compile-time input. Finding 9. |
| N40 | FAIL | at build | edges/sdk/brief.md:594 expects a clock record at both points and none off. checks/profiling.py:363 accepts no capture. Finding 12. |
| N41 | FAIL | at build | edges/sdk/brief.md:595 expects allocation records per point; the missing-tool/point case is not rejected. Finding 12. |
| N42 | FAIL | at build | edges/sdk/tests.tsv:70 supplies the recording fixture; real metered counts at both points are unverified by the specified acceptance predicate. Finding 12. |
| N43 | FAIL | at build | edges/sdk/brief.md:597 requires a trace span per point; a missing SDK trace passes the point check. Finding 12. |
| N44 | FAIL | at build | edges/sdk/brief.md:598 names Callgrind collection but no point-specific artifact is required by I8. Finding 12. |
| N45 | FAIL | at build | edges/sdk/brief.md:599 requires perf markers; neither marker must exist for the I8 predicate. Finding 12. |
| N46 | FAIL | at build | edges/sdk/brief.md:600 requires live bytes/blocks per point; a missing heap capture passes the meter part of I8. Finding 12. |
| N47 | FAIL | at build | edges/sdk/brief.md:601 permits unsupported hardware, but absent records are also accepted. Finding 12. |
| N48 | PASS | at build | edges/sdk/brief.md:438-441,602 and profiling.md:253 place clocks in the metered twins with run counters. benchmarks/verify.py:69 onward checks the plain/measuring distinction. |
| N49 | PASS | at build | edges/sdk/api.txt:80,85-86,90-91 passes generic instruments to instrumented construction; the default edge composes Off (profiling.md:119-123). Recorded static check clean. |
| N50 | PASS | before build | edges/sdk/fit.rs:155-167 and edges/sdk/brief.md:400-405 define the two private typed points and stable names. Recorded static check clean. |
| N51 | PASS | before build | edges/sdk/fit.rs:185-195 wraps the whole nonempty call; edges/sdk/brief.md:405-408 specifies no per-element point. |
| N52 | PASS | before build | edges/sdk/spec.md:293-298 and edges/sdk/brief.md:409-415 identify store, pool, report, kit and delegated services. Actual worker-store substitution still fails the required seam test (finding 6). |
| N53 | PASS | at build | edges/sdk/brief.md:422-423,489-490 confines SDK measuring to its injected kit. No real tool appears on the listing. |
| N54 | FAIL | before build | edges/sdk/brief.md:670-674 can certify stripped binaries without evidence. Finding 10. |
| N55 | N/A | before build | edges/sdk/brief.md:421 has no per-step point; its two points surround construction and a batch. |
| N56 | FAIL | before build | edges/sdk/brief.md:394-436 contains the PROFILE headings, but its DONE WHEN output check lacks build evidence and its command block splits commands into prose. Finding 9. |
| N57 | PASS | before build | edges/sdk/sheet.md:725 and edges/sdk/brief.md:395 both list measure. Recorded check-graph and profiling static clean. |
| N58 | PASS | before build | edges/sdk/api.txt:76-226 contains no withdrawn ledger, timed wrapper, metering port, or profile environment. Recorded profiling static clean. |
| N59 | FAIL | at build | edges/sdk/brief.md:660-661 checks only the bench run directory. It joins neither build data nor metered point evidence and does not check the run profile here. Findings 9 and 12. |
