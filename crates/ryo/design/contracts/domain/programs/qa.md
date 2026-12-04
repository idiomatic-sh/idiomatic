# QA: domain/programs

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 14 blocking findings. Full review with every finding:
`build/codex/review3/programs.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.9`.

Counts: 84 PASS, 16 FAIL, 16 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (10): A7, C1, C7, I3, I4, I5, K4, M3, M5, N52
- Failing lines checked at the build (6): A2, F4, N34, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | domain/programs/api.txt:26,173,176,201 give precisely the required sections in order. |
| A2 | FAIL | at build | domain/programs/brief.md:136 expressly omits fixtures/ and their reusable contract cases for both offered use cases. The two interface names themselves fit their directories. Finding 9. |
| A3 | N/A | before build | domain/programs/api.txt:173–174 declares no local port; the shared Parse, Lower, Prepare, Terms and Instruments interfaces belong to their owners. |
| A4 | N/A | before build | domain/programs/api.txt:174 has no port for an external adapter to implement. Factory environment accessibility is covered separately. |
| A5 | PASS | before build | domain/programs/brief.md:185 and domain/programs/api.txt:207–216 identify private constructors, helpers and displaced implementations; the two sealed-value doctests are domain/programs/tests.tsv:27,42. See note 16. |
| A6 | PASS | at build | domain/programs/api.txt:178,182 gives one factory each; edges/sdk/fit.rs:467,474 and edges/cli/fit.rs:355,362 compose them. The bench is a test composition. |
| A7 | FAIL | before build | domain/programs/brief.md:519–522 checks normalized declarations and some consumers but can miss a missing published export. Finding 11. |
| B1 | PASS | before build | domain/programs/api.txt:29,96,112 use named request/answer types and Result; recorded check-plain clean throughout the public section. |
| B2 | PASS | before build | domain/programs/api.txt:30–42,113–128 use domain types for names, demand, column numbers and keys; recorded check-plain clean. |
| B3 | PASS | before build | domain/programs/api.txt:35 reuses ParameterName; recorded check-types clean. Distinct spellings for one schema escape this scripted check (finding 10). |
| B4 | PASS | before build | domain/programs/api.txt:30–42,50–58,76–93,97–128 lists public fields and variants; sealed Programs and BoundPrograms hide all fields by design. Recorded stub compile clean. |
| B5 | PASS | before build | domain/programs/api.txt:113–118 contains semantic key-column addresses and relation demands; no backing row buffers, column arrays of cells or physical store representation. |
| C1 | FAIL | before build | domain/programs/api.txt:182 omits the catalog needed by binding; the other held services arrive through the two constructors. Finding 1. |
| C2 | PASS | before build | domain/programs/api.txt:29,96 has no store argument or return; check-di.py ran clean. |
| C3 | PASS | before build | domain/programs/api.txt:29 acts on a group; :96 acts on this load, selection and call-scoped Intern loan. domain/programs/spec.md:561 forbids retaining it. |
| C4 | PASS | before build | domain/programs/api.txt:177–192,198–199 gives each service one generic environment and associated collaborators. |
| C5 | PASS | at build | domain/programs/api.txt:28,95,96,185–192 uses static traits and impl Intern; no domain dyn dispatch is specified. |
| C6 | PASS | at build | domain/programs/spec.md:551–552 gives composition to the SDK/CLI; environment bounds name other crates' interfaces. Concrete bench setup is outside engine production code. |
| C7 | FAIL | before build | domain/programs/tests.tsv:43 drives real services through fake collaborators, but domain/programs/brief.md:161,185 supplies no few-line productive downstream Bind fixture. Finding 9. |
| D1 | PASS | before build | domain/programs/sheet.md:360 uses idiomatic.arch/domain on the logic crate; tm-entries.md:141–142 place it at the matching path. |
| D2 | PASS | before build | domain/programs/moves.tsv:6–15 and domain/programs/sheet.md:360–365 specify role files and module-only parents; check-files.py ran clean. |
| D3 | PASS | before build | domain/programs/moves.tsv:11,16,18,39 separates interface and service in each concept. domain/programs/spec.md:454 assigns preparation only, without file or system I/O. |
| D4 | PASS | at build | domain/programs/sheet.md:360 onward specifies primitive names, no catch-all, and domain/programs/brief.md:537 requires tm check. Length of the eventual bodies is a build gate. |
| D5 | PASS | before build | domain/programs/sheet.md:477 and domain/programs/brief.md:46,296 give the seven domain dependencies, all earlier in the domain order. Recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md:952 marks V6, V20, V45 and V81 FIXED for programs. |
| E2 | PASS | before build | tm-entries.md:138–143 gives crate-programs, domain-programs and the allowed manifest path. Description drift is note 14. |
| E3 | PASS | before build | domain/programs/brief.md:379 specifies entry-traits-witnessed repointed to lint; domain/programs/spec.md:595 records the superseded execution-seam rules. |
| E4 | PASS | before build | domain/programs/brief.md:374–380 names the applicable rules; tm-entries.md:575–580,597–607 gives their planted cases/globs. |
| F1 | PASS | before build | domain/programs/sheet.md:444–452 maps live rows 1,8,25,32,41,49 to load, cut, prepared graph or retained Programs; perf-gains.tsv:2,9,26,33,42,50. |
| F2 | N/A | at build | domain/programs/brief.md:365; planning metadata crosses here. No hot table cells are carried. |
| F3 | N/A | before build | domain/programs/brief.md:293,365; no cell path or per-file allocation loop in this crate. |
| F4 | FAIL | at build | domain/programs/brief.md:89 has the correct median/NF rule, :81 the G1 limit; :334–338 omits assigned target figures. Finding 8. |
| G1 | PASS | before build | benchmarks/sheet.md:403–410,646–653 maps SDK and verify paths; domain/programs/brief.md:355–364 keeps the same growth, parity, per-rule and TM workloads. Actual built executions outstanding. |
| G2 | PASS | before build | benchmarks/sheet.md:398 and outbound/profile/spec.md:343 keep prep from enclosing lint/execute intervals. domain/programs/brief.md:420 retains both load and bind contributions. |
| H1 | PASS | before build | domain/programs/sheet.md:11 states one responsibility, a request's prepared rules. |
| H2 | PASS | before build | levers.md:173–175,228–232 localizes admission, producer reuse and when programs calls lower; the already agreed cross-crate composition of upgrade 4 is explicit at upgrades.md:306–323. See note 15. |
| I1 | PASS | before build | domain/programs/brief.md:503–525,528–545 gives builder/integrator checks; domain/programs/spec.md:608–611 assigns future measurements and excludes the unsolved cross-catalog merge. Recorded check-workorders clean. |
| I2 | PASS | before build | domain/programs/moves.tsv:16–69 has 54 real source-bearing rows; checked each blob and range. Rows 3–15 are new. Recorded coverage clean. |
| I3 | FAIL | before build | domain/programs/tests.tsv:13 loses closure execution assertions at both named owners. Finding 5. |
| I4 | FAIL | before build | domain/programs/brief.md:535,549 gives incompatible command output and expected text. The combined profiling inputs are also missing at :544–545. Findings 6,12. |
| I5 | FAIL | before build | domain/programs/brief.md:427 records the stub property correctly (32 packages, 0 errors/warnings); the real moved methods cannot implement required reads through the current types. Findings 1–3. |
| J1 | PASS | before build | domain/programs/sheet.md:19–35,200 quotes sources at named revisions. Frozen check-quotes clean. |
| J2 | PASS | before build | domain/programs/spec.md:588–602 and DECISIONS.md:176 record fates; recorded check-ledger clean. |
| J3 | PASS | before build | domain/programs/brief.md:17–19 and domain/programs/sheet.md:265–275 summarize group load, selected-language owner bind, and worker borrowing as listed at domain/programs/api.txt:28–32,94–101. |
| K1 | PASS | before build | dataflow.dot:482–489,816–817,1075–1083,1191–1192,1261–1262,1480–1481,1530–1531,1584–1585 has both interfaces, envs, services, factories, held calls, impls and compositions. It faithfully graphs the current listing, including its omission. |
| K2 | PASS | before build | dataflow.dot:548,639,1075–1083 and recorded dataflow.py clean. Reachability alone cannot establish availability of per-binding cut data. |
| K3 | PASS | before build | BUILD.md:179–184 and recorded composition target, -D warnings, zero errors/warnings; both actual factory paths represented. |
| K4 | FAIL | before build | domain/programs/fit.rs:109–135 checks ownership and reads at a given binding but never derives a binding's effective cut or identifies the dropped emit after a merged Ok. The probe compiles against the stubs. Findings 3,13. |
| L1 | PASS | at build | domain/programs/moves.tsv:51 specifies the language-neutral replacements for kind cases; domain/programs/tests.tsv:22–26 uses a fixture vocabulary. Recorded leaks clean. |
| L2 | PASS | before build | domain/programs/api.txt:27–42 handles arbitrary rules/declarations; test workload names on the gate sheet introduce no engine special case. Frozen leaks clean. |
| L3 | PASS | before build | domain/programs/api.txt:30–32,42 receives the language vocabulary and declarations; the general engine inventory relation at domain/programs/spec.md:478 is catalog vocabulary, not a hard-coded language relation. Recorded leaks clean. |
| L4 | PASS | before build | domain/programs/brief.md:49,319 forbids language/executor imports and generates test rules without a pack read. Frozen leaks/check-graph clean. |
| M1 | PASS | before build | domain/programs/api.txt:30–42 admits new named schemas and vocabulary through data; no contract edit required for another declared relation family. |
| M2 | PASS | before build | domain/programs/spec.md:182–190 supports supplied, filled, tree and unavailable facts; the filler can use a type checker. |
| M3 | FAIL | before build | domain/programs/api.txt:122 represents project inputs, but binding lacks scope to distinguish them from file inputs when deciding refusal. An existing repository-wide case already lacks a viable read. Finding 1. |
| M4 | PASS | before build | domain/programs/spec.md:458–460,483–490 separates loaded state, supplied project/layout inputs and file selection; an upstream phase can supply additional declarations/data. |
| M5 | FAIL | before build | domain/programs/api.txt:117 drops a semantic input to native projection for rendering steps. Findings 3–4. |
| N1 | PASS | at build | domain/programs/brief.md:443 specifies wall time — crate profile `P1-wall`. |
| N2 | PASS | at build | domain/programs/brief.md:444 specifies cpu time — crate profile `P2-cpu`. |
| N3 | N/A | before build | domain/programs/brief.md:445 specifies phase clocks — n/a: OWNS P38 only; produces no phase clock. |
| N4 | N/A | at build | domain/programs/brief.md:446 specifies start-up keys — n/a: start-up not owned (profiling.md section 3, P4 n). |
| N5 | N/A | at build | domain/programs/brief.md:447 specifies warm and one edit — n/a: not owned (P5 n). |
| N6 | PASS | at build | domain/programs/brief.md:448 specifies cpu samples — `P6-samples` lists ryo_programs. |
| N7 | PASS | at build | domain/programs/brief.md:449 specifies off-cpu per point — clock rows carry `off_cpu_ns`. |
| N8 | PASS | at build | domain/programs/brief.md:450 specifies call time per point — clock rows carry `calls cpu_ns self_cpu_ns wall_ns`. |
| N9 | PASS | at build | domain/programs/brief.md:451 specifies latency distribution — clock rows carry `p50_ns p90_ns p99_ns max_ns`. |
| N10 | N/A | at build | domain/programs/brief.md:452 specifies thread utilisation — n/a: runs no workers. |
| N11 | PASS | at build | domain/programs/brief.md:453 specifies start-up by crate — `P12-startup-ir` lists ryo_programs. |
| N12 | PASS | before build | domain/programs/brief.md:454 specifies instructions, g1 +0.2%, price_by_crate command — the PRICE_BY_CRATE loop of section 5. |
| N13 | PASS | at build | domain/programs/brief.md:455 specifies inclusive instructions and calls — `P14-inclusive`; counts rows carry `calls`. |
| N14 | PASS | at build | domain/programs/brief.md:456 specifies cache misses — `P15-cache-misses`. |
| N15 | PASS | at build | domain/programs/brief.md:457 specifies branch mispredictions — `P16-branch-misses`. |
| N16 | PASS | at build | domain/programs/brief.md:458 specifies hardware counters — cycles and IPC, or `unsupported`. |
| N17 | PASS | at build | domain/programs/brief.md:459 specifies peak rss — `P18-peak-rss`. |
| N18 | PASS | at build | domain/programs/brief.md:460 specifies peak heap — `P19-peak-heap`. |
| N19 | PASS | at build | domain/programs/brief.md:461 specifies heap at peak by crate — `P20-heap-at-peak`. |
| N20 | PASS | at build | domain/programs/brief.md:462 specifies allocator calls, g3 — `P21-alloc-calls`; allocations rows carry `allocs`; the malloc loop of section 5. |
| N21 | PASS | at build | domain/programs/brief.md:463 specifies allocated bytes — `P22-alloc-bytes`; rows carry `alloc_bytes`. |
| N22 | N/A | before build | domain/programs/brief.md:464 specifies allocations independent of n — n/a: not on the per-file path. |
| N23 | N/A | before build | domain/programs/brief.md:465 specifies cell crossings — n/a: touches no cell. |
| N24 | N/A | before build | domain/programs/brief.md:466 specifies retained bytes — n/a: keeps no answers past the run. |
| N25 | PASS | at build | domain/programs/brief.md:467 specifies page faults — the crate's profile reports them. |
| N26 | PASS | at build | domain/programs/brief.md:468 specifies context switches — the crate's profile reports them. |
| N27 | PASS | at build | domain/programs/brief.md:469 specifies cpu migrations — the crate's profile reports them. |
| N28 | PASS | at build | domain/programs/brief.md:470 specifies system calls by crate — `P29-syscalls`: 0 (domain). |
| N29 | PASS | at build | domain/programs/brief.md:471 specifies file bytes by crate — `P30-io-bytes`: 0 (no I/O). |
| N30 | N/A | at build | domain/programs/brief.md:472 specifies kept-store size — n/a: keeps no records. |
| N31 | N/A | before build | domain/programs/brief.md:473 specifies session counters — n/a: feeds no CHECK_SESSION key. |
| N32 | N/A | before build | domain/programs/brief.md:474 specifies node counters — n/a: counts no node runs. |
| N33 | PASS | at build | domain/programs/brief.md:475 specifies rows in and out — counts rows carry rules in and out at `programs.load`. |
| N34 | FAIL | at build | domain/programs/brief.md:476. Load uses subtraction and Bind has no outcome oracle. Finding 7. |
| N35 | PASS | before build | domain/programs/brief.md:477 specifies growth at n and 4n — BENCH line of item 6. |
| N36 | PASS | before build | domain/programs/brief.md:478 specifies micro-bench of every use case through public `new` with `instrumentsoff::new()` — `load/rules`, `bind/rules`. |
| N37 | PASS | before build | domain/programs/brief.md:479. benchmarks/sheet.md:653 and domain/programs/brief.md:358 retain compile-ms, max-case-ms and total-ms. |
| N38 | FAIL | at build | domain/programs/brief.md:480. Requires binary size by linked image but the done-when supplies only the crate profile. Finding 12. |
| N39 | FAIL | at build | domain/programs/brief.md:481. Build-only compile time is required but no build-profile input is supplied in I11/I12. Finding 12. |
| N40 | PASS | at build | domain/programs/brief.md:482 specifies tool: clock — clock row per point in the metered run; none with InstrumentsOff. |
| N41 | PASS | at build | domain/programs/brief.md:483 specifies tool: allocations — allocations row per point. |
| N42 | PASS | at build | domain/programs/brief.md:484. domain/programs/tests.tsv:53 exercises both services and all points via reports_every_point. Actual METER rows await integration. |
| N43 | PASS | at build | domain/programs/brief.md:485 specifies tool: trace — a trace span per point. |
| N44 | PASS | at build | domain/programs/brief.md:486 specifies tool: instructions — Callgrind trace at the points holds only them. |
| N45 | PASS | at build | domain/programs/brief.md:487 specifies tool: samples — point markers in the perf run. |
| N46 | PASS | at build | domain/programs/brief.md:488 specifies tool: heap — heap row per point. |
| N47 | PASS | at build | domain/programs/brief.md:489 specifies tool: hardware — hardware row or `unsupported`. |
| N48 | N/A | at build | domain/programs/brief.md:490 specifies run counters only through the adapter — n/a: reads no run counter itself. |
| N49 | PASS | at build | domain/programs/brief.md:491 specifies every service `new` takes the adapter, generic — LoadEnv::Instruments and BindEnv::Instruments; `profiling.py static domain/programs`. |
| N50 | PASS | before build | domain/programs/brief.md:492 specifies `programspoint` and its from on the listing; no `pointname(` outside types.rs — load/types.rs maps ProgramsPoint through PointName::from. |
| N51 | PASS | before build | domain/programs/brief.md:493 specifies no point in a per-token loop — NOT MEASURED AT A POINT lines of item 6. |
| N52 | FAIL | before build | domain/programs/brief.md:494. The listed generic collaborators omit the scope/catalog collaborator that bind needs. Finding 1. |
| N53 | PASS | at build | domain/programs/brief.md:495 specifies only edges pick the tools — no `ryo_profile`, real tool, clock or span in src; `profiling.py static`. |
| N54 | PASS | before build | domain/programs/brief.md:496. Product uses InstrumentsOff at brief.md:300; gate-nocopy.md section 6 supplies G1/G4/G5/G6 and the no-METER check; actual binary evidence awaits integration. |
| N55 | N/A | before build | domain/programs/brief.md:497 specifies per-step points have a landing gate — n/a: no per-step point. |
| N56 | PASS | before build | domain/programs/brief.md:498 specifies brief has its profile item — item 6; `profiling.py static domain/programs` prints nothing. |
| N57 | PASS | before build | domain/programs/brief.md:499 specifies imports and may import name measure — sheet.md section 9 IMPORTS; item 6 MAY IMPORT. |
| N58 | PASS | before build | domain/programs/brief.md:500 specifies no withdrawn design on the listing — `profiling.py static` (no ledger, no `Timed<T>`). |
| N59 | FAIL | at build | domain/programs/brief.md:501. Only the crate bench directory reaches outputs, with no required join to run/build evidence. Finding 12. |
