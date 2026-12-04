# QA: domain/measure

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 13 blocking findings. Full review with every finding:
`build/codex/review3/measure.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.1`.

Counts: 55 PASS, 20 FAIL, 41 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (8): A7, I3, I4, J3, N12, N36, N54, N56
- Failing lines checked at the build (12): A2, F4, N6, N11, N14, N16, N20, N25, N26, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:16,66,69,109 contains the four ordered headings including the empty ports section. |
| A2 | FAIL | at build | api.txt:17–21 has the one correctly named trait, but moves.tsv:15 and tm-entries.md:807 exclude the shared contract file prescribed at REVIEW-CHECKLIST.md:75 (#1). |
| A3 | N/A | before build | api.txt:66–67 declares no consumed port; shared Instruments consumers are identified at spec.md:58. |
| A4 | PASS | before build | api.txt:17–25,32–35,41–44,50–59 exposes start and the inputs, including a constructible unit start; fit.rs:133–141 implements an outside adapter. Recorded stub build clean. |
| A5 | PASS | before build | api.txt:109 onward gives removal reasons for the tool kit and its associated names; production and fixture visibility separated at :76. Recorded stub check clean. |
| A6 | PASS | at build | brief.md:174–177 gives one constructor per local adapter and the composing edges/test fixtures; the two Off names at api.txt:70–75 are aliases for the same factory. |
| A7 | FAIL | before build | api.txt:26–31 republishes derived impls; brief.md:409–418 lacks a generic assertion of the trait's own supertraits on the real crate (#2, #11). |
| B1 | PASS | before build | api.txt:17–21 has an associated Start and named values throughout; check-plain recorded clean. |
| B2 | PASS | before build | api.txt:22–25,32–35 and spec.md:144–152,167 use private representations. The reciprocal conversion and const construction forms are the explicitly checked scalar boundary in checks/check-plain.py:133–163; recorded clean. |
| B3 | PASS | before build | api.txt:22,32,41,50,59 defines the point vocabulary once; outbound/profile/api.txt:41 consumes the shared trait and outbound/language/api.txt:1115 re-exports the helper. check-types recorded clean. |
| B4 | PASS | before build | api.txt:86,90–93 declares the snapshot field and three full event variants; spec.md:115–117,144–152,167 identifies the opaque backing state. Stub compile clean. |
| B5 | PASS | before build | api.txt:19–21 passes counts of work consumed/produced; none exposes a cell buffer, slot, table or row layout. |
| C1 | N/A | before build | spec.md:273–280 has no service requiring external collaborators. |
| C2 | PASS | before build | api.txt:19–21 takes no store or factory; check-di.py returned clean in this review. |
| C3 | PASS | before build | api.txt:19–21,79–80 consumes only the point, start, counts or outcome being acted upon; no lent worker state retained. |
| C4 | N/A | before build | spec.md:273–280 has zero injected dependencies and no held foreign service. |
| C5 | PASS | at build | api.txt:17 bounds Instruments by Clone; fit.rs:89 erases the owning walk service, not Instruments. |
| C6 | PASS | at build | brief.md:174–184 assigns concrete tool selection to compositions, benches and tests; no foreign concrete implementation is a normal dependency. |
| C7 | PASS | before build | fit.rs:133–141 is a short fake impl; tests.tsv:5–9 drives the recorder and snapshot balance checks. |
| D1 | PASS | before build | tm-entries.md:806–807 places crate/domain on the actual folder; sheet.md:97–125 lists one domain concept. |
| D2 | PASS | before build | moves.tsv:3–33 and sheet.md:200–234 use the permitted file roles, fixture subtree, case harness and adjacent value modules. check-files.py returned clean in this review. |
| D3 | PASS | before build | moves.tsv:6–8 places trait/implementation in interface.rs/service.rs, and spec.md:278–280 excludes I/O. |
| D4 | PASS | at build | brief.md:85–122 defines small, single-purpose destinations; :303 requires small files. No catch-all destination. Actual size lint awaits source. |
| D5 | PASS | before build | sheet.md:265 and brief.md:234 both specify no normal imports; check-graph recorded clean. |
| E1 | PASS | before build | tm-entries.md:927 (section 5.15) lists no open measure violation, consistent with its new-crate inventory in brief.md:127. |
| E2 | PASS | before build | tm-entries.md:806–807 explicitly lists crate-measure and domain-measure with the new folder. |
| E3 | N/A | before build | brief.md:125–128 assigns only new paths; no corresponding old measure crate path to repoint. |
| E4 | PASS | before build | tm-entries.md:481,814–817 provides the rule drafts with intent/scope, including the manifest rule. Missing installable assets are a separate I4 failure (#3). |
| F1 | N/A | before build | perf-gains.tsv:1 identifies the crate column; no live gain assigns measure. spec.md:251 identifies only its own zero-cost obligation. |
| F2 | N/A | at build | api.txt:19–21 has no store data; api.txt:86 is a test-only event snapshot. |
| F3 | N/A | before build | spec.md:58,253–257 crosses per point with counts already held; no cell data reaches this crate. |
| F4 | FAIL | at build | brief.md:64–70 names G1, workloads, same-window medians and no gain of its own, but :67 applies the wrong arithmetic to store and judges info cells (#4). |
| G1 | PASS | before build | benchmarks/sheet.md:424–425 and edges/sdk/api.txt:80 have the needed construction routes; api.txt:70–75 supplies the Off with the original zero-work role. |
| G2 | N/A | before build | spec.md:90–92,306 assigns printing to the edge and lint. Measure emits no gate stderr/event itself. |
| H1 | PASS | before build | sheet.md:49 identifies one responsibility, the contract of measuring at points. |
| H2 | N/A | before build | sheet.md:253–255 and levers.md:178–217 assign no independent performance lever here. |
| I1 | PASS | before build | brief.md:390–406,422–434 specifies builder/integrator commands; check-workorders recorded clean. Whether they establish their claims is I4. |
| I2 | PASS | before build | moves.tsv:3–33 specifies newly made files throughout, no nonexistent revision or range; brief.md:149 locates the two integration files. coverage recorded clean. |
| I3 | FAIL | before build | No historical tests to transplant (brief.md:204). tests.tsv:4–9 misses the recorder's run of the common adapter contract (#9). |
| I4 | FAIL | before build | brief.md:426,454,466–467 cannot deliver the promised TM and profile results or guarantee one-worker pricing (#3, #5, #6); B2's output condition also needs correction (#11). |
| I5 | PASS | before build | Recorded 32-package stub check, all targets/features, zero warnings/errors; api.txt:17–21,70–82 has realizable local implementations. |
| J1 | PASS | before build | check-quotes recorded clean. sheet.md:70–74 matches 2a207464c:crates/ryo/crates/values/src/profile.rs:19,83–84,102,113. |
| J2 | PASS | before build | check-ledger recorded clean; spec.md:300–311 and mechanisms.md:184 document the retained measuring trait and the dropped ledger. |
| J3 | FAIL | before build | sheet.md:165–168 gives the wrong profiler entry and output scope; outbound/profile/spec.md:64,71–72 and edges/cli/api.txt:46 specify the actual route (#8). |
| K1 | PASS | before build | dataflow.dot:356–368,761–762,1234–1236,1459,1509,1563 contains Instruments, adapters, implements, calls and composition edges. Accessor label note #14 does not alter those connections. |
| K2 | PASS | before build | Recorded clean dataflow check; sample visible construction and implementation at dataflow.dot:761,1235,1459. |
| K3 | PASS | before build | Recorded composition package passed with warnings denied; edges/sdk/api.txt:79–80 and api.txt:70–75 support its two constructors. |
| K4 | PASS | before build | fit.rs:30–33,60–63,87–102,105–121,152–166,169–198 probes erasure, worker ownership, flat/qualified exports, const construction and nested calls. Recorded fit target compiled; its claims are type-level. |
| L1 | PASS | at build | api.txt:17–25 and moves.tsv:20 describe opaque caller-owned names; no named language in the listing, moved source, sheet's interfaces or test cases. spec.md:176 illustrates attribution only. leaks recorded clean. |
| L2 | PASS | before build | api.txt:17–21 counts generic work; tests.tsv:3–16 has no rule ID or linter special case. leaks recorded clean. |
| L3 | PASS | before build | spec.md:44–45,175–177 leaves point names with emitters; no engine relation, kind or parser word is declared here. |
| L4 | PASS | before build | sheet.md:265–270 gives no normal dependency; moves.tsv:16 defines a synthetic crate bench, no rule pack reader. leaks and check-graph recorded clean. |
| M1 | PASS | before build | api.txt:19–21 takes identifiers and counts independent of any relation family. |
| M2 | N/A | before build | spec.md:32–37 has no relation producer or parser assumption. |
| M3 | N/A | before build | api.txt:19–21 carries no fact/result scope or constraint on how repository answers reach a rule. |
| M4 | PASS | before build | spec.md:43,58 permits any phase or call to own a point, including work before the first file. |
| M5 | N/A | before build | spec.md:12–23 processes measuring events, no semantic facts to fold or drop. |
| N1 | PASS | at build | brief.md:236–243,337 and profiling.md:407 assign wall time to the crate benchmark/profile. Actual readings pending. |
| N2 | PASS | at build | brief.md:338 and profiling.md:407 assign CPU time to the same crate workload. |
| N3 | N/A | before build | brief.md:226,339 owns no phase clock; spec.md:306 assigns the live/clock reports elsewhere. |
| N4 | N/A | at build | brief.md:340; this library owns no process start-up. |
| N5 | N/A | at build | brief.md:341; it owns no warm/edit operation or cache. |
| N6 | FAIL | at build | brief.md:342 plus checks/profiling.py:355–362 accepts zero CPU samples (#7). |
| N7 | N/A | at build | brief.md:223 has no point to emit off-CPU ns. |
| N8 | N/A | at build | brief.md:223 has no point for call or self CPU time. |
| N9 | N/A | at build | brief.md:223 has no point for latency percentiles. |
| N10 | N/A | at build | brief.md:346 and spec.md:291: the library runs no production workers. Contract exercises use test threads. |
| N11 | FAIL | at build | brief.md:347 claims P12 from the profile, but :432 collects a crate bench, not the specified zero-file image workload (#15). |
| N12 | FAIL | before build | brief.md:456–460 has the map and PRICE_BY_CRATE=1, but :454 does not select the agreed one-CPU trace (#5). |
| N13 | PASS | at build | brief.md:349 assigns P14-inclusive to the profile; no own point requires a calls row. |
| N14 | FAIL | at build | brief.md:350 accepts the aggregate output check without checking the three required cache-miss counts (#16 below). |
| N15 | PASS | at build | brief.md:351 requires the P16 branch-miss figure for the library. |
| N16 | FAIL | at build | brief.md:352 calls for cycles and IPC, but one scalar suffices to pass its output check (#16). |
| N17 | PASS | at build | brief.md:353 assigns P18 peak RSS to the crate profile; gate-outcome.md:199–201 marks RSS informational. |
| N18 | PASS | at build | brief.md:354 assigns P19 peak heap; gate-outcome.md:199–200 identifies heap high water as the judged peak. |
| N19 | PASS | at build | brief.md:355 requires P20 heap-at-peak by library. Zero attribution is possible. |
| N20 | FAIL | at build | brief.md:356,462–464 uses the correct +0.5% program allocator bar, but the underlying one-worker price run uses unspecified affinity (#5). No local point allocation row is required. |
| N21 | PASS | at build | brief.md:357 requires attributed P22 allocation bytes; no own point to emit alloc_bytes. |
| N22 | N/A | before build | brief.md:358; no production per-file allocation/work loop. Off is zero-sized (spec.md:251). |
| N23 | N/A | before build | brief.md:359; no cell is read or copied. |
| N24 | N/A | before build | brief.md:360; this crate retains no answers past a run. |
| N25 | FAIL | at build | brief.md:361 promises minor and major faults but the output check accepts a single number (#16). |
| N26 | FAIL | at build | brief.md:362 promises voluntary and involuntary switches but the output check accepts one number (#16). |
| N27 | PASS | at build | brief.md:363 requires P28 CPU migrations for the crate profile. |
| N28 | PASS | at build | brief.md:364 requires zero domain syscalls; checks/profiling.py:319–320,361–362 explicitly rejects a nonzero value. |
| N29 | PASS | at build | brief.md:365 requires zero P30 file bytes; checks/profiling.py:361–362 rejects nonzero attribution to measure. |
| N30 | N/A | at build | brief.md:366; owns no stored records. |
| N31 | N/A | before build | brief.md:226,367 and spec.md:306; measure neither generates nor prints the session keys. |
| N32 | N/A | before build | brief.md:368; no node-run counter or run event. |
| N33 | N/A | at build | api.txt:20 supplies two counts to other crates' points. Measure makes no result rows (brief.md:369). |
| N34 | N/A | at build | api.txt:21 supplies the operation for others. Measure decides no found/missing/refused outcome (brief.md:370). |
| N35 | PASS | before build | moves.tsv:16, brief.md:227–229,255 require N/4N, the three named metrics and performance/measure; profiling.md:407 defines the shared comparison. Lock and numbers are future build evidence. |
| N36 | FAIL | before build | brief.md:372 does not prescribe benchmarks for the public snapshot and per-point entry queries (#10). |
| N37 | N/A | before build | brief.md:373; measure compiles no rule and runs no rule cases. |
| N38 | FAIL | at build | brief.md:374,432–433 does not obtain binary bytes from the build profile (#6). |
| N39 | FAIL | at build | brief.md:375,432–433 does not obtain compile time from the build profile (#6). |
| N40 | N/A | at build | brief.md:223; no local point for a clock row. |
| N41 | N/A | at build | brief.md:223; no local point for an allocations row. |
| N42 | N/A | at build | brief.md:223; no points for an enters-every-point test. The shared recorder/helper has its own tests (tests.tsv:5–9). |
| N43 | N/A | at build | brief.md:223; no local trace span. |
| N44 | N/A | at build | brief.md:223; no instruction-adapter point. The bench's external Ir check is separate (brief.md:468–482). |
| N45 | N/A | at build | brief.md:223; no local sample-adapter marker. External P6 still applies. |
| N46 | N/A | at build | brief.md:223; no local heap-snapshot point. |
| N47 | N/A | at build | brief.md:223; no local hardware point. External P17 still applies. |
| N48 | N/A | at build | spec.md:90–92,306 exposes no run-clock implementation here; outbound/profile/api.txt:44–45,62 supplies it. |
| N49 | N/A | at build | brief.md:201–203,222; Off and recorder implement the instrument itself and take no nested instrument. tm-entries.md:814 excludes this crate from the rule. |
| N50 | N/A | before build | brief.md:223 specifies POINTS none; the shared PointName is available to crates with points. |
| N51 | PASS | before build | spec.md:253–257,291–294 rules out point-only counting and own points in any element loop; static check recorded clean. |
| N52 | PASS | before build | spec.md:273–280 and brief.md:225. Adapters are swappable by consumers; there is no collaborator to inject inside Off or recorder. |
| N53 | PASS | at build | sheet.md:20–37,265 and tm-entries.md:815 put real tools outside measure; profiling static clean. The GateKit example in tm-entries.md:829–832 is marked historical at :791–792. |
| N54 | FAIL | before build | brief.md:442–452 covers G4/G5, gate-nocopy.md:92 covers G6, but brief.md:454 fails to select the required one-worker G1 conditions (#5). No built-image result claimed. |
| N55 | N/A | before build | brief.md:233 explicitly says no per-step point of its own. |
| N56 | FAIL | before build | brief.md:221–243 has the PROFILE fields and expected results, but its final command requires an impossible run-only result (#6); static format check recorded clean. |
| N57 | N/A | before build | sheet.md:265 and brief.md:234 declare no measure self-import in production; this crate defines Instruments. |
| N58 | PASS | before build | api.txt:17–21,109 onward retires the kit, ledger and per-tool slots; recorded profiling static clean. |
| N59 | FAIL | at build | brief.md:388,466–467 reads the crate run output alone, so the two build measures are necessarily missing (#6). |
