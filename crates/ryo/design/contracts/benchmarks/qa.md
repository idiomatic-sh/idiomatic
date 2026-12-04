# QA: benchmarks

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 16 blocking findings. Full review with every finding:
`build/codex/review3/benchmarks.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.24`.

Counts: 77 PASS, 22 FAIL, 17 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (12): A1, A5, A7, B1, B2, G1, I3, I4, J3, K4, N36, N56
- Failing lines checked at the build (10): A2, D4, F4, N6, N20, N41, N44, N45, N46, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | FAIL | before build | benchmarks/api.txt:1-3,54,62 has tool comments and no required section headings; finding 1. |
| A2 | FAIL | at build | benchmarks/api.txt:46 exports OutputAgreement without its producing call; spec.md:148 requires a public shared image run absent there; finding 1. |
| A3 | PASS | before build | benchmarks/moves.tsv:543,951 keeps EnginePort and ProfileToolsPort in the harness which uses them. |
| A4 | PASS | before build | The harness ports move with their public types and adapters, e.g. moves.tsv:543 forwards LoadedEngineSession with its borrowed request and tests.tsv:404 specifies the profile fake; no engine port is implemented here. |
| A5 | FAIL | before build | benchmarks/moves.tsv:14 preserves public module reexports with no accounting under NO LONGER PUBLIC; finding 1. |
| A6 | PASS | at build | benchmarks/spec.md:145-159,282-288 places image/provider/report/tool composition at the executable edges; the main Linux profile adapter remains separate under decision 4. |
| A7 | FAIL | before build | benchmarks/brief.md:619 explicitly waives the API comparison although benchmarks/api.txt:115 is a public specification; finding 1. |
| B1 | FAIL | before build | benchmarks/moves.tsv:1006 retains public Measurement.phases: Option; finding 2. |
| B2 | FAIL | before build | benchmarks/moves.tsv:46 preserves the public bare bool from check_profile.rs:21; finding 2. |
| B3 | PASS | before build | check-types found 1,009 types and no duplicate definition; benchmarks/sheet.md:410-419 reuses SDK-owned vocabulary. |
| B4 | PASS | before build | benchmarks/api.txt:5-17,24-51,64-113 lists fields/variants; :19-23 is an intentionally opaque scalar with bidirectional conversions. Missing entire signatures are finding 1. |
| B5 | PASS | before build | benchmarks/api.txt:64-115 exposes process and filesystem data; no engine storage layout appears in a listed signature. |
| C1 | PASS | before build | benchmarks/spec.md:282-287 passes languages, pool, concrete store, kit and report once on construction. |
| C2 | PASS | before build | check-di clean; benchmarks/spec.md:108-112 passes the store at composition and the request batch at lint. |
| C3 | PASS | before build | benchmarks/api.txt:115 acts on the command, observer, output directory and deadline; spec.md:112 acts on requests. |
| C4 | N/A | before build | benchmarks/spec.md:105-108 consumes the SDK's generic service; this work order defines no new Ryo implementation environment. |
| C5 | PASS | at build | benchmarks/spec.md:123-125 lends a writer at report publication; fit.rs:139 uses a generic kit. No domain call in a per-cell loop. |
| C6 | PASS | at build | benchmarks/spec.md:145-158 places the concrete tool selection in the executable; tm-entries.md:737-743 gives per-package allowlists. |
| C7 | PASS | before build | benchmarks/tests.tsv:396,404 specifies the profile service through its fixture and an independent fake port test. |
| D1 | PASS | before build | benchmarks/spec.md:24-34 and tm-entries.md:274,324,747 assign tools, benchmark-linter and profile-tools to their own namespaces. |
| D2 | PASS | before build | check-files clean; benchmarks/moves.tsv:15-16 pairs report/service.rs with its module. Outside-src fixtures and bench assets are explicitly scoped in checks/check-files.py:34. |
| D3 | N/A | before build | benchmarks/spec.md:28-34 owns no product domain concept; harness-owned hex interfaces are itemized above. |
| D4 | FAIL | at build | benchmarks/moves.tsv:656 carries all 458 source lines; finding 3. |
| D5 | PASS | before build | benchmarks/sheet.md:681 and brief.md:449-453 permit the SDK, nine languages and diagnostic measure/profile at the respective consumers; check-graph clean. |
| E1 | PASS | before build | tm-entries.md:853 records no outstanding benchmark violation. |
| E2 | PASS | before build | tm-entries.md:274-285,737-747 gives the tools and image placements and profile-tools crate entry. |
| E3 | PASS | before build | tm-entries.md:309,324 and benchmarks/sheet.md:450 repoint benchmark paths, profile composition and language captures. |
| E4 | PASS | before build | tm-entries.md:737-743,815 gives the dependency and concrete-tool rules with explicit include paths; hot-domain rules belong to the producers. |
| F1 | PASS | before build | benchmarks/spec.md:250-253 preserves the image termination, allocator and replay callback that carry rows 57 and 37; tests.tsv:439 exercises the process seam. |
| F2 | PASS | at build | benchmarks/spec.md:82-87 shares closed lists; sheet.md:403-419 consumes published SDK findings, with the engine's hot storage behind lint. |
| F3 | N/A | before build | benchmarks/brief.md:690-691 and profiling.md:343-344 assign no per-cell crossing or per-file allocator test to these external consumers. |
| F4 | FAIL | at build | benchmarks/brief.md:102-112 has G1 and the paired NF rule, but S18 denies the upgrade assigned at gate-outcome.md:623; finding 4. |
| G1 | FAIL | before build | benchmarks/moves.tsv:2,1123 and api.txt:115 cannot support the prescribed builds. Findings 1, 5 and 6. |
| G2 | PASS | before build | benchmarks/spec.md:74-77,93-96 specifies streams, keys and event; tests.tsv:405-406,408 checks their delivery and archived format. |
| H1 | PASS | before build | benchmarks/brief.md:647 identifies one responsibility, “the measurement of Ryo”. |
| H2 | PASS | before build | benchmarks/spec.md:250-252 keeps exit and allocator local; upgrades.md:511-516 keeps the I001 lever inside the benchmark pack. |
| I1 | PASS | before build | check-workorders clean; brief.md:738-751 supplies the builder checks; the concrete command and feature defects are separately judged at I4. |
| I2 | PASS | before build | benchmarks/moves.tsv:2-1243; coverage recorded clean and every pinned path and explicit range checked independently. |
| I3 | FAIL | before build | benchmarks/tests.tsv:452 names the restored consumer test, but moves.tsv:1102,1123 wires it out of its helper's scope; finding 6. Baseline test-coverage script was clean. |
| I4 | FAIL | before build | benchmarks/brief.md:825-827,838-840 contains shell redirections in place of arguments; also findings 5, 7, 18 and 19. |
| I5 | PASS | before build | The supplied 32-package product contract workspace compiled at all targets/features with zero warnings/errors; benchmarks/brief.md:732 describes a separate consumer package. |
| J1 | PASS | before build | Recorded check-quotes clean; e.g. benchmarks/sheet.md:151 and 2a207464c:crates/ryo/crates/executor/src/request_input.rs:190-191 both define decode over borrowed bytes. |
| J2 | PASS | before build | Recorded check-ledger clean; DECISIONS.md:455 onward and benchmarks/spec.md:330-345 record the benchmark decisions. |
| J3 | FAIL | before build | benchmarks/spec.md:162-166 omits the new public tool vocabulary and brief.md:96 says there is no api.txt; finding 1. |
| K1 | N/A | before build | benchmarks/brief.md:657 explicitly keeps the tools outside the product dataflow graph; their process calls are in spec.md:68-78. |
| K2 | PASS | before build | Recorded dataflow check clean for the shared graph; the benchmark front door is the SDK batch at benchmarks/spec.md:112. |
| K3 | PASS | before build | Recorded shared composition probe compiled cold with warnings denied. The benchmark-specific consumer has a separate entry at benchmarks/brief.md:732. |
| K4 | FAIL | before build | benchmarks/probe-workspace.py:8 and benchmarks/fit.rs:142-146 cannot prove the caller-selected workspace and the real provider refusal; findings 10,12. |
| L1 | PASS | at build | Recorded leaks check clean; benchmarks/spec.md:28-32 locates language-specific benches outside product source. |
| L2 | PASS | before build | benchmarks/moves.tsv:1225 keeps I001 in the Ruff pack and upgrades.md:535 forbids a rule-shaped fact in the engine. |
| L3 | PASS | before build | benchmarks/fit.rs:88-96 obtains the SIM201 schema through the Python connection; the benchmark declares no product relation. |
| L4 | PASS | before build | benchmarks/sheet.md:438-447 and brief.md:663 locate rule data under the languages' benches or tools; recorded graph/leak checks clean. |
| M1 | PASS | before build | benchmarks/sheet.md:417-419 and fit.rs:88-96 pass language-declared schemas through the SDK without changing the benchmark contract. |
| M2 | PASS | before build | benchmarks/spec.md:80-85 supplies repository authority and independent inventory; nothing ties relation production to the parser. |
| M3 | PASS | before build | inbound/lint/api.txt:35-45,72 and benchmarks/spec.md:80-85 carry repository scope and closed/given inputs to whole-project evaluation. |
| M4 | PASS | before build | benchmarks/spec.md:110-112 crosses once per ordered lint batch; its interface leaves pre-file staging to the engine. |
| M5 | PASS | before build | benchmarks/spec.md:85-90,173,236 requires partial/unknown, refusal and parity outputs; restored cases in tests.tsv:448-453 cover semantic dependencies. Provider spelling and retained identity are separate execution defects. |
| N1 | PASS | at build | profiling.md:322 specifies P1; benchmarks/brief.md:108,669 adopts ordinary wall1/wall10 and the paired median/NF rule. |
| N2 | PASS | at build | profiling.md:323 specifies P2; benchmarks/brief.md:670, spec.md:270-274 defines CPU windows and the replay subset. |
| N3 | PASS | before build | benchmarks/spec.md:74-75,93-96 distinguishes seven comparable signed/unsigned phase quantities from the complete nine-key diagnostic record. |
| N4 | PASS | at build | benchmarks/brief.md:109,672 specifies ordinary and empty-manifest start-up; lint_image/main.rs:152 at 2a207464c prints process_cpu, request, provider. |
| N5 | PASS | at build | benchmarks/moves.tsv:1239 restricts the warm/edit/store producer to eight ordinary workloads; spec.md:270-274 keeps these cells. |
| N6 | FAIL | at build | benchmarks/verify.py:135-137 and checks/profiling.py:355-362 permit missing tool libraries and zero samples; finding 9. |
| N7 | N/A | at build | profiling.md:328 marks bm n; benchmarks/spec.md:305 has no point emitting off_cpu_ns. |
| N8 | N/A | at build | profiling.md:329 marks bm n; no benchmark call-time point in spec.md:305. |
| N9 | N/A | at build | profiling.md:330 marks bm n; no benchmark point latency distribution. |
| N10 | N/A | at build | profiling.md:331 gives worker utilisation to scheduler/profile, bm n; benchmarks/tests.tsv:442 checks the external collector's live-TID evidence. |
| N11 | N/A | at build | profiling.md:332 marks bm n for P12; the benchmark tools run the zero-file observer for applicable product libraries. |
| N12 | PASS | before build | benchmarks/brief.md:102,527,593 specifies PRICE_BY_CRATE, the +0.2% total/material-share bar, and the stronger root join limit. |
| N13 | PASS | at build | benchmarks/brief.md:681 and profiling.md:334,405 specify inclusive instruction attribution; benchmark tools have no own counts point. |
| N14 | PASS | at build | benchmarks/brief.md:468 and tests.tsv:441 require CacheSim for simulated cache misses, P15. |
| N15 | PASS | at build | benchmarks/brief.md:468,683 uses the same isolated simulator for P16 branch misses. |
| N16 | PASS | at build | benchmarks/spec.md:324-326 and profiling.md:280 require raw hardware counts, IPC only on supported nonzero cycles, otherwise unsupported. |
| N17 | PASS | at build | benchmarks/brief.md:685 calls for P18 and RSS info cells; spec.md:108-112 places process reports at the crossing. |
| N18 | PASS | at build | benchmarks/brief.md:103,109 assigns the heap observer and heap1/heap10 floors, including replay self-floors. |
| N19 | PASS | at build | benchmarks/brief.md:687 and profiling.md:340,405 require per-crate attribution of the peak heap. |
| N20 | FAIL | at build | benchmarks/brief.md:104 sets +0.5% and names the workloads, but :843 masks producer failure; finding 19. |
| N21 | PASS | at build | benchmarks/brief.md:689 and profiling.md:342,405 require attributed bytes; benchmarks/moves.tsv:14 keeps allocation count separate from requested bytes. |
| N22 | N/A | before build | profiling.md:343 marks bm n for per-file allocations; the harness drives external runs. |
| N23 | N/A | before build | profiling.md:344 marks bm n; no per-cell engine seam in the tool. |
| N24 | N/A | before build | profiling.md:345 assigns retained-answer bytes to execute; benchmarks consumes final reports. |
| N25 | PASS | at build | benchmarks/brief.md:693, tests.tsv:441 and profiling.md:346 specify fault collection on the measured command. |
| N26 | PASS | at build | benchmarks/brief.md:694 and profiling.md:347 specify both context-switch measures via the counters observer. |
| N27 | PASS | at build | benchmarks/brief.md:695 and profiling.md:348 require migrations in the bench profile. |
| N28 | PASS | at build | benchmarks/brief.md:696 and moves.tsv:1216-1217 assign P29 to the I/O observer, forwarding calls and attributing them by kind. |
| N29 | PASS | at build | benchmarks/brief.md:697 and tests.tsv:441-442 require P30 bytes and distinguish the measured child from its wrappers. |
| N30 | PASS | at build | benchmarks/spec.md:265,270-274 uses additive byte NF and preserves the ordinary retained-store cell; no replay store-size verdict. |
| N31 | PASS | before build | benchmarks/spec.md:74-76 and tests.tsv:405 require the live count bundle and conditional session lines on their stated streams; clock readings use the diagnostic record. |
| N32 | PASS | before build | benchmarks/spec.md:224-229 and tests.tsv:406 exercise the in-process tracing subscriber with runs and nodes. |
| N33 | N/A | at build | benchmarks/spec.md:305; the tools emit no operator/fill point with rows in/out (profiling.md:354). |
| N34 | N/A | at build | benchmarks/spec.md:305; the tools preserve external outcomes/receipts but define no outcome point. |
| N35 | PASS | before build | benchmarks/moves.tsv:4-8 gives each group a real scaling dimension and spec.md:276-278 defines both timings and their ratio; brief.md:537 names the lock. |
| N36 | FAIL | before build | benchmarks/brief.md:475-477 names four groups, leaving the restored public profile use case uncovered; finding 11. |
| N37 | PASS | before build | benchmarks/brief.md:705 keeps bench-verify's compile-ms, max-case-ms and total-ms; profiling.md:358 assigns bm the runner. |
| N38 | PASS | at build | benchmarks/brief.md:606-607,790 requires the per-image P39 binary-size build record before the run/build join. |
| N39 | PASS | at build | benchmarks/brief.md:606-607,790 and profiling.md:408 specify per-unit build timings as P40-compile-s. |
| N40 | PASS | at build | No benchmark point; on the observing side benchmarks/verify.py:103-106,119-122 checks the diagnostic kit has clock rows, and :90-91 excludes rows on plain vec. |
| N41 | FAIL | at build | benchmarks/brief.md:709 expects allocation rows from a kit that omits the allocator adapter; finding 13. |
| N42 | PASS | at build | benchmarks/brief.md:710 has no own enter-every-point test because there are no points; benchmarks/verify.py:119-122 checks observed counts in the diagnostic kit. |
| N43 | PASS | at build | benchmarks/verify.py:98-101 decodes the completed trace and requires an actual Python walk event; benchmarks/spec.md:317-318 specifies finish. |
| N44 | FAIL | at build | benchmarks/brief.md:712 points to combined vec_metered for controlled Callgrind point evidence; finding 13. |
| N45 | FAIL | at build | benchmarks/brief.md:713 calls for sample point markers from the same five-tool composition; finding 13. |
| N46 | FAIL | at build | benchmarks/brief.md:714 assigns heap point records to the same kit; finding 13. |
| N47 | PASS | at build | benchmarks/spec.md:324-326 preserves hardware/unsupported semantics; benchmarks/verify.py:121 includes hardware in the observed combined kit. |
| N48 | PASS | at build | benchmarks/spec.md:93-96,339 confines readings to the separate clocks record; benchmarks/moves.tsv:97 and tests.tsv:408 preserve archived extraction and signed admission. Accepted decision 8 specifies the metered composition without an environment selector. |
| N49 | N/A | at build | benchmarks/brief.md:456-460, spec.md:305; measuring-side tools add no per-file product service constructor. |
| N50 | N/A | before build | benchmarks/spec.md:305 names no benchmark measuring point, so no benchmark point enum. |
| N51 | PASS | before build | benchmarks/spec.md:305-308 explicitly assigns individual instructions, samples, heap sites and allocator calls to external observation. |
| N52 | PASS | before build | benchmarks/brief.md:461-470 and spec.md:282-293 select kit, provider, store, report and allocator at composition; spec.md:315 makes finding finalization injectable. |
| N53 | PASS | at build | benchmarks/spec.md:290-301, tm-entries.md:815 and benchmarks/verify.py:59-66 reserve concrete profile adapters for measuring binaries. |
| N54 | PASS | before build | benchmarks/brief.md:102,105-107 and benchmarks/verify.py:59-66 explicitly cover tm, all three vecs, release ryo and metered positive symbol controls; the actual binaries remain untested. |
| N55 | N/A | before build | benchmarks/brief.md:478 has no per-step point needing a landing line. |
| N56 | FAIL | before build | benchmarks/brief.md:456-503 supplies the PROFILE fields, but its DONE WHEN matrix and per-tool commands cannot establish their own expected results; findings 9 and 13. |
| N57 | PASS | before build | benchmarks/sheet.md:681 and brief.md:449-453 include measure for the generic lint-image kit. |
| N58 | PASS | before build | benchmarks/api.txt:1-115 exposes no withdrawn ledger, wrapper or environment Profile slot; recorded profiling static clean. |
| N59 | FAIL | at build | benchmarks/brief.md:785,855-857 and benchmarks/verify.py:125-137 check the wrong library sets and do not combine appropriate run workloads; finding 9. |
