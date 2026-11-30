# Adversarial review: languages/* (bead ryo-fmx3.1.13.23.4.72, 28 Nov)

Reviewer: fresh, wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv,
table/spike.md, and the listings this one names (outbound/language api.txt and its adversarial review, store api.txt,
table api.txt, symbols api.txt, relations `Rows`, operators `Demand`, inbound/lint and edges/sdk `Languages`). Code at
TIP 2a207464c through `git show|grep` only: the nine `lib.rs`, `inbound/contracts/{parse,walk}/contract.rs`,
`walk/fillers.rs`, every `node_table::` call and `dyn Rows<` in `languages/*`, python `fixtures/walking.rs`,
`Cargo.toml`, `node/types.rs`, `model/names/service.rs`, typescript `syntax/reading.rs`, go
`tests/{routes,numbered,conformance}.rs` and `benchmarks/provider/bench.rs`; language `node_table/service.rs` (names),
`fillers/types.rs`; executor `check_session/{linked,source}.rs`. Checks before: quotes 1,594/0, types 578/0, graph 21/0.

## Blocking

**A1. The tree calls the nine make have no line, so "same calls, moved type" (sheet 5c, row 33) is false.** Of the 32
`node_table::` functions the nine call at the tip, 14 are on neither `FileTree`/`FileTreeWriter` (store api.txt:88-112)
nor `TreeRead`/`TreeWrite` (table api.txt:57-73): `syntax_error_count` (10 calls; the `completeness` answer of seven
`fillers.rs`, e.g. css fillers.rs:171), `property_of` (8; html, python, typescript), `ordinal_of` (7),
`diagnose_with_metadata` (2; `diagnose` is listed), `set_syntax_acceptance` (6), `is_token` (4), `decoded_of` (4),
`embed` (2), `decoded_token` (2), `own_end`, `node_property_fmt`, `kinds_present`, `enter_unlocated_node` (html
output.rs:39), `classify_written_fields` (go contract.rs:80). Row 33's own walker needs three of them (python
walk.rs:114 `set_syntax_acceptance`, :32/:53 `diagnose_with_metadata`, embedded.rs:121 `embed`). The outbound/language
review (L5) listed nine; the five it missed are `syntax_error_count`, `property_of`, `kinds_present`,
`enter_unlocated_node`, `classify_written_fields`. Fix: sheet 5c and row 33 now list all 14 and say the walkers cannot
be written until the store lists them as inherent, concrete calls (Needs other sheets).

**A2. `Fillers::File<'f>: Send` cannot hold for any language under the store's `FileTree`.** The language listing keeps
`type File<'f>: Send` (api.txt:38; tip fillers/types.rs:159), and every language's view holds the tree by reference
(python `pub(crate) table: &'f NodeTable,` node/types.rs:51; go file_view/types.rs:18). `&FileTree` is `Send` only if
`FileTree: Sync`; the store listing (api.txt:15) declares `FileTree` and `FileTreeWriter` NOT `Send` with the pooled
tables, and gives no `Sync`. The tip's `NodeTable` holds no `Rc`/`Cell` (node_table/types.rs) and is `Send + Sync`. Fix:
sheet 5c states the requirement; the store must declare `FileTree: Send + Sync` (plain columns, as `NodeTable`), or the
language listing drops the bound (Needs other sheets).

**A3. Python's walk fixtures could not be written as drafted (api.txt:93-100).** `WalkRequest` now carries `fixed:
&FixedIds` (language api.txt:161), but `walked`/`walked_structured` took no `FixedIds` and `walk_words` answered a
`Dictionary` alone; a `Dictionary` is made only by `FrozenDictionary::layer` (symbols api.txt:27), which the language
crate does not re-export; `walked_rows` must pass a `&Demand` (no `Whole`: `Demand::Columns(ColumnSet)` of every column)
and a `&mut dyn TableFill`, and `ColumnSet`/`ColumnNumber` are not re-exported either. Fix (applied): `walk_words ->
Result<(Dictionary, FixedIds), FixedNamesError>` (reserves the language's checked fixed names in a fresh layer, as
`base_words` does today, walking.rs:354), `walked`/`walked_structured` take `&FixedIds`, `walked_rows` states its demand
and its own collecting `TableFill`. The re-exports are Needs other sheets.

**A4. "(the generated code, no hand edits)" (sheet 5c) is false; the per-row `dyn` stays unless hand code changes.**
Each language implements `Fillers` by hand, through local `written!`/`keyed!`/`absent!` macros in its `walk/fillers.rs`
(19 lines `rows: &mut dyn Rows<..>`, e.g. go fillers.rs:24), and python has 26 helpers taking `&mut dyn Rows<..>`
(`binding_facts` 8, `keyed_rows` 6, `lexical_facts` 6, relation items 4, parse/readers 2; e.g.
binding_facts/service.rs:68). A trait method declared with `&mut impl Rows<Row>` cannot be implemented with `&mut dyn`,
so the nine macros must be edited; the 26 helpers would still compile (a generic `&mut R` coerces to `&mut dyn`),
keeping a `dyn` call per row in the fills of rows 31 and 44. Fix (applied): 5c names the 45 lines and makes them generic
in the same landing; the CROSSED line says "per row: nothing" only with that edit.

**A5. The test kit the nine call has no lines, so "conformance, routes carried; allocation restored" (section 6) has no
interface.** `routes_frozen(&linked, ManifestDir, "go")` (go tests/routes.rs:6, all nine), `ManifestDir` (18 uses), the
restored `allocations_of_linked(&linked, ManifestDir)` (main sdk contract.rs:217), and about 60 more kit names the nine
import (`Expected` 68, `expected_rows` 41, `file`/`span`/`node`/`name`/`number`, `Unfilled` 27, `ManifestExpected` 10,
`Unshown`, `project`, `read_project`, `Walked`, `Collect`, `Oracle`, the `<Relation>ExpectedRow` family, `grown`,
`GrowthReport`, `GrowthFault`) are absent from the language listing, which has only `contract::{conformance,
ConfiguredFixture, Fixtures}` and a module line. Fix: section 6 marks the rows; Needs other sheets.

## Not blocking (applied)

- N1. Stale: the SDK sheet is written (`ryo::linter::Languages = ryo_language::Languages`, sdk api.txt:93) and lint
  takes `languages: ryo_language::Languages` (lint api.txt:39), not `Vec<LanguageConnection>`. Section 5 and 8
  corrected; the three linter benchmarks compile unchanged against that tuple struct.
- N2. Python's optional `ryo_relations` (Cargo.toml:35, :60) is named by no source file (`git grep ryo_relations` finds
  only Cargo.toml). It goes in the landing; otherwise `IMPORTS: language` is false for python's `fixtures` build.
- N3. No default bodies (language listing): each language writes `named_declarations` (all nine `&[]`), `uses_project`
  (eight `false`, python `true`) and `source_words` (go, html, css, json, markdown, toml `None`). Sheet 5b lists them.
- N4. More drift between the two copies than `uses_project`: css, json, markdown, toml's walks answer `Reads` for an
  explicit path where their `ParseContract::recognizes_explicit` answers `Declines` (css walk contract.rs:66, parse
  :35); python's and rust's `capabilities` differ (parse: a static list, walk: derived from fills plus its own). The
  engine reads the parse copy only for `recognition` of a non-explicit path (linked.rs:46) and never its `capabilities`;
  the conformance kit walks with `explicit: true` (walked.rs:91). The walk's answers are kept; stated in 5b.
- N5. `DictionaryUseCase::text` answers bytes; typescript's `Interner::text_of`/`push_name` (reading.rs:107, :124) and
  python's `name_word` check (names/service.rs:183) and `keyed_rows` (:96) take `&str` today. They compare and build as
  bytes; a `from_utf8` per name would be a new per-cell cost (the spike's lesson). Stated in 5c.
- N6. `facts::fixed(words, handle)` (python names/service.rs:218) becomes `ryo_language::fixed(file.fixed, handle)`:
  python's `PythonFile` keeps the request's `&FixedIds`. Stated in 5c.
- N7. The go provider bench afterwards needs a `FileTree`, a `Symbols`, a `Dictionary` and `FixedIds` from
  `WalkEngine::fixed_ids`; section 8 says so. Python's README documents the crate-root `walk()` (README.md:14): it
  changes with decision 2.

## Performance (every live row touching languages/*, traced through the drafted interface)

| Row | Path | Crossings | Verdict |
|---|---|---|---|
| 3 | plan `Demand` -> `FactSource::fill` -> `Fillers::<relation>` -> `FillItem::fill(.., &Demand, ..)` | per relation per file | survives (language ADV added `&Demand` to `FillItem::fill`); the body tests the demand once per fill, never per row; the collector hands undemanded columns empty |
| 4 | `WalkEngine::uses_project()` once at load; python's walk answers `true` | per request | survives; the executor reads the parse copy's `true` today (linked.rs:38), the walk's default is `false`: the move must carry it |
| 5 | `NumberedReader::visit` per file; `FactSource::fill` per relation; `TableFill::column` per column | file; relation; column (each one `dyn`) | survives; per row nothing only after A4's 45 lines are generic |
| 12 | `fill` at most once per relation per file, on first read | per relation | survives (added to section 7; it was missing) |
| 24 | the language's `File` view built once per file, lent to every fill | per file | survives, if A2 is settled (the view holds `&FileTree`) |
| 31, 44 | python's binding and name facts as fills | per row inside python | survives; a `dyn` per row stays in `binding_facts` until A4 |
| 33 | python's walker writes the tree in one pass through `FileTreeWriter`, concrete | per node, static | **cannot be built as drafted (A1)**; survives once the store lists the calls as inherent methods, never `dyn` |
| 37 | per-worker `Scratch`, tree cleared per file, column buffers from the sink's pool | per worker | survives with the language listing's pooled column (its L1, Needs other sheets there) |
| 39 | each text cell interned into the worker's layer (no per-file words, no translation cache) | per text cell, concrete | at risk, unmeasured: the per-file table was small and translated once per column; a worker-wide layer is larger. Done-when added: Django instructions at build 139 or better with the change |
| 45 | rule text in the language's bench folder | none | survives |

Nothing in the drafted languages surface is built per cell; the per-cell paths (tree reads, `intern`) are concrete calls
on concrete types, and must stay so (spike: `dyn` on `cell`/`at` would cost +0.28% fastapi, +0.67% dagster).

## Needs other sheets (not edited here)

- outbound/store: `FileTree`/`FileTreeWriter` list A1's 14 calls as inherent, concrete methods (and `KindsPresent` if
  `kinds_present` stays public), and declare `FileTree: Send + Sync` (A2).
- outbound/language (under review now: listed, not edited): re-export `ryo_symbols::FrozenDictionary`,
  `ryo_operators::ColumnSet` and `ryo_table::ColumnNumber` (A3; the go and python benches need them too); list the
  `contract` kit's items the nine name, among them `routes_frozen`, `ManifestDir` and the restored
  `allocations_of_linked(&LanguageConnection, ManifestDir)` (A5); keep or drop `Fillers::File<'f>: Send` with the store
  (A2); a generic `fixed_ids::<W: Fillers>(&mut Dictionary)` would let the python fixture and `NumberedWalk` share one
  reservation instead of two (optional).
- domain/table: if the tree half stays the table's, `TreeRead`/`TreeWrite` gain A1's calls instead of the store.
- ledger.tsv: the sheet column of the rows section 11 names (unchanged from the revision).

## Checks after the fixes

check-quotes 1,609 quotes, 0 failures (15 new quotes in sheet.md, each matched against `git show`); check-types 578
types, 0 defined twice, none named and defined nowhere; check-graph 21 sheets, 0 failures. The outbound/language sheet
was not edited.
