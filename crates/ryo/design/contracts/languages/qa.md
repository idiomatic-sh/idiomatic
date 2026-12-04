# QA: languages

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 19 blocking findings. Full review with every finding:
`build/codex/review3/languages.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.19`.

Counts: 65 PASS, 39 FAIL, 12 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (14): A4, C4, D3, G1, I3, I4, K1, K4, N23, N36, N50, N52, N54, N56
- Failing lines checked at the build (25): C5, F2, F4, N6, N7, N8, N9, N11, N13, N16, N20, N21, N33, N34, N38, N39,
  N40, N41, N42, N43, N44, N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | languages/api.txt:34, :37, :40, :171 delimit exactly the three sections and withdrawals. |
| A2 | PASS | at build | languages/api.txt:19, :34 and :41; the nine implement shared use cases, publish linking and its reachable settings, with test-only exports used by external targets (:68–138). |
| A3 | PASS | before build | languages/spec.md:67–75; shared contracts live in outbound/language; private parser/manifest/codec ports stay with their consumer. |
| A4 | FAIL | before build | languages/moves.tsv:379 and :86; the prescribed settings producer and real adapter suites cannot compile as directed (1, 17). The recorded stub compile does not instantiate those bodies. |
| A5 | PASS | before build | languages/api.txt:171, :198–222 give replacements, private constructors/helpers and reasons; frozen stubs enforce the listed visibility. |
| A6 | PASS | at build | languages/api.txt:41–67; one link factory for each provider with the explicit Python configured variant. Fixture wiring behind fixtures has separate callers (spec.md:335). |
| A7 | PASS | before build | languages/brief.md:676–680 directs the built API diff for each library including fixtures; actual output is a build gate. |
| B1 | PASS | before build | languages/api.txt:41–138; recorded check-plain clean. Inheritance is a named enum in outbound/language/api.txt:824. |
| B2 | PASS | before build | languages/api.txt:130–138; private grown storage and named bytes/counts/keys on fixture calls; recorded check-plain clean. |
| B3 | PASS | before build | languages/api.txt:5–16 reuse vocabulary across crates; recorded check-types clean. |
| B4 | PASS | before build | languages/api.txt:54–64, :124–137; variants and public struct fields are specified; opaque representation of settings is explained in languages/spec.md:178. Recorded stub compile clean. |
| B5 | PASS | before build | languages/api.txt:134–138 names catalog key metadata in a fixture; product signatures expose no physical row, column buffer or slot arrangement. |
| C1 | PASS | before build | languages/spec.md:329–335, languages/brief.md:650; compose syntax, notes, project collaborators and kit once. The retained factory can still create manifest readers for one request. |
| C2 | PASS | before build | languages/api.txt:41–67 and re-run of checks/check-di.py; no store travels through a language method. |
| C3 | PASS | before build | outbound/language/api.txt:56, :60, :75; per-file request/writer/scratch/visitor and short-lived symbol/row arguments. languages/api.txt:138 takes the file and its caller's scratch. |
| C4 | FAIL | before build | languages/spec.md:333 and languages/moves.tsv:81; over three collaborators and no environment trait (3). Rust's larger composition at spec.md:334 should receive the same treatment. |
| C5 | FAIL | at build | languages/moves.tsv:706–707 preserve an erased Rust output on a per-element path (2). |
| C6 | PASS | at build | languages/brief.md:18–25 locates concrete parser selection at the provider composition root used by external edges; outbound/language/spec.md:716 assigns the stateless author helpers to language callers. No provider factory chosen by another engine service. |
| C7 | PASS | before build | languages/brief.md:208–211; local syntax fakes and adapter contract suites, e.g. languages/moves.tsv:1254. Project suite's call defect assessed at I3. |
| D1 | PASS | before build | PATTERN.md:269 and tm-entries.md:321; Ryo language 0.5.0 for the nine with walk/project, not the application namespace. |
| D2 | PASS | before build | languages/sheet.md:422–438, languages/moves.tsv:707–710; checks/check-files.py printed no languages diagnostic. |
| D3 | FAIL | before build | languages/sheet.md:427 describes service files only for domain behaviors; verified standard-library membership counterexample (11). |
| D4 | PASS | at build | languages/brief.md:202–204, :268–270, :795; 400-line cap, explicit split order and Tastemaker gate. Length of the restated Rust B133 suite remains a built-file check. |
| D5 | PASS | before build | languages/brief.md:447, languages/api.txt:12 and languages/sheet.md:730; recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md:964 marks V89–V92 FIXED. |
| E2 | PASS | before build | tm-entries.md:724 and following language entries; languages/brief.md:510 gives the new language spec and glob. |
| E3 | PASS | before build | tm-entries.md:321, :650 move the hard-coded contracts, package dependency rule and globs to their new homes. |
| E4 | PASS | before build | tm-entries.md:817, :851 and languages/brief.md:512–516 name the applicable local and shared rule drafts, intentions and globs. |
| F1 | PASS | before build | languages/spec.md:286–295 assigns 3, 4, 5, 12, 24, 31, 33, 39, 44, 45, 56 to whole/demanded fills, metadata, tree writer, words, rule packs and exact coverage. 45 is a pack move with no new API; 56 also has the named declarations at :382. |
| F2 | FAIL | at build | languages/moves.tsv:706–707 retain a hot erased parser output (2); row sinks otherwise borrow/pool whole columns, domain/table/api.txt:129–132. |
| F3 | PASS | before build | languages/tests.tsv:95–96 and analogous rows for all nine name allocation and crossing tests. Their missing copy assertion is assessed separately at N23. |
| F4 | FAIL | at build | languages/brief.md:90–94, :104 and :114–125 specify NF, G1 and cells; :455 omits the assigned improvement figure (20). |
| G1 | FAIL | before build | languages/moves.tsv:550 and languages/fit.rs:375–381 omit the kit's tree projection on the restored embedded workload (18). The manifest half now has project_rows. |
| G2 | PASS | before build | languages/sheet.md:724–726: no legacy product stderr key or tracing event originates in these providers. New metered events assessed under N. |
| H1 | PASS | before build | languages/sheet.md:13; each crate owns the facts of one language. |
| H2 | PASS | before build | languages/sheet.md:693–705 and levers.md:266–268 locate parser, filler and language-specific changes inside their language; shared catalog vocabulary and translation have explicitly different owners. |
| I1 | PASS | before build | languages/brief.md:654–665, :701–717; recorded check-workorders clean. Open follow-ups at languages/spec.md:394–396 do not defer a required mechanism. |
| I2 | PASS | before build | languages/moves.tsv:3–1277; recorded coverage clean; independent revision/tree and range check above. Missing implementation recipe in finding 4 is a FIT defect. |
| I3 | FAIL | before build | languages/tests.tsv:94 and languages/moves.tsv:86 cannot execute the prescribed project contract call (17). Carried/restated/replaced test families otherwise accounted for at languages/brief.md:248–256 and :351–367; recorded tests-coverage clean. |
| I4 | FAIL | before build | languages/brief.md:499, :748 and :771; shell placeholders, partial symbol pattern and incompatible profile inputs (6, 12, 19). |
| I5 | PASS | before build | languages/brief.md:567; supplied frozen result 32 packages, all targets/features, zero warnings/errors for the listings together. |
| J1 | PASS | before build | languages/sheet.md:279–284; recorded check-quotes clean; recognition source verified at the quoted lines. |
| J2 | PASS | before build | languages/sheet.md:289–292; recorded check-ledger clean; author service and private port fates in FIT. |
| J3 | PASS | before build | languages/brief.md:18–26 and languages/spec.md:83–105 match the listing's product surface, Python variant and private implementations; incidental header discrepancy in note 14. |
| K1 | FAIL | before build | dataflow.dot:519, :668–689 disagree with actual private implementations and dependencies (5). |
| K2 | PASS | before build | languages/brief.md:572; recorded dataflow static check clean. Incorrect graph contents are identified independently at K1. |
| K3 | PASS | before build | languages/brief.md:573; frozen full-workspace result includes the composition probe under -D warnings. |
| K4 | FAIL | before build | languages/fit.rs:365–367, :457; recorded compile passed, but compile-provable producer/consumer cases and pinned source annotations are missing (1, 2, 17, 21). |
| L1 | N/A | at build | languages/api.txt:1; the providers are inside the expressly allowed languages namespace. Recorded cross-tree leak scan clean. |
| L2 | PASS | before build | languages/moves.tsv:395, languages/sheet.md:720; Ruff benchmark material is in the benchmark subtree, with no rule concepts in product code. Recorded leaks clean. |
| L3 | PASS | before build | languages/sheet.md:269 and languages/moves.tsv:291, :671; names and schemas belong to the declaring walk; generic catalog supplies shared vocabulary. Recorded leaks clean. |
| L4 | PASS | before build | languages/brief.md:153–155 and languages/moves.tsv:395; rule packs live under benchmark paths; recorded leaks/graph clean. |
| M1 | PASS | before build | languages/spec.md:43, outbound/language/api.txt:50, :64, :151; additional named declarations fit existing signatures. |
| M2 | PASS | before build | languages/spec.md:29, outbound/language/api.txt:59–60; fills may use retained semantic indexes or another library without changing the contract. |
| M3 | PASS | before build | outbound/language/api.txt:71–79, :281, :286; project request and derived state supply repository-wide rows and refusals. |
| M4 | PASS | before build | outbound/language/api.txt:72–79; a project pass can precede file work. languages/spec.md:324 keeps file/project row production distinct. |
| M5 | PASS | before build | languages/spec.md:199–200, :295, :324; positive facts, heterogeneous absence reasons, manifest refusals and scalar render reason survive in the data model. Runtime parity remains gated. |
| N1 | PASS | at build | languages/brief.md:583. wall time P1. outputs `P1-wall`; ten-worker wall cells. |
| N2 | PASS | at build | languages/brief.md:584. CPU time P2. outputs `P2-cpu`; CPU cells. |
| N3 | N/A | before build | languages/brief.md:585. phase clocks P3. n/a: produces no phase clock. |
| N4 | N/A | at build | languages/brief.md:586. start-up P4. n/a: start-up is sdk, cli, images. |
| N5 | N/A | at build | languages/brief.md:587. warm and one edit P5. n/a: owns none. |
| N6 | FAIL | at build | languages/brief.md:588; finding 22: numeric zero passes the verifier. |
| N7 | FAIL | at build | languages/brief.md:589; finding 7: off-CPU fields can be absent. |
| N8 | FAIL | at build | languages/brief.md:590; finding 7: a clock row per point is not required by I13. |
| N9 | FAIL | at build | languages/brief.md:591; finding 7: absent point histograms are skipped. |
| N10 | N/A | at build | languages/brief.md:592. thread utilisation P11. n/a: runs no workers of its own. |
| N11 | FAIL | at build | languages/brief.md:593; finding 6: I13 only reads bench output; P12 requires the zero-file profile. |
| N12 | PASS | before build | languages/brief.md:594. instructions P13, G1, `PRICE_BY_CRATE=1` command. the price-root-split.py loop of section 5. Price command with PRICE_BY_CRATE=1 at :740, threshold at :104. |
| N13 | FAIL | at build | languages/brief.md:595; finding 7: a missing point call count is skipped even when inclusive instructions exist. |
| N14 | PASS | at build | languages/brief.md:596. cache misses P15. outputs `P15-cache-misses`. |
| N15 | PASS | at build | languages/brief.md:597. branch misses P16. outputs `P16-branch-misses`. |
| N16 | FAIL | at build | languages/brief.md:598; finding 7: the host fallback is specified, but the point hardware evidence is optional in I13. |
| N17 | PASS | at build | languages/brief.md:599. peak RSS P18. outputs `P18-peak-rss`. |
| N18 | PASS | at build | languages/brief.md:600. peak heap P19. outputs `P19-peak-heap`; peak cells. |
| N19 | PASS | at build | languages/brief.md:601. heap at peak P20. outputs `P20-heap-at-peak`. |
| N20 | FAIL | at build | languages/brief.md:602; finding 7: G3 has a price command but point allocation counts are unchecked. |
| N21 | FAIL | at build | languages/brief.md:603; finding 7: a missing point allocation-byte record is skipped. |
| N22 | PASS | before build | languages/brief.md:604. allocations independent of N. `a_second_files_fill_allocates_no_column` (N and 4N files), all nine. languages/tests.tsv:95 requires the same per-file count at both sizes. |
| N23 | FAIL | before build | languages/brief.md:605; finding 10: the crossing test never checks owned_cell or an in-place read. |
| N24 | N/A | before build | languages/brief.md:606. retained bytes P25. n/a: execute's. |
| N25 | PASS | at build | languages/brief.md:607. page faults P26. outputs. |
| N26 | PASS | at build | languages/brief.md:608. context switches P27. outputs. |
| N27 | PASS | at build | languages/brief.md:609. CPU migrations P28. outputs. |
| N28 | PASS | at build | languages/brief.md:610. syscalls by crate P29. outputs `P29-syscalls`. |
| N29 | PASS | at build | languages/brief.md:611. file bytes P30. outputs `P30-io-bytes` (manifest reads). |
| N30 | N/A | at build | languages/brief.md:612. kept-store size P31. n/a: the cache's. |
| N31 | N/A | before build | languages/brief.md:613. session counters P32. n/a: feeds none. |
| N32 | N/A | before build | languages/brief.md:614. node counters P33. n/a: counts no node runs. |
| N33 | FAIL | at build | languages/brief.md:615; finding 7: no required point counts evidence in the output check. |
| N34 | FAIL | at build | languages/brief.md:616; finding 7: shared answers are specified but missing outcome counts go undetected. |
| N35 | PASS | before build | languages/brief.md:617. growth P36. provider benches print the three growth measures at N and 4N. Explicit N and 4N comparison at :693–698, :750–762; profiling.md:460 specifies the lock. |
| N36 | FAIL | before build | languages/brief.md:618; finding 9: provider coverage omits distinct demanded fills and project work. |
| N37 | N/A | before build | languages/brief.md:619. per-rule compile times P38. n/a: compiles no rules. |
| N38 | FAIL | at build | languages/brief.md:620; finding 6: binary size comes from a separate build profile. |
| N39 | FAIL | at build | languages/brief.md:621; finding 6: compile time comes from a separate build profile. |
| N40 | FAIL | at build | languages/brief.md:622; finding 7: missing per-point clock collection passes. |
| N41 | FAIL | at build | languages/brief.md:623; finding 7: missing per-point allocation collection passes. |
| N42 | FAIL | at build | languages/brief.md:624; finding 7, 8: recording membership and real-tools output are different checks; project labels also conflict. |
| N43 | FAIL | at build | languages/brief.md:625; finding 7: no required trace artifact per language point. |
| N44 | FAIL | at build | languages/brief.md:626; finding 7: no required point-scoped Callgrind artifact. |
| N45 | FAIL | at build | languages/brief.md:627; finding 7: no required sample markers for the language points. |
| N46 | FAIL | at build | languages/brief.md:628; finding 7: no required heap record per point. |
| N47 | FAIL | at build | languages/brief.md:629; finding 7: no required per-point hardware row or unsupported marker. |
| N48 | N/A | at build | languages/brief.md:630. run counters read through the adapter only. n/a: reads none. |
| N49 | PASS | at build | languages/brief.md:631. every crossed constructor takes `I: Instruments`. every `linked` takes `I: ryo_language::Instruments`. languages/api.txt:41–47, :65–67, :69–119. |
| N50 | FAIL | before build | languages/brief.md:632; finding 8: literal names and shared enum conflict with the language-specific typed points. |
| N51 | PASS | before build | languages/brief.md:633. no point in a per-element loop. NOT MEASURED AT A POINT lines. languages/brief.md:415–420 names the excluded loops. |
| N52 | FAIL | before build | languages/brief.md:634; finding 3: swappable Python project dependencies are left outside the required generic environment. |
| N53 | PASS | at build | languages/brief.md:635. no engine crate names a real tool or times itself. no ryo_profile in any Cargo.toml; the `cargo tree` loop of section 5. |
| N54 | FAIL | before build | languages/brief.md:636; finding 12: the specified binary filter misses required symbols. |
| N55 | N/A | before build | languages/brief.md:405–412; local points are per file or project run; none is a per-operator-step point. Per-file bars are still assigned at :433–446. |
| N56 | FAIL | before build | languages/brief.md:638; finding 6, 7: PROFILE has the headings but I13 cannot verify the outputs as prescribed. |
| N57 | PASS | before build | languages/brief.md:639. IMPORTS names measure (a language: `language`). sheet IMPORTS `language` = MAY IMPORT. languages/brief.md:447; clean recorded graph and profiling static checks. |
| N58 | PASS | before build | languages/brief.md:640. no withdrawn profiling design. profiling.py static. |
| N59 | FAIL | at build | languages/brief.md:641; finding 6: run-only input to the all-measures check. |
