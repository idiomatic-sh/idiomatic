# domain/relations: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.144)

Brief: `briefs/rereview.md`. I read the checklist, PATTERN.md, mechanisms.md (M8), checks/review-prechecks.md, dataflow.md
(D5, D13, D14, D17), leaks.md (items 1-6, 31), gate-outcome.md, stub-compile.md, tm-entries.md and tm-violations.md, plus this
crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv and tests.tsv. Code was read with git, read-only, at 2a207464c.

Scripts: every check in `checks/` was run on a scratch copy of the contracts folder, deleted afterwards, so the shared
generated files were not rewritten: check-plain, check-types, check-quotes, check-graph, check-di, check-files,
check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. Before the fixes, three lines were
this crate's: check-files `moves.tsv:244` and `:280`, and check-workorders `brief.md:64`. After the fixes no script prints a
line for this crate. The other lines they print belong to other crates (execute, operators, ryoql, programs, scheduler, cli),
which other reviewers are editing at the same time.

Not run, as the brief says: `stub-workspace.py` and cargo. I judged A4, A5, B4, I5 and K3 from the last stub-compile.md
result and from reading the listing. That result is the 29 Nov re-run after the describe drop: 0 errors, 0 warnings, probe
included. It was recorded at 01:39. The listing has changed since then: LEAK added `tree_reading`/`TreeReading`, and this
review changed `UnknownName`'s fields, the `relation_row!` path and the `description::types` paths. So the reconcile pass
owes one re-run.

## A1..L4

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt `# USE CASES` :46, `# PORTS`, `# FACTORIES`, `# NO LONGER PUBLIC` | none | PASS |
| A2 use cases one trait each, nothing else public but reachable types | PASS: a domain crate's offered contract is its concept interfaces, which have several methods (PATTERN.md section 2, `Lookup { count, find, text }`). `use-case-methods` matches `{"kind": "use-case"}` only (tm-rules.md:187). The public types outside this crate's own signatures (the review-B1 names, `UnknownName`, `NamePlace`, the word sets, `NO_*`, `UNLOCATED`) are shared vocabulary that other listings name (outbound/language, plan, programs, ryoql, validate, lint, sdk), as sheet section 1 records | none | PASS |
| A3 ports declared by their user or a named shared crate | PASS: `RelationsItem` and `Term` are implemented here. `RowWriter`/`Rows` name the catalog's row types, so they sit here (sheet decision 1). outbound/language implements them | none | PASS |
| A4 an implementer has everything public | FAIL: api.txt :288 `UnknownName { .. }`. The stub writes it opaque (`{ _private: () }`), so no language can build the `&'static [UnknownName]` its walk declares (outbound/language api.txt names it; tip `language/.../reading_test.rs:44` builds one) | its two fields listed: `{ pub reason: UnknownReason, pub text: ReasonName }` (tip `terms/types.rs:42-47`) | PASS by reading; stub re-run owed |
| A5 everything else private, with a reason | PASS: 52 `-- SURFACE private:` lines with reasons; stub-compile.md writes them as `pub(crate)` | `relation_row!`'s private line now says `form::service` | PASS on record |
| A6 one factory per adapter, edges call factories | PASS: four unit services built by `Default`; no factory function | none | PASS |
| A7 built API equals api.txt | PASS: brief DONE WHEN line 1, `listing-diff.py` | removed the "rustdoc JSON may stand in" alternative (I4) | PASS |
| B1 no `Option` | PASS (check-plain) | none | PASS |
| B2 no bare primitives | PASS (check-plain) | none | PASS |
| B3 one definition per concept | PASS (check-types: nothing of ryo_relations) | none | PASS |
| B4 enums list variants, structs fields | FAIL: `UnknownName { .. }` (api.txt :288) | fields listed (A4) | PASS by reading; stub re-run owed |
| B5 no layout word | PASS: no `Vec<u64>`, rows or slots in a signature. `Words: AsRef<[CellWord]>` is the item's encoding on a sealed port (sheet 9) | none | PASS |
| C1 long-lived deps through `new` | PASS: none; unit services | none | PASS |
| C2 no store in a method | PASS (check-di) | none | PASS |
| C3 methods take what they act on | PASS: each method takes a `Relation`, `Column`, `Symbol`, cell or word block | none | PASS |
| C4 generics, env trait past three | PASS: nothing is injected | none | PASS |
| C5 `dyn` only once per call/file | PASS: no `dyn` on the listing | none | PASS |
| C6 only edges name concrete types | PASS for this crate: it names no other crate's implementation | none | PASS |
| C7 fixtures in a few lines; a test through fakes | PASS: `row_writer/fixtures.rs` (list sink) and `fixtures/contract.rs`, tests.tsv row "row_writer contract cases" | none | PASS |
| D1 spec matches namespace | PASS: `domain-relations`, `idiomatic.arch/domain` (tm-entries.md:48) | none | PASS |
| D2 destinations named by primitive | FAIL: moves.tsv :244 `indent_region.rs` and :280 `mention.rs` are module files with no item directory beside them. The sheet's 5t tree still showed 80 items, `Holds` and item `summary` | rows 244 and 280 are `left-behind` (the relations leave for their languages). The 5t tree is redrawn: 78 items, `form/`, `description/types.rs`, `TreeReading` | PASS (check-files) |
| D3 one trait per concept, no I/O | PASS: interface.rs + service.rs per concept; `row_writer` is a contract with no service | `form/` follows the same shape | PASS |
| D4 file length, no catch-all names | FAIL: summing the moves.tsv ranges puts about 718 lines in `catalog/service.rs` (the tip's `relations/service.rs` and `catalog/service.rs`, `relation_row!`, `hosted::kind_of`) and about 440 in `catalog/types.rs`. `file-length` allows 400 (tm-rules.md:488) | added the crate-private concept `form/` (`pub(crate) trait Form`, `FormService`): the tip's `domain/catalog/` mechanics (`declared_lookups!`, extent and coverage, `relation_row!`) plus `is_key` and `tree_reading`, about 370 lines. `CatalogService` calls it for seven methods. `catalog/service.rs` is now about 340 lines. The 12 review-B1 names moved to `description/types.rs`, leaving `catalog/types.rs` at about 350. No public line changed except those 12 definition paths; the flat paths are the same. Precedent: application/screen sheet 5x | PASS by sizes (estimates from ranges) |
| D5 imports | PASS (check-graph; IMPORTS table, tree = MAY IMPORT) | none | PASS |
| E1 no open tm-violations row | PASS: V7 FIXED (tm-violations.md:87) | none | PASS |
| E2 crate and spec entries | PASS: tm-entries.md:47-48 | none | PASS |
| E3 hard-coded old paths re-pointed | PASS: tm-entries.md:50 (catalog-lists-every-item), 242 (grammar), 234 (no-default-trait-methods) | none | PASS |
| E4 new rules drafted | FAIL: `test-only-features` (tm-entries.md:388) lists only `idiomatic-sh-ryo-store/crossings` and `idiomatic-sh-ryo-table/fixtures`, not this crate's `fixtures` feature (row_writer sink and contract cases) | brief item 6 states it; the entry is not this crate's file | FAIL until reconcile (Needs other crates 1) |
| F1 gains name a listing item | PASS: sheet 7, rows 3, 4, 7, 12, 24, 31, 39, 44, 45, each pointing at `scope_of`, `FactForm`, `NodeExtent`, `FilledKey`, `columns` | none | PASS |
| F2 hot data stays in the store | PASS: no store; the per-cell calls (`symbol_meaning`, `is_term`, `to_bits`) are unit-service `match`es with no allocation | none | PASS |
| F3 allocation/crossing tests | PASS: tests.tsv `columns_answer_a_static_slice` (counting allocator) | count over 78 | PASS |
| F4 PERF TO HOLD | PASS: brief item 5 names the five cells, the bar-cell rule, G1 +0.2% and "none of its own" | none | PASS |
| G1 benchmarks still build | PASS: sheet 8, python `fillers` bench names `Relation`/`Column`, unchanged | none | PASS |
| G2 stderr keys and events | PASS: the crate emits none | none | PASS |
| H1 Owns is one thing, no "and" | FAIL: sheet section 1 "which relations exist, their columns, what each column holds, and what each relation declares" | "The relation catalog: what each relation declares, down to the words and typed cells its rows are written in." (sheet 1, summary) | PASS |
| H2 levers change inside the crate | PASS: static `columns` and the derived `is_key` are both here | none | PASS |
| I1 no open choice; DONE WHEN commands | FAIL. Script: brief.md:64, prose line "price-root-split.py by crate ...". Read: `tree_reading` (api.txt :66) had no moves row (the builder would have to invent its body); 78 item `constants.rs` rows and :77 still said `summary`/`Holds` move; `TreeReading` had no row | the gate line is now a `for p in ...; do PRICE_BY_CRATE=1 ... price-root-split.py $(git rev-parse HEAD) ...` command with its expected result. `tree_reading` is stated as one `match` (moves new row `form/service.rs`, api.txt tag, brief item 1). The constants rows and :77 now say `summary`/`Holds` are dropped. `TreeReading` is added to the types row | PASS (check-workorders) |
| I2 moves cover every file | PASS (coverage.py: nothing of this crate) | 4 new rows (`form.rs`, `form/interface.rs`, `form/service.rs`, `CatalogService`); 8 destinations changed | PASS |
| I3 tests carried; contract tests | FAIL: no test for `tree_reading` (LEAK 29 Nov) | new row `tree_reading_names_the_six_relations_the_engine_reads_from_the_tree` | PASS |
| I4 DONE WHEN runs as written | FAIL: "prints 81 (80 items + interface.rs)" and "(81 item rows ...)" are wrong after LEAK (79); the listing-diff line offered an alternative | 79 and 79; alternative removed; gate line is a command (I1) | PASS |
| I5 contracts compile together | PASS on record (stub-compile.md: 0 errors, 0 warnings, 29 Nov) | none here | PASS on record; re-run owed (listing changed) |
| J1 quotes match | PASS (check-quotes) | none | PASS |
| J2 ledger | PASS (check-ledger) | none | PASS |
| J3 summary matches listing | FAIL: summary showed `Description::summary -> Holds`, "18 in all"/"10 in all", no `tree_reading`, "describe and the SDK read the words", "29 items" private, 80/81 item tests. brief counts 454 moves / 121 tests / 388 public lines; api.txt family lines said 80; sheet 11 said the path form was "not decided" | summary rewritten on those lines; brief counts 466 / 123 / 399 = 342 + 33 + 24, 52 private; api.txt family lines tagged 78; sheet 5w, 6 and 11 corrected | PASS |
| K1 nodes and edges match listing | PASS: dataflow.dot n168-n180: four interfaces, four services (implements + calls), ports `RelationsItem`, `RowWriter`, `Rows`, `Term`, private body implementing the three | none (`form/` is crate-private: no node) | PASS |
| K2 dataflow.py | PASS: no failure names ryo_relations (`Description` reached, D17) | none | PASS |
| K3 composition probe | PASS on record (stub-compile.md section 1) | none here | PASS on record; re-run owed |
| L1 no language concept | PASS (leaks.py 0) | one brief line I wrote named the two relations, and leaks.py caught it. Reworded | PASS |
| L2 no rule concept | PASS (leaks.py) | none | PASS |
| L3 relations declared via the language contract | PASS: the 78 shared relations are the catalog's own (leaks.md "Not leaks, by design"). `tree_reading` matches `Relation` variants in the catalog, never strings | none | PASS |
| L4 benchmark packs only under tools/ | PASS (leaks.py, check-graph) | none | PASS |

Fails before: A4, B4, D2, D4, E4, H1, I1, I3, I4, J3 (10). Fails after: E4, waiting on another file (tm-entries.md).
A4, B4, D4 (by estimate), I5 and K3 also wait on the reconcile's stub compile and probe.

## Needs other crates (for the reconcile pass)

1. **tm-entries.md section 6:** `test-only-features` params gain `idiomatic-sh-ryo-relations/fixtures`. The
   `domain-relations` description should also name the crate-private `form/` and `description/types.rs`. Its params are unchanged.
2. **Stub compile and probe:** re-run `checks/stub-workspace.py` and the cold check. relations changed in three ways: `UnknownName`'s
   fields, the private `relation_row!` at `form::service`, and twelve definition paths under `description::types` (flat
   re-exports unchanged). `tree_reading`/`TreeReading` (LEAK) has no recorded compile yet.
3. **Crate map:** moves.tsv changed (four new rows, eight destinations, two rows left behind), so
   `checks/crate-map-from-moves.py` must be re-run before any `PRICE_BY_CRATE=1` split (gate-nocopy.md G1 step 3).
4. **languages:** this crate now leaves behind the two module files
   `collections/relations/indent_region.rs` and `mention.rs` (moves 244, 280). languages/moves.tsv carries only their item,
   test and constants files (1088-1093). The languages sheet should say which of its module files declares each relation
   (its own `mod` lines).

## Owner questions

None. The one structural change, the crate-private `form/`, is the same move application/screen sheet 5x made for the same
file-length rule. It changes no public line, and the brief allows it ("nothing left to the builder", PATTERN.md section 2).
