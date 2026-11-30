# The drafted contracts, compiled together (bead ryo-fmx3.1.13.23.4.110)

Re-run 29 Nov for ON-ADAPTER and TIMING-SCOPE (owner: "simplify it"; "No, no exception": outbound/profile's
`InstrumentsOnService` withdrawn for the tenth adapter built by `factory::on()`; the probe's `opt_in` calls `factory::on()`):
`checks/stub-workspace.py` writes 31 crates and the probe, 32 packages, 1,066 definitions, 366 impls, to a fresh scratch
directory with build 139's lock; cold `RUSTFLAGS='-D warnings' cargo check -p <each of the 32> --all-targets --offline` into a
new, empty target directory (`/workspaces/idiomatic-check-target/ryo-contract-stubs-on-adapter`, deleted afterwards, with the
scratch workspace): **0 errors, 0 warnings**, 97 crates checked.

Re-run 29 Nov for the build scope's round-1 fixes (SCOPE-R1; scope review note 6): `checks/stub-workspace.py` from the
listings as they stand: 31 crates plus the probe, 32 packages, 1,074 definitions, 374 impls, written to a fresh scratch
directory with build 139's lock (`git show 2a207464c:crates/ryo/Cargo.lock`); cold `RUSTFLAGS='-D warnings' cargo check
-p <each of the 32> --all-targets --offline` into a new, empty target directory
(`/workspaces/idiomatic-check-target/ryo-contract-stubs-scope-r1`, deleted afterwards, with the scratch workspace): **0 errors,
0 warnings**, 97 crates checked. The round's edits touched no api.txt, so this confirms the review's own re-run.

Re-run 29 Nov after the describe drop (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): 21 listings, 29 crates
(no idiomatic-sh-ryo-describe; drop `-p idiomatic-sh-ryo-describe` from the command below), 836 definitions, 122 impls;
cold `cargo check --all-targets` with `-D warnings`: **0 errors, 0 warnings**. The composition probe no longer asserts the
four describe use cases, ryoql's `DescribeService` or the operator-catalog port factory.

Re-run 29 Nov after the reconcile pass (bead ryo-fmx3.1.13.23.4.164; reconcile.md): 21 listings, 29 crates plus the
composition probe (`idiomatic-sh-ryo-probe`), 942 definitions, 281 impls, 407 files; cold `cargo check --all-targets` with
`-D warnings` (command of section 1, without `-p idiomatic-sh-ryo-describe`, with `-p idiomatic-sh-ryo-probe`): **0 errors,
0 warnings**. The generator now reads an impl's associated type on a generic Self (`pub type ryo_language::CheckedNames<'n>::Error`)
and `impl Iterator .. Item` (rustdoc's `core::iter::traits::iterator::Iterator`), outbound/language's REVIEW 29 Nov item 8; the
SDK's composition test and the probe follow the reconciled listings (seven-collaborator `ScanEnv`, `CrossFileEnv`, `BindEnv`,
`LintEnv::{Spread, Profile}`, lint's `RefusalPort`). Public lines per listing now (the table further down is the SURFACE
pass's record; outbound/cache's REVIEW 29 Nov item 5 noted its row there is stale):

| Crate | public lines | use cases | ports | factories |
|---|---|---|---|---|
| application/execute | 76 | 51 | 12 | 13 |
| application/project | 55 | 41 | 0 | 14 |
| application/screen | 70 | 31 | 33 | 6 |
| domain/operators | 369 | 307 | 45 | 17 |
| domain/plan | 123 | 115 | 0 | 8 |
| domain/programs | 101 | 86 | 0 | 15 |
| domain/relations | 401 | 344 | 33 | 24 |
| domain/ryoql | 194 | 175 | 5 | 14 |
| domain/symbols | 39 | 39 | 0 | 0 |
| domain/table | 87 | 14 | 73 | 0 |
| domain/tree | 190 | 186 | 0 | 4 |
| edges/cli | 5 | 3 | 0 | 2 |
| edges/sdk | 114 | 114 | 0 | 0 |
| inbound/lint | 168 | 105 | 37 | 26 |
| inbound/validate | 23 | 11 | 5 | 7 |
| outbound/cache | 50 | 45 | 0 | 5 |
| outbound/corpus | 52 | 47 | 0 | 5 |
| outbound/language | 682 | 562 | 38 | 82 |
| outbound/scheduler | 93 | 17 | 46 | 30 |
| outbound/store | 65 | 0 | 64 | 1 |
| languages | 63 | 0 | 0 | 63 |


STATUS: done 28 Nov 2026. The 22 listings, written out as 30 Rust crates, type-check together with
`-D warnings`: **0 errors, 0 warnings**. Getting there took 22 defects in 14 classes, each fixed in the sheets and tagged
`[changed: STUB 28 Nov: ..]` (61 api.txt lines, plus section 5 and summary lines where they quote the code). The bead's
three notes are settled. The PM's correction is applied: the gate lines now compare with build 139's own Django figures,
measured today, not with the stage-3 bars. Nothing is committed.

## 1. What was built, and how to run it again

- **Generator**: `checks/stub-workspace.py`, kept so the check can be re-run. It writes a throwaway workspace to
  `/workspaces/idiomatic-target/ryo-contract-stubs/` (outside every repository). That gives 30 crates: 21 listings with one
  crate each, plus the languages listing, which gives nine (`ryo_css` .. `ryo_typescript`). The workspace has 379 files,
  4,892 lines, 860 definitions and 120 impls.
  - **Names.** Package and library come from each listing's header (`idiomatic-sh-ryo-table` / `ryo_table`;
    `idiomatic-sh-ryo` / `ryo_cli`; `idiomatic-sh-ryo-sdk` / `ryo`).
  - **Dependencies.** Exactly the sheet's `IMPORTS:` line. External crates are added when the sheet or the listing names
    them (rayon, blake3, hashbrown, rustc-hash, thiserror, globset, ignore, regex, sysinfo, clap, tracing,
    tracing-subscriber). Versions are those of crates/ryo/Cargo.toml `[workspace.dependencies]` at 2a207464c, and
    crates/ryo/Cargo.lock from that revision is copied in.
  - **Modules.** Each item sits at its listed path (`ryo_table::tables::interface::Tables` goes to
    `src/tables/interface.rs`). A module file `<dir>.rs` holds only `mod` lines, except where a listing puts items in a
    non-leaf module itself (the command line's `output`). An item listed flat at the root (`ryo_execute::ScanFile`) goes
    in the file the sheet's `**Files` paragraph names for it, else in `src/lib.rs`, and is re-exported at the root.
  - **Items.** Traits get their methods with no default bodies. Structs and enums get their listed fields and variants;
    an opaque one gets a private marker. A service holds its type parameters by value, so `Send`/`Sync` follow its
    collaborators. Functions and methods get `todo!()` bodies. A `-> impl Trait` returns a private stand-in that
    implements the trait the same way. A listed `impl` with no methods listed gets the trait's methods copied in (the
    listings do not repeat them). An associated type is never invented for a listed impl.
- **Notation only (normalised, not counted as defects).**
  - rustdoc's canonical paths: `alloc::vec::Vec`, `core::ops::function::Fn`, `std::sync::mutex::Mutex`,
    `rayon_core::thread_pool::ThreadPool`.
  - Parameter names, which the listings leave out.
  - Implicit impl generics: `impl Debug for X<A, B>` becomes `impl<A, B> Debug for X<A, B>`.
  - Grouped impls (`impl Remedy for ryo_describe::{A, B, C, D}`).
  - "src/lib.rs re-exports every item flat" in the table, tree, symbols, operators and ryoql headers.
  - The collection templates (`<module>`, `<Relation>`, `<relation>`, `<Variant>`, `<manifest relation>`, "Rows<Row> for
    every row type of the catalog", "the 80-relation family"). These are instantiated with three sample relations:
    `syntax_child`, `syntax_error` (which the language names) and `package` (a manifest relation). Each sample also gets
    item.rs's `impl RelationsItem`.
  - A name of another crate reached through a dependency's root re-export of that same crate's name. For example,
    `ryo_tree::FileTree` written in a language crate becomes `ryo_language::FileTree`; the languages listing's header says
    so.
- **Composition probe.** The SDK stub's test target holds `composition_test.rs`. It is the SDK sheet's 5a wiring written as
  types:
  - It asserts `LintUseCaseImpl<ScanUseCaseImpl<ScreenUseCaseImpl, RunService>, ReceiveUseCaseImpl, CrossFileUseCaseImpl,
    Box<dyn Fn(WorkerCount) -> Store + Send + Sync>>: LintUseCase + Send + Sync`.
  - It asserts `LoadService<ParseService<SyntaxService<OperatorCatalogService>>, LowerService<..>, PrepareService>: Load`,
    `CheckService<..>: Check`, `Store: Tables`, the four describe use cases, validate, and the five port factories.
  - Lint's per-file call `scan(.., &mut handover.file())` uses project's `FileHandover` as execute's `CrossFileSink`.
    `receive` and `cross_file` run over the same `Store`. All three type-check.
  - The probe found the two "impl not listed" defects below. A transcription alone could not find them.
- **Re-run.** Copy crates/ryo/Cargo.lock at 2a207464c to a scratch file first
  (`git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock`). The shell guard refuses
  `--workspace`, so every package is named:

```
STUB_LOCK=<that file> python3 checks/stub-workspace.py
cd /workspaces/idiomatic-target/ryo-contract-stubs && RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo -p idiomatic-sh-ryo-cache -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-css -p idiomatic-sh-ryo-describe -p idiomatic-sh-ryo-execute -p idiomatic-sh-ryo-go -p idiomatic-sh-ryo-html -p idiomatic-sh-ryo-json -p idiomatic-sh-ryo-language -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-markdown -p idiomatic-sh-ryo-operators -p idiomatic-sh-ryo-plan -p idiomatic-sh-ryo-programs -p idiomatic-sh-ryo-cross_file -p idiomatic-sh-ryo-python -p idiomatic-sh-ryo-relations -p idiomatic-sh-ryo-rust -p idiomatic-sh-ryo-ryoql -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-screen -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo-store -p idiomatic-sh-ryo-symbols -p idiomatic-sh-ryo-table -p idiomatic-sh-ryo-toml -p idiomatic-sh-ryo-tree -p idiomatic-sh-ryo-typescript -p idiomatic-sh-ryo-validate --all-targets --offline --target-dir /workspaces/idiomatic-check-target/ryo-contract-stubs
```

## 2. The defects, by class, and their fixes (file:line after all edits)

Each line carries its reason in its tag. The old text is kept in the tag as `was ..`.

| # | Class | Where | Fix |
|---|---|---|---|
| 1 | missing Send/Sync bound | domain/ryoql/api.txt:119 | `impl Check for CheckService<S, C>`: `C: Catalog + Send + Sync` (`Check: Send + Sync`; E0277), as plan's `LowerService` impl does |
| 2 | trait impl missing its supertrait impl | domain/ryoql/api.txt:68 | `impl PartialEq for QueryModuleCatalog` beside its `Eq` |
| 3 | same | domain/programs/api.txt:54 | `impl Debug for RuleRefusal` beside its `Error` |
| 4 | same | inbound/validate/api.txt:54, :55 | `impl Debug` and `impl Display for ValidateError` beside its `Error` |
| 5 | trait impl missing an associated type | domain/ryoql/api.txt:79 | `RyoQlQuery::Error = QueryBundleError` (the `TryFrom` line named it in words) |
| 6 | same | domain/plan/api.txt:53 | `RuleId::Error = RuleIdSchemaError` |
| 7 | same | outbound/corpus/api.txt:72 | `Glob::Error = PathGlobsError` (the tip's `GlobSchemaError`) |
| 8 | associated types stated only in a tag | outbound/store/api.txt:40-43 | `impl Tables for Store`: `Table = WorkerTable`, `Prepared = PreparedShape`, `Reader<'t> = WorkerReader<'t>`, `Writer = WorkerWriter` (E0046) |
| 9 | same | outbound/store/api.txt:55, :69, :85 | `PackedTable::Cursor<'c>` and `WorkerReader::Cursor<'c> = WorkerColumn<'c>`; `WorkerWriter::Table = WorkerTable` |
| 10 | lifetime bound that does not match the trait | outbound/store/api.txt:46 | `Store::read<'t>(..) where Self: 't`, as `Tables::read` declares (E0195) |
| 11 | lifetime that cannot work | outbound/language/api.txt:274 | `checked<'n>(&'n [NameText<'n>]) -> Result<CheckedNames<'n>, ..>`: the answer's `'_` had two input lifetimes to choose from (E0106); the tip's explicit `'n` |
| 12 | generic parameter clash | domain/plan/api.txt:34 (+ sheet.md:243, summary.md:23) | `Lower::logical<T>`, was `<R>`: `LowerService<C, R, O>`'s impl already binds `R` (E0403) |
| 13 | type named but not defined | outbound/language/api.txt:56, :58, :85, :86 (+ summary.md:27) | `Rows<Row>` named no type: now `Rows<<Self::Relation as RelationsItem>::Row>` (and `<I::Relation ..>` in `filled`, `filled_keyed`) |
| 14 | same | outbound/language/api.txt:277 | `contract::ManifestDir(pub &'static str)`: `conformance` and `conformance_with` named it, and no listing defined it (check-types misses a type under a lowercase module) |
| 15 | same | outbound/language/api.txt:71-73, :249 | `ManifestItem`'s `Relation`, `Derived`, `READER` (the tip's): `reads_manifests<I: ManifestItem>` names `I::Relation`; that root line had no signature (`(..)`) and now has the tip's |
| 16 | generic that cannot be satisfied | outbound/language/api.txt:246 | `Support<T>` is a struct (the tip's), was an enum listed with no variant, which cannot use `T` (E0392) |
| 17 | same | languages/api.txt:121-194 (18 lines) | each language's `cases::Expect<V, E>` gets its two variants `Value(V)`, `Error(E)` (main, as the command line's listing has them) |
| 18 | re-export missing for `IMPORTS: language` | outbound/language/api.txt:348 | `pub use ryo_relations::Expansions`: every language's `includes_expansions` answers it, and a language imports `ryo_language` alone (E0433 in all nine) |
| 19 | field with no type | domain/relations/api.txt:308 | `NamePlace { origin: Origin, file: FileId, start: Offset, end: Offset }` (the tip's) |
| 20 | missing trait bound | edges/cli/api.txt:134 | `progress::layer<S>() .. where S: tracing::Subscriber + for<'span> LookupSpan<'span>` (the tip's; `impl Layer<S>` is not well formed without it) |
| 21 | impl not listed (composition probe) | domain/operators/api.txt:40, :122, :190, :319 | `impl Prepare for PrepareService`, `Run for RunService`, `OperatorCatalog for OperatorCatalogService`, `Compare for CompareService`: without them `LoadService`, `ScanUseCaseImpl`, `LowerService`, `SyntaxService` and the describe factory cannot be built from the listings |
| 22 | same | inbound/describe/api.txt:51, :53, :55, :57 | the four `impl ..UseCase for ..UseCaseImpl` (validate, screen and project list theirs) |

Unstated signatures, the 119 author-library lines among them, were settled as the bead's note asks (section 3).

## 3. The bead's three notes, settled

- **The store implements `ryo_table::Tables`.**
  - Settled. `impl ryo_table::Tables for ryo_store::Store` type-checks with its four associated types, which are now listed
    (defects 8 to 10). The composition probe also asserts `Store: Tables`.
  - The assumed tm-entries param was not valid. nu-hex 0.3.7's `implements` is `list<table>` of
    `{ use_case, crate, interface }` and is set only by a language crate, so `["ryo_table::Tables"]` was not a value it
    takes.
  - tm-entries.md section 5b now says nu-hex 0.4.0 also takes `{ concept, crate, interface }`. `nu-hex-store` writes
    `implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }]`.
  - The store sheet's 5u says the same.
- **The language's author library is now methods.**
  - api.txt section 6 (outbound/language/api.txt:381 onwards) restates the 119 lines that had no signatures as 14
    concepts. Each is `src/domain/<m>/` with `interface.rs` named for its directory and a unit `<M>Service`.
  - The 69 methods are the tip's public functions, same names, with the tip's signatures (2a207464c, cited per line) and
    `&self` first. The 69 include `ProjectContext::state`, which was the root `entry_state(..)`.
  - Explicit lifetimes are written where an answer borrows a parameter other than `&self`. Without them, elision would
    tie the answer to the unit service.
  - Three directories are renamed: `elements` to `element_reads`, `expansions` to `expansion_marks`, `symbols` to
    `symbol_table`. Otherwise their interfaces would take the names of the value `Elements`, relations' `Expansions` and
    the root `Symbols`.
  - The tip's module-path copies of root or tree types (`files::FilePath`, `project_context::*`, `symbols::{ByteSlice,
    Symbols}`, `diagnostics::*`, `elements::SyntaxAcceptance`, `reasons::ToolMessage`) are now those types.
  - `decoded`'s constants are typed `Count`. `FloatBuffer` is opaque with `Default`.
  - The root `entry_state`, `primary_role_from_manifests` and `search_roots` became methods; they are recorded under
    NO LONGER PUBLIC.
  - Ten methods keep the tip's `Option` answer. The owner's no-Option pass has not reached the author library.
  - The sheet's 5t Files paragraph records it.
- **ryoql's `SyntaxService` is generic over its operator catalog.**
  - `SyntaxService<O: ryo_operators::OperatorCatalog>`, `new(O)`, and
    `impl<O: OperatorCatalog + Send + Sync> Syntax for SyntaxService<O>` (domain/ryoql/api.txt:40-42).
  - The sheet (5, Files, the edge calls), summary.md and domain-interfaces.md follow.
  - Edges pass `OperatorCatalogService::new()`. The probe builds `SyntaxService<OperatorCatalogService>` into `Ld` and
    `Ck`.

## 4. Build 139 on Django: warm and one edit (the PM's correction)

**How it was measured.**
- `build/tm-int/scripts/window-warm.py` on the build-139 images, `/workspaces/ryo-reference-images/2a207464c`
  (sha256 checked, revision 2a207464cebad3f30235abc5c9276de4bc6a1e9e).
- The packs were committed at 2a207464c and taken through `tip-pack.sh`.
- It ran after `build/ports/wait-timing-window.sh`, inside `codex/lane.sh timing`: one worker, pinned to core 2,
  one-minute load 4.1 to 4.6.
- Each run is cold with the store written, then a warm rerun, then one edit (a comment appended to `tests/asgi/tests.py`).
- Three repetitions. Records: `build/tm-int/runs/op-stub110-b139-r{1,2,3}-warm.json`.
- Findings equal the cold run's every time (749,180 bytes).

| Django, one worker | rep 1 | rep 2 | rep 3 | **median** | gate (+0.5%) |
|---|---|---|---|---|---|
| build 139 warm rerun, CPU | 68.8 ms | 68.9 ms | 68.0 ms | **68.8 ms** (wall 69.2 ms) | **69.1 ms** |
| build 139 one edit, CPU | 2,469 ms | 2,427 ms | 2,678 ms | **2,469 ms** (wall 2,484 ms) | **2,481 ms** |
| build 139 store | 305 MB | 305 MB | 305 MB | | |
| 5e10c3cbd (pinned old bar) warm, CPU | 56.4 ms | 60.7 ms | 57.3 ms | 57.3 ms | |
| 5e10c3cbd one edit, CPU | 168.8 ms | 176.5 ms | 174.1 ms | 174.1 ms | |

**What changed in the sheets.**
- 177 ms is the old pinned binaries' one-edit cell, and 32 ms the stage-3 warm bar. Neither is build 139.
- The gate lines now read "warm no more than 69.1 ms, one edit no more than 2,481 ms, against build 139's own figures,
  +0.5%". They name the stage-3 bars as bars.
- 29 Nov (bead ryo-fmx3.1.13.23.4.135): the +0.5% column above is superseded. The gate now holds each cell to build
  139 re-measured in the same window, beyond that cell's measured noise floor (gate-outcome.md). These three
  repetitions give Django warm a 1.3% spread and one edit a 10.2% spread, at load 4.1-4.6.
- Files changed:
  - outbound/cache: sheet.md decisions 5 and 6, summary.md 5 and 6.
  - application/project: sheet.md decision 6, summary.md 5.
  - DECISIONS.md: lines 146-147, 199-201, 249.
- The whole-session store measured 1,542 ms per edit under bead .11.14. It measured 2,469 ms here, at a load of about 4.

## 5. The final check

```
$ rm -rf /workspaces/idiomatic-check-target/ryo-contract-stubs   # a cold check
$ RUSTFLAGS='-D warnings' cargo check -p <the 30 packages> --all-targets --offline --target-dir /workspaces/idiomatic-check-target/ryo-contract-stubs
   ...
    Checking idiomatic-sh-ryo v0.0.0 (/workspaces/idiomatic-target/ryo-contract-stubs/idiomatic-sh-ryo)
    Checking idiomatic-sh-ryo-sdk v0.0.0 (/workspaces/idiomatic-target/ryo-contract-stubs/idiomatic-sh-ryo-sdk)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.82s
exit 0; 0 lines starting `error`, 0 starting `warning`; 30 of 30 stub crates checked (rustc 1.98.0)
```

The five sheet checks all pass after the edits:

| Check | Result |
|---|---|
| check-quotes | 1,661 quotes, 0 failures |
| check-types | 755 types, 0 defined twice |
| check-graph | 22 sheets, 0 failures |
| check-ledger | 305 declarations, 0 failures |
| check-plain | 0 lines with a bare primitive |

## 6. What compiles but is still not a contract (left for the sheets' owners)

- **57 enums are listed with no variant.** They compile as empty, uninhabited enums, so a builder cannot construct them
  from the listing:
  - relations: `Value`, `Origin`, `Locatedness`, `AbsenceCause`, `Vocabulary`, `WordBlock`, `Wordness`, `ValueKind`, and
    the terms enums.
  - operators: `PlanConstant`, `PlanNumber`, `Comparator`.
  - ryoql: `ParameterType`, `RefusedKind`, `DescribeError`.
  - language: `ObservedEntryState`, `ProjectSearchScope`, `PrimaryFileRole`, `ProjectError`, `LanguageError`,
    `ManifestReading`, `FieldRequest`, `NoteRequest`, `Spelling`, `SyntaxCompleteness`, `FixedNamesError`, `Sample`, and
    the library's `Noted`, `Shape*`, `Flow*Kind`, `TargetReach`.
  - each language's `cases::{Word, Selection}`.
  - tree: `ElementOrigin`.
  - describe: `ListOperatorsError`.
  - Some may be empty by design (an error with no case). The rest need their variants listed before a work order cites
    them.
- **Opaque structs.** Many types are listed without fields (`{ .. }` or a bare name). The stub gives each a private marker
  field. That is right for values, but it means their auto traits (`Send`, `Sync`) are not proven by this check.
- **Elision.** Elsewhere in the listings, a method with `&self` and a borrowed parameter whose answer borrows that
  parameter would tie the answer to `self`. A `todo!()` body cannot show this. Only the author library was reviewed for
  it.
- **Samples only.** The 80-relation family and the per-relation filler methods were compiled for three sample relations,
  not all 80.

## Round 2 (28 Nov): enums, the last Options, injection (bead ryo-fmx3.1.13.23.4.114)

STATUS: done 28 Nov 2026. The listings, regenerated by `checks/stub-workspace.py` (30 crates, 383 files, 5,298 lines,
878 definitions, 123 impls), type-check together with `-D warnings`: **0 errors, 0 warnings**, cold, 30 of 30 (rustc
1.98.0, the command of section 1). The compile found no defect this round: every change below was made in the sheets
first and compiled clean. The five sheet checks pass. Nothing is committed.

### What changed

**1. Enums (section 6's first item, closed).** The 57 enum lines listed with no variant now say what they hold
(`[.. ENUMS 28 Nov ..]`, 77 tagged lines; each listing's header says so):
- 55 enums list **232 variants**, taken from the code at 2a207464c; each first variant's tag cites the source path and
  line. Relations 14 (with `Value`, `Origin`, `Vocabulary`, the terms enums, and the 80 `<Relation>Column` enums as one
  template line: one unit variant per column, `relation_row!`), tree 1 (`ElementOrigin`), operators 3, ryoql 2, language
  19 (12 root, 7 author library), languages 16 (`cases::Word` x9, `cases::Selection` x5, python's `fixtures::walking::Seen`).
- Payloads are named, never bare and never `Option`. Where the tip had a bare type the variant's tag says so:
  `Spelling::LastSegment(SegmentSeparator)` (new `SegmentSeparator(pub char)`), `LanguageError`'s reasons are
  `ToolMessage` (was `String`), `ShapeWord`'s two-word variants are struct variants, and `Seen` holds `NodeId`, `SeenText`
  (new `SeenText(pub String)`), `UnknownReason`, `ByteSpan`, `Integer` and `Flag` (were `u64`, `String`, `u8`,
  `(Offset, Offset)`, `i64` and `bool`).
- Four payload types the operators listing lacked are added from the tip: `ConstantEntry`, `ConstantEntryKey`,
  `WholeNumber` (moved from `plan_parts`) and `FractionNumber`.
- 2 are empty by design at the tip (`pub enum DescribeError {}`, `pub enum ListOperatorsError {}`): written `{}` so the
  listing says "no case" on purpose. Their calls cannot fail; the SDK's pinned `Result` signatures keep their names.
- Generator: the `<Column>` template notation is instantiated for the sample relations (`Parent`, `Child`), as
  `{ one pub field per column }` already was. Notation only, no contract change.

**2. The last ten Options (outbound/language, `[.. OPTION 28 Nov ..]`, 42 lines).** Owner: "optional is moronic". The
author library's `decoded_at`, `property_at`, `first_token_text`, `push_key_word`, `child_class`, `prepare_shapes`,
`shape_class_at`, `place_of` and `text_of` answer seven named enums (`DecodedText`, `FirstToken`, `KeyWordPush`,
`ShapeClass`, `PreparedShapes`, `PlaceLookup`, `SymbolText`). Each case names one cause where the tip's `None` hid
several, for example `NotUtf8` apart from `Unrecorded`, and `IncompleteSyntax` apart from `Partial`. `search_roots`
goes (NO LONGER PUBLIC): `ProjectSearchScope` is already the two named cases. The languages' call sites at the tip are
listed file by file in the languages sheet 5v. **No public line of any listing names `Option`**, and check-plain now
says so.

**3. Injection (`[changed: DI 28 Nov: ..]`, 55 lines; PATTERN.md rule 3 and section 7, from di-prototype.md section 6).**
- **table** gains a second contract concept, `store_factory/`: `StoreFactory: Sync { type Store: Tables; fn worker(&self,
  WorkerShare) -> Self::Store }`, with `WorkerShare(pub Count)`.
- **store** implements it. `Stores` is `Clone` (a clone shares the one budget), and IMPORTS drops `scheduler` (store
  decision 5 is no longer asked; decision 1's "no trait" is superseded).
- **execute** is form B: `ScanUseCaseImpl<E: ScanEnv>::new(screen, run, stores)`. The use case's handle `ScanWorkers`
  (`type Store`, `open(inputs, share) -> ScanScratch`) makes each worker's store, buffers and dictionary layer into its
  scratch. `scan` loses `<S: Tables>`. `ProjectTables::file_tables` takes the scratch, not `&mut S`.
  `ScanScratch::open(inputs, S)` goes, and `close` hands nothing back.
- **project**: `CrossFileUseCaseImpl<F>::new(language, scheduler, stores)` is form A, and `cross_file` loses its opener
  argument and its `<S, St>`. `ReceiveUseCase<S>` is generic at the trait, and `receive(handover, &mut ScanScratch)`
  replaces `(&mut S, &impl Lookup)`.
- **screen**: `screen` and `ScreenFile::column_into` lose the worker's `&mut Dictionary`; execute's per-file view holds it.
- **lint** is form B: `LintUseCaseImpl<E: LintEnv>` (scan, receive, cross-file). `LintPorts` loses `stores`, and lint
  holds no store and no opener.
- **operators**: `Run<S>` is generic at the trait, so `run` has no method-level `<S>`. `FileBuffers::open(&impl
  StoreFactory<Store = S>, WorkerShare)` replaces `new(S)`, `into_store` goes, and `PlanInputs::fill` loses
  `&mut Dictionary`.
- **Decisions.** Execute 7 and lint 7 are **settled: generic ports, per PATTERN.md** (summaries, the 5t bullets, and the
  `use-case-ports` entry in tm-entries.md section 4).
- **Compositions.** The SDK and the command line pass `Stores::new()` (and a clone) to `ScanUseCaseImpl::new` and
  `CrossFileUseCaseImpl::new` through private `ScanEnv`/`LintEnv` marker types (sheets 5j). The composition probe in
  `stub-workspace.py` now writes that wiring as types. It asserts `StoreFactory<Store = Store> + Clone + Send + Sync` for
  `Stores`, `Send + Sync` for the scan, cross-file and lint use cases, `open` then `scan` then `receive` over one
  scratch, and `cross_file(run, handovers)`.
- Sheet section 5j (5v/5w for the Option and enum parts) explains every changed line in table, store, operators, screen,
  execute, project, lint, the SDK, the command line, language, languages, relations, tree, ryoql and describe. Summaries
  are updated: code blocks, promises (table 6, execute 2 and 4, operators 5, lint 4) and "Callers to update".
- **Audit.** No `pub fn` in any listing has a store parameter or a method-level `<S: Tables>`. What remains are
  `StoreFactory::worker` itself and the two constructors that take the factory (`FileBuffers::open`,
  `CrossFileUseCaseImpl::new`). A scratch still lends its own store to its owner (`ScanScratch::store`, `parts`;
  `FileBuffers::store`). PATTERN.md section 7 allows this.
- Also corrected while regenerating DECISIONS.md: lint's decision 6 in its summary and sheet now carries build 139's own
  gate figures (69.1 ms / 2,481 ms), as DECISIONS.md already did; the summary had kept 32 ms / 177 ms.

### Checks (final)

| Check | Result |
|---|---|
| stub type-check (cold, `-D warnings`) | 0 errors, 0 warnings, 30 of 30 crates |
| check-quotes | 1,661 quotes, 0 failures |
| check-types | 772 types, 0 defined twice |
| check-graph | 22 sheets, 0 failures |
| check-ledger | 305 declarations, 0 failures |
| check-plain | 0 lines with a bare primitive **or an `Option`** (extended this round: an `Option<` in any public signature or field, a newtype's included, is a failure) |
| bare enums | 0 (`DescribeError`, `ListOperatorsError` written `{}` on purpose) |

DECISIONS.md is regenerated from the summaries (its generator reproduced the old file exactly, except lint 6 above).
START.md is regenerated: the counts are unchanged, and its footer now links PATTERN.md and this page.

### Still open after round 2
- **Opaque structs and form B's auto traits.** `ScanEnv` and `LintEnv` are `Send + Sync` supertraits, and their
  associated types carry the bounds the real fields need (`Stores: StoreFactory + Send`, `Run: .. + Send + Sync`). The
  stub holds `E` itself, so it proves the bounds are stated, not that a real field set satisfies them.
- **Form B's trigger reaches further.** `LoadService<P, L, O>`, `LowerService<C, R, O>` and `CheckService<S, C>` hold
  other crates' services. They stay form A until their sheets' owners apply rule 3.
- **Tastemaker placement.** `ScanEnv`/`LintEnv` sit in `use_case.rs` beside their structs. The `use-case-ports` entry
  admits them as the struct's one parameter. No rule yet places a trait in `use_case.rs`.
- **The language contract** still threads the worker's layer as an argument: `FactSource::fill(.., words: &mut
  Dictionary, ..)`. It was outside this bead's five crates.
- **Not run.** The DI prototype's tests and benchmark (di-prototype.md section 6) await the owner's go. The 80-relation
  family is still compiled for three samples.

## Round 3 (surface, 28 Nov): use cases, ports, factories (bead ryo-fmx3.1.13.23.4.115)

STATUS: done 28 Nov 2026, not reviewed. Owner, 28 Nov: "the ONLY contracts that we should see are the use cases"; "we also need
to build the adapters, so there's that part of DI. but im not sure that's really a contract?"; and, on this pass, "Except
anything that might need to be public, so you fulfill the adapters". The regenerated stubs (30 crates, 399 files, 5,406
lines, 885 definitions, 123 impls, 260 `pub(crate)` items) type-check together with `-D warnings`: **0 errors, 0 warnings**,
cold (the target directory removed first), 30 of 30, rustc 1.98.0, the command of section 1. The five sheet checks pass.
Nothing is committed.

### What changed

- **Three sections in every api.txt.** `# USE CASES` holds the use-case traits (for a domain crate, its interface traits) and
  the request, report, error and value types they reach. `# PORTS` holds the contract the crate needs, declared here because
  this crate uses it, or the domain contract an outbound crate implements. Everything an implementer must build or read stays
  with it (the owner's correction). `# FACTORIES (not a contract)` holds the wiring an edge calls: each adapter factory, each
  service with its `new` and its impl, the `*Ports` structs, the `*Env` traits, and the test fixtures behind `fixtures`
  that implement a port. The sorting was done by machine, from roots plus a closure over every public signature, across
  crates. Hand decisions were added for the inherent calls a drafted caller or implementer makes on a value a use case
  hands out (for example `FrozenDictionary::layer`, `Programs::reads`, `ScanScratch::parts`, `Shape::columns`). Each
  summary's "The public API" is now three code blocks under those headings, and each sheet's section 5 ends with a
  "Surface" note.
- **Private now: 438 lines**, each under `# NO LONGER PUBLIC` with `  -- SURFACE private:` and a one-line reason, its
  signature and old tags kept. Most are in the command line (127: everything but `resources::command`, `resources::run`
  and the `resources` module), the languages (165: the case harness, python's walking and growth helpers),
  relations (52), operators (44), ryoql (21) and screen (14).
- **Ports moved to their one user** (PM rule: a port is declared by the crate that uses it, unless several unrelated crates
  use it):
  - `ryo_cache::CachePort` moves to `ryo_lint::CachePort`, used by lint alone. Cache offers the same calls as its use case,
    `ryo_cache::inbound::use_cases::cache::interface::CacheUseCase`, and lint's factory
    `outbound::cache::factory::cache(C: CacheUseCase)` wraps it.
  - `ryo_corpus::CorpusPort` and `PathGlobsPort` move to `ryo_lint::CorpusPort` and `ryo_lint::PathGlobsPort`, used by lint
    alone. Corpus offers `CorpusUseCase` and `PathGlobsUseCase`, and lint's factories `outbound::corpus::factory::corpus` and
    `outbound::path_globs::factory::path_globs` wrap them.
  - Kept where they are: `SchedulerPort` (project and lint), `LanguagePort` (project, describe, lint, validate), `Tables` and
    `StoreFactory` (operators, execute, project), relations' `RowWriter`/`Rows`/`Term`/`RelationsItem`. validate's
    `CheckPort`/`JudgePort`, describe's `OperatorCatalogPort`, lint's `LoadPort`/`ScreensPort`/`PopulationPort`/`MemoryPort` and
    execute's `ProjectTables`/`CrossFileSink` were already declared by their user.
- **Form B where its trigger holds** (PATTERN.md section 7). Each of these services holds another crate's service, so each
  takes one environment, listed under FACTORIES:
  - `LoadService<E: LoadEnv>` (programs: `Parse`, `Lower`, `Prepare`);
  - `LowerService<E: LowerEnv>` (plan: `Compare`, `Catalog`, `Operators`);
  - `SyntaxService<E: SyntaxEnv>` (ryoql: `Operators`);
  - `CheckService<E: CheckEnv>` (ryoql: `Syntax`, `Catalog`).

  `ParseService<S>` and `DescribeService<S>` hold only ryoql's own parser and stay form A.
- **Tastemaker.** tm-entries.md 5d drafts `idiomatic.arch/env-beside-struct`. It places each `*Env` trait in the
  `use_case.rs` or `service.rs` of the struct it parameterises: one per file, named `<stem>Env`, `Send + Sync`, associated
  types only, and the struct's one parameter. It comes with `concept` 0.2.1 / `service-shape` 0.2.1, which admit that trait.
  PATTERN.md's `service.rs` row and its form B row say the same.
- **`FactSource::fill` keeps its dictionary argument**, by the brief's own condition. The `&mut Dictionary` is the worker's
  layer, not a long-lived collaborator, and the run's operators intern into it between two fills of one visit. So by
  PATTERN.md section 7 it stays in the worker's scratch and is lent per call. The language sheet's Surface note records why.
- **Generator** (`checks/stub-workspace.py`). A `  -- SURFACE private:` line is written `pub(crate)` (an inherent method as
  `pub(crate) fn`, a macro unexported) with `#[allow(dead_code)]`, because a `todo!()` body never calls it. It is re-exported
  at most `pub(crate)`. The composition probe names the four form-B environments and builds the load and lowering services
  from them. It also wraps `discard()`, `globset()` and `memory(..)` with lint's three new port factories.
- **The check bites.** A probe was added by hand to the throwaway stubs and then removed:
  - `pub fn surface_probe2() -> ryo_symbols::BodyMatch` in symbols fails: "type `BodyMatch` is more private than the item".
  - A call of `FrozenDictionary::same` and a use of `BodyMatch::Shared` from programs fail with E0624 ("method `same` is
    private") and E0603 ("enum `BodyMatch` is private").

### Public lines per crate, before and after

Before is the listing at the start of this pass; after counts only the three public sections. Lint, plan, programs and ryoql
grew by the moved ports and the four environments.

| Crate | before | after | use cases | ports | factories | private now |
|---|---|---|---|---|---|---|
| domain/table | 84 | 80 | 10 | 70 | 0 | 4 |
| domain/tree | 171 | 168 | 165 | 3 | 0 | 3 |
| domain/symbols | 37 | 31 | 31 | 0 | 0 | 6 |
| domain/relations | 431 | 385 | 328 | 33 | 24 | 52 |
| domain/operators | 304 | 260 | 202 | 46 | 12 | 44 |
| domain/ryoql | 121 | 105 | 88 | 0 | 17 | 21 |
| domain/plan | 107 | 111 | 103 | 0 | 8 | 0 |
| domain/programs | 79 | 82 | 72 | 2 | 8 | 1 |
| outbound/scheduler | 23 | 23 | 0 | 11 | 12 | 0 |
| outbound/store | 59 | 59 | 0 | 59 | 0 | 0 |
| outbound/cache | 44 | 44 | 38 | 0 | 6 | 0 |
| outbound/language | 627 | 626 | 586 | 21 | 19 | 1 |
| outbound/corpus | 71 | 71 | 53 | 2 | 16 | 0 |
| application/screen | 80 | 66 | 28 | 32 | 6 | 14 |
| application/execute | 70 | 70 | 51 | 10 | 9 | 0 |
| application/project | 46 | 46 | 36 | 0 | 10 | 0 |
| inbound/lint | 128 | 145 | 97 | 28 | 20 | 0 |
| inbound/validate | 23 | 23 | 11 | 5 | 7 | 0 |
| inbound/describe | 54 | 54 | 37 | 4 | 13 | 0 |
| edges/sdk | 150 | 150 | 150 | 0 | 0 | 0 |
| edges/cli | 130 | 3 | 3 | 0 | 0 | 127 |
| languages | 208 | 48 | 0 | 0 | 48 | 165 |
| **total** | **3,047** | **2,650** | | | | **438** |

### Checks (final)

| Check | Result |
|---|---|
| stub type-check (cold, `-D warnings`) | 0 errors, 0 warnings, 30 of 30 crates |
| check-quotes | 1,661 quotes, 0 failures |
| check-types | 753 types, 0 defined twice (772 before: the types that went private are no longer counted) |
| check-graph | 22 sheets, 0 failures (no IMPORTS line changed) |
| check-ledger | 305 declarations, 0 failures |
| check-plain | 0 lines with a bare primitive or an `Option` |

DECISIONS.md was regenerated from the summaries. Its generator reproduced the old file exactly, and the result is
unchanged, because no surface change alters a decision or a promise. START.md was regenerated: the decision counts were
checked against every summary and are unchanged, and its opening now names the three kinds.

### Still open after round 3
- **Large surfaces stay large by the owner's correction.** language keeps 626 public lines. They are the author library
  and everything the nine languages must build. relations keeps 385, operators 260 and tree 168. The SDK keeps all 150: it is
  an edge, and its resources are the product's use cases.
- **Machine judgement.** "A drafted caller or implementer needs it" was read from the other crates' sheets and listings by
  name. A sheet owner may still make a kept value call private, or show that a private one is needed. The stub proves only
  that no listed line reaches a private item.
- **table's USE CASES** holds only values that other crates' use cases name: table offers no use case of its own.

## Round 4 (NOCOPY, 28 Nov): hot data stays in the store (bead ryo-fmx3.1.13.23.4.116)

Owner, 28 Nov: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". Layer 1 of PATTERN.md section 8 checks the shapes the compiler holds. The listings checked
were table, tree, store, language, execute, project and operators, plus screen, whose port copied columns (below).

| Shape | Held by | Result |
|---|---|---|
| a reader borrows the table | `Tables::read<'t>(&self, &'t Self::Table) -> Self::Reader<'t> where Self: 't` (table); `Store::read` the same (store) | held |
| a reader is `Copy` | `Tables::Reader<'t>: TableRead + Copy`; `impl Copy for WorkerReader<'_>` | held. **Changed**: `PlanInputs::Input<'a>: TableRead + Copy`, was `TableRead` alone (operators). A kernel's input is a reader, so it is held like one |
| a cursor is `Copy` | `ColumnRead: Copy`; `impl Copy for WorkerColumn<'_>` | held |
| a table handle shares | `Tables::Table: Clone`, tagged as a handle; `impl Clone for WorkerTable` | the compiler cannot see depth; held by the contract case `a_cloned_table_shares_its_cells` (table 6e) |
| no method outside table and store returns an owned list of cells | every public line of the seven listings | held for returns. **Changed**: `TableRead::column_into(&self, ColumnNumber, &mut Vec<CellWord>)` is removed from the table contract, with `WorkerReader::column_into` in store. It wrote a column into a buffer the caller owns. The table spike C counted it at the antijoin's keyed read: 119,471 calls and 2,007,200 copied cells on dagster. **Changed**: `ScreenFile::column_into(.., &mut Vec<CellWord>) -> Facts` (screen) is `facts(&self, Relation) -> Facts<Self::Reader<'_>>`, with `type Reader<'r>: TableRead + Copy`; F3, its reason for copying, was removed by A5 (screen sheet 5n) |

Left as they are, and why. These are not owned cell lists, or they are the store's own.
- `TableFill::take -> Vec<CellWord>` and `TableFill::column(Vec<CellWord>)`: the store's spare, lent and handed back.
- `TableWrite::row(&[CellWord])` and `TableWrite::column(&[CellWord])`: cells the caller makes, written into the store.
- `TableRead::matching(.., &mut Vec<RowNumber>)`: row numbers, not cells.
- `AdmittedSubjects<'a>(pub &'a [CellWord])`: borrowed.
- tree's `-> &[Position]`: borrowed.
- `Tables::Packed`: the store's sendable form.
- language's `Bytes(pub Vec<u8>)`: source bytes.

Every changed line is tagged `[changed: NOCOPY 28 Nov: ..]` with its old text. `checks/stub-workspace.py` was re-run (30 crates,
885 definitions, 123 impls). The cold type-check used a new, empty target directory
(`/workspaces/idiomatic-check-target/ryo-contract-stubs-nocopy`, deleted afterwards) with the command of section 1:
**0 errors, 0 warnings**, 95 crates checked. The other layers are in tm-entries.md section 6 (Tastemaker), table 6e, store 6,
execute 6n, project 6n and screen 6 (contract tests), and gate-nocopy.md (the gate).

## Round KIT-CELLS (30 Nov): the language test kit holds no cells

Owner, 30 Nov, on the kit's `Collect` holding cells copied out of a table as `CollectedWord(u64)`: "no exceptcion".
outbound/language api.txt: `ryo_language::contract::Collect` is opaque over ryo_table's fixture `CountingStore`, a `Rows`
writer per row type, read back through `Collect::read` -> `CollectedReader`/`CollectedColumn` (`TableRead`, `ColumnRead`);
`CollectedWord`, `CollectedRow`, `Collect::rows` and `Collect::count` are under NO LONGER PUBLIC. `checks/stub-workspace.py`
now gives a generic trait's parameters the impl's arguments when it copies a method (`impl Rows<SyntaxErrorRow> for
Collect` gets `fn write(&mut self, SyntaxErrorRow)`; it wrote `Row`, E0425). Re-run: 31 crates, 1057 definitions, 368
impls; the cold type-check of section 1 (32 packages, `-D warnings`) into a new, empty target directory
(`/workspaces/idiomatic-check-target/ryo-contract-stubs-kitcells`, deleted afterwards): **0 errors, 0 warnings**, 97 crates
checked.

Follow-on, KIT-CELLS 30 Nov: domain/relations' `row_writer/fixtures.rs` is `Written`, a writer over ryo_table's fixture
`CountingStore` read back through `Written::read` (no list of rows; off the listing, a comment changed); the languages' item
tests (python `indent_region`, rust `mention`), python's `walked_rows` and fillers bench fill through the new kit line
`ryo_language::contract::Collect::fill(&mut self, Relation) -> &mut dyn TableFill` and read back through `Collect::read`
with `ryo_language`'s re-exports, so no language names ryo_table. Re-run: 31 crates, 1057 definitions, 368 impls; the cold
type-check of section 1 (32 packages, `-D warnings`) into a new, empty target directory
(`/workspaces/idiomatic-check-target/ryo-contract-stubs-kitcells2`, deleted afterwards): **0 errors, 0 warnings**, 97 crates
checked.
