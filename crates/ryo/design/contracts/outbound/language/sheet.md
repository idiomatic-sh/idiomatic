# outbound/language

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces,
`@rev:path:line`.
`L/` below is `crates/ryo/crates/language/src/`. Lines that name a `ryo_table` type are UNPROVEN until
the table spike (gate-outcome.md section 8.9, S1) records a pass. The nine language crates have their own sheet
(`languages/`); this sheet is the contract they implement and the engine reads.

F11: routes_frozen verifies fixture digests. record_routes writes them with an explicit reason.
record_routes_corpus writes the named corpus digest using the same traversal as routes_corpus_frozen.
The routes-record tool takes the language, reason, corpus roots and corpus name.

## 1. Owns

The language contract: the one interface between a language and the engine. H1: one thing, with no "and"; what it covers
(recognising a file, walking it into the tree, filling its relations, reading the manifests, the linked value) is the
contract's parts, listed in section 5 Before: "The contract a language implements: how a file is recognised, walked into
the tree, and its relations filled when the
engine asks, and how a repository's manifests are read; plus the one value a linked language is. One thing." The draft
takes out what is not the contract (section 5): the tree's layout (to the store), the run's words (to symbols), the
spike counters, and the three duplicate per-file hand-offs that sit beside the one the engine calls.

## 2. On main (f4ae3bd802)

- **Where.** The crate `crates/ryo/crates/language` (package `idiomatic-sh-ryo-language`, library `ryo_language`):
  21,648 Rust lines with tests, 7,670 without (tests, `fixtures`, `cases.rs`). One Cargo dependency inside Ryo:
  `ryo_relations`. Beside it, two more homes of the concept: core's `LanguagePort` and `LanguageConnection`
  (`core/src/outbound/language`), and the SDK's `Language` plus the author surface (`sdk/src/resources/languages.rs`,
  375 lines, 131 `pub use ryo_language` and 53 `pub use ryo_relations` lines; `resources/languages/*`, 641 lines;
  macros `link!`, `reads!`, `selects!`).
- **Public items: 280** (279 `pub struct|enum|trait|fn|const|type|static` outside tests and fixtures, plus 1
  `#[macro_export]`). 12 `pub trait` lines, no crate-internal trait.
- **The contract, verbatim.** One trait carries everything a language does per file: 15 methods, one associated type,
  and one generated reader method per baseline relation (39 on main), with the tree built through a builder:

  ```text
  /// Main's per-file parse contract a language implemented; replaced by the walk, the one per-file contract (decision 1).
  pub trait ParseUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/interface.rs:34
      /// Main's read of one file into a node tree; the walk now writes the caller's `FileTree` instead.
      fn read_tree(  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/interface.rs:111
      ryo_relations::each_relation!(@declared ryo_relations::baseline_relations, syntax_methods);  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/interface.rs:121
  /// Main's project read a language implemented; kept as this crate's `ProjectUseCase`.
  pub trait ProjectUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/project/interface.rs:27
  ```

  A reader is a declared item visited once per element, writing rows one at a time through `dyn`:

  ```text
  /// Main's collection member for a relation a language reads; left behind, replaced by `reads_manifests::<I>()`.
  pub trait ReadItem: declared::Syntax {  @f4ae3bd802:crates/ryo/crates/language/src/domain/answers/types.rs:38
  /// Main's per-relation visitor over a file; the generated `Fillers` functions replace it.
  pub trait Visiting<R: RelationsItem, M>: Sync {  @f4ae3bd802:crates/ryo/crates/language/src/domain/answers/types.rs:64
          /// Main's row writer handed to a visitor; rows now go through a generic `impl Rows` so a row costs no indirect call.
          out: &mut dyn Rows<<R as RelationsItem>::Row>,  @f4ae3bd802:crates/ryo/crates/language/src/domain/answers/types.rs:72
  ```

  The engine reads a language through the erased twin, a file at a time, rows through `dyn RowWriter`:

  ```text
  /// Build 139's erased parse engine the engine held; one of the twins `WalkEngine` replaces.
  pub trait ParseEngine: Send + Sync {  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/types.rs:145
      /// Build 139's read of one file through the parse engine; replaced by `open` then `visit` (decision 9).
      fn read_file(  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/types.rs:213
          /// Build 139's row writer on the parse path; columns now cross through `TableFill`, never rows.
          out: &mut dyn RowWriter,  @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/types.rs:219
  ```

  Rendering is a batch: `fn render_batch(`  `@f4ae3bd802:crates/ryo/crates/language/src/domain/semantics/types.rs:16`
  is on `SemanticSession`. The 12 traits: `declared::{Syntax, Manifest}`, `ReadItem`, `Visiting`, `Semantics`,
  `SemanticSession`, `ExpectedRow` (fixtures), `ParseUseCase`, `ParseEngine`, `ProjectUseCase`, `ManifestItem`,
  `ProjectEngine`.
- **The linked language, two shapes on main.**

  ```text
  /// Core's language port at main; moved here as `LanguagePort`, the outbound port project, lint and validate hold.
  pub trait LanguagePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/interface.rs:17
  /// Core's linked-language value at main; moved here as `LanguageConnection`, the one value a linked language is.
  pub struct LanguageConnection {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/language/adapters/use_case/connection.rs:8
  /// The SDK's language value at main; folded into `LanguageConnection`, so there is one value, not two.
  pub struct Language {  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/language/types.rs:35
  ```

  `LanguagePort` has 11 methods on main (`relations`, `linked`, `kind_vocabularies`, `unknown_reasons`, `supports`,
  `reads_manifest`, `parse`, `walk`, `begin_semantics`, `project_entries`, `project`).
- **Who implements it.** The nine languages, through the SDK (`ryo::languages::{Parse, Project}` and `reads!`); the
  crate's own fake languages in `fixtures`.
- **Who calls it** (files naming `ryo_language` outside the crate): core 157, execution 100, execution_runtime 41,
  operators 33, execution_domain 26, sdk 17, values 14, cli 12, query_language 2.
- **Proof.** 51 `#[test]` in 43 files; 2 acceptance features with 3 scenarios (parse refuses; parse keeps the flow
  facts; project succeeds); 14 compiler cases (12 `fail_*`, 2 `pass_*`) under `tests/ui/`; an allocation test run
  alone with `dhat`, whose case is:

  ```text
          "allocation::language::reading_allocates_as_the_parser_library_does",  @f4ae3bd802:crates/ryo/crates/language/tests/allocation.rs:16
  ```

- **Tastemaker entries** (`crates/ryo/tastemaker.toml` at main): 16 `library-surface`, 25 the languages'
  internal-package allowlist (SDK only), 32-33 the crate's own allowlists (relations only), 44
  `no-default-trait-methods`, 61 `collection-members` (item trait `ryo::languages::ReadItem`), 70 `compiler-ui`, 84-88
  the compile-fail, ui-case (min 8), ui-stderr, ui-pass and allocation-test templates, 130 `crate-language`, 191
  `nu-hex-language`.

## 3. On the perf branch (2a207464c)

- **Where.** The same crate: 19,327 lines with tests, 11,259 without. The concept now has **four** homes: this crate,
  core (`LanguagePort` with 9 methods, `LanguageConnection` with a third engine), the SDK (`Language` with an optional
  walk; the author surface: `languages.rs` 402 lines with 139 + 56 re-export lines, `resources/languages/*` 713 lines,
  macros `link!`, `fills!`, `reads!`, `selects!`), and the proof-of-concept's `Linked` behind a 19-method `Source`.
- **Public items: 392** (387 + 5 `#[macro_export]`). **24 `pub trait` lines**, no crate-internal trait.
- **The contract actually called, and the three beside it.** A language now implements a walk over its fillers:

  ```text
  /// Build 139's walk contract a language implements; kept as `WalkUseCase`, writing the tree through `FileTreeWriter`.
  pub trait WalkUseCase: Fillers {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/interface.rs:25
          /// Build 139's own node-table builder handed to the walk; replaced by domain/tree's writer (decision 2).
          builder: &mut NodeTableBuilder<'_>,  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/interface.rs:44
          /// The visit the walk lends the walked file to; kept so a file is one numbered visit.
          visit: &mut dyn FileVisit,  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/interface.rs:46
  /// Build 139's per-relation fills of a language; kept as `Fillers`, one function per catalog relation.
  pub trait Fillers: Send + Sync + 'static {  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:157
              /// Build 139's `dyn` row writer handed to each fill; now a generic `impl Rows`, so no indirect call per row.
              rows: &mut dyn ::ryo_relations::domain::relations::types::Rows<  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:222
  /// Build 139's per-file view the engine fills from; kept as `FactSource`, writing whole columns.
  pub trait FactSource {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:109
          /// Build 139's filled-columns buffer of the executor; replaced by the store's pooled `TableFill` (perf row 24).
          out: &mut FilledColumns,  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:118
  ```

  But the engine never calls `walk` (nor `WalkEngine::walk_file` or `buffers`: no caller outside doctests and the
  python bench). It reads every language through a second hand-off, the numbered visit, reached through a third
  trait, `ParseUseCase`, whose 11 methods are mostly the walk's again:

  ```text
  /// Build 139's parse contract kept beside the walk; one of the duplicate hand-offs that goes.
  pub trait ParseUseCase: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/interface.rs:11
      /// Build 139's accessor for a file's relations on the parse side; goes with `ParseUseCase`.
      fn file_relations(&self) -> &dyn super::named::FileRelations;  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/interface.rs:17
  /// Build 139's second per-file hand-off; goes, the walk is the one contract.
  pub trait FileRelations: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:99
  /// Build 139's numbered visit port; folded into `WalkEngine::open`.
  pub trait NumberedVisit: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:139
      /// Build 139's per-worker reader factory; kept as `WalkEngine::open`, once per worker.
      fn open(&self) -> Box<dyn NumberedReader + '_>;  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:151
  /// Build 139's per-file reader; kept as `NumberedReader::visit`, one `dyn` call per file.
  pub trait NumberedReader {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:155
  /// Build 139's forwarding facts trait; replaced by `FactSource`, which it only forwarded to.
  pub trait NumberedFacts {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:74
  ```

  The one adapter from the first to the second, which every language builds inside its `Parse` contract:

  ```text
  /// Build 139's one wrapper of a walk into the engine's numbered visit; kept as `NumberedWalk`, now with the kit.
  pub struct NumberedWalk<W: WalkUseCase> {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:46
          self.facts.fill(relation, wanted, words, columns)  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:204
  ```

  So one fill crosses `NumberedFacts::fill_columns` (dyn), then `FactSource::fill` (dyn), then the generated
  `Fillers` function (static), then `Rows::write` **once per row through `dyn`** into `ColumnsWriter`, which pushes
  each cell (`impl<R: RelationsItem> Rows<R::Row> for ColumnsWriter<'_, R> {`
  `@2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:282`).
- **Who implements it.** Each of the nine languages implements `Parse` (`ParseUseCase`), `FileRelations` (on the same
  struct, which answers `self` from
  `fn file_relations(&self) -> &dyn languages::FileRelations {`
  `@2a207464c:crates/ryo/languages/go/src/inbound/contracts/parse/contract.rs:36`
  in all nine), `Walk` with `Fillers`
  (through `fills!`), and `Project`; and builds its walk twice, once inside `Parse` and once for `link!`:

  ```text
      /// A language's contract test building its walk inside `NumberedWalk`; why every language reads one shared wrapper.
      numbered: languages::NumberedWalk<crate::domain::file_view::types::GoWalk<crate::inbound::contracts::walk::contract::WalkPorts>>,  @2a207464c:crates/ryo/languages/go/src/inbound/contracts/parse/contract.rs:20
          /// A language's link of its walk with its parser; the shape `link!` writes for each of the nine.
          walk: Arc::new(GoWalk { ports: WalkPorts { syntax: Arc::new(tree_sitter_go()) } }),  @2a207464c:crates/ryo/languages/go/src/lib.rs:40
  ```

- **Who calls it.** The executor, once per file (`reader.visit(`
  `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621`),
  and once per relation on first read, always whole:

  ```text
                  supplier.fill_columns(relation, l::Wanted::Whole, words, columns)  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:210
              lazy.supplier.borrow_mut().fill_columns(relation, l::Wanted::Whole, words, columns)  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:251
  ```

  The metadata it reads through `Linked`, which holds the three engines and asks the walk only for expansions and
  absences:

  ```text
  /// Build 139's executor-side linked language; folded into `LanguageConnection`.
  pub struct Linked {  @2a207464c:crates/ryo/crates/executor/src/check_session/linked.rs:14
      /// Build 139's second route from the executor to a language's visit; why the engine read each walk through a copy.
      fn scoped(&self) -> &dyn l::NumberedVisit { self.parser.file_relations().numbered() }  @2a207464c:crates/ryo/crates/executor/src/check_session/linked.rs:39
  /// Build 139's executor view of a file source; read through `LanguagePort` now.
  pub trait Source: Clone + Sync {  @2a207464c:crates/ryo/crates/executor/src/check_session/source.rs:10
  ```

  Files naming `ryo_language` outside the crate: core 49, sdk 13, executor 11, values 10, cli 8, execution_domain 5,
  query_language 2, execution 1. The three shapes of one linked language:

  ```text
  /// Core's linked-language value at build 139; moved here as `LanguageConnection`.
  pub struct LanguageConnection {  @2a207464c:crates/ryo/crates/core/src/outbound/language/adapters/use_case/connection.rs:8
  /// The SDK's language value at build 139; folded into `LanguageConnection`.
  pub struct Language {  @2a207464c:crates/ryo/crates/sdk/src/domain/language/types.rs:36
  /// Core's language port at build 139; moved here as `LanguagePort` with its one adapter, `factory::linked`.
  pub trait LanguagePort: Send + Sync {  @2a207464c:crates/ryo/crates/core/src/outbound/language/interface.rs:15
  ```

- **Proof.** 39 `#[test]` in 28 files; 3 features with 11 scenarios (walk 8: lends a file, keyed fills, a fixed word
  is one cell in every file, growth as declared, the growth harness rejects a weaker filler, walk refuses; parse 2;
  project 1); 3 compiler cases (`fail_manifest_reader_writes_another_relation`,
  `fail_project_missing_a_manifest_relation`,
  `fail_relation_defined_by_a_language`), no `pass_*`; **no allocation test**. The conformance kit (routes against
  frozen rows, the growth harness) is re-exported by the SDK (`languages::contract`) and run by each language.
- **Tastemaker entries** (at the tip): 16, 22 (languages may depend on the SDK only), 29-30 (relations only), 42
  `no-default-trait-methods`, 59 `collection-members` (still `ryo::languages::ReadItem`), 67, 79-83 (ui-case still
  `count = { min = 8 }`, allocation-test still names `crates/language/tests/allocation.rs`), 120 `crate-language`, 181
  `nu-hex-language`.

## 4. What changed between them

`git diff --stat f4ae3bd802 2a207464c -- crates/ryo/crates/language`: 162 files, +8,734 / -11,056; 90 commits.

Added at the tip:

| What | Commit | Why, from the commit |
|---|---|---|
| `WalkUseCase`, `FactSource`, the engine crate beside the old engine | 3097109506 (11-20) | "the engine contract beside today's engine (walk, facts, engine crate, RYO_ENGINE)" |
| `WalkEngine`, the object-safe handle | d7d834affd (11-20) | "a language links its walk behind an object-safe handle" |
| keyed fills that append, declared sizes and keys, the run's names (`Wanted`, `KeyedFillItem`, `WalkVocabulary`) | 8abefc84de (11-20) | "the facts contract amendment" |
| `NodeTable` written in its final layout as the walk writes it | b62faa8801, b6bf0b4fee, 4b2fdf2fae (11-22) | perf rows 33, 39 |
| the numbered visit (`NumberedVisit`, `NumberedReader`, `NumberedFacts`, `FileRelations`) | 6a774e407c and the 11-24 series | "Run a provider's scoped numbered file in the common file visit" |
| `NumberedWalk`, "the one adapter from a walk to the numbered visit" | cdcb0b5431 (11-25) | perf row 5 |
| the metadata of `ParseEngine` copied onto the walk | 7dda183b42 (11-25) | "has its destination on the walk contract" |
| fill on first use | 4b6cf1c93b (11-25) | perf row 12 |
| per-file project read (`file_entries`, `file_rows`) | 4c99a1e13b (11-26) | "no behaviour changes yet" |

**Removed.** dbad3ac7f2 (11-26, "the final contract: a language has no old reader"): 105 files, -12,491 lines, among
them `read_tree`, `complete`, the 39 reader methods, the old conformance tests, **9 of the 12 `fail_*` cases, both
`pass_*` cases and `tests/allocation.rs`**. 9b9ac52d65 (11-26): core's `LanguagePort` loses `parse`, `walk`,
`begin_semantics`. 070d4a1275 (11-27): 21 "never-run" functions, 13 files in this crate (`kind_index` tests, `semantics`
tests, symbol transport).

**Lost that should not have been.**

- The compiler cases that held the contract's shape: `fail_parse_missing_a_relation` (a relation added to the catalog
  stops every language until it answers: the tip's `Fillers` promises the same and nothing tests it),
  `fail_reader_writes_another_relation`, `fail_builder_reaches_the_table`, `pass_every_relation_answered`. The
  Tastemaker template still asks for at least 8 `fail_*` cases and the allocation test (tip lines 80 and 83); whether
  `tm check` passes at the tip is not checked.
- The allocation row (`reading_allocates_as_the_parser_library_does`): the one test that held a language's read to its
  parser library's allocations.
- Main's batch render: the tip asks one node at a time (`fn render(&mut self, request: RenderRequest) -> RenderOutcome;`
  `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:121`), and the executor calls it per row
  (`finish.rs:2359`).
- A parser failure is now reported as "does not read this file": the adapter maps every walk error to `Unsupported`
  (`.map_err(|_| ParseError::Unsupported)`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:141`).

## 5. The drafted public interface

The listing is `outbound/language/api.txt` beside this sheet: **414 lines** after the owner's no-Option pass (5o; 407
after the adversarial review, 360 before;
one item, trait member or variant each; 15 traits), against 280 public items on main and 392 at the tip (counted
without members or variants, so the sides are not like for like). 210 lines are the contract, by tag 68 `[main]`, 66
`[perf]`, 76 change tags; 119 are the author library listed by name
and kept as it is (all `[main]`; 143 before the contract review, see 5f); 103 are re-exports for the nine languages (5c,
decision 8). Nothing in it is agreed.

**The claim it starts from.** The plan's first draft says "exists; two changes" (`WalkUseCase::walk` takes `FactDemand`
and `impl TreeWrite`; `FactSource::fill` takes `dyn TableFill`), keeps `ParseUseCase` (11 methods), core's
`LanguageConnection` with three engines and `LanguagePort` (9), and leaves the other 20 traits "as they are". Checked:
the counts hold (11, 9, 24). What does not hold: (1) the engine does not call `walk`; it calls the numbered visit,
which the claim does not list; (2) `ParseUseCase` is not a second contract, it is a copy: of its 11 methods,
`recognizes`/`recognizes_explicit`, `skips`, `configuration_identity`, `capabilities`, `unknown_reasons`,
`source_words` and `kind_count` are on `WalkUseCase` already, `kind_names` and `stable_fields` are
`Fillers::vocabulary`,
and `file_relations` only hands the engine the same walk wrapped; (3) "two changes" leaves three `dyn` crossings and a
per-row `dyn` on the fill. The draft therefore changes more, in three moves; the one capability it adds is that a fill
receives what the plan already decides (`Demand`, 5d).

### 5a. One per-file contract (decision 1)

A language implements `WalkUseCase: Fillers` and `ProjectUseCase`, and nothing else. `ParseUseCase` (11),
`FileRelations` (4), `NumberedVisit` (3), `NumberedFacts` (5) and `ParseEngine` (10) are **replaced**, never dropped
for lack of callers: every method has a line in api.txt's NO LONGER PUBLIC naming the method that answers it now.

- `WalkUseCase` keeps its 10 methods and gains no new one: `named_declarations` replaces `FileRelations::declarations`,
  and `uses_project` becomes the one statement. Today it is on `WalkUseCase` and on `FileRelations`
  (`fn uses_project(&self) -> bool { false }`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:101`),
  the executor reads the second, and **the two disagree for Python**: its `FileRelations` answers
  `fn uses_project(&self) -> bool { true }`
  `@2a207464c:crates/ryo/languages/python/src/inbound/contracts/parse/contract.rs:82`
  while no language overrides the walk's default `false`. The merged answer must be Python's `true` (row 4 depends on
  it). Its four default bodies go (the Tastemaker rule at tip line 42 already forbids them).
- `WalkEngine`, the erased twin, absorbs `ParseEngine`'s metadata and `NumberedVisit`: `projections()` and
  `open() -> Box<dyn NumberedReader>`. `buffers()` and `walk_file()` are replaced by `open` then `visit` (`open` is the
  per-worker state they duplicate). ADV: they do have callers, the conformance kit, the walk use case test and python's
  contract test (`let (mut table, mut buffers) = (crate::domain::node_table::types::NodeTable::default(),
  walk.buffers());`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/fixtures/walked.rs:90`); they are restated on
  `open`, and decision 9 asks the owner, as for every designed member replaced.
- `NumberedReader::visit` stays the per-file call, with `WalkRequest` in place of `ParseRequest` (one request type:
  `WalkRequest` gains `notes` and `fields`; `explicit(&mut self, bool)` becomes the request's own `explicit`), and
  `WalkError` in place of `ParseError` (one error with build 139's two cases and texts; the visit answers `Unsupported`
  for any walk failure, as numbered.rs:141, decision 14).
- `FactSource` is what the engine holds for the life of the visit; `NumberedFacts` goes (it only forwarded), and with
  it `project_structure`, replaced by the crate's own projection of the tree, which the conformance kit calls and the
  executor matches by reading `semantic-syntax` and `semantic-child` from the tree, as `projections()` declares (ADV:
  a successor named, not "no caller"; decision 9).
- The named relations (`FileRelation`, `FileRows`, `NamedRequest`, `Fillers::named`) are kept although none of the nine
  declares one (all nine answer `&[]` from
  `fn declarations(&self) -> &'static [languages::FileRelation] {`
  `@2a207464c:crates/ryo/languages/go/src/inbound/contracts/parse/contract.rs:78`
  and its twins): a designed contract is reported, not dropped. `FileRows.columns: Vec<FactColumn>` is layout; ADV: it
  had no successor (a half-way state). `named` now takes one `NamedRequest` (one `relation`) and a `&mut dyn TableFill`,
  writes that relation's columns into it in `FileRelation.columns` order, and answers `Result<FileRows, WalkError>`
  (`FileRows` is `Complete` or `Partial(ToolMessage)`, 5o); the caller calls it once per named relation of the
  programs that survived the screen, in the visit, and keeps its partials apart, as build 139's
  `supplier.named(schemas, ..)` (check_session.rs:1320-1350); python declares `indent-region` and rust `mention`
  (decision 1, owner D2).

### 5b. One linked language (decision 1)

`LanguageConnection` moves here from core and becomes the only shape: it replaces the SDK's `Language`
(`walk: Option<Arc<dyn WalkEngine>>,`  `@2a207464c:crates/ryo/crates/sdk/src/domain/language/types.rs:46`),
core's struct with three engines
(`pub walk: std::sync::Arc<dyn ryo_language::inbound::use_cases::walk::types::WalkEngine>,`
`@2a207464c:crates/ryo/crates/core/src/outbound/language/adapters/use_case/connection.rs:20`), and the executor's
`Linked` with its `Source` (`impl Source for Linked {`
`@2a207464c:crates/ryo/crates/executor/src/check_session/linked.rs:36`).
Each of `Source`'s 19 methods maps to one call of `WalkEngine` or `ProjectEngine` (api.txt NO LONGER PUBLIC). It holds
two engines, not three (`parse` folds into `walk`); its fields are private and only `link!` makes one, as the SDK's
`Language` is today. `LanguageBuild` is defined once here (today in the SDK and again in core). `LanguageName` is
defined once on the relations listing (review B1: plan, a domain crate, names it and cannot import this crate; the first
draft defined it here); this listing names `ryo_relations::LanguageName`. `LanguagePort` moves here from core
(application/project's
draft already names `ryo_language::LanguagePort`) with `walks()` changed to `connections()`; `Languages` is the plain
list the factory takes, and the crate's private `LanguageLinkedAdapter`, built by `factory::linked(Languages, I)`,
implements the port and replaces core's `LanguageUseCaseAdapter`.

### 5c. The author surface moves here

`link!`, `fills!`, `reads!` (and the statements of `reads!`), the catalog names the SDK writes for each relation, and
the
conformance kit (`languages::contract`) move from the SDK to this crate; each language then imports this crate alone
(owner: languages import the language contract, not the SDK). `link!` keeps one arm: `link!(name, walk: .., project:
.., instruments: ..)`, which answers `Result<LanguageConnection, FixedNamesError>` (decision 13; spec.md 5.3).
`reads!` keeps its manifests arm (its syntax arm has no user at the tip). `kinds!`, `Bytes`, `NameNote` arrive from
`relations` (the relations sheet's decision 5; the relations listing now sends them here); `Words` goes to the store,
not here. **Re-exports (decision 8, section 4b of api.txt):** each language imports this crate alone, so the names its
code writes that other crates define (the catalog's relations, columns, rows and `each_relation!`; the table's words
and traits; the run's `Dictionary`; the plan's `Demand` and the render types; `ryo_tree::FileTree`, `FileTreeWriter`
and `KindSet`) are re-exported here, written `pub use <owner>::<Name>`, as the SDK does today with 195. ADV: the
first list (37) was short: matching every `languages::<name>` path in the nine languages at the tip against the listing
left 136 first names absent; after the relation family and owner renames, 41 more re-exports (`ReportText`, which
`Rows::partial` takes; the catalog's value enums such as `Flag`, `DeclarationKind`; `node_id`, `all`; the tree words
relations holds; symbols' `Intern`, `Lookup`, `TextId`, `TextBytes`, without which `intern` and
`text` on the run's layer do not resolve): 83 lines; then the ten tree words the nine write in their syntax adapters or
receive from tree calls (`SyntaxAcceptance`, `DiagnosticCode`, `TokenText`, ..) and `LanguageName`, which `link!`
expands to: 94 lines; then `FrozenDictionary` and `ColumnSet` (a file's words with no loaded programs and a whole
demand, ledger L52), `RowsIn`, `RowsOut`, `NameRef`, `Line`, `LineColumn` (the kit's checks, ledger L59) `RenderReason`
(an unprovable render's reason, ledger L81) and `Presence` (`KindsPresent::presence_of`, ledger L11): 103 lines.
The author functions `syntax_error_rows` (all nine call it) and `fixed` (python) were missing
too and are in section 2.

### 5d. Changed lines on the hot path (decision 4, decision 5)

- `Fillers::<relation>`, `FillItem::fill`, `KeyedFillItem::fill_key`: `rows: &mut dyn Rows<Row>` becomes
  `rows: &mut impl Rows<Row>`, so the writer is fixed at compile time and a row costs no `dyn` call. `Fillers` is never
  used as a trait object, so the generic costs nothing elsewhere. ADV: that holds only to the language's door. The nine
  languages' own helpers still take `&mut dyn Rows` (49 lines at the tip, for example python's
  `rows: &mut dyn Rows<Row>,`  `@2a207464c:crates/ryo/languages/python/src/domain/binding_facts/service.rs:68`); a
  generic writer passed to them coerces to `dyn` and the per-row call stays, so the languages sheet must make them
  generic (Needs other sheets). `FillItem::fill` keeps build 139's shape, `fill(file, words, rows)`: every fill is
  whole (decision 12, M49), so no body is handed a demand; row 3 keeps its cost, as at build 139.
- `FactSource::fill(relation, wanted: &ryo_operators::Demand, words: &mut ryo_symbols::Dictionary, out: &mut dyn
  ryo_table::TableFill) -> FactAnswer`.
  `out` was `&mut FilledColumns` (`pub struct FilledColumns(pub Vec<FilledColumn>);`
  `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:265`, a column layout). ADV (replaces "one copy per
  column"): the table listing now takes `TableFill::column(&mut self, Vec<CellWord>)` by value, so no copy; but today
  the buffers are reused across files, never allocated:

  ```text
          let mut columns = self.spare.borrow_mut().remove(&slot).unwrap_or_default();  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:231
          for column in &mut columns.0 { column.0.clear(); }  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:232
  ```

  A language that hands its column away must start the next from `Vec::new()`: a fresh allocation and its growth
  reallocations per column per relation per file, against rows 37 (allocation counts -67 to -73%) and 25 (columns lent
  without a copy). Required: the sink lends each column's buffer from the store's pool (one more object-safe call per
  column on `TableFill`, Needs other sheets: domain/table). The fill's rules, stated here so no builder invents them:
  at most one fill per relation per file (operators' `PlanInputs::fill`), so nothing appends to an earlier fill; one
  `column` call per catalog column in catalog order, every column handed whole whatever the demand (a `ColumnNumber`
  means the same column under every demand); every column of every row is written, as build 139's columns writer
  pushes each column
  of each row (`fillers/types.rs:283-288`) and the engine asks `Wanted::Whole` (`packet.rs:210`, `:251`; decision 12,
  M49). `wanted` was the language's own
  `Wanted { Whole, Key(Column, CellWord) }` (`pub enum Wanted {`
  `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:354`);
  it becomes the plan's `Demand` (`Columns`, `Exists`, `Key`), so one type says what is wanted (decision 4); a demand
  that is not a key is the whole relation, as `Wanted::Whole`. `words` follows the symbols sheet's decision 3 (the
  layer is `Dictionary` since its decision 1 was taken; decision 3 Made: one dictionary, no `FileWords`). `TableFill`
  has two methods, `take` (the next pooled column) and `column` (the filled column handed back), so a fill
  crosses twice per column and never per row.
- ADV, whose dictionary. The first draft kept `NumberedFile.fact_words: &mut Dictionary`, the reader's own words, which
  it clears for every file (`clear_words(fact_words);`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:128`).
  Ids from a layer cleared per file mean nothing after the file, so the run would keep translating them: the cost row
  39's word cache exists for, which 5d claimed gone. Drafted (mechanisms.md M13): `fact_words` stays on `NumberedFile`,
  the reader's per-file words over its language's base, cleared per file as numbered.rs:128 does, and the caller hands
  them to `fill`, `named` and `render` as check_session.rs:1223 does; the store translates a lent Symbol column once per
  column through the word cache (row 39), as build 139 does
- ADV, fixed names. A filler's fixed name is answered with no lookup, as place + 1 in the language's own words
  (`CellWord(u64::from(place.0).saturating_add(1))`
  `@2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:33`;
  python calls `Some(handle) => Symbol(u32::try_from(facts::fixed(words, handle).0).unwrap_or(u32::MAX)),`
  `@2a207464c:crates/ryo/languages/python/src/domain/model/names/service.rs:218`). Drafted (mechanisms.md M13):
  with one dictionary per language's files again, place + 1 holds for each language in its own words, as at the tip;
  `Connection::fixed(&self, &Dictionary, FixedWord) -> TextId` answers it, `NumberedWalk::new` builds the base (the
  empty text, then `vocabulary().fixed`, checked) and `WalkEngine::fixed_ids`, `FixedIds` and `WalkRequest.fixed` go
  (api.txt NO LONGER PUBLIC)
- ADV, tree calls with no line. The walkers and fillers write and read the tree with calls neither `TreeRead`/
  `TreeWrite` nor `ryo_tree::FileTree`/`FileTreeWriter` list: at the tip `is_token` (31 call lines in the nine),
  `decoded_of` (11), `ordinal_of` (7), `set_syntax_acceptance` (6), `own_end`, `embed`, `decoded_token` (3 each),
  `diagnose_with_metadata`, `node_property_fmt` (2 each), for example
  `children(tree, of).find(|each| is_token(tree, *each) == Leaf::Token)`
  `@2a207464c:crates/ryo/languages/go/src/domain/walked/names.rs:385`;
  and `syntax_error_rows` reads the diagnostics, which nothing reads back
  (`for (number, diagnostic) in listed(&table.0.diagnostics).enumerate() {`
  `@2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:323`).
  This crate's adapter also reads `kind_codes`, `own_end`, `decoded_of`, `is_token`, `ordinal_of`. Made: every
  one has a line on `domain/tree` (`is_token` as `form_of -> ElementForm`, `kind_codes -> &[KindBits]`, plus
  `acceptance_of` and `enter_implied_node`, which no sheet listed before).
  All are per node, so they must be the concrete tree's calls, never `dyn`.
- `FactSource::render` uses operators’ scalar request and outcome.
- `WalkUseCase::walk(.., tree: &mut ryo_tree::FileTreeWriter<'_>, .., visit: &mut dyn FileVisit)`,
  `NumberedReader::visit(.., tree: &mut ryo_tree::FileTree, ..)`, `FileFacts.tree`, `NumberedFile.tree`,
  `FactSource::notes(.., &ryo_tree::FileTree, ..)`: the tree is the store's type (the store listing's `FileTree` and
  `FileTreeWriter`, today's `NodeTable` and `NodeTableBuilder` moved), written through `ryo_tree::TreeWrite`, read
  through `TreeRead`, handed in by the caller (decision 2). Today the
  language owns it and names its layout (`builder: &mut NodeTableBuilder<'_>` above, and
  `let writer = &mut builder(tree, W::KIND_COUNT);`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:132`).

### 5e. One statement of keys (decision 3)

Three statements today (the relations sheet's finding): `is_key`'s list in relations, the item's `keys [..]`
(`const KEYS: &'static [Column];`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/interface.rs:60`),
and the language's own:

```text
    const KEYS: &'static [Column];  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:82
/// assert_eq!(<TokenLinkFill as KeyedFillItem>::KEYS, key_columns(Relation::TokenLink));  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:78
            const KEYS: &'static [$crate::languages::Column] = &[ $( $column ),+ ];  @2a207464c:crates/ryo/crates/sdk/src/resources/languages/macros/fills.rs:62
        Wanted::Key(column, key) if I::KEYS.contains(&column) => {  @2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:93
```

The draft settles it: **a language reads keys from the catalog item, `<I::Relation as RelationsItem>::KEYS`, a constant
known when the language compiles; `KeyedFillItem::KEYS` lists only the columns the item has a key body for**, which
`fills!` writes from its key clauses and checks against the catalog's list at compile time (a const assertion in the
expansion), so it is a subset, not a third statement. `filled_keyed` tests a wanted key against the item's own
`KEYS`, as build 139 (`I::KEYS.contains(&column)`, fillers/service.rs:93): a catalog key with no body is filled whole
(`Written(Whole)`), never answered empty. ADV: `KEYS` is "the columns a language promises a fill by key for", not
uniqueness; the relations listing keeps `is_key` apart (its adv A1: answered from `FORM`, never from `KEYS`), so this
merges two statements of one promise, not `is_key`. A `Demand::Key` names its column by catalog position
(`ColumnNumber`); `filled_keyed` turns it into the relation's `Column` through `RelationsItem::columns()`, a static
slice since the relations review. Today the 14 key clauses (all in python, for 13 relations) equal the catalog's
13 declarations exactly (for example
`key(languages::Column::TokenLink(languages::TokenLinkColumn::Source)) |file, words, key, rows| {`
`@2a207464c:crates/ryo/languages/python/src/inbound/contracts/parse/readers/token_link/composition.rs:71` against
`keys [Source, Target],`
`@2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/token_link/item.rs:30`),
so nothing changes in what any language fills. Two facts the owner should see: no engine code asks a key at the tip
(both fills above ask `Wanted::Whole`), and go, rust and typescript fill `function`, `inherits`, `reference`,
`resolves`,
`scope` with no key clause although the catalog declares keys there, which `FillExtent::Whole`'s doc calls illegal
(its line 374-375: "Legal only for a column the relation's catalog item does not declare among its keys";
`/// relation's catalog item does not declare among its`
`@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:375`). The draft keeps today's
behaviour (a filler without key bodies answers the whole relation and says so) and leaves the tightening to decision 3.

### 5f. What stops being public, and the counts

| Side | Public | Traits |
|---|---|---|
| main | 280 | 12 |
| tip | 392 | 24 |
| drafted | 407 lines (contract 210: 68 `[main]`, 66 `[perf]`, 76 change tags; library 119; re-exports 101), | 15 (14 of the tip's 24, and core's `LanguagePort`) |

Leaving the crate: `node_table` (54 items) to the table and store sheets (`TreeRead`/`TreeWrite` name 15 of them);
the run's words in `facts` (11 items: `BaseWords`, `FileWords`, `intern`, `text`, ...) to symbols (its decision 3);
`CellWord` to the table; `Wanted` replaced by the plan's `Demand`; `FilledColumns`/`FilledColumn` (layout) replaced by
`TableFill`. Private: the spike counters (`fill_begun`, `fill_counted`, `FillCounts`, ...), whose own doc says so:

```text
/// SPIKE (2026-11-21, never a contract): what the fills of one relation came to in a run counted under `RYO_X_FILLS`.  @2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:101
```

and 61 library items no language and no engine file names (by a word grep; list in api.txt), plus **26 more after
the contract review**: the first draft kept 143 library items by a word grep, which over-counts (section C of the
review). This revision sized the list from the nine languages' real imports at the tip (`languages::<item>` paths and
`use ryo::languages::{..}` lists, matched by module: 105 of the 143 are imported), then kept the items an engine crate
calls (`derived_of`, `name_count`, `places_of`, `clear_symbols`, `place_of`, the project-context `entries` and
`receipt`, `GivenProjectInventory`, `ObservedEntryState`, `ProjectSearchScope`: 10) or a kept signature returns
(`Children`, `TargetReach`, and `ReadableText`, which the first draft had made private by mistake; ADV: and `Noted`,
which `has_noted_words` returns and rust names:
`if languages::has_noted_words(symbols) == languages::Noted::Nothing {`
`@2a207464c:crates/ryo/languages/rust/src/domain/declarations/service.rs:301`).
The other 25 are private (api.txt names them). Replaced: the traits of 5a, `ReadItem`,
`Visiting`, `Semantics`, `SemanticAnswers`, `Reader`, `declared::Syntax` (the per-element readers, which no language
implements at the tip; the fill contract answers them), `SemanticSession` (scalar render on `FactSource`).

**How it is built.** `link!` in each language builds a `LanguageConnection` from its `WalkUseCase` (wrapped once in
`NumberedWalk`) and its `ProjectUseCase` (wrapped once in `LinkedProject`; both take the kit: , J3); an edge collects
them into `Languages` and hands them in. No other
constructor; nothing global.

### 5s. System review

- L1 settled on the table sheet (S1): `TableFill::take` lends the next pooled column; `fill` and `named` take, push,
  and hand back with `column`. Execute's sink is the store's writer, so no column is copied after the fill.
- L5 settled (S2; Made): every call the walkers make is listed on `domain/tree`, on `TreeRead`/`TreeWrite` or
  inherent on `FileTree`/`FileTreeWriter`. The tree words this crate defined (`Implied`, `KindsPresent`, `EmbeddedSpan`,
  `EmbeddedText`, `EmbeddedRoot`, `SyntaxAcceptance`, `DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`,
  `TreeImpact`) are `domain/tree`'s; this crate re-exports them for the nine as it re-exports `TableFill`. No store
  import.
- Row 3: the doc line on `FactSource::fill` says every column of every row is written, whatever the demand (decision
  12).
- `FileProject: Sync`; `impl Clone` for `Languages` and `LanguageConnection`; `LanguagePort` forwarded through `Arc<L>`
  and `&L` (cli, sdk A8, validate N2).
- Lint builds `ryo_programs::LinkedLanguage` and `ryo_screen::ScreenLanguage` from the connection's existing calls
  (`walk().vocabulary()`, `coverage` (was `absence_of`, 5o), `includes_expansions`, `named_declarations()`,
  `source_words()`): no new call.
- The per-file provider is generic over its sink. ProjectEngine::file_rows specializes it for ProjectFileRows.

### 5o. No Option

Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a
configuration ocnern like that". The listing had nine `Option<` on its public lines; each is now named for its cases,
read from the code at the tip (api.txt 414 lines, 406 before: three enums and their variants, +8; 417 after the
reconcile's three conformance-kit lines).

- **`Fillers::absent`, `WalkEngine::absence_of`, `ProjectEngine::absence_of` -> `Option<AbsenceCause>`** become
  `coverage(Relation) -> Coverage { Answers, Absent(AbsenceCause), Elsewhere }`. The tip's `None` meant two things.
  In a language's fillers it is "I fill it" from the `each_absent!` arms, or "the project contract's and the host's"
  from the explicit list all nine write first:

  ```text
          // The manifest and filesystem relations are the project contract's and the host's: the language does not say they are absent.  @2a207464c:crates/ryo/languages/go/src/inbound/contracts/walk/fillers.rs:252
  ```

  In the project engine, `Reads(_) => None` (it reads it) and `$syntax_variant => None` (not its family)
  (`project/service.rs:45-49` at the tip). Core's adapter asks the project when the walk says `None`
  (`adapter.rs:156-157`), which is `Elsewhere`; the executor's `available` (`!= Some(NotYetRead)`) and `absent`
  (`is_some()`, `linked.rs:70-73`) read `Absent(..)`. The combined answer `LanguagePort::supports` keeps `Absence
  { Reads, Because }`: once both engines are asked nothing is elsewhere.
- **`WalkUseCase::source_words`, `WalkEngine::source_words` -> `Option<SourceWords>`** become `-> SourceWords`, an enum
  `Declared { identifier, columns }` (python, rust, typescript, the tip's struct) or `Undeclared` (the six that
  inherit the default `None`). `Undeclared` is what the executor's `None` gave: `is_identifier: |_| false` and no
  spelled column (`first.rs:44`, read at `check_session.rs:74`).
- **`NumberedReader::visit(.., Option<&dyn FileProject>, ..)` and `NamedRequest.project: Option<&dyn FileProject>`**
  become `&dyn FileProject`, always handed and called only when needed. The tip leaves a source's `environment` empty
  only for a file whose language does not use the project (`takes_environment`, `source.rs:66`), and such a language
  never calls it; every request has a repository authority. Application/execute's `ScanFile.observe` already hands
  the same view to every file. It reaches only `named` (the tip's `Numbered.project`), which carries the two named
  relations
  (5L).
- **`FileRows { partial: Option<ToolMessage> }`** (all that is left after the rows moved into the sink) becomes
  `enum FileRows { Complete, Partial(ToolMessage) }`.
- **`FileProject::roots -> Option<&[String]>`** becomes `search_scope(&self) -> &ProjectSearchScope`, the listing's own
  `Declared(roots) | Undeclared`, which the tip already builds from the same `Authority::Scoped` (`project.rs:365`;
  `roots` answers `Some` from it at `project.rs:632`). Nothing calls `roots` at the tip; kept as designed.
- **`contract::conformance_with`** (reconcile, from the languages sheet): the SDK's kit had it beside
  `conformance`, with `FixtureText` and `FixtureRefusal`, and it moves here with the kit (api.txt section 4, +3 lines).
  The callback returns Configured(link) for an explicit supported configuration and Inherit to use the supplied link.
  `conformance` runs the linked language itself instead of passing `|_| Ok(None)`.

Callers on other sheets are applied (reconcile).

### 5u. Domain pattern

- **Renames followed** (the domain pattern, symbols' and relations' Callers): `pub use
  ryo_symbols::{Intern,
  Lookup}` (were `InternUseCase`, `DictionaryUseCase`; no longer sealed, V27 rest, V30); the six relations free-function
  re-exports (`all`, `diagnostic_id`, `node_id`, `node_position`, `term_symbol`, `unknown_symbol`) become `pub use
  ryo_relations::{Catalog, CatalogService, Cells, CellsService, Terms, TermsService}`, and the nine languages call the
  methods
  (python's and go's `const fn unknown` drop `const`); fill items import `ryo_symbols::Intern`. The language's own
  `ParseUseCase`
  and `SyntaxPort` (main's reader, retired in section 5) are not ryoql's and keep their names where they are quoted or
  retired.
- **nu-hex 0.4.0** (, tm-entries.md 5b): `src/domain/connection/` is a concept. Its interface `Connection`
  (crate-internal)
  D3: `Connection` is public (the nine call it) with five methods, `file_source` (taking the kit, decision 16), `fixed`,
  `syntax_error_rows`, `filled`, `filled_keyed`; `link` is `LanguageConnection::new`, the value's construction.
  Before: holds the six calls that were free functions in its `service.rs` (`link`, `file_source`, `fixed`,
  `syntax_error_rows`,
  `filled`, `filled_keyed`), on the stateless `ConnectionService`; values move out of `types/`. The author-library
  modules take
  the same shape (Files, below). Five tests: callers = the walk and project use cases and the language port's adapter;
  crossed
  once per language (`link`), per file (`file_source`, `syntax_error_rows`) or per filled relation (`filled`,
  `filled_keyed`),
  never per row; fixture = the real service over the fixture language; second backend = a connection over a dynamically
  loaded language; no `Option` (OWNER pass), no bare primitive.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-language`, `nu-hex-language`,
`idiomatic-rust`;
tm-entries.md):
rows V14, V59, V70, V71, V86 FIXED; V27 FIXED for `WalkUseCase`/`ProjectUseCase` and, with V30, PENDING for the root
re-export of
`ryo_symbols::{Lookup, Intern}` (the symbols crate is logic-only; the owner's primitive set decides how domain code
reaches interning).

- **Full paths** (`import-directions`, entry `directions-root`, V27):
  `ryo_language::inbound::use_cases::walk::interface::WalkUseCase` and
  `...::project::interface::ProjectUseCase` on every line, here and in the nine languages. Both are SDK-facing contracts
  whose
  `fixtures/contract.rs` the languages run, so `use-case-methods` lets them keep their several methods.
- **`LanguagePort` has its adapter here** (`extension-point-ports`, V59): `LanguageLinkedAdapter` in
  `src/outbound/language/adapters/linked/adapter.rs` (pub(crate)), built by
  `ryo_language::outbound::language::factory::linked(Languages)`.
  `Languages` stays the plain list a user writes (`Languages(vec![..])`, sdk decision 4) and no longer implements the
  port; its
  `reads`/`skipped` calls make it a behaviour value. `impl LanguagePort for Arc<L>` goes (`no-sync-in-public-api`).
- **No bare bool** (V14): `includes_expansions -> ryo_relations::Expansions`; `recognizes(.., LanguageNaming)` and
  `WalkRequest.naming`
  (was `explicit: bool`; execute's `ScanFile.naming` names the same type); `uses_project -> ProjectUse`;
  `fills_are_complete ->
  FillCompleteness`; `spells -> TextCarriage`; on `WalkUseCase`, `Fillers`, `WalkEngine` and `FactSource` alike.
- **Typed declarations** (V14): `FileRelation { name: NameRef<'static>, columns: &'static [FileColumn] }`;
  `SourceWords::Declared { identifier: &'static dyn IdentifierTest, columns: &'static [DeclaredColumn] }`.
- **No callable domain field** (`no-callable-domain-fields`, V71): the identifier test is the value trait
  `IdentifierTest::classify(NameText) -> WordForm`,
  which python, rust and typescript implement on a unit type over the same library calls (`is_identifier`,
  `ra_ap_syntax::utils::is_identifier`,
  `is_identifier_name`); the screen calls it per candidate word as it called the pointer.
- **`link` takes the engines by value** (`no-sync-in-public-api`, V70) and shares them inside the connection, so
  `LanguageConnection`
  still clones cheaply; `UNAVAILABLE_CAPABILITY` is a `Why`.
- **Behaviour values** (V86): `LanguageConnection`, `NumberedWalk`, `Languages`.

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod outbound; pub mod domain;`, `#[cfg(feature = "fixtures")] pub use
  inbound::use_cases::walk::fixtures::kit::contract;`, and the flat re-exports (types, value traits,
  the author library, section 4b) with no use case. D2: no contract file at the crate root and no macros directory: each
  `#[macro_export]` macro sits in the `service.rs` of the concept it expands (PATTERN.md section 2) and is exported at
  the root as before
- `src/inbound/use_cases/walk.rs`, `walk/interface.rs` (`WalkUseCase`), `domain/connection/types.rs` (`Fillers`,
`FillItem`,
  `KeyedFillItem`, `FileVisit`, `IdentifierTest`
  as value traits; `WalkRequest`, `RelationNeeds`, `NamedRequest`, `FileRelation`, `FileColumn`, `SourceWords`,
  `DeclaredColumn`, `Spelling`, `WordForm`,
  `LanguageNaming`, `ProjectUse`, `FillCompleteness`, `TextCarriage`, `Fill`, `FillExtent`, `FileRows`, `Coverage`,
  `Recognition`, `WalkVocabulary`, ..),
  `domain/connection/errors.rs` (`WalkError`), `walk/fixtures/contract.rs` (the conformance the languages run),
  `walk/service.rs`
  (`fills!` and the fill macros of fillers/types.rs:195-419, about 306 lines; D2).
- `src/inbound/use_cases/project.rs`, `project/interface.rs` (`ProjectUseCase`), `domain/connection/types.rs`
(`ManifestItem`,
  `ProjectRequest`, `ProjectEntries`,
  `Resolved`, `Support` and its private `Answer`, the `declared::Manifest` seal, ..), `project/service.rs` (the tip's:
  `reads_manifests`, `manifest_readings!`, `absent_manifests!`, the `ProjectEngine` blanket impl; with `absent`, and
  `reads!`'s manifests arm and its statements, about 380 lines; D2, I2), `domain/connection/errors.rs` (`ProjectError`),
  `project/fixtures/contract.rs`.
- `src/outbound/language.rs`, `language/interface.rs` (`LanguagePort`), `language/types.rs` (`Answers`,
  `RelationAnswer`, `Absence`, `RelationList` dropped with describe;
  `ProjectAnswer`, `ProjectToRead`, `ManifestReading`, `UnknownReasons`, `LinkedNames`), `language/errors.rs`
  (`LanguageError`), `language/factory.rs`
  (`linked`), `language/adapters.rs`, `language/adapters/linked/adapter.rs` + `adapter_test.rs`,
  `language/fixtures/fake.rs`, `language/fixtures/contract.rs`.
- `src/domain/connection.rs` (`pub mod interface; pub mod service;`, the rest private), `connection/interface.rs`
  (`Connection`, public: `file_source`, `fixed`, `syntax_error_rows`, `filled`, `filled_keyed`; D3)
  (nu-hex 0.4.0, concept 0.2.0, PATTERN.md), `connection/service.rs` (+ `service_test.rs`: `ConnectionService`, `impl
  Connection for ConnectionService`; the six were free
  functions; D2: also `link!`, `catalog_names`, `language_crate_version!` and the private `FileSource`, `place_word`,
  about 290 lines), `inbound/use_cases/walk/fixtures/kit/contract.rs` (the kit `ryo_language::contract`, D2),
  `connection/types.rs`
  (`WalkEngine`, `ProjectEngine`, `NumberedReader`, `FactSource`, `FileProject` as value traits; `NumberedFile`,
  `FileFacts`, `LanguageBuild`, ..); values `connection/language_connection.rs` +
  `connection/language_connection/value.rs` +
  `value_test.rs`, the same for `languages`; inbound/use_cases/walk/numbered/value.rs owns NumberedWalk and its
  WalkEngine impl (`LanguageConnection::new` in its `value.rs`, D3).
- `src/domain/fixed_names/checked_names/value.rs` + `value_test.rs` (`CheckedNames`, `TryFrom<&[NameText]>`; D3);
  `src/domain/kind_index/service.rs` gains `kinds!` (about 215 lines) once relations hands its rows over (the contract
  review,
  Needs other crates).
- The author library (section 6): each of the tip's domain modules (`domain::words`, `domain::targets`,
  `domain::shapes`, `domain::names`, ..)
  is a concept under nu-hex 0.4.0: `interface.rs` named for its directory (`Words`, `Targets`, `Shapes`, `Names`, ..)
  whose methods are the
  module's public functions, same names, on a unit `<Dir>Service` in `service.rs`; its types and values as above. The
  flat re-exports
  carry the interfaces and services; the nine languages call the methods (as relations' `Terms`). The 119 author-library
  listing lines
  (section 4b) are restated as those methods when this listing is regenerated at the build.
  done in api.txt section 6: 14 concepts (`builders`, `decoded`, `element_reads`, `expansion_marks`, `files`, `flow`,
  `keys`, `names`,
  `notes`, `project_context`, `shapes`, `symbol_table`, `targets`, `trees`), 69 methods with the tip's signatures and
  `&self` first,
  explicit lifetimes where an answer borrows a parameter other than `&self`; `elements`, `expansions` and `symbols` are
  renamed
  directories because their interface may not take the name of the value `Elements`, relations' `Expansions` (now
  re-exported for
  the languages' `includes_expansions`) or the root `Symbols`; the tip's duplicates of root and tree types are those
  types; the
  root `entry_state`, `primary_role_from_manifests`, `search_roots` are now methods; ten methods keep the tip's
  `Option`.

### 5v. No Option in the author library

Owner: "optional is moronic"; "every time that you find an optional tease it apart fo more specific methods". The
ten methods of section 6 that kept the tip's `Option` are taken apart (api.txt lines tagged ``):

| method (tip) | answer now | the tip's `None`, named |
|---|---|---|
| `decoded_at`, `property_at` (decoded/service.rs:17, :23) | `DecodedText<'e>`: `Text(NameText)` | `Unrecorded` (no value at the element), `NotUtf8` (bytes not text) |
| `first_token_text` (elements/service.rs:257) | `FirstToken`: `Text(Symbol)` | `NoToken` |
| `push_key_word` (keys/service.rs:72) | `KeyWordPush`: `Pushed` | `IndexPartial` (no room; the index keys no class) |
| `child_class`, `shape_class_at` (shapes/service.rs:202, :143) | `ShapeClass`: `Class(Position)` | `Unclassed` |
| `prepare_shapes` (shapes/service.rs:63) | `PreparedShapes<'a>`: `Ready(ShapeClasses)` | `IncompleteSyntax`, `Partial` |
| `place_of` (symbols/service.rs:100) | `PlaceLookup`: `Found(NamePlace)` | `NoCrossFilePlace`, `NoFilePlace` |
| `text_of` (symbols/service.rs:121) | `SymbolText<'a>`: `Text(NameText)` | `NoBytes`, `NotUtf8` |
| `search_roots` (project_context/service.rs:46) | goes (NO LONGER PUBLIC) | it only unwrapped `ProjectSearchScope`, already `Undeclared` / `Declared(roots)` |

Each enum sits in its concept's `types.rs` (symbol_table gains one) and is re-exported flat. The callers are the
languages' (languages sheet 5v). With this, no public line of any listing names `Option` (check-plain now flags it).

### 5w. Enum variants listed

Nineteen enums were listed bare; each lists the tip's variants now (2a207464c, path and line in its first variant's
tag):
`FieldRequest`, `NoteRequest`, `Spelling`, `SyntaxCompleteness`, `ObservedEntryState`, `PrimaryFileRole`,
`ProjectError`,
`ProjectSearchScope`, `LanguageError`, `ManifestReading`, `FixedNamesError`, `Sample`, and the library's `FlowEdgeKind`,
`FlowStepKind`, `ShapeWord`, `Noted`, `ShapeExtent`, `ShapeStep`, `TargetReach`. Payloads are named:
`Spelling::LastSegment`
holds the new `SegmentSeparator(pub char)` (the tip's bare `char`), `LanguageError`'s reasons are `ToolMessage` (the
tip's
`String`), and `ShapeWord`'s two-word variants are struct variants (`Child { field: FieldCode, child: Position }`,
`Token
{ kind, text }`, `Property { property, text }`).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public
lines: 627 before, 626 after (586 USE CASES, 21 PORTS, 19 FACTORIES). 1 lines are listed private, each with its
reason. PORTS: `LanguagePort` stays here, because project, describe, lint and validate use it (several unrelated
crates). A1/A3:
the listing now has `LanguagePort` and its answers under PORTS, where this paragraph put it (it sat under USE CASES);
its users are project, lint, validate and the two edges, describe being dropped; counts after the review: 562 USE CASES,
38 PORTS, 82 FACTORIES, 1 listed private Also PORTS are the traits the nine languages implement (`FillItem`,
`KeyedFillItem`, `ManifestItem`, `declared::Manifest`, `ExpectedRow`) and the conformance kit. USE CASES: the walk and
project use cases, the engine-facing calls execute and project make (`WalkEngine`, `ProjectEngine`, `NumberedReader`,
`NumberedFile`, `LanguageConnection::walk`/`project`/`name`/`build`), the author library (the 14 concepts) and the
section 4b re-exports. Every name a language must build stays public, as the owner asked. FACTORIES:
`outbound::language::factory::linked`, `link`, `NumberedWalk`. D3, A4: `link` is `LanguageConnection::new`; the 15 unit
services (`ConnectionService` and the author library's 14) and their `Clone`, `Copy`, `Default`, as relations' unit
services. **The dictionary in `FactSource::fill` is not injected.** The `&mut Dictionary` it takes is the file's own
words (`NumberedFile.fact_words`, M13): the reader's per-file layer over the language's base, cleared per file and
lent with the file. It is not long-lived, so by PATTERN.md section 7 it stays in the reader and is lent per call. The
same
holds for `render`, `Fillers::<relation>` and `FillItem::fill`. Promises unchanged.

### 5L. Leaks (checks/leaks.py)

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- **A language's own relation has its first users.** `WalkUseCase::named_declarations() -> &'static [FileRelation]` and
  `Fillers::named(.., NamedRequest, &mut dyn TableFill)` (5a: no language declared one before): languages/python
  declares
  `indent-region` and languages/rust declares `mention`, both moved out of the catalog (domain/relations 5L; owner D2:
  "2. no fix it right now"), read on build 139's named path (decision 1). The kit's expected rows of the two
  go with them (moves.tsv row 94).
- The kit's and the walk's docs name no language (rows 26, 54, 66); the decoded-number cases are introduced in logical
  words
  and the Oxlint rule's cases stay in its pack (row 97).

### 5df. Data flow (dataflow.md)

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is
tagged `..`. Build 139's mechanisms are moved, not redesigned.

- **Four producers restored** (dataflow.md D16; dataflow.py: no producer). The author library's reads take values no
  listed call made:
  `Elements` (`ElementReads`, `Decoded`, `Shapes::prepare_shapes`, `Builders::table_builder`), `RetainedKeyIndex`
  (`Keys`), `ShapeIndex` (`Shapes`) and `Lossless` (`Trees::lossless_*`, `fill_to`). Build 139's: `Elements` derives
  `Default` (domain/elements/types.rs:138; a language writes `languages::Elements::default()`, rust
  walk/contract.rs:82),
  `impl<Class, Word> Default for RetainedKeyIndex` (domain/keys/types.rs:160), `ShapeIndex` derives `Default`
  (domain/shapes/types.rs:20), and the public `trees::lossless(builder, start)` (domain/trees/service.rs:15; the SDK's
  `ryo::languages::lossless`), listed as `Trees::lossless` beside its five siblings (it was under NO LONGER PUBLIC).

Shared vocabulary (FileVisit, FactSource, Fillers, WalkEngine and numbered file types) lives in domain/connection.
The inbound walk imports that vocabulary and defines NumberedWalk and its WalkEngine implementation in walk/numbered/value.rs.
The numbered.rs module contains declarations only. The crate root re-exports NumberedWalk.
The link factory passes walk and instruments to its fallible constructor.

Ok(Resolved) keeps readable manifest rows and appends every refused path with the contributing language’s name.
Continue to the next language after that reply. Err(ProjectError) stops the operation with its formatted reason.
Keep the given inventory ordered as supplied. ObservedEntries stably sorts its lookup batch and preserves duplicate
receipts. Missing lookup, ambiguous path and Unknown give Unknown; one explicitly observed Missing gives Missing.
The conformance folder check uses catalog names and the linked walk’s named declarations with dashes replaced by
underscores. Reject unknown folders. A declared spelled kind needs a positive fixture. A file fill keeps the exact
cause and missing value from its first partial or partial_at call, irrespective of the reported file.

The four route entries take a final mutable Collect. In sorted traversal, finish the syntax digest and canonical IDs
before clearing and reborrowing the collector for semantic rows. Recorder and verifier use identical digest boundaries.
Project supplies ProjectFileRows to the erased per-file entry. Its generic provider writes directly into the concrete
sink. On success drain_into forwards typed rows in emission order and preserves relation, file, cause and missing kind
for partial reports. Discard the sink on failure. SourcePath and inventory FilePath lend their spelling through AsRef.
ProjectAnswer.consulted carries paths. Replay probes their state when it constructs the population proof.

Language fixtures build typed rows supplied by the kit. expected_rows and ManifestExpected::rows read ExpectedRow::RELATION
and call cells on each row in order. Conformance consumes the resulting Fixtures.relations and Fixtures.manifests.

Conformance, conformance_with and project take a final mutable Collect built with the caller’s CountingStore.
Nested reads clear and reborrow it, checking rows through read/read_named. The project_rows helper runs resolution and
manifest readers even for an empty file list. The named corpus recorder writes the verifier’s sorted traversal.

File fills use the lent fact dictionary. NumberedWalk interns the empty spelling, then the checked fixed names in
order and freezes the base. Each worker opens independent fact and named layers and clears both before a visit.
Bind the needed symbol suffix after filling the columns. For C columns count C takes and C submissions.
Construct text kinds from the walk’s spells. TokenLinks enumerates the provider’s actual ordered links.
Supply current reader presence and token-order availability. A reader override wins before native schema selection.
A named read uses the owning declaration for surviving programs, with partials kept by relation, file and kind.
Supply the vocabulary width to FileTreeWriter. Preserve no-fill on invalid coordinates. Decode embedded logical text
including WholeHost.
A generic traversal helper may use a recording writer. Complete walks classify fields and finish on the real writer.
Keep the 41 optional capability mappings and the separate baseline answer. Number fixed terms in DeclarationKind
iteration order with IntoEnumIterator in scope. Use the shared catalog membership bound on generic relation items.

The FileProject supplied per visit carries the caller’s lookup scope. Upgrades section 5 changes no language API
or move row. The Python one-worker CPU cell must improve beyond noise with identical membership rows. The gate
records remaining fastapi observe_entry instructions against 693.3 M. Cross-file dotted-path reuse remains open.
Section 7 uses whole general-relation fills. The I001 rewrite belongs to benchmarks; its fastapi one-worker target
is 0.22 s with identical findings. A narrower import relation or an extra language fill path has no agreed design.

Pass the parser closure and collector into allocations_of_linked once for the suite. Read walked and parser from each
SampleAllocation before comparing block counts. Run the cases serially in an isolated executable with dhat as its
global allocator. Prepare inputs outside both windows.
For each sample pair three warmups, then measure 20 walked reads followed by 20 parser-only read_tree
traversals with the no-output builder in separate block-delta windows. Use identical path, bytes, file id and unwanted
notes
and fields. Require walked blocks <= parser-only blocks. The allocating-library control passes and the greedy
per-element reader fails.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| walk feature, 8 scenarios (lends a file, keyed fills, fixed word, growth, harness rejects, refuses) | `L/inbound/use_cases/walk/acceptance.feature` at the tip | carried; steps naming `NodeTable`/`FileWords`/`FilledColumns` restated against the tree (`ryo_tree::FileTree`), the run's `Dictionary`, a `TableFill` double |
| parse feature, 2 scenarios | `L/inbound/use_cases/parse/acceptance.feature` | restated against `WalkUseCase` (the same facts: refuses; says what the language is) |
| project feature, 1 scenario | `L/inbound/use_cases/project/acceptance.feature` | carried |
| routes against frozen rows (4) and frozen (3) | `L/inbound/use_cases/parse/fixtures/{routes,frozen}.rs` | carried; it is the "one law for every language" each language runs |
| `only_a_leaf_has_text_whatever_the_kind` | `L/inbound/use_cases/walk/numbered.rs` | carried, restated on the tree (`ryo_tree::FileTree`) |
| facts, fillers, fixed_names service tests (6), walk use case (3), project use case (2) | the tip | carried; the facts words tests go with symbols if its decision 3 is taken |
| `node_table/service_test.rs` (1) | the tip | to the store (its sheet) |
| the 3 compiler cases at the tip | `tests/ui/` | carried: two here; `fail_relation_defined_by_a_language` goes to domain/relations, beside the seal it proves (one copy) coverage check |
| the SDK's trybuild runner and its 14 cases (10 `fail_*`, 4 `pass_*`) | tip `crates/sdk/tests/ui/` | **carried here with the macros** (sdk sheet section 6), 11 of them: `fail_declaration_without_kinds` and `fail_read_item_written_by_hand` are left behind (their subjects go) and `pass_rule_policies`, which tests the linter's types, is edges/sdk's (its tests.tsv); the cases join `tests/ui/`, this crate's runner globs them, `ryo::languages::` paths become `ryo_language::`, the .stderr re-recorded item f; the sdk sheet sent them here but no row took them; tm-entries.md's `sdk-*` entries are retired |
| `fail_parse_missing_a_relation`, `fail_reader_writes_another_relation`, `fail_builder_reaches_the_table`, `pass_every_relation_answered` | main `tests/ui/` | **restored and restated**: `fail_fillers_missing_a_relation`, `fail_filler_writes_another_relation`, `fail_walk_reaches_the_tree_layout`, `pass_every_filled_relation_answered`. That makes 6 `fail_*` (7 with decision 3) against the template's minimum of 8; which other of main's lost cases have a meaning on the walk is not checked main's `tests/ui` has 14 cases; 3 are at the tip (carried), 4 restated above; of the other 7, 3 have a subject on the listing and are restated (tests.tsv, added): `fail_parse_missing_capabilities` (`WalkUseCase::capabilities` has no default), `fail_support_built_without_an_item` (`Support<T>` made only by `reads`), `pass_crate_private_file_model` (`Fillers::File`); 4 name types the listing does not have (`Semantics` 2, `Completion`, a reader's `visit`), their properties held by `fail_fillers_missing_a_relation` and `fail_filler_writes_another_relation`. So 8 `fail_*` (9 with decision 3).  |
| the allocation row | `"allocation::language::reading_allocates_as_the_parser_library_does",`  `@f4ae3bd802:crates/ryo/crates/language/tests/allocation.rs:16` | **restored**, restated on the walk: a walk into the tree (`ryo_tree::FileTree`) allocates as the parser library does |
| a key clause on an undeclared column fails to compile | — | **MISSING** (new with decision 3) |
| a parser failure: the walk answers `Library`, the visit `Unsupported`, as build 139 (`numbered.rs:141`) | walk use_case_test `fails` | **restated** (decision 14) |
| the port refuses two languages that name different unlisted manifests, and a changed observation receipt | build 139's adapter (core adapter.rs:215-233), untested | **MISSING**: `the_port_refuses_two_languages_that_name_different_unlisted_manifests`, `the_port_refuses_a_changed_observation_receipt` (tests.tsv) |
| a fill writes every column of every row whatever the `Demand` | — | **MISSING**: `a_fill_writes_every_column_of_every_row` (decision 12) |
| a named relation writes its declared columns in order | — | **MISSING**: `a_named_relation_writes_its_declared_columns_in_order` (REQ-LANGUAGE-7) |
| fixed names that repeat are refused at link | — | **MISSING**: `a_language_whose_fixed_names_repeat_is_refused_at_link` (decision 13) |
| each language reads only its own project notes | build 139's adapter filter (core adapter.rs:26-51), untested | **MISSING**: `each_language_reads_only_its_own_notes` (decision 10) |
| ADV: a fill allocates no column in steady state (the restored allocation test, run on two files: the second fill's columns come from the sink's pool) | — | **MISSING** (guards rows 25 and 37 against the by-value `TableFill::column`) |
| a fixed word is its place in each language's own words, for two languages linked together | the place + 1 doctest at facts/service.rs:96-108 | **restated** as `a_fixed_word_is_its_place_in_each_languages_own_words` on each reader's `fact_words` (tests.tsv) |
| the growth harness runs for all nine languages | — | not checked (section 11) |

## 7. Perf gains it carries

Every row of `perf-gains.tsv` whose crate column names language (11 rows; rows 3, 31, 33, 45, 56 name `languages/python`
and are listed because the brief asks for every row naming language):

| Row | Gain (measured) | What in the draft keeps it |
|---|---|---|
| 3 | general relations instead of Python-only ones (a loss build 139 carries: fastapi +12%, dagster +16 to +27%) | every fill whole, as build 139 (decision 12, M49): the contract neither narrows nor widens the loss; `FactSource::fill` still takes the plan's `Demand`; the fix of the loss is a later perf iteration (ryo-fmx3.1.16.13) |
| 4 | project environment only for languages that use it (+25% CPU, +70 MiB without) | `WalkEngine::uses_project()`, declared once at link time, read before any file; the duplicate on `FileRelations` goes |
| 5 | one numbered column visit for all nine (Go 15.78 -> 14.40, hono 1.38 -> 1.29) | `NumberedReader::visit` once per file, one hand-off shape for all nine; columns cross through `TableFill::column`, never a row writer across the boundary. ADV: the per-row `dyn` inside the nine (their helpers' `&mut dyn Rows`) stays until the languages sheet makes them generic |
| 12 | fill on first use (not measured) | `NumberedFile.facts: &mut dyn FactSource` lent for the whole visit; `fill` called per relation when a step first reads it, at most once per relation per file (ADV: stated); `fills_are_complete` kept |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | one `visit` per file; every relation filled from the same lent view (`Fillers::File`); kept by `TableFill::take` and `column` (table S1; 5s): the fill takes each column from the store's spare, so no column allocates per fill |
| 31 | binding rules and import sorting read provider facts (nine rules 1.82 -> 0.87 s) | `Fillers` has one function per `Filled` relation of the catalog, generated (`each_relation!`): a fact the language holds is a relation it fills; nothing language-specific in the contract |
| 33 | child ids placed by parent; model and fact columns deferred (first half 1.83 -> 0.70) | `walk` writes the tree in one pass through `TreeWrite` (`enter_node`/`token`/`leave_node`); fact and model columns are built only inside a fill (the per-file view's model "built on first need") |
| 39 | native reads as columns; text cells to symbol ids through a word cache (Django 16.29 -> 13.93) | whole columns, one `TableFill::column` call each; each file's words stay the reader's per-file words (`NumberedFile.fact_words`, cleared per file, build 139's `FileWords`), and the store's lent-column read translates them through the word cache once per column, as `fact_view` does (mechanisms.md M13); a fixed name is its place + 1 in those words (`Connection::fixed`) |
| 44 | facts as columns; one parse per file (Django 32.46 -> 28.08) | one `visit` per file holds the parse; `fill` writes columns |
| 45 | 21 rules as per-candidate checks (19.93 -> 15.00) | nothing here forces a whole-file form; the contract is neutral to rule text |
| 56 | heavy rules start from a cheap decisive test on a filled fact (dagster 15.17 -> 13.21; suppression 2.651 -> 0.680 s) | `fragments/noqa-ranges.ryoql` reads `indent-region`, python's named relation (owner D2), read once per file on build 139's named path; gate-outcome.md section 8.4's Ruff suppression cell on dagster measures it |

Room for gains not yet had: per-row `dyn` removed from the fill (5d) is a cost the tip pays on every row filled
(not measured); a fill narrowed by the plan's `Demand` is a later perf iteration (M49).

## 8. Benchmarks that cover it

| Benchmark | What it names here today | After the draft |
|---|---|---|
| python `fillers` (tip only; per relation `ns-per-element`, `ns-per-element-4n`, `growth-percent`; **no Asymptote lock holds them** at either revision and the bench is not registered at the tip (benchmarks sheet G11); the lock to add: register it as a `[[bench]]` of the python crate and seed its three measures in the `bench` operation's lock, `crates/ryo/.asymptote/operations/`, benchmarks decision 5) | `self, CellWord, Column, Count, FactAnswer, FillExtent, FilledColumns, NodeTable, Relation,`  `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:13` and `Walk, Wanted,`  `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:14`, and `ryo_python::walk()` | same measures and names; `NodeTable` -> the tree (`ryo_tree::FileTree`), `FilledColumns` -> ryo_table's fixture `CountingStore` writer (`Tables::write`, its `TableFill`), the rows read back through the lent reader (`TableRead::cell`, `column`), `Wanted` -> `Demand`, `CellWord` from the table. Its walk fixture is the only caller of a language's `walk()`; `no-cell-copies` applies to fixtures too (owner: "No, no exception") |
| python `manifest_reading` (main and tip) | `Project` through the SDK | unchanged |
| the provider bench of each language (`benchmarks/provider/bench.rs`: nine on main, go only at the tip), typescript `embedded` and `manifest_reading` (main only) | the SDK's `Parse` | the languages sheet's to restore or retire; each would call `WalkEngine` |
| the lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) | the SDK only | untouched; they are the measure of rows 3 to 44 |
| the allocation test (main only, a test not a bench) | `tests/allocation.rs` | restored (section 6) |

The bars this crate answers for: the fill share of CPU (13% on the latest split, plan 10.4) and the per-file parse; no
bar cell of its own.

G2: the gate reads no stderr key or tracing event of this crate: the language code at build 139 writes none
(`git grep -n 'eprintln\|tracing::' 2a207464c -- crates/ryo/crates/language/src` finds nothing), and the SPIKE fill
counters
(`RYO_X_FILLS`, gone) are read by no script in `tm-int/scripts` or `one-engine/scripts`.

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, measure
IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments`
(each crate's spec.md section 9; PATTERN.md section 9)
CROSSED: per file

- **Imports.** Today `relations` only (Tastemaker tip line 29). Drafted (J3: and `measure`, the injected kit, as the
  IMPORTS line says): `table` (`TableFill`, `CellWord`, `Count`,
  `NameText`), `tree` (Made: `TreeRead`/`TreeWrite`, `FileTree`, `FileTreeWriter`, `KindSet`, `KindBits`, the
  tree's words), `symbols` (`Dictionary`), `relations` (the catalog, `Symbol`,
  `LanguageName`, `KindVocabularies`), `operators` (`Demand`, `RenderRequest`, `RenderOutcome`, which stay operators'
  by the contract review section B; decision 4). No `store`: the tree is a domain crate (decision 2, Made), so this
  crate has no outbound-to-outbound edge (decision 7). The languages' allowlist
  (tip line 22, SDK only) gets a new version naming `idiomatic-sh-ryo-language` only.
- **No layout word in a signature.** Removed: `NodeTableBuilder`, `NodeTable`, `FilledColumns`/`FilledColumn`,
  `FileRows.columns` (`pub columns: Vec<FactColumn>,`
  `@2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:47`),
  the `node_table` readers handing out `&[u16]`. Kept and logical: `Relation`,
  `Column`, `CellWord`, `ryo_tree::FileTree` as an opaque type.
- **How often it is crossed.** Per request: the metadata (`recognizes`, `skips`, `vocabulary`, `coverage`, ...),
  once at load. Per worker: `open` (M13: `open` makes the reader's per-file words over the language's base). **Per file:
  `NumberedReader::visit`,
  one `dyn` call** (and its callback); per relation within a file (a set): `FactSource::fill`, one `dyn` call, and per
  column one `TableFill::column` call plus, once the table sheet adds it, one call for the pooled buffer (ADV).
  Per row: nothing crosses; rows are written inside the language through a generic writer (inside the nine, once their
  helpers are generic). Per node: the tree's calls, on the store's concrete type, never `dyn`. Nothing is built per
  cell or per row through the contract (the table spike's lesson, F8). The `dyn` at the file and at the fill is forced
  by
  nine languages held in one list at run time; decision 5 asks the owner to accept it.
- Project-wide entries dispatch through RowWriter. ProjectEngine::file_rows receives concrete ProjectFileRows.
  ProjectUseCase::file_rows uses a generic sink.
- **Default methods.** The rule at tip line 42 forbids them in this crate; the tip has at least 13 in the traits a
  language implements or the engine reads. The draft has none.
- **Tastemaker entries the draft changes** (new versions, never edits): the languages' allowlist (line 22) names this
  crate instead of the SDK; this crate's allowlists (29-30) add table, tree, symbols, operators (was "table, symbols,
  operators, store"; the store is not imported, tm-entries.md line 115); `collection-members`
  (59) names `FillItem` for the relations collection and `ManifestItem` for manifests and links instead of `ReadItem`;
  the ui-case count (80) holds at the number section 6 restores; `crate-language` (120) and `nu-hex-language` (181)
  carried.

## 10. Decisions for the owner

**1. One per-file contract and one linked language.**
Example: go builds its parser twice and its walk twice (`contract.rs:20` and `lib.rs:40`); the engine reads it through
`Parse::file_relations().numbered().open()` while `Walk::walk` is never called; the same language is three structs
(`Language`, core's `LanguageConnection`, `Linked`) and its metadata is answered twice (`ParseUseCase` and
`WalkUseCase`).
Why: "a single contract, never two"; the copies drift (the two `uses_project`, the error mapping at `numbered.rs:141`).
What we get: a language implements two traits (`Walk`, `Project`) and links with one call; the crate's 24 traits become
14, plus core's `LanguagePort` moved in; every
replaced method has a named successor. **My pick:** yes, as 5a and 5b. The named-relation mechanism is kept.
Accepted (owner, D2: "2. no fix it right now"; the leak rule of languages/sheet.md 5L: "we also need to
prove that language concepts and benchmark rules have no leaked into any of the ryo crates"): `indent-region` and
`mention` leave the engine's catalog; python and rust declare each as a named relation, read on build 139's named path
(`supplier.named(schemas, ..)` for the programs that survived the screen, partials kept apart,
check_session.rs:1320-1350), no new mechanism (REQ-LANGUAGE-7; mechanisms.md M51).

**2. Where the tree's type is fixed.**
Example: `walk(.., builder: &mut NodeTableBuilder<'_>, ..)` names the language's own layout; each per-worker reader owns
a
`NodeTable`. Options were: (a) every engine-facing trait generic over `T: TreeRead + TreeWrite`; (b) one concrete,
opaque tree type named here and handed in by the caller; (c) the tree stays in this crate. Why: the hot reads must stay
static, and generics through nine languages and the edges cost too much.
**Made (owner: make it now): (b), with the concrete tree in `domain/tree`** (`ryo_tree::FileTree`, written
through `FileTreeWriter`; store decision 1 and table decision 7). What we get: no generics through nine languages, no
`dyn` per node, and no outbound import for it. Every tree call 5d names now has its line on `domain/tree`, including
`is_token` (as `form_of`), `kind_codes`, a diagnostics read, `acceptance_of` and `enter_implied_node`.

**3. Keys: one statement, read from the catalog.**
Example: the doctest at `fillers/types.rs:78` is all that holds the language's `KEYS` equal to the catalog's; no engine
code asks a key (`packet.rs:210, 251`); go, rust and typescript fill five keyed relations without key bodies. Why: one
definition per concept, and the relations sheet asks it. What we get: the catalog item states the keys; `fills!`
checks its clauses against `RelationsItem::KEYS` at compile time and writes `KeyedFillItem::KEYS` from them, the
columns the item has a body for, which `filled_keyed` tests as build 139 (fillers/service.rs:93). (ADV: the relations
sheet no longer derives `is_key` from
`KEYS`, its adv A1: uniqueness and a promised keyed fill are two concepts.)
**My pick:** yes. Made (owner: make it now): a language that fills a keyed relation is not required to write
key bodies (today go, rust and typescript do not, and no engine code asks a key); `fills!` checks only the key clauses
a language writes against `RelationsItem::KEYS`.

**4. One "what is wanted" type, and where it lives.**
Example: the language has `Wanted { Whole, Key(Column, CellWord) }`; the operators draft has `Demand { Columns, Exists,
Key }` "changed: the tip's language `Wanted::Key`"; the language's `RenderRequest`/`RenderOutcome` and the operators'
are two definitions of one thing. Why: one definition per concept; the language must name the plan's type to receive
the columns a rule reads (row 3). What we get: the plan's demand reaches the fill unchanged. **Resolved by the contract
review (section B, "`Demand`, `ColumnSet`, render types"):** they stay owned by operators (the plan writes demand; this
crate already imports operators). The language names the operators' types (no redefinition) and keeps the `operators`
import. The first draft's proposal to move them down to `relations` is withdrawn.
   Accepted (owner: accept all picks for now): one "what is wanted" type: operators' `Demand` and render types, named
   here, not redefined.

**5. The two `dyn` crossings that remain.**
Example: today a fill crosses three `dyn` calls and one more per row (`fillers/types.rs:222`). The draft keeps one
`dyn` per file (`visit`) and one per relation fill (`FactSource::fill`), and one `TableFill::column` per column. Why:
the
rule says per file or per set, with the type fixed at compile time; nine languages in one run-time list cannot be
fixed at compile time without the edge enumerating them as a closed type. What we get: no per-row or per-cell `dyn`.
**My pick, made (owner: make it now):** accept the two. The column copy is gone: the fill hands each column over
by value from the store's spare (`TableFill::take`/`column`, table S1).
   Accepted (owner: accept all picks for now): one `dyn` call per file and one per relation fill is accepted (nine
   languages in one run-time list).

**6. Project row dispatch.**
ProjectUseCase::file_rows takes a generic sink. ProjectEngine::file_rows takes ProjectFileRows. Project-wide entries
dispatch through RowWriter per written row. Measure the warm and one-edit CPU cells against their noise floors.

**7. Same-layer import: the language contract imports the store** (the contract review B10).
Example: `WalkUseCase::walk(.., &mut FileTreeWriter<'_>, ..)` and `FileFacts.tree: &FileTree` named the tree
(`ryo_tree::FileTree`).
Made (owner: make it now): **no longer arises**: the tree is `domain/tree`'s, so this crate imports `tree`
(domain) and no outbound crate. `KindSet`, the tree writer's input, is `domain/tree`'s and re-exported here.

**8. The nine languages import this crate alone, through re-exports** (the languages sheet's decision 4 (a); the
contract review B10 asks the languages sheet to fix its IMPORTS line or say so). Example: a filler names
`languages::Annotates`, `Count`, `FileWords`, `NodeTableBuilder` today through the SDK. What we get: `IMPORTS: language`
holds for the nine; api.txt section 4b re-exports the 103 names (the 78-relation family as one line; ADV: 41 added,
then the tree words and `LanguageName`, then the nine of ledger L52, L59, L81 and L11, 5c).
**My pick:** yes, as drafted.
   Accepted (owner: accept all picks for now): the nine languages import this crate alone, through its re-exports.

**9. Designed members replaced although the engine never calls them** (ADV, the owner's rule: a designed contract is
not removed on dead-code evidence without asking). Example: `WalkEngine::walk_file` and `buffers` (d7d834affd, "a
language links its walk behind an object-safe handle") are called by the conformance kit, the walk use case test and
python's contract test, not by the executor; `NumberedFacts::project_structure` is called by the kit only. Options:
(a) replace them as drafted: `open` then `visit` answers `walk_file` and `buffers`; the crate's own projection of the
tree answers `project_structure`; the kit and the tests are restated on them; (b) keep `walk_file` on `WalkEngine` as
a one-file convenience over `open` + `visit`. Why: two ways to walk one file is the duplicate decision 1 removes. What
we get with (a): one per-file entry for the engine and the kit alike. **My pick:** (a).
   Accepted (owner: accept all picks for now): `walk_file`, `buffers` and `project_structure` are replaced by `open`
   then `visit`.
10. **What the project's population hands the language (dataflow.md D12).** Example: `ProjectToRead` was opaque, so
    project's
   population could not call `LanguagePort::project` or `project_entries`; `Repository` was listed as a struct but is
   the
   tip's two-case enum; `ManifestFile` had no fields. **Recommend: the tip's fields (core
   outbound/language/types.rs:113-133)
   in the language's words: `files: &[FilePath]` (corpus' `CorpusInput` is not importable here), `notes: &[Bytes]` one
   per
   file; `Repository { Disk, Given }`; `ManifestFile { path, text }`; `ObservedEntries::new(entries), stably sorted by
   path`.**
   Accepted (owner: sure.): as recommended (api.txt), and `ProjectRequest` gets the tip's fields too, made once per
   request by the linked adapter.
   Made: `notes` is `&[FileNote]` (`Unwritten`, `Written { language: LanguageNumber, notes }`), build 139's
   `ProjectNotes(Vec<Option<FileNotes>>)` (core types.rs:19-21, values stored_facts/types.rs:85-96) with the `Option` a
   named case; the adapter makes one `ProjectRequest` per language with that language's notes and an empty `Bytes` for
   every other file (core adapter.rs:26-51). Why: a language refuses another language's notes
   (rust project/contract.rs:119-127), so the writer must cross.

11. **The conformance kit's public items (A7).** Example: `pub mod ryo_language::contract` is one listing line, but
    under
   `--features fixtures` the kit is about 60 public items the nine languages write (`Fixtures { kinds, relations,
   manifests,
   semantic, shape: Option<Shape>, oracle: Option<Oracle>, unfilled }`, `node(place: u32)`, `name(&'static str)`,
   `span((u32,
   u32), (u32, u32))`,
   `want_flag(bool)`, `LibraryWalk = fn(&str) -> Walked`, `Collect { words: Vec<u64>, .. }`, the 80
   `<Relation>ExpectedRow` types). So
   the DONE WHEN listing check cannot pass, and listing them as they are breaks B1/B2 (check-plain has no fixtures
   exception, while
   Tastemaker's no-bare rules leave out `fixtures` paths). Options: (a) list the kit as the tip has it, behind
   `fixtures`,
   and give
   check-plain the exception Tastemaker already has; (b) name every primitive and `Option` of the kit (about 25 types
   renamed across
   the nine languages' fixtures). **Recommend (a)**: the kit is test-only and Tastemaker already draws that line; the
   kit's lines (the
   tip's sdk `languages/contract.rs` names, one per line) are then added to api.txt before the build, not left to the
   builder.
   Accepted (owner: "sure whatever those look fine"; then "more types should make you move faster"): every kit type
   named, no test-only exception: the kit (`ryo_language::contract`) is listed in api.txt behind `fixtures`, one line
   per item as the tip has it otherwise, with each primitive and `Option` given a named type (`NodePlace`,
   `ExpectedName`, `ExpectedReason`, `ExpectedPath`, `ExpectedSpan`, `ExpectedFlag`, `WalkSource`, `FixtureShape`,
   `FixtureOracle`, `CollectedWord`, ..; the tip's `Cell`, `Count`, `Shape`, `Point`, `Text` renamed `Expected*` where
   another listing defines the name); the nine languages' call sites follow languages sheet 5v; check-plain.py is
   unchanged.
   Owner: "no exceptcion" (the kit's `Collect` held cells copied out of a table as `CollectedWord(u64)`, which
   `no-cell-copies` cannot see): the kit holds no cells. `contract::Collect` writes what a language fills through
   ryo_table's fixture `CountingStore` (`TableWrite::row`, as the relations item tests do) and reads it back through
   `Collect::read` -> `CollectedReader` (`TableRead`, `ColumnRead`); `CollectedWord`, `CollectedRow`, `Collect::rows`,
   `Collect::count` and the `relations`/`words` lists go (api.txt NO LONGER PUBLIC); the language crate's `fixtures`
   feature forwards `idiomatic-sh-ryo-table/fixtures`; `TableRead`, `ColumnRead`, `RowNumber`, `ColumnNumber` are
   re-exported for the nine. The acceptance above stands for every other kit type.

**12. What a fill writes.**
Example: build 139 asks every fill `Wanted::Whole` (`packet.rs:210`, `:251`) and its columns writer pushes every column
of each row (`fillers/types.rs:283-288`); the first draft handed undemanded columns empty and stopped after one row
under `Exists`. Why: that changed the hottest loop with no measurement and no owner ask (mechanisms.md M49).
Made: every fill writes every column of every row; `Demand` still reaches `Fillers::<relation>` and `filled`, a demand
that is not a key is the whole relation, a key body runs only for a key the kit's growth harness asks, and a
`FillItem` body takes no demand (`fill(file, words, rows)`, as build 139).

**13. Moved code that stopped on an invalid state.**
Example: `NumberedWalk::new` ends in `.expect("walk vocabulary")` (`numbered.rs:61`); decoded and elements carry
`#[expect(clippy::expect_used)]` (`decoded/service.rs:121`, `elements/service.rs:162-191`), and a project step one more
(`project/acceptance.rs:21`). Why: the workspace denies `expect_used`, and `panic` and `indexing_slicing` fail under
`-D warnings`; no waiver is allowed. Made: `NumberedWalk::new`, `link!` and the nine `linked` answer
`Result<_, FixedNamesError>`; the private reads answer a value (moves.tsv rows of decoded, elements,
project/acceptance).

**14. A parser failure through the numbered walk.**
Example: `NumberedWalk` maps every walk error to `ParseError::Unsupported` (`numbered.rs:141`), and the executor prints
that error's text as every rule's refusal (`check_session.rs:1641`). Made: the walk answers `WalkError::Library`, and
the numbered visit answers `WalkError::Unsupported` for any walk failure, as build 139. Why: the code's way; any other
text changes the answer of every rule refused in that file.

**15. Rendering findings' texts.**
Example: `Fillers::render(file, RenderRequest) -> RenderOutcome`, one text a call (`facts/types.rs:121`). Made:
FactSource renders one request into a file-space outcome. Execute interns its spelling in run order. Operators
measures the outer step once, including row counts.
An unprovable text answers `RenderOutcome::Unsupported(RenderReason::from(u8::from(reason)))`: relations'
`UnknownReason` handed
over by its number (operators imports no relations), which operators prints as build 139's "unresolved render in
{context}: {reason}" (packet.rs:484; ledger L81).

**16. How a walk makes the `FactSource` it lends.**
Example: all nine walks call build 139's public `fillers::file_source::<W>(&mut file)` (toml walk/contract.rs:64);
the first draft made it private. Made: `Connection::file_source(file, &I)` is public and takes the kit the walk holds.
Why: a language could not otherwise lend its file, and only this call sees a fill's rows and answer, which
`language.fill.<relation>` counts.

**17. How the crate's own integration targets reach its fixture language.**
Example: build 139's `walk::fixtures` is public behind `fixtures` (walk.rs:9-10); tests/allocation.rs, tests/points.rs
and the bench see only the public interface. Made: `walk::fixtures::linked<I>(I) -> Result<LanguageConnection,
FixedNamesError>`, behind `fixtures`. Why: structure; the fixture language is linked as a language links.

**18. Who makes the kit's store.**
Example: `contract::Collect` writes through ryo_table's fixture `CountingStore`. Made: `Collect::new(CountingStore)`,
the store re-exported as `ryo_language::CountingStore`. Why: everything a crate uses is handed in through `new`, test
support too.

**19. What the allocation row and the walk cases are.**
Example: main's kit had `allocations_of_linked` (sdk contract.rs:217), counting with `dhat`. Made:
`contract::allocations_of_linked(link, dir, library, collect) -> WalkAllocations` (per sample, walked and parser blocks
after paired warmups) and `contract::walk(&impl WalkUseCase)`, behind `fixtures` (ledger L59). Why: a language imports
`ryo_language` alone; its test compares each sample with its parser library alone.

**20. How a test sees `language.projection.<relation>`.**
Example: the projection is the kit's, and a test sees only the public interface. Made: the kit's six projecting
entries take `&impl Instruments` and enter the point around each projection (ledger L59). Why: otherwise no
`RecordingInstruments` reaches the point.

## 11. Not checked

- `kind_names` (from `ParseUseCase`) equal to `Fillers::vocabulary().kinds` in all nine languages: assumed from go's
  code (both from `kinds()`), not compared. Same for `stable_fields` against `vocabulary().fields` (rust and
  typescript override `stable_fields`, but `NumberedWalk::fields` always answers `Some` and the executor asks it first
  (`linked.rs:61`), so their override is never reached; whether the two lists are equal was not compared). compared in
  all nine at 2a207464c: `kind_names` and `vocabulary().kinds` are the same expression, `kinds().map(kind_name)`, in
  each; `stable_fields` is overridden by rust and typescript only, with the same expression as `vocabulary().fields`
  (`fields().map(field_name)`), and the other seven take the empty default, never reached (`linked.rs:61`). So
  `vocabulary()` is the one source.
- Whether the growth harness (`grown`) runs for every language, and so whether the key rule of 5e is held anywhere for
  go, rust and typescript. it runs for python only: `grown` fixtures and the growth contract test exist in
  `languages/python` (src/fixtures/grown.rs, src/inbound/contracts/walk/contract_test/growth_test.rs,
  benchmarks/growth.toml) and in the language crate's own fixtures; go has none, rust and typescript name it only in a
  bench file and a rule query. So the 5e key rule is held nowhere for go, rust and typescript: their growth rows are
  bead .130's (tests carried) to add.
- ADV: `FileRows` with a sink is drafted (5a) and carries the two named relations (5L); test
  `a_named_relation_writes_its_declared_columns_in_order` exercises it over the fixture language.
- ADV: the 136 absent first names were matched by name only; owner renames (`CatalogRelation`, `Span`, `FieldId`,
  `Bits`, the SDK's aliases) are listed in api.txt 4b, and the 80-relation family is taken to cover the relation, row
  and column names. Paths inside tests, fixtures and benches were counted with the rest. matched set-wise against
  the code: every `ryo::languages` name the nine languages use is on this listing, its family line (api.txt:361) or
  domain/tree (languages sheet section 11), so no used name is absent; names no language uses need no line.
- The store listing gives `FileTreeWriter::finished`; the table listing's `TreeWrite` has no such call. The walk here
  calls the store's concrete method, so it holds either way; not compiled.
- The cost of one copy per column in `TableFill::column` against today's lent `FilledColumns` buffers (the executor
  keeps spare buffers per relation, `packet.rs:231`): not measured.
- The author library (elements, builders, keys, shapes, flow, flow_table, trees, names, notes, decoded, targets, words,
  files, expansions, diagnostics, completion, project_context, per-file symbols): two trees live there (`Elements`, the
  old element table, and `NodeTable`); which modules still serve the walk and which only the deleted readers was not
  sorted. The 118 kept now rest on the nine languages' real imports (5f), but a flat `languages::<name>` import was
  matched to the library item of that name even where the tip's SDK re-exports the tree's function of the same name
  (`enter_node`, `token`, `leave_node`, `diagnose`, `node_property` exist in both `builders` and `node_table`): some of
  the `builders` lines may be used only through the tree's names. The 61 private names of the first pass still come
  from the word grep. read: both trees serve the walk at the tip: rust's `RustFile` holds the walk's `NodeTable` and the
  `Elements` its fillers read (`languages/rust/src/domain/file_view/types.rs:19-29`; python's walk names `elements` 17
  times), and the rust, markdown and toml syntax adapters write the element table through the `builders`
  (`ra_ap_syntax/writer.rs:19` `impl Output for languages::TableBuilder`, `pulldown_cmark/adapter.rs:305-365`,
  `toml_parser/writer/service.rs`; 47 language files name `TableBuilder`). A flat `languages::{enter_node, leave_node,
  token, diagnose}` is `builders::service`'s (the SDK's re-exports, `sdk/src/resources/languages.rs:150-209`); the
  tree's are reached as `node_table::` (19, 19, 22, 8 uses). So the `builders` and `elements` lines rest on live walk
  code, not only on the deleted readers.
- Cross-sheet, settled by review B2 and B1 in this revision: the per-file `Symbol` and `NO_SYMBOL` are the relations
  listing's, `NameText` the table's, the run's number the symbols listing's `TextId` (its layer `Dictionary`);
  `KindVocabularies` and `LanguageName` are defined on the relations listing; `Symbols` and `GivenProjectInventory` are
  defined here at the root. Application/execute already writes `ryo_language::Bytes`. Still open elsewhere: needs
  inbound/lint,
  inbound/describe, edges/sdk: `ryo_language::LanguageName` ->
  `ryo_relations::LanguageName`.
- `KindSet`: review B1 asks this listing to define it. It is the tree writer's input (`structured(table,
  kinds, enclosing: &[KindSet])`, the python fixtures' only use). Made: it is defined on `domain/tree` with the tree
  and re-exported here (section 4b), so `ryo_language::KindSet` still resolves for the nine.
- `check-types.py` reports `ryo_language::UNAVAILABLE_CAPABILITY` as defined nowhere: it is a `pub const` on this
  listing, which the script's definition pattern (struct, enum, trait, type) does not take.
- `check-types.py` now skips variant and member lines (`crate::Enum::Variant`) and reports no type of this listing
  defined twice.
- `Expansions` and the six other types of core's `language/types.rs`, read at 2a207464c: the language's
  `answers::types::Expansions` is used by `answers` (which goes with `ReadItem`) and the SDK's `reads!` syntax arm
  (sdk macros/reads.rs:60-108, which goes), so relations' `Expansions { Included, Excluded }` is the one left;
  `ProjectNotes` is `FileNote` (decision 10); `NoteWriting`, `SourceSelection`, `FileToRead`, `FileReading`,
  `RoleWriting` are only imported by core's adapter and fake, and go.
- Whether `tm check` passes at the tip given the ui-case minimum, the allocation-test template, the collection-members
  item trait and the default-method rule (all four contradict the tip's files).
- Build 133: not read for this crate. Per-language losses (tests 840 -> 500 across the nine) are the languages
  sheet's. read: build 133 to 139 changes 127 files of the language crate, +823 -12,337 (68 deleted, 22 commits): the
  old
  reader's parse service and its fixtures and tests go (the second contract; mechanisms.md M42). Of the 21 test files
  deleted, 4 test services build 139 keeps (`builders` 3 case rows, `completion` 1, `expansions` 3, `shapes` 14; deleted
  in dbad3ac7f2): their rows are now restated in tests.tsv from f0219b3b3; the other 17 test the old parse contract or
  services gone with it (`application/completion`, `location`, `relation_masks`).
- No `tm check` on a skeleton of the draft; no compile of the generic `Rows` change.

## Reconciled with the other crates' needs

Applied to this crate from the other crates' "Needs other crates" lists; api.txt carries each change.

- moves.tsv claims relations' `kinds/service.rs` and `service_test.rs` into `kind_index/` (item 3). The languages
  listing's CALLS name `Connection`; python's fixtures take the per-file `Dictionary`, no `FixedIds` (item 2).
  `contract::routes_frozen` digests each relation of `named_declarations()` under its declared name with the count and
  digest it computes for a catalog relation, so python's and rust's frozen tables, re-keyed `IndentRegion` ->
  `indent-region` and `Mention` -> `mention`, prove their rows did not change (languages' item 2); the kit collects
  them through `Collect::fill_named` and reads them back through `Collect::read_named` (api.txt). The stub generator
  reads `pub type X<'n>::Error` and `impl Iterator .. Item` (item 8). DECIDED (, owner: "sure whatever those look fine";
  12.11).

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `factory::linked`, `NumberedWalk::new`, `LinkedProject::new` (the two engine constructors included), and
the per-file call `Connection::file_source(file, &I)` the walk hands its kit; the
blanket `impl<P: ProjectUseCase> ProjectEngine for P` is under NO LONGER PUBLIC (api.txt). Points: one
`<Crate>Point` enum on the listing with `From<..> for PointName`:

- `language.vocabulary` (`Vocabulary`)
- `language.open` (`Open`)
- `language.walk` (`Walk`)
- `language.walk.syntax` (`WalkSyntax`)
- `language.walk.tree` (`WalkTree`)
- `language.walk.model` (`WalkModel`)
- `language.walk.recognize` (`WalkRecognize`)
- `language.consume` (`Consume`)
- `language.token_words` (`TokenWords`)
- `language.notes` (`Notes`)
- `language.fill.<relation>` (`Fill`)
- `language.named` (`Named`)
- `language.projection.<relation>` (`Projection`)
- `language.project` (`Project`)
- `language.project_entries` (`ProjectEntries`)
- `language.project.resolve` (`ProjectResolve`)
- `language.project.file_rows` (`ProjectFileRows`)
- `language.project.file_entries` (`ProjectFileEntries`)
- `language.project.context` (`ProjectContext`)
- `language.project.manifest` (`ProjectManifest`)
- `language.project.spread` (`ProjectSpread`)
- `language.open.layer` (`OpenLayer`)
- `language.walk.clear` (`WalkClear`)
- `language.vocabulary.freeze` (`VocabularyFreeze`)
- `language.walk.writer` (`WalkWriter`)
- `language.walk.finished` (`WalkFinished`)

`LanguagePoint` is public: a language enters `language.walk.{syntax,tree,model,recognize,finished}` and
`language.project.{context,manifest,spread}` through the kit its walk and project contract hold (spec.md section 9 says
where each point is entered); `language.projection.<relation>` is entered by the kit's projecting entries, through
the caller's kit (decision 20).

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- One token word inside that loop: none: per-element
- One row of a fill (`Rows::write` into the columns writer): none: per-row
- One projected row: none: per-element
- Port: `reads_manifest` of one path: none: per-element
- `Languages::reads` (which language reads a path): none: per-element
- Author library (14 unit services: builders, element reads, names, symbols, keys, shapes, ..): none: per-element

Swappable parts injected through `new`: The language's walk and project (whole languages, swapped by linking another).

Landing-gate lines (per-step points):

- `language.walk`, `language.consume`, `language.token_words`, `language.notes` (per file): +0.2% instructions or less
  against build 139 on fastapi and dagster, with InstrumentsOff (and on hono and ripgrep for the typescript and rust
  walks).
- `language.fill.<relation>` (per relation per file): +0.2% instructions or less against build 139 on fastapi and
  dagster, with InstrumentsOff; the fill share of CPU (13% today) no worse.
- `language.named` (per demanded relation): +0.2% instructions or less against build 139
  on fastapi and dagster, with InstrumentsOff.
- `language.project.file_rows`, `language.project.file_entries` (per project file): +0.2% instructions or less against
  build 139 on fastapi and dagster, with InstrumentsOff.
