# QA: outbound/profile

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 14 blocking findings. Full review with every finding:
`build/codex/review3/profile.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.15`.

Counts: 68 PASS, 14 FAIL, 34 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (9): A7, G1, G2, I3, I4, K1, N3, N12, N54
- Failing lines checked at the build (5): F4, L1, N6, N48, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:35,38,50,112 puts all declarations in the three named sections before the withdrawn items. |
| A2 | N/A | at build | spec.md:82 declares no use case. The port signatures and fixture account for the reachable surface. |
| A3 | PASS | before build | sheet.md:18–36 identifies the shared output readers (profiler, metered images, SDK consumer); the ubiquitous input trait belongs to measure. |
| A4 | PASS | before build | api.txt:41–48 and domain/measure/api.txt:17–59 expose both traits, associated start and constructible arguments/results. fit.rs:154,202,220 implements all three interfaces. Recorded stub clean. |
| A5 | PASS | before build | api.txt:112 onward explains each removed exposure; moves.tsv:6,29–52 keep tool bodies/adapters internal, with the fake alone under fixtures. |
| A6 | PASS | at build | api.txt:54–63 gives ten factories for ten adapters. spec.md:63–68 and benchmarks/brief.md:400 identify the composing edges; tests and benches exercise the public constructors. |
| A7 | FAIL | before build | brief.md:484 supplies the wrong root to the mandatory public listing comparison (finding 3). |
| B1 | PASS | before build | api.txt:41–68 contains no Option; recorded check-plain clean. |
| B2 | PASS | before build | api.txt:46–53 wraps output, paths and session control; recorded check-plain clean. |
| B3 | PASS | before build | api.txt:41–48 reuses domain/measure/api.txt:17–59; recorded check-types found no duplicate vocabulary. |
| B4 | PASS | before build | api.txt:46–53,64 and spec.md:174–176,191–194 account for all public fields and opaque private state; no public enum. Recorded stub clean. |
| B5 | PASS | before build | api.txt:41–63 contains no table/cell layout in the callable surface; MeterLines wraps the output records. |
| C1 | PASS | before build | spec.md:305–315 and api.txt:51–63 put the file/control input at construction. No per-call dependency lookup. |
| C2 | PASS | before build | api.txt:41–68 names no store or store factory. check-di.py passed. |
| C3 | PASS | before build | domain/measure/api.txt:19–21 takes the event payload and start; api.txt:42–45 takes only self for output and finish. |
| C4 | N/A | before build | brief.md:215–223: no injected engine service or service with generic collaborators; the five-tool adapter owns private readings under settled decision 3. |
| C5 | PASS | at build | spec.md:42 and api.txt:54–63 use opaque concrete returns and static Instruments dispatch. |
| C6 | PASS | at build | api.txt:31–33 hides implementation types; callers retain a factory result. benchmarks/brief.md:400 and edges/cli/api.txt:46 show the two sides of injection. |
| C7 | PASS | before build | tests.tsv:16 drives the fake through the contract; api.txt:64–68 and fit.rs:202–220 show how both ports can be implemented. |
| D1 | PASS | before build | tm-entries.md:858–862 explicitly assigns nu-hex 0.4.0 to the outbound path. Three pending steward rule changes are identified at :883–897. |
| D2 | PASS | before build | moves.tsv:3–67 and sheet.md:109–171 assign nu-hex modules, manifest, tests, benches and edge roots. check-files.py passed. |
| D3 | PASS | before build | moves.tsv:7,18,37,47,49 places outbound traits in interface.rs, bindings in adapter.rs and shared behavior in tool service.rs per tm-entries.md:865–877. |
| D4 | PASS | at build | sheet.md:109–164 splits the nine tools and adapters by role, with no catch-all file. Published source lengths remain an integration check at brief.md:497. |
| D5 | PASS | before build | sheet.md:210 and brief.md:331 both permit measure. No other engine crate enters the library; recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md:927 (5.15) has no open profile violation row; the prospective template changes are separately enumerated at :883. |
| E2 | PASS | before build | tm-entries.md:748,862 supplies crate-profile and nu-hex-profile at the new outbound path. |
| E3 | N/A | before build | sheet.md:65–73: this adapter library has no predecessor crate path to retarget. The separate observer runner survives. |
| E4 | PASS | before build | brief.md:366–371 and tm-entries.md:856–897 give the profile placement, exclusions, intended private tools and applicable profiling rules. |
| F1 | N/A | before build | spec.md:278 and brief.md:340 assign no live gain row to this new library. upgrades.md:276 assigns shared preparation upstream. |
| F2 | N/A | at build | brief.md:320–326: only measurement records, no hot store cells/cursors. |
| F3 | N/A | before build | brief.md:406–407: no hot-cell allocation or crossing path to test; the dhat tests measure other code. |
| F4 | FAIL | at build | brief.md:81–87 omits the explicit common NF and G1 bars required even when explaining gate exclusion (finding 10). |
| G1 | FAIL | before build | benchmarks/brief.md:400 reaches the opaque combined kit, but its real phase comparison changes on refusals, and its plain-image matrix demands bench-only evidence (findings 1, 2, 14). |
| G2 | FAIL | before build | spec.md:344–351 supplies all nine names but gives different measured read_parse, second and assembly on early exits, affecting the signed admission field (finding 1). |
| H1 | PASS | before build | sheet.md:13–22 owns the real measuring tools; the edge selects and runs them. |
| H2 | PASS | before build | levers.md:189 L18 places the cost of a clock read inside its tool. moves.tsv:12,28 isolate the reading. |
| I1 | PASS | before build | brief.md:469–501 assigns builder/integrator commands and endpoints. Recorded check-workorders clean; correctness of the arguments is I4. |
| I2 | PASS | before build | moves.tsv:57–64 lists real code ranges and three attributed restatements. Other source-less rows explicitly create/drop work. See FIT inventory; recorded coverage clean. |
| I3 | FAIL | before build | tests.tsv:3–19 assigns each new adapter a contract case, but :9 cannot perform its private assertion in the designated target; :5 requires unrelated producer work (findings 4–5). |
| I4 | FAIL | before build | brief.md:484 cannot compare the listing and :499 passes a placeholder as a bench argument (findings 3, 8). |
| I5 | PASS | before build | api.txt:41–68 type-checks with the other listings; recorded workspace all targets/all features, 32 packages and 0 warnings/errors. Real-behavior failures are separately identified. |
| J1 | PASS | before build | Recorded check-quotes clean; fit.rs:113 quotes the owner comparison at 2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:13; fit.rs:414 matches the actual cli/src/timings.rs:132 path. |
| J2 | PASS | before build | Recorded check-ledger clean; api.txt:112 onward gives the fates of adapters, service, old tool traits and factories; DECISIONS.md:489 onward indexes the current choices. |
| J3 | PASS | before build | sheet.md:15–37 accurately describes two output ports, the paths/records, fake, ten private adapters and five-tool default; compare api.txt:41–68. |
| K1 | FAIL | before build | dataflow.dot:251–264,1439–1448 has nodes and implementation edges but omits incoming builds edges for the actual composing callers (finding 7). |
| K2 | PASS | before build | Recorded dataflow.py clean; dataflow.dot:1167–1168 shows the output-port hierarchy and :1439–1448 the opaque implementations. K1 covers the missing edges this check accepts. |
| K3 | PASS | before build | checks/dataflow_paths.py:347–351 composes the real public signatures in the recorded clean composition target. |
| K4 | PASS | before build | fit.rs:111–124,254,311,387,405,476,524 checks thread transfer, factory capabilities, finish, shared handles, session publication and observer shapes. Recorded fit target compiled. Its clock stand-in is explicitly identified at :124; runtime behavior is outside this proof. |
| L1 | FAIL | at build | tests.tsv:5 and fit.rs:466 hard-code two language-specific point names in the outbound crate despite the clean leak scan (finding 6). |
| L2 | PASS | before build | api.txt:41–68 contains no linter ID, rule-specific relation or operator. tests.tsv:17 is a generic CLI query in the tools package. Recorded leak check clean. |
| L3 | PASS | before build | spec.md:117–118 uses event prefixes; no engine relation, kind or vocabulary is selected by the tool. |
| L4 | PASS | before build | brief.md:331 limits imports to measure and tool clients; tests.tsv:17 places the README process fixture in tools/profiler. No benchmark pack read by the adapter library. |
| M1 | PASS | before build | api.txt:41–48 has no relation schema input or closed relation family. |
| M2 | PASS | before build | spec.md:43,117 observes point labels and does not ask how facts were produced. |
| M3 | PASS | before build | spec.md:348 explicitly counts cross-file project work; no contract restricts answers to a single file. |
| M4 | PASS | before build | domain/measure/api.txt:19–21 plus spec.md:117–124 accepts points before per-file execution without changing either port. |
| M5 | PASS | before build | spec.md:44–47, api.txt:42–45 return measurements; no semantic result passes through a lossy conversion here. |
| N1 | PASS | at build | profiling.md:322 and brief.md:500,525–530 require P1-wall for the crate bench. Plain wall cells belong to the gate. |
| N2 | PASS | at build | profiling.md:323 and brief.md:500,525–530 require P2-cpu from the same bench. No CPU1/CPU10 attribution to an unlinked adapter. |
| N3 | FAIL | before build | spec.md:344–351 and tests.tsv:13 do not reproduce the phase values on refused/removed paths (findings 1–2). |
| N4 | N/A | at build | profiling.md:374 excludes P4. The tool owns no SDK, command, or image startup. |
| N5 | N/A | at build | profiling.md:374 excludes P5. The tool owns no warm/one-edit store. |
| N6 | FAIL | at build | brief.md:436,530 accepts zero attributed samples in P6 (finding 9). |
| N7 | N/A | at build | brief.md:321 and profiling.md:373: no profile-owned point to report off-CPU. Provider schema exists at spec.md:122. |
| N8 | N/A | at build | brief.md:321: no own timed call. Other emitters receive calls, CPU, self CPU and wall from spec.md:122. |
| N9 | N/A | at build | profiling.md:373 excludes own P9; tests.tsv:3 checks the histogram and exact maximum supplied to other emitters. |
| N10 | N/A | at build | brief.md:438: no worker pool or thread-exit utilization here. The off-caller marker is supplied by outbound/scheduler/spec.md:388. |
| N11 | N/A | at build | profiling.md:332,374 excludes startup Ir for prof; brief.md:439 groups it incorrectly (note 15). |
| N12 | FAIL | before build | brief.md:81,439 requires P13 from the crate profile and zero gate attribution, but omits the price command required by REVIEW-CHECKLIST.md:245 (finding 10). |
| N13 | PASS | at build | profiling.md:334 and brief.md:439,500 supply P14-inclusive through the bench; there are no profile-owned points requiring counts. |
| N14 | PASS | at build | profiling.md:335 and brief.md:439,500 require P15-cache-misses from the bench under all observers. |
| N15 | PASS | at build | profiling.md:336 and brief.md:439,500 require P16-branch-misses by library. |
| N16 | PASS | at build | spec.md:129 and profiling.md:280 specify four raw PMU readings, derived IPC for nonzero supported cycles, and unsupported otherwise; tests.tsv:10–11 covers failed open. |
| N17 | PASS | at build | brief.md:441,500 and profiling.md:338 require P18-peak-rss; direct bench measure applies. |
| N18 | PASS | at build | brief.md:441,500 and profiling.md:339 require P19-peak-heap. Product heap is judged separately. |
| N19 | PASS | at build | brief.md:441,500 and profiling.md:340 require P20-heap-at-peak attributed to the library. |
| N20 | PASS | at build | spec.md:123, tests.tsv:4 and brief.md:441,500 prescribe cumulative block deltas and the per-crate P21 observer; G3 is isolated at brief.md:83. |
| N21 | PASS | at build | spec.md:123, tests.tsv:4 and brief.md:441,500 specify byte deltas and P22-alloc-bytes for the crate. |
| N22 | N/A | before build | brief.md:442 and profiling.md:374: profile is off the product per-file path. |
| N23 | N/A | before build | brief.md:442: no store cell access, no crossing to count. |
| N24 | N/A | before build | brief.md:442: profile keeps tool state and owns no retained execution answers. |
| N25 | PASS | at build | brief.md:443,500 and profiling.md:346 require P26 page faults from the bench observer. |
| N26 | PASS | at build | brief.md:443,500 and profiling.md:347 require P27 context switches from the bench observer. |
| N27 | PASS | at build | brief.md:443,500 and profiling.md:348 require P28 CPU migrations. |
| N28 | PASS | at build | brief.md:444,500 and profiling.md:349 assign P29 syscalls to the bench; this I/O adapter has no domain-zero condition. |
| N29 | PASS | at build | brief.md:444,500 and profiling.md:350 assign P30 file bytes to the bench, including real writer I/O. |
| N30 | N/A | at build | profiling.md:374: no persisted cache store, byte baseline or file count owned by profile. |
| N31 | N/A | before build | spec.md:33,355–357 leaves live, refusal and epoch counter fields with the session reporter. Profile supplies the separate measured clocks. |
| N32 | N/A | before build | brief.md:445: execute/lint/SDK own the node counters event. |
| N33 | N/A | at build | profiling.md:373: no profile-owned row-producing point. The counts adapter receives rows through the measure trait. |
| N34 | N/A | at build | brief.md:321,445: no profile-owned outcome point; counts and run_counters consume the names emitted upstream. |
| N35 | PASS | before build | spec.md:290–293, brief.md:446 and profiling.md:460 define paired cost/growth, output names and lock family. The literal bench invocation is separately failed at I4. |
| N36 | PASS | before build | brief.md:103–105,327–329 registers both harness-free benches through the ten public constructors, including two isolated allocator cases. No public use-case service in this crate. |
| N37 | N/A | before build | profiling.md:374: no rule compiler or case evaluator. |
| N38 | PASS | at build | brief.md:448,526–530 and benchmarks/brief.md:606 require build P39 for the linked profiling image. Run/build keys are joined by library. |
| N39 | PASS | at build | brief.md:448,526–530 requires build P40-compile-s. The jq join preserves build-only keys; inspected with synthetic JSON over stdin. |
| N40 | N/A | at build | brief.md:321: no profile-owned point for a clock row; spec.md:122 and tests.tsv:3 define its role as provider. |
| N41 | N/A | at build | brief.md:321: no profile-owned point for allocation rows; tests.tsv:4 covers the allocator adapter. |
| N42 | N/A | at build | brief.md:321: no profile-owned point set to exercise with RecordingInstruments; tests.tsv:5,16 cover counts/fake. |
| N43 | N/A | at build | brief.md:321: no profile-owned point for a trace span; tests.tsv:6 covers the trace provider and finish. |
| N44 | N/A | at build | brief.md:321: no profile-owned point for selected instructions. tests.tsv:7 exercises the provider; independent control is finding 12. |
| N45 | N/A | at build | brief.md:321: no profile-owned point for sampled markers. tests.tsv:8 exercises FIFO transitions; process ownership is finding 11. |
| N46 | N/A | at build | brief.md:321: no profile-owned point for live heap rows; provider test target is finding 4. |
| N47 | N/A | at build | brief.md:321: no profile-owned point for hardware rows; tests.tsv:10–11 specify the provider contract. |
| N48 | FAIL | at build | spec.md:355–357 and benchmarks/spec.md:339 agree on measured clocks and default zeros, but the actual phase accounting does not satisfy the build-139 comparison (findings 1–2). |
| N49 | N/A | at build | brief.md:320: tools implement Instruments itself; no measured service requiring another kit. |
| N50 | N/A | before build | brief.md:321 and spec.md:330: no typed ProfilePoint is appropriate. |
| N51 | N/A | before build | brief.md:322: no inner point in a tool or element loop. |
| N52 | PASS | before build | spec.md:305–315 and brief.md:323 place each swappable tool behind its constructor; the settled combined adapter calls their common private implementations. |
| N53 | PASS | at build | api.txt:9–18, spec.md:63–69 and benchmarks/brief.md:399–400 confine real-kit selection to profiler, measuring images or SDK caller. Product uses Off. |
| N54 | FAIL | before build | brief.md:508–523 has sensible negative and positive checks for D5, but integration still makes matching optimized symbols mandatory (finding 13). |
| N55 | N/A | before build | brief.md:330: no profile-owned per-step point and hence no per-step landing gate. |
| N56 | PASS | before build | brief.md:319–334 lists all PROFILE fields and points to builder/integrator acceptance criteria. Recorded static and workorder checks clean. Command defects are graded at I4. |
| N57 | PASS | before build | sheet.md:210 and brief.md:331 name measure, the crate whose trait is implemented. Recorded graph/static clean. |
| N58 | PASS | before build | api.txt:35–68 contains only the current ports, factories and types; withdrawn ledger/kit forms are under :112. Recorded static clean. |
| N59 | FAIL | at build | brief.md:500,525–530 can check profile’s own bench and build outputs, but benchmarks/brief.md:493–495 also checks an impossible run matrix for this library (finding 14). |
