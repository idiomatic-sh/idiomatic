# ryo-fmx3.1.13.23.4.166.12: outbound/language

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

OWNS: "The contract every language (python, go, rust and the other six) implements: recognise a file, walk it into a tree,
fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is."
(summary.md:7-8)

INJECTED TODAY:
- `pub fn ryo_language::LanguageConnection::new<W: ryo_language::WalkEngine + 'static, P: ryo_language::ProjectEngine + 'static>(ryo_relations::LanguageName, ryo_language::LanguageBuild, W, P) -> ryo_language::LanguageConnection` (api.txt:804): the walk engine and the project engine, by value.
- `pub fn ryo_language::NumberedWalk::new(W) -> Self` (api.txt:807): the language's `WalkUseCase`.
- `impl<P: ryo_language::inbound::use_cases::project::interface::ProjectUseCase> ryo_language::ProjectEngine for P` (api.txt:805): no constructor; the blanket impl drives the language's project use case.
- `pub fn ryo_language::outbound::language::factory::linked(ryo_language::Languages) -> impl ryo_language::LanguagePort` (api.txt:809): the linked languages.
- `ConnectionService` and the author library's 14 unit services (api.txt:798-880): made by `Default`, nothing injected.

## Parts (one row each; every candidate considered, including the ones that stay private)

All points are placed by `ryo_language`'s own generic code (`NumberedWalk`, `FileSource`, `LinkedProject`, the linked
adapter), so every language gets them with no line in a language crate. The points a language adds inside its own walk are
bead .17's (`17-languages.md`).

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| Vocabulary and base words made | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:60-64 | run, per language | point | `language.vocabulary` (`LanguagePoint::Vocabulary`) | out: the fixed names | - |
| Worker reader opened (scratch, file words) | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:76-86 | worker, per language | point | `language.open` (`LanguagePoint::Open`) | - | L9 |
| Walk of one file (parse, tree write, the language's model) | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:118-142 (the call at :133-141) | file | point | `language.walk` (`LanguagePoint::Walk`); self time excludes the nested `language.consume` | out: tree elements (`kind_codes(table).len()`, read at :151) | L26 |
| The engine's lend inside the walk (`consume`, the caller's per-file work) | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:169-181 | file | point | `language.consume` (`LanguagePoint::Consume`): marks the caller's time so `language.walk` self time is the language's alone | - | L19, L26 |
| Token words of the tree | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:150-154 | file (the point wraps the loop once) | point | `language.token_words` (`LanguagePoint::TokenWords`) | out: words written | L26 |
| One token word inside that loop | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:151-153 | element | none: per-element | - | - | - |
| Notes of the file | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:156-158 | file | point | `language.notes` (`LanguagePoint::Notes`) | - | L41 |
| Fill of one relation of one file (replaces the SPIKE counter at the same place) | crates/ryo/crates/language/src/domain/fillers/types.rs:330-346 (SPIKE timing and rows at :337-345) | relation per file | point | `language.fill.<relation>` (`LanguagePoint::Fill(ryo_relations::Relation)`) | out: rows the fill wrote (column length after less before, as :341-343) | L27, L28 |
| `Connection::filled` / `filled_keyed` / `syntax_error_rows` (called by the fill arms) | crates/ryo/crates/language/src/domain/fillers/service.rs:50, :86; crates/ryo/crates/language/src/domain/facts/service.rs:317 | relation per file | point | the same `language.fill.<relation>` span (entered once in `FileSource::fill`; no second point) | as above | L27 |
| One row of a fill (`Rows::write` into the columns writer) | crates/ryo/crates/language/src/domain/fillers/types.rs:282-300 | row | none: per-row | - | - | L25 |
| Named relation of one file | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:221-234 | named relation per file | point | `language.named` (`LanguagePoint::Named`) | - | - |
| Render batch | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:240-242 | batch per file | point | `language.render` (`LanguagePoint::Render`) | in: requests in the batch | - |
| Standard projection of the tree (`semantic_syntax`, `semantic_child`) | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:247-256 | relation per file | point | `language.projection.<relation>` (`LanguagePoint::Projection(ryo_relations::Relation)`) | out: rows written | L26 |
| One projected row | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:256-280 | element | none: per-element | - | - | - |
| Project drive of one language (resolve, then the manifest rows) | crates/ryo/crates/language/src/inbound/use_cases/project/service.rs:63-72 (blanket impl :118-167) | run, per language | point | `language.project.resolve` (`LanguagePoint::ProjectResolve`), placed in the new `LinkedProject` | - | - |
| Project rows of one project file | crates/ryo/crates/language/src/inbound/use_cases/project/service.rs:144-154 | project file | point | `language.project.file_rows` (`LanguagePoint::ProjectFileRows`) | - | - |
| Project entries of one project file | crates/ryo/crates/language/src/inbound/use_cases/project/service.rs:134-142 | project file | point | `language.project.file_entries` (`LanguagePoint::ProjectFileEntries`) | - | - |
| Port: project over every linked language (ledger stage `collect-provider`) | crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:198-211; ledger crates/ryo/crates/executor/src/check_session/project.rs:499-569 | run | point | `language.project` (`LanguagePoint::Project`) | - (rows cross `dyn RowWriter` one at a time) | L10 |
| Port: project entries over every language (ledger stage `collect-entries`) | crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:181-196; ledger crates/ryo/crates/executor/src/check_session/project.rs:442-463 | run | point | `language.project_entries` (`LanguagePoint::ProjectEntries`) | out: entries after the dedup | - |
| Port: `reads_manifest` of one path | crates/ryo/crates/core/src/outbound/language/adapters/use_case/adapter.rs:165 | element (one path test per inventory path) | none: per-element | - | - | - |
| `Languages::reads` (which language reads a path) | crates/ryo/crates/sdk/src/domain/language/types.rs:197 | element (path x language) | none: per-element | - | - | - |
| The language's walk and project (whole languages, swapped by linking another) | crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:60; crates/ryo/crates/core/src/outbound/language/factory.rs:10-17 | run | inject (swappable) | already: `WalkEngine`, `ProjectEngine` through `LanguageConnection::new`, `Languages` through `factory::linked` | - | L26, L27 |
| Author library (14 unit services: builders, element reads, names, symbols, keys, shapes, ..) | crates/ryo/crates/language/src/domain/builders/service.rs:1; crates/ryo/crates/language/src/domain/elements/service.rs:1; crates/ryo/crates/language/src/domain/names/service.rs:1; crates/ryo/crates/language/src/domain/symbols/service.rs:1 | element or token | none: per-element | - | - | L26 |
| `FrozenDictionary::layer` (a worker's words over the language base; symbols' locked spec) | crates/ryo/crates/language/src/domain/facts/service.rs:119 | worker | point | `language.open.layer` (`OpenLayer`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | L8 |
| `Dictionary::clear` (between files) | crates/ryo/crates/language/src/domain/facts/service.rs:140 | file | point | `language.walk.clear` (`WalkClear`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | - |
| `Dictionary::freeze` (the language base) | crates/ryo/crates/language/src/domain/facts/service.rs:36 | once per base | point | `language.vocabulary.freeze` (`VocabularyFreeze`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: words | - |
| `Terms::declared_terms` (every declared term into the base; relations' locked spec) | crates/ryo/crates/relations/src/domain/terms/service.rs:109 | once per run | point | `language.vocabulary.declared_terms` (`VocabularyDeclaredTerms`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: terms | - |
| `Terms::words_of` (one block's words, read into the base; relations' locked spec) | crates/ryo/crates/relations/src/domain/terms/service.rs:93 | word block | point | `language.vocabulary.words_of` (`VocabularyWordsOf`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: words | - |
| `FileTree::writer` / `FileTree::structured_writer` (the file's tree opened, columns cleared; tree's locked spec) | crates/ryo/crates/language/src/domain/node_table/service.rs:28, :95 | file | point | `language.walk.writer` (`WalkWriter`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | L26 |
| `FileTreeWriter::finished` (children placed, kind buckets written; tree's locked spec) | crates/ryo/crates/language/src/domain/node_table/service.rs:846 | file | point | `language.walk.finished` (`WalkFinished`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: elements | L26 |

## Constructors after

```
pub struct ryo_language::NumberedWalk<W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase, I: ryo_measure::Instruments>  [changed: PROFILING-DI 29 Nov: holds the kit; was `NumberedWalk<W>`]
pub fn ryo_language::NumberedWalk::new(W, I) -> Self  [changed: PROFILING-DI 29 Nov: the kit through `new` (service-takes-instruments); was `new(W)`; the reader it opens and the `FileSource` it lends borrow it]
impl<W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase, I: ryo_measure::Instruments> ryo_language::WalkEngine for ryo_language::NumberedWalk<W, I>  [changed: PROFILING-DI 29 Nov]
pub struct ryo_language::LinkedProject<P: ryo_language::inbound::use_cases::project::interface::ProjectUseCase, I: ryo_measure::Instruments>  [new: PROFILING-DI 29 Nov: the project drive (project/service.rs:63-167 at 2a207464c, unchanged) as a value, so it holds the kit; the blanket impl had no `new`]
pub fn ryo_language::LinkedProject::new(P, I) -> Self  [new: PROFILING-DI 29 Nov: the language's project use case and the kit]
impl<P: ryo_language::inbound::use_cases::project::interface::ProjectUseCase, I: ryo_measure::Instruments> ryo_language::ProjectEngine for ryo_language::LinkedProject<P, I>  [changed: PROFILING-DI 29 Nov: was `impl<P: ProjectUseCase> ProjectEngine for P` (api.txt:805), which goes]
pub fn ryo_language::outbound::language::factory::linked<I: ryo_measure::Instruments>(ryo_language::Languages, I) -> impl ryo_language::LanguagePort  [changed: PROFILING-DI 29 Nov: the kit for the port's `language.project` and `language.project_entries`; was `linked(Languages)`]
pub macro ryo_language::link!  [changed: PROFILING-DI 29 Nov: one arm, `link!(name, walk: .., project: .., instruments: ..)`: expands to `LanguageConnection::new(name, build, NumberedWalk::new(walk, instruments.clone()), LinkedProject::new(project, instruments))`]
pub use ryo_measure::{Instruments, Kit, AllOff}  [new: PROFILING-DI 29 Nov: re-exported so the nine import this crate alone (decision 8) and name the kit their `linked` takes]
```

`LanguageConnection::new` keeps its line: the walk and project engines it takes already carry the kit, and the connection
stays one non-generic value (decision 5: one `dyn` per file and per fill).

## Traits added

None. The kit is `ryo_measure::Instruments` (domain/measure's bead); this crate adds a point type, not a trait.

## Composition (the edge)

```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let languages = ryo_language::Languages(vec![ryo_python::linked(instruments.clone()), /* the other eight, same */]);
let language: std::sync::Arc<dyn ryo_language::LanguagePort> =
    std::sync::Arc::new(ryo_language::outbound::language::factory::linked(languages, instruments.clone()));

// the *_metered images
let instruments = profile_tools::all_on(); // Kit::all_on(): every slot a real tool from tools/profile_tools
let languages = ryo_language::Languages(vec![ryo_python::linked(instruments.clone()), /* the other eight, same */]);
let language: std::sync::Arc<dyn ryo_language::LanguagePort> =
    std::sync::Arc::new(ryo_language::outbound::language::factory::linked(languages, instruments.clone()));
```

## Points (the crate's point type, api.txt form)

```
pub enum ryo_language::LanguagePoint  [new: PROFILING-DI 29 Nov: src/domain/connection/types.rs; every place this crate's own code drives the kit; no variant names a language]
pub ryo_language::LanguagePoint::Vocabulary  [new: language.vocabulary]
pub ryo_language::LanguagePoint::Open  [new: language.open]
pub ryo_language::LanguagePoint::Walk  [new: language.walk]
pub ryo_language::LanguagePoint::WalkSyntax  [new: language.walk.syntax: placed by a language around its parser library (bead .17)]
pub ryo_language::LanguagePoint::WalkTree  [new: language.walk.tree: placed by a language that writes its tree after the parse (bead .17)]
pub ryo_language::LanguagePoint::WalkModel  [new: language.walk.model: placed by a language that builds a model in the walk (bead .17)]
pub ryo_language::LanguagePoint::WalkRecognize  [new: language.walk.recognize: placed by a language that searches a file for embedded parts (bead .17)]
pub ryo_language::LanguagePoint::Consume  [new: language.consume]
pub ryo_language::LanguagePoint::TokenWords  [new: language.token_words]
pub ryo_language::LanguagePoint::Notes  [new: language.notes]
pub ryo_language::LanguagePoint::Fill(ryo_relations::Relation)  [new: language.fill.<relation name from the catalog>]
pub ryo_language::LanguagePoint::Named  [new: language.named]
pub ryo_language::LanguagePoint::Render  [new: language.render]
pub ryo_language::LanguagePoint::Projection(ryo_relations::Relation)  [new: language.projection.<relation>]
pub ryo_language::LanguagePoint::Project  [new: language.project]
pub ryo_language::LanguagePoint::ProjectEntries  [new: language.project_entries]
pub ryo_language::LanguagePoint::ProjectResolve  [new: language.project.resolve]
pub ryo_language::LanguagePoint::ProjectFileRows  [new: language.project.file_rows]
pub ryo_language::LanguagePoint::ProjectFileEntries  [new: language.project.file_entries]
pub ryo_language::LanguagePoint::ProjectContext  [new: language.project.context: placed by a language that reads module context below the root (bead .17)]
pub ryo_language::LanguagePoint::ProjectManifest  [new: language.project.manifest: placed by a language per manifest reader (bead .17)]
pub ryo_language::LanguagePoint::ProjectSpread  [new: language.project.spread: placed by a language that spreads its own project jobs (bead .17)]
impl core::clone::Clone for ryo_language::LanguagePoint  [new]
impl core::marker::Copy for ryo_language::LanguagePoint  [new]
impl core::fmt::Debug for ryo_language::LanguagePoint  [new]
impl core::cmp::PartialEq for ryo_language::LanguagePoint  [new]
impl core::cmp::Eq for ryo_language::LanguagePoint  [new]
impl ryo_measure::Point for ryo_language::LanguagePoint  [new: the stable name above; the trait name is domain/measure's]
pub use ryo_language::domain::connection::types::LanguagePoint  [new: flat]
```

## Landing-gate lines

- `language.walk`, `language.consume`, `language.token_words`, `language.notes` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff (and on hono and ripgrep for the typescript and rust walks).
- `language.fill.<relation>` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff; the fill share of CPU (13% today) no worse.
- `language.projection.<relation>`, `language.named`, `language.render` (per relation or batch per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `language.project.file_rows`, `language.project.file_entries` (per project file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.

## Removed profiling code

- The SPIKE fill counters: `fill_need_asking`, `fill_read`, `file_fills_settled`, `fill_begun`, `fill_counted`, `fill_counts_taken`, `FillCounts` (TIP crates/ryo/crates/language/src/domain/fillers/service.rs:101-261; their call at crates/ryo/crates/language/src/domain/fillers/types.rs:337-345; `RYO_X_FILLS` and `std::time::Instant` at fillers/service.rs:208-212). api.txt:952-953 gives them "private to the crate, or to tools/profile_tools": both fates go; the `language.fill.<relation>` point is their replacement at the same place with the same rows (moves.tsv:50 left-behind stands; sheet.md:381 "Private: the spike counters" becomes "gone").
- profiling.md section 1.6 and the outbound/language row of 6.2: `LanguageConnection::metered(self, &M)`, the METERED list (`LanguagePort`, `WalkUseCase`, `ProjectUseCase`, `Connection`, `WalkEngine`, `FactSource`, `ProjectEngine`, `FileProject`, `Fillers`, `FileVisit`), the UNMETERED list with its reasons, and the test `language_connection_metered_wraps_every_engine`: no attribute, no decorator, no wrapper under B.
- No `Profile` slot, ledger call or measure import is on this crate's pages today.

## Done when

- api.txt carries the lines of "Constructors after" and "Points" and no longer carries `impl<P: ProjectUseCase> ProjectEngine for P` or the `NumberedWalk::new(W)` form.
- `grep -n -E 'fill_begun|fill_counted|FillCounts|RYO_X_FILLS|Instant' crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src -r` prints nothing.
- A test in `src/domain/connection/numbered_walk/value_test.rs` walks the fixture language with a counting kit (`Kit::all_off().with_counts(..)` from domain/measure's fixtures) and finds `language.walk` entered once per file, `language.consume` once per file inside it, and `language.fill.<relation>` once per filled relation with the rows the fill wrote.
- The same test with `AllOff` compiles to the build-139 body (no point symbol in `nm` of the release lint images; gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`).
- Tastemaker rules that hold this crate: `service-takes-instruments` (`NumberedWalk::new`, `LinkedProject::new`, `factory::linked` take `I: ryo_measure::Instruments`, generic), `instruments-composed-at-edge` (no `profile_tools` dependency; no real tool named), `no-local-timing` (no `Instant`, `cpu_time`, `tracing::span!` in the crate). `measure-is-pure` and `every-tool-has-off` hold domain/measure, which this crate imports.
- Each landing-gate line above holds with `PRICE_BY_CRATE=1` on fastapi and dagster.

## Not checked

- The names `ryo_measure::Point`, `Kit::all_off`, `AllOff`, `profile_tools::all_on`, and how `leave` takes rows in and out, are domain/measure's and tools/profile_tools' beads'; written here as the BRIEF names them.
- Whether `language.consume` nested inside `language.walk` is subtracted exactly by the kit's clock (self time) was not tried; without self time `language.walk` would include the engine's per-file work.
- The 14 unit services are made by `Default` and have no `new`, so `service-takes-instruments` as worded does not reach them; every method of theirs is per element, so they hold no point. Whether the rule should say so in words is for the rule's author.
- Python's walk calls `visit` from inside its parser's callback (crates/ryo/languages/python/src/inbound/contracts/walk/contract.rs:163-181), so for python `language.walk` and `language.consume` interleave; the eight others return from the parser first.
- Nothing compiled; no instruction count taken.
