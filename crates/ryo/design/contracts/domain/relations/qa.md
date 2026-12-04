# QA: domain/relations

The agreed checklist (`REVIEW-CHECKLIST.md` section 6), line by line, from the Codex review of round 3 on a
frozen copy of the pages. Verdict: **FAIL**, 14 blocking findings. Full review with every finding:
`build/codex/review3/relations.md` in the evidence repository; bead `ryo-fmx3.1.13.23.4.178.28.5`.

Counts: 50 PASS, 15 FAIL, 51 N/A of 116.

The agreed bar for starting to code (owner, 4 Dec): every line verified by reading, a script on the pages or
the stub compile passes; lines verified by a build run or by Tastemaker on code are the builders' done-when.

- Failing lines checked before the build (9): A7, C1, H2, I4, J3, K1, K4, N51, N56
- Failing lines checked at the build (6): A6, C6, F4, N38, N39, N59

| ID | Result | Checked | Evidence |
|---|---|---|---|
| A1 | PASS | before build | api.txt:36, :539, :607, :637 delimit offers, ports, wiring and removals, in order. |
| A2 | PASS | at build | api.txt:37, :185, :211, :391 put Catalog, Description, Terms and Cells in their respective interface modules. spec.md:67–194 identifies their operations and callers. The collection, handles and writer contract have the domain roles allowed by PATTERN.md:223–236; tests.tsv:3–34 and :123 carry the cases. |
| A3 | PASS | before build | sheet.md:30–36 names the shared catalog users; api.txt:539–585 defines item admission, term conversion and the row sink. outbound/language/api.txt:88 actually consumes the typed sink. |
| A4 | PASS | before build | api.txt:545–560, :564–575 and :580–592 expose the associated data, methods, partial arguments and constructors. seal_case.rs:9–25 supplies a complete declaration, with admission intentionally closed; fit.rs:172–183 implements a sink. Recorded stub compile passed. |
| A5 | PASS | before build | api.txt:637–646 distinguishes removals and private expansion helpers; :647 onward gives reasons for internal constants. Recorded stub visibility check passed; public hidden macro helpers have external callers (fit.rs:35–36). |
| A6 | FAIL | at build | application/project/api.txt:144 orders the concrete Description factory inside project; see finding 3. |
| A7 | FAIL | before build | catalog_diff.py:18 cannot load its input; api.txt:113–116 uses impl lines that checks/listing-diff.py:183 ignores. Findings 1 and 8. |
| B1 | PASS | before build | Recorded check-plain clean. api.txt:91–93 and :333–337 use named misses and meanings; the old optional decoders are private (moves.tsv:71–76). |
| B2 | PASS | before build | Recorded check-plain clean under the agreed conversion/constructor rules in checks/check-plain.py:5 and :77–107. For example api.txt:157–160 wraps borrowed names and :414–417 wraps file numbers. |
| B3 | PASS | before build | Recorded check-types clean. api.txt:19–22 and domain/table/api.txt:42–47 give the layout words one owner; domain/tree/api.txt:163 supplies the ordinal. |
| B4 | PASS | before build | The row and variant families at api.txt:162–184 are completely determined by the named item moves and their field declarations (inventory below); named value payloads at :406–413 and :431 are explicit. The recorded sample stubs compile. B2's missing comparison input is finding 1. |
| B5 | PASS | before build | api.txt:37–56 exposes logical relations and columns; :548 bounds a fixed row encoding by CellWord; no public FactColumn, ColumnsView or column-storage representation. sheet.md:845–847 distinguishes schema columns from layout. |
| C1 | FAIL | before build | spec.md:735–740 says the using service receives Description once; application/project/api.txt:145 instructs local construction. Finding 3. |
| C2 | PASS | before build | Ran check-di.py, silent. api.txt:555–559 takes declarations/typed values and :583–585 takes report, file or row; none receives a worker store. |
| C3 | PASS | before build | api.txt:38–56 limits lookup arguments to the key, relation or expansion mode; :583–585 scopes report text and row writes to the call. |
| C4 | N/A | before build | spec.md:285–295 specifies four unit services without held dependencies. There is no relations service requiring an environment. |
| C5 | PASS | at build | api.txt:545–548, :564 and :582 have static domain dispatch; only the allowed fill-sink boundary is erased for project rows (spec.md:304, fit.rs:242). |
| C6 | FAIL | at build | application/project/api.txt:144 names DescriptionService in production code outside an edge; finding 3. |
| C7 | PASS | before build | tests.tsv:123 runs the same cases over the fixture and the real writer. PATTERN.md:282 permits a cheap real value as a fixture for a pure service; spec.md:288–295 supplies four. |
| D1 | PASS | before build | tm-entries.md:107–109 assigns the actual domain path the domain spec and identifies row_writer as a contract. |
| D2 | PASS | before build | Ran check-files.py, silent. moves.tsv:82–87 shows collection modules and primitive files; brief.md:123 explains the mod-only siblings. checks/check-files.py explicitly recognizes the case harness. |
| D3 | PASS | before build | moves.tsv:409–416, :428–430 put the four behaviors and private form delegation behind interfaces and unit implementations. The external writer contract has cases instead of its own production service (moves.tsv:417–418). No domain I/O. |
| D4 | PASS | at build | spec.md:17–19 splits the large form code under the 400-line rule; brief.md:155 and :551 require the relevant size checks. Item-sized source moves have concept names. Built-file lengths await integration. |
| D5 | PASS | before build | sheet.md:17–20 and brief.md:450 specify table and tree; :113–119 distinguishes normal and fixture imports. Recorded check-graph clean. |
| E1 | PASS | before build | tm-entries.md:948 records relations V7 FIXED. |
| E2 | PASS | before build | tm-entries.md:107–108 places both crate-relations and domain-relations at crates/domain/idiomatic-sh-ryo-relations. |
| E3 | PASS | before build | tm-entries.md:110 repoints the collection rule to catalog/collections/relations.rs and catalog/service.rs; brief.md:516–517 identifies the grammar rule's moved constants path. |
| E4 | PASS | before build | tm-entries.md:393, :480–481 give the actual rule globs and parameters; :845 assigns measuring-rule scope; brief.md:518–521 identifies the static-interface, copy and fixture-feature rules. No environment trait is owed here. |
| F1 | PASS | before build | brief.md:468–476 maps live gains to scope, form, node columns, keys and typed items; sheet.md:791 identifies the row-56 listing dependencies. upgrades.md:513–520 assigns the query change to benchmarks. |
| F2 | PASS | at build | api.txt:41 borrows static schema; :548 and :559 describe an item's fixed-width stack encoding, immediately consumed by the store writer, not a list copied out of a table. domain/table/api.txt:109, :121 and moves.tsv:417 describe the read/write sides. |
| F3 | PASS | before build | tests.tsv:118 provides the allocation counter for the catalog's static column access; :35–113 exercises fresh rows through a writer and borrowed reader. profiling.md:344 assigns no stored-cell crossing measure to relations. |
| F4 | FAIL | at build | brief.md:76–104 has G1, G3, common-window medians and NF, and :82 has the query improvement, but :476–502 omits the specific D2 comparisons of gate-outcome.md:375–376. Finding 4. |
| G1 | PASS | before build | sheet.md:826–829 and brief.md:498–499 trace the provider bench's Relation/Column and the growth harness's catalog access. The moved listing keeps those names and carries size in FactForm (api.txt:94–96). Bench execution remains a gate. |
| G2 | N/A | before build | brief.md:444 owns no phase, stderr key or tracing event; these pure operations do not emit gate output. |
| H1 | PASS | before build | sheet.md:30 names one responsibility, the relation catalog. |
| H2 | FAIL | before build | sheet.md:818–820 explicitly describes the cross-crate addition; levers.md:199 identifies the pack and language changes. Finding 5. |
| I1 | PASS | before build | Recorded check-workorders clean. brief.md:649–701 gives builder/integrator commands. I4 separately checks their meaning and inputs. |
| I2 | PASS | before build | moves.tsv:3–496 contains 449 pinned rows plus 45 rows with no source revision. All 371 distinct pinned revision/path pairs exist; all explicit endpoints fit their blobs. Recorded coverage clean. |
| I3 | PASS | before build | Recorded tests-coverage clean; tests.tsv:11 restores main's round trip, :114 executes the external seal case, :116–123 adds catalog and adapter cases, and :125 gives the accepted fate of the unreachable refusal. |
| I4 | FAIL | before build | brief.md:665–669 and :690–691 require a missing input, skip mandatory test rows and check the wrong profile inputs. The S2 acceptance count at :72 also disagrees with the listing. Findings 1, 7, 9 and 13. |
| I5 | PASS | before build | Frozen stub workspace result supplied with this review: all 32 packages and fit targets, all features, zero errors and warnings; brief.md:653 specifies the corresponding build check. |
| J1 | PASS | before build | Recorded check-quotes clean; independently checked e.g. sheet.md:858 against executor/src/check_session.rs:1465 at 2a207464c and the real macro and cell service quotes in FIT. |
| J2 | PASS | before build | Recorded check-ledger clean; api.txt:633–646 states item, Term, writer and private/dropped macro fates. |
| J3 | FAIL | before build | brief.md:72 and sheet.md:241 claim the wrong listing size as an acceptance criterion. Finding 9. spec.md:183 also misstates the Cells operation, finding 2. |
| K1 | FAIL | before build | dataflow.dot:410–427 has the required interface, port and adapter nodes, and :793–800 the interface impl arrows, but edge construction is missing. Finding 6. |
| K2 | PASS | before build | Recorded dataflow.py clean; dataflow.dot:549–550 and :1090–1094 show catalog calls and writer/typed-item paths. K1 is the independent completeness check. |
| K3 | PASS | before build | Supplied cold composition result: the probe compiled with warnings denied; checks/dataflow_paths.py:338–340 binds the concrete description, terms and catalog types. |
| K4 | FAIL | before build | The recorded fit target compiles. fit.rs:202 lacks the required source-line attribution; the stub also only samples the macro family (checks/stub-workspace.py:81). Finding 10. |
| L1 | PASS | at build | Recorded leaks clean; sheet.md:715–722 transfers the two single-language items, :728–731 specifies doc rewrites; moves.tsv:40 removes ecosystem-specific wording from the carried constants. |
| L2 | PASS | before build | Recorded leaks clean; brief.md:468 locates the rule rewrite outside this crate. The source catalog describes general facts and typed fields; no linter dispatch in api.txt:37–56. |
| L3 | PASS | before build | Under the shared catalog scope in checks/leaks.py:26–27, language-specific declarations enter at outbound/language/api.txt:50, :64. sheet.md:715–727 assigns the two leaks to their owners; the common relation identities come from the single catalog. |
| L4 | PASS | before build | Recorded leaks and check-graph clean; brief.md:113–114 permits only table, tree and strum in production. upgrades.md:520 keeps the query in its language benchmark pack. |
| M1 | PASS | before build | api.txt:178–184 is additive per catalog item; outbound/language/api.txt:50, :64 can also declare and fill a named relation. Neither route requires changing the four operations' trait shapes. |
| M2 | PASS | before build | spec.md:334–339 describes table access; api.txt:119–122 distinguishes engine, manifest and tree provenance. A filler can obtain rows from a type checker. |
| M3 | PASS | before build | api.txt:141–143 includes project scope and :584 targets a particular project file for partial coverage. |
| M4 | PASS | before build | spec.md:91–95 exposes scope and keys independently of execution order; PATTERN.md:431–435 already places project population before file scan. |
| M5 | PASS | before build | api.txt:168–177 retains binding, reference, resolution and semantic tree relations; the D2 facts change owner and are still read on the named path (sheet.md:715–722). |
| N1 | N/A | at build | Runtime P1 wall and gate wall1/wall10 are unverified until the image window; profiling.md:322 assigns both kinds of evidence. brief.md:455 orders the crate profile. |
| N2 | N/A | at build | Runtime P2 CPU and cpu1/cpu10 need measured workloads; profiling.md:323, brief.md:455. The query improvement target is specified at brief.md:82. |
| N3 | N/A | before build | brief.md:444 declares no owned phase clock. |
| N4 | N/A | at build | Pure catalog, no startup entry (spec.md:12–19); profiling.md:267 assigns startup to the image owners. |
| N5 | N/A | at build | No cache, warm-session or edit owner here (spec.md:285–295). |
| N6 | N/A | at build | No built run profile to establish nonzero samples for this lint-path lib; profiling.md:327 assigns P6 to the workload. |
| N7 | N/A | at build | No local timing point; profiling.md:368 and brief.md:423. |
| N8 | N/A | at build | No local call clock; profiling.md:368 and spec.md:757–760. |
| N9 | N/A | at build | No point latency distribution; profiling.md:368. |
| N10 | N/A | at build | Four fieldless services run on the caller's thread, without a worker pool (spec.md:735–740). |
| N11 | N/A | at build | Zero-file P12 startup Ir is an applicable later image measurement; profiling.md:275 and :332. No trace supplied. |
| N12 | N/A | before build | The price command and G1 bar are present (brief.md:687, :694–698); actual exclusive instructions require both traces. |
| N13 | N/A | at build | No point counts; inclusive P14 instructions still require a run profile (brief.md:597, checks/profiling.py:317). |
| N14 | N/A | at build | P15 needs simulated cache-miss data from the built library (brief.md:598); no profile supplied. |
| N15 | N/A | at build | P16 branch misses need the run profile (brief.md:599); no profile supplied. |
| N16 | N/A | at build | Host-limited cycles/IPC need a profile including the result or unsupported marker (profiling.md:391, checks/profiling.py:357). |
| N17 | N/A | at build | P18 peak RSS and image RSS cells are runtime readings (brief.md:601); no window supplied. |
| N18 | N/A | at build | P19 peak heap and heap1/heap10 are gated; brief.md:86–104 lists each baseline and floor; no new-arm readings supplied. |
| N19 | N/A | at build | P20 per-crate heap at peak needs the observer output (brief.md:603). |
| N20 | N/A | at build | P21 per-crate allocations and G3 require measurements; brief.md:688 and :699–702 provide the +0.5% command. No local points. |
| N21 | N/A | at build | P22 allocated bytes require a built profile (brief.md:605); no allocation point here. |
| N22 | N/A | before build | profiling.md:378 excludes relations from the P23 per-file counting assignment. tests.tsv:118 still tests its own column access. |
| N23 | N/A | before build | No stored-cell reader belongs to this crate (profiling.md:344, brief.md:607). The fixture reads through the table interface. |
| N24 | N/A | before build | No retained answer set; spec.md:285–295 has only stateless services. |
| N25 | N/A | at build | P26 minor and major page faults need bench observer output (brief.md:609). |
| N26 | N/A | at build | P27 voluntary and involuntary switches need bench observer output (brief.md:610). |
| N27 | N/A | at build | P28 migrations need bench observer output (brief.md:611). |
| N28 | N/A | at build | P29 system calls must be zero. checks/profiling.py:319–320 and :361 enforce that on actual observations; no observation supplied. |
| N29 | N/A | at build | P30 I/O bytes must be zero under the same no-I/O rule (checks/profiling.py:319–320, :361–362); no profile supplied. |
| N30 | N/A | at build | Catalog declares metadata and keeps no record store (spec.md:25–32). |
| N31 | N/A | before build | No owned session counter or stderr key (brief.md:444, :615). |
| N32 | N/A | before build | No node runs counted here (brief.md:616). |
| N33 | N/A | at build | The sink contract lends rows to another implementation; there is no measured row-producing point here (api.txt:576–585, brief.md:423). |
| N34 | N/A | at build | Name misses and symbol meanings are per-element results, with no outcome point (profiling.md:368, brief.md:618). |
| N35 | PASS | before build | Design and recorded static check: brief.md:445–448, :497 specify N/4N, all three growth measures and the performance/relations lock; performance against that lock awaits the build. |
| N36 | PASS | before build | brief.md:122 registers the bench and :445–448 requires one case per method of each pure service via Default and fixtures; the unit-service exception is at spec.md:285–295. Recorded profiling static clean. |
| N37 | N/A | before build | No rule compiler or case-timing emitter (spec.md:12–19). |
| N38 | FAIL | at build | brief.md:690–691 does not supply P39 from the linked images' build profile; benchmarks/brief.md:606 and profiling.md:302 specify its actual producer. Finding 7. |
| N39 | FAIL | at build | The same command lacks the P40 build input recording per-library compile duration (profiling.md:303, brief.md:691). Finding 7. |
| N40 | N/A | at build | No crate points for the clock adapter (brief.md:423). |
| N41 | N/A | at build | No allocation-adapter points; the independent allocation test uses dhat (brief.md:116, :423). |
| N42 | N/A | at build | No counts points to enter or stop, so no recorder test is due (brief.md:423, :626). |
| N43 | N/A | at build | No local points to produce trace spans (brief.md:423). |
| N44 | N/A | at build | No instruction-adapter point here (brief.md:423); G1 is separately measured. |
| N45 | N/A | at build | No sample markers owned here (brief.md:423); P6 is out of process. |
| N46 | N/A | at build | No heap-snapshot points (brief.md:423). |
| N47 | N/A | at build | No hardware-adapter points (brief.md:423); P17 remains a host-dependent profile. |
| N48 | N/A | at build | No phase, spread or worker CPU counter read by relations (brief.md:444). |
| N49 | N/A | at build | spec.md:735–738 lists unit values serving per-element operations; brief.md:415–423 explains caller-owned list traversal. |
| N50 | N/A | before build | POINTS is empty (brief.md:423), so no RelationsPoint or mapping to PointName is due. |
| N51 | FAIL | before build | brief.md:425–429 skips column_name and tree_reading in the required per-place inventory. Finding 11. |
| N52 | PASS | before build | spec.md:744–758 and brief.md:443 agree about internal parts; consumers can swap the generic interfaces. Finding 3 addresses the project caller that bypasses this wiring. |
| N53 | PASS | at build | brief.md:113–116 and :730 forbid a production measuring dependency or local timing. The allocation test is dev-only; recorded profiling static clean. |
| N54 | N/A | before build | Unit services compose no tool; real G1 counts, release-image symbol negatives G4–G6 and stderr require the built images (brief.md:638; gate-nocopy.md:234). |
| N55 | N/A | before build | No per-step point for the landing line, per brief.md:449. |
| N56 | FAIL | before build | The headings exist (brief.md:415–452) and static lint passes, but the repeated DONE WHEN at :457–461 cannot obtain the promised clean output from the single bench profile. Finding 7. |
| N57 | N/A | before build | No Instruments parameter or measure dependency (brief.md:113–116, :415). |
| N58 | PASS | before build | api.txt:36–637 contains no legacy metering API or profile slot; recorded profiling static clean. |
| N59 | FAIL | at build | brief.md:691 checks a single crate profile; REVIEW-CHECKLIST.md:292 requires the run and crate profiles and the build evidence must join them. Finding 7. |
