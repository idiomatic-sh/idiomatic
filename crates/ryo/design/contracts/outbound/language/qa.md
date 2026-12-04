# QA: outbound/language

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 15 blocking findings. Full review with every finding:
`build/codex/review3/language.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.10`.

Counts: 69 PASS, 36 FAIL, 11 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (11): A7, C1, I4, K1, K4, M5, N12, N23, N36, N54, N56
- Failing lines checked at the build (25): C5, F2, F4, N6, N7, N8, N9, N11, N13, N16, N20, N21, N33, N34, N38, N39,
  N40, N41, N42, N43, N44, N45, N46, N47, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:43,777,1019,1118 are the four required delimiters in order. |
| A2 | PASS | at build | api.txt:44,71 and moves.tsv:24,35 put Walk and Project behind their directory traits with adjacent contract cases. The author and kit surfaces are explicitly agreed at spec.md:768,771. |
| A3 | PASS | before build | spec.md:61 and brief.md:18 identify the unrelated project, lint and validate consumers of the shared LanguagePort. |
| A4 | PASS | before build | api.txt:778–816 exposes the port, request, answers, constructors and forwarding impl. tests.tsv:55 specifies a linked and a fake implementer. Recorded adapter/fixture stubs compile. |
| A5 | PASS | before build | api.txt:1118 onward assigns privacy or a successor to withdrawn names, including the private store-facing implementation. Recorded private-stub check clean. |
| A6 | PASS | at build | api.txt:1030 and brief.md:346 name one linked adapter factory called by SDK/CLI. Per-language link constructors are the agreed author wiring (spec.md:345). |
| A7 | FAIL | before build | brief.md:859–861 and api.txt:611. The normalized diff is present but misses real client obligations. Findings 1,17. |
| B1 | PASS | before build | api.txt:178–225 makes absences and recognitions explicit, with clean frozen check-plain. |
| B2 | PASS | before build | api.txt:142–144,166–173 use named boundary types and representation conversions. Frozen primitive check clean. |
| B3 | PASS | before build | api.txt:225 and :342–345 reuse owner vocabulary; check-types clean. The withdrawn relations::Bytes at domain/relations/api.txt:699 is not a second live definition. |
| B4 | PASS | before build | api.txt:176–203 and :281–305 enumerate fields of public records and alternatives of sums. Opaque values keep private representations; the recorded type stubs compile. |
| B5 | PASS | before build | api.txt:56,88,125 use typed writers and demand. Table layout and raw columns stay behind the sink (PATTERN.md:350). |
| C1 | FAIL | before build | api.txt:997 fails to supply the growth harness's storage. Finding 2. The runtime constructors do receive their collaborators at :1026–1030,1108. |
| C2 | PASS | before build | api.txt:56,75,125 lend writers. check-di.py exited 0 against S. |
| C3 | PASS | before build | api.txt:56,74–75,125 act on the current file or request with short-lived writers. The named-layer supply defect is finding 6. |
| C4 | PASS | before build | api.txt:1027–1030,1108 and spec.md:711–714 give each wrapper a generic engine and instruments. No service here needs a four-dependency environment. |
| C5 | FAIL | at build | fit.rs:368–374 and api.txt:122 dispatch through the erased provider for every render row. Finding 9. |
| C6 | PASS | at build | brief.md:346–351 and languages/api.txt:41–47 put composition at the endpoints; author unit helpers are the explicit shared author surface. |
| C7 | PASS | before build | tests.tsv:55 runs the port contract against the linked adapter and fake; moves.tsv:19,35 supply the two use-case fixtures. |
| D1 | PASS | before build | tm-entries.md:173–174 places crate and nu-hex on the outbound package. spec.md:507–509 puts the numbered walk in inbound over shared vocabulary. |
| D2 | PASS | before build | moves.tsv:67–69 and sheet.md:611 give primitive files under concept directories. check-files.py exited 0. |
| D3 | PASS | before build | moves.tsv:48–49,96–110 and api.txt:1031–1045 specify concept interfaces and service implementations. The method-call conversion in their fixtures is incomplete (finding 8). |
| D4 | PASS | at build | sheet.md:611 onward budgets the files, including the split at :671. brief.md:909 requires the real Tastemaker run. |
| D5 | PASS | before build | brief.md:649 permits table, tree, symbols, relations, operators and measure; frozen graph check clean. |
| E1 | PASS | before build | tm-entries.md:956 marks all seven language violation rows FIXED. |
| E2 | PASS | before build | tm-entries.md:173–174 names crate-language and nu-hex-language on the new path. |
| E3 | PASS | before build | brief.md:748–750 and tm-entries.md:159,173–174 repoint the package allowlist, specs and old-path rules. |
| E4 | PASS | before build | tm-entries.md:393,415,481,545 specifies static-domain dispatch, environment location and test-only features; :559 identifies the no-copy rule definition. |
| F1 | PASS | before build | sheet.md:885–900 maps the eleven gain rows, including the numbered visit, keyed fills, word cache and named suppression path, to their interfaces. |
| F2 | FAIL | at build | api.txt:122,129 and fit.rs:368–374 leave per-row dynamic dispatch in the hot path. Column borrowing itself fits domain/table/api.txt:128. Finding 9. |
| F3 | PASS | before build | tests.tsv:50–51,54 list actual allocation and crossing cases. The crossing assertions need strengthening under N23. |
| F4 | FAIL | at build | brief.md:101–113 gives the noise and G1 bars but omits the specific D2 cells of gate-outcome.md:375–376. Finding 10. |
| G1 | PASS | before build | benchmarks/sheet.md:41–44 puts the benchmark consumers at the SDK, linked languages and provider contract. The linked constructors and walk/visit path survive at languages/api.txt:41–67 and api.txt:111–121. Per-method coverage of the new bench fails N36. |
| G2 | N/A | before build | brief.md:632 and :757 assign fill counts but no legacy stderr key or tracing event read directly from this crate. |
| H1 | PASS | before build | sheet.md:14 and spec.md:17 describe one owner, the language contract. |
| H2 | PASS | before build | levers.md:195–199 separates language-local walker/filler choices and the explicitly additive catalog change. api.txt:58,104,130 isolate the implementations through their contracts. |
| I1 | PASS | before build | brief.md:842–941 specifies builder and integrator commands. Frozen work-order script clean. Its first-word check misses finding 3. |
| I2 | PASS | before build | moves.tsv:3–188 resolves at the specified revisions. Expanded each brace/glob, fetched each blob and checked every numbered range. Coverage record clean; wrong move instructions are finding 8. |
| I3 | PASS | before build | tests.tsv:3–104 includes the adapter contract at :55, and sheet.md:1228–1234 accounts for the historical removals. Frozen tests-coverage clean. |
| I4 | FAIL | before build | brief.md:912,915,918,922,929,932 do not run with the documented arguments as written. Finding 3. |
| I5 | PASS | before build | brief.md:764. The specified joint stub check passed for 32 packages with zero warnings/errors. This script result does not exercise the body in finding 1. |
| J1 | PASS | before build | sheet.md:315–316 quotes the source declaration at its pinned revision; frozen check-quotes clean. |
| J2 | PASS | before build | api.txt:1164–1178 assigns fates to the former parse and semantic traits; DECISIONS.md:274 onward and frozen check-ledger clean. |
| J3 | PASS | before build | brief.md:7–22 accurately summarizes the two use cases, one connection, shared author kit, sink and adapter. Index references need refreshing (note 14). |
| K1 | FAIL | before build | api.txt:836 and dataflow.dot:623,843–847 disagree on the ExpectedRow consumer. Finding 11. |
| K2 | PASS | before build | brief.md:769; the frozen dataflow check passed. Its same-crate omission is assessed separately under K1. |
| K3 | PASS | before build | brief.md:770; the composition probe was one of the 32 successful packages, zero errors and warnings. |
| K4 | FAIL | before build | fit.rs:104 covers key dispatch but nowhere constructs the real retained index with ShapeWord under api.txt:620. Finding 1 is compiler-provable and absent from the passing probes. |
| L1 | PASS | at build | api.txt:50,151–152 supplies unnamed-in-engine declarations. D2's ownership changes are explicit in spec.md:761. Frozen leaks check clean; historical citations identify old implementations. |
| L2 | PASS | before build | api.txt:60,807 specifies a catalog-generated filler with a typed writer; no rule-specific public method or moved rule pack. Frozen leaks check clean. |
| L3 | PASS | before build | api.txt:50,67–68,175–177 and spec.md:761 source names, kinds and language-specific schemas from the provider. Owned generic catalog items remain in relations. |
| L4 | PASS | before build | benchmarks/sheet.md:37–44 and brief.md:649 keep packs in benchmark tools/languages, outside the engine dependencies. Frozen leaks and graph checks clean. |
| M1 | PASS | before build | api.txt:50,60,151–152; a new semantic family can use declared schemas or generated catalog items without another per-family engine method. |
| M2 | PASS | before build | api.txt:59–66 permits any language-owned file model and fact source; spec.md:557 constrains file-state reuse, not the library producing the facts. |
| M3 | PASS | before build | api.txt:72–79,268,281,286 carries shared derived state, repository inventory and consulted paths through project reads. |
| M4 | PASS | before build | api.txt:78–79,231–234 allows a project stage before file visits and a shared project supplied to each visit; PATTERN.md:422. |
| M5 | FAIL | before build | sheet.md:318–322 folds the batch answer into independent responses, losing the named-table mismatch refusal. Finding 5. Typed catalog partials and scalar render refusals otherwise survive. |
| N1 | PASS | at build | brief.md:780. P1 wall is assigned bench and cold wall1/wall10 with same-window NF at brief.md:105–113. |
| N2 | PASS | at build | brief.md:781. P2 CPU is assigned the bench and cold CPU cells, explicitly including one and ten workers at brief.md:105–113. |
| N3 | N/A | before build | brief.md:782. No phase clock owner; fill counts are its own contribution, brief.md:632. |
| N4 | N/A | at build | brief.md:783. Process startup belongs to SDK, CLI and images. |
| N5 | N/A | at build | brief.md:784. Repeat-call and edit ownership is elsewhere. The language still has a warm-cell gate at brief.md:109. |
| N6 | FAIL | at build | brief.md:785. P6 requires nonzero run-profile samples. I14 accepts a zero or a crate-only profile. Finding 13. |
| N7 | FAIL | at build | brief.md:786. P7 off_cpu_ns per point is skipped if meter rows are absent. Finding 13. |
| N8 | FAIL | at build | brief.md:787. P8 calls and clock fields per point can be absent on success. Finding 13. |
| N9 | FAIL | at build | brief.md:788. P9 percentiles and max per point can be absent on success. Finding 13. |
| N10 | N/A | at build | brief.md:789. The reader runs on its caller's worker. It does not schedule threads. |
| N11 | FAIL | at build | brief.md:790. P12 is a zero-file profile, not the bench binary passed to I13. Finding 13. |
| N12 | FAIL | before build | brief.md:791. G1 and PRICE_BY_CRATE=1 appear at brief.md:101,915, but the tag is parsed as shell input redirection. Finding 3. |
| N13 | FAIL | at build | brief.md:792. P14 asks for inclusive instructions and each point's calls. I14 establishes neither point completeness nor the run input. Finding 13. |
| N14 | PASS | at build | brief.md:793. P15 simulated cache misses are assigned to the out-of-process observer in profiling.md:277 onward and the all-observer command at brief.md:938. |
| N15 | PASS | at build | brief.md:794. P16 branch mispredicts are assigned to the same observer suite at brief.md:938. |
| N16 | FAIL | at build | brief.md:795. P17 requires per-point hardware rows, cycles/IPC or unsupported. A single numeric entry without any hardware rows passes I14. Finding 13. |
| N17 | PASS | at build | brief.md:796. P18 peak RSS is informational on the lint cells and measured in the crate profile; brief.md:105–107,938. |
| N18 | PASS | at build | brief.md:797. P19 peak heap is assigned the same-window peak gate and the all-observer bench; brief.md:107,113,938. Execution of the window commands fails I4. |
| N19 | PASS | at build | brief.md:798. P20 per-crate heap-at-peak attribution is assigned to the observer profile. checks/profiling.py:317,350–360 requires a language entry. |
| N20 | FAIL | at build | brief.md:799. P21/G3 requires per-point allocation counts and allocator pricing. Missing meter rows and the malformed G3 invocation compromise the proof. Findings 3,13. |
| N21 | FAIL | at build | brief.md:800. P22 allocated bytes per point can be absent while the aggregate exists. Finding 13. |
| N22 | PASS | before build | brief.md:801. tests.tsv:51 explicitly compares the per-file allocation count at N and 4N, with pooled columns on the second fill. |
| N23 | FAIL | before build | brief.md:802. tests.tsv:54 counts C takes and C submissions but omits the zero-owned-cell and in-place read assertions. Finding 18. |
| N24 | N/A | before build | brief.md:803. The caller owns retained run answers. The numbered visit lends file-scoped data at api.txt:122. |
| N25 | PASS | at build | brief.md:804. P26 minor/major faults are assigned to the native bench profile; brief.md:938 and profiling.md section 3. |
| N26 | PASS | at build | brief.md:805. P27 voluntary/involuntary context switches are assigned to the native bench profile; brief.md:938. |
| N27 | PASS | at build | brief.md:806. P28 CPU migrations are assigned to the all-observer bench profile; brief.md:938. |
| N28 | PASS | at build | brief.md:807. P29 syscalls are assigned by library; this outbound crate's fixture reads files. checks/profiling.py:317–320 includes the metric. |
| N29 | PASS | at build | brief.md:808. P30 file bytes are assigned by library; the corpus fixture reads named roots, api.txt:1010–1013. The neutral product paths themselves need no fixture I/O. |
| N30 | N/A | at build | brief.md:809. The crate has no retained store records to price. |
| N31 | N/A | before build | brief.md:810. Language supplies no session counter. |
| N32 | N/A | before build | brief.md:811. Language does not count executed plan nodes. |
| N33 | FAIL | at build | brief.md:812. P34 fill rows in/out are owned at brief.md:632, but no point rows must be present for I14 to pass. Finding 13. |
| N34 | FAIL | at build | brief.md:813. Walk and fill outcomes are named at brief.md:618–620. I14 cannot establish any outcome was counted. Finding 13. |
| N35 | PASS | before build | brief.md:814. N and 4N, three event keys and the growth ratchet are specified at brief.md:635–637. Frozen profiling static clean. |
| N36 | FAIL | before build | brief.md:815. A measured project entry lacks a bench; several port methods lack one as well. Finding 12. |
| N37 | N/A | before build | brief.md:816. Compiling rules and measuring rule cases belong to other crates. |
| N38 | FAIL | at build | brief.md:817. P39 requires a build profile for each linked image; I13–I14 give only a bench target. Finding 13. |
| N39 | FAIL | at build | brief.md:818. P40 compile time comes from the build profiler, not the crate bench invocation. Finding 13 and profiling.md:407. |
| N40 | FAIL | at build | brief.md:819. Clock rows for every point are optional to the prescribed verifier. Finding 13. |
| N41 | FAIL | at build | brief.md:820. Allocations rows for every point are optional to the verifier. Finding 13. |
| N42 | FAIL | at build | brief.md:821. tests.tsv:94 specifies language_enters_every_point and balanced recording scopes, but I14 can pass with no counts-adapter output. Finding 13. |
| N43 | FAIL | at build | brief.md:822. Per-point trace spans are not required by I14. Finding 13. |
| N44 | FAIL | at build | brief.md:823. Per-point instruction traces are not required by I14. Finding 13. |
| N45 | FAIL | at build | brief.md:824. Per-point sample markers are not required by I14. Finding 13. |
| N46 | FAIL | at build | brief.md:825. Live heap rows for every point are not required by I14. Finding 13. |
| N47 | FAIL | at build | brief.md:826. The verifier does not require per-point hardware rows or unsupported status. Finding 13. |
| N48 | N/A | at build | brief.md:827. No build-139 run counter is read here. |
| N49 | PASS | at build | brief.md:828. api.txt:1027–1030,1108 and brief.md:621–628 separate measured constructors from per-element unit services. Recorded profiling static clean. |
| N50 | PASS | before build | brief.md:829. api.txt:741–774 defines LanguagePoint and From into PointName; brief.md:605–617 enumerates the stable names. |
| N51 | PASS | before build | brief.md:830. brief.md:621–628 lists the deliberately unmetered inner operations; spec.md:775 puts the render scope on the outer step. |
| N52 | PASS | before build | brief.md:831. spec.md:711–719 and brief.md:629–632 inject whole walk/project engines and instruments. Per-element helpers are the deliberate private implementation granularity. |
| N53 | PASS | at build | brief.md:832. brief.md:651–652 excludes clocks, counters and real adapters from product code. The fixture-only allocator protocol is specifically restored at spec.md:544–550. |
| N54 | FAIL | before build | brief.md:833. I9 checks only a subset of the forbidden real-tool signatures; G1 also has invalid shell syntax. Findings 3,4. |
| N55 | PASS | before build | brief.md:834. brief.md:639–648 gives the InstrumentsOff per-step +0.2% landing workload lines. Kit-only projection is accounted for in spec.md:704. |
| N56 | FAIL | before build | brief.md:835. The PROFILE labels exist at brief.md:600–653, but DONE WHEN points to I13–I14, which cannot demonstrate the required run/build/point outputs. Finding 13. |
| N57 | PASS | before build | brief.md:836. brief.md:649 and spec.md:61 name measure alongside the five other direct imports. Frozen graph and profiling static clean. |
| N58 | PASS | before build | brief.md:837. api.txt:741–774 and :1027–1030 use Instruments, LanguagePoint and PointName. No withdrawn ledger or timing wrapper on the public surface; frozen static check clean. |
| N59 | FAIL | at build | brief.md:838. I14 verifies one directory, can omit all METER rows, and omits the required run and build profile inputs. Finding 13. |
