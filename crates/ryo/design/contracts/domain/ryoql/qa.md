# QA: domain/ryoql

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 19 blocking findings. Full review with every finding:
`build/codex/review3/ryoql.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.7`.

Counts: 81 PASS, 19 FAIL, 16 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (12): A7, F1, I1, I2, I3, I4, K1, K4, L2, N36, N50, N56
- Failing lines checked at the build (7): A2, D4, N6, N34, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:23,357,370,405 delimit the three public sections and retirements; counted 248 public item/impl lines. |
| A2 | FAIL | at build | tests.tsv:43 omits summary from the four-method Check contract. Finding 1. |
| A3 | PASS | before build | api.txt:358–361 declares Syntax where Parse and Check consume it. The shared instrument and catalog ports belong to their providers. |
| A4 | PASS | before build | api.txt:197–211,237–241,363–367 supply ids, source views, parse result fields and constructible errors. fit.rs:42–86 implements all four Syntax methods externally. |
| A5 | PASS | before build | api.txt:405–465 records removals and reasons for private parser spellings, helpers and replaced interfaces. Test-only surface is identified at :491. Recorded stub visibility check. |
| A6 | PASS | at build | api.txt:372,379,386 give one constructor each; dataflow.dot:1477,1495,1527,1545 show edge construction. |
| A7 | FAIL | before build | api.txt:256,258 and checks/listing-diff.py:183; two derivable impls escape the stated comparison. Finding 2. |
| B1 | PASS | before build | Recorded check-plain. api.txt:182,202,251,291 use named alternatives and :276–279 split the two check forms. |
| B2 | PASS | before build | Recorded check-plain. api.txt:36–48,153–156 use named vocabulary and the permitted paired primitive conversions and const makers (checks/check-plain.py:155–162). |
| B3 | PASS | before build | Recorded check-types; api.txt:65,115,295–303 reuse table names, operators’ alias/scope/name types and the common observation vocabulary. |
| B4 | PASS | before build | api.txt:53–77,90–152,283–332 give exposed fields and variants; the intentionally opaque shared values have usable makers/readers at :263–272. Recorded stub. |
| B5 | PASS | before build | api.txt:94,102–106 describes columns in the written SELECT clause; :286 is a declaration schema. Neither exposes physical cell layout. |
| C1 | PASS | before build | api.txt:372,379,386 take the kit, syntax and applicable catalogs once. No internal winnow factory or catalog service construction required. |
| C2 | PASS | before build | api.txt:244–246,276–288,363–367 have no store or store factory; check-di clean. |
| C3 | PASS | before build | api.txt:244–246 takes the catalog or texts acted upon; :279 lends previously parsed modules, :281 the query and word. |
| C4 | PASS | before build | api.txt:371–403; two form-B markers with bounded associated collaborators, Parse form A as PATTERN.md:311 specifies. |
| C5 | PASS | at build | api.txt:374,382,389 implement the three traits using generic static collaborators; brief.md:405 uses the targeted rule. |
| C6 | PASS | at build | brief.md:245–247 and edges/sdk/fit.rs:62,91 place the concrete choices at composition. The test probe composes a fixture separately. |
| C7 | PASS | before build | tests.tsv:41–43 drives Check and Parse through fakes; fit.rs:42,92 show independent implementations. Missing shared contract cases are A2/I3. |
| D1 | PASS | before build | tm-entries.md:125–127 configures idiomatic.arch/domain; brief.md:99–109 shows the domain concept structure. |
| D2 | PASS | before build | check-files clean; sheet.md:470–540 and moves.tsv:190–195 specify the role files, with module files beside their directories. |
| D3 | PASS | before build | spec.md:575; private front concepts have interface and service, Syntax acts on caller-supplied text. No filesystem I/O in production. |
| D4 | FAIL | at build | moves.tsv:194 designates one test file for the source already over 790 lines; BUILD.md:379 caps it at 400. Finding 3. |
| D5 | PASS | before build | sheet.md:678 equals brief.md:316, allowing table, relations, operators and measure. Recorded check-graph. |
| E1 | PASS | before build | tm-entries.md:950,965 close the crate and factory rows. Note 17. |
| E2 | PASS | before build | tm-entries.md:125–127 contains both aliases and their correct destination. Note 16. |
| E3 | PASS | before build | tm-entries.md:304–305 retarget the parser/grammar inventory and relation lookup rule to the new owners. |
| E4 | PASS | before build | tm-entries.md:408,418,481,493,758,847 provide environment placement, test-only features, cell copies, direct lint dependency rule and instrument rule scope; brief.md:374–382 lists enforcement. |
| F1 | FAIL | before build | sheet.md:638–645 maps rows 40,8,10,1,45,13 and parse-once to Syntax, Parse, shared products and borrowed catalog access. The repeated producer work is retired under mechanisms.md:149 and upgrades.md:159. The listed backing comparison loses the indexed lookup supporting row 10; finding 22. |
| F2 | N/A | at build | sheet.md:680,704; operates on declarations and ASTs, never a store cell. |
| F3 | N/A | before build | brief.md:363; no hot data crossing. tests.tsv:144 separately budgets standalone query construction. |
| F4 | PASS | at build | brief.md:52–62 gives eight startup cells, concurrent reference window, medians of three, per-cell nf139 and G1; :338–341 assigns the admission and preparation upgrades to callers. Compare gate-outcome.md:613 and gate-nocopy.md:87. |
| G1 | PASS | before build | benchmarks/sheet.md:410,416 and benchmarks/fit.rs:50,101 exercise the SDK re-exports and both text constructors. brief.md:355–359 keeps the parity, oracle, workload and per-rule timing paths. |
| G2 | N/A | before build | brief.md:422; RyoQL owns no gate stderr key or tracing event from build 139. X/lower.rs:35 is the discarded fragment loop; the actual module parse returns its error at X/check_session/query.rs:93. |
| H1 | PASS | before build | spec.md:12–17 defines one responsibility, reading RyoQL. |
| H2 | PASS | before build | levers.md:177 and spec.md:534; parser replacement is internal behind Syntax. |
| I1 | FAIL | before build | Literal workorder script recorded clean, but moves.tsv:16,18 conflicts with :43,62 about private interfaces. Finding 14. |
| I2 | FAIL | before build | 272 data rows at moves.tsv:3–274. Read all 195 distinct literal source blobs, checked every numeric range against its length and expanded :263 to both rule assets. Recorded coverage clean, but in-range slices misplace complete items and derives; finding 20. |
| I3 | FAIL | before build | tests.tsv:3–10,43,55,143: fixtures must be ported and old expectations assigned to the right error layer. Findings 1,4,12. The historical 97 named rows do exist. |
| I4 | FAIL | before build | brief.md:531 would match domain/plan/api.txt:290 in the published product. Finding 5. |
| I5 | PASS | before build | Recorded 32-package all-target, all-feature stub workspace, 0 errors/0 warnings; the public signatures can coexist. The real test move instructions fail separately at I3. |
| J1 | PASS | before build | Recorded check-quotes; e.g. sheet.md:348 matches 2a207464c:Q/domain/kind_check/location.rs:34. |
| J2 | PASS | before build | Recorded check-ledger; api.txt:447–454,478–488 give the dispositions of the old catalog, syntax, compile and typecheck interfaces. |
| J3 | PASS | before build | brief.md:9–12 and sheet.md:6–14 summarize the two public concepts, internal parser port, callers and ownership split reflected at api.txt:242,274,361. |
| K1 | FAIL | before build | dataflow.dot:456–467,810–812,1062–1066,1184–1187,1255–1257 have the nodes, calls, factory and service implements edges; the SDK env implements edges are missing. Finding 6. |
| K2 | PASS | before build | Recorded dataflow.py clean; edges at dataflow.dot:1080,1347 connect output to callers. Its reachability check accepts one implementation of an env. |
| K3 | PASS | before build | Recorded composition probe passed cold with warnings denied, including Parse/Check use at composition. |
| K4 | FAIL | before build | fit.rs:42,92,175,184,298,348,379 provide type-checked products, construction and lookups; :145,241,364 miss the required specific source lines. Finding 13. |
| L1 | PASS | at build | Recorded leaks check; moves.tsv:194–195 replace the old language-specific fragment path and example kinds. Engine grammar terms denote RyoQL syntax. |
| L2 | FAIL | before build | tests.tsv:141–142 imports benchmark rule codes through historical case inputs. Finding 7. |
| L3 | PASS | before build | spec.md:29, api.txt:285–286 and domain/relations/api.txt:53 support language declarations by name; generic RyoQL operators and the built-in relation catalog retain their defined owners. |
| L4 | PASS | before build | sheet.md:678, benchmarks/sheet.md:69; pack fixtures stay in the tool/language benchmark trees. RyoQL consumes text supplied to it. |
| M1 | PASS | before build | api.txt:285–286 admits new named schemas using table cell kinds without a new enum arm per relation. |
| M2 | PASS | before build | spec.md:29, api.txt:285; checking takes schemas with no dependency on how their rows are filled. |
| M3 | PASS | before build | api.txt:295 carries StepScope, including CrossFile (domain/operators/api.txt:52). No file-bound relation handle is needed. |
| M4 | PASS | before build | spec.md:52 and PATTERN.md:429; checks run on request inputs and impose no execution phase order on providers. |
| M5 | PASS | before build | api.txt:53–77,94–151 retain AST structure, occurrences, origins, parameters and filters; :283 retains named input schemas, observation bindings and linked program. The collision regression is an answer-order defect, finding 11. |
| N1 | PASS | at build | brief.md:445. P1-wall in crate profile, wall1/wall10 via the shared same-window bar (spec.md:513). |
| N2 | PASS | at build | brief.md:446. P2-cpu in crate profile; run CPU at 1/10 workers under the same rule. |
| N3 | N/A | before build | brief.md:447. No named CHECK_SESSION phase clock produced here; kit points measure internal check phases. |
| N4 | N/A | at build | brief.md:448. Startup process/keys owned by SDK, CLI and images; parsing contributes to their timing. |
| N5 | N/A | at build | brief.md:449. Warm/edit lifecycle belongs to cache, lint, SDK and images. |
| N6 | FAIL | at build | brief.md:450. The stated presence check accepts zero samples; finding 19. |
| N7 | PASS | at build | brief.md:451. Metered clock rows require off_cpu_ns for the RyoqlPoint entries. |
| N8 | PASS | at build | brief.md:452. Clock rows specify calls, CPU, self CPU and wall time; spec.md:545 lists the existing points. |
| N9 | PASS | at build | brief.md:453. The clock adapter supplies p50/p90/p99/max for those calls. |
| N10 | N/A | at build | brief.md:454. No worker creation or exit accounting in this crate. |
| N11 | PASS | at build | brief.md:455. Zero-file run includes the library's startup Ir. |
| N12 | PASS | before build | brief.md:456. G1 explicitly prices the five workloads with PRICE_BY_CRATE=1 at brief.md:554–557. |
| N13 | PASS | at build | brief.md:457. Inclusive Ir and per-point call counts specified. |
| N14 | PASS | at build | brief.md:458. Collector cache simulation specifies P15 misses including instruction, data and last-level counts (profiling.md:278). |
| N15 | PASS | at build | brief.md:459. Collector branch simulation requires P16 branch misses. |
| N16 | PASS | at build | brief.md:460. Cycles/IPC on supported hosts; unsupported marker elsewhere. |
| N17 | PASS | at build | brief.md:461. P18 RSS and informational run cells; shared collector and gate. |
| N18 | PASS | at build | brief.md:462. P19 heap and G2 per-workload beyond noise, brief.md:55. |
| N19 | PASS | at build | brief.md:463. P20 allocation sites attributed by crate at peak. |
| N20 | PASS | at build | brief.md:464. P21 calls plus allocs per point, G3 baseline at brief.md:558–560. |
| N21 | PASS | at build | brief.md:465. P22 allocated bytes plus per-point alloc_bytes. |
| N22 | N/A | before build | brief.md:466. Per request/load, no per-file allocation loop; profiling.md:378. |
| N23 | N/A | before build | brief.md:467. AST terms and schemas contain no live cells to cross. |
| N24 | N/A | before build | brief.md:468. No retained execution answers; inputs/outputs owned by caller. |
| N25 | PASS | at build | brief.md:469. Bench requests minor and major faults under the native observer. |
| N26 | PASS | at build | brief.md:470. Bench requests voluntary and involuntary context switches. |
| N27 | PASS | at build | brief.md:471. Bench requests migrations. |
| N28 | PASS | at build | brief.md:472. Runtime syscall attribution requires zero for domain; checks/profiling.py:361. |
| N29 | PASS | at build | brief.md:473. No domain file I/O; runtime bytes must be zero, checks/profiling.py:361. |
| N30 | N/A | at build | brief.md:474. No persistent record store. |
| N31 | N/A | before build | brief.md:475. No session, admission, unanswered or round keys produced here. |
| N32 | N/A | before build | brief.md:476. No executed plan nodes or node-run counter. |
| N33 | N/A | at build | brief.md:477. P34 is n for rql at profiling.md:354. spec.md:547–548 additionally specifies module and rule counts. |
| N34 | FAIL | at build | brief.md:478. Check successes and refusals leave the same point with no outcome; finding 8. |
| N35 | PASS | before build | brief.md:479. Normalized N and 4N and growth formula in brief.md:311–314 and performance/ryoql lock at :355. |
| N36 | FAIL | before build | brief.md:480. Three generic workloads do not exercise every entry; finding 10. |
| N37 | PASS | before build | brief.md:481. Rule verification compile-ms/max-case-ms/total-ms via brief.md:357 and benchmarks/sheet.md:653. |
| N38 | FAIL | at build | brief.md:482. Build-only P39 missing from the local I13 input; finding 18. |
| N39 | FAIL | at build | brief.md:483. Build-only P40 missing from the local I13 input; finding 18. |
| N40 | PASS | at build | brief.md:484. Clock adapter row per existing point and none off, under shared metered profiles. |
| N41 | PASS | at build | brief.md:485. Allocations adapter row per existing point. |
| N42 | PASS | at build | brief.md:486. RecordingInstruments and paired entries/leaves in tests.tsv:46, provider domain/measure/api.txt:103. |
| N43 | PASS | at build | brief.md:487. Trace tool spans at listed points in the metered trace. |
| N44 | PASS | at build | brief.md:488. Instructions tool brackets the listed points with Callgrind collection initially off. |
| N45 | PASS | at build | brief.md:489. Samples adapter provides markers for metered perf sampling. |
| N46 | PASS | at build | brief.md:490. Heap snapshots specify live bytes and blocks per point. |
| N47 | PASS | at build | brief.md:491. Hardware row per point or unsupported. |
| N48 | N/A | at build | brief.md:492. No ScanClocks, child CPU or worker CPU reader here; shared adapter and images own those. |
| N49 | PASS | at build | brief.md:493. api.txt:372,379,386,402–403 inject Instruments through all three constructors. |
| N50 | FAIL | before build | brief.md:494. No stable typed point for the public summary call; finding 9. |
| N51 | PASS | before build | brief.md:495. brief.md:305–307 names grammar/token and per-written-call lookup exclusions. |
| N52 | PASS | before build | brief.md:496. spec.md:529–534 and api.txt:379,386 inject Syntax and the catalogs. |
| N53 | PASS | at build | brief.md:497. No engine dependency on a tool or local clock; sheet.md:678 and brief.md:298. |
| N54 | PASS | before build | brief.md:498. Off in product, gate and default images, G1/G4/G5/G6 via gate-nocopy.md:87–92 and profiling.md:472. |
| N55 | N/A | before build | brief.md:499. No per-step crossing: parser internals operate on tokens; brief.md:315. |
| N56 | FAIL | before build | brief.md:500. PROFILE has labels, but the specified expected result for its output check cannot hold; finding 18. |
| N57 | PASS | before build | brief.md:501. sheet.md:678 and brief.md:316 both name measure. |
| N58 | PASS | before build | brief.md:502. api.txt:370–403 has only the generic kit; recorded profiling static clean. |
| N59 | FAIL | at build | brief.md:503. I13 cannot combine per-crate run and build measures as written; finding 18. |
