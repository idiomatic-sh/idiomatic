# The drafted contracts, compiled together (bead ryo-fmx3.1.13.23.4.110)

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
cd /workspaces/idiomatic-target/ryo-contract-stubs && RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo -p idiomatic-sh-ryo-cache -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-css -p idiomatic-sh-ryo-describe -p idiomatic-sh-ryo-execute -p idiomatic-sh-ryo-go -p idiomatic-sh-ryo-html -p idiomatic-sh-ryo-json -p idiomatic-sh-ryo-language -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-markdown -p idiomatic-sh-ryo-operators -p idiomatic-sh-ryo-plan -p idiomatic-sh-ryo-programs -p idiomatic-sh-ryo-project -p idiomatic-sh-ryo-python -p idiomatic-sh-ryo-relations -p idiomatic-sh-ryo-rust -p idiomatic-sh-ryo-ryoql -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-screen -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo-store -p idiomatic-sh-ryo-symbols -p idiomatic-sh-ryo-table -p idiomatic-sh-ryo-toml -p idiomatic-sh-ryo-tree -p idiomatic-sh-ryo-typescript -p idiomatic-sh-ryo-validate --all-targets --offline --target-dir /workspaces/idiomatic-check-target/ryo-contract-stubs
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
