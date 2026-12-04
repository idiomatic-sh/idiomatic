# QA: domain/symbols

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 10 blocking findings. Full review with every finding:
`build/codex/review3/symbols.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.4`.

Counts: 67 PASS, 15 FAIL, 34 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (9): C7, D1, F1, F3, I2, I3, I4, K4, N56
- Failing lines checked at the build (6): F2, N6, N11, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:30,91,94,99 gives all three sections and the retirement list in order. |
| A2 | PASS | at build | api.txt:31–43 has one trait per domain concept; the public values and their operations have consumers (sheet.md:518–525). These are service concepts with local implementations under tm-entries.md:100,345–347; their service tests are beside them (moves.tsv:28–31). |
| A3 | N/A | before build | api.txt:91–92 declares no required port. |
| A4 | N/A | before build | api.txt:91–92 has no port for an adapter to implement. The external domain trait impls compile at fit.rs:196,217. |
| A5 | PASS | before build | api.txt:99–122 documents retirement/ownership; opaque storage at spec.md:142–151, private-layout compile-fail case tests.tsv:19; recorded stub compile. |
| A6 | N/A | at build | api.txt:94–95; no adapter factory. |
| A7 | PASS | before build | brief.md:519–521 requires the built listing comparison and a real downstream root_contract; tests.tsv:23 covers exports, conversions, bounds and implementations. |
| B1 | PASS | before build | api.txt:75–77 returns Found or Missing; check-plain recorded clean. |
| B2 | PASS | before build | api.txt:64–74 uses opaque values; spec.md:116–122 shows private fields. Standard conversions/const constructors and the stream bound are the precise forms admitted by checks/check-plain.py:155–167. Recorded clean. |
| B3 | PASS | before build | api.txt:64–89 defines then re-exports each value once; distinction from file Symbol at api.txt:6–8. check-types recorded clean. |
| B4 | PASS | before build | api.txt:44,50,64–80 gives opaque structs and complete enum alternatives; spec.md:116–147 describes the hidden fields. Recorded compile. |
| B5 | PASS | before build | api.txt:31–55 lends text and names counts, ids and values; no row, column, slot or dictionary storage layout crosses. |
| C1 | N/A | before build | spec.md:275–283 identifies pure value operations with no persistent service dependency. |
| C2 | PASS | before build | api.txt:31–55 passes no store, store factory or Tables-bound parameter. check-di silent. |
| C3 | PASS | before build | api.txt:32–35,41–55 takes the spelling, ID, stream/output or value being acted upon; text borrows self. |
| C4 | N/A | before build | spec.md:275–283 has no injected type or service environment. |
| C5 | PASS | at build | spec.md:55–69 and api.txt:31–43 use static calls; no dyn domain trait. |
| C6 | PASS | at build | brief.md:257–265 composes no concrete adapter; Dictionary and FrozenDictionary are domain values. |
| C7 | FAIL | before build | brief.md:401 and tests.tsv:3–23 use the real value; the external fake in fit.rs:188 is compile-only. Finding 8. |
| D1 | FAIL | before build | Correct namespace placement at tm-entries.md:99–101, but sheet.md:492–493 omits the domain value companions required at PATTERN.md:235. Finding 7. |
| D2 | PASS | before build | check-files silent; the existing listed destinations at moves.tsv:20–34,39–48 and sheet.md:485–507 have allowed roles. Missing files are assessed under I2. |
| D3 | PASS | before build | sheet.md:489–491,501–503 puts traits in interface.rs and local impls in service.rs; brief.md:261–265 excludes I/O. |
| D4 | PASS | at build | sheet.md:471–475 names the domain enforcement, sheet.md:485–507 gives role filenames, brief.md:405,548 requires tm check on the built tree. Actual lengths await implementation. |
| D5 | PASS | before build | sheet.md:581–585, brief.md:43–45,93–95 and tm-entries.md:101 agree on zero Ryo imports; check-graph recorded clean. |
| E1 | PASS | before build | tm-entries.md:947 marks all eight symbols violation rows FIXED. |
| E2 | PASS | before build | tm-entries.md:99–100 places crate-symbols and domain-symbols on crates/domain/idiomatic-sh-ryo-symbols. |
| E3 | PASS | before build | tm-entries.md:96–101,293 and brief.md:373–377 place the new crate and its dependency rules; no symbols-specific old-path check is carried forward unplaced. |
| E4 | PASS | before build | tm-entries.md:393–396,477–493,845 specifies static dispatch, no cell copies, test features and profiling placement; no environment required. |
| F1 | FAIL | before build | perf-gains.tsv:14,22,23,40 all have named interfaces at brief.md:335–338, but the claimed keeper of row 39 changes sparse reads at spec.md:247. Finding 2. |
| F2 | FAIL | at build | Byte views borrow, yet spec.md:270 and domain/operators/api.txt:775,783 still cross a mutating render boundary per successful row; finding 4. |
| F3 | FAIL | before build | tests.tsv:20,22 checks warmed allocation and an independent stream, not the provider-backed N/4N allocation and crossing guarantee of brief.md:244–246. Finding 4. |
| F4 | PASS | at build | brief.md:56–83,335–352 includes G1 with floor/total, G3 separately, same-window three-pass NF and D7 targets (upgrades.md:369–373,382). gate-nocopy.md:87–89,175. |
| G1 | PASS | before build | B:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:54–62 clears between rounds; api.txt:52 preserves the operation. benchmarks/sheet.md:323,423 assigns registration and real writes; brief.md:354–362 covers the new bench and end-to-end workloads. |
| G2 | N/A | before build | brief.md:319,416: OWNS none; no stderr key or tracing event originates in symbols. |
| H1 | PASS | before build | sheet.md:17–20 owns “The text dictionary”; other run state has named owners. |
| H2 | PASS | before build | levers.md:179,240, upgrades.md:386 and sheet.md:555–561 isolate the representation and L8 option; multi-crate translation work is explicitly attributed separately. |
| I1 | PASS | before build | Recorded check-workorders clean; brief.md:503–537,541–565 gives commands and assigned roles. Correctness of their inputs is I4. |
| I2 | FAIL | before build | The 46 current manifest rows have real source ranges where specified, but required files are absent at moves.tsv:42–47. Finding 7. |
| I3 | FAIL | before build | Six restated names and four language rows account for the ten names (tests.tsv:3–8, outbound/language/tests.tsv:20–21); the original AfterFixed assertion is lost. Finding 6. |
| I4 | FAIL | before build | brief.md:554 invokes a checker on an incomplete input by construction; finding 9. The other builder and integrator commands and their expected results are at brief.md:507–537,545–565. |
| I5 | PASS | before build | Recorded all-targets/all-features compile, all 32 packages, zero errors/warnings. The Rust dictionary interfaces themselves admit implementations; the missing language-owned fixed bound is a consumer FIT failure. |
| J1 | PASS | before build | Recorded check-quotes clean; examples independently confirmed at sheet.md:344–345,378,411–413,571 against cited revisions. |
| J2 | PASS | before build | Recorded check-ledger clean; api.txt:103–156 assigns the replaced surface. |
| J3 | PASS | before build | spec.md:12–27,55–99 matches the six trait operations and two value roles in api.txt:31–60. Introductory shorthand in the work order is note 11. |
| K1 | PASS | before build | dataflow.dot:402–405,776–778,1047 shows both traits, both implementers, all three impls and Intern extending Lookup, matching api.txt:31,58–60. No port/environment/builds edge owed. |
| K2 | PASS | before build | Recorded dataflow check clean; dataflow.dot:642,715,1049,1052,1075 includes consuming calls. |
| K3 | PASS | before build | Recorded whole-workspace composition probe compiled with warnings denied; REVIEW-CHECKLIST.md:186 identifies that target. |
| K4 | FAIL | before build | Recorded fit compilation passed; the translation probe at fit.rs:50–55 reverses the source resolution order. Finding 3. |
| L1 | PASS | at build | api.txt:31–89 has generic text/identity vocabulary and no language-specific names, kinds or relations; leaks recorded clean. |
| L2 | PASS | before build | spec.md:18–27 and api.txt:31–89 define no rule-specific behavior; leaks recorded clean. |
| L3 | PASS | before build | sheet.md:370–380 sources fixed names from the walk vocabulary; moves.tsv:35–36 leaves kind/field/link bookkeeping outside symbols. |
| L4 | PASS | before build | brief.md:43–45,93–95 lists only hashing libraries and development tools; neither pack nor linter crate is read. Recorded leaks and graph clean. |
| M1 | PASS | before build | api.txt:32–43 numbers arbitrary spellings independent of relation family. |
| M2 | PASS | before build | spec.md:18–27,48 requires no parser or particular supplier of the bytes. |
| M3 | PASS | before build | api.txt:53–55 and spec.md:248–255 retain global seeds/worker handover and answer-local words across files. |
| M4 | PASS | before build | api.txt:48–55 permits a whole-program vocabulary to be built and frozen ahead of file work. |
| M5 | PASS | before build | moves.tsv:17,37 and tests.tsv:9,11–12 distinguish reserved identities and preserve bytes; case folding is a separate operator cache. |
| N1 | PASS | at build | brief.md:439 — P1 bench and gate wall cells, profiling.md:322 and brief.md:59–83. |
| N2 | PASS | at build | brief.md:440 — P2 bench CPU and run cells, profiling.md:323 and gate-outcome.md section 8. |
| N3 | N/A | before build | brief.md:441 — no phase clock in this crate (profiling.md section 3 P3 `n`). See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N4 | N/A | at build | brief.md:442 — not a start-up owner. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N5 | N/A | at build | brief.md:443 — does not own them. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N6 | FAIL | at build | brief.md:444 — P6 can be zero and the crate-only check cannot witness a nonzero workload sample; checks/profiling.py:355–362. Finding 9. |
| N7 | N/A | at build | brief.md:445 — no point (crossed per token). See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N8 | N/A | at build | brief.md:446 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N9 | N/A | at build | brief.md:447 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N10 | N/A | at build | brief.md:448 — runs no workers. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N11 | FAIL | at build | brief.md:449 — No zero-file input in this acceptance check; profiling.md:275 identifies the required workload. Finding 9. |
| N12 | PASS | before build | brief.md:450 — G1 command at brief.md:560–561, baseline floor and total at brief.md:550; gate-nocopy.md:175,179. |
| N13 | PASS | at build | brief.md:451 — P14 via workload attribution, profiling.md:334,405; no local points. |
| N14 | PASS | at build | brief.md:452 — P15 cache events by crate, profiling.md:335,405. |
| N15 | PASS | at build | brief.md:453 — P16 branch events by crate, profiling.md:336,405. |
| N16 | PASS | at build | brief.md:454 — P17 hardware reading or unsupported, profiling.md:337; no local point. Host measurements outstanding. |
| N17 | PASS | at build | brief.md:455 — P18 RSS on bench/run, profiling.md:338,407; run RSS is informational. |
| N18 | PASS | at build | brief.md:456 — P19 bench and run heap; same-window heap1/heap10 bars spelled out at brief.md:69–83. |
| N19 | PASS | at build | brief.md:457 — P20 attributed peak bytes, profiling.md:340,405. |
| N20 | PASS | at build | brief.md:458 — P21 allocator calls, G3 +0.5% at brief.md:58,551–563; no local allocations point. |
| N21 | PASS | at build | brief.md:459 — P22 allocated bytes by crate, profiling.md:342,405; no local point. |
| N22 | PASS | before build | brief.md:460 — tests.tsv:20 prebuilds and warms entry and spelling capacity, clears, then replays the same prefix. Both N and 4N must allocate zero. |
| N23 | N/A | before build | brief.md:461 — touches no cell. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N24 | N/A | before build | brief.md:462 — keeps no answers past the run. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N25 | PASS | at build | brief.md:463 — P26 minor and major faults on the crate bench, profiling.md:346,407. |
| N26 | PASS | at build | brief.md:464 — P27 voluntary and involuntary switches on the crate bench, profiling.md:347,407. |
| N27 | PASS | at build | brief.md:465 — P28 migrations on the crate bench, profiling.md:348,407. |
| N28 | PASS | at build | brief.md:466 — P29 syscall attribution must be zero in this domain crate; checks/profiling.py:319,361–362. |
| N29 | PASS | at build | brief.md:467 — P30 I/O bytes must be zero; checks/profiling.py:319,361–362. |
| N30 | N/A | at build | brief.md:468 — keeps no records. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N31 | N/A | before build | brief.md:469 — feeds no session counter. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N32 | N/A | before build | brief.md:470 — counts no node runs. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N33 | N/A | at build | brief.md:471 — makes no rows at a point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N34 | N/A | at build | brief.md:472 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N35 | PASS | before build | brief.md:473 — brief.md:320–326,358 specifies all three growth measures at N and 4N and the performance/symbols lock; recorded static check clean. |
| N36 | PASS | before build | brief.md:474 — moves.tsv:32,41 registers the Divan target; brief.md:320–326 enumerates all thirteen trait/value operations. |
| N37 | N/A | before build | brief.md:475 — compiles no rules. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N38 | FAIL | at build | brief.md:476 — I10 lacks the linked-image P39 build input; benchmarks/verify.py:128–131. Finding 9. |
| N39 | FAIL | at build | brief.md:477 — I10 lacks the P40 compile-time build input; profiling.md:408. Finding 9. |
| N40 | N/A | at build | brief.md:478 — no point drives a slot. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N41 | N/A | at build | brief.md:479 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N42 | N/A | at build | brief.md:480 — no point, so no such test owed. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N43 | N/A | at build | brief.md:481 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N44 | N/A | at build | brief.md:482 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N45 | N/A | at build | brief.md:483 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N46 | N/A | at build | brief.md:484 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N47 | N/A | at build | brief.md:485 — no point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N48 | N/A | at build | brief.md:486 — reads no run counter (OWNS none). See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N49 | N/A | at build | brief.md:487 — no service and no constructor of one (api.txt:91-92). See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N50 | N/A | before build | brief.md:488 — POINTS none, so no `SymbolsPoint`; no `PointName(` in src. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N51 | PASS | before build | brief.md:489 — brief.md:309–315 names the unmetered token and cell calls; profiling.md:364–365 assigns enclosing service measurement. |
| N52 | PASS | before build | brief.md:490 — spec.md:275–295 and brief.md:316–318: the per-token representation is private, the values accept no collaborator; current worker-copy policy is specified at upgrades.md:310. |
| N53 | PASS | at build | brief.md:491 — Production dependencies at brief.md:93–97 are hash/index only; the dhat allocator is confined to a development test at moves.tsv:39. No clock or tool is constructed in the engine. |
| N54 | PASS | before build | brief.md:492 — brief.md:273,492 and gate-nocopy.md:87–92 require Off, instruction/image and binary checks; actual linked binaries await the gate. |
| N55 | N/A | before build | brief.md:493 — no per-step point. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N56 | FAIL | before build | brief.md:494 — The labels exist at brief.md:294–329 but DONE WHEN I10 cannot pass on a conforming split run/build output. Finding 9. |
| N57 | N/A | before build | brief.md:495 — takes no kit and does not depend on measure. See brief.md:295–319 and the sym column of profiling.md:320–361. |
| N58 | PASS | before build | brief.md:496 — api.txt:30–95 contains no retired measuring design; recorded profiling static clean. |
| N59 | FAIL | at build | brief.md:497 — I9/I10 use only the crate run file, never the required joined evidence. Finding 9. |
