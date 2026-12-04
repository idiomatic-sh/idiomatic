# QA: the build documents

Each document the build uses, reviewed by Codex in round 3 on the frozen copy: Q1 true, Q2 agrees with the crate
pages and the owner's decisions, Q3 complete for its job, Q4 every command runnable with its expected result,
Q5 an order that can be followed, Q6 the owner's rules, Q7 performance claims match, then the checklist lines
that apply. Full reviews: `build/codex/review3/doc-*.md` in the evidence repository.

## BUILD.md

Verdict: **FAIL**, 34 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.25`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | BUILD.md:84 versus DECISIONS.md:45, 191 versus 374. |
| Q2 | FAIL | BUILD.md:285 versus domain/programs/brief.md:4, incompatible PR bases. |
| Q3 | FAIL | BUILD.md:421 lacks the asset invocation and complete receipt. |
| Q4 | FAIL | BUILD.md:433 omits the mandatory revision/worktree. |
| Q5 | FAIL | BUILD.md:228 versus outbound/profile/brief.md:494,500, later tools required. |
| Q6 | FAIL | BUILD.md:105,133,439 undermine D5/D7 and BUILD.md:334 omits D4 memory composition. |
| Q7 | FAIL | BUILD.md:102–103 versus gate-outcome.md:92 and gate-nocopy.md:87. |
| A1 | N/A | REVIEW-CHECKLIST.md:74 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| A2 | N/A | REVIEW-CHECKLIST.md:75 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| A3 | N/A | REVIEW-CHECKLIST.md:76 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| A4 | N/A | REVIEW-CHECKLIST.md:77 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| A5 | N/A | REVIEW-CHECKLIST.md:78 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| A6 | PASS | BUILD.md:333,336 assigns composition to edges and requires generic hot paths; REVIEW-CHECKLIST.md:79,104–105. |
| A7 | FAIL | BUILD.md:376,412 versus checks/listing-diff.py:16–23. |
| B1 | PASS | BUILD.md:377,459 specifies named public types, no Option and one definition. |
| B2 | PASS | BUILD.md:377,459 specifies named public types, no Option and one definition. |
| B3 | PASS | BUILD.md:377,459 specifies named public types, no Option and one definition. |
| B4 | N/A | REVIEW-CHECKLIST.md:91 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| B5 | N/A | REVIEW-CHECKLIST.md:92 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| C1 | PASS | BUILD.md:333,461 requires injection of long-lived dependencies through new; the missing cache composition is a separate D4 defect. |
| C2 | N/A | REVIEW-CHECKLIST.md:101 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| C3 | N/A | REVIEW-CHECKLIST.md:102 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| C4 | N/A | REVIEW-CHECKLIST.md:103 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| C5 | PASS | BUILD.md:333,336 assigns composition to edges and requires generic hot paths; REVIEW-CHECKLIST.md:79,104–105. |
| C6 | PASS | BUILD.md:333,336 assigns composition to edges and requires generic hot paths; REVIEW-CHECKLIST.md:79,104–105. |
| C7 | N/A | REVIEW-CHECKLIST.md:106 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| D1 | N/A | REVIEW-CHECKLIST.md:114 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| D2 | PASS | BUILD.md:379,462 references the role-based layout and bans catch-all/oversize files; REVIEW-CHECKLIST.md:115,117. |
| D3 | N/A | REVIEW-CHECKLIST.md:116 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| D4 | PASS | BUILD.md:379,462 references the role-based layout and bans catch-all/oversize files; REVIEW-CHECKLIST.md:115,117. |
| D5 | FAIL | BUILD.md:133 imports draft allowlists that still name other packages; tm-entries.md:244 and edges/sdk/sheet.md:725. |
| E1 | PASS | tm-entries.md:929–930 says no row is open; BUILD.md:87 misstates the dispositions (finding 24). |
| E2 | FAIL | BUILD.md:131–134 versus tm-entries.md:244,254,325,694 and the two frozen main versions in finding 12. |
| E3 | FAIL | BUILD.md:131–134 versus tm-entries.md:244,254,325,694 and the two frozen main versions in finding 12. |
| E4 | PASS | BUILD.md:87 names the drafts; tm-entries.md:418,493,545,580–591 gives intent, placement and scenarios. Their validation handoff fails Q4. |
| F1 | N/A | REVIEW-CHECKLIST.md:135 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| F2 | N/A | REVIEW-CHECKLIST.md:136 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| F3 | N/A | REVIEW-CHECKLIST.md:137 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| F4 | FAIL | BUILD.md:102–103,381 versus gate-outcome.md:92 and gate-nocopy.md:87. |
| G1 | FAIL | BUILD.md:313,315 versus languages/brief.md:429 and benchmarks/spec.md:268. |
| G2 | FAIL | BUILD.md:246–255 lacks the prerequisite replay repair and plants specified by benchmarks/brief.md:53–60. |
| H1 | PASS | BUILD.md:13–14 expressly limits each crate to one responsibility. |
| H2 | N/A | REVIEW-CHECKLIST.md:156 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| I1 | FAIL | BUILD.md:421,432–433 leaves commands or their inputs to the operator. |
| I2 | FAIL | BUILD.md:238,463 conflicts with application/execute/moves.tsv:8–14 and later joined tests at BUILD.md:432. |
| I3 | N/A | REVIEW-CHECKLIST.md:166 concerns individual test inventories; BUILD.md:384,432 requires their execution. |
| I4 | FAIL | BUILD.md:421,432–433 leaves commands or their inputs to the operator. |
| I5 | FAIL | BUILD.md:172–184 generates the workspace but omits the required combined/feature-enabled probe checks in REVIEW-CHECKLIST.md:168,186–187. |
| J1 | N/A | REVIEW-CHECKLIST.md:174 concerns verbatim source signatures on crate listings; BUILD.md does not quote a source signature. The CI lookup defect is finding 13. |
| J2 | N/A | REVIEW-CHECKLIST.md:175 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| J3 | N/A | REVIEW-CHECKLIST.md:176 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| K1 | N/A | REVIEW-CHECKLIST.md:184 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| K2 | N/A | REVIEW-CHECKLIST.md:185 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| K3 | FAIL | BUILD.md:172–184 generates the workspace but omits the required combined/feature-enabled probe checks in REVIEW-CHECKLIST.md:168,186–187. |
| K4 | FAIL | BUILD.md:172–184 generates the workspace but omits the required combined/feature-enabled probe checks in REVIEW-CHECKLIST.md:168,186–187. |
| L1 | PASS | BUILD.md:387 requires both language names and benchmark rule code to stay out of engine crates. |
| L2 | PASS | BUILD.md:387 requires both language names and benchmark rule code to stay out of engine crates. |
| L3 | N/A | REVIEW-CHECKLIST.md:197 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| L4 | PASS | BUILD.md:211–216,233 places tools separately and retains the linter bench packages under languages. |
| M1 | N/A | REVIEW-CHECKLIST.md:206 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| M2 | N/A | REVIEW-CHECKLIST.md:207 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| M3 | N/A | REVIEW-CHECKLIST.md:208 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| M4 | N/A | REVIEW-CHECKLIST.md:209 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| M5 | N/A | REVIEW-CHECKLIST.md:210 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N1 | FAIL | BUILD.md:102 names the wrong bar-window producer; gate-outcome.md:92–95,177–183. |
| N2 | FAIL | BUILD.md:102 names the wrong bar-window producer; gate-outcome.md:92–95,177–183. |
| N3 | N/A | REVIEW-CHECKLIST.md:236 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N4 | FAIL | BUILD.md:102 names the wrong bar-window producer; gate-outcome.md:92–95,177–183. |
| N5 | FAIL | BUILD.md:102 names the wrong bar-window producer; gate-outcome.md:92–95,177–183. |
| N6 | N/A | REVIEW-CHECKLIST.md:239 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N7 | N/A | REVIEW-CHECKLIST.md:240 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N8 | N/A | REVIEW-CHECKLIST.md:241 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N9 | N/A | REVIEW-CHECKLIST.md:242 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N10 | N/A | REVIEW-CHECKLIST.md:243 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N11 | N/A | REVIEW-CHECKLIST.md:244 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N12 | FAIL | BUILD.md:103,381 disagrees with the actual per-workload G1 floor at gate-nocopy.md:87,159–167. |
| N13 | N/A | REVIEW-CHECKLIST.md:246 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N14 | N/A | REVIEW-CHECKLIST.md:247 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N15 | N/A | REVIEW-CHECKLIST.md:248 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N16 | N/A | REVIEW-CHECKLIST.md:249 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N17 | N/A | REVIEW-CHECKLIST.md:250 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N18 | FAIL | BUILD.md:102 names the wrong bar-window producer; gate-outcome.md:92–95,177–183. |
| N19 | N/A | REVIEW-CHECKLIST.md:252 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N20 | FAIL | BUILD.md:104 names the +0.5% test without the tag/project needed by price-malloc-calls.py:2. |
| N21 | N/A | REVIEW-CHECKLIST.md:254 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N22 | PASS | BUILD.md:319,432 requires the N/4N allocation checks and delegates each crate’s full integrator checks; REVIEW-CHECKLIST.md:255–256. |
| N23 | PASS | BUILD.md:319,432 requires the N/4N allocation checks and delegates each crate’s full integrator checks; REVIEW-CHECKLIST.md:255–256. |
| N24 | N/A | REVIEW-CHECKLIST.md:257 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N25 | N/A | REVIEW-CHECKLIST.md:258 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N26 | N/A | REVIEW-CHECKLIST.md:259 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N27 | N/A | REVIEW-CHECKLIST.md:260 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N28 | N/A | REVIEW-CHECKLIST.md:261 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N29 | N/A | REVIEW-CHECKLIST.md:262 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N30 | FAIL | BUILD.md:102 uses relative NF for bytes, gate-outcome.md:92 uses additive NF. |
| N31 | N/A | REVIEW-CHECKLIST.md:264 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N32 | N/A | REVIEW-CHECKLIST.md:265 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N33 | N/A | REVIEW-CHECKLIST.md:266 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N34 | N/A | REVIEW-CHECKLIST.md:267 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N35 | FAIL | BUILD.md:313,323 assumes performance.rs for every crate; languages/brief.md:429,496 registers provider. |
| N36 | FAIL | BUILD.md:313,323 assumes performance.rs for every crate; languages/brief.md:429,496 registers provider. |
| N37 | N/A | REVIEW-CHECKLIST.md:270 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N38 | N/A | REVIEW-CHECKLIST.md:271 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N39 | N/A | REVIEW-CHECKLIST.md:272 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N40 | N/A | REVIEW-CHECKLIST.md:273 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N41 | N/A | REVIEW-CHECKLIST.md:274 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N42 | N/A | REVIEW-CHECKLIST.md:275 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N43 | N/A | REVIEW-CHECKLIST.md:276 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N44 | N/A | REVIEW-CHECKLIST.md:277 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N45 | N/A | REVIEW-CHECKLIST.md:278 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N46 | N/A | REVIEW-CHECKLIST.md:279 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N47 | N/A | REVIEW-CHECKLIST.md:280 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N48 | N/A | REVIEW-CHECKLIST.md:281 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N49 | PASS | BUILD.md:333–336,389,461 requires injected collaborators and Instruments at measured services. |
| N50 | N/A | REVIEW-CHECKLIST.md:283 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N51 | N/A | REVIEW-CHECKLIST.md:284 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N52 | PASS | BUILD.md:333–336,389,461 requires injected collaborators and Instruments at measured services. |
| N53 | FAIL | BUILD.md:105,133 versus gate-nocopy.md:92, tm-entries.md:254 and outbound/profile/brief.md:496. |
| N54 | FAIL | BUILD.md:105,133 versus gate-nocopy.md:92, tm-entries.md:254 and outbound/profile/brief.md:496. |
| N55 | N/A | REVIEW-CHECKLIST.md:288 tests each per-step brief’s explicit landing-gate line. BUILD.md:432 delegates those checks. |
| N56 | PASS | BUILD.md:85,338,400,432 delegates per-crate profiling and commands to the work order; domain/measure/brief.md:224–227,432–433 illustrates the profile and output checks. |
| N57 | N/A | REVIEW-CHECKLIST.md:290 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N58 | N/A | REVIEW-CHECKLIST.md:291 tests the individual crate’s listing, work order, graph, test or measured output; BUILD.md:370–372,432 delegates that evidence to its brief. |
| N59 | FAIL | BUILD.md:228,432 demands all profile checks before the collector exists; domain/measure/brief.md:432–433. |

## builds/1-prep-branch.txt

Verdict: **FAIL**, 10 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.26`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/1-prep-branch.txt:5 imports BUILD.md:421. The 220-version result belongs to the architecture package in a different tree (tm-assets/proof/validate.txt:1, :23, :28). |
| Q2 | FAIL | builds/1-prep-branch.txt:4 imports entries whose CLI version is missing (edges/cli/brief.md:390, tm-entries.md:253) and conflicting gate composition (tm-entries.md:831, PATTERN.md:416). |
| Q3 | FAIL | BUILD.md:132 requires new directories, but two are already occupied. scope-build.md:307 also demands a workspace build absent from the closing conditions. |
| Q4 | FAIL | BUILD.md:421 gives prose for P3. BUILD.md:422 needs a contract tree and CI checkout setup missing from BUILD.md:146. |
| Q5 | FAIL | BUILD.md:125 puts the main merge before the colliding copy. BUILD.md:133 resolves the lock before all its definitions exist. |
| Q6 | FAIL | tm-entries.md:815 excludes tests and benches from the real-tool check, and :817 covers only src despite expressly including tests. The instruction at :831 puts a real adapter into gate images against PATTERN.md:416. |
| Q7 | N/A | builds/1-prep-branch.txt:4 pins a product dependency. No speed figure or acceptance bar is set here. The 7.3% join gain is judged later (upgrades.md:46, gate-outcome.md:305). |
| D1 | FAIL | PATTERN.md:268 assigns the language spec. tm-entries.md:711 additionally places nu-hex on all nine languages. |
| E1 | PASS | tm-entries.md:929 and :943–966 record no open violation row. This is the ledger-status test only. |
| E2 | FAIL | The CLI placement names a version absent from both pinned trees and the copy sources (tm-entries.md:253, edges/cli/brief.md:390). The SDK entry's parameter cannot instantiate its spec (tm-entries.md:243). |
| E3 | FAIL | tm-entries.md:295 supplies a build-139 re-point for a distribution rule whose placement changed on main. BUILD.md:125 requires merging that change first. |
| E4 | PASS | The required *drafts* name intent and globs (tm-entries.md:480, :481, :758, :814–817). Materializing the assets is a separate, failing prep requirement. |
| I1 | FAIL | builds/1-prep-branch.txt:5 starts “Done when”, delegates to a prose P3 and leaves conflicting version contents for the builder to settle. REVIEW-CHECKLIST.md:164. |
| I4 | FAIL | BUILD.md:421 supplies neither an executable invocation nor a valid acceptance result for both packages. REVIEW-CHECKLIST.md:167. |
| N53 | FAIL | tm-entries.md:827–832 assigns the real counter to the scheduler and gate composition. outbound/scheduler/spec.md:39 and REVIEW-CHECKLIST.md:286 assign it to the measuring path only. |
| N54 | FAIL | The placement instructions contradict the zero-real-tool gate at gate-outcome.md:97 and REVIEW-CHECKLIST.md:287. |

## builds/2-prep-tests.txt

Verdict: **FAIL**, 4 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.27`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/2-prep-tests.txt:4 points to a real list and the build 139 gate recorded four failures. At builds/2-prep-tests.txt:7 the stated PR rule is wrong for this bead. BUILD.md:268 assigns it to prep PR 0. |
| Q2 | FAIL | builds/2-prep-tests.txt:7 conflicts with builds/1-prep-branch.txt:6 and BUILD.md:268. The four-case scope agrees with benchmarks/spec.md:337 and scope-build.md:308. |
| Q3 | FAIL | builds/2-prep-tests.txt:5 omits two behaviors of the replaced fixture setup. Line 6 leaves the exact test selection and proof of isolation unspecified. |
| Q4 | FAIL | builds/2-prep-tests.txt:5 names a valid archive producer. Line 6 provides no test commands. BUILD.md:423 repeats the prose, and BUILD.md:424 checks only one spelling of the direct copy. |
| Q5 | FAIL | builds/2-prep-tests.txt:2 assigns a second worktree without handing off the branch held by .1 in builds/1-prep-branch.txt:2. The bead order in scope-build.md:21 and extraction after the lock copy in BUILD.md:163 are otherwise correct. |
| Q6 | PASS | builds/2-prep-tests.txt:4–6 requires all four cases to pass. It introduces no exemption, mode, engine rule, measurement or duplicate concept. benchmarks/spec.md:337 requires an owner ruling by name before changing intentionally retired behavior. BUILD.md:459–460 binds these fixes. |
| Q7 | N/A | builds/2-prep-tests.txt:4–6 makes no speed claim or change to a gate cell. upgrades.md:5 assigns the measured upgrades to crate builds. gate-outcome.md:233 identifies the historical gate record. |
| I1 | FAIL | REVIEW-CHECKLIST.md:164 requires a command first and a settled work order. builds/2-prep-tests.txt:6 starts “Done when” and leaves the builder to select the harness test. |
| I4 | FAIL | REVIEW-CHECKLIST.md:167 requires runnable acceptance commands with expected results. builds/2-prep-tests.txt:6 has neither a command selecting one case per invocation nor a check covering the recursive read. |

## builds/26-integrate.txt

Verdict: **FAIL**, 12 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.28`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/26-integrate.txt:2,4 versus BUILD.md:3,225–244. |
| Q2 | FAIL | builds/26-integrate.txt:4–6, domain/programs/brief.md:4, BUILD.md:284, benchmarks/brief.md:781. |
| Q3 | FAIL | builds/26-integrate.txt:4–6 omits prerequisites and a consistent handoff; benchmarks/sheet.md:780–785, builds/27-gate.txt:4. |
| Q4 | FAIL | BUILD.md:430–434, benchmarks/brief.md:841–844; findings 3, 6–8 and 11. |
| Q5 | FAIL | builds/26-integrate.txt:4–6, domain/measure/brief.md:442–455, benchmarks/brief.md:785–790. |
| Q6 | FAIL | Scope adopted at builds/26-integrate.txt:3–4 contradicts owner D5 at scope-build.md:140–141 and fixed metered composition at :271; benchmarks/brief.md:417, BUILD.md:459–461. |
| Q7 | FAIL | builds/26-integrate.txt:4–5 delegates a Root measurement and an allocator check that cannot establish their stated bars; upgrades.md:46, benchmarks/sheet.md:778, benchmarks/brief.md:843. |
| A7 | FAIL | BUILD.md:431, checks/listing-diff.py:109–110, edges/sdk/moves.tsv:6; finding 7. |
| D5 | FAIL | tm-entries.md:254 allows a normal profile dependency in the CLI package; outbound/profile/brief.md:64 and owner D5 move its consumer to tools/profiler. |
| E3 | FAIL | The new CLI-path version of the old package allowlist still enforces the withdrawn package layout (tm-entries.md:254, BUILD.md:211–216); finding 5. |
| F4 | FAIL | benchmarks/brief.md:781, upgrades.md:46; gate ownership and the comparable Root measurement are unresolved. |
| G1 | FAIL | benchmarks/moves.tsv:1069, benchmarks/sheet.md:778–785; the named gate tools still use the old image path and Root invocation. |
| G2 | PASS | benchmarks/brief.md:792,858–859 explicitly checks plain live keys, metered clocks and findings under .26. This is coverage of the requirement in the order. |
| I1 | FAIL | builds/26-integrate.txt:5–6, domain/programs/brief.md:4, BUILD.md:284. |
| I2 | FAIL | scope-build.md:290–293, upgrades.md:37–39, benchmarks/moves.tsv:1069; finding 9. |
| I3 | FAIL | BUILD.md:401 and scope-build.md:278–280 require closure of named stub gaps/test rows; builds/26-integrate.txt:6 gives no reconciliation at admission or handoff. |
| I4 | FAIL | BUILD.md:430–434, benchmarks/brief.md:841–844; findings 6, 8 and 11. |
| N12 | FAIL | domain/measure/brief.md:453–460 and benchmarks/sheet.md:778; the early traces and candidate Root command are unavailable as specified. |
| N20 | FAIL | benchmarks/brief.md:841–844, finding 11. |
| N48 | FAIL | scope-build.md:271 still instructs environment selection, contrary to benchmarks/brief.md:417,792 and the owner rule for this review. Update the stale selector in REVIEW-CHECKLIST.md:281 as well. |
| N53 | FAIL | scope-build.md:140–141 puts the profiler binary in the product package contrary to outbound/profile/brief.md:64 and owner D5. |
| N54 | FAIL | domain/measure/brief.md:440–451 requires a fifth binary absent from the named producer; finding 3. |
| N59 | FAIL | domain/measure/brief.md:432–433 requires collector outputs before the tool joins; benchmarks/brief.md:785,790 also consumes a build profile produced by a later row. |

## builds/27-gate.txt

Verdict: **FAIL**, 10 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.29`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/27-gate.txt:2,4 contradict BUILD.md:3,248 on the working copy and head. |
| Q2 | FAIL | builds/27-gate.txt:5 permits a breach where BUILD.md:302 and scope-build.md:311 require a pass. |
| Q3 | FAIL | builds/27-gate.txt:5 omits the upgrade evidence destination in upgrades.md:550–553 and does not distinguish failed cells from owed improvements. |
| Q4 | FAIL | builds/27-gate.txt:4 delegates to shell redirections written as placeholders at gate-outcome.md:179–180 and to tools still using the old workloads. |
| Q5 | FAIL | builds/27-gate.txt:4 waits for .26, but scope-build.md:310 requires every integrator check, including benchmarks/brief.md:781 explicitly assigned to .27. |
| Q6 | FAIL | builds/27-gate.txt:5 creates a landing exemption at odds with gate-outcome.md:101. Injection and engine boundaries themselves are preserved at gate-outcome.md:723–736 and languages/spec.md:199. |
| Q7 | FAIL | builds/27-gate.txt:4–5 cannot establish the Root gain required by gate-outcome.md:305–306, or all seven upgrades under upgrades.md:550–553. |
| E1 | N/A | benchmarks/brief.md:637 assigns closing asset violations to integration. The final gate runs the pinned product suite. |
| E2 | N/A | benchmarks/brief.md:638 assigns crate/spec entries to integration. |
| E3 | N/A | benchmarks/brief.md:639 assigns rule-path changes to integration. |
| E4 | N/A | benchmarks/brief.md:640 assigns new rule drafts to the upstream work order. |
| F4 | FAIL | gate-outcome.md:92,125 and gate-nocopy.md:87 specify separate bars. The breach alternative at builds/27-gate.txt:5 overrides them. |
| G1 | FAIL | benchmarks/brief.md:52–57 requires replay of captured calls. The named runner still invokes the live product. |
| G2 | PASS | BUILD.md:228 and scope-build.md:310 require the incoming process tests. benchmarks/tests.tsv:405–408 identify the live keys, diagnostic record and tracing event. |
| I1 | FAIL | builds/27-gate.txt:5 starts with prose and permits mutually incompatible success states. REVIEW-CHECKLIST.md:164. |
| I4 | FAIL | builds/27-gate.txt:4–5 supplies no runnable DONE WHEN command. gate-outcome.md:179–180 leaves inputs unbound. REVIEW-CHECKLIST.md:167. |
| N1 | FAIL | gate-outcome.md:277 requires judged replay wall1. E/build/tm-int/scripts/gate_rule.py:29 makes it informational. |
| N2 | FAIL | gate-outcome.md:279 requires replay cpu1. E/build/tm-int/scripts/gate-window.py:259–262 collects product CPU. |
| N3 | FAIL | benchmarks/tests.tsv:408 requires seven phase readings. gate-outcome.md:737–741 assigns the measuring images, but the named comparison reads only bar cells. |
| N4 | FAIL | gate-outcome.md:281 requires empty-manifest startup. E/build/tm-int/scripts/gate-compare.py:57–58 skips it. |
| N5 | FAIL | gate-outcome.md:291 excludes live product warm/edit. E/build/tm-int/scripts/gate-window.py:271–276 runs them. The eight ordinary benches still owe those cells. |
| N12 | FAIL | gate-nocopy.md:87 requires pricing Root as well as four language workloads. E/build/one-engine/scripts/price-line-run.py:85–94 prices product SARIF. |
| N17 | PASS | gate-outcome.md:199–201 explicitly makes peak RSS informational. |
| N18 | FAIL | gate-outcome.md:279–283 requires replay heap1 and heap10. E/build/tm-int/scripts/gate-window.py:267–270 collects the live check. |
| N20 | FAIL | gate-nocopy.md:89 applies G3 to the same five workloads as G1. The Root trace uses the product invocation. |
| N24 | FAIL | domain/table/brief.md:69 assigns retained bytes to the gate. application/execute/brief.md:871 supplies the proof. The two pages named at builds/27-gate.txt:4 do not identify this receipt as an acceptance input. |
| N30 | FAIL | benchmarks/moves.tsv:1239 assigns store to eight corpora. E/build/tm-int/scripts/gate-window.py:265–266 adds the product's store. |
| N31 | PASS | benchmarks/brief.md:387 specifies the session keys and events. scope-build.md:310 requires integration proof. |
| N32 | PASS | benchmarks/tests.tsv:406 tests the node event in the harness, matching build 139 crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405. |
| N48 | FAIL | gate-outcome.md:737–741 preserves injected run counters, but the comparison at E/build/tm-int/scripts/gate-compare.py:54–67 never compares the measured phase fields. |
| N53 | PASS | gate-outcome.md:727–736 requires Off at the product and gate edges and real adapters at the measuring edge. benchmarks/brief.md:417 explicitly removes the environment selector. |
| N54 | FAIL | BUILD.md:252–253 names the gate, but a clean binary alone cannot establish the default-install claim under gate-nocopy.md:240–249, and builds/27-gate.txt:5 allows a breach. |

## builds/28-profile.txt

Verdict: **FAIL**, 13 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.30`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/28-profile.txt:4 says one crate. outbound/profile/brief.md:5–6 assigns two packages. |
| Q2 | FAIL | builds/28-profile.txt:3 selects scope-build.md:140, which puts the profiler binary in edges/cli. edges/cli/api.txt:11 and outbound/profile/spec.md:63 place it in tools/profiler under owner D5. |
| Q3 | FAIL | builds/28-profile.txt:7–8 misses the second workspace, its process test path, a required lint and the gate image prerequisite. BUILD.md:407, outbound/profile/brief.md:156–168,508–512. |
| Q4 | FAIL | outbound/profile/brief.md:483–484 passes a listing file as the listing directory. checks/listing-diff.py:43,95–99. |
| Q5 | FAIL | builds/28-profile.txt:8 delegates to the per-layer join. builds/26-integrate.txt:4–5 requires outbound to pass before benchmarks supply tools/Cargo.toml and the collector. benchmarks/moves.tsv:1211,1219. |
| Q6 | FAIL | The selected scope puts a real tool in the product package (scope-build.md:140), contradicting D5 and outbound/profile/api.txt:7–15. The actual adapter contract uses injected Instruments and permits tool selection at the profiler edge. benchmarks/brief.md:417 removes environment dispatch. |
| Q7 | PASS | outbound/profile/brief.md:79–87,355 agrees with upgrades.md:50–60, outbound/profile/spec.md:284–293 and gate-outcome.md:728–744. No upgrade assigned to this library. The 10% limit is its own N/4N bench threshold. |
| A7 | FAIL | outbound/profile/brief.md:483–484 cannot compare the built API against the listing under the supplied root. |
| E1 | PASS | tm-entries.md:927–931 has no open section 5.15 violation. The separate template dependency is open at tm-entries.md:883. |
| E2 | PASS | Both entries name the outbound package directory at tm-entries.md:748,862. |
| E3 | FAIL | tm-entries.md:254 retains the CLI package's old normal profile dependency, inconsistent with tm-entries.md:815 and edges/cli/api.txt:11. |
| E4 | PASS | The two relevant tool-boundary rules name intent and globs at tm-entries.md:815,817. |
| F1 | N/A | outbound/profile/brief.md:340. No live gain assigned to this library. |
| F2 | N/A | outbound/profile/brief.md:406. No hot engine store. |
| F3 | N/A | outbound/profile/brief.md:407. No cell access. |
| F4 | FAIL | outbound/profile/brief.md:408 omits the explicit shared bars required by REVIEW-CHECKLIST.md:138. |
| G1 | PASS | benchmarks/brief.md:400 uses on, lines, clocks and finish, present at outbound/profile/api.txt:41–45,63. |
| G2 | PASS | outbound/profile/brief.md:324–326 and outbound/profile/tests.tsv:12–14 specify the clock keys and their accounting. |
| I1 | FAIL | outbound/profile/brief.md:479,497 require an assembled workspace during isolated checking and an unreleased rule change. |
| I2 | FAIL | outbound/profile/tests.tsv:17–19 requires tools/profiler/tests/profile.rs outside the crate. outbound/profile/moves.tsv:63–67 omits it from the builder's allowed paths. |
| I3 | PASS | outbound/profile/tests.tsv:3–19 specifies each adapter, the fake and three process tests. The retired CLI timing tests have a disposition in edges/cli/moves.tsv:133–134. |
| I4 | FAIL | outbound/profile/brief.md:474,483–484,499,508 leaves working directories, a checker argument, a literal placeholder and a gate input to repair. |
| I5 | N/A | builds/28-profile.txt:7 consumes the agreed generated stubs. Compilation of all contracts is a separate build result (BUILD.md:179–184), unverified here. |
| N1 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N2 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N3 | PASS | outbound/profile/brief.md:324–326; benchmarks/brief.md:400,417. Metered main injects on, which includes run counters. Its clock line carries the historical phase keys. The environment selector in the checklist is withdrawn. |
| N4 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N5 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N6 | FAIL | checks/profiling.py:355–362; REVIEW-CHECKLIST.md:239. A numeric zero passes I8 for P6. |
| N7 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N8 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N9 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N10 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N11 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N12 | FAIL | outbound/profile/brief.md:439; REVIEW-CHECKLIST.md:245. P13 is collected, but the required gate pricing command is absent. |
| N13 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N14 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N15 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N16 | PASS | outbound/profile/brief.md:440; outbound/profile/tests.tsv:10–11. Hardware test distinguishes supported counters from unsupported observations. |
| N17 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N18 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N19 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N20 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N21 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N22 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N23 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N24 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N25 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N26 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N27 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N28 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N29 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N30 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N31 | PASS | outbound/profile/brief.md:324–326; benchmarks/brief.md:400. The phase readings are emitted separately. The measuring adapter does not own the live session counters. |
| N32 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N33 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N34 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N35 | FAIL | outbound/profile/brief.md:446,499; profiling.md:459–462. I6 has a placeholder argument and never checks the named Asymptote lock. |
| N36 | PASS | outbound/profile/brief.md:104–105,327–329. Both harness-free benches cover the ten factories, including allocator-isolated tools. |
| N37 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N38 | FAIL | outbound/profile/brief.md:448; checks/profiling.py:351–360. A single numeric library value does not establish binary size for each image linking the library. |
| N39 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |
| N40 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N41 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N42 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N43 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N44 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N45 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N46 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N47 | PASS | outbound/profile/spec.md:122–129; outbound/profile/tests.tsv:3–16. For this provider, the obligation is the adapter contract on caller-supplied points. The individual tool and fake tests are specified. |
| N48 | PASS | outbound/profile/brief.md:324–326; benchmarks/brief.md:400,417. Metered main injects on, which includes run counters. Its clock line carries the historical phase keys. The environment selector in the checklist is withdrawn. |
| N49 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N50 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N51 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N52 | PASS | outbound/profile/api.txt:7–15,54–63. Factories provide the adapters. Tool choice is made at composition. |
| N53 | PASS | outbound/profile/api.txt:7–15,54–63. Factories provide the adapters. Tool choice is made at composition. |
| N54 | FAIL | outbound/profile/brief.md:508–516; gate-nocopy.md:228–233. The symbol check requires five binaries in an unspecified directory. |
| N55 | N/A | outbound/profile/brief.md:319–330,435–456. Adapter implementation owns no engine points, workers, kept store, rules, retained results or product start-up. |
| N56 | FAIL | outbound/profile/brief.md:319–334,499. PROFILE has the named fields, but its mandatory I6 command is not literal for both allocator runs. |
| N57 | PASS | outbound/profile/sheet.md:210; outbound/profile/brief.md:235,331. Measure is the declared import. The withdrawn kit, ledger and environment selector are excluded. |
| N58 | PASS | outbound/profile/sheet.md:210; outbound/profile/brief.md:235,331. Measure is the declared import. The withdrawn kit, ledger and environment selector are excluded. |
| N59 | PASS | outbound/profile/brief.md:500–501,525–530. I7 collects the bench profile. I8 joins build measures and checks library coverage. The scheduling defect is Q5. |

## builds/29-pin-tastemaker.txt

Verdict: **FAIL**, 4 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.31`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | builds/29-pin-tastemaker.txt:1 correctly identifies build 139. In its close path, BUILD.md:420 claims the SDK inverse tree proves the product pin, and BUILD.md:421 applies the historical 220 result to the copied assets. See findings 1 and 3. |
| Q2 | FAIL | The product pin agrees with edges/sdk/brief.md:699, benchmarks/spec.md:29 and gate-outcome.md:266. The mandatory prep copy at BUILD.md:131 conflicts with the immutable-version requirement at tm-entries.md:994 on the merged base. |
| Q3 | FAIL | builds/1-prep-branch.txt:5 requires checks that leave the builder to resolve conflicting spec versions and to supply the validation command and P4 inputs. |
| Q4 | FAIL | BUILD.md:421 gives prose in the command column. BUILD.md:422 names a root whose checks the instructed prep steps never install. |
| Q5 | FAIL | BUILD.md:125 merges main before the new-version-only copy at BUILD.md:131. BUILD.md:146 supplies only a config copy before P4. |
| Q6 | PASS | builds/29-pin-tastemaker.txt:1 selects a fixed dependency revision in the product manifest. It introduces no engine definition, runtime selector, measurement or exemption. The gate still uses the new SDK (gate-outcome.md:272). |
| Q7 | N/A | builds/29-pin-tastemaker.txt:1 makes no performance claim. The 7.3% instruction requirement stays at upgrades.md:46 and the replay comparison at gate-outcome.md:277, consistent with owner decisions D4 and D7 (OWNER-DECISIONS.md:16, :19). |
| E1 | N/A | REVIEW-CHECKLIST.md:124 is per crate. builds/29-pin-tastemaker.txt:1 assigns a product dependency pin. |
| E2 | N/A | REVIEW-CHECKLIST.md:125 concerns an individual crate entry. BUILD.md:133 assigns the workspace entries separately within prep. |
| E3 | FAIL | REVIEW-CHECKLIST.md:126 requires replacement versions for old paths. tm-entries.md:325 lists two version numbers already occupied by different specs in main. See finding 2. |
| E4 | N/A | REVIEW-CHECKLIST.md:127 concerns new rule intent and globs. builds/29-pin-tastemaker.txt:1 defines no rule. |
| G1 | PASS | For the dependency boundary only, benchmarks/sheet.md:51 and gate-outcome.md:274 put the product on build 139 and the separate replay image on the new SDK. Compile and measurement results are unverified. |
| I1 | FAIL | REVIEW-CHECKLIST.md:164 requires commands and no open choices. BUILD.md:131 leaves no legal copy for the two collisions and BUILD.md:421 leaves the invocation to the builder. |
| I4 | FAIL | REVIEW-CHECKLIST.md:167 requires runnable DONE WHEN commands and expected results. builds/1-prep-branch.txt:5 imports P3 and P4. See findings 3 and 4. |

## tm-entries.md

Verdict: **FAIL**, 17 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.32`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | tm-entries.md:463 relies on an associated type explicitly removed at domain/operators/api.txt:994. |
| Q2 | FAIL | tm-entries.md:141 contradicts domain/programs/spec.md:589 and upgrades.md:171. |
| Q3 | FAIL | tm-entries.md:883 leaves three layout changes to the steward. Section 11 at :1042 declares none. |
| Q4 | FAIL | tm-entries.md:997 and checks/check-plain.py:211 give different observable results; the manifest supplied to the check also has wrong parameter types at tm-entries.md:243 and :314. |
| Q5 | FAIL | BUILD.md:131–134 copies then resolves, while tm-entries.md:822 still postpones writing dependencies of that lock. |
| Q6 | FAIL | tm-entries.md:817 admits direct timing in adapter roles and :999 permits kept exceptions; BUILD.md:459 forbids exemptions. |
| Q7 | FAIL | tm-entries.md:141 and :1025 omit the binding upgrade and Root check requirement at upgrades.md:46 and gate-outcome.md:620. |
| A2 | FAIL | tm-entries.md:936 prescribes splitting methods, contrary to REVIEW-CHECKLIST.md:75 and :330. |
| B1 | PASS | tm-entries.md:645–646 gives the public Option rule; tm-assets/proof/plants-new.txt:4 records four findings. Current check-plain run returned zero offending lines. |
| B2 | PASS | tm-entries.md:973–974 applies the owner's bare-type restriction across otherwise allowed paths. checks/check-plain.py:2–7 returned zero offending lines. |
| B3 | PASS | tm-entries.md:74 uses shared domain libraries; the read-only listing check in checks/check-types.py:20–31 reported 1,009 types and zero defined twice. |
| C1 | FAIL | tm-entries.md:968–970 describes a per-call memory port; the live rows use case takes RunRequest at inbound/lint/api.txt:34. |
| C3 | FAIL | tm-entries.md:969 supplies the wrong per-call inputs to the rows contract. |
| C4 | FAIL | tm-entries.md:403–408 omits PrepareScreensEnv, declared at application/screen/api.txt:143 and implemented in application/screen/fit.rs:404. |
| C5 | FAIL | tm-entries.md:393 permits a second domain trait globally; :472 says only the fill sink is admitted. See finding 11. |
| D5 | FAIL | tm-entries.md:135 omits tree; domain/plan/sheet.md:891 includes it. |
| E1 | FAIL | tm-entries.md:929–930 calls the audit settled; the same page lists unhandled mandatory profile checks at :883–897 and the violation inventory at :945–966 omits current folders. |
| E2 | FAIL | tm-entries.md:243 cannot instantiate the SDK spec as written; :993 gives the wrong rule for edge specs (PATTERN.md:269–270). |
| E3 | FAIL | tm-entries.md:287–315 omits the build-139 rule placements identified in finding 16; the new CLI and benchmark spec versions at :323–324 are missing. |
| E4 | PASS | Intent and include globs for the four named rules exist at tm-entries.md:393, :415, :480–481. Their behavior and proof coverage are assessed separately in findings 7, 11 and 17. |
| F1 | FAIL | tm-entries.md:141 assigns the gain-carrying bind to the wrong owner; upgrades.md:171 identifies its landing item. |
| F2 | FAIL | tm-entries.md:463 cites a removed reader and :487 excludes test copies covered by :480. |
| F4 | FAIL | tm-entries.md:1025 gives no performance handoff; upgrades.md:46 specifies both the real Root price and replay-image bar. |
| G1 | FAIL | tm-entries.md:278 and :324 require a root Ryo dependency and a benchmark-linter version absent from the landing inputs. No benchmark run was inferred. |
| G2 | FAIL | tm-entries.md:829–832 feeds default gate clocks from a real counter; REVIEW-CHECKLIST.md:281 specifies zero on Off and real readings in metered images. |
| I1 | FAIL | tm-entries.md:673–674 leaves a design choice already settled in tm-assets/proof/stubs-specs.tsv:58. |
| I4 | FAIL | tm-entries.md:997 gives the wrong invocation/result for the frozen layout. See finding 13. |
| J1 | FAIL | tm-entries.md:463 and :969 cite signatures absent from the active listings; see findings 10 and 15. |
| L1 | FAIL | tm-entries.md:298 preserves the build-139 exclusions for tests and fixtures (crates/ryo/tastemaker.toml:45–53) despite REVIEW-CHECKLIST.md:195 explicitly including tests. |
| L3 | FAIL | tm-assets/crates/ryo/tastemaker/specs/language/0.5.0/spec.toml:1329 and :1440 retain typed IndentRegion and Mention contract methods contrary to languages/spec.md:382. |
| L4 | PASS | tm-entries.md:274–284 and :741–743 place the harness in tools and the three linter benches under their languages. Manifest-resolution defects are in finding 6. |
| N3 | FAIL | tm-entries.md:829–832 assigns phase clocks to the gate kit. The Off/metered split is specified at REVIEW-CHECKLIST.md:236 and :281. |
| N48 | FAIL | tm-entries.md:832 contradicts the Off composition at :778–790. |
| N49 | FAIL | tm-entries.md:814 requires CROSSED input but includes only Rust. REVIEW-CHECKLIST.md:282 also accepts E::Instruments. |
| N53 | FAIL | tm-entries.md:815–817 misses benchmark bin source and uses a timing rule with role exemptions; see finding 8. |
| N54 | FAIL | tm-entries.md:254 allows a normal product dependency on profile, contrary to edges/cli/sheet.md:737. |
| N57 | FAIL | tm-entries.md:85 and :109 allow measure as a normal dependency although domain/table/brief.md:522 and domain/relations/brief.md:450 exclude it there. |
| N58 | FAIL | tm-entries.md:669 describes a live Profile service and :832 a GateKit; domain/operators/api.txt:930 and domain/measure/api.txt:111–119 mark the old designs removed. |

## PATTERN.md

Verdict: **FAIL**, 28 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.33`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | PATTERN.md:301, domain/table/sheet.md:941 — a computed projection is reported as measured. |
| Q2 | FAIL | PATTERN.md:372, domain/operators/api.txt:994 — removed associated type. |
| Q3 | FAIL | PATTERN.md:417, benchmarks/spec.md:301 — the metered main's adapter is fixed only on the benchmark page. |
| Q4 | FAIL | PATTERN.md:467, checks/check-files.py:271 — the command cannot produce the promised source diagnostic. |
| Q5 | FAIL | PATTERN.md:330, upgrades.md:306 — share must precede open and dispatch. |
| Q6 | FAIL | PATTERN.md:387, outbound/store/spec.md:592 — retired feature selects how crossings are measured. |
| Q7 | FAIL | PATTERN.md:530, upgrades.md:29, gate-outcome.md:613 — incomplete mechanism baseline and pass rule. |
| A1 | N/A | PATTERN.md:52 — the page offers no use case or listing of its own. |
| A2 | FAIL | PATTERN.md:171, domain/symbols/api.txt:35 — caller-required batch method absent from the example. |
| A3 | PASS | PATTERN.md:59, :82, outbound/profile/api.txt:41 — the common measuring seam and tool-specific port have distinct owners. |
| A4 | FAIL | PATTERN.md:84, outbound/profile/api.txt:43 — missing finish method. |
| A5 | N/A | PATTERN.md:24 — individual crates own item visibility and the reasons for retiring items. |
| A6 | FAIL | PATTERN.md:33, :417 — the composition-root definition excludes required tool callers. |
| A7 | FAIL | PATTERN.md:379, upgrades.md:39 — the listing gate needs the effective listing, including upgrade replacements. |
| B1 | PASS | PATTERN.md:161, :284 — forbids public Option. |
| B2 | PASS | PATTERN.md:161, :284 — bans bare public data. The private Count constructor error in finding 23 concerns how to build the named value. |
| B3 | PASS | PATTERN.md:38, :59, domain/measure/spec.md:32 — one owner for the measuring vocabulary, despite duplicate excerpts. |
| B4 | FAIL | PATTERN.md:201, domain/table/api.txt:176 — the concrete NoSuchColumn example loses its shape field. |
| B5 | PASS | PATTERN.md:284, domain/table/sheet.md:940 — interfaces hide physical layout. |
| C1 | FAIL | PATTERN.md:105, :477, application/execute/api.txt:269 — six required constructor collaborators omitted. |
| C2 | FAIL | PATTERN.md:336, :490, checks/check-di.py:130 — the checker proves signature restrictions, not worker confinement or private field retention. |
| C3 | FAIL | PATTERN.md:344, upgrades.md:313 — binding uses the call-level dictionary. |
| C4 | FAIL | PATTERN.md:318, application/execute/api.txt:293 — scan's associated types and bounds disagree. |
| C5 | FAIL | PATTERN.md:291, :313, :342, tm-entries.md:393 — conflicting crossing and sink rules. |
| C6 | FAIL | PATTERN.md:33, :417, profiling.md:119 — contradictory definitions of who composes concrete adapters. |
| C7 | FAIL | PATTERN.md:477, application/execute/api.txt:269 — the fixture cannot construct the service. |
| D1 | FAIL | PATTERN.md:40, :268 — non-domain and nu-hex are not equivalent scopes. |
| D2 | FAIL | PATTERN.md:151, checks/check-files.py:138 — both the permitted files and what the checker inspects are misstated. |
| D3 | FAIL | PATTERN.md:180, domain/ryoql/api.txt:371 — the worked implementation omits its environment and state. |
| D4 | PASS | PATTERN.md:240, :470, BUILD.md:379 — catch-all ban and 400-line rule are specified in the build documents. |
| D5 | N/A | PATTERN.md:46 — this page has no IMPORTS/MAY IMPORT pair. |
| E1 | PASS | PATTERN.md:18 refers to the inventory; tm-entries.md:929 records zero open rows and distinguishes two retained decisions. |
| E2 | FAIL | PATTERN.md:264, tm-entries.md:274 — placement table omits the tools/benchmark entries. |
| E3 | PASS | PATTERN.md:18, tm-entries.md:287 — placement owner lists old-path replacements. |
| E4 | FAIL | PATTERN.md:383, :418, tm-entries.md:477, :811 — incorrect destinations for rule intent and globs. |
| F1 | FAIL | PATTERN.md:525, :530, upgrades.md:54 — omits the frozen shared-set mechanism that changes the interfaces it illustrates. |
| F2 | FAIL | PATTERN.md:372, domain/operators/api.txt:994 — proof cites a withdrawn reader. |
| F3 | FAIL | PATTERN.md:387, application/execute/tests.tsv:148, outbound/store/spec.md:592 — tests exist but the feature and assertion recipe are wrong. |
| F4 | FAIL | PATTERN.md:534, gate-nocopy.md:87, upgrades.md:46 — eligibility, total and mandatory upgrade cells missing. |
| G1 | FAIL | PATTERN.md:417, benchmarks/spec.md:46 — a metered image must run the combined adapter to measure the prescribed tools together; the choice on this page is unconstrained. |
| G2 | FAIL | PATTERN.md:418, benchmarks/spec.md:48, :94 — adapter selection and the compared diagnostic clock record are under-specified. |
| H1 | N/A | PATTERN.md:46 — no crate ownership declaration. |
| H2 | PASS | PATTERN.md:419 — names independently swappable parts and the sheet evidence for private per-element work. |
| I1 | FAIL | PATTERN.md:313, :342 — opposing instructions leave a dispatch decision to the builder. |
| I2 | N/A | PATTERN.md:24 — no moves.tsv of its own; cross-crate destination examples are checked under D2. |
| I3 | FAIL | PATTERN.md:385, :499, outbound/store/spec.md:592 — the pattern's test procedure refers to a withdrawn feature. |
| I4 | FAIL | PATTERN.md:415, :467, checks/profiling.py:302 — must specify the interpreter, input and actual expected check. |
| I5 | N/A | PATTERN.md:377 — this page is outside the stub compile. No build run in this review. |
| J1 | FAIL | PATTERN.md:369, domain/table/api.txt:80 — missing lifetime bound; see also the scan and profile signatures. |
| J2 | N/A | PATTERN.md:24 — trait-fate ledger belongs to individual contracts. |
| J3 | N/A | PATTERN.md:46 — no one-page crate summary and listing pair. |
| K1 | N/A | PATTERN.md:52 — no pattern service or node to enter in the crate graph. |
| K2 | FAIL | PATTERN.md:372, domain/operators/api.txt:994 — described dataflow contradicts the accepted handle path. |
| K3 | N/A | PATTERN.md:46 — this document is outside the composition probe. |
| K4 | FAIL | PATTERN.md:330, application/execute/fit.rs:798 — the probe consumes shared inputs that the example bypasses. |
| L1 | FAIL | PATTERN.md:24, domain/relations/spec.md:25, BUILD.md:387 — misses the placement rule for language-specific concepts. |
| L2 | FAIL | PATTERN.md:24, REVIEW-CHECKLIST.md:196 — no pointer to the prohibition on rule-specific engine concepts. |
| L3 | FAIL | PATTERN.md:429, domain/relations/spec.md:25 — catalog versus language-declared vocabulary requires the D2 ownership boundary. |
| L4 | FAIL | PATTERN.md:264, REVIEW-CHECKLIST.md:198, benchmarks/api.txt:2 — missing location and import boundary for rule packs. |
| M1 | FAIL | PATTERN.md:453, outbound/language/api.txt:73 — supplying language needs an actual supported reader. |
| M2 | FAIL | PATTERN.md:453, outbound/language/api.txt:140 — checker-backed project path names the wrong dispatch method. |
| M3 | FAIL | PATTERN.md:433, application/execute/spec.md:132 — notes reach the sink conditionally. |
| M4 | FAIL | PATTERN.md:437, application/execute/spec.md:344 — notes-enabled pre-pass is a prerequisite for population. |
| M5 | PASS | PATTERN.md:429, :456 — preserves semantic information and names the current host and node/span limits. |
| N1 | PASS | PATTERN.md:394 delegates wall time to profiling.md:264 (P1); coverage by crate at profiling.md:322. |
| N2 | PASS | PATTERN.md:394 delegates cpu time to profiling.md:265 (P2); coverage by crate at profiling.md:323. |
| N3 | FAIL | PATTERN.md:418, benchmarks/spec.md:94, :301 — metered phase records require an explicit composition and fields. |
| N4 | PASS | PATTERN.md:394 delegates startup to profiling.md:267 (P4); coverage by crate at profiling.md:325. |
| N5 | PASS | PATTERN.md:394 delegates warm and one-edit to profiling.md:268 (P5); coverage by crate at profiling.md:326. |
| N6 | PASS | PATTERN.md:394 delegates cpu samples to profiling.md:269 (P6); coverage by crate at profiling.md:327. |
| N7 | PASS | PATTERN.md:394 delegates off-cpu time to profiling.md:270 (P7); coverage by crate at profiling.md:328. |
| N8 | PASS | PATTERN.md:394 delegates call time to profiling.md:271 (P8); coverage by crate at profiling.md:329. |
| N9 | PASS | PATTERN.md:394 delegates latency distribution to profiling.md:272 (P9); coverage by crate at profiling.md:330. |
| N10 | PASS | PATTERN.md:394 delegates thread utilization to profiling.md:274 (P11); coverage by crate at profiling.md:331. |
| N11 | PASS | PATTERN.md:394 delegates startup by crate to profiling.md:275 (P12); coverage by crate at profiling.md:332. |
| N12 | FAIL | PATTERN.md:420, gate-nocopy.md:87 — G1 omits the total and attribution floor. |
| N13 | PASS | PATTERN.md:394 delegates inclusive instructions and calls to profiling.md:277 (P14); coverage by crate at profiling.md:334. |
| N14 | PASS | PATTERN.md:394 delegates simulated cache misses to profiling.md:278 (P15); coverage by crate at profiling.md:335. |
| N15 | PASS | PATTERN.md:394 delegates simulated branch mispredictions to profiling.md:279 (P16); coverage by crate at profiling.md:336. |
| N16 | PASS | PATTERN.md:394 delegates hardware counters to profiling.md:280 (P17); coverage by crate at profiling.md:337. |
| N17 | PASS | PATTERN.md:394 delegates peak rss to profiling.md:281 (P18); coverage by crate at profiling.md:338. |
| N18 | PASS | PATTERN.md:394 delegates peak heap to profiling.md:282 (P19); coverage by crate at profiling.md:339. |
| N19 | PASS | PATTERN.md:394 delegates heap at peak by crate to profiling.md:283 (P20); coverage by crate at profiling.md:340. |
| N20 | PASS | PATTERN.md:394 delegates allocator calls to profiling.md:284 (P21); coverage by crate at profiling.md:341. |
| N21 | PASS | PATTERN.md:394 delegates allocated bytes to profiling.md:285 (P22); coverage by crate at profiling.md:342. |
| N22 | PASS | PATTERN.md:385, :494 — hold allocation count as N doubles. |
| N23 | FAIL | PATTERN.md:499, outbound/store/spec.md:592 — withdrawn feature. |
| N24 | PASS | PATTERN.md:394 delegates retained bytes to profiling.md:288 (P25); coverage by crate at profiling.md:345. |
| N25 | PASS | PATTERN.md:394 delegates page faults to profiling.md:289 (P26); coverage by crate at profiling.md:346. |
| N26 | PASS | PATTERN.md:394 delegates context switches to profiling.md:290 (P27); coverage by crate at profiling.md:347. |
| N27 | PASS | PATTERN.md:394 delegates cpu migrations to profiling.md:291 (P28); coverage by crate at profiling.md:348. |
| N28 | PASS | PATTERN.md:394 delegates system calls to profiling.md:292 (P29); coverage by crate at profiling.md:349. |
| N29 | PASS | PATTERN.md:394 delegates file bytes to profiling.md:293 (P30); coverage by crate at profiling.md:350. |
| N30 | PASS | PATTERN.md:394 delegates kept-store size to profiling.md:294 (P31); coverage by crate at profiling.md:351. |
| N31 | PASS | PATTERN.md:394 delegates session counters to profiling.md:295 (P32); coverage by crate at profiling.md:352. |
| N32 | PASS | PATTERN.md:394 delegates node counters to profiling.md:296 (P33); coverage by crate at profiling.md:353. |
| N33 | PASS | PATTERN.md:394 delegates rows in and out to profiling.md:297 (P34); coverage by crate at profiling.md:354. |
| N34 | PASS | PATTERN.md:394 delegates outcomes to profiling.md:298 (P35); coverage by crate at profiling.md:355. |
| N35 | PASS | PATTERN.md:394 delegates growth to profiling.md:299 (P36); coverage by crate at profiling.md:356. |
| N36 | PASS | PATTERN.md:394 delegates microbenchmarks to profiling.md:300 (P37); coverage by crate at profiling.md:357. |
| N37 | PASS | PATTERN.md:394 delegates rule compile and case time to profiling.md:301 (P38); coverage by crate at profiling.md:358. |
| N38 | PASS | PATTERN.md:394 delegates binary size to profiling.md:302 (P39); coverage by crate at profiling.md:359. |
| N39 | PASS | PATTERN.md:394 delegates compile time to profiling.md:303 (P40); coverage by crate at profiling.md:360. |
| N40 | PASS | PATTERN.md:400, profiling.md:231 — clock adapter and keys. |
| N41 | PASS | PATTERN.md:401, profiling.md:121 — allocations through the allocator-capable profiler. |
| N42 | PASS | PATTERN.md:402, profiling.md:191 — counts and recording-fixture point coverage. |
| N43 | FAIL | PATTERN.md:403, outbound/profile/api.txt:57 — missing trace destination. |
| N44 | PASS | PATTERN.md:404, outbound/profile/api.txt:58 — instructions factory. |
| N45 | FAIL | PATTERN.md:405, outbound/profile/api.txt:59 — missing PerfControl. |
| N46 | PASS | PATTERN.md:406, profiling.md:121 — heap factory and allocator binary. |
| N47 | PASS | PATTERN.md:407, profiling.md:528 — hardware adapter and unsupported status. |
| N48 | FAIL | PATTERN.md:408, benchmarks/spec.md:301 — missing fixed composition for metered run clocks. |
| N49 | FAIL | PATTERN.md:180, :543, domain/ryoql/api.txt:372 — the worked grammar service loses its constructor. |
| N50 | FAIL | PATTERN.md:414, profiling.md:185 — no-points crates are given an unconditional enum requirement. |
| N51 | FAIL | PATTERN.md:415, checks/profiling.py:302 — correct loop policy, incorrect proof of source placement. |
| N52 | PASS | PATTERN.md:419, REVIEW-CHECKLIST.md:285 — names injected parts, ownership and private per-element cases. |
| N53 | FAIL | PATTERN.md:417, benchmarks/spec.md:301 — missing fixed metered adapter and conflicting delegated environment rule. |
| N54 | FAIL | PATTERN.md:416, gate-nocopy.md:87, :92 — Off is correct, G1 and G6 acceptance incomplete. |
| N55 | PASS | PATTERN.md:415 — per-step fastapi and dagster landing bar is stated. |
| N56 | PASS | PATTERN.md:394, profiling.md:176 — delegated PROFILE item and DONE WHEN requirements. |
| N57 | PASS | PATTERN.md:394, profiling.md:192, languages/brief.md:55 — language re-export preserves its one dependency. |
| N58 | PASS | PATTERN.md:38, :418, profiling.md:200 — single Instruments contract replaces the retired ledgers and tool traits. |
| N59 | PASS | PATTERN.md:394, profiling.md:206 — per-crate output coverage delegated to the output check. |

## REVIEW-CHECKLIST.md

Verdict: **FAIL**, 30 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.34`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | REVIEW-CHECKLIST.md:101 vs domain/operators/api.txt:991 (6). |
| Q2 | FAIL | REVIEW-CHECKLIST.md:281 vs benchmarks/spec.md:301 (12). |
| Q3 | FAIL | REVIEW-CHECKLIST.md:127 vs tm-entries.md:995 (8). |
| Q4 | FAIL | REVIEW-CHECKLIST.md:292 vs checks/profiling.py:382 (19). |
| Q5 | FAIL | REVIEW-CHECKLIST.md:64 vs templates/brief.md:146 and benchmarks/verify.py:125 (1, 19). |
| Q6 | FAIL | REVIEW-CHECKLIST.md:236 vs BUILD.md:334 and benchmarks/spec.md:301 (12, 16). |
| Q7 | FAIL | REVIEW-CHECKLIST.md:234 vs gate-outcome.md:84; upgrades.md:46 vs REVIEW-CHECKLIST.md:138 (9–11). |
| A1 | FAIL | REVIEW-CHECKLIST.md:74; finding 3. |
| A2 | FAIL | REVIEW-CHECKLIST.md:75; finding 4. |
| A3 | PASS | REVIEW-CHECKLIST.md:76; PATTERN.md:312 and REVIEW-CHECKLIST.md:76 require named dependency ownership and callers. |
| A4 | PASS | REVIEW-CHECKLIST.md:77; checks/stub-workspace.py:24 describes cross-crate visibility checking; the adapter and fixture consumers supply the positive check. |
| A5 | PASS | REVIEW-CHECKLIST.md:78; checks/stub-workspace.py:21 distinguishes a surface-private item; domain/operators/api.txt:991 documents a removed item and its replacement. |
| A6 | FAIL | REVIEW-CHECKLIST.md:79; finding 26. |
| A7 | FAIL | REVIEW-CHECKLIST.md:80; finding 5. |
| B1 | FAIL | REVIEW-CHECKLIST.md:88; finding 2. |
| B2 | FAIL | REVIEW-CHECKLIST.md:89; finding 2. |
| B3 | FAIL | REVIEW-CHECKLIST.md:90; finding 27. |
| B4 | FAIL | REVIEW-CHECKLIST.md:91; finding 27. |
| B5 | FAIL | REVIEW-CHECKLIST.md:92; finding 29. |
| C1 | PASS | REVIEW-CHECKLIST.md:100; PATTERN.md:311 specifies construction-time collaborators. |
| C2 | FAIL | REVIEW-CHECKLIST.md:101; finding 6. |
| C3 | PASS | REVIEW-CHECKLIST.md:102; PATTERN.md:338 limits the dictionary and writer loans to the current call chain. |
| C4 | PASS | REVIEW-CHECKLIST.md:103; PATTERN.md:312 defines exactly the form-B trigger and environment trait. |
| C5 | FAIL | REVIEW-CHECKLIST.md:104; finding 15. |
| C6 | FAIL | REVIEW-CHECKLIST.md:105; finding 26. |
| C7 | PASS | REVIEW-CHECKLIST.md:106; application/screen/tests.tsv:13 drives a fixture ScreenFile; PATTERN.md:274 requires the fixture test. |
| D1 | FAIL | REVIEW-CHECKLIST.md:114; finding 24. |
| D2 | PASS | REVIEW-CHECKLIST.md:115; checks/check-files.py:186 locates the 5t Files inventory; benchmarks/sheet.md:484 has that section. |
| D3 | PASS | REVIEW-CHECKLIST.md:116; PATTERN.md:160 defines the service role and PATTERN.md:266 specifies concepts in domain. |
| D4 | FAIL | REVIEW-CHECKLIST.md:117; finding 16. |
| D5 | FAIL | REVIEW-CHECKLIST.md:118; finding 7. |
| E1 | FAIL | REVIEW-CHECKLIST.md:124; findings 4, 16. |
| E2 | PASS | REVIEW-CHECKLIST.md:125; tm-entries.md:78 lists the entry sets; :277 and :280 show actual package aliases and include paths for the grouped tools. |
| E3 | FAIL | REVIEW-CHECKLIST.md:126; finding 8. |
| E4 | FAIL | REVIEW-CHECKLIST.md:127; finding 8. |
| F1 | FAIL | REVIEW-CHECKLIST.md:135; finding 9. |
| F2 | PASS | REVIEW-CHECKLIST.md:136; tm-entries.md:480 specifies the no-cell-copies rule, protected types, borrowed methods and storage scope. |
| F3 | PASS | REVIEW-CHECKLIST.md:137; application/screen/tests.tsv:13 and :14 name distinct allocation and crossing checks. |
| F4 | FAIL | REVIEW-CHECKLIST.md:138; findings 9, 10. |
| G1 | FAIL | REVIEW-CHECKLIST.md:146; finding 28. |
| G2 | FAIL | REVIEW-CHECKLIST.md:147; finding 12. |
| H1 | PASS | REVIEW-CHECKLIST.md:155; BUILD.md:9 and REVIEW-CHECKLIST.md:312–314 distinguish one responsibility from two in the worked example. |
| H2 | FAIL | REVIEW-CHECKLIST.md:156; finding 25. |
| I1 | FAIL | REVIEW-CHECKLIST.md:164; finding 14. |
| I2 | FAIL | REVIEW-CHECKLIST.md:165; finding 9. |
| I3 | FAIL | REVIEW-CHECKLIST.md:166; finding 23. |
| I4 | FAIL | REVIEW-CHECKLIST.md:167; finding 14. |
| I5 | FAIL | REVIEW-CHECKLIST.md:168; finding 1. |
| J1 | FAIL | REVIEW-CHECKLIST.md:174; finding 17. |
| J2 | PASS | REVIEW-CHECKLIST.md:175; checks/check-ledger.py:12 enumerates both pinned revisions and :29 rejects declarations without a sheet or fate. |
| J3 | PASS | REVIEW-CHECKLIST.md:176; templates/brief.md:30–31 identifies the spec and authoritative interface; line 176 asks for a reader comparison. |
| K1 | PASS | REVIEW-CHECKLIST.md:184; checks/dataflow.py:154 and :289 identify private collaborators and factory edges for comparison with the actual listing. |
| K2 | PASS | REVIEW-CHECKLIST.md:185; checks/dataflow.py:359 checks import cycles and :481 checks producers; dataflow.md records the graph proof. This is the contracted structural check. |
| K3 | FAIL | REVIEW-CHECKLIST.md:186; finding 1. |
| K4 | FAIL | REVIEW-CHECKLIST.md:187; findings 1, 23. |
| L1 | FAIL | REVIEW-CHECKLIST.md:195; finding 16. |
| L2 | FAIL | REVIEW-CHECKLIST.md:196; finding 16. |
| L3 | FAIL | REVIEW-CHECKLIST.md:197; finding 16. |
| L4 | FAIL | REVIEW-CHECKLIST.md:198; finding 16. |
| M1 | PASS | REVIEW-CHECKLIST.md:206; PATTERN.md:429 specifies additive semantic relations. |
| M2 | PASS | REVIEW-CHECKLIST.md:207; PATTERN.md:429 permits providers other than the parser. |
| M3 | PASS | REVIEW-CHECKLIST.md:208; PATTERN.md:429 allows repository-level facts and :453 gives the project reader. |
| M4 | PASS | REVIEW-CHECKLIST.md:209; PATTERN.md:429 explicitly permits a prior phase. |
| M5 | PASS | REVIEW-CHECKLIST.md:210; PATTERN.md:429 forbids folding or dropping semantic information. |
| N1 | FAIL | REVIEW-CHECKLIST.md:234; finding 11. |
| N2 | FAIL | REVIEW-CHECKLIST.md:235; finding 20. |
| N3 | FAIL | REVIEW-CHECKLIST.md:236; finding 12. |
| N4 | FAIL | REVIEW-CHECKLIST.md:237; finding 11. |
| N5 | PASS | REVIEW-CHECKLIST.md:238; gate-outcome.md:83 lists all four warm/edit cells as judged. |
| N6 | FAIL | REVIEW-CHECKLIST.md:239; finding 20. |
| N7 | FAIL | REVIEW-CHECKLIST.md:240; finding 21. |
| N8 | FAIL | REVIEW-CHECKLIST.md:241; finding 21. |
| N9 | FAIL | REVIEW-CHECKLIST.md:242; finding 21. |
| N10 | FAIL | REVIEW-CHECKLIST.md:243; finding 20. |
| N11 | FAIL | REVIEW-CHECKLIST.md:244; finding 20. |
| N12 | FAIL | REVIEW-CHECKLIST.md:245; finding 10. |
| N13 | FAIL | REVIEW-CHECKLIST.md:246; findings 20, 21. |
| N14 | FAIL | REVIEW-CHECKLIST.md:247; finding 20. |
| N15 | FAIL | REVIEW-CHECKLIST.md:248; finding 20. |
| N16 | FAIL | REVIEW-CHECKLIST.md:249; findings 20, 21. |
| N17 | FAIL | REVIEW-CHECKLIST.md:250; finding 20. |
| N18 | FAIL | REVIEW-CHECKLIST.md:251; finding 20. |
| N19 | FAIL | REVIEW-CHECKLIST.md:252; finding 20. |
| N20 | FAIL | REVIEW-CHECKLIST.md:253; findings 20, 21. |
| N21 | FAIL | REVIEW-CHECKLIST.md:254; findings 20, 21. |
| N22 | PASS | REVIEW-CHECKLIST.md:255; profiling.md:286 and application/screen/tests.tsv:29 specify the N/4N allocation proof. |
| N23 | PASS | REVIEW-CHECKLIST.md:256; profiling.md:287 and application/screen/tests.tsv:14 give the zero-owned-cell and in-place read counts. |
| N24 | PASS | REVIEW-CHECKLIST.md:257; application/execute/brief.md:70 ties retained bytes to check I9 and caps them at 58,324,039. |
| N25 | FAIL | REVIEW-CHECKLIST.md:258; finding 20. |
| N26 | FAIL | REVIEW-CHECKLIST.md:259; finding 20. |
| N27 | FAIL | REVIEW-CHECKLIST.md:260; finding 20. |
| N28 | FAIL | REVIEW-CHECKLIST.md:261; finding 20. |
| N29 | FAIL | REVIEW-CHECKLIST.md:262; finding 20. |
| N30 | FAIL | REVIEW-CHECKLIST.md:263; finding 22. |
| N31 | FAIL | REVIEW-CHECKLIST.md:264; finding 12. |
| N32 | PASS | REVIEW-CHECKLIST.md:265; profiling.md:296 identifies the target, event and fields; benchmarks/brief.md:402 wires the harness report adapter. |
| N33 | FAIL | REVIEW-CHECKLIST.md:266; finding 21. |
| N34 | FAIL | REVIEW-CHECKLIST.md:267; finding 21. |
| N35 | FAIL | REVIEW-CHECKLIST.md:268; finding 22. |
| N36 | FAIL | REVIEW-CHECKLIST.md:269; finding 22. |
| N37 | PASS | REVIEW-CHECKLIST.md:270; profiling.md:301 and :507 identify the bench-verify metrics and compile-path owners. |
| N38 | FAIL | REVIEW-CHECKLIST.md:271; findings 19, 20. |
| N39 | FAIL | REVIEW-CHECKLIST.md:272; findings 19, 20. |
| N40 | FAIL | REVIEW-CHECKLIST.md:273; finding 21. |
| N41 | FAIL | REVIEW-CHECKLIST.md:274; finding 21. |
| N42 | FAIL | REVIEW-CHECKLIST.md:275; finding 21. |
| N43 | FAIL | REVIEW-CHECKLIST.md:276; finding 21. |
| N44 | FAIL | REVIEW-CHECKLIST.md:277; finding 21. |
| N45 | FAIL | REVIEW-CHECKLIST.md:278; finding 21. |
| N46 | FAIL | REVIEW-CHECKLIST.md:279; finding 21. |
| N47 | FAIL | REVIEW-CHECKLIST.md:280; finding 21. |
| N48 | FAIL | REVIEW-CHECKLIST.md:281; finding 12. |
| N49 | FAIL | REVIEW-CHECKLIST.md:282; finding 26. |
| N50 | FAIL | REVIEW-CHECKLIST.md:283; finding 26. |
| N51 | FAIL | REVIEW-CHECKLIST.md:284; finding 30. |
| N52 | FAIL | REVIEW-CHECKLIST.md:285; finding 30. |
| N53 | FAIL | REVIEW-CHECKLIST.md:286; findings 12, 21. |
| N54 | FAIL | REVIEW-CHECKLIST.md:287; findings 10, 13. |
| N55 | PASS | REVIEW-CHECKLIST.md:288; checks/profiling.py:223–227 checks the point name and landing-gate text; application/execute/brief.md:71 names the per-step points. |
| N56 | FAIL | REVIEW-CHECKLIST.md:289; finding 14. |
| N57 | FAIL | REVIEW-CHECKLIST.md:290; finding 7. |
| N58 | PASS | REVIEW-CHECKLIST.md:291; checks/profiling.py:268–270 rejects the withdrawn listing items; domain/measure/api.txt:120 records the former kit methods as removed. |
| N59 | FAIL | REVIEW-CHECKLIST.md:292; findings 19, 20. |

## templates/

Verdict: **FAIL**, 18 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.35`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | templates/brief.md:23 and :151; domain/table/brief.md:12 and gate-nocopy.md:166 contradict their claims. |
| Q2 | FAIL | templates/spec.md:122 vs upgrades.md:313–321; templates/brief.md:104 vs languages/brief.md:447. |
| Q3 | FAIL | templates/brief.md:30–34, :103 and :116 omit upgrade/fit inputs, executable profile checks and Tastemaker sources. |
| Q4 | FAIL | templates/brief.md:41, :43, :143 and :155–157; domain/table/brief.md:543–546 and gate-nocopy.md:128 supply missing arguments and prerequisites. |
| Q5 | FAIL | templates/brief.md:64 and :74 precede any upgrade overlay; :155 consumes unproduced traces. See upgrades.md:37–39 and gate-nocopy.md:128. |
| Q6 | FAIL | templates/brief.md:88 correctly requires adapter selection, but :123 and :174 leave exemptions and direct timing open; PATTERN.md:418 and REVIEW-CHECKLIST.md:229 settle both. |
| Q7 | FAIL | templates/spec.md:122 and :130 conflict with upgrades.md:316–321 and omit the assigned effect at gate-outcome.md:620. |
| A1 | PASS | templates/brief.md:74–81 accounts for the three API groups and removed public items; domain/table/api.txt:3–5 identifies the listing as the source. |
| A7 | FAIL | templates/brief.md:143 omits public fixtures where listed; domain/table/brief.md:545. |
| B1 | PASS | templates/spec.md:81 and templates/brief.md:173 ban public Option. |
| B2 | PASS | templates/spec.md:81 and templates/brief.md:173 require named types in place of bare primitives. |
| B3 | FAIL | templates/brief.md:123 leaves the one-definition check unspecified; domain/table/brief.md:426 identifies its verifier. |
| C1 | PASS | templates/spec.md:71–74 and :138–140 prescribe injection at construction. |
| C6 | PASS | templates/spec.md:68–74 places concrete composition at the edge, consistently with templates/brief.md:85–88. |
| D1 | FAIL | templates/brief.md:16 and :56 prescribe a common product tree; benchmarks/brief.md:5 and languages/brief.md:5 require different targets. |
| D5 | FAIL | templates/brief.md:104 conflicts with languages/spec.md:18 and languages/brief.md:447. |
| E1 | FAIL | templates/brief.md:116 lacks the violation ID and FIXED check from tm-entries.md:930. |
| E2 | FAIL | templates/brief.md:116 lacks the crate/spec pair and new path required at REVIEW-CHECKLIST.md:125. |
| E3 | FAIL | templates/brief.md:116 lacks old-path replacement versions; languages/brief.md:553 gives the actual entries. |
| E4 | FAIL | templates/brief.md:116 lacks intent and globs for new rules; REVIEW-CHECKLIST.md:127. |
| F1 | FAIL | templates/spec.md:122 gives the wrong item to preserve the gain; domain/operators/spec.md:686 gives the listing type. |
| F2 | FAIL | templates/brief.md:108 has no hot-read/copy evidence, which application/execute/brief.md:727 supplies. |
| F3 | FAIL | templates/brief.md:92 lacks the applicable allocation and crossing test obligations; application/execute/tests.tsv:147–148. |
| F4 | FAIL | templates/brief.md:108–112 omits assigned figures and same-window noise policy; gate-outcome.md:92 and :617–622. |
| G1 | FAIL | templates/brief.md:111–112 lacks the reached listing item and comparison that prove the same benchmark still runs; benchmarks/brief.md:645. |
| G2 | FAIL | templates/brief.md:100 and :111–112 lack the stderr-key/event evidence; benchmarks/brief.md:646 and application/execute/brief.md:731. |
| H1 | PASS | templates/spec.md:25 and :29–31 ask for one crate's ownership and explicitly identify the owners of out-of-scope work; BUILD.md:13–14 supplies the one-thing rule. |
| I1 | FAIL | templates/brief.md:6 forbids open choices but :103 and :151 leave gate commands and their inputs for the author/builder to reconstruct. |
| I2 | FAIL | templates/brief.md:32 calls moves.tsv complete despite the additional source ranges in upgrades.md:37–38, e.g. :100–101. |
| I3 | FAIL | templates/brief.md:92 excludes dropped rows; edges/sdk/tests.tsv:45 documents one. |
| I4 | FAIL | templates/brief.md:155–157 can return the final split's success after an earlier failure; gate-nocopy.md:166 requires a failure on any breach. |
| I5 | FAIL | templates/brief.md:137 checks one package in the default feature set; BUILD.md:172–189 and domain/table/brief.md:457 require joint stub proof. Add the integrator's joint stub/probe check and expected zero errors/warnings alongside finding 9's package check. |
| K4 | FAIL | templates/brief.md:30–34 omits fit.rs and :137 omits features; BUILD.md:179–184 and REVIEW-CHECKLIST.md:187 name the probe and scope. |
| L1 | FAIL | templates/spec.md:13 contradicts the language owner's required content at languages/spec.md:12. |
| L2 | FAIL | templates/spec.md:13 applies the engine prohibition even to the benchmark specification, benchmarks/brief.md:24. |
| L3 | FAIL | templates/spec.md:13 prevents the owner from naming its D2 relations as languages/spec.md:28 requires. |
| L4 | FAIL | templates/spec.md:13 supplies a blanket prohibition instead of the allowed benchmark locations in REVIEW-CHECKLIST.md:198 and benchmarks/brief.md:26–28. |
| N12 | FAIL | templates/brief.md:156 names the splitter but omits the ordered inputs and accurate G1 result in gate-nocopy.md:128 and :166. |
| N3 | FAIL | templates/brief.md:100 lacks phase-key ownership and the measuring-image distinction; REVIEW-CHECKLIST.md:236 and :281. |
| N22 | FAIL | templates/brief.md:92 does not request the applicable constant-allocation test in REVIEW-CHECKLIST.md:255. |
| N23 | FAIL | templates/brief.md:92 does not request the zero-owned-cell crossing test; application/execute/tests.tsv:148. |
| N24 | FAIL | templates/brief.md:111–112 lacks the retention bar required in a done-when row; application/execute/brief.md:70. |
| N31 | FAIL | templates/brief.md:100 leaves session keys unspecified; see application/execute/brief.md:731 and REVIEW-CHECKLIST.md:264. |
| N32 | FAIL | templates/brief.md:100 leaves node event fields unspecified; see application/execute/brief.md:731. |
| N33 | PASS | templates/spec.md:146–150 explicitly requests rows in/out for each point. |
| N34 | FAIL | templates/spec.md:146–148 lacks counted outcomes; application/execute/brief.md:787 supplies actual outcome names. |
| N35 | FAIL | templates/brief.md:101 gives two sizes but omits the three required growth outputs (REVIEW-CHECKLIST.md:268). |
| N36 | FAIL | templates/brief.md:101 fixes one path and says measured methods; REVIEW-CHECKLIST.md:269 requires all public use cases/service methods via the public constructor and fixtures. |
| N42 | FAIL | templates/brief.md:90–97 omits the every-point fixture test checked at checks/profiling.py:247–248. |
| N48 | FAIL | templates/spec.md:73 names default builds but omits the metered run-counter readings and zero clock keys in the product/gate; REVIEW-CHECKLIST.md:281. |
| N49 | PASS | templates/spec.md:71–74, :134–140 and templates/brief.md:96–98 require the generic injected kit and identify unmeasured constructors/places. |
| N50 | FAIL | templates/spec.md:148 gives a string pattern without the enum/conversion that PATTERN.md:414 requires. |
| N51 | PASS | templates/brief.md:98 and templates/spec.md:150 explicitly identify the four inner-loop scopes that get no point. |
| N52 | PASS | templates/brief.md:85–88 and :99 identify collaborators passed through constructors; templates/spec.md:134 names each collaborator and trait. |
| N53 | FAIL | templates/brief.md:174 qualifies direct clock use by purpose; PATTERN.md:418 forbids engine-local timing outright. |
| N54 | FAIL | templates/spec.md:73 specifies default builds but omits the product/gate symbol and stderr proof in REVIEW-CHECKLIST.md:287. |
| N55 | FAIL | templates/brief.md:102 does not generate the required per-point workload string at checks/profiling.py:51. |
| N56 | FAIL | templates/brief.md:103 cites absent rows; checks/profiling.py:171–184 requires both profile commands to resolve. |
| N57 | FAIL | templates/brief.md:104 contradicts the language re-export at languages/brief.md:447. |
| N59 | FAIL | templates/brief.md:150–157 omits the profile outputs check; checks/done_when.py:185–190 supplies it. |

## upgrades.md

Verdict: **FAIL**, 19 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.36`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | upgrades.md:72 vs control bench.rs:1827–1832, finding 3 |
| Q2 | FAIL | upgrades.md:240 vs inbound/lint/api.txt:225–227 |
| Q3 | FAIL | upgrades.md:313 vs application/execute/api.txt:23–31 |
| Q4 | FAIL | upgrades.md:468 and :529, findings 13–14 |
| Q5 | FAIL | upgrades.md:308 vs domain/symbols/api.txt:53 and application/screen/api.txt:35 |
| Q6 | FAIL | upgrades.md:339–347 duplicates the definition at application/execute/api.txt:259; upgrades.md:550 lacks the owed-outcome rule |
| Q7 | FAIL | upgrades.md:373 vs gate-outcome.md:341 and :355 |
| A7 | FAIL | upgrades.md:339 vs application/execute/api.txt:174 and :258–259 |
| B3 | FAIL | upgrades.md:347 vs application/execute/api.txt:259 |
| D2 | PASS | upgrades.md:100, :170, :335, :421 name crate-role destinations present in the owning manifests |
| E1 | PASS | tm-entries.md:929–930 reports no open violation row in the frozen inventory |
| E2 | N/A | upgrades.md:50–60 assigns changes to existing crates, adds no placement entry |
| E3 | N/A | upgrades.md:517–520 moves benchmark query data, changes no Tastemaker rule path |
| E4 | PASS | upgrades.md:325–327 relies on the copy restriction drafted with its scope in tm-entries.md:480 and :493 |
| F1 | FAIL | upgrades.md:93–106 omits the field/completeness inputs to the claimed screen gain |
| F2 | PASS | upgrades.md:325–327 excludes cross-worker column copies, consistent with PATTERN.md:350 |
| F3 | PASS | application/screen/tests.tsv:13–14 and :29 cover in-place reads, crossings and allocation growth on the filter path at upgrades.md:93 |
| F4 | FAIL | upgrades.md:373 vs :382 and gate-outcome.md:341 |
| G1 | FAIL | upgrades.md:46 vs benchmarks/sheet.md:778 changes the Root workload |
| G2 | FAIL | upgrades.md:372 lacks call-total semantics, application/execute/spec.md:730 |
| I1 | FAIL | upgrades.md:513–515 gives suspects and no chosen transformation |
| I2 | FAIL | upgrades.md:37 and :517 give the wrong ownership/row for an already incorporated move; all 14 TSV source paths exist and explicit ranges are in bounds |
| I3 | PASS | upgrades.md:516 preserves I001 cases, benchmarks/moves.tsv:1130 preserves the data except the query; application/screen/tests.tsv:12 and :16 preserve skip safety cases |
| I4 | FAIL | upgrades.md:468 and :529 omit required run inputs, findings 13–14 |
| I5 | N/A | upgrades.md:339 is a listing edit instruction. Compile verification excluded by the review constraints |
| J1 | FAIL | upgrades.md:90 and :160 cite the wrong declarations, finding 16 |
| K4 | N/A | application/screen/fit.rs:521 exercises field lookup; executing fit probes was excluded |
| L1 | PASS | upgrades.md:101 obtains kinds, fields and words from the file contract; :410 assigns Python namespace behavior to Python |
| L2 | PASS | upgrades.md:513–520 assigns I001 solely to benchmark query text |
| L3 | PASS | upgrades.md:101 and :539–542 use language-supplied vocabulary and the named-relation path |
| L4 | PASS | upgrades.md:520 and benchmarks/moves.tsv:1225 put I001 under the Python benchmark pack |
| N1 | FAIL | upgrades.md:373 vs gate-outcome.md:341, wall outcome |
| N2 | FAIL | upgrades.md:373 vs gate-outcome.md:355, CPU outcome |
| N3 | FAIL | upgrades.md:22 and :219–221 mislabel the admission clock baseline |
| N4 | FAIL | upgrades.md:22 vs T1:1–3; the distinct zero-file Ir figures at upgrades.md:260 do match REPORT:101–102 |
| N12 | FAIL | upgrades.md:370 vs gate-nocopy.md:87, finding 12 |
| N13 | FAIL | upgrades.md:468 lacks a comparable call and Ir recipe, finding 13 |
| N18 | FAIL | upgrades.md:373 vs gate-outcome.md:348, heap outcome |
| N22 | PASS | application/screen/tests.tsv:29 covers N and 4N for the per-file pass of upgrades.md:93 |
| N23 | PASS | application/screen/tests.tsv:14 requires zero owned cells on the same path |
| N31 | FAIL | upgrades.md:372 vs application/execute/spec.md:730, finding 18 |
| N48 | FAIL | upgrades.md:280 and :372 lack the metered collection and aggregation recipe at application/execute/brief.md:338 and application/execute/spec.md:906 |
| N51 | PASS | upgrades.md:468 counts index work from external traces |
| N53 | PASS | upgrades.md:468 assigns external pricing to the integrator; BUILD.md:105 and :335 govern image composition |

## mechanisms.md

Verdict: **FAIL**, 27 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.37`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | mechanisms.md:25, mechanisms.md:135 and mechanisms.md:189 disagree on the inventory. |
| Q2 | FAIL | mechanisms.md:143 names a removed type at domain/operators/api.txt:994; mechanisms.md:226 restores a removed field. |
| Q3 | FAIL | mechanisms.md:245 leaves the screen mapping to the builder; application/screen/spec.md:627 already specifies its crossing-domain test. |
| Q4 | FAIL | mechanisms.md:209 omits workspace generation and a compile command; mechanisms.md:211 gives only a script path. |
| Q5 | FAIL | mechanisms.md:100 defers mandatory first-build work; mechanisms.md:186 omits the replay-before-load condition at inbound/lint/spec.md:670. |
| Q6 | FAIL | mechanisms.md:164 endorses the withdrawn switch; mechanisms.md:144 conflicts with the owned cell scratch at domain/operators/fit.rs:382. |
| Q7 | FAIL | mechanisms.md:187 defers an in-build performance fix; upgrades.md:496, upgrades.md:529 and perf-gains.tsv:4 identify the cause and targets. |
| B1 | PASS | The four destination signatures at mechanisms.md:81–90 expose no Option; compare domain/table/api.txt:88 and outbound/store/api.txt:114. |
| B2 | PASS | mechanisms.md:81–90 use CellWord, ColumnNumber, RowCount and typed renumberings; domain/table/api.txt:89 and :102 agree. |
| B3 | PASS | mechanisms.md:182 gives report types one owner; edges/sdk/api.txt:185 and :215 re-export the owning types. |
| C1 | FAIL | mechanisms.md:226 puts the budget on the request; application/project/spec.md:551 wires it through new. |
| C5 | PASS | mechanisms.md:163 keeps a generic hot table reader; mechanisms.md:180 retains language dispatch at a coarse seam, as outbound/language/spec.md:765 specifies. Reader-open frequency is a separate error. |
| E4 | PASS | mechanisms.md:144 names no-cell-copies; tm-entries.md:480 gives its scope, parameters and intent. The fit violating that rule fails F2. |
| F1 | FAIL | mechanisms.md:187 gives perf row 3 the wrong delivery date; upgrades.md:513 puts the query rewrite inside the first build. |
| F2 | FAIL | mechanisms.md:144 and domain/operators/fit.rs:382–385 disagree on ownership of sorted probe keys. |
| F3 | PASS | M1/M6/M50 are backed by owned-cell and allocation checks; application/execute/tests.tsv:148, application/execute/brief.md:662, domain/operators/tests.tsv:175, mechanisms.md:188. |
| F4 | FAIL | mechanisms.md:100 and :187 defeat the upgrade acceptance bars at upgrades.md:46–48 and :529–531. |
| G1 | FAIL | mechanisms.md:183 treats replay equality as proved; benchmarks/tests.tsv:407 defines the additional test, and benchmarks/brief.md:751 gates completion on its result. |
| G2 | FAIL | mechanisms.md:156 supplies internal field names where the gate runner needs the emitted clock record at domain/measure/spec.md:306. |
| I1 | FAIL | mechanisms.md:177 and :245 leave an explicit choice of screen mapping. |
| I2 | FAIL | mechanisms.md:186 points to domain/programs/moves.tsv:41 for admission; that row concerns host aliases. |
| I4 | FAIL | mechanisms.md:209–211 omit executable verification steps and their required inputs; see checks/stub-workspace.py:36–42. |
| I5 | N/A | mechanisms.md:209 states a compiled-workspace outcome; cargo is outside this review. No current compile result certified. |
| J1 | FAIL | mechanisms.md:143 gives an obsolete associated type, mechanisms.md:153 gives obsolete method names, and mechanisms.md:202 misquotes the probe pattern. |
| K2 | FAIL | mechanisms.md:143 describes an edge removed at domain/operators/api.txt:994; mechanisms.md:144 misses the hot data leaving the store at domain/operators/fit.rs:384. |
| K3 | FAIL | mechanisms.md:209 lacks a reproducible generation and cold compile sequence. The actual compile result is unverified. |
| K4 | FAIL | The M6 compile probe at domain/operators/fit.rs:382 shows the prohibited key collection despite mechanisms.md:144. |
| L1 | PASS | mechanisms.md:189 puts the two language-specific relations in the owning languages; domain/relations/spec.md:773 specifies their removal. |
| L2 | PASS | mechanisms.md:189 names Ruff and Tastemaker as verification workloads; gate-outcome.md:375–376 places the checks outside the engine. |
| L3 | PASS | mechanisms.md:189 names the declaration and survivor-only named fill; outbound/language/api.txt:50 and :64 offer both, with the old catalog pair removed per domain/relations/spec.md:25. |
| M3 | PASS | mechanisms.md:142 and :155 retain worker handovers and cross-request seeds; application/project/spec.md:97 and domain/operators/api.txt:157 carry them. |
| N3 | FAIL | mechanisms.md:156 omits bound_proofs and the output-key mapping at profiling.md:253 and domain/measure/spec.md:306. |
| N20 | PASS | mechanisms.md:188 explicitly assigns allocator-call gate G3 to M50; gate-nocopy.md:195 defines that measure. |
| N23 | PASS | application/execute/tests.tsv:148 names zero owned_cell and in-place reads; domain/operators/tests.tsv:175 names the kernel crossings test. This verifies test specification, not M6’s scratch ownership. |
| N24 | PASS | mechanisms.md:139 ties row 18 to packed answers. application/execute/brief.md:871 gives the exact 58,324,039-byte retained and 1,510.0-MiB peak limits. |
| N31 | FAIL | mechanisms.md:156 does not distinguish emitted session counters and phase records as required at profiling.md:448. |
| N32 | PASS | mechanisms.md:184 keeps node counts separate from the dormant ledger; application/execute/spec.md:851 assigns step_runs and nodes_made to the reporting adapter. |
| N33 | PASS | mechanisms.md:184 preserves CPU, self CPU and rows in/out per point; domain/measure/spec.md:189 and profiling.md:443–446 specify the fields. |
| N48 | FAIL | mechanisms.md:156 specifies an incomplete run-counter contract; domain/measure/spec.md:306 lists the separate clock record including worker_cpu. |
| N53 | FAIL | mechanisms.md:184 limits METER rows to images; profiling.md:254 also allows the profiling binary and instrumented SDK caller. |
| N54 | PASS | mechanisms.md:156 assigns Off to product and gate; profiling.md:251 and :445 identify the plain images and their lack of METER output. |
| N55 | FAIL | mechanisms.md:184 omits the per-step Off instruction bar at profiling.md:188 and :485. |
| N58 | PASS | mechanisms.md:184 drops the dormant ledger and Profile injection; domain/measure/spec.md:305 records the decision. |

## levers.md

Verdict: **FAIL**, 25 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.38`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | levers.md:74,196,203,329 contradict application/execute/api.txt:105, domain/table/api.txt:311, mechanisms.md:140 and application/execute/tests.tsv:168. |
| Q2 | FAIL | levers.md:175,191,247 contradict domain/programs/api.txt:11–12, application/screen/api.txt:189–192 and upgrades.md:325–328. |
| Q3 | FAIL | levers.md:126,263,341,348–355 leave crossing proposals, ownership or acceptance unsettled. |
| Q4 | FAIL | levers.md:124,127,321 omit required check inputs; checks/listing-diff.py:40–43 and gate-nocopy.md:159 supply them. |
| Q5 | FAIL | levers.md:175 omits owner bind after grouping; levers.md:259–261 requires one combined pass while the live caller still makes two; domain/programs/api.txt:11–12 and application/screen/api.txt:37–38. |
| Q6 | FAIL | levers.md:172 conflicts with D4 replay; levers.md:199 prescribes a catalog item without D2's language-owned route (inbound/lint/spec.md:554; domain/relations/spec.md:25). External trace selection at levers.md:321 is not an engine switch. |
| Q7 | FAIL | levers.md:247,285–288,348–355 misstate the measured L7 mechanism, the L44 split and the one-edit decision (upgrades.md:325–328; gate-outcome.md:323,624). |
| A7 | FAIL | levers.md:74 differs from application/execute/api.txt:105 and the actual call in inbound/lint/fit.rs:199. |
| B1 | PASS | The L7 seam at levers.md:68–74 and application/execute/api.txt:100–105 has no public Option. |
| B2 | PASS | The same seam uses named inputs, job rules, shares and scratch (levers.md:79; application/execute/api.txt:103–105). |
| B3 | PASS | levers.md:331 uses one catalog definition and generated fillers for shared relations; see outbound/language/api.txt:58–60. Finding 13 concerns which facts belong there. |
| E1 | N/A | levers.md:23–27 defines no crate entry or violation ledger (REVIEW-CHECKLIST.md:124). |
| E2 | N/A | The map consumes crate listings (levers.md:51); tm-entries.md:36 owns the per-crate entries. |
| E3 | N/A | levers.md:200 changes benchmark query text, not Tastemaker rule path globs (upgrades.md:511–520). |
| E4 | PASS | The existing no-copy constraint invoked at levers.md:253–256 has its own drafted rule and cases at tm-entries.md:559,580,607. |
| F1 | FAIL | levers.md:196 ties row 39 to a removed overload (domain/table/api.txt:83–84,311). |
| F2 | FAIL | levers.md:184,253–255 misses the actual store-side distinct-key traversal that enforces the hot-data boundary (domain/table/api.txt:86,315). |
| F3 | PASS | The keyed path invokes the narrowed spike at levers.md:254; gate-outcome.md:715 and domain/operators/brief.md:666 name repeated-key and allocation/crossing checks. |
| F4 | FAIL | levers.md:215,348–355 omit the Root hold and conflate stage 3 with the rebuild target (upgrades.md:46–48; gate-outcome.md:305–306,323). |
| G1 | FAIL | Main's kernel/graph benchmark sources are real (levers.md:323; domain/operators/moves.tsv:27–28), but L40 changes what closed requests evaluate (levers.md:211; inbound/lint/spec.md:143). |
| G2 | PASS | levers.md:189,322 preserves phase-clock production through injected run counters; profiling.md:253 identifies the measuring compositions and keys. |
| H2 | FAIL | levers.md:175,186,192,203,209 name private changes at odds with their own descriptions or the listed owners (domain/operators/api.txt:156; mechanisms.md:140; outbound/cache/spec.md:532). |
| I1 | FAIL | levers.md:263,341,348–355 leave implementation or acceptance choices open; outbound/cache/sheet.md:749–753 already settles the cache choice. |
| I3 | FAIL | levers.md:329 names a nonexistent acceptance test in place of application/execute/tests.tsv:168. |
| I4 | FAIL | levers.md:124,321 omit arguments and success conditions (domain/operators/brief.md:774,821; checks/listing-diff.py:430). |
| J1 | FAIL | levers.md:74,172,175,196 quote obsolete signatures (application/execute/api.txt:105; inbound/lint/api.txt:32; domain/plan/api.txt:34; domain/table/api.txt:83–84). |
| J3 | FAIL | The summary's L20 pass selector at levers.md:191 is listed only as removed (application/screen/api.txt:189). |
| L1 | FAIL | levers.md:199,268–270 give no language-owned path for a language-only relation (domain/relations/spec.md:25). |
| L2 | PASS | levers.md:128,271–274 explicitly forbids rule-specific engine work; upgrades.md:513–516 limits I001 to pack text over existing general relations. |
| L3 | FAIL | levers.md:331 universally directs new relations to the catalog despite outbound/language/api.txt:50,64,127 and D2. |
| L4 | PASS | levers.md:200,271 places the I001 change in the pack; upgrades.md:520 gives the benchmark asset's actual destination. |
| M1 | FAIL | levers.md:199 treats each added relation as an interface crossing, overlooking a language declaration through the existing named path (outbound/language/api.txt:50,64). |
| M3 | FAIL | levers.md:211 would exclude some files contributing to repository-wide answers (inbound/lint/spec.md:143,708). |
| N1 | FAIL | levers.md:341 uses unspecified remaining wall time to trigger a contract change; upgrades.md:48 gives a same-window cell comparator. |
| N2 | FAIL | levers.md:215,285–288 combines unlike attribution slices of the CPU regression (gate-outcome.md:624; build/join-split/REPORT.md:15,73–88). |
| N3 | PASS | levers.md:189 uses the injected run-counters adapter for phase clocks (mechanisms.md:156; profiling.md:253). |
| N4 | PASS | levers.md:225–226's Python startup range agrees with gate-outcome.md:595; 19/103 ms are historical measured causes (gate-outcome.md:317). |
| N5 | FAIL | levers.md:353 recommends replacing the 177 ms stage-3 bar; gate-outcome.md:323 and outbound/cache/sheet.md:749–764 distinguish the two obligations. |
| N12 | FAIL | levers.md:321 lacks the per-project operands, trace prerequisites and bound in gate-nocopy.md:138–159. |
| N17 | PASS | levers.md:339 correctly leaves the peak split open and quotes the historical 272 to 433 MiB comparison (gate-outcome.md:25–26,624). |
| N30 | PASS | levers.md:350's 0.84 MB fastapi K size agrees with gate-outcome.md:339,625; the block-retention increase is labeled an estimate. |
| N33 | PASS | levers.md:322 directs operator counts to injected points; domain/operators/brief.md:714,724 and profiling.md:297 describe row accounting. |
| N36 | PASS | levers.md:323 identifies the historical kernel/graph and filler benches, with restoration specified at domain/operators/moves.tsv:27–28 and languages/moves.tsv:393; domain/ryoql/brief.md:91 specifies the new parse/check/syntax targets. |
| N40 | PASS | levers.md:322 puts the operator clock at instrumented points; domain/operators/brief.md:114 and profiling.md:525 identify the replacement for the ledger. |
| N42 | PASS | levers.md:322 uses injected counts at operator points (domain/operators/brief.md:494–496,724). |
| N48 | PASS | levers.md:189 uses run counters for phase keys; mechanisms.md:156 makes them zero with InstrumentsOff. |
| N53 | FAIL | levers.md:189's exclusive caller list omits the SDK composition at profiling.md:122,254. |
| N58 | FAIL | levers.md:172 reintroduces LintRound in the quoted public signature despite REVIEW-CHECKLIST.md:291 and inbound/lint/api.txt:32. |

## gate-outcome.md

Verdict: **FAIL**, 20 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.39`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | gate-outcome.md:25 misquotes perf-gains.tsv:7. |
| Q2 | FAIL | gate-outcome.md:597 drops obligations in upgrades.md:373. |
| Q3 | FAIL | gate-outcome.md:375 has no suppression cell key, producer or comparator. |
| Q4 | FAIL | gate-outcome.md:179 contains literal shell redirections. |
| Q5 | FAIL | gate-outcome.md:176 uses existing product records before requiring replay floors at :286. |
| Q6 | FAIL | gate-outcome.md:299 claims between-call coverage from a one-call replay, and :317 erases the D3 refusal path. |
| Q7 | FAIL | gate-outcome.md:313 calls a one-worker control a measured ten-worker result, contrary to upgrades.md:280. |
| C1 | FAIL | gate-outcome.md:298 differs from the replay's injected store in benchmarks/brief.md:401. |
| C6 | PASS | gate-outcome.md:727–736 puts composition at the images and profiler. |
| E1 | N/A | gate-outcome.md:61 owns no crate or violation inventory. |
| E2 | N/A | gate-outcome.md:65–75 defines no crate registration. |
| E3 | N/A | gate-outcome.md:376 cites existing rules as workloads and specifies no rule path migration. |
| E4 | N/A | gate-outcome.md:376 names existing rule readers, with no new architectural lint to draft. |
| F1 | FAIL | gate-outcome.md:306 cannot verify perf row 6's Root gain on the named new image. |
| F4 | FAIL | gate-outcome.md:701 lists only Python ten-worker wall where upgrades.md:373 requires eight benches and three metrics. |
| G1 | FAIL | gate-outcome.md:190 gives a replay workload the current runner does not run (benchmarks/sheet.md:772–783). |
| G2 | FAIL | gate-outcome.md:227 promises shard evidence absent from the records. |
| I1 | FAIL | gate-outcome.md:290 and :157 require different actions for a missing judged floor. |
| I4 | FAIL | gate-outcome.md:174–180 lacks an executable invocation with bound inputs. |
| L1 | PASS | gate-outcome.md:375–376 assigns the two language concepts to their languages, per languages/spec.md:28. |
| L2 | PASS | gate-outcome.md:623 assigns I001 to the benchmark pack. |
| L3 | PASS | gate-outcome.md:375–376 agrees with the named-relation move at mechanisms.md:189. |
| L4 | PASS | gate-outcome.md:623 places the rule rewrite with benchmarks, as upgrades.md:545–546 requires. |
| N1 | FAIL | gate-outcome.md:84 and :277 disagree about one-worker wall on replay. |
| N2 | FAIL | gate-outcome.md:597 omits non-Python ten-worker CPU improvements. |
| N3 | PASS | gate-outcome.md:737–741 puts phase readings in measuring images. |
| N4 | FAIL | gate-outcome.md:281 requires a replay start-up cell the comparator skips. |
| N5 | FAIL | gate-outcome.md:323 mixes a wall baseline with a historical CPU comparison. |
| N12 | FAIL | gate-outcome.md:125 omits G1's total and 1% attribution rule at gate-nocopy.md:87. |
| N17 | PASS | gate-outcome.md:199–201 labels RSS informational. |
| N18 | FAIL | gate-outcome.md:321 calls 432.3 MiB the floor for a 386.1 MiB heap cell. |
| N20 | FAIL | gate-outcome.md:126 retains the +0.5% bar but the named new Root workload cannot supply its count (benchmarks/sheet.md:778, :887). |
| N30 | FAIL | gate-outcome.md:118 applies a relative verdict to an absolute-byte metric. |
| N31 | FAIL | gate-outcome.md:227 claims a recorded binding count the producer omits. |
| N48 | PASS | gate-outcome.md:727–739 separates instrumented phase readings from external gate measures. |
| N53 | PASS | gate-outcome.md:729–736 assigns real tools to edges. |
| N54 | PASS | gate-outcome.md:727 and :741–744 prescribe Off, the five-image symbol check and G6. |

## gate-nocopy.md

Verdict: **FAIL**, 17 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.40`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | gate-nocopy.md:106,179,222,266,282 gives incorrect outputs, feature history or tool status. |
| Q2 | FAIL | gate-nocopy.md:87,222 versus benchmarks/spec.md:245 and outbound/store/spec.md:592. |
| Q3 | FAIL | gate-nocopy.md:256,283 leaves a missed copy and a deferred required workload. |
| Q4 | FAIL | gate-nocopy.md:188,207,219,240 does not supply executable, fail-closed checks. |
| Q5 | FAIL | gate-nocopy.md:148 consumes the map before :153 produces it; :230 consumes the product before :245 builds it. |
| Q6 | FAIL | gate-nocopy.md:31,131,222 leaves exemptions and a withdrawn feature in the landing procedure; outbound/store/brief.md:80 and BUILD.md:459 bind. |
| Q7 | FAIL | gate-nocopy.md:87,192 versus upgrades.md:46 and gate-outcome.md:397–403. |
| A7 | FAIL | gate-nocopy.md:282 calls the check unavailable; checks/listing-diff.py:2–9 specifies its accepted inputs and success. |
| B3 | FAIL | gate-nocopy.md:78 gives the Off alias its own struct declaration; domain/measure/api.txt:70–75. |
| C1 | FAIL | gate-nocopy.md:13 names a store where PATTERN.md:336 requires injection of the factory. |
| C2 | FAIL | gate-nocopy.md:13 versus domain/operators/api.txt:148,992 on private worker ownership. |
| C6 | PASS | gate-nocopy.md:70–81,262 assigns adapter selection to the composing edge; gate-outcome.md:725–729 agrees. |
| E4 | PASS | The two named rules have intents and globs at tm-entries.md:480–481 and implementations under tm-assets/tastemaker/rules. Finding 15 concerns the scope of the actual detector. |
| F2 | FAIL | gate-nocopy.md:256,284 promises coverage the detector and counters cannot supply; see finding 15. |
| F3 | PASS | The tests actually exist as work-order rows: application/execute/tests.tsv:148, application/project/tests.tsv:77,80, outbound/store/brief.md:209. The page's feature instruction fails Q2. |
| F4 | FAIL | gate-nocopy.md:42,87,192 omits the strict Root bar and misstates how peak is judged; outbound/store/spec.md:553–556. |
| G1 | FAIL | gate-nocopy.md:87,128 does not preserve equivalent root/replay operations per benchmarks/brief.md:585–594. |
| G2 | FAIL | gate-nocopy.md:234 sends clock reads elsewhere without the plain/metered process evidence; benchmarks/verify.py:84–107. |
| I1 | FAIL | gate-nocopy.md:247,283 leaves a prose-only positive control and a required cell deferred. |
| I2 | FAIL | gate-nocopy.md:151–158 assumes a map for the current moves; checks/crate-map-from-moves.tsv:2 does not match the 24 inputs. |
| I4 | FAIL | gate-nocopy.md:207,219,230,240; findings 8–10. |
| J1 | FAIL | gate-nocopy.md:75–78 versus domain/measure/api.txt:17,70–75. |
| L1 | PASS | gate-nocopy.md:87 names languages as external workloads. It places no language decision in an engine crate. |
| L2 | PASS | gate-nocopy.md:50–52,87 measures built images; it assigns no benchmark rule to engine code. |
| N3 | FAIL | gate-nocopy.md:234–236 omits the phase evidence at benchmarks/verify.py:84–97. |
| N12 | FAIL | gate-nocopy.md:148 assumes a current map; the Root ceiling is absent at :87. |
| N17 | PASS | gate-nocopy.md:185–187 explicitly treats the ru_maxrss quick check as informational. |
| N18 | FAIL | gate-nocopy.md:192,283 fails to judge both heap peaks including replay. |
| N20 | FAIL | The +0.5% allocation arithmetic at gate-nocopy.md:199–209 matches build/one-engine/scripts/price-malloc-calls.py:23–26,44–49, but the prescribed invocation cannot run directly and lacks the correct replay input. |
| N23 | PASS | The zero-owned and in-place read obligations are named in application/execute/tests.tsv:148 and application/project/tests.tsv:77; see gate-nocopy.md:256. They establish counts, not all destinations. |
| N31 | FAIL | gate-nocopy.md:88 covers peak only; REVIEW-CHECKLIST.md:32,264 assigns G2 the session keys too. |
| N48 | FAIL | gate-nocopy.md:234–236 identifies the metered family but supplies no comparison; benchmarks/brief.md:858–859. |
| N49 | PASS | gate-nocopy.md:73–76 requires injected Instruments; domain/measure/spec.md:58 identifies the crossed services and the per-element boundary. |
| N53 | FAIL | gate-nocopy.md:230–234 states the correct Off composition but its check can pass an unreadable image; benchmarks/verify.py:59–66. |
| N54 | FAIL | gate-nocopy.md:219,230 omits product test-only coverage, metered controls and a no-METER process assertion; REVIEW-CHECKLIST.md:287. |

## profiling.md

Verdict: **FAIL**, 16 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.41`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | profiling.md:503 says 48 ledger sites; profiling.md:404, mechanisms.md:184 and the pinned source give 46. |
| Q2 | FAIL | profiling.md:253 conflicts with benchmarks/spec.md:285 on the adapter passed by diagnostic mains. |
| Q3 | FAIL | profiling.md:207 and :457 leave required capture sets and multi-component results ambiguous. |
| Q4 | FAIL | profiling.md:488 omits the required fixtures feature for validate; inbound/validate/brief.md:488 gives the runnable form. |
| Q5 | FAIL | profiling.md:490 checks build measures before collection and joining; benchmarks/brief.md:606 orders both. |
| Q6 | FAIL | profiling.md:486 breaks the single language dependency in languages/brief.md:55; :122 leaves the D4 composition unresolved. The D5 profiler-package split and D6 fifth argument agree with edges/sdk/api.txt:80 and outbound/profile/spec.md:370. Dedicated profiler argv selects an injected adapter at the tool boundary (PATTERN.md:417). |
| Q7 | FAIL | profiling.md:382 and :493 omit the candidate replay/root protection and upgrades.md:46's 7.3% root gain; benchmarks/spec.md:245 and gate-nocopy.md:87 give the required yardsticks. |
| A6 | PASS | profiling.md:95–114 gives separate edge-callable factories; outbound/profile/api.txt:54–63 gives all ten. |
| B3 | PASS | profiling.md:57–66 uses the domain trait and value types; outbound/profile/fit.rs:11 consumes the additional profile output ports. |
| C1 | FAIL | profiling.md:122 leaves the always-injected store unspecified by caller; benchmarks/spec.md:284–287 fixes those choices. |
| C4 | PASS | profiling.md:151 requires generic or environment-associated instruments, as PATTERN.md:413 requires. |
| C5 | PASS | profiling.md:151 prohibits dynamic dispatch on the measuring seam. |
| C6 | PASS | profiling.md:119–123 and :155 assign concrete adapters to composition roots, consistent with PATTERN.md:417. |
| C7 | PASS | profiling.md:139–144 and :235–237 use the recording fixture; domain/measure/api.txt:103–104 and languages/tests.tsv:379 supply concrete contracts and callers. |
| D5 | FAIL | profiling.md:48 and :486 permit direct imports forbidden by languages/brief.md:55. |
| E1 | PASS | tm-entries.md:927–930 records the completed listing audit; the profiling rules and applicable crates are identified at :840–854. |
| E2 | PASS | tm-entries.md:803 and :856 hold the measure/profile crate and spec entries at their new paths. |
| E3 | PASS | tm-entries.md:817 and :852 list the source paths and CLI scope of the timing rule. |
| E4 | FAIL | profiling.md:470 directs authors to §10 instead of tm-entries.md:775 and :811–817. |
| F1 | FAIL | profiling.md:382 omits the root gain whose measured cause and value are in upgrades.md:46; benchmarks/brief.md:594 requires it. |
| F2 | PASS | profiling.md:153 prohibits a measurement crossing inside cell/row/element/token loops; PATTERN.md:414 requires counts already held. |
| F3 | FAIL | profiling.md:343–344 still marks named allocation/crossing tests as gaps under its own draft-coverage definition at :311; domain/tree/tests.tsv:26 and application/screen/tests.tsv:29 already prescribe them. |
| F4 | FAIL | profiling.md:472 gives an unconditional per-crate G1 bar, omits the total/share rule and :493 drops root; gate-nocopy.md:87 and benchmarks/spec.md:266. |
| G1 | FAIL | profiling.md:507 assigns tables/* and store_factory/open to table; domain/table/brief.md:338 and outbound/store/brief.md:403 assign tables/* and store_factory/worker to store. |
| G2 | FAIL | profiling.md:295 and :445 misclassify a clock and promise identical stderr; benchmarks/spec.md:74–77 defines the channels and replay difference. |
| H2 | PASS | profiling.md:157 and :481 assign independent parts to injected collaborators; application/execute/brief.md:805 names ScreeningPass. |
| I1 | FAIL | profiling.md:483–490 leaves target, feature and inputs unresolved across differing crate work orders. |
| I2 | N/A | profiling.md:23 delegates implementation locations to crates. This page provides no source/destination move table. |
| I3 | FAIL | profiling.md:517 assigns a test to the wrong crate and shortens a benchmark test ID; outbound/profile/tests.tsv:11 and benchmarks/tests.tsv:443. |
| I4 | FAIL | profiling.md:488–495 fails on validate, on build-metric input, and as a literal shell loop. |
| I5 | N/A | REVIEW-CHECKLIST.md:168 tests compilation of listings; this document supplies prose and contract excerpts, not a separately compilable target (profiling.md:50). |
| J1 | PASS | The measuring methods in profiling.md:57–66 agree with domain/measure/api.txt:17–21; the factory signatures at :95–114 agree with outbound/profile/api.txt:54–63. |
| L1 | PASS | profiling.md:160 and :437–438 separate engine point prefixes from language-specific points; languages/spec.md:366. |
| L2 | PASS | profiling.md:415 prohibits rule names in points; no benchmark rule implementation is assigned to an engine. |
| L4 | PASS | profiling.md:301 and :459 place rule measurements and lock operations on the benchmark side; benchmarks/sheet.md:654. |
| N1 | FAIL | profiling.md:264 makes wall1 informational without the replay exception at benchmarks/spec.md:245. |
| N2 | PASS | profiling.md:265 specifies user plus system CPU and judged cpu1/cpu10 for ordinary workloads; gate-outcome.md:83. |
| N3 | FAIL | profiling.md:253 assigns the wrong composition; benchmarks/spec.md:75 and :285 identify the diagnostic record and binary. |
| N4 | FAIL | profiling.md:267 lacks the separate replay start-up rule; benchmarks/spec.md:245 judges only startup_wall there. |
| N5 | PASS | profiling.md:268 lists all four warm/edit cells; edges/sdk/brief.md:559 and gate-outcome.md:83 confirm them for the ordinary workloads. |
| N6 | FAIL | profiling.md:205–207 requires only a number; checks/profiling.py:359 accepts zero despite REVIEW-CHECKLIST.md:239. |
| N7 | FAIL | profiling.md:208 and checks/profiling.py:368 allow absent clock points, including all off_cpu_ns rows. |
| N8 | FAIL | profiling.md:208–209 checks an existing clock row; checks/profiling.py:370 does not require a row per method. |
| N9 | FAIL | profiling.md:272 specifies quantiles, but :208 and checks/profiling.py:374 cannot detect missing points or nonnumeric quantiles. |
| N10 | FAIL | profiling.md:550 puts thread sampling at exit; benchmarks/brief.md:567 requires live-TID samples. checks/profiling.py:317 omits P11. |
| N11 | FAIL | profiling.md:332 skips P12 for profile; outbound/profile/brief.md:439 requires it, while domain/measure/brief.md:347 requires it for the missing measure column. |
| N12 | FAIL | profiling.md:493–495 omits root, masks failures and requires a crate bar irrespective of reference share; gate-nocopy.md:87. |
| N13 | FAIL | profiling.md:277 and :457 provide no verifiable method/call-count breakdown; checks/profiling.py:351 selects a single kind per ID. |
| N14 | FAIL | profiling.md:278 requires I1/D1/LL, but :457 and checks/profiling.py:351 accept a single number; :404 assigns simulated P15 to hardware. |
| N15 | FAIL | profiling.md:279 assigns P16 to simulation; :404 assigns it to the point hardware adapter, whose actual keys are PMU counts (outbound/profile/spec.md:129). |
| N16 | FAIL | profiling.md:280 defines raw counts/derived IPC; checks/profiling.py:357 accepts an unchecked scalar or unsupported regardless of host/result. |
| N17 | PASS | profiling.md:281 gives RSS, unit and information-only status; gate-outcome.md:84. |
| N18 | PASS | profiling.md:282 identifies high-water requested heap, distinct from RSS, and the judged cells; gate-outcome.md:83. |
| N19 | PASS | profiling.md:283 defines live bytes at global high water attributed by asking crate and :405 names the source mapping. |
| N20 | FAIL | profiling.md:97 and :443 omit the one-worker condition for exact attribution; outbound/profile/brief.md:206. Required point evidence can also be absent (:207). |
| N21 | FAIL | profiling.md:209 and :285 allow missing point evidence and do not separate process-wide allocation deltas from exact per-point bytes; outbound/profile/brief.md:206. |
| N22 | FAIL | profiling.md:343 and :409 call already drafted tests gaps and omit the active dhat testing profiler; application/screen/tests.tsv:29. |
| N23 | FAIL | profiling.md:344 marks tree as a gap despite the exact zero-owned-cell test in domain/tree/tests.tsv:26. |
| N24 | PASS | profiling.md:288's dagster ceiling is 58,324,039 bytes; application/execute/brief.md:70 and :871 require it at I9. |
| N25 | FAIL | profiling.md:289 requires minor and major faults, while :457 and checks/profiling.py:351 accept one unqualified scalar. |
| N26 | FAIL | profiling.md:290 requires both voluntary and involuntary switches; :457 provides no encoding for both and checks/profiling.py:351 reads only the first kind. |
| N27 | PASS | profiling.md:291 names cpu-migrations, units and collector; :406 assigns the software event to Counters. |
| N28 | FAIL | profiling.md:292 promises syscalls by kind; :457 and checks/profiling.py:361 enforce only a numeric total for the no-I/O set. |
| N29 | FAIL | profiling.md:293 requires read and write bytes; :457 and checks/profiling.py:351 cannot establish both from the specified scalar. |
| N30 | PASS | profiling.md:294 and :351 name cache, the store cell, store-bytes and store-files; outbound/cache/brief.md:485 and benchmarks/spec.md:273 give the checks and additive floor. |
| N31 | FAIL | profiling.md:295 puts bound_proofs under counts and :252 loses conditional/stream distinctions; outbound/profile/spec.md:346 and benchmarks/spec.md:74–76. |
| N32 | PASS | profiling.md:296 gives the in-process event, target and fields; benchmarks/spec.md:77 and build-139 SDK session/entry.rs:405 confirm them. |
| N33 | FAIL | profiling.md:354 marks programs, screen and SDK inapplicable despite domain/programs/brief.md:475, application/screen/brief.md:482 and edges/sdk/brief.md:587. |
| N34 | FAIL | profiling.md:355 requires point outcomes for tree and benchmarks despite domain/tree/brief.md:502 and benchmarks/brief.md:702; checks/profiling.py:321 ignores outcome keys. |
| N35 | FAIL | profiling.md:407 requires paired N/4N comparisons but :488 gives only a candidate invocation; benchmarks/spec.md:276–278 fixes both arms and the three measures. |
| N36 | FAIL | profiling.md:158 and :483 require a universal public new/fixtures path; domain/relations/brief.md:445 uses Default and edges/cli/brief.md:322 exercises the binary. |
| N37 | PASS | profiling.md:301's three lock counts match benchmarks/sheet.md:654–655 and build-139 operation locks, 1,742/1,745/1,744 respectively; domain/plan/brief.md:535 names the same measures. |
| N38 | FAIL | profiling.md:490 validates P39 on run output alone; benchmarks/verify.py:129 requires build output. |
| N39 | FAIL | profiling.md:490 likewise lacks P40's build output; benchmarks/brief.md:606 requires I18 first. |
| N40 | FAIL | profiling.md:208 asks for any point; checks/profiling.py:368 can accept no clock row for a required library. |
| N41 | FAIL | profiling.md:254 treats the diagnostic image as covering every tool; benchmarks/verify.py:121 excludes allocations from its fixed five. |
| N42 | FAIL | profiling.md:517 requires point tests for point-free crates; domain/relations/brief.md:626 and benchmarks/brief.md:710 say why none exists. |
| N43 | FAIL | profiling.md:208 checks row presence; checks/profiling.py:365 reads no Chrome trace. benchmarks/verify.py:98 checks the trace separately, after finalization. |
| N44 | FAIL | profiling.md:103 specifies the Callgrind transition but :208's acceptance only looks for a tool label; checks/profiling.py:370 cannot distinguish an unbounded trace. |
| N45 | FAIL | profiling.md:105 requires controlled samples but :208 can pass with no perf marker evidence; outbound/profile/spec.md:127 identifies the separate perf output. |
| N46 | FAIL | profiling.md:107 promises live/peak values; checks/profiling.py:321 has no heap key check, and benchmarks/verify.py:121 excludes heap from combined output. |
| N47 | FAIL | profiling.md:280 specifies raw counters/unsupported; checks/profiling.py:321 does not validate hardware row keys or values. |
| N48 | FAIL | profiling.md:253 and :428 contradict the fixed on adapter and split records in benchmarks/spec.md:74–75 and :285. |
| N49 | FAIL | profiling.md:151 requires all measurable constructors while checks/profiling.py:231–235 checks a name pattern and a prose exclusion; :179 omits part of that actual behavior. |
| N50 | FAIL | profiling.md:469 requires every listing to show its point; edges/sdk/brief.md:604 explicitly keeps the SDK point private and unlisted. |
| N51 | PASS | profiling.md:153 and :480 name the excluded loop granularities and require the reason; PATTERN.md:415 agrees. |
| N52 | PASS | profiling.md:157 and :481 require swappable parts through new; domain/operators/brief.md:743 and application/execute/brief.md:805 identify them. |
| N53 | FAIL | profiling.md:155 places selection at the edge correctly, but :253 specifies the wrong kit for the metered edge; benchmarks/spec.md:293–301 fixes the composition. |
| N54 | FAIL | profiling.md:472 gives an incomplete G5 symbol pattern; gate-nocopy.md:91 includes the clock and combined adapter names. The isolated Off equality probe is correctly identified at profiling.md:542. |
| N55 | PASS | profiling.md:188–190 and :485 require the two-workload per-step Off check; domain/operators/brief.md:530 and PATTERN.md:415 agree. |
| N56 | FAIL | profiling.md:176–178 and :487 prescribe commands inline; templates/brief.md:103 and checks/profiling.py:157–184 support check IDs and separate Passes when cells. The provided commands also fail findings 1 and 6. |
| N57 | FAIL | profiling.md:486 contradicts its language re-export rule at :194 and languages/brief.md:55. |
| N58 | FAIL | profiling.md:200–202 correctly excludes the withdrawn ledger but :215 specifies the wrong diagnostic for its LintRound plant; checks/profiling.py:445–449 checks N58. |
| N59 | FAIL | profiling.md:320, :457 and :490 omit one coverage column, accept wrong measure evidence and validate unjoined outputs. checks/profiling.py:349 hard-codes measure without per-cell applicability. |

## scope-build.md

Verdict: **FAIL**, 23 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.42`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | scope-build.md:83,177,353 versus benchmarks/api.txt:1, coverage.tsv:13718–13726 and outbound/profile/tests.tsv:17. |
| Q2 | FAIL | scope-build.md:62,111,117,123,129 versus BUILD.md:209–216 and the listings in findings 2, 6 and 7. |
| Q3 | FAIL | scope-build.md:1,307–311 omits the current review receipts, asset prerequisites and gate repair; SPEC-REVIEW.md:43–50, tm-entries.md:883–897, benchmarks/brief.md:52–58. |
| Q4 | FAIL | scope-build.md:249,310 lacks executable inputs; checks/listing-diff.py:2–9 and outbound/profile/tests.tsv:17 specify them. |
| Q5 | FAIL | scope-build.md:162–164,310 schedules worker and gate operations ahead of the inputs at application/execute/spec.md:595 and benchmarks/brief.md:52–58. |
| Q6 | FAIL | scope-build.md:62,271,308 versus owner D4–D6, benchmarks/brief.md:58–60,417 and gate-nocopy.md:92. |
| Q7 | FAIL | scope-build.md:164,311 omits upgrades.md:27–48,548–553 and the measured Root retention at gate-outcome.md:305–306. |
| A4 | FAIL | scope-build.md:89,111,117 omits bounds, associated types and input types implementers require; domain/measure/api.txt:17, application/execute/api.txt:98–105, application/project/api.txt:50–52. |
| A5 | PASS | scope-build.md:83–85 distinguishes removed surface and private retained items; checks/stub-workspace.py:21–25,224–225. |
| A7 | FAIL | scope-build.md:85,129,310 quotes the wrong cache bound and gives no usable listing comparison command; edges/sdk/api.txt:79–80 and BUILD.md:412. |
| B3 | PASS | scope-build.md:88–95 identifies the shared contracts once; the frozen type check found no duplicate definitions (checks/check-types.py:20–55). |
| C1 | FAIL | scope-build.md:154–157 cannot compose the proposed worker pool as printed; edges/sdk/api.txt:84 and outbound/scheduler/api.txt:74. |
| D1 | FAIL | scope-build.md:285–286 declares enforcement on copy; outbound/profile/brief.md:497 requires three spec changes for the profile layout. |
| D2 | PASS | scope-build.md:75–76 points to the sheet file lists and move destinations; checks/check-files.py:2–6 passed. |
| D5 | PASS | scope-build.md:35–36 directs readers to the import graph; checks/check-graph.py:9–19,27–48 passed for all 23 product groups. |
| E1 | PASS | tm-entries.md:927–930,943–966 records no open section 5.15 violation; the separate steward prerequisites are at :883–897. |
| E2 | FAIL | scope-build.md:202–203 promises every branch its entries but omits the root manifest for the benchmark entries; tm-entries.md:274–284. |
| E3 | PASS | scope-build.md:199–203 names the versioned shared and language assets; tm-entries.md:317–329 identifies the replacements for old paths. |
| E4 | FAIL | scope-build.md:285–286 overstates the planted and applicable rule set; tm-assets/proof/plants.txt:2–32 and tm-entries.md:883–897. |
| F1 | FAIL | scope-build.md:293 narrows review to the crate moves; upgrades.md:37–39,54–60 supplies additional rows, listing changes and the affected crates. |
| F4 | FAIL | scope-build.md:311 delegates regression bars but omits the positive upgrade outcome and Root instruction bar in upgrades.md:46,548–553. |
| G1 | FAIL | scope-build.md:83,310 omits the benchmark listing and asks the old-layout script to measure the new layout; benchmarks/api.txt:1 and benchmarks/brief.md:52–57. |
| G2 | FAIL | scope-build.md:271–275 conflicts with the metered-image and reader contracts at benchmarks/brief.md:417,471–472. |
| I1 | FAIL | scope-build.md:330–331 says none open while a steward must still release three template changes (tm-entries.md:883–897). The static work-order form passed. |
| I2 | FAIL | scope-build.md:177,293 uses the wrong inventory and omits approved extra rows; coverage.tsv:13718–13726 and upgrades.md:37–39. |
| I3 | FAIL | scope-build.md:251,256,262,275 assigns tests to absent rows, other tests or the wrong executable; outbound/profile/tests.tsv:17, edges/sdk/tests.tsv:69–71, benchmarks/tests.tsv:405,443. |
| I4 | FAIL | scope-build.md:308–310 lacks exact test identities, runnable listing arguments and complete gate inputs; BUILD.md:412,435 and benchmarks/brief.md:52–58. |
| I5 | FAIL | scope-build.md:350 presents dependency-library checking as contract-wide evidence; checks/stub-workspace.py:38,1025–1036 and benchmarks/brief.md:733 require additional targets. Current compile result unverified. |
| J3 | FAIL | scope-build.md:92,111–131 diverges from outbound/store/api.txt:88,103, application/execute/api.txt:98–105 and edges/sdk/api.txt:79–91. |
| K2 | FAIL | scope-build.md:162–164 puts binding after spread; dataflow.md:644,656 places it in owner preparation. |
| K3 | N/A | scope-build.md:350 reports a historical composition compile. Independent build execution was prohibited; the separate defect in its scope of proof is under I5. |
| K4 | FAIL | scope-build.md:350 omits the individual fit targets; checks/stub-workspace.py:43–51,1035 and benchmarks/brief.md:733. |
| L3 | FAIL | scope-build.md:165–169 skips the language-owned named-relation path required by application/execute/spec.md:819,908 and D2. |
| L4 | PASS | scope-build.md:56–69 puts benchmark images and tools outside the engine crates; BUILD.md:233 identifies the relocated linter packages, upgrades.md:60 assigns I001 to benchmarks. |
| N3 | FAIL | scope-build.md:271–274 selects by environment and reads timed phases from either record; benchmarks/brief.md:417,471–472. |
| N12 | FAIL | scope-build.md:311 omits preservation of the actual Root instruction gain alongside G1; upgrades.md:46, gate-outcome.md:305–306. |
| N31 | FAIL | scope-build.md:274 cannot distinguish live placeholders from measured phase values; benchmarks/tests.tsv:405,443. |
| N42 | FAIL | scope-build.md:262 points to a scheduler test; edges/sdk/tests.tsv:70 is the recording-instruments test. |
| N48 | FAIL | scope-build.md:271–275 uses the retired selector; benchmarks/brief.md:417,471–472 gives the current fixed kit and readers, superseding the selector still printed at REVIEW-CHECKLIST.md:281. |
| N49 | FAIL | scope-build.md:89 omits the owned-lifetime bound from the injected trait; domain/measure/api.txt:17. |
| N53 | FAIL | scope-build.md:62,140 puts real tools in the product package; BUILD.md:211–216 and gate-nocopy.md:92 prohibit this dependency. |
| N54 | FAIL | scope-build.md:301,311 reduces G6 to a linked-code check; gate-nocopy.md:92 also checks package targets, sources, dependencies and feature surface. |
| N56 | FAIL | scope-build.md:296–301,310 cannot run all per-layer checks on the stated schedule; domain/operators/brief.md:608,816–821 and BUILD.md:209–216. |

## checks/

Verdict: **FAIL**, 32 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.43`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | checks/crate-map-from-moves.tsv:2 — Map digest and generated catalog fields disagree with sources. (finding 1). |
| Q2 | FAIL | checks/dataflow_paths.py:119 — Path b and ScanInputs disagree with the public contracts. (finding 30). |
| Q3 | FAIL | checks/tests-coverage.py:41 — Two active work orders and metered point evidence escape review. (finding 2). |
| Q4 | FAIL | checks/stub-workspace.py:37 — The published stub invocation is not executable as written; the work-order self-test also fails. (finding 21). |
| Q5 | FAIL | checks/profiling.py:317 — Build-only evidence is consumed before it exists; scan steps appear after worker closure. (finding 9). |
| Q6 | FAIL | checks/stub-workspace.py:1054 — Emitted lint suppressions, feature exemptions and language import rules violate the owner rules. (finding 16). |
| Q7 | FAIL | checks/dataflow_paths.py:201 — The ordered cost-bearing bind/prepare sequence conflicts with upgrades.md:311 and gate-outcome.md:620. The numerical +0.2% and 7.3% reference bars themselves agree. (finding 8). |
| A1 | FAIL | checks/dataflow.py:68 — The listing readers recognize section names but no check establishes that every listing has each required section once and in order. (finding 25). |
| A2 | N/A | REVIEW-CHECKLIST.md:75 assigns this to Read + Tastemaker `use-case-methods`. |
| A3 | N/A | REVIEW-CHECKLIST.md:76 assigns this to Read. |
| A4 | FAIL | checks/stub-workspace.py:348 — The generator invents rows and columns even for the relations it purports to cover. (finding 4). |
| A5 | FAIL | checks/listing-diff.py:17 — A broken consumer-visible API can compare equal when a re-export disappears, a bound changes, or a different module supplies the same short type name. (finding 5). |
| A6 | N/A | REVIEW-CHECKLIST.md:79 assigns this to Tastemaker `factory-calls`. |
| A7 | FAIL | checks/stub-workspace.py:348 — The generator invents rows and columns even for the relations it purports to cover. (finding 4). |
| B1 | FAIL | checks/check-plain.py:190 — A public re-export of Option bypasses the no-public-Option rule. (finding 31). |
| B2 | FAIL | checks/check-plain.py:179 — The bare-type check discards the contents of a public tuple field containing a collection or array and exempts a particular constructor by name. (finding 15). |
| B3 | FAIL | checks/listing-diff.py:17 — A broken consumer-visible API can compare equal when a re-export disappears, a bound changes, or a different module supplies the same short type name. (finding 5). |
| B4 | FAIL | checks/stub-workspace.py:348 — The generator invents rows and columns even for the relations it purports to cover. (finding 4). |
| B5 | N/A | REVIEW-CHECKLIST.md:92 assigns this to Read. |
| C1 | N/A | REVIEW-CHECKLIST.md:100 assigns this to Read. |
| C2 | FAIL | checks/check-di.py:141 — A receiver-less use-case operation can return a worker store, or accept a store factory, without a diagnostic. (finding 18). |
| C3 | N/A | REVIEW-CHECKLIST.md:102 assigns this to Read. |
| C4 | N/A | REVIEW-CHECKLIST.md:103 assigns this to Read. |
| C5 | N/A | REVIEW-CHECKLIST.md:104 assigns this to Tastemaker `static-domain-interfaces`. |
| C6 | N/A | REVIEW-CHECKLIST.md:105 assigns this to Tastemaker `factory-calls`. |
| C7 | N/A | REVIEW-CHECKLIST.md:106 assigns this to Read: tests.tsv names it. |
| D1 | N/A | REVIEW-CHECKLIST.md:114 assigns this to Read + tm-entries.md. |
| D2 | FAIL | checks/check-files.py:314 — Wildcard destinations bypass the primitive-file check entirely. (finding 19). |
| D3 | N/A | REVIEW-CHECKLIST.md:116 assigns this to Read. |
| D4 | N/A | REVIEW-CHECKLIST.md:117 assigns this to Tastemaker. |
| D5 | FAIL | checks/check-graph.py:11 — The import checker permits languages to depend directly on every domain or outbound crate and never compares the work order. (finding 13). |
| E1 | N/A | REVIEW-CHECKLIST.md:124 assigns this to Read. See tm-entries.md:930. |
| E2 | N/A | REVIEW-CHECKLIST.md:125 assigns this to Read. See tm-entries.md:993. |
| E3 | N/A | REVIEW-CHECKLIST.md:126 assigns this to Read. See tm-entries.md:703. |
| E4 | N/A | REVIEW-CHECKLIST.md:127 assigns this to Read. See tm-entries.md:493. |
| F1 | N/A | REVIEW-CHECKLIST.md:135 assigns this to Read. |
| F2 | FAIL | checks/dataflow.py:494 — The owned-cell check recognizes only Vec or Box with a CellWord element at the start of its regex and misses other owning containers. (finding 26). |
| F3 | N/A | REVIEW-CHECKLIST.md:137 assigns this to Read: tests.tsv. |
| F4 | FAIL | checks/crate-map-from-moves.tsv:2 — The frozen map predates the work orders it must price. (finding 1). |
| G1 | FAIL | checks/dataflow_paths.py:195 — Path b tells the builder the bench calls the three-argument constructor while its own probe uses the five-argument instrumented constructor and report. (finding 6). |
| G2 | N/A | REVIEW-CHECKLIST.md:147 assigns this to Read. See benchmarks/verify.py:94. |
| H1 | N/A | REVIEW-CHECKLIST.md:155 assigns this to Read. |
| H2 | N/A | REVIEW-CHECKLIST.md:156 assigns this to Read. |
| I1 | FAIL | checks/check-workorders.py:119 — The shipped self-test fails because it loads today's table-form brief as the legacy fixture. (finding 28). |
| I2 | FAIL | checks/coverage.py:140 — Restated moves with a cited source range do not validate the range or the asserted owning move. (finding 20). |
| I3 | FAIL | checks/tests-coverage.py:41 — Test and promise accounting skips two active contracts and cannot signal a failing inventory by exit status. (finding 2). |
| I4 | FAIL | checks/profiling.py:317 — The documented per-crate command requires build-only measures from a run-only output directory. (finding 9). |
| I5 | FAIL | checks/stub-workspace.py:348 — The generator invents rows and columns even for the relations it purports to cover. (finding 4). |
| J1 | FAIL | checks/check-quotes.py:33 — A quotation can change the latter half of the cited signature and still pass. (finding 14). |
| J2 | PASS | checks/check-ledger.py:29 checks both fate and sheet; 305 identities reconciled. |
| J3 | N/A | REVIEW-CHECKLIST.md:176 assigns this to Read. |
| K1 | FAIL | checks/dataflow_paths.py:195 — Path b tells the builder the bench calls the three-argument constructor while its own probe uses the five-argument instrumented constructor and report. (finding 6). |
| K2 | FAIL | checks/dataflow_paths.py:195 — Path b tells the builder the bench calls the three-argument constructor while its own probe uses the five-argument instrumented constructor and report. (finding 6). |
| K3 | FAIL | checks/dataflow_paths.py:195 — Path b tells the builder the bench calls the three-argument constructor while its own probe uses the five-argument instrumented constructor and report. (finding 6). |
| K4 | FAIL | checks/stub-workspace.py:1054 — The warning-clean proof adds a lint suppression to every fit file after refusing the same suppression in its input. (finding 16). |
| L1 | FAIL | checks/leaks.py:238 — The checker excludes every language crate even for the benchmark-rule and pack-access rules, and excuses whole lines by pattern. (finding 17). |
| L2 | FAIL | checks/leaks.py:238 — The checker excludes every language crate even for the benchmark-rule and pack-access rules, and excuses whole lines by pattern. (finding 17). |
| L3 | FAIL | checks/leaks.py:238 — The checker excludes every language crate even for the benchmark-rule and pack-access rules, and excuses whole lines by pattern. (finding 17). |
| L4 | FAIL | checks/leaks.py:238 — The checker excludes every language crate even for the benchmark-rule and pack-access rules, and excuses whole lines by pattern. (finding 17). |
| M1 | N/A | REVIEW-CHECKLIST.md:206 assigns this to Read. |
| M2 | N/A | REVIEW-CHECKLIST.md:207 assigns this to Read. |
| M3 | N/A | REVIEW-CHECKLIST.md:208 assigns this to Read. |
| M4 | N/A | REVIEW-CHECKLIST.md:209 assigns this to Read. |
| M5 | N/A | REVIEW-CHECKLIST.md:210 assigns this to Read. |
| N1 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N2 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N3 | N/A | REVIEW-CHECKLIST.md:236 assigns this to Read: brief OWNS line against `CHECK_SESSION` of a measuring image. See benchmarks/verify.py:94. |
| N4 | N/A | REVIEW-CHECKLIST.md:237 assigns this to Script: `gate-compare.py`. See BUILD.md:102. |
| N5 | N/A | REVIEW-CHECKLIST.md:238 assigns this to Script: `gate-compare.py`. See BUILD.md:102. |
| N6 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N7 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N8 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N9 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N10 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N11 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N12 | FAIL | checks/crate-map-from-moves.tsv:2 — The frozen map predates the work orders it must price. (finding 1). |
| N13 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N14 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N15 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N16 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N17 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N18 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N19 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N20 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N21 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N22 | N/A | REVIEW-CHECKLIST.md:255 assigns this to Read: tests.tsv. |
| N23 | N/A | REVIEW-CHECKLIST.md:256 assigns this to Read: tests.tsv. |
| N24 | N/A | REVIEW-CHECKLIST.md:257 assigns this to Read: brief. |
| N25 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N26 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N27 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N28 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N29 | FAIL | checks/profiling.py:351 — A fabricated measure name and a generic numeric value satisfy distinctly named measurements, and scheduler utilisation is never visited. (finding 11). |
| N30 | N/A | REVIEW-CHECKLIST.md:263 assigns this to Script: `gate-compare.py`. See BUILD.md:102. |
| N31 | N/A | REVIEW-CHECKLIST.md:264 assigns this to Read + process-contract smoke test. |
| N32 | N/A | REVIEW-CHECKLIST.md:265 assigns this to Read. |
| N33 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N34 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N35 | FAIL | checks/profiling.py:210 — Static profiling accepts the presence of labels without checking the named bench, point and constructor obligations. (finding 12). |
| N36 | FAIL | checks/profiling.py:210 — Static profiling accepts the presence of labels without checking the named bench, point and constructor obligations. (finding 12). |
| N37 | N/A | REVIEW-CHECKLIST.md:270 assigns this to Read: benchmarks sheet. |
| N38 | FAIL | checks/profiling.py:317 — The documented per-crate command requires build-only measures from a run-only output directory. (finding 9). |
| N39 | FAIL | checks/profiling.py:317 — The documented per-crate command requires build-only measures from a run-only output directory. (finding 9). |
| N40 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N41 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N42 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N43 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N44 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N45 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N46 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N47 | FAIL | checks/profiling.py:368 — A metered file with zero rows for the requested crate passes the meter check, and one point's tool can cover another's missing tool. (finding 10). |
| N48 | N/A | REVIEW-CHECKLIST.md:281 assigns this to Read + Script: `gate-compare.py` (the phase keys, from the measuring images only). See benchmarks/verify.py:94. |
| N49 | FAIL | checks/profiling.py:210 — Static profiling accepts the presence of labels without checking the named bench, point and constructor obligations. (finding 12). |
| N50 | FAIL | checks/profiling.py:210 — Static profiling accepts the presence of labels without checking the named bench, point and constructor obligations. (finding 12). |
| N51 | FAIL | checks/profiling.py:210 — Static profiling accepts the presence of labels without checking the named bench, point and constructor obligations. (finding 12). |
| N52 | N/A | REVIEW-CHECKLIST.md:285 assigns this to Read: `spec.md` section 9 against the listing. |
| N53 | FAIL | checks/profiling.py:202 — The static real-tool check skips product-edge compositions and accepts a measuring crate unrelated to Instruments as proof of injection. (finding 32). |
| N54 | FAIL | checks/crate-map-from-moves.tsv:2 — The frozen map predates the work orders it must price. (finding 1). |
| N55 | PASS | checks/profiling.py:223 associates each per-step point with a named landing bar; frozen static run clean. |
| N56 | FAIL | checks/profiling.py:317 — The documented per-crate command requires build-only measures from a run-only output directory. (finding 9). |
| N57 | FAIL | checks/check-graph.py:11 — The import checker permits languages to depend directly on every domain or outbound crate and never compares the work order. (finding 13). |
| N58 | PASS | checks/profiling.py:268 tests public listing lines for the withdrawn designs; frozen static run clean. |
| N59 | FAIL | checks/profiling.py:317 — The documented per-crate command requires build-only measures from a run-only output directory. (finding 9). |

## DECISIONS.md

Verdict: **FAIL**, 22 blocking findings; bead `ryo-fmx3.1.13.23.4.178.28.44`.

| ID | Result | Evidence |
|---|---|---|
| Q1 | FAIL | DECISIONS.md:407 claims a pass while gate-outcome.md:626 withholds it. |
| Q2 | FAIL | DECISIONS.md:103 retains worker binding. upgrades.md:313 assigns binding to the owner. |
| Q3 | FAIL | DECISIONS.md:42 omits the sheet edit required by DECISIONS.md:27. |
| Q4 | FAIL | START.md:37–40 does not set the state or supply the sheet row needed for its expected result. |
| Q5 | FAIL | START.md:5 orders tree before its measure dependency, as domain/tree/sheet.md:525 shows. |
| Q6 | FAIL | START.md:76 puts a real tool in default images despite gate-nocopy.md:91. |
| Q7 | FAIL | DECISIONS.md:461 replaces the root workload underlying the 7.3% comparison in upgrades.md:46. |
| A1 | FAIL | START.md:6–7 treats factories as a third kind of contract. REVIEW-CHECKLIST.md:74 explicitly labels factories “not a contract”. |
| A2 | FAIL | START.md:7 omits public reachable types, and DECISIONS.md:410 omits the instrumented entry specified at REVIEW-CHECKLIST.md:75. |
| A7 | PASS | START.md:21 identifies api.txt as the expected public listing. REVIEW-CHECKLIST.md:80 defines the comparison. |
| B3 | FAIL | START.md:68 assigns a second owner to path-glob selection, contrary to inbound/lint/api.txt:231. |
| C1 | PASS | DECISIONS.md:241 and application/execute/api.txt:269 agree on injecting catalog, terms and instruments through the scan constructor. |
| D5 | FAIL | START.md:5 misrepresents the declared import graph. application/screen/sheet.md:760 requires language and measure. |
| E1 | FAIL | tm-entries.md:954 labels V42 kept under decision 10.7. DECISIONS.md:220 concerns counters. |
| E2 | PASS | START.md:79 retires 19. tm-entries.md:229 removes its alias, spec placement and allowlist. |
| E3 | PASS | DECISIONS.md:430 agrees with the CLI entry and version change at tm-entries.md:253 and :323. |
| E4 | PASS | START.md:91 directs authors to the rule drafts. tm-entries.md:575–580 lists scenarios for all four named in REVIEW-CHECKLIST.md:127. |
| F2 | FAIL | DECISIONS.md:55 permits a second postings-sharing scheme. outbound/store/spec.md:542 fixes locality and lifetime. |
| F4 | FAIL | START.md:24 gives an absolute match-or-beat claim. gate-nocopy.md:87 and upgrades.md:548–553 define distinct thresholds and upgrade obligations. |
| G1 | FAIL | DECISIONS.md:461 would use replay as root, while gate-outcome.md:305 credits a real-check result. |
| G2 | FAIL | START.md:76 and DECISIONS.md:464 give conflicting instructions for the default clock fields. |
| H1 | FAIL | START.md:68 includes a responsibility expressly moved out of corpus at outbound/corpus/api.txt:164–171. |
| I1 | FAIL | DECISIONS.md:55 offers two postings implementations, even though the store work has one specified outcome. |
| I4 | FAIL | START.md:36–40 advertises an underspecified regeneration example. DECISIONS.md:41–42 omits a mandatory input. |
| I5 | FAIL | START.md:93 attributes compilation to the generator. BUILD.md:176–183 identifies the separate type-check. |
| J1 | FAIL | DECISIONS.md:218 gives an incomplete Rust enum variant. application/execute/api.txt:146 requires two additional fields. |
| J3 | FAIL | START.md:68 and :76 disagree with their contracts about ownership and composition. |
| L1 | PASS | DECISIONS.md:108 and :447 place the two language-specific declarations in the respective language packages. mechanisms.md:189 records the move. |
| L2 | PASS | DECISIONS.md:470 assigns I001 to benchmarks. upgrades.md:513–516 requires general relations and forbids engine changes for the rule. |
| L3 | PASS | DECISIONS.md:276 assigns named schemas to the language and reads survivors through the named path. domain/relations/spec.md:773 records the resulting catalog counts. |
| L4 | PASS | DECISIONS.md:470 assigns the rewrite to the pack and upgrades.md:520 gives its language benchmark destination. |
| N3 | FAIL | DECISIONS.md:464 requires zero legacy phase times in ordinary images. START.md:76 directs otherwise. |
| N5 | PASS | DECISIONS.md:326 gives the Django warm and one-edit baselines and same-window comparison from gate-outcome.md:322–323. |
| N12 | FAIL | DECISIONS.md:407 credits a table pass while its paired per-crate instruction measurement is outstanding at gate-outcome.md:715. |
| N24 | PASS | DECISIONS.md:218 specifies 58,324,039 retained bytes. domain/table/brief.md:69 independently gives the row-18 peak and byte limits. |
| N31 | PASS | DECISIONS.md:464 and :480 distinguish the independent live report from the measured clocks record, as profiling.md:253 specifies. |
| N32 | PASS | DECISIONS.md:467 assigns the node-counters event to the harness report adapter exposed at edges/sdk/api.txt:94. |
| N48 | FAIL | START.md:76 contradicts the zero-clock product composition in REVIEW-CHECKLIST.md:281. |
| N49 | FAIL | START.md:76 says every service gets the kit through new. DECISIONS.md:476 and REVIEW-CHECKLIST.md:282 specify measured crossings and exceptions for per-element work. |
| N53 | FAIL | START.md:76 puts run counters in ordinary images. REVIEW-CHECKLIST.md:286 limits composition of the real adapters to measuring callers. |
| N54 | FAIL | START.md:76 would breach the G5 zero-symbol rule at gate-nocopy.md:91. |
| N57 | FAIL | START.md:5 places consumers before measure despite domain/tree/sheet.md:525 and benchmarks/sheet.md:681. |

