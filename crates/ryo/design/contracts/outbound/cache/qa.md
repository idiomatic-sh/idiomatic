# QA: outbound/cache

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 15 blocking findings. Full review with every finding:
`build/codex/review3/cache.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.12`.

Counts: 71 PASS, 33 FAIL, 12 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (13): A4, A7, C7, E3, G1, I4, K1, K4, M5, N12, N35, N36, N56
- Failing lines checked at the build (20): N6, N7, N8, N9, N13, N16, N20, N21, N34, N38, N39, N40, N41, N42, N43, N44,
  N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | outbound/cache/api.txt:37,55,114,122 give the four required headings. |
| A2 | PASS | at build | outbound/cache/spec.md:77,530–531 specify no use-case service and decide reachability of the key/record builders. The measuring point is required by N50. |
| A3 | PASS | before build | outbound/cache/spec.md:530 expressly settles local port ownership for three local adapters and one lint consumer. |
| A4 | FAIL | before build | outbound/cache/spec.md:88 requires implementers to merge updates. outbound/cache/api.txt:60–62 only permits looking up an already-known key. The ordered reader in outbound/cache/moves.tsv:37 is crate-visible. |
| A5 | PASS | before build | outbound/cache/spec.md:288–291 and outbound/cache/api.txt:122–161 remove or hide implementation details with their reasons; recorded stub compile clean. |
| A6 | PASS | at build | outbound/cache/api.txt:115–118 and edges/sdk/api.txt:87–91,261 cover three adapter factories and the separate identity function; discard is test-only wiring. |
| A7 | FAIL | before build | outbound/cache/api.txt:48–52,64–71 spell out derived impls for two unannotated types despite REVIEW-CHECKLIST.md:80. The listing comparator ignores precisely those lines. |
| B1 | PASS | before build | outbound/cache/api.txt:59–75,81–85 name lookup and truncation outcomes; recorded check-plain clean. |
| B2 | PASS | before build | outbound/cache/api.txt:91–104 provides conversions for opaque scalar and borrowed values; no bare method parameter or listed bare primitive field. Recorded check-plain clean. |
| B3 | PASS | before build | outbound/cache/api.txt:56–120 owns storage vocabulary and imports the measure interface; recorded check-types clean. |
| B4 | PASS | before build | outbound/cache/api.txt:41–47,63–76,105–112,119–120 list the variants and exposed fields; private representations are described in outbound/cache/moves.tsv:35–44. Recorded stub compile clean. |
| B5 | PASS | before build | outbound/cache/api.txt:56–61 exposes snapshots and keys; no engine row, column, slot or cell. |
| C1 | PASS | before build | outbound/cache/spec.md:474–494 injects location and instruments once, with memory state local to the instance. |
| C2 | PASS | before build | outbound/cache/api.txt:56–59 has no worker store parameter or result. check-di.py ran clean. |
| C3 | PASS | before build | outbound/cache/api.txt:57,59 supplies only the changes being published; read uses the object's location and identity. |
| C4 | PASS | before build | outbound/cache/api.txt:115–117 is generic in its one collaborator; no cross-crate service held. |
| C5 | PASS | at build | outbound/cache/spec.md:481–485 places dynamic dispatch at a batch boundary; the private record codec dispatch is static (outbound/cache/moves.tsv:34). |
| C6 | PASS | at build | outbound/cache/api.txt:115–117 returns opaque ports; edges/sdk/api.txt:261 wires them. |
| C7 | FAIL | before build | outbound/cache/fit.rs:110–113 replaces the entire snapshot. That fake loses the disjoint update required by outbound/cache/tests.tsv:6. External retaining fakes lack a public merge operation. |
| D1 | PASS | before build | tm-entries.md:189–191,388 places nu-hex 0.4.0 on the outbound crate, as required by PATTERN.md §6.4. |
| D2 | PASS | before build | outbound/cache/brief.md:122–179 and outbound/cache/moves.tsv:31–44 use port, adapter, concept and value roles. check-files.py ran clean. |
| D3 | PASS | before build | outbound/cache/moves.tsv:33–34 splits Records/interface and service. File I/O belongs to the adapter at :26. |
| D4 | PASS | at build | outbound/cache/brief.md:122–179 gives role-specific files and :422,545 requires the Tastemaker size/name gate. Built lengths pending. |
| D5 | PASS | before build | outbound/cache/brief.md:341 and tm-entries.md:191 allow measure alone; recorded graph check clean. |
| E1 | PASS | before build | tm-entries.md:958,965 closes the cache violations. |
| E2 | PASS | before build | tm-entries.md:189–190 places crate-cache and nu-hex-cache on the destination directory. |
| E3 | FAIL | before build | outbound/cache/brief.md:389 explicitly tells the builder the SDK Cache re-export stays. edges/sdk/api.txt:284 retires that type. |
| E4 | PASS | before build | tm-entries.md:817,849 and outbound/cache/brief.md:427 identify the instrument/dispatch/fixture rules, coverage and intent. |
| F1 | PASS | before build | outbound/cache/brief.md:347–357 maps gains 2,10,14,53 to KeptRecord, KeyWriter, read/keep, whole and the codecs; row 48 has no cache-owned program. |
| F2 | PASS | at build | outbound/cache/api.txt:72–73,81 exposes opaque answer records and borrowed record slices. No store cell leaves the engine through these calls. |
| F3 | PASS | before build | outbound/cache/tests.tsv:26 lists allocation and borrowed-cursor checks; no engine cell crossing to count (profiling.md:344). See N22 for its quantitative bound. |
| F4 | PASS | at build | outbound/cache/brief.md:55–96 sets paired three-pass NF, additive bytes, five G1/G3 workloads, Root key cost, K targets and the Tastemaker cell, consistent with gate-outcome.md:625,629. |
| G1 | FAIL | before build | outbound/cache/brief.md:335–339 orders the separate bench to use fixtures. Its library gates them privately under cfg(test), outbound/cache/moves.tsv:9,51; the main bench actually imports its fixture. |
| G2 | PASS | before build | outbound/cache/brief.md:332–334,433 preserves the on-disk store-size source; no cache-owned CHECK_SESSION/event key. See MOVE for the separate publication diagnostic. |
| H1 | PASS | before build | outbound/cache/api.txt:10 states one responsibility, “what a run keeps for the next run.” |
| H2 | PASS | before build | levers.md:208 assigns digest, shard and append strategy to cache; :209–210 assigns warm surrounding work and cross-file contributions elsewhere. |
| I1 | PASS | before build | recorded check-workorders clean; outbound/cache/brief.md:524–532,539–569 gives builder/integrator commands. |
| I2 | PASS | before build | 93 moves, all explicit source objects and numeric intervals resolved, 82 distinct blobs including the postcard glob; outbound/cache/moves.tsv:26,30,58–61. Recorded coverage clean. |
| I3 | PASS | before build | outbound/cache/tests.tsv:3–20,27–39 and outbound/cache/sheet.md:593–610 retain the applicable direct, boxed, SDK and lint cases and explain retired tables/postcard/stamp cases. |
| I4 | FAIL | before build | outbound/cache/brief.md:563–569 loops over five workloads without propagating an intermediate failure; a successful root run can make the command succeed. |
| I5 | PASS | before build | recorded joint stub compile with all targets/features and warnings denied. outbound/cache/brief.md:524 names the crate check. A4 is a separate real-implementation failure. |
| J1 | PASS | before build | recorded check-quotes clean; outbound/cache/sheet.md:179 and :238 match the pinned Store::directory and SDK opening code. |
| J2 | PASS | before build | recorded check-ledger clean. outbound/cache/api.txt:135–139 disposes of ReadStore, OldRowBatch and old port methods; DECISIONS.md:319 indexes cache. |
| J3 | PASS | before build | outbound/cache/brief.md:11–19 and outbound/cache/spec.md:75–92 match outbound/cache/api.txt:56–59,115–120 on snapshot, updates, ownership and factories. |
| K1 | FAIL | before build | dataflow.dot:35,633 shows a direct call from the lint body to CachePort in addition to the cached adapter at :1318. outbound/cache/api.txt:18 reserves that call for cached(C). |
| K2 | PASS | before build | recorded dataflow.py clean; e.g. checks/dataflow_paths.py:981–984 composes the file port. The additional manual graph discrepancy is K1. |
| K3 | PASS | before build | recorded composition probe passed with warnings denied; checks/dataflow_paths.py:979–988 exercises both retaining factories and the identity Result. |
| K4 | FAIL | before build | outbound/cache/fit.rs:105–113 replaces the snapshot in its retaining external fake. :27 and :117–119 also lack a mirrored pinned source line. The clean recorded compile exercises signatures but misses the implementer obligation. |
| L1 | PASS | at build | outbound/cache/api.txt:56–120 and outbound/cache/moves.tsv:33–44 contain generic keys and records; recorded leaks clean. Benchmark corpus names in gate tables identify workloads. |
| L2 | PASS | before build | outbound/cache/spec.md:25–29 assigns all payload semantics to lint; recorded leaks clean. No linter rule, function or special case in the moved storage codec. |
| L3 | PASS | before build | outbound/cache/api.txt:72–73 stores only opaque records; no engine relation/kind/word literal. Recorded leaks clean. |
| L4 | PASS | before build | outbound/cache/moves.tsv:3 and tm-entries.md:191 import no pack or benchmark crate; recorded leaks and graph clean. |
| M1 | PASS | before build | outbound/cache/api.txt:72–73 permits new semantic answers using the same byte records. |
| M2 | PASS | before build | outbound/cache/spec.md:25–29 contains no dependency on who supplied a relation. |
| M3 | PASS | before build | outbound/cache/spec.md:122–126,525 provides the whole-request record for repository-wide answers. |
| M4 | PASS | before build | outbound/cache/spec.md:85–92 opens at the call boundary, outside rule phases; the same record can carry earlier-phase results. |
| M5 | FAIL | before build | outbound/cache/spec.md:36–39 omits a rule's association with an already-framed module catalog. Different semantic inputs can be folded into one key. |
| N1 | PASS | at build | outbound/cache/brief.md:456,550 and profiling.md:322 specify crate P1 plus the paired timing window. |
| N2 | PASS | at build | outbound/cache/brief.md:457,550 and profiling.md:323 specify crate P2 and run-level CPU. |
| N3 | N/A | before build | profiling.md:324; outbound/cache/brief.md:332 names P5/P31 and no session phase clock. |
| N4 | N/A | at build | profiling.md:325 excludes cache from start-up ownership. |
| N5 | PASS | at build | outbound/cache/brief.md:55–56,77–96,332 names warm/edit CPU and wall, same-window bar and K expectations. |
| N6 | FAIL | at build | outbound/cache/brief.md:461,550 only checks a numeric crate-profile value, including zero. profiling.md:386 calls for a warm workload and REVIEW-CHECKLIST.md:239 requires nonzero samples. |
| N7 | FAIL | at build | outbound/cache/brief.md:462 requires off_cpu_ns per point; checks/profiling.py:362–374 can pass absent meter data or absent cache rows. |
| N8 | FAIL | at build | outbound/cache/brief.md:463 requires clock calls and times for each point; checks/profiling.py:365–375 checks only rows present. |
| N9 | FAIL | at build | outbound/cache/brief.md:464 specifies four latency statistics; outbound/cache/brief.md:550–551 supplies no six-point clock capture to validate. |
| N10 | N/A | at build | outbound/cache/spec.md:481–485; cache runs synchronously, owns no worker pool. |
| N11 | N/A | at build | profiling.md:332 marks cache n on P12. |
| N12 | FAIL | before build | outbound/cache/brief.md:563–565 can lose an individual G1 failure; all five must pass. |
| N13 | FAIL | at build | outbound/cache/brief.md:468 covers P14-inclusive; its proof can pass a missing counts row for a cache point (checks/profiling.py:365–375). |
| N14 | PASS | at build | outbound/cache/brief.md:469,550 + profiling.md:405 prescribe attributed Cachegrind P15 measurements. |
| N15 | PASS | at build | outbound/cache/brief.md:470,550 + profiling.md:406 prescribe attributed branch simulation. |
| N16 | FAIL | at build | outbound/cache/brief.md:471,502 requires cycles/IPC or unsupported, but :550–551 provides no required per-point hardware capture. |
| N17 | PASS | at build | outbound/cache/brief.md:472,550 specifies P18; profiling.md:338 provides its crate coverage; RSS is informational at the gate. |
| N18 | PASS | at build | outbound/cache/brief.md:473,550 specifies P19; gate-nocopy.md §6 G2 holds heap on the gate workloads. |
| N19 | PASS | at build | outbound/cache/brief.md:474,550 specifies attributed heap at peak (P20). |
| N20 | FAIL | at build | outbound/cache/brief.md:567–569 can mask an allocator regression; its point proof also skips absent rows (checks/profiling.py:362–375). |
| N21 | FAIL | at build | outbound/cache/brief.md:476,550 provides P22 process attribution; the missing allocations capture can omit every point's alloc_bytes. |
| N22 | PASS | before build | outbound/cache/tests.tsv:26 bounds setup-subtracted blocks per equal-size file record at 4N by the per-record cost at N, and checks zero extra blocks per decoded field. The total can grow as Kept owns one box per nonempty record (outbound/cache/api.txt:72). |
| N23 | N/A | before build | profiling.md:344 marks cache n; outbound/cache/api.txt:72 has record bytes, no engine cell reads. |
| N24 | N/A | before build | profiling.md:345 and outbound/cache/brief.md:479 assign this retained result measure to execute. |
| N25 | PASS | at build | profiling.md:346 and outbound/cache/brief.md:480,550 require process minor/major faults. |
| N26 | PASS | at build | profiling.md:347 and outbound/cache/brief.md:481,550 require both context-switch measures. |
| N27 | PASS | at build | profiling.md:348 and outbound/cache/brief.md:482,550 require migrations. |
| N28 | PASS | at build | profiling.md:405–406, outbound/cache/brief.md:483 require attributed I/O syscall counts; file adapter does I/O. |
| N29 | PASS | at build | profiling.md:405–406, outbound/cache/brief.md:484 require attributed file bytes. |
| N30 | PASS | at build | outbound/cache/brief.md:56,71,77–84,332–334 specifies additive byte floors, store-files and store-bytes, including Tastemaker. |
| N31 | N/A | before build | profiling.md:352; outbound/cache/brief.md:486 gives no cache-owned CHECK_SESSION/UNANSWERED/epoch keys. |
| N32 | N/A | before build | profiling.md:353; cache executes no nodes, outbound/cache/spec.md:25–31. |
| N33 | N/A | at build | profiling.md:354 marks cache n for operator/fill rows; outbound/cache/spec.md:507–512 may count records at its own boundaries. |
| N34 | FAIL | at build | outbound/cache/brief.md:323 counts found/empty for the entire snapshot, although outbound/cache/api.txt:60,75–76 can miss any requested scope inside a nonempty snapshot. |
| N35 | FAIL | before build | outbound/cache/brief.md:337–339 scales scopes for reads; outbound/cache/spec.md:338–341 caps retained scopes at eight, so 8 vs 32 input scopes gives equal read work and discard always reads empty. |
| N36 | FAIL | before build | outbound/cache/brief.md:335–339 requires an external bench using private, cfg(test)-only fixtures (outbound/cache/moves.tsv:9). |
| N37 | N/A | before build | profiling.md:358; cache compiles no rules. |
| N38 | FAIL | at build | outbound/cache/brief.md:550–551 only produces run data; profiling.md:408 assigns P39 to a separate build profile. |
| N39 | FAIL | at build | outbound/cache/brief.md:550–551 omits the build-profile input for P40; benchmarks/verify.py:125–131 joins the two. |
| N40 | FAIL | at build | outbound/cache/brief.md:495,550–551 never requires a six-point clock capture and comparison with Off. |
| N41 | FAIL | at build | outbound/cache/brief.md:496,550–551 never verifies one allocations row per cache point. |
| N42 | FAIL | at build | outbound/cache/tests.tsv:59 proves the RecordingInstruments fixture; outbound/cache/brief.md:497,551 does not verify six metered counts rows. |
| N43 | FAIL | at build | outbound/cache/brief.md:498,551 does not require a trace file with a span for each entered cache point. |
| N44 | FAIL | at build | outbound/cache/brief.md:499,550 only names outputs; no point-only Callgrind capture verified. |
| N45 | FAIL | at build | outbound/cache/brief.md:500,551 checks no point markers in a metered perf run. |
| N46 | FAIL | at build | outbound/cache/brief.md:501,551 can pass without a heap row for any cache point. |
| N47 | FAIL | at build | outbound/cache/brief.md:502,551 can pass without point-level hardware evidence or an explicit unsupported result. |
| N48 | N/A | at build | outbound/cache/brief.md:503; cache owns none of the historical run clocks/counters. |
| N49 | PASS | at build | outbound/cache/api.txt:115–117 injects generic I in every adapter; outbound/cache/moves.tsv:17,21,26 retains it. Recorded profiling static clean. |
| N50 | PASS | before build | outbound/cache/api.txt:41–53 enumerates six typed points and From; outbound/cache/brief.md:320–321 maps their stable names. |
| N51 | PASS | before build | outbound/cache/brief.md:324–328 excludes key, scope and record operations inside element loops. |
| N52 | PASS | before build | outbound/cache/brief.md:329–331 and outbound/cache/spec.md:474–493 agree on injected store/kit, private per-record codec. |
| N53 | PASS | at build | outbound/cache/moves.tsv:3, outbound/cache/brief.md:318,596 keep tools at the edge, with measure alone in product deps. |
| N54 | PASS | before build | outbound/cache/brief.md:318–319 specifies Off; gate-nocopy.md §6 G1/G4–G6 and benchmarks/verify.py:60–93 specify symbol and stderr gates; actual binaries pending. |
| N55 | N/A | before build | outbound/cache/brief.md:340; no per-step point exists. |
| N56 | FAIL | before build | outbound/cache/brief.md:315–343 has all PROFILE headings, but :550–551's stated successful completion cannot follow from just the named inputs. |
| N57 | PASS | before build | outbound/cache/brief.md:341, outbound/cache/api.txt:16 and tm-entries.md:191 agree on measure. Recorded graph/static clean. |
| N58 | PASS | before build | outbound/cache/api.txt:37–120 uses only Instruments and typed points; recorded profiling static clean. |
| N59 | FAIL | at build | outbound/cache/brief.md:551 calls outputs on the crate bench profile alone; checks/profiling.py:318 requires P39/P40 and profiling.md:386 also requires warm-run evidence. |
