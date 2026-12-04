# QA: inbound/lint

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 19 blocking findings. Full review with every finding:
`build/codex/review3/lint.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.20`.

Counts: 52 PASS, 23 FAIL, 41 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (19): A4, A7, C1, C7, D1, F1, G1, G2, H2, I3, I4, I5, K1, K4, N3, N12, N31,
  N52, N56
- Failing lines checked at the build (4): A2, N34, N48, N49

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:30,197,251,354 delimit 163, 52 and 34 public lines in order. |
| A2 | FAIL | at build | api.txt:31–34 names the two entry traits correctly. The rows contract fixture is missing from moves.tsv:31–33. Finding 14. |
| A3 | PASS | before build | api.txt:198–231 declares the ports used by lint and rows. The shared language, corpus, cache and scheduler interfaces remain with their owners (api.txt:301–322). |
| A4 | FAIL | before build | api.txt:203,232 withhold the reporter's readings and a usable external compiled-filter representation. Findings 10–11. |
| A5 | PASS | before build | api.txt:354–414 gives dispositions for old surfaces, including the removed forwarding adapters. The recorded stubs compile without reaching them. |
| A6 | PASS | at build | api.txt:251–261,280–281 assigns the adapter constructors to their factories. edges/cli/moves.tsv:192 and edges/sdk/api.txt:234–235 assign composition to the edges. |
| A7 | FAIL | before build | brief.md:664 has the listing comparison, but api.txt:86 omits the needed derives. Skipped at :122–126 and LintPoint at :171,191–195 enumerate derivable impls separately. checks/listing-diff.py:25–28 ignores untagged derive impls. Fix for finding 12 includes writing each derive set once on its type. |
| B1 | PASS | before build | Recorded check-plain clean. KeptLookup at api.txt:210–212 makes the two alternatives explicit. |
| B2 | PASS | before build | Recorded check-plain clean. api.txt:69–71 and :240–242 use opaque scalars with the permitted reciprocal conversions (checks/check-plain.py:5–6). |
| B3 | PASS | before build | Recorded check-types clean. api.txt:98,107,116 reuse the tree's place and position types. |
| B4 | PASS | before build | api.txt:35–72,93–128,132–162 enumerate public fields and variants; private implementation layouts are opaque (spec.md:321). The lack of operations on opaque types is assessed at A4. |
| B5 | PASS | before build | spec.md:850, decision 9, accepts user-visible rows, columns and slots. No store layout is passed in the lint or rows entry at api.txt:32,34. |
| C1 | FAIL | before build | LintPorts injects the long-lived collaborators at api.txt:262. RowsPorts at :275 lacks independent access to the corpus and measuring kit when required. Findings 1–2. |
| C2 | PASS | before build | check-di.py exited 0. api.txt:269–274 names associated worker services, and the public run takes a request at :32,34. |
| C3 | PASS | before build | api.txt:32,34,219,227,231 limit calls to their request, refused query/declarations, load groups or selection inputs. |
| C4 | PASS | before build | api.txt:268–275,352 gives the generic worker services one environment; per-request trait objects follow the approved form C (PATTERN.md:313, tm-entries.md:961). |
| C5 | PASS | at build | api.txt:262 crosses dynamic use cases at call/request boundaries. The worker's scan/receive, corpus and spread use associated concrete types at :269–274. |
| C6 | PASS | at build | api.txt:328–329 reserves Stores for the edges. The load adapter wraps a generic Load at :280 and the project guard wraps a generic memory reader at :261. |
| C7 | FAIL | before build | tests.tsv:165 drives admission over a recording fake, but api.txt:232 gives an independent successful glob fixture no compiled-set handle. Finding 11. |
| D1 | FAIL | before build | tm-entries.md:213–214 selects the inbound nu-hex layout. The default port method at spec.md:104 violates PATTERN.md:292. Finding 8. |
| D2 | PASS | before build | check-files.py exited 0. moves.tsv:34–40 and sheet.md:578 show domain module, interface, service and test roles. |
| D3 | PASS | before build | sheet.md:578,788 assigns admit, route and decode private interfaces/services and reserves I/O for adapters. |
| D4 | N/A | at build | Source length and Tastemaker on implementation files are landing checks. brief.md:551 requires the 400-line check; move destinations passed the filename check. |
| D5 | PASS | before build | sheet.md:762 and brief.md:396–398 agree on 16 imports, including measure. Recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md section 5.15 (beginning :927) records V24/V50 as FIXED and kept decisions separately. |
| E2 | PASS | before build | tm-entries.md:213–214 names crate-lint and nu-hex-lint at crates/inbound/idiomatic-sh-ryo-lint. |
| E3 | PASS | before build | tm-entries.md:308–311 redirects the allocation test, legacy crate entries and the core lint pipeline. |
| E4 | PASS | before build | tm-entries.md:393–396,415–418,480–493,559 gives static-domain, colocated env, copy and test-only rules and scopes. |
| F1 | FAIL | before build | spec.md:763 requires off to make no key or record, but api.txt:216–217 requires already-keyed, encoded updates. The row 55 glob cache also lacks the key traits. Findings 3,12,17. |
| F2 | PASS | at build | moves.tsv:14 decodes packed answers after the job with cursors and answer-owned words. spec.md:700–702 requires one guard per loop. Final user findings are the authorized decode. |
| F3 | PASS | before build | tests.tsv:117–118,178–179 cover allocation bounds and in-place decoding with owned_cell zero. |
| F4 | PASS | at build | brief.md:87–99,480–492,680 prescribes same-window NF, three passes, G1, K warm/edit/store and upgrade cells. The defective implementation of the price command is at I4/N12. |
| G1 | FAIL | before build | benchmarks/sheet.md:355,410 uses the SDK report seam. The same number of rules no longer gives the same requests measure under spec.md:720. Finding 9. |
| G2 | FAIL | before build | tests.tsv:177,213 preserve the event and key names; spec.md:720 changes the value of a key. Finding 9. |
| H1 | PASS | before build | sheet.md:23–25 assigns one run of rule requests over files. |
| H2 | FAIL | before build | brief.md:465 assigns key construction to the cached adapter. Off cannot avoid the already-completed encoding through the current seam, which the SDK also implements at edges/sdk/fit.rs:267–272,306–311 (finding 3). |
| I1 | PASS | before build | Recorded check-workorders clean. brief.md:649–695 specifies builder and integrator commands. The first-word check does not parse shell. |
| I2 | PASS | before build | Recorded coverage clean; independently read 206 pinned rows at 185 distinct revision/path pairs and found no nonexistent source or out-of-file range. moves.tsv:12–15,25–29,97 illustrate ownership splits. |
| I3 | FAIL | before build | tests.tsv:230 restores the old test name but directs unlike input cases through the same typed mapper. Finding 16. Missing rows contract cases also affect A2. |
| I4 | FAIL | before build | brief.md:449–453 splits executable commands, and :693 omits the root CRATE check. Finding 15. |
| I5 | FAIL | before build | The recorded stub workspace had 32 packages and zero errors/warnings. The real rows body cannot fulfill its order via api.txt:275, and the original memo lookup lacks the value traits in api.txt:86. Findings 1,12. |
| J1 | PASS | before build | Recorded check-quotes clean; fit.rs:482–483 quotes the original ordered headings call at query/run/entry.rs:34. |
| J2 | PASS | before build | Recorded check-ledger clean. api.txt:361–375 records the population/cache/corpus forwarding traits' fates. |
| J3 | PASS | before build | sheet.md:23–30 describes the two results, stages and owners reflected by api.txt:31–34,262,275. |
| K1 | FAIL | before build | dataflow.dot:493 lacks the CLI's heading adapter implementation at edges/cli/fit.rs:261. Finding 7. |
| K2 | PASS | before build | Supplied dataflow check clean, including reachability and cycle checks. The missing second implementation edge passes a check for at least one implementer. |
| K3 | PASS | before build | Recorded composition probe compiled cold with warnings denied. Its calls reach the two public use cases at api.txt:31–34. |
| K4 | FAIL | before build | The recorded fit target compiles, but fit.rs:421–425 substitutes supplied numbers for a tally read, :517 starts with headings only, and :700/:708 encode twice. The absent read operations and missing constructor inputs are compiler-checkable (findings 1–2,10–12,17). |
| L1 | PASS | at build | Recorded leaks clean. moves.tsv:10,13 explicitly translate source-specific fixture names to invented extensions. |
| L2 | PASS | before build | Recorded leaks clean. api.txt:72,85 accepts caller-provided rule IDs, queries and host relations. |
| L3 | PASS | before build | spec.md:644 links the declarations; api.txt:299–303 hands language offers to the generic worker. No engine-authored language vocabulary required. |
| L4 | PASS | before build | Recorded leaks and graph checks clean. sheet.md:762 imports no benchmark package. benchmarks/sheet.md:67–71 places the packs with the benchmark owners. |
| M1 | PASS | before build | api.txt:262 accepts the language registry; spec.md:644,712 carries named declarations and supplier relation identity. Additional relation families fit it. |
| M2 | PASS | before build | api.txt:299–305 deals in offers and handovers. The contract does not fix a language's source of semantic facts. |
| M3 | PASS | before build | api.txt:35,72,262 exposes independent project authority/inventory and a population and cross-file service. spec.md:690–695 restores answers per request. |
| M4 | PASS | before build | PATTERN.md:437 describes the notes-first pass; project inputs and population in api.txt:262 and application/project/api.txt:67 admit a pre-file pass without changing the user's request interface. |
| M5 | PASS | before build | spec.md:712–714 retains supplier, partial path, skip reason and row policy. api.txt:101–109,117,127–128 carries absent cells, unread, unknowns, findings and locations. No semantic relation family is removed here. |
| N1 | N/A | at build | brief.md:585 requires crate profile reports `P1-wall`; `wall1`, `wall10` at b139 beyond NF. Built output or same-window gate result unavailable in this freeze. |
| N2 | N/A | at build | brief.md:586 requires `P2-cpu`; `cpu1`, `cpu10` beyond NF. Built output or same-window gate result unavailable in this freeze. |
| N3 | FAIL | before build | brief.md:426–432 maps measured clocks, but spec.md:726–728 orders assembly timing around a removed memo-hit clone. Finding 5. |
| N4 | N/A | at build | brief.md:588. Start-up belongs to SDK, CLI and the images. |
| N5 | N/A | at build | brief.md:589 requires Django warm and one edit line of item 9. Built output or same-window gate result unavailable in this freeze. |
| N6 | N/A | at build | brief.md:590 requires `ryo_lint` in `P6-samples` of the run profile. Built output or same-window gate result unavailable in this freeze. |
| N7 | N/A | at build | brief.md:591 requires every lint point's clock row has `off_cpu_ns`. Built output or same-window gate result unavailable in this freeze. |
| N8 | N/A | at build | brief.md:592 requires clock row per point: `calls cpu_ns self_cpu_ns wall_ns`. Built output or same-window gate result unavailable in this freeze. |
| N9 | N/A | at build | brief.md:593 requires `p50_ns p90_ns p99_ns max_ns` per point. Built output or same-window gate result unavailable in this freeze. |
| N10 | N/A | at build | brief.md:594. Scheduler owns worker utilisation; lint contributes worker CPU to session reporting. |
| N11 | N/A | at build | brief.md:595 requires `ryo_lint` in `P12-startup-ir` of the zero-file run profile. Built output or same-window gate result unavailable in this freeze. |
| N12 | FAIL | before build | brief.md:87 requires five workloads; the per-crate loops at :451 and :693 measure four. Finding 15. Actual Ir was not available. |
| N13 | N/A | at build | brief.md:597 requires `ryo_lint` in `P14-inclusive`; counts rows carry `calls`. Built output or same-window gate result unavailable in this freeze. |
| N14 | N/A | at build | brief.md:598 requires `ryo_lint` in `P15-cache-misses`. Built output or same-window gate result unavailable in this freeze. |
| N15 | N/A | at build | brief.md:599 requires `ryo_lint` in `P16-branch-misses`. Built output or same-window gate result unavailable in this freeze. |
| N16 | N/A | at build | brief.md:600 requires cycles and IPC where `perf stat` works, `unsupported` elsewhere. Built output or same-window gate result unavailable in this freeze. |
| N17 | N/A | at build | brief.md:601 requires `P18-peak-rss`; `rss1`, `rss10` info. Built output or same-window gate result unavailable in this freeze. |
| N18 | N/A | at build | brief.md:602 requires `P19-peak-heap`; `heap1`, `heap10` beyond NF (G2). Built output or same-window gate result unavailable in this freeze. |
| N19 | N/A | at build | brief.md:603 requires `ryo_lint` in `P20-heap-at-peak`. Built output or same-window gate result unavailable in this freeze. |
| N20 | N/A | at build | brief.md:604 requires `ryo_lint` in `P21-alloc-calls`; G3 +0.5%. Built output or same-window gate result unavailable in this freeze. |
| N21 | N/A | at build | brief.md:605 requires `ryo_lint` in `P22-alloc-bytes`. Built output or same-window gate result unavailable in this freeze. |
| N22 | PASS | before build | tests.tsv:117–118,178 and brief.md:499 require the allocation count at N and 4N with workers and rules fixed. |
| N23 | PASS | before build | tests.tsv:179 requires owned_cell zero and fact_cell + fact_at equal the cells read. |
| N24 | N/A | before build | brief.md:608. Execute owns retained answer bytes. Lint still carries the shared dagster bound at :94. |
| N25 | N/A | at build | brief.md:609 requires crate profile reports minor and major faults. Built output or same-window gate result unavailable in this freeze. |
| N26 | N/A | at build | brief.md:610 requires crate profile reports voluntary and involuntary. Built output or same-window gate result unavailable in this freeze. |
| N27 | N/A | at build | brief.md:611 requires crate profile reports migrations. Built output or same-window gate result unavailable in this freeze. |
| N28 | N/A | at build | brief.md:612 requires `ryo_lint` in `P29-syscalls` by kind. Built output or same-window gate result unavailable in this freeze. |
| N29 | N/A | at build | brief.md:613 requires `ryo_lint` in `P30-io-bytes`. Built output or same-window gate result unavailable in this freeze. |
| N30 | N/A | at build | brief.md:614. Cache owns the kept-store size cell. |
| N31 | FAIL | before build | spec.md:719–725 changes the requests unit. tests.tsv:213 cannot distinguish rule count from request count with one rule per request. Finding 9. |
| N32 | PASS | before build | brief.md:432–434 and tests.tsv:177 specify run with runs/nodes and the report adapter at api.txt:258. The built-in adapter can read crate-private fields. |
| N33 | N/A | at build | brief.md:617 requires counts rows carry `rows_in`, `rows_out` at the points. Built output or same-window gate result unavailable in this freeze. |
| N34 | FAIL | at build | spec.md:726 and sheet.md:410 prescribe a literal at the point despite brief.md:409 requiring a constant. Finding 6. |
| N35 | PASS | before build | brief.md:435–437,619 and tests.tsv:212 require the three measures at N and 4N, locked under performance/lint. Recorded static and Asymptote checks clean; no measured growth claimed. |
| N36 | PASS | before build | tests.tsv:212 and brief.md:435–437 prescribe both public entries, each through new and fixtures with InstrumentsOff. Recorded static clean. |
| N37 | N/A | before build | brief.md:621. Compilation belongs to ryoql, plan and programs. |
| N38 | N/A | at build | brief.md:622 requires `ryo_lint` in `P39-binary-bytes`. Built output or same-window gate result unavailable in this freeze. |
| N39 | N/A | at build | brief.md:623 requires `ryo_lint` in `P40-compile-s`. Built output or same-window gate result unavailable in this freeze. |
| N40 | N/A | at build | brief.md:624 requires a clock row per lint point in the metered run; none with `InstrumentsOff`. Built output or same-window gate result unavailable in this freeze. |
| N41 | N/A | at build | brief.md:625 requires an allocations row per point. Built output or same-window gate result unavailable in this freeze. |
| N42 | N/A | at build | tests.tsv:210 names lint_enters_every_point; fit.rs:572 checks RecordingInstruments events. Recorded static clean; counts output per point is a built-image check. |
| N43 | N/A | at build | brief.md:627 requires a trace span per point. Built output or same-window gate result unavailable in this freeze. |
| N44 | N/A | at build | brief.md:628 requires Callgrind trace at lint's points holds only them. Built output or same-window gate result unavailable in this freeze. |
| N45 | N/A | at build | brief.md:629 requires perf run of the metered image has lint's point markers. Built output or same-window gate result unavailable in this freeze. |
| N46 | N/A | at build | brief.md:630 requires heap row per point. Built output or same-window gate result unavailable in this freeze. |
| N47 | N/A | at build | brief.md:631 requires hardware row per point, or `unsupported`. Built output or same-window gate result unavailable in this freeze. |
| N48 | FAIL | at build | brief.md:426–433 gives the adapter, image and clock record; the assembly window contradicts spec.md:726–728. Finding 5. No phase comparison supplied. |
| N49 | FAIL | at build | api.txt:275 cannot hand the kit to rows before the budget call. brief.md:418–421 excuses request-level adapters because a caller measures them. Finding 2. |
| N50 | PASS | before build | api.txt:171–190 and brief.md:402–408 list the typed enum, conversion and stable names. Recorded static clean. |
| N51 | PASS | before build | brief.md:412–417 excludes glob element, file record, host row/cell and decoded row loops from points. Recorded static clean. |
| N52 | FAIL | before build | brief.md:422 names swappable path selection. api.txt:229–232 ties all implementations to an unconstructible compiled-filter value. Finding 11. |
| N53 | PASS | at build | brief.md:399–401,441–442 assigns the kit to the edge and forbids local timing. The named node_counters event is the process contract in tests.tsv:177. Recorded static clean. |
| N54 | N/A | before build | brief.md:638 requires product and gate images pass `InstrumentsOff`; `lint_with_all_off_answers_as_before`; G1, G4, G5. Built output or same-window gate result unavailable in this freeze. |
| N55 | PASS | before build | brief.md:438–440 gives the fastapi and dagster +0.2% bar for lint.lint.read with InstrumentsOff. |
| N56 | FAIL | before build | brief.md:399–452 has all PROFILE labels, but the kit prescription is impossible for rows and the verification commands split arguments across shell lines. Findings 2,15. |
| N57 | PASS | before build | sheet.md:762 and brief.md:396–398 name measure. Recorded graph and profiling static checks clean. |
| N58 | PASS | before build | api.txt:348–352 exposes Instruments; the Profile slot at :360 is below NO LONGER PUBLIC. Recorded static clean. |
| N59 | N/A | at build | brief.md:643 requires `profiling.py outputs /tmp/ryo_lint-profile --crate ryo_lint` prints no MISSING line. Built output or same-window gate result unavailable in this freeze. |
