# QA: edges/cli

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 14 blocking findings. Full review with every finding:
`build/codex/review3/cli.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.23`.

Counts: 79 PASS, 9 FAIL, 28 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (5): A5, G1, I3, K1, K4
- Failing lines checked at the build (4): N4, N6, N11, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:39,49,52,114 put the four headings in the required order. |
| A2 | PASS | at build | api.txt:44–47 exposes the command tree and runner plus its argv type; spec.md:100–111 explains the two feature-gated external test calls. |
| A3 | N/A | before build | api.txt:50 declares no port. RefusalPort and QueryHeadingsPort belong to their consumer (inbound/lint/api.txt:218,223). |
| A4 | PASS | before build | api.txt:59–60 makes the replay constructors accessible outside the library; the imported port types are public at inbound/lint/api.txt:218–224. Recorded stub compile. |
| A5 | FAIL | before build | api.txt:146 makes formerly public state private but retains unread fields under the real crate's warning gate. Finding 5. |
| A6 | PASS | at build | spec.md:97–111 has no product adapter factory, and moves.tsv:281 is the private factory selecting one renderer per format. The two public factory entries are fixtures only. |
| A7 | PASS | before build | brief.md:542–544 compares -sss output under fixtures to the listing; api.txt:47 records the argv derives. |
| B1 | PASS | before build | api.txt:44–60 exposes no Option. Recorded check-plain. |
| B2 | PASS | before build | api.txt:46–47 uses RootPath, WorkerCount, CommandLine, ExitCode and OsString, with no bare scalar/string parameter. Recorded check-plain. |
| B3 | PASS | before build | api.txt:46,60 imports the single owning definitions of root, worker count and cache directory. Recorded check-types. |
| B4 | PASS | before build | api.txt:47 gives the sole locally defined public payload's field. Other reachable domain types come from their own listings. Recorded compile. |
| B5 | PASS | before build | api.txt:44–60 refers to process arguments and connections; no row/column/store layout is public. |
| C1 | PASS | before build | fit.rs:326,336,350,403–459 passes long-lived ports and store factory through construction; per-run generic kit enters at api.txt:46. |
| C2 | PASS | before build | api.txt:46 and inbound/lint/api.txt:34 carry no worker store. check-di.py ran clean. |
| C3 | PASS | before build | api.txt:46 receives the current directory, capacity, argv and kit; inbound/lint/api.txt:34,219,224 receive the request or query they act on. |
| C4 | PASS | before build | fit.rs:38,145,157,382,427 uses a generic kit and one owning environment parameter per composed multi-dependency service; the CLI entry is a function. |
| C5 | PASS | at build | api.txt:187–192 dispatch on a selected render per answer/stream, and inbound/lint/api.txt:34 dispatches once per request. The file scan is behind the use case. |
| C6 | PASS | at build | fit.rs:336–464 builds concrete implementations at this composition edge; api.txt:46 exposes no implementation dependency to callers. |
| C7 | PASS | before build | tests.tsv:144–145 names typed counting validate and rows fakes; fit.rs:904 implements the former. The separate scheduler composition test is defective (finding 2). |
| D1 | PASS | before build | PATTERN.md:270 and tm-entries.md:252–253 place the CLI role on the product package. |
| D2 | PASS | before build | moves.tsv:278–290 assigns render interface, types, factory, module files and individual adapters; check-files.py ran clean. |
| D3 | N/A | before build | spec.md:12–18 defines an edge, with no domain concept service. |
| D4 | PASS | at build | sheet.md:432–444 and brief.md:566 specify CLI role files and the real-tree Tastemaker check. No catch-all destination identified. |
| D5 | PASS | before build | brief.md:304–307 and sheet.md's IMPORTS agree under recorded check-graph; SDK is replay-only at brief.md:64. |
| E1 | PASS | before build | tm-entries.md:323 records the CLI template changes resolving the draft violations; no outstanding CLI violation in section 5.15. |
| E2 | PASS | before build | tm-entries.md:252–253 names crate-cli and idiomatic.arch/cli@0.14.0 on the new package. |
| E3 | PASS | before build | tm-entries.md:295,298,306,325 covers distribution, language exclusion, templates and the seven shared old-path rules. |
| E4 | PASS | before build | tm-entries.md:393,415,815 and brief.md:394–398 identify the new interface, environment and instrumentation rules, their intent and globs. |
| F1 | PASS | before build | perf-gains.tsv:38,55 and brief.md:356–359 assign allocator choice to main and worker budgets to the shared Stores composition (api.txt:65 and fit.rs:350). |
| F2 | PASS | at build | inbound/lint/api.txt:121 returns the final decoded report; moves.tsv:41,108 drops the conversion back to engine cells. The CLI never reads live store tables. |
| F3 | N/A | before build | brief.md:275 and :315 distinguish rendering final output from the engine's per-file/per-cell path. tests.tsv:145 separately counts the request crossing. |
| F4 | PASS | at build | brief.md:99–109,347–359 gives the comparable bar windows, eligible G1 shares, totals and shared-scan figures; the CLI owns no separate improvement cell. Product startup attribution is finding 10. |
| G1 | FAIL | before build | brief.md:378 assigns an in-process predecessor's ratchet to a process bench. Finding 9. |
| G2 | PASS | before build | moves.tsv:39 carries the progress event layer, :44 retains error/usage reporting, brief.md:264 records the agreed timing-flag removal. Session keys are emitted by the SDK workload, not the CLI. |
| H1 | PASS | before build | api.txt:9 owns the translation of one command line into one inbound call and its displayed answer. |
| H2 | PASS | before build | brief.md:316–318 locates renderer and allocator choices in the edge; its adapter argument allows an external tool to change independently. |
| I1 | PASS | before build | Recorded check-workorders. brief.md:525–539 names the builder checks, with the executable blocks at :542–557. See finding 15 on the inventory subtotal. |
| I2 | PASS | before build | moves.tsv:3–290 checked against all 269 distinct revision/path pairs and their ranges; recorded coverage clean. The path defects in finding 3 are references inside existing source files. |
| I3 | FAIL | before build | tests.tsv:119's carried Go test cannot reach its fixture; the retained TOML test's compile-time include is broken too. Finding 3. |
| I4 | PASS | before build | brief.md:531–539,542–557,564–573,577–593 supply executable commands, literal paths/options and expected output. Limitations of what these commands prove are charged to their individual gates. |
| I5 | PASS | before build | Recorded joint compile of all 32 packages with warnings denied; public contract types compose. Findings 2,3,5 concern the concrete tests and private implementation. |
| J1 | PASS | before build | sheet.md:60,70,72 cite main signatures; recorded check-quotes clean. |
| J2 | PASS | before build | api.txt:15–20 and sheet.md:559,563,572–574 map the imported ports and fates; recorded check-ledger clean. |
| J3 | PASS | before build | brief.md:18–28 and api.txt:44–60 agree on the two commands, one binary, argv/kit entry and fixture exports. |
| K1 | FAIL | before build | dataflow.dot:501–509 omits two CLI implements edges. Finding 4. |
| K2 | PASS | before build | Recorded dataflow.py clean; dataflow.dot:1495–1508 reaches validate, rows and worker selection. The script and the manual completeness check have different results. |
| K3 | PASS | before build | Recorded composition-package check, zero errors and warnings; BUILD.md section 3 assigns joint stub compilation. |
| K4 | FAIL | before build | fit.rs:294,464 erases the ports and never type-checks the caller sequence that tests.tsv:143 demands. Finding 2. The 0/0 probe run exercised a different sequence. |
| L1 | PASS | at build | moves.tsv:23,26 and checks/leaks.py:74–77 cover the agreed edge registration and linked-language test exceptions; recorded leaks clean. |
| L2 | PASS | before build | moves.tsv:158,164 hands off the benchmark-specific rule/loader; no product rule special case in api.txt:44–60. Recorded leaks clean. |
| L3 | PASS | before build | fit.rs:310–325 reads named declarations from linked walk engines. CLI fixtures exercise public relation names; the edge defines no engine relation. |
| L4 | PASS | before build | moves.tsv:158,164 and benchmarks/moves.tsv:1206–1208 put the replay rule and its consumers in tools. Recorded leaks and graph clean. |
| M1 | PASS | before build | fit.rs:310 gets declarations from each connection. New named semantic schemas need no change to api.txt:46. |
| M2 | PASS | before build | api.txt:46 has no parser dependency. fit.rs:336 passes a language port to the implementation, independent of how a relation is populated. |
| M3 | PASS | before build | fit.rs:403–427 composes project population and cross-file evaluation; inbound/lint/api.txt:121 carries repository answers. |
| M4 | PASS | before build | sheet.md:575–580 delegates one request to rows; a whole-project phase can precede per-file work behind it. |
| M5 | PASS | before build | moves.tsv:41 prints the finished report; sheet.md:578 retains even non-key projected headings. Refusal wording defect 8 is independent of retained relation facts. |
| N1 | PASS | at build | brief.md:460,570 specifies P1-wall from the crate workload. Image wall comparisons use the shared run gate. |
| N2 | PASS | at build | brief.md:461,570 specifies P2-cpu; gate-outcome.md:92 defines the wall/CPU window comparison. |
| N3 | N/A | before build | brief.md:321,462 assigns no phase clock to this edge. |
| N4 | FAIL | at build | brief.md:102,463 does not measure product startup or account for its RSS. Finding 10. |
| N5 | N/A | at build | brief.md:464; a one-call CLI with kept_run::off owns no warm/edit state. |
| N6 | FAIL | at build | brief.md:465 does not verify nonzero CLI samples. Finding 11. |
| N7 | N/A | at build | brief.md:311,466; there is no CLI clock point for off-CPU time. |
| N8 | N/A | at build | brief.md:311,467; no local point has call clocks. |
| N9 | N/A | at build | brief.md:311,468; there is no local latency distribution. |
| N10 | N/A | at build | brief.md:469; scheduler owns worker utilisation. |
| N11 | FAIL | at build | brief.md:470 selects the wrong workload for startup Ir. Finding 12. |
| N12 | PASS | before build | brief.md:347–350,587–589 includes the five G1 workloads, eligible shares and TOTAL; profiling.md:383–386 supplies the own-bench fallback. |
| N13 | PASS | at build | brief.md:472 assigns P14-inclusive to the crate profile; no CLI point has a calls row. |
| N14 | PASS | at build | brief.md:473 and :570 request simulated I1/D1/LL misses through the collector. |
| N15 | PASS | at build | brief.md:474,570 requests P16 branch misses by crate. |
| N16 | PASS | at build | brief.md:475 requires cycles/IPC or unsupported, as profiling.md:280 specifies; no point rows here. |
| N17 | PASS | at build | brief.md:476,570 specifies P18 peak RSS; image RSS is informational at gate-outcome.md:84. |
| N18 | PASS | at build | brief.md:477,570 specifies P19 peak heap, with the shared image bar at gate-outcome.md:92. |
| N19 | PASS | at build | brief.md:478,570 specifies P20 attributable heap at peak. |
| N20 | PASS | at build | brief.md:479,590–593 ties P21 to the five allocator-call comparisons under G3; no CLI allocation point. |
| N21 | PASS | at build | brief.md:480,570 requires P22 bytes from the crate workload; no CLI point owns bytes. |
| N22 | N/A | before build | brief.md:275,481 and profiling.md:378; CLI runs once per command. |
| N23 | N/A | before build | brief.md:315,482; renderer sees decoded answers after the store crossing. |
| N24 | N/A | before build | brief.md:483; the CLI returns an exit status and keeps no answers after exit. |
| N25 | PASS | at build | brief.md:484,570 specifies minor/major page faults in the crate profile. |
| N26 | PASS | at build | brief.md:485,570 specifies voluntary/involuntary switches in the crate profile. |
| N27 | PASS | at build | brief.md:486,570 specifies CPU migrations. |
| N28 | PASS | at build | brief.md:487 specifies P29; a process/UI edge legitimately performs I/O. |
| N29 | PASS | at build | brief.md:488 specifies P30; the edge writes results and reads process inputs. |
| N30 | N/A | at build | brief.md:489 and sheet.md:570; no CLI-owned retained store. |
| N31 | N/A | before build | brief.md:490 and sheet.md:571; session-report adapter is off here. |
| N32 | N/A | before build | brief.md:491; node runs are counted behind the inbound interface. |
| N33 | N/A | at build | brief.md:492; CLI prints finished rows and owns no operator/fill point. |
| N34 | N/A | at build | brief.md:311,493; no measurement point in this edge. |
| N35 | PASS | before build | brief.md:322–325,567 and moves.tsv:277 require N/4N and all three growth measurements. |
| N36 | PASS | before build | brief.md:322–325 registers the product-entry bench for both commands, with off instrumentation and fixtures. |
| N37 | N/A | before build | brief.md:496; rule compilation is behind the leaf service. |
| N38 | PASS | at build | brief.md:497,570 asks the collector for P39; the binary linking this library is identified at spec.md:12. Finding 13 covers missing run/build artifact verification. |
| N39 | PASS | at build | brief.md:498,570 assigns P40 compile seconds to the build profile. |
| N40 | N/A | at build | brief.md:311,499; no local clock adapter points. |
| N41 | N/A | at build | brief.md:311,500; no local allocations points. |
| N42 | N/A | at build | brief.md:311,501; no points to enter/count or balance. |
| N43 | N/A | at build | brief.md:311,502; no local trace point. |
| N44 | N/A | at build | brief.md:311,503; no point-selected instruction collection. |
| N45 | N/A | at build | brief.md:311,504; no point markers for the samples adapter. |
| N46 | N/A | at build | brief.md:311,505; no local snapshot point. |
| N47 | N/A | at build | brief.md:311,506; no local hardware point. |
| N48 | PASS | at build | brief.md:308–310,507 and moves.tsv:29 compose off in the product, while D5 permits tools/profiler to inject a kit. CLI emits no phase-clock/counter key. |
| N49 | PASS | at build | api.txt:46 injects generic Instruments at the request entry; fit.rs:157,294 forwards it into services. No separate measurable CLI service constructor. |
| N50 | N/A | before build | brief.md:311,509; no points needing names or a private enum. |
| N51 | PASS | before build | brief.md:313–315 excludes each rendered cell from instrumentation. |
| N52 | PASS | before build | spec.md:328–347 and brief.md:316–318 specify the generic kit, per-run format adapter and binary allocator. |
| N53 | PASS | at build | brief.md:327–329 and :565 exclude real tools from product composition, and :548–553 rejects local timing. See note 17. |
| N54 | PASS | before build | brief.md:582–585 checks product symbols; gate-nocopy.md:90 and the shared G1/G5/G6 checks cover image symbols, off output and instruction overhead. |
| N55 | N/A | before build | brief.md:326,514; no per-step CLI point. |
| N56 | PASS | before build | brief.md:303–350 contains the six profile headings and expected command outputs; recorded profiling static and workorders clean. |
| N57 | PASS | before build | brief.md:304–309 names measure in MAY IMPORT, with recorded graph/static validation of IMPORTS. |
| N58 | PASS | before build | api.txt:44–60 exposes none of the withdrawn ledger/Meter/Timed designs; brief.md:517 assigns the clean static check. |
| N59 | FAIL | at build | brief.md:570–571 checks one profile only. Finding 13. |
