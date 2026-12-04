# QA: application/execute

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 21 blocking findings. Full review with every finding:
`build/codex/review3/execute.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.17`.

Counts: 71 PASS, 40 FAIL, 5 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (16): A4, B5, C4, C7, G1, G2, H2, I3, I4, J3, K4, M5, N3, N22, N36, N56
- Failing lines checked at the build (24): A2, F4, N6, N7, N8, N9, N13, N16, N20, N21, N33, N34, N38, N39, N40, N41,
  N42, N43, N44, N45, N46, N47, N48, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:97,212,254,303 delimit the three public sections and removals. Lines 299–301 are feature-gated fixtures. |
| A2 | FAIL | at build | api.txt:139 has no transfer caller, finding 20. The scan entry itself is in its named directory at :98. |
| A3 | PASS | before build | api.txt:213–247 declares the four consumed interfaces here. Project supplies its implementations at application/project/api.txt:76 and lint supplies HostTables (dataflow.dot:630). |
| A4 | FAIL | before build | api.txt:213–216 expressly prevents a replacement implementation from constructing its result. Finding 3. |
| A5 | PASS | before build | api.txt:303–308,341 records private/removed surface and reasons; the frozen stubs enforce visibility. The unrelated public accessor is graded at A2. |
| A6 | PASS | at build | api.txt:269,295 give one constructor each. dataflow.dot:1467,1484,1517,1534 records edge composition. |
| A7 | PASS | before build | brief.md:833–834 compares the built public listing with fixtures enabled. |
| B1 | PASS | before build | api.txt:143–147,207–210 model answer and delivery alternatives; recorded plain-type scan clean. |
| B2 | PASS | before build | api.txt:121–123,184–186 use named number wrappers with conversion impls; recorded plain-type scan clean. |
| B3 | PASS | before build | api.txt:272–283 assigns shared vocabulary to its definitions; recorded type check clean. |
| B4 | PASS | before build | api.txt:106–120,194–210 enumerate public fields and variants. Private-state values are deliberately opaque; all stub targets compiled. |
| B5 | FAIL | before build | api.txt:152,161 exposes table layout to the publisher caller. Finding 9. |
| C1 | PASS | before build | api.txt:261–269 injects the nine long-lived scan collaborators, including Catalog and Terms. |
| C2 | PASS | before build | api.txt:99,105,215 take worker scratch, not a worker store. check-di.py exited zero. |
| C3 | PASS | before build | api.txt:222,247 limit mutable words and fill writers to the operation; :225 scopes transfer numbering to pack. |
| C4 | FAIL | before build | api.txt:294–296 holds the foreign screening service without its own environment. Finding 8. |
| C5 | PASS | at build | api.txt:99,215 dispatch scan/screen statically; :137,222,247 use object-safe file or supplier boundaries and the allowed fill sink. |
| C6 | PASS | at build | api.txt:269,289,295 leave the concrete choices to edges; tm-entries.md:157–159 constrain the package. |
| C7 | FAIL | before build | tests.tsv:146,171 drive internal fakes but api.txt:105,142,215–216 prevent a caller's independent productive worker/pass fake. Finding 3; also give ScanWorkers a constructible fixture scratch or associated worker state. |
| D1 | PASS | before build | tm-entries.md:157–159 and brief.md:717 prescribe application nu-hex 0.4.0. |
| D2 | PASS | before build | brief.md:96–144 specifies concept directories, module files and roles; check-files.py exited zero. |
| D3 | PASS | before build | brief.md:130–144,190–195 assigns each domain operation an interface and implementation; corpus owns disk I/O. |
| D4 | PASS | at build | brief.md:720,866 requires the length check on the resulting files and divides the old visit among named concepts. Built file lengths await integration. |
| D5 | PASS | before build | sheet.md:842 matches brief.md:614, including measure and earlier sibling screen; recorded graph check clean. |
| E1 | PASS | before build | tm-entries.md:954 closes execute's violation rows and records the retained generic seam. |
| E2 | PASS | before build | tm-entries.md:157–158 has crate-execute and nu-hex-execute at the new path. |
| E3 | PASS | before build | tm-entries.md:301,310 replaces the execution globs and old crate placements. |
| E4 | PASS | before build | tm-entries.md:393,415,480–481 specifies static interfaces, environment placement, no cell copies and test-only features with globs. |
| F1 | PASS | before build | spec.md:788–799 and sheet.md:801–805 map the live gains to scan, plan, pack, factory and reader seams. D7 is explicit at brief.md:74–75. |
| F2 | PASS | at build | api.txt:73–78 adopts the final typed box as agreed in DECISIONS.md:307. application/screen/api.txt:95–96 lends a Copy reader; buffers retain the store, fit.rs:453–458. |
| F3 | PASS | before build | tests.tsv:147–149 name allocation, in-place crossing and lending cases; exact scale is graded at N22. |
| F4 | FAIL | at build | brief.md:60–76 has G1, same-window NF and numeric targets, but S20 misstates their workload coverage. Finding 12. |
| G1 | FAIL | before build | brief.md:602–604,868 requires a standalone fixture bench that cannot reach the promised fixtures. Finding 10. The lint images reach scan through the SDK. |
| G2 | FAIL | before build | brief.md:756 directs the phase comparison to zero clock fields. Finding 23. Count transport and node tracing are present at brief.md:77. |
| H1 | PASS | before build | spec.md:12–16 assigns exactly one file's scan to execute. |
| H2 | FAIL | before build | brief.md:733 disagrees with levers.md:178,215,257 about current and multi-crate work. Finding 13. |
| I1 | PASS | before build | brief.md:822–829,863–871 assigns builder and integrator commands with results; recorded work-order syntax check clean. Command feasibility is I4. |
| I2 | PASS | before build | moves.tsv:3–128 has 126 data rows. Read all 54 distinct source blobs through git show and checked every numeric range including comma-separated ranges at its own revision; no missing file or out-of-range endpoint. Recorded coverage clean. |
| I3 | FAIL | before build | tests.tsv:3–192 and recorded test coverage account for the carried tests, but lint cannot run the promised host adapter contract, finding 4. |
| I4 | FAIL | before build | brief.md:868 omits the fixtures feature and :870 supplies a runtime-only profile to a verifier requiring build kinds. Findings 10 and 21. |
| I5 | PASS | before build | brief.md:738; supplied -D warnings result for all 32 packages. Separate real-body deficiencies at A4 and FIT. |
| J1 | PASS | before build | sheet.md:831–837 quotes the two counters; verified X/check_session.rs:1651–1652; recorded quote check clean. |
| J2 | PASS | before build | api.txt:341–369 records old type and trait destinations; recorded ledger check clean. |
| J3 | FAIL | before build | spec.md:33,899 prescribes state per language while api.txt:35 requires it per plan. Finding 7. |
| K1 | PASS | before build | dataflow.dot:95–109,894–901,1139–1147,1216–1220,1467,1484 gives the use cases, four ports, producers, nine collaborators and builds edges matching api.txt:98–105,254–296. |
| K2 | PASS | before build | Recorded clean dataflow check for the frozen graph; dataflow.dot:1125–1129 connects the scan, project and host paths. |
| K3 | PASS | before build | Recorded cold composition probe in the 32-package workspace, brief.md:744. |
| K4 | FAIL | before build | All fit targets compiled, but fit.rs:855–862 bypasses construction of the source-to-alias mapping with an injected closure. Finding 15. |
| L1 | PASS | at build | api.txt:54–61 consumes catalog and language-supplied tree vocabulary. Recorded leaks scan clean. Language names in benchmark evidence identify the workloads. |
| L2 | PASS | before build | api.txt:69–71 defers named reads until survivors; no benchmark rule ID in the interface or dispatch. Recorded leaks scan clean. |
| L3 | PASS | before build | api.txt:55–58,266–267 uses Catalog and Terms; D2's named reads enter via the supplier, spec.md:819. Host filesystem metadata is the host's existing relation. |
| L4 | PASS | before build | sheet.md:842 permits no benchmark-pack dependency; recorded graph and leaks checks clean. |
| M1 | PASS | before build | domain/programs/api.txt:117–123 admits named and declared reads without changing ScanUseCase. |
| M2 | PASS | before build | api.txt:137,221–247 accepts project/host sources independently of the numbered reader. |
| M3 | PASS | before build | api.txt:221–244 provides repository populations before the file and typed frontiers after it. Findings 5–6 concern specific layout capabilities. |
| M4 | PASS | before build | spec.md:54 and inbound/lint/spec.md:683–684 permit preparation before the single spread; ScanFile can receive the resulting population. |
| M5 | FAIL | before build | api.txt:74 can silently discard a file-local null-subject finding and :153 cannot reproduce reserved-symbol null conversion. Findings 1–2. |
| N1 | PASS | at build | brief.md:65–76,869 orders wall1/wall10 comparison and the crate wall profile. Gate values await build. |
| N2 | PASS | at build | brief.md:65–67,75–76 puts CPU1/CPU10 under same-window NF and names the crate profile at :869. |
| N3 | FAIL | before build | brief.md:563 correctly names clocks, but :756 tests the wrong measured record. Finding 23. |
| N4 | N/A | at build | brief.md:757; SDK, CLI and images own process startup. |
| N5 | N/A | at build | brief.md:758; session/cache and images own warm/edit figures. |
| N6 | FAIL | at build | brief.md:759 accepts “no MISSING”; checks/profiling.py:355–362 accepts zero P6 samples. Require positive ryo_execute samples on the lint run in the matrix fix (21). |
| N7 | FAIL | at build | brief.md:760 requires I8; missing execute clock rows bypass off_cpu_ns checks at checks/profiling.py:363–369. Finding 22. |
| N8 | FAIL | at build | brief.md:761 relies on I8 without requiring clock rows per point; checks/profiling.py:321 lists fields only. Finding 22. |
| N9 | FAIL | at build | brief.md:762 cannot detect a missing point's entire latency distribution; checks/profiling.py:373–377 checks only present rows. Finding 22. |
| N10 | N/A | at build | brief.md:763; scheduler owns worker launches/utilisation. |
| N11 | PASS | at build | profiling.md:268–276, matrix P12, and brief.md:764 assign startup Ir on the zero-file workload to the run profile. |
| N12 | PASS | before build | brief.md:60,875–877 prices all five workloads with PRICE_BY_CRATE=1 and the +0.2% cap. |
| N13 | FAIL | at build | brief.md:766/I8 covers numeric P14, but no counts row is required for each named point. Finding 22. |
| N14 | PASS | at build | brief.md:767,869 and profiling.md:276–280 specify the simulated-cache observer and per-crate output. |
| N15 | PASS | at build | brief.md:768,869 orders branch-miss profiling, P16 in checks/profiling.py:317. |
| N16 | FAIL | at build | brief.md:769 allows unsupported, but its I8 cannot establish per-point hardware cycles/IPC on a supported host. Finding 22. |
| N17 | PASS | at build | brief.md:770,869 and profiling.md:282–283 assign peak RSS to bench and run profile, RSS cells informational. |
| N18 | PASS | at build | brief.md:63,69–70,771,871 specifies peak-heap observer and G2 comparison. |
| N19 | PASS | at build | brief.md:772,869 and checks/profiling.py:317 require attributed P20 heap-at-peak. |
| N20 | FAIL | at build | brief.md:62 sets G3 correctly. The per-point allocs rows can all be absent at I8 (checks/profiling.py:363). Finding 22. |
| N21 | FAIL | at build | brief.md:774/I8 does not require a per-point alloc_bytes row to exist. Finding 22. |
| N22 | FAIL | before build | tests.tsv:147 uses N and 100N, omitting 4N. Finding 11. |
| N23 | PASS | before build | tests.tsv:148 and fit.rs:763–768 test zero owned reads and 3*N in-place crossings using the real fixture fields. |
| N24 | PASS | before build | brief.md:871,879 names the workload, end-of-run cap of 58,324,039 bytes and 1,510.0 MiB peak. |
| N25 | PASS | at build | brief.md:778,869 and profiling.md:289 specify the minor/major page-fault observer. |
| N26 | PASS | at build | brief.md:779,869 and profiling.md:290 specify voluntary/involuntary context switches. |
| N27 | PASS | at build | brief.md:780,869 and profiling.md:291 assign migrations to the crate profile. |
| N28 | PASS | at build | brief.md:781 and checks/profiling.py:319,361–362 require zero application syscalls. |
| N29 | PASS | at build | brief.md:782 and checks/profiling.py:361–362 require zero application file bytes. |
| N30 | N/A | at build | brief.md:783; cache owns persistent record size. |
| N31 | PASS | before build | brief.md:77,648–652 names count meanings; api.txt:140–141,187–188 carries open counts and late-error deltas for lint. Process smoke awaits implementation. |
| N32 | PASS | before build | brief.md:77 and sheet.md:831–837 prescribe the event/fields; domain/operators/api.txt:125,146 supplies both counts. |
| N33 | FAIL | at build | brief.md:786/I8 can accept no rows_in/rows_out record for an execute point. Finding 22. |
| N34 | FAIL | at build | brief.md:593–596 lacks separate instrument outcomes for screen skip/certify. Finding 14. |
| N35 | PASS | before build | brief.md:602–604 explicitly requires N/4N and all three growth measures; static profiling and Asymptote clean. Bench execution is separately blocked. |
| N36 | FAIL | before build | brief.md:602–604,868 cannot drive the promised fake through public fixture entries. Finding 10. |
| N37 | N/A | before build | brief.md:790; execute consumes compiled rules. |
| N38 | FAIL | at build | brief.md:791 sends I8 no build profile containing binary sizes. Finding 21. |
| N39 | FAIL | at build | brief.md:792 sends I8 no build profile containing compile times. Finding 21. |
| N40 | FAIL | at build | brief.md:793/I8 supplies no required clock capture per point or Off negative control. Finding 22. |
| N41 | FAIL | at build | brief.md:794/I8 can pass the meter checks with no allocations capture. Finding 22. |
| N42 | FAIL | at build | tests.tsv names execute_enters_every_point and brief.md:795 cites it; I8 fails to prove actual counts rows for each point. Finding 22. |
| N43 | FAIL | at build | brief.md:796 points to I8, which never reads trace spans. Finding 22. |
| N44 | FAIL | at build | brief.md:797 points to I8, which never checks a collection-off Callgrind trace limited to the execute points. Finding 22. |
| N45 | FAIL | at build | brief.md:798 points to I8, which never checks perf markers. Finding 22. |
| N46 | FAIL | at build | brief.md:799 points to I8, which never requires heap live bytes/blocks for each point. Finding 22. |
| N47 | FAIL | at build | brief.md:800 points to I8, which checks no hardware row values by point. Finding 22. |
| N48 | FAIL | at build | brief.md:563 assigns real phase times to the meter correctly; its phase acceptance at :756 still reads live zeros. Finding 23. |
| N49 | PASS | at build | api.txt:269,292–296 takes generic instruments in both crossed constructors; static profiling clean. |
| N50 | PASS | before build | api.txt:308–335 lists all typed points and the From conversion; brief.md:567–576 names them. Private point listings satisfy the named static verifier. |
| N51 | PASS | before build | brief.md:586–592 excludes row placement, node-cell decoding and line scanning from point loops. |
| N52 | PASS | before build | spec.md:837–844,859 and api.txt:269,293 inject the screening pass. Its external implementability is graded at A4. |
| N53 | PASS | at build | brief.md:564–566,617,897–903 prescribe edge-selected tools, no local clock. Static profiling clean. |
| N54 | PASS | before build | brief.md:60,64,566 adopts InstrumentsOff; gate-nocopy.md:215,226,238 defines G4–G6 for the linked images. Binary and stderr checks await landing. |
| N55 | PASS | before build | brief.md:605–613 gives +0.2% with Off on fastapi and dagster for each stated per-step class. |
| N56 | FAIL | before build | brief.md:564–620 has all PROFILE fields, but its I8 success condition at :870 is impossible on the prescribed input. Finding 21. |
| N57 | PASS | before build | sheet.md:842 and brief.md:614 both import measure. |
| N58 | PASS | before build | api.txt:303–306 explicitly removes the old clocks, with no competing public ledger above :303; static profiling clean. |
| N59 | FAIL | at build | brief.md:869–870 omits the build-profile input and cannot check its full matrix. Finding 21. |
