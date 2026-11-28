# Adversarial review: outbound/language (bead ryo-fmx3.1.13.23.4.62, 28 Nov)
Reviewer: fresh, wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv,
table/spike.md, and the listings this one names (table api.txt and its adversarial review, store api.txt, symbols
api.txt, relations api.txt and its adversarial review, operators api.txt 206-265, languages api.txt). Code at TIP
2a207464c through `git show|grep` only: language `walk/{interface,numbered}.rs`, `fillers/types.rs`, `facts/{types,
service}.rs`, `parse/named.rs`, `node_table/service.rs` (names), `notes/service.rs`; executor `reader_run/packet.rs`
100-300, `check_session.rs` 925-950 and 1600-1660, `check_session/linked.rs`; SDK `resources/languages.rs`; every
`languages::<name>` path and every `dyn Rows<` in the nine languages. Checks before: quotes 1,529/0, types 572/0,
graph 21/0.

## Blocking
**L1. By-value columns lose today's zero-allocation fill (rows 24, 25, 37).** api.txt:106 (before) and sheet 5d said
the language "gathers each column in its own reused buffer" and copies it out; the table listing has since taken
`TableFill::column(&mut self, Vec<CellWord>)` (table adversarial N3). Today the executor reuses one set of buffers per
relation across files (`self.spare.borrow_mut().remove(&slot)`, packet.rs:231; `column.0.clear()`, :232), so a fill
allocates nothing in steady state. A column handed away by value must be rebuilt from `Vec::new()`: an allocation plus
growth reallocations per column, per relation, per file, against row 37's -67 to -73% allocation counts.
Fix: applied in the sheet (5d, rows 24/39 marked) and api.txt (`FactSource::fill` tag); the sink must lend each
column's buffer from the store's pool: one object-safe call per column on `TableFill` (Needs other sheets). A proof
row is added: the restored allocation test fills two files and the second allocates no column.

**L2. The language kept a dictionary it clears per file, so row 39's translation stays.** api.txt:103 (before)
`NumberedFile.fact_words: &mut ryo_symbols::Dictionary`: the reader's own words, cleared per file
(`clear_words(fact_words);`, numbered.rs:128). Ids from a layer cleared per file mean nothing after the file, so the run
still translates them (the `base_word_sym`/`own` cache, packet.rs:104-120), while sheet 5d and row 39 claimed the
translation gone. Fix (applied): `fact_words` removed; the caller's per-worker layer is the one passed to `fill`,
`named`, `render`; the language clears no dictionary.

**L3. Fixed names: no successor, and place + 1 breaks in a shared dictionary.** Python calls `facts::fixed(words,
handle)` (names/service.rs:218), which answers place + 1 (facts/service.rs:33) with no lookup. The draft listed no
`fixed`, and in one run dictionary for nine languages place + 1 holds for one language at most. Fix (applied, under
symbols decision 3 (A)): `WalkEngine::fixed_ids(&self, &mut Dictionary) -> FixedIds` (once per language before the
freeze), `FixedIds(pub Box<[TextId]>)`, `WalkRequest.fixed: &FixedIds` (lent per file), `ryo_language::fixed(&FixedIds,
FixedWord) -> TextId` (one index). Under (B) the tip's `fixed(&FileWords, FixedWord)` stays.

**L4. Names the nine languages write were missing; IMPORTS: language does not hold.** Matching all 447
`languages::<path>` uses at the tip (299 first names) against the listing left 136 absent. Beyond the relation family
and owner renames: `syntax_error_rows` (all nine call it; go syntax_error/item.rs:19), `ReportText` (43 paths;
`Rows::partial` takes it), the catalog's value enums (`Flag` 88, `DeclarationKind` 34, `DependencyOrigin` 30, ...),
`node_id`, `all` (the go and python benches), the tree words relations holds (its adv A2), `RenderContext`,
symbols' `InternUseCase`/`DictionaryUseCase`/`TextId`/`TextBytes` (without which `intern` and `text` on the layer do
not resolve), and `Noted`, which the draft made private although `has_noted_words` returns it and rust names it
(declarations/service.rs:301). Fix (applied): `syntax_error_rows` and `fixed` in section 2; 41 re-exports in 4b, one
per line so check-types resolves each; `Noted` kept; renames listed as a comment.

**L5. The tree calls the walkers make have no line anywhere (decision 2 (b) cannot be built).** `TreeRead`/`TreeWrite`
and the store's `FileTree`/`FileTreeWriter` lack `is_token` (31 call lines in the nine), `decoded_of` (11),
`ordinal_of` (7), `set_syntax_acceptance` (6), `own_end`, `embed`, `decoded_token` (3 each),
`diagnose_with_metadata`, `node_property_fmt` (2 each), a diagnostics read (`syntax_error_rows` reads
`table.0.diagnostics`, facts/service.rs:323), and `kind_codes` (this crate's adapter). Not fixable here: the tree is the
store's (Needs other sheets). Recorded in sheet 5d and decision 2.

**L6. `FileRows` had no successor for its rows (a half-way state).** api.txt:138 (before): "shape not drafted". Fix
(applied): `Fillers::named` and `FactSource::named` take one `NamedRequest` (now `relation`, not a slice) and a
`&mut dyn TableFill`, answer `Result<FileRows, WalkError>`; the caller calls once per named relation.

## Performance (every live row naming this crate or languages/python, traced)
| Row | Path through the drafted interface | Crossings | Verdict |
|---|---|---|---|
| 3 | `Demand` reached `Fillers::<relation>` but not `FillItem::fill`, the body `fills!` writes | per fill | was lost (no body could skip a field); fixed: `FillItem::fill` takes `&Demand`, rules for undemanded columns stated (5d) |
| 4 | `WalkEngine::uses_project()` once at load | per request | survives |
| 5 | `visit` per file, columns per relation | file; column | survives at the door; per-row `dyn` stays inside the nine (49 helpers take `&mut dyn Rows`, e.g. python binding_facts/service.rs:68) until the languages sheet makes them generic |
| 12 | `FactSource` lent for the visit, `fill` on first read | per relation per file | survives; "at most once per relation per file" stated (no append) |
| 24 | one visit, fills from the same view | per file | at risk by L1; survives with the pooled column |
| 31 | `Fillers` generated per `Filled` relation | none at run time | survives |
| 33 | `walk` writes the tree in one pass through the store's writer | per node, concrete | survives if L5's calls are the concrete tree's inherent methods, never `dyn` |
| 39 | texts interned into the run's layer | per text cell, concrete | lost as drafted (L2, L3); survives with the fixes; per-lookup cost in a whole-worker layer not measured |
| 44 | one parse per file, columns per fill | per file | survives |
| 45 | rule text | none | survives |
The spike's lesson (nothing built per cell): no call in the listing builds anything per row or cell; `vocabulary()`
builds three vectors, but its callers ask once per group or at load (check_session.rs:943), not per file.

## Not blocking (applied)
- N1. 5e and decision 3 said the relations sheet "derives `is_key` from the same declarations": its adv A1 now keeps
  `is_key` from `FORM`, never `KEYS`. Text fixed; `Demand::Key`'s `ColumnNumber` mapped through `columns()` (static).
- N2. `Wanted -> Demand`: Demand has no `Whole`; the whole relation is `Columns` of every catalog column. Stated.
- N3. `walk_file`/`buffers`/`project_structure` were "no caller": the conformance kit, the walk use case test and
  python's contract test call them (walked.rs:90, :101, :147; frozen.rs:137-140, :234). Successors named; decision 9
  asks the owner (designed members are not removed on caller evidence without asking).
- N4. `Fillers::notes` took `&impl TreeRead` while `FactSource::notes` takes the store's tree: one concrete type now.
- N5. Counts restated: 407 lines (contract 210, library 119, re-exports 78).
- Viability otherwise holds: `WalkEngine`, `NumberedReader`, `FactSource`, `ProjectEngine`, `LanguagePort` are
  object-safe (no generic methods; `&self`/`&mut self`); `Fillers`/`FillItem` carry generic `impl Rows` and associated
  consts and are never `dyn`; `WalkEngine: Send + Sync` holds for `NumberedWalk<W>` (`W: Fillers: Send + Sync`); the
  reader from `open` borrows the engine for a worker's life, as at the tip (check_session.rs:1618); every
  `ryo_<crate>::Name` resolves on its owner's listing (check-types).
- Still open (owner, decision 6): the project path's `&mut dyn RowWriter` per project row and `Collect::rows`'
  `row.to_vec()` (relations review); unchanged from the tip, so no measured gain is lost.

## Needs other sheets (not edited here)
- domain/table: `TableFill` gains one object-safe call that lends an empty column with room from the store's pool
  (L1); and, if the tree half is the table's, the tree calls of L5.
- outbound/store: `FileTree`/`FileTreeWriter` list the L5 calls (inherent, concrete) and a diagnostics read; its
  `TableFill` impl takes the column by value (store api.txt:56-57 still `&[CellWord]`), adopts it, keeps undemanded
  columns empty and takes the row count from a demanded one.
- languages: the 49 `&mut dyn Rows<..>` helpers become generic (row 5's per-row `dyn`); `facts::fixed(words, h)`
  becomes `ryo_language::fixed(request.fixed, h)`; the renamed paths of api.txt 4b's comment.
- application/execute: calls `WalkEngine::fixed_ids` for each linked language before freezing the run's dictionary,
  lends `&FixedIds` in each `WalkRequest`, and passes its worker layer to `fill`/`named`/`render`.
- domain/symbols: its NO LONGER PUBLIC line for `facts::fixed` ("a per-language `[TextId]` table built at link") is
  now `ryo_language::FixedIds` from `WalkEngine::fixed_ids`.
- domain/relations: under symbols decision 3 a filled row's symbol cell holds a `TextId` in a `ryo_relations::Symbol`
  field (today `facts::symbol` casts the file word code the same way): one type, two numberings, unless the row field
  changes.
- domain/operators: `ColumnSet` holds catalog positions (the language hands columns in catalog order).

## Checks after the fixes
check-quotes 1,578 quotes, 0 failures (10 new quotes in sheet.md, each matched by the script against `git show`).
check-graph 21 sheets, 0 failures. check-types 577 types: one double definition, `Corpus` (inbound/lint and
outbound/corpus), not on this sheet and not caused by these edits.
