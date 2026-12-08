# QA: domain/tree

## Package execution, 8 December

The native package passed 41 unit tests, three separately run allocation cases, five public contracts, 48 runnable documentation examples and one compile-fail example. Three samples for each of the five immutable Django cases produced 107 passing named checks. Off and recording answered the same 20,390 source offsets. Scope-specific strict Clippy and native Tastemaker checks passed. The fast-fork file measurements, package growth qualification and later application integration have separate receipts.

The first paired run on `672f2f39e2` returned 13 relative failures, three absolute misses and four inconclusive absolute requirements. Its reference omitted a root-node setup in the syntax-acceptance case, which invalidates that particular comparison. Its timings describe that revision only. The next implementation removed a never-set optional posting bound and reused adjacent line lookups, with arbitrary-order fallback. No threshold or workload size changed. Reference qualification remains open.

The package tree at `b46ee35347` is `222554f35e98953f3c7ff7d663419c1626c54236`. All 41 b139 operations were priced against independently compiled historical code, including the corrected root setup. The writer uses each token's existing parent and ordinal to publish children. It passed every write-side reference comparison. Aggregate writing and reading also passed both size comparisons.

That revision’s paired run passed 118/123 relative checks and 35/41 absolute checks, with no confirmed absolute miss. The relative failures were `implied_of` at N and 4N and its growth comparison, and `decoded_of` at 4N and its growth comparison. At N/4N the fixture contains no implied or decoded elements. Six absolute results straddled zero (`ids_of_field`, `ids_of_kind`, `kind_of`, `ending_at`, `node_property`, and `place_of`). As a separate control, passing the identical authenticated b139 executable to both arms passed all 123 reference comparisons but returned one absolute miss and seven inconclusive absolute results. I9 remains open.

The follow-up on package tree `5f8ebee6e201874795aa0e9f0e1b7b40c531cb34` preserves the historical distinction between an existing embedded byte range that splits a UTF-8 character (an explicit empty spelling) and a missing range (AsWritten). Tests check both coordinate mappings and explicit parser text. All 107 named Django checks passed. Its paired qualification passed 119/123 relative checks and 39/41 absolute checks, with no confirmed absolute miss. The four relative failures were `implied_of` at N, at 4N and on growth, and `ordinal_of` at N. The absolute results for `tree/read` and `locate/place_of` were mixed. These failures keep I9 open.

The previous `implied_of` AArch64 callbacks were 836 bytes in both arms. The prepared tree contains zero implied elements, and the hit-free loop executes the same eight instructions apart from the file-header offset and addresses. At every one of the 256 stack positions, the actual current worker was slower at both sizes. In a separate instruction-level control, changing only the header displacement on a fixed stack object produced 0.51 vs 0.38 ns per lookup at 4N. A crossover loaded the same physical word using both displacements over 64 data placements on both stack and heap. Median current/original ratios ranged from 0.9988 to 1.0012 at the two measured instruction placements. Those data demonstrate layout sensitivity in the isolated loop; the official worker comparison and the original Python placement traversal remain separate results.

## Earlier design review

**4 Dec architecture review: PASS.** Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.3`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | PASS |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/tree.md` of the evidence repository (lines re-checked since are in the table above).

## Current package evidence

The package source at `eddb930ea6` passed all 123 comparisons against build 139. Each of the 41 operations has a comparison at N, at 4N and on growth. Both seven-pair blocks showed a nonpositive median change in cost per element for 40 operations. For `locate/place_of`, the medians of the paired changes were +0.73% and +0.46%. Both ranges crossed zero. The independent run of build 139 against itself gave +10.88% and +10.67% for that operation. The signed brief calls for flat cost per element. The reproducible instruction control for `locate/place_of` measured 101.129 and 101.032 retired instructions per offset at the two sizes, compared with 222.426 and 232.550 in build 139. This supports constant work per element for the remaining operation. The small wall-time change has mixed evidence.

The additional count of operations with fourteen nonpositive observations was 32 of 41. Nine had observations on both sides of zero. The fourteen-observation acceptance rule in the shared profiling contract applies to table and symbols. For tree this count describes the timing data. On the same package source, the comparison with the fastest retained Python fork matched 32,275 finding positions and 32,274 child placements. [Matched inputs, revisions and commands](paired-python.md)

The signed I9 work order lists 123 keyed budgets for `performance/tree`. The project Asymptote manifest and lock history at `e6afdafe13` contain no such registration or stored budget. The clean checked-in command on `1afadf757c` returned 0 with all 123 frozen-reference checks passing and 41 explicit unregistered-budget rows. It retains measurements for each operation. No numerical budget has been seeded. Whole-engine release grades require the later integrated images. [I9 requirements](brief.md) · [Package gate scope](../../BUILD.md#step-4-integrate-and-gate-each-wave)

### Checklist disposition

| Review question | Evidence and disposition |
| --- | --- |
| Who calls each operation? | The parser writes nodes and tokens, tree readers serve lookup and traversal, and finding emission consumes source spans. The fastest-fork comparison checks the real parent/ordinal and placement access patterns. [Caller evidence](paired-python.md) |
| Where do service dependencies come from? | The composition site provides the index builder to `FileTree::with_indexes` and the kit to `LocateService::new`. Its cached lines belong to the service instance. [Public API](api.txt) |
| Can callers distinguish missing input? | Missing source ranges preserve AsWritten. A present embedded range splitting a UTF-8 character produces the historical empty spelling. The original and replacement returned the same answers under both mappings. [Tests](tests.tsv) |
| Does the layout match? | All 67 files in the signed tree are present and tracked, including the historical benchmark templates. Pinned rustdoc agrees with the public listing. [File inventory](spec.md) |
| Can the package replay real inputs? | Five immutable Django cases produced 107 named passing checks, including the 20,390 recorded source offsets. The archived writer reference reproduces both historical allocation counts. [Fixtures](../../../../crates/domain/idiomatic-sh-ryo-tree/tests/fixtures/) |
| Did it meet the budgets? | The source comparison and flatness evidence appear above. The proposed keyed locks are unregistered. I6–I8 and I10–I13 retain their respective five-workload, twelve-workload and profile requirements at the integrated engine checkpoints. [Work order](brief.md) |
| Do the package and callers pass? | Package tests, isolated allocation cases, docs, strict Clippy and scoped native checks passed. Relations also compiles against the actual tree package. [Package tests](../../../../crates/domain/idiomatic-sh-ryo-tree/tests/) |
| Which failure can the review controls catch? | Tests exercise UTF-8 boundaries, sparse implied-node publication on reuse and the actual property-replacement case. The source ledger identifies the owning module for each test. [Test ledger](tests.tsv) |
