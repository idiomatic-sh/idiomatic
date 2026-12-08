# Relations implementation evidence

## Reference observations

The Django case contains 1,024 completed calls to the build-139 column lookup across 48 retained relations. The inputs are the relation discriminants passed to the original function. The expected answers come from the returned vectors. The producer checks their owner discriminants, translates column ordinals with the original catalog and keeps each answer in request order. Two independent captures produced the same request and answer digests. The [case manifest](../../../../crates/domain/idiomatic-sh-ryo-relations/tests/fixtures/catalog/django/case.toml) pins the input file, rule pack, image, findings and payloads.

The additional replays use independently recorded data. The form and description cases check original scope and class. The cells and row-writer cases use 1,024 ordered child edges from the captured Django tree, including the original ordinal, field and source span. For those edges, the original row encoder produces five expected words for a nonzero case-local file (13), and the original cell encoder produces each expected span word. The writer replay times encoding plus a caller-owned recording sink and a derived token-kind partial. It does not represent a measured producer call in the original engine. The terms case uses the first 1,024 ordinary symbols returned in the original interning trace and checks their classification against build 139. Other symbol categories are exercised in the per-method suite. These projected cases price the named package operation. The original observed call sequence applies to `relations.catalog`.

To reproduce the observer, build the [short catalog dumper](../../../../crates/domain/idiomatic-sh-ryo-relations/benches/archive/sources/reference-catalog.rs.in) as a standalone Cargo binary with a dependency named `original` pointing at `idiomatic-sh-ryo-relations` in checkout `2a207464cebad3f30235abc5c9276de4bc6a1e9e`. It emits the original 80 relations with their column names, classes and scopes. Use the original AArch64 executable, the reference rule pack and the 413-rule Django request described in the [symbols capture instructions](../symbols/build-notes.md). Export `RELATIONS_CAPTURE` as the absolute path to an empty directory and set `DOSSIER` to this directory. The GDB observer reads both `RELATIONS_CAPTURE` and the `REFERENCE_COLUMNS` value passed below.

```sh
cargo run --offline --manifest-path "$DUMPER/Cargo.toml" > "$RELATIONS_CAPTURE/original-metadata.tsv"
cut -f1,2 "$RELATIONS_CAPTURE/original-metadata.tsv" > "$RELATIONS_CAPTURE/original-columns.tsv"
jq '.files = ["django/db/models/query.py"] | .query_modules = null' "$DJANGO_REQUEST" > "$RELATIONS_CAPTURE/request.json"
REFERENCE_COLUMNS="$RELATIONS_CAPTURE/original-columns.tsv" taskset -c 4 gdb -q -batch \
    -x "$DOSSIER/capture-reference.gdb" --args "$VEC" "$PACK" \
    "$RELATIONS_CAPTURE/request.json" "$RELATIONS_CAPTURE/findings.json"
cargo +1.100.0 bench --manifest-path crates/ryo/tmp/Cargo.toml --locked --offline -p idiomatic-sh-ryo-replay --bench archive -- derive-relations \
    "$RELATIONS_CAPTURE" "$RELATIONS_CAPTURE/original-metadata.tsv" "$TREE_CAPTURE" "$SYMBOL_CAPTURE"
cargo run --offline --manifest-path "$DUMPER/Cargo.toml" -- "$RELATIONS_CAPTURE"
```

The Rust producer verifies the original input digests before projecting the tree and symbol captures. Each package run consumes its own case directory. Neither reference executable nor a sibling package's fixture is required to run the package checks.

## Source selection and scope

The fast `pool` fork (`89d13a19eeacba130d334fb9e73838c21a377441`), `window-seed` (`ce5eb8c188ee9b9c0368a556c11e8013fe8749f0`) and `5e10c3cbd` share the complete relations source tree `737558092e2c7aaef1678f5bd9faeaedf5905e05`. The target catalog incorporates the subsequent annotation-evaluation relation, expansion coverage, node-column metadata and optional-capability checks from the signed build-139 catalog. The `indent-region` and `mention` rows belong to their language packages. The package owns 78 declarations.

The build-139 lookup allocated its result vector on every call. The migrated catalog borrows static column slices. Its DHAT test brackets all 78 lookups and checks both the counted columns and the allocation count. The 39 N/4N subjects price seven cell methods, eighteen catalog methods (including seven form queries), six description methods and eight term methods. Historical timing label `cells_from_bits` exercises `Cells::decode`. Only table and symbols currently have the approved 2% qualification. Whole-engine CPU, wall time and peak heap are graded when the assembled engine is available.

### Original versus borrowed column lookup

The [external Rust caller](../../../../crates/domain/idiomatic-sh-ryo-relations/benches/archive/sources/compare-columns.rs.in) checks every ordered column spelling against the reference answer before timing. It repeatedly consumes the real returned vector or borrowed slice through `black_box`. Each of seven runs resolved the input names before timing, pinned one process to CPU 9 and traversed the chosen prefix 8,192 times. The reference and candidate arm order alternated. The table reports medians in nanoseconds per lookup.

| Original request sequence | Fast Python fork `5e10c3cbd` | Build 139 | Relations .7 `158683d868` |
|---|---:|---:|---:|
| First 256 of 1,024 | Unavailable | 26.987 | 0.966 |
| All 1,024 | Unavailable | 27.911 | 0.954 |
| First 252 shared requests | 27.017 | 26.830 | 0.967 |
| First 1,008 shared requests | 27.957 | 27.733 | 0.946 |
| All 1,011 shared requests | 28.762 | 28.372 | 0.953 |

The original Django run called `annotation-evaluation` 13 times. This relation postdates the Python fork. The shared comparison removes exactly those requests in all three arms and retains the order of the others. The full 1,024-call comparison uses the unmodified trace. This measurement prices one API operation. The separate I7 qualification uses the complete method suite. The assembled-program grades remain with the integration work orders.

To repeat the control, copy the linked `compare-columns.rs.in` to `src/main.rs` in each of three standalone Cargo packages. Declare an empty `original` feature. Set the `dictionary` dependency to package `idiomatic-sh-ryo-relations` at the selected checkout's actual crate path. Use `crates/ryo/crates/relations` on the two frozen references and `crates/ryo/crates/domain/idiomatic-sh-ryo-relations` on the candidate. Build the references with `cargo +1.100.0 build --release --offline --features original` and build the candidate with the same command without the feature. Invoke each executable with `CAPTURE common 252`, `CAPTURE common 1008`, and `CAPTURE common 1011`. The build-139 and candidate executables also accept `CAPTURE all 256` and `CAPTURE all 1024`. Each output row gives the scope, eligible calls, prefix length, iterations and total elapsed nanoseconds. `CAPTURE` is the package case directory.

### Reference method qualification

The [builder](../../../../tools/benchmark/benches/archive/growth.rs) exports the immutable build-139 `crates/ryo` tree from local Git, builds the [reference registrations](../../../../crates/domain/idiomatic-sh-ryo-relations/benches/archive/sources/growth_reference.rs.in) against its genuine relations and hosted-values crates and leaves the executable, client source and resolved Cargo lock in the requested scratch directory. The command in [build brief](brief.md) requires local Git history, cached dependencies and the pinned toolchains. The paired runner uses one worker and a single machine session. I7 requires three measurements for each method and comparison with any registered keyed limits. There is currently no `performance/relations` lock or approved absolute scaling ceiling for relations. Table and symbols have a separate 2% rule.

The original inputs keep exactly the 78 admitted relations and their columns in declaration order. The original `all()` still returns the full original 80-item catalog when that operation itself is measured. Most subjects call the corresponding original function. `promise_of` uses the original optional capability, and `decode` uses `from_bits`. `effective_extent` uses the two original node-table relations for the own and embedded cases and crosses each with both expansion settings. `symbol_meaning` combines original wordness, word-text and unknown-reason lookups into the four classifications. `host_cell_kind` invokes the original hosted-values conversion. The new `tree_reading` consolidates several executor branches with no single original catalog operation. Both sizes of this new operation are measured on the candidate. The output keeps those decisions separate from the real Django column-lookup control above and from the whole-engine grade.

## Per-operation qualification

The first run used the original 256/1,024 prefixes at `ef5f1f6d9c`. At 256 requests it omitted 220 of the 476 columns. The complete-catalog control at `ff5fb022eb` uses 554 requests to cover every column and one missing name in each of the 78 relations. It repeats that same block four times for 2,216 requests. Both arms consume the same names in declaration order. Both runs retain the immutable 1,024-call Django correctness replay. The control additionally includes the direct form-coverage implementation in `4b15321f7b`, so the two runs alone cannot attribute every timing difference to scheduling.

Each flat-cost column counts the observations in which the per-call elapsed median at 4N was at most its N value. These counts describe the observed slopes under an exploratory zero ceiling. The original reports retain that diagnostic’s verdicts. Package decisions use the matched reference comparisons and any registered limits. The last two columns name the frozen-reference checks that failed in both seven-pair blocks. A dash means all three reference checks passed. Tree reading is a new operation with no individual historical caller. Raw elapsed medians in Divan units, source revisions and sample counts are in the [paired measurements](growth-observations.json).

| Operation | Prefix flat /14 | Complete flat /14 | Prefix reference failures | Complete reference failures |
|---|---:|---:|---|---|
| `catalog_all` | 14 | 13 | — | — |
| `catalog_column_name` | 2 | 11 | — | — |
| `catalog_column_named` | 0 | 14 | — | — |
| `catalog_columns` | 14 | 14 | — | — |
| `catalog_host_cell_kind` | 13 | 8 | — | — |
| `catalog_kind` | 10 | 12 | — | — |
| `catalog_kinds` | 14 | 8 | — | — |
| `catalog_name` | 14 | 12 | — | — |
| `catalog_number_of` | 2 | 3 | — | — |
| `catalog_relation_named` | 0 | 3 | — | — |
| `catalog_relation_of` | 9 | 14 | — | — |
| `cells_diagnostic_id` | 1 | 9 | — | — |
| `cells_from_bits` | 12 | 12 | — | — |
| `cells_location` | 14 | 2 | — | — |
| `cells_node_file` | 12 | 11 | — | — |
| `cells_node_id` | 14 | 14 | — | — |
| `cells_node_position` | 12 | 10 | — | — |
| `cells_to_bits` | 14 | 13 | — | — |
| `description_class_of` | 14 | 13 | — | — |
| `description_folder_of` | 14 | 4 | — | — |
| `description_needs_notes` | 0 | 13 | — | — |
| `description_promise_of` | 13 | 11 | — | — |
| `description_provenance_of` | 14 | 11 | — | — |
| `description_vocabulary_of` | 0 | 10 | — | — |
| `form_covers_own_tree_for` | 14 | 12 | at-N, at-4N, growth | — |
| `form_effective_extent` | 5 | 13 | — | — |
| `form_fact_form` | 14 | 12 | — | — |
| `form_is_key` | 0 | 9 | — | at-N, at-4N |
| `form_key_columns` | 8 | 13 | — | — |
| `form_scope_of` | 1 | 0 | — | — |
| `form_tree_reading` | 0 | 7 | No predecessor | No predecessor |
| `terms_declared_terms` | 4 | 7 | — | — |
| `terms_is_term` | 2 | 0 | — | — |
| `terms_owner_of` | 13 | 12 | — | — |
| `terms_reason_name` | 14 | 13 | — | — |
| `terms_symbol_meaning` | 14 | 12 | — | — |
| `terms_term_symbol` | 13 | 11 | — | at-N, at-4N |
| `terms_unknown_symbol` | 5 | 14 | — | — |
| `terms_words_of` | 12 | 5 | — | — |

Both runs reported frozen-reference regressions. Separately, all fourteen slopes were nonpositive for 14 of 39 operations on the prefix and 5 of 39 on the complete control. The separate build-139 comparison for allocating column lookups and the zero-allocation assertion remain independently reproducible above. The whole-engine release budgets remain with .26 and .27.

A separate exact-input control compiled each arm’s `scheduled` helper. For every possible population size from 1 through 554 it checked that N visits every member, both arms visit the same inputs in the same order, and 4N repeats the entire N block four times. Repeating the truncated 256-column block did not reproduce the original 1,024 prefix for the 476-column population.

### Independent controls and review

Both arms ran rustc 1.100.0 (`0ef1bc386`) on Linux AArch64. Build 139 takes the relation in `effective_extent` and looks up the extent internally. The staged method accepts the already-known extent. The historical `columns` and `column_named` paths allocate a vector. The current catalog borrows its static row descriptor. Interpret their relative results as the cost of those real caller paths.

A positive control compared two binaries built against the same build-139 source, on the same complete 554/2,216 schedule. The candidate deliberately invoked the original allocating `columns` lookup four times per 4N input and once per N input. All 14 absolute observations rejected the slowdown (+297.82% to +324.43%). Both blocks failed the 4N reference and growth comparisons. The N reference comparison remained clear.

A Claude Code Opus review found four candidate operations which omitted the frozen arm’s input optimizer barrier. All candidate loops now pass the input reference through the same barrier as the historical adapter. The matching is visible in [candidate suites](../../../../crates/domain/idiomatic-sh-ryo-relations/benches/suites/) and the [frozen adapter](../../../../crates/domain/idiomatic-sh-ryo-relations/benches/archive/sources/growth_reference.rs.in). The complete study above predates this correction. The review also asked whether term conversion or the measurement loop explained its observed difference. A separately compiled six-vocabulary external caller produced the same seven AArch64 instructions on both libraries, with only lookup-table addresses relocated. The complete benchmark still showed a price difference, and its qualification remains open.

### Input preparation and the latest package run

The native procedure now copies the 554 eligible ordered inputs once before timing. A measured sample calls the actual operation on that same block once or four times. Four separately compiled input helpers (frozen and candidate, before and after) yielded the identical series for all 554 possible population sizes at both N and 4N. A real induced slowdown using these prepared inputs called build-139 `columns` three additional times per 4N request. Both seven-pair blocks rejected its 4N price and its growth. All fourteen candidate scaling observations were above +302%. Its N price also separated in this control, so the evidence for the planted defect is the additional measured 4N work.

A separate same-executable control ran all 38 historical methods with a byte-identical build-139 executable on both arms (SHA-256 `7d1c0e86de3f3da890855cc99c50508bc5c0677b7afa07f984aeb47af3c1accd`). No relative check regressed. Only 4 of the 38 methods had fourteen nonpositive scaling observations. For frozen `catalog_number_of`, all fourteen slopes were positive. The other 33 had mixed signs. A mixed result alone cannot establish a change in the implementation.

The following table compares the prepared-block study (`712fe4181d`) with the codec and class-dispatch update (`87f5356d21`). Both use the same original toolchain, linker, source and native executable. Four frozen-reference checks failed on that revision. The zero-ceiling diagnostic recorded 28 mixed results and zero operations with fourteen positive slopes. The columns use the same notation as the preceding table.

| Operation | Prepared flat /14 | Updated flat /14 | Prepared reference failures | Updated reference failures |
|---|---:|---:|---|---|
| `catalog_all` | 8 | 14 | — | — |
| `catalog_column_name` | 8 | 8 | — | — |
| `catalog_column_named` | 14 | 14 | — | — |
| `catalog_columns` | 14 | 14 | — | — |
| `catalog_host_cell_kind` | 14 | 14 | — | — |
| `catalog_kind` | 10 | 11 | — | — |
| `catalog_kinds` | 11 | 14 | — | — |
| `catalog_name` | 9 | 11 | — | — |
| `catalog_number_of` | 14 | 13 | — | — |
| `catalog_relation_named` | 6 | 1 | — | — |
| `catalog_relation_of` | 14 | 14 | — | — |
| `cells_diagnostic_id` | 13 | 11 | — | — |
| `cells_from_bits` | 4 | 10 | at-N, at-4N | — |
| `cells_location` | 7 | 2 | — | — |
| `cells_node_file` | 13 | 14 | — | — |
| `cells_node_id` | 14 | 13 | — | — |
| `cells_node_position` | 14 | 13 | — | — |
| `cells_to_bits` | 14 | 13 | at-4N | at-N, at-4N |
| `description_class_of` | 3 | 12 | at-N, at-4N | — |
| `description_folder_of` | 14 | 12 | — | — |
| `description_needs_notes` | 10 | 13 | — | — |
| `description_promise_of` | 14 | 14 | — | — |
| `description_provenance_of` | 14 | 14 | — | — |
| `description_vocabulary_of` | 11 | 13 | — | — |
| `form_covers_own_tree_for` | 1 | 2 | — | — |
| `form_effective_extent` | 13 | 14 | — | — |
| `form_fact_form` | 13 | 12 | — | — |
| `form_is_key` | 3 | 10 | — | — |
| `form_key_columns` | 4 | 2 | — | — |
| `form_scope_of` | 3 | 3 | — | — |
| `form_tree_reading` | 11 | 9 | No predecessor | No predecessor |
| `terms_declared_terms` | 5 | 2 | — | — |
| `terms_is_term` | 5 | 7 | — | — |
| `terms_owner_of` | 10 | 14 | — | — |
| `terms_reason_name` | 13 | 13 | — | — |
| `terms_symbol_meaning` | 10 | 12 | — | at-N, at-4N |
| `terms_term_symbol` | 13 | 12 | — | — |
| `terms_unknown_symbol` | 13 | 13 | — | — |
| `terms_words_of` | 1 | 2 | — | — |

The remaining relative checks on the updated run are the cell encoder and symbol meaning, at both N and 4N. In separately compiled external callers of the build-139 and current libraries, the cell encoder emitted the same 25 ARM64 instruction words byte for byte. The decoder emitted the same 35 instruction words. The updated benchmark nonetheless reports an encoder price difference. These external code comparisons establish the compiled operation in that caller only. The complete native result above remains the package verdict.

### Final catalog and vocabulary comparison

At `2deadf8ee5` the matched method comparison cleared all 114 requirements: 38 original methods, each judged at N, at 4N, and on growth with a slower 4N. All 39 candidate operations produced the three I7 measurements. The new `form_tree_reading` has no direct build-139 predecessor. No numerical relations lock has been registered.

The six term declarations supply both directions of the stable word mapping. Each member owns its public variants, existing spelling and private wire ordinals. The generated reverse lookup reads that spelling directly. At N, the two blocks’ candidate minima for `terms_symbol_meaning` were 1.442 and 1.442 ns per call. Their frozen maxima were 2.659 and 2.468. At 4N the candidate minima were 1.439 and 1.439, against frozen maxima of 2.707 and 2.463. The independent fixture checks all 53 original word IDs and spellings.

Catalog names use one ordered table of borrowed descriptors. The declarations generate each position at compile time and keep each spelling with its length. Both size comparisons passed. For `description_needs_notes`, each relation’s own declaration determines membership. Only three of the 78 admitted relations request notes. The AArch64 external loop no longer branches on that membership. At 4N the candidate minima were 0.681 and 0.682 ns per call, against frozen maxima of 0.951 and 0.954. Moving one member in and another out preserves the count of three but fails the original-membership test.

The exploratory flat-cost count on this same run was 13 subjects with fourteen nonpositive observations, 25 with mixed signs and one (`catalog_relation_named`) with fourteen positive observations. Re-evaluating the same raw durations at a hypothetical 2% gives 35 of 39 subjects within that allowance on every pair. On the byte-identical frozen control it gives 34 of 38. Neither calculation establishes a numerical limit for relations. The package’s I8 and I9 observer receipts and the assembled program’s budgets have their own evidence.

### Ordered relation-name search

A clean integrated checkout at `75b2121f24` reproduced a price difference for `catalog_relation_named`. Its median across fourteen N pairs was 25.135 ns per lookup against 23.574 ns for build 139. At 4N it was 25.226 ns against 23.698 ns. Both blocks flagged both sizes. Every other matched check passed in that run.

The ordered scan at `4b18ae7741` reads borrowed descriptors directly from one static array and resolves the first matching position in the catalog. Both arrays come from the same declarations, and Rust checks their lengths agree. This removes the call to `Catalog::name` at every scan position. The N medians were 22.554 ns per lookup against 22.798 ns for build 139. At 4N they were 22.435 ns against 22.917 ns. All 114 frozen comparisons passed in this run. An alternative matcher used compiler-selected dispatch at about 3.9 ns per call. The shipped scan keeps the declaration order required by REQ-RELATIONS-2.

The isolated allocation test at `4b55dbffc8` also resolves every admitted spelling and a missing name and observes zero new heap blocks. The catalog contract accepts the exact spelling borrowed from a caller-owned string and rejects case, length and byte differences.
