# languages/{python, typescript, rust, go, html, css, markdown, json, toml}
STATUS: drafted (28 Nov 2026; reviewed, not agreed). Bead ryo-fmx3.1.13.23.4.23.
Revised after review.md (28 Nov): the IMPORTS line holds because decision 4 (a) is taken (the language listing now re-exports every name a language writes, review B10), `KindSet` is the store's and the conformance kit is on the language listing (the two cross-sheet gaps closed), the run's layer is `ryo_symbols::Dictionary`, and the crate-internal traits the review's ledger section D sends here are named.
Adversarial review (28 Nov): the walkers and fills cannot be written until the store lists 14 tree calls and makes `FileTree` `Sync`, the hand-written `Fillers` macros and 26 python helpers must become generic for "no per-row `dyn`" to hold, python's walk fixtures now take the language's `FixedIds`, and the test kit, three re-exports and those tree calls are named as needs on other sheets (`adversarial-review.md`). Lines it changed are marked [ADV].
System review (28 Nov): A1's 14 tree calls are listed (table's tree half or inherent on `ryo_tree::FileTree`), A2 holds (`FileTree: Send + Sync` on the store listing), and the store no longer imports the language, so `ryo_tree::FileTree` in these signatures is unconditional (section 5s; system-review.md).
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.161; review.md beside this sheet): re-reviewed against REVIEW-CHECKLIST.md A1-M5. Fixed here and in the work order: file names (D2: every destination a concept directory plus a primitive, rule R1; 27 module files of husks left behind), the six files over 400 lines split (D4, rule R2), the use-case module files given exactly (I4), the LEAK move of `indent-region` and `mention` made whole (5L), `named` written in all nine, python's settings as `settings::types` and `settings::parser_settings::value` (D2), the two `fixtures::contracts` modules and four private fixture modules listed (A5, A7), the DONE WHEN lines made commands (I1, I4). Needs other crates: section 5r.
Made 28 Nov (owner: make it now; bead ryo-fmx3.1.13.23.4.105): the tree is `domain/tree`; `FileTree`, `FileTreeWriter`, `KindSet`, the tree traits and words are `ryo_tree`'s, re-exported by the language listing (no language names the store).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). B133 = f0219b3b3 (cited for the
line and test counts the brief asks for, and where something existed only there). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces, `@rev:path:line`.
`LG/` is `crates/ryo/languages/`. One sheet for the nine; a line per language only where it differs. Lines that name a
`ryo_table` type are measured at the gate with the table listing (+0.2% instructions or less on fastapi and dagster
against build 139). The contract the nine implement
is the `outbound/language` sheet; this sheet uses its types and redefines none.

## 1. Owns
Each crate owns the facts of one language: how its files are recognised, parsed by its parser library, walked into the
tree and filled into the catalog's relations, and how its manifests are read. One thing per crate (one language). What
the draft takes out is not a language's: its second per-file contract (`ParseContract`, which only wraps the walk), the
SDK as its dependency, and 96 files that hold only a comment [changed: CONSIST 28 Nov: was 30; the work order's scan of every .rs file found 96 (43 of them tests), not counting rust's 4 parse fixtures, which are inputs].

## 2. On main (f4ae3bd802)
- **Where.** `LG/{python, typescript, rust, go, html, css, markdown, json, toml}`, one crate each
  (`idiomatic-sh-ryo-<language>`, library `ryo_<language>`). 208,437 Rust lines with tests, 72,622 without (production
  `src/` less `_test.rs`, `tests/`, `fixtures`, `cases.rs`, `benchmarks/`); 778 `#[test]`; 85 inline scenarios (rust 77,
  python 5, typescript 3).
- **Per language** (lines with tests / production / `#[test]`): python 63,185 / 25,132 / 171; typescript 33,197 / 10,742 /
  93; rust 49,733 / 14,386 / 340; go 24,968 / 9,283 / 68; html 7,876 / 2,311 / 21; css 6,531 / 2,409 / 19; markdown
  7,510 / 2,878 / 23; json 6,792 / 2,414 / 19; toml 8,645 / 3,067 / 24.
- **Public items: 126** in the nine together (by `^\s*pub (const )?(fn|struct|enum|const|static|type|trait|mod) ` over
  `lib.rs`, `settings.rs`, `cases.rs`, `fixtures*`): python 25, typescript 17, rust 15, go 12, markdown 12, toml 12, html
  11, css 11, json 11. Of these, the product surface (not behind the `fixtures` feature) is 15: `linked()` in each, and
  python's `linked_with_settings` and `settings::{PythonTargetVersion, PythonParserSettings, new, target_version}`.
  ```
  pub fn linked() -> ryo::languages::Language {  @f4ae3bd802:crates/ryo/languages/go/src/lib.rs:25
  pub fn linked_with_settings(settings: settings::PythonParserSettings) -> ryo::languages::Language {  @f4ae3bd802:crates/ryo/languages/python/src/lib.rs:34
  pub enum PythonTargetVersion {  @f4ae3bd802:crates/ryo/languages/python/src/settings.rs:14
  pub struct PythonParserSettings {  @f4ae3bd802:crates/ryo/languages/python/src/settings.rs:85
  ```
  `linked()` is at line 25 of `lib.rs` in all nine at main.
- **The contract implemented** (the old reader): each language implements the SDK's `Parse` (`ParseUseCase`) with
  `read_tree` and one generated reader per relation, written as file-form `ryo::reads!` blocks, and `Project`. `reads!`
  blocks (syntax and manifest): python 57, typescript 38, rust 29, go 26, html 9, markdown 9, json 8, toml 8, css 7.
  No `fills!` anywhere.
- **Traits.** 2 `pub trait` lines, both inside Rust *source fixtures* (text the rust language reads in its tests), not
  contracts: `pub trait CacheKey {` (`LG/rust/tests/fixtures/corpus/ruff_cache_key.rs:74`) and `pub trait Run {}`
  (`LG/rust/tests/fixtures/relations/visibility/input.rs:12`). 30 crate-internal traits: each language's own ports
  (`SyntaxPort` in all nine; `NotesPort`, `ManifestReadingPort` in go, python, typescript, rust (as `ManifestPort`);
  python's `BraceFormatSyntaxPort`, `FormatSyntaxPort`, `LiteralExpressionSyntaxPort`, `ModuleContextPort`; rust's
  `ConditionsPort`, `JobSchedulingPort`, `PatternMatchingPort`, `RepositoryPort`, `RefinementsItem`; typescript's
  `EmbeddedPort`), two fixture `Show` traits, and the Ruff bench's `PreparedEngine`.
- **Who calls them.** `linked()` only, from: the command line (`cli/src/languages.rs`, generated by `cli/build.rs`),
  Tastemaker's command line (`crates/tastemaker/cli/src/languages.rs`), the command line's replay tests, and each
  language's linter benchmark. `ryo_rust::fixtures::expected` from the call-count template. `ryo_python::settings` from the
  Ruff benchmark.
- **Proof.** Per language: `tests/conformance.rs` (the catalog against hand-written `expected.rs` rows: python 50,
  typescript 35, rust 26, go 23, html 12, markdown 12, json 11, toml 11, css 10 relation fixtures) and
  `tests/allocation.rs` (reading a file allocates no more than the parser library alone):
  ```
      ryo::languages::contract::allocations_of_linked(  @f4ae3bd802:crates/ryo/languages/go/tests/allocation.rs:9
  ```
  Per-relation item tests and per-module case tables under `src/domain/*`; a provider bench in all nine
  (`benchmarks/provider/bench.rs`, Divan, `generated_every_relation`), plus python `manifest_reading` and typescript
  `embedded`, `manifest_reading` workloads:
  ```
  name = "provider"  @f4ae3bd802:crates/ryo/languages/python/Cargo.toml:53
  path = "benchmarks/provider/bench.rs"  @f4ae3bd802:crates/ryo/languages/python/Cargo.toml:54
  ```
- **Tastemaker entries** (`crates/ryo/tastemaker.toml` at main): 25 (a language depends on the SDK alone), 40
  `extension-point-ports`, 47 `no-language-names` (engine side), 61 `collection-members` (`ryo::languages::ReadItem`), 63
  `item-contract`, 64 `item-fixtures`, 71 `absence-cites-the-standard`, 83 the command line's `build.rs` that links the
  languages, 195 `provider-imports`, 196 the language spec:
  ```
  { spec = "idiomatic.ryo/language", include = ["languages/{lang}"], description = "Every language the directory holds is a language: its own placement, its two use cases, its file of kinds, a syntax adapter for each parser library, a `linked` function, its fixtures and the allocation and conformance tests; and each of its answers is held by its fixtures." },  @f4ae3bd802:crates/ryo/tastemaker.toml:196
  ```
  Line 194 leaves seven of the nine out of the three language placements ("unwritten scaffolds"): only rust and json are held by
  the language spec (at main and at the tip; not re-read beyond that comment).

## 3. On the perf branch (2a207464c)
- **Where.** The same nine crates. 165,495 lines with tests, 76,531 without; 500 `#[test]`; 66 inline scenarios (rust 59,
  python 4, typescript 3). Per language (lines with tests / production / `#[test]`): python 48,250 / 26,582 / 90;
  typescript 27,237 / 11,449 / 39; rust 41,958 / 14,882 / 290; go 19,016 / 9,720 / 27; html 7,038 / 2,523 / 12; css
  5,095 / 2,750 / 12; markdown 6,200 / 3,015 / 12; json 5,377 / 2,439 / 11; toml 5,324 / 3,171 / 7.
- **Public items: 134** (same count): python 49, rust 16, go 12, typescript 10, markdown 10, toml 10, html 9, css 9,
  json 9. Product surface 19: the 15 of main, plus `walk()` on python, typescript, rust and python's
  `walk_with_settings`:
  ```
  pub fn walk() -> impl ryo::languages::Walk {  @2a207464c:crates/ryo/languages/python/src/lib.rs:81
  pub fn walk_with_settings(settings: settings::PythonParserSettings) -> impl ryo::languages::Walk {  @2a207464c:crates/ryo/languages/python/src/lib.rs:95
  pub fn walk() -> impl ryo::languages::Walk {  @2a207464c:crates/ryo/languages/typescript/src/lib.rs:71
  pub fn walk() -> impl ryo::languages::Walk {  @2a207464c:crates/ryo/languages/rust/src/lib.rs:76
  pub fn linked() -> ryo::languages::Language {  @2a207464c:crates/ryo/languages/html/src/lib.rs:18
  ```
  The only callers of a `walk()` are doctests and python's fillers bench (`let walk = ryo_python::walk();`
  `@2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:209`), which no Cargo target builds
  (section 4). Python's `fixtures` grew from 10 to 32 items (`grown`, `table_laws`, `walking`; four take `&NodeTable`).
- **The contract implemented, three times over.** Each language implements the walk (`Walk` with `Fillers`, written as
  `ryo::fills!` items: python 49, typescript 31, go 19, html 8, markdown 8, json 7, toml 7, css 6; rust through its own
  150-line wrapper macro `fills_rows!` (23 uses) and one direct `fills!`), `Project` (manifest-form `reads!`: python 8, typescript,
  rust, go 6 each), and still `Parse`, whose struct only wraps the same walk again and hands it to the engine:
  ```
      numbered: languages::NumberedWalk<crate::domain::file_view::types::GoWalk<crate::inbound::contracts::walk::contract::WalkPorts>>,  @2a207464c:crates/ryo/languages/go/src/inbound/contracts/parse/contract.rs:20
  ```
  and `link!` gets the walk a second time:
  ```
          walk: Arc::new(GoWalk { ports: WalkPorts { syntax: Arc::new(tree_sitter_go()) } }),  @2a207464c:crates/ryo/languages/go/src/lib.rs:40
  ```
  The `ParseContract` files are 94 to 142 lines in each language (python's `parse/` folder also holds about 1,220 lines of fills
  for brace formats, formats, format specifications, literal expressions, raw formats and token links, under the wrong
  word). One answer differs between the two copies: python's `FileRelations::uses_project`
  (`fn uses_project(&self) -> bool { true }`  `@2a207464c:crates/ryo/languages/python/src/inbound/contracts/parse/contract.rs:82`)
  against the walk's default `false` (the outbound/language sheet, 5a).
- **Dependencies.** Each language depends on the SDK; python also, optionally (its `fixtures` feature), on `relations`,
  which the allowlist forbids:
  ```
  ryo_relations = { package = "idiomatic-sh-ryo-relations", path = "../../crates/relations", optional = true }  @2a207464c:crates/ryo/languages/python/Cargo.toml:35
  { rule = "idiomatic.arch/internal-package-allowlist", include = ["languages/*/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk"] },  @2a207464c:crates/ryo/tastemaker.toml:22
  ```
  [ADV] That dependency is named by no source file (`git grep ryo_relations` over `LG/python` finds only `Cargo.toml`
  lines 35 and 60); it goes in the landing:
  ```
  fixtures = ["ryo/fixtures", "dep:serde_json", "dep:ryo_relations"]  @2a207464c:crates/ryo/languages/python/Cargo.toml:60
  ```
  What a language names of the SDK (in `src/` and `tests/`): only `ryo::languages::*` (python 449 sites, rust 243,
  typescript 207, go 186, markdown 95, html 74, css 72, json 66, toml 64), the macros `ryo::fills!`, `ryo::reads!`,
  `ryo::link!`, and one `ryo::resources` in toml. Nothing of the linter, query or report.
- **Traits.** The same 2 `pub trait` fixture lines; **47** crate-internal: the 30 of main plus 17 writers of the walk's
  tree, one or two per syntax adapter (`Output`, `Sink`, `Out`, `Ops`, `Tree`, typescript `Syntax`/`Interner`, rust
  `SyntaxWalk`/`Cell`/`FieldTree`, python `ModelView`/`Shape`), for example
  `pub(crate) trait SyntaxWalk: SyntaxPort {`  `@2a207464c:crates/ryo/languages/rust/src/outbound/syntax/interface.rs:82`.
- **Who calls them.** `linked()` from the same edges as main, plus the SDK's own tests (9 files), the lint images
  (`None => Ok(provider::linked()),`  `@2a207464c:crates/ryo/crates/executor/benches/lint_image/bin/vec.rs:12`), Tastemaker's
  benchmark project (`ryo_python::linked(),`  `@2a207464c:crates/tastemaker/benchmarks/project/live/lib.rs:16`), and the
  three linter benchmarks (section 8).
- **Proof.** `tests/conformance.rs` in all nine again (restored on the walk by bdb7371617, 11-26), same `expected.rs`
  counts as B133 (python 53, others as main); `tests/routes.rs` (frozen rows) and `tests/numbered.rs` in all nine. No
  `tests/allocation.rs` anywhere. One provider bench (go), re-pointed at the numbered visit
  (`let engine = linked.parse_engine();`  `@2a207464c:crates/ryo/languages/go/benchmarks/provider/bench.rs:48`). The growth
  harness runs for python only (`walk/contract_test/growth_test.rs`). Unit tests on the walk's own modules are thin: by a
  path grep (`walked*`, `file_view`, `*_facts`, `walk`, `node`, `model`), python 27, markdown 5, html, css, json 4 each,
  rust 3, typescript, go, toml 1 each.
- **Tastemaker entries** (tip): 22, 38, 45, 59 (still `ReadItem`), 61, 62, 68, 78, 185 `provider-imports` (allows
  `ryo::languages::*`, `ryo::link`, `ryo::reads`, `ryo::fills`), 186 the language spec, unchanged in text: it still asks for
  "its two use cases" and "the allocation and conformance tests".

## 4. What changed between them
The brief's figures reproduce: lines with tests 208,437 (main) -> 248,107 (B133) -> 165,495 (tip); tests 778 -> 840 -> 500.
Split by kind (B133 -> tip): production 101,627 -> 76,531; unit and integration tests 110,277 -> 63,285; fixtures and
`cases.rs` 23,774 -> 15,774; benchmarks 12,429 -> 9,905. **Production at the tip is 5% above main (72,622)**: the walk
replaced the old reader at about the old reader's size; what went in the net is tests.

**Main -> B133 (+39,670 lines, +62 tests):** the walk was added beside the old reader in every language (`fills!` items,
`file_view`, python's `*_facts` and `model`, go's `walked`, the `walked_*` modules of html, json, markdown, toml),
`tests/routes.rs` and `tests/numbered.rs`. Two contracts side by side: what the owner allowed for a prototype only
("we must have a single contract, never two. it' fine now for prototyping but this is never something we'd check in",
engine/STATE.md:1706, 22 Nov).

**B133 -> tip (31 commits on `LG/`; -82,612 lines, -340 tests):**
| What went | Commit | Should it have |
|---|---|---|
| the old reader in each language: file-form `reads!`, `read_tree`, per-relation answers, the adapter's old read (python -34,688 lines, go -9,861, rust -8,529, typescript -8,142, html -5,663, json -4,972, markdown -4,550, toml -4,487, css -4,054) | 7dac50ba0e, 761b1b7f3a, 55edecb98a, ed1e28238a, 00d0d00c0a, b7a334d4d2, b84aed561c, 0a55931b08, 37827e3c9f (all 11-26) | **yes**: it was the second contract; the walk filled every relation the reader read (checked per language: every relation read at B133 is filled at the tip, except `syntax-tree`/`syntax-child`, which the tree answers) |
| the old reader's own tests: per-relation `item_test.rs` (python 41, typescript 32, rust 25, go 20, html 9, markdown 9, toml 9, json 8, css 7) and case tables over the old element table | the same commits; 9153a745b4 (106 more) | **yes, with the reader**; the relations they held are held on the walk by the conformance rows restored in bdb7371617 |
| `tests/allocation.rs` in all nine | the same commits ("the old conformance and allocation contracts (gone from the sdk)") | **no**: it held a property of the contract, not of the old reader; never restated on the walk; the language spec (tip line 186) still requires it |
| the provider bench in eight languages, with python's `fillers` and `manifest_reading` workloads and typescript's `embedded` and `manifest_reading` (typescript `performance/` 183 lines gone) | the same commits ("the bench provider (it timed the old reader)") | **no**: go's was re-pointed at the numbered visit in 761b1b7f3a and still runs; the other eight could have been. Python's `performance/fillers/bench.rs` and `manifest_reading/bench.rs` are still in the tree but no Cargo target builds them (their only `[[bench]]` went in 7dac50ba0e), while the crate's `[package.metadata.ryo.performance]` still names `fillers_whole_and_by_key`; python, typescript, rust and toml keep that metadata with no bench |
| syntax adapters' own tests (`outbound/syntax`: python 11 -> 1, toml 5 -> 1, rust 4 -> 2, go 3 -> 1, typescript 3 -> 1) and rust's 18 inline scenarios in `ra_ap_syntax/adapter_test.rs` | the same commits ("native reader and old build comparisons") | **partly no**: the adapters remain (1,138 to 7,120 lines each) and now write the walk's tree; their tests compared against the old read and were not restated against the walk |
| the walk's tests that compared it with the old reader (python `binding_facts`, `lexical_facts`, `keyed_rows`) | 7dac50ba0e | **yes**: the frozen routes are that comparison now |
| python's import relations (`import-head`, `import-alias-parts`, `import-line-comment` and three more), their rows and the walk's import presence | e5b19f2cad, 24fe47f825 (I001 on the general forms) | **yes by the rule** ("canonical never names a language"); **but it cost a gain**: perf row 3, fastapi +12%, dagster +16 to +27%, open as ryo-fmx3.1.16.13 |
| six Ruff benchmark test cases (1,364 lines; "a request/report field with no product user") | 149fd91748 | not decided here: a benchmark's own tests (the benchmarks sheet) |
| dead items the compiler named after the readers went (python 125, typescript 24, toml 1, rust 1), features and optional dependencies (`arrow`, `mimalloc` prototypes) | 67c2a3b9b0, 35b6eaf0cf, 6f29f71647, 491675b92e | yes (no caller, no contract) |

**Left behind that should not be:** 96 files that hold only a comment (python 61, typescript 17, rust 9, toml 7, go 1, json 1;
43 of them tests) [changed: CONSIST 28 Nov: was 30 (python 21, typescript 6, toml 2, rust 1), the non-test husks seen first; the
work order's scan of every .rs file at 2a207464c finds 96, less rust's 4 parse fixtures, which are inputs], the
husks of deleted modules, for example
`//! Schedule-order resolution (Spike ryo-fmx3): run the file's schedule in order, keep the latest event of each (namespace, name),`  `@2a207464c:crates/ryo/languages/python/src/domain/binding_resolution/service.rs:1`.
Two of them are named by `perf-gains.tsv` as where rows 31 and 44 live (`domain/binding_resolution/service.rs`, 8 lines;
`domain/imports/service.rs`, 13 lines): the code of those gains is in `domain/binding_facts/service.rs` (416 lines) and
`domain/model/flow/`, a correction for that file.

**Per language, what went and whether it should have** (lines with tests B133 -> tip; tests B133 -> tip):
- **python** 85,604 -> 48,250; 210 -> 90. Old reader (34,688 lines, with `application/{completion, format_parsing,
  literal_expression_parsing, raw_format}` and 13 `binding_*`/analysis modules reduced to comment-only husks): yes. Its
  fills for those concepts exist on the walk (49 relations filled, among them `FormatParse`, `RawFormatSegment`,
  `LiteralExpressionParse`, `BindingResolution`). Import relations: by the rule, with the row-3 cost. Lost wrongly:
  allocation test, provider bench (and with it the build of `fillers` and `manifest_reading`), 10 of 11 syntax adapter
  tests, four manifest cases that needed the old notes (7dac50ba0e names them).
- **typescript** 36,295 -> 27,237; 99 -> 39. Old reader of 32 relations: yes. Lost wrongly: allocation test, provider bench
  with `embedded` (vue, svelte) and `manifest_reading`, 8 of 9 contract tests, 2 of 3 adapter tests.
- **rust** 51,940 -> 41,958; 343 -> 290. Old reader of 21 relations, `native.rs`, `concrete.rs`: yes. Lost wrongly:
  allocation test, provider bench, 18 adapter scenarios and 2 of 4 adapter tests. bdb7371617 records rust's conformance as
  open (the walk's tree holds `Comment` and `Ident` as nodes where the fixtures say tokens); whether it passes now: not
  checked.
- **go** 28,696 -> 19,016; 69 -> 27. Old reader of 20 relations: yes. Kept its provider bench (re-pointed). Lost wrongly:
  allocation test; the walk's 2,344-line `domain/walked` has no unit test (its relations are held by conformance only).
- **html** 9,201 -> 7,038; 26 -> 12. **css** 8,021 -> 5,095; 21 -> 12. **markdown** 9,266 -> 6,200; 25 -> 12. **json**
  8,497 -> 5,377; 21 -> 11. **toml** 10,587 -> 5,324; 26 -> 7. Old reader (6 to 8 relations each): yes. Lost wrongly in
  each: allocation test, provider bench; toml also 4 of 5 adapter tests.

## 5. The drafted public interface
The listing is `languages/api.txt` beside this sheet. **Product surface: 15 items** (main 15, tip 19), **test support:
113 items** behind the `fixtures` feature (main 111, tip 115; 60 of them the per-crate case harness `cases`, unchanged;
python's walk and grown fixtures 20). Counted by `pub` lines, enum variants not counted. Nothing in it is agreed.
By tag: product 9 `[changed]` (`linked`), 1 `[changed]` (`linked_with_settings`), 5 `[main]` (python's settings).

**The claim it starts from.** Appendix A 3.21: `pub fn linked() -> LanguageConnection` (today `-> ryo::languages::Language`);
`walk()` on python, typescript and rust "stays or goes on the owner's word". Checked: true, and it is not all that changes
in the nine, because the outbound/language draft removes `ParseUseCase` and moves the author surface out of the SDK.

**5a. What each language exports** (all nine the same, decision 1):
- `pub fn linked() -> ryo_language::LanguageConnection`, made by `ryo_language::link!(name, walk: .., project: ..)`
  (outbound/language api.txt, section 2). The `parse:` argument goes; `link!` wraps the walk once in `NumberedWalk`.
- python keeps `linked_with_settings(PythonParserSettings)` and `settings::{PythonTargetVersion, PythonParserSettings}`:
  the Ruff benchmark sets the target version through them (section 8). Its other answers are unchanged.
  [changed: REVIEW 29 Nov: D2: `settings.rs` held both types and their impls beside `settings/constants.rs`, a module file holding code;
  the enum is now `settings::types::PythonTargetVersion` (its `components` becomes `impl From<PythonTargetVersion> for TargetVersion`,
  PATTERN types.rs) and the value `settings::parser_settings::value::PythonParserSettings` (private field, `new`); the Ruff
  benchmark's five lines name the new paths (5r, Needs other crates)]
- `walk()`, `walk_with_settings()` leave the product surface (decision 2).

**5b. What each language implements** (the outbound/language listing, section 1): `ryo_language::WalkUseCase` with
`Fillers` (through `ryo_language::fills!`) on its `<Language>Walk<P>`, and `ryo_language::ProjectUseCase` on its
`ProjectContract`. Its `ParseContract` (`inbound/contracts/parse/contract.rs`, 94 to 142 lines) is removed: its methods
are the walk's (`recognizes(path, explicit)`, `skips`, `capabilities`, `configuration_identity`, `unknown_reasons`,
`KIND_COUNT`, `vocabulary()`, `uses_project`). Python's `uses_project` moves to its walk as `true` (perf row 4 depends on
it). Python's fills now under `inbound/contracts/parse/readers/` move to `inbound/contracts/walk/` unchanged.
[ADV] The language listing gives `WalkUseCase` no default bodies, so each language writes what it inherits today:
`named_declarations` (all nine, `&[]`), `uses_project` (eight `false`, python `true`) and `source_words` (go, html, css,
json, markdown, toml `SourceWords::Undeclared`, where they inherit `None` today; python, rust, typescript keep theirs as
`SourceWords::Declared`; OWNER 28 Nov no Option, reconcile, the language listing's `source_words -> SourceWords`). The two copies drift in more than `uses_project`:
css, json, markdown and toml's walks read a path named explicitly where their `ParseContract` declines it, and python's
and rust's `capabilities` lists differ. The engine reads the parse copy only for a non-explicit path and never its
`capabilities`, and the conformance kit walks with `explicit: true`, so the walk's answers are the ones kept:
```
    fn recognizes(&self, path: languages::SourcePath<'_>, _explicit: bool) -> languages::Recognition {  @2a207464c:crates/ryo/languages/css/src/inbound/contracts/walk/contract.rs:66
    fn recognizes_explicit(&self, _: &ParseRequest<'_>) -> Recognition {  @2a207464c:crates/ryo/languages/css/src/inbound/contracts/parse/contract.rs:35
    let request = WalkRequest { path: SourcePath(path), file: FileId(0), source: ByteSlice(&bytes), explicit: true };  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/fixtures/walked.rs:91
```

**5c. What changes inside, in all nine at once** ("a single contract, never two"): `ryo::languages::X` -> `ryo_language::X`
(1,456 sites), `ryo::{fills, reads, link}!` -> `ryo_language::{fills, reads, link}!`; the walk writes the tree (`ryo_tree::FileTree`)
through `ryo_tree::TreeWrite` where it writes `NodeTableBuilder` today (each language's 1 to 2 crate-internal writer traits
keep their shape, their sink changes); a filler's rows go to `&mut impl Rows<Row>` instead of `&mut dyn Rows<Row>`;
`FileWords` becomes the run's `Dictionary` layer (the symbols sheet's decision 3, Made 28 Nov).
The 47 crate-internal traits stay crate-internal (the ledger's fate: carried).
- [ADV] **Not generated: 45 hand-written lines change.** Each language implements `Fillers` by hand, through local
  `written!`/`keyed!`/`absent!` macros in `walk/fillers.rs` (19 lines over the nine; OWNER 28 Nov no Option, reconcile:
  each `Fillers::absent -> Option<AbsenceCause>` becomes `coverage -> Coverage`, the explicit manifest and filesystem list
  answering `Elsewhere`, the `each_absent!` arms `Answers` or `Absent(cause)`), and python has 26 helpers that take
  `&mut dyn Rows<..>` (`domain/binding_facts` 8, `keyed_rows` 6, `lexical_facts` 6, four relation items, two
  `parse/readers`). A trait method declared with `&mut impl Rows<Row>` cannot be implemented with `&mut dyn`, so the
  macros must change; the 26 helpers would still compile (a generic `&mut R` coerces to `&mut dyn`) and keep a `dyn` call
  per row in python's binding and name fills (rows 31, 44). All 45 become generic (`rows: &mut impl Rows<..>`) in the
  same landing:
  ```
                  rows: &mut dyn Rows<<languages::$relation as CatalogRelation>::Row>,  @2a207464c:crates/ryo/languages/go/src/inbound/contracts/walk/fillers.rs:24
      rows: &mut dyn Rows<Row>,  @2a207464c:crates/ryo/languages/python/src/domain/binding_facts/service.rs:68
  ```
- [ADV] **The tree calls: 14 have no line on any sheet.** Of the 32 `node_table::` functions the nine call, these are on
  neither `FileTree`/`FileTreeWriter` (store) nor `TreeRead`/`TreeWrite` (table): `syntax_error_count` (10 calls: the
  `completeness` answer in seven `fillers.rs`), `property_of` (8), `ordinal_of` (7), `set_syntax_acceptance` (6),
  `is_token` (4), `decoded_of` (4), `diagnose_with_metadata`, `embed`, `decoded_token` (2 each), `own_end`,
  `node_property_fmt`, `kinds_present`, `enter_unlocated_node`, `classify_written_fields`. Python's walker (row 33) needs
  three of them; until the store lists them as inherent, concrete calls, no walker can be ported without inventing:
  ```
      node_table::set_syntax_acceptance(  @2a207464c:crates/ryo/languages/python/src/outbound/syntax/adapters/ruff_python_parser/walk.rs:114
      let root = node_table::embed(  @2a207464c:crates/ryo/languages/python/src/outbound/syntax/adapters/ruff_python_parser/embedded.rs:121
          let whole = if node_table::syntax_error_count(file.syntax.table).0 == 0 {  @2a207464c:crates/ryo/languages/css/src/inbound/contracts/walk/fillers.rs:171
  ```
- [ADV] **The per-file view must stay `Send`.** The language listing keeps `type File<'f>: Send`; every language's view
  holds the tree by reference, so `FileTree` must be `Sync`. The store listing declares `FileTree` not `Send` and says
  nothing of `Sync`; the tip's `NodeTable` has no `Rc` or `Cell` and is both (Needs other sheets):
  ```
      type File<'f>: Send  @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:159
      pub(crate) table: &'f NodeTable,  @2a207464c:crates/ryo/languages/python/src/domain/node/types.rs:51
  ```
- [ADV] **Fixed names and texts.** `facts::fixed(words, handle)` (python `model/names`) becomes
  `ryo_language::fixed(fixed, handle)` with the `&FixedIds` the request lends (`WalkRequest.fixed`), which python's
  `PythonFile` keeps. `facts::text` becomes `Lookup::text`, which answers bytes: typescript's
  `Interner::text_of`/`push_name` and python's `name_word` and `keyed_rows` compare and build names as bytes; a `from_utf8`
  per name would be a per-cell cost today's code does not pay:
  ```
          Some(languages::facts::text(self.words, languages::CellWord(u64::from(symbol.0))))  @2a207464c:crates/ryo/languages/typescript/src/domain/syntax/reading.rs:107
          && facts::text(words, CellWord(u64::from(found.0))) == text  @2a207464c:crates/ryo/languages/python/src/domain/model/names/service.rs:183
  ```

**5d. Test support** (behind `fixtures`, same in all nine, decision 2): `cases` as today; `fixtures::expected() ->
ryo_language::contract::Fixtures` (the kit moves from the SDK's `languages::contract` to the language crate, outbound/language
5c); `fixtures::walk() -> impl ryo_language::WalkUseCase` in every language, which replaces the three public `walk()` and the
`fixtures::contracts::parse() -> impl languages::Parse` of go, rust and python. Python's walk fixtures keep their names; the
four that take `&NodeTable` take the tree (`ryo_tree::FileTree`).
[ADV] A walk now needs the language's fixed ids (`WalkRequest.fixed: &FixedIds`), and a `Dictionary` is made only by
`FrozenDictionary::layer`: `walk_words` answers `(Dictionary, FixedIds)`, reserving the language's checked fixed names in
a fresh layer as `base_words` does today; `walked` and `walked_structured` take `&FixedIds`; `walked_rows` asks with
`Demand::Columns` of every catalog column (there is no `Whole`) into its own collecting `TableFill` [changed: VERIFY 29 Nov: into ryo_table's fixture `CountingStore` writer (`Tables::write`, its `TableFill`), read back through `TableRead::cell` and decoded into `Seen`; no-cell-copies has no fixture exemption (owner: "No, no exception")] [changed: KIT-CELLS 30 Nov: owner "no exceptcion": into the kit's `contract::Collect` (`Collect::fill(relation)`, its `CountingStore` writer lent as `&mut dyn TableFill`), read back through `Collect::read` (`TableRead::cell`) and decoded into `Seen`; was "ryo_table's fixture `CountingStore` writer (`Tables::write`)", which a language cannot name: it depends on `ryo_language` alone]. They need three
re-exports and the tree's `ordinal_of`, `own_end`, `kinds_present` (Needs other sheets):
```
pub fn walk_words<W: Walk>(_walk: &W) -> Result<languages::FileWords, languages::FixedNamesError> {  @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:354
            explicit: false,  @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:414
```

[OWNER 28 Nov no Option] ("optional is moronic"). Two `Option`s in the listing are taken apart. (1) Python's
`configuration::select` answered `Option<ConfiguredFixture>`, `None` when a fixture declares no target version, and the kit then
kept the linked language. That case is the language's default settings (`PythonTargetVersion::Latest` is `#[default]`, and
`linked()` is `linked_with_settings(PythonParserSettings::default())`), so `select` now always answers a `ConfiguredFixture`,
built with the default settings when nothing is declared. The kit's callback answers a language for every text fixture
(applied 28 Nov on the language listing: `contract::conformance_with`, with `FixtureText` and `FixtureRefusal`, its
callback answering `Result<ConfiguredFixture, FixtureRefusal>`). (2) `walked_structured` took `Option<&[KindSet]>`, `None` meaning the plain writer; that
case is `walked`, so `walked_structured` takes `&[KindSet]` and always writes `FileTree::structured_writer`, and `walked`
writes `FileTree::writer`:
```
pub fn select(text: &str) -> Result<Option<ConfiguredFixture>, String> {  @2a207464c:crates/ryo/languages/python/src/fixtures/configuration.rs:60
    walked_structured(walk, path, bytes, needs, table, scratch, None, visit)  @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:385
```

**5e. What stops being public:** `walk`, `walk_with_settings` (python), `walk` (typescript, rust) from the crate root;
`fixtures::contracts::parse` (go, rust, python). Nothing else of main's surface goes.

**How it is built.** An edge calls `ryo_<language>::linked()` and collects the nine into the list the lint crate takes
([ADV] `LintParts.languages: ryo_language::Languages`, inbound/lint api.txt; the SDK re-exports it as
`ryo::linter::Languages`, edges/sdk api.txt). No other constructor.

### 5s. System review (SYS 28 Nov)
- A1 settled: all 14 calls are listed. `syntax_error_count`, `property_of`, `is_token`, `decoded_of`, `own_end`,
  `kinds_present`, `diagnostics` (read) and `diagnose_with_metadata`, `set_syntax_acceptance`, `embed`,
  `decoded_token`, `node_property_fmt`, `enter_unlocated_node` (write) are on `TreeRead`/`TreeWrite` (`domain/tree`, Made 28 Nov)
  and inherent on `FileTree`/`FileTreeWriter`; `ordinal_of`, `classify_written_fields` and `kind_codes` are inherent
  only. Row 33's walker (python walk.rs:32, :53, :114, embedded.rs:121) is writable.
- A2 settled: `domain/tree` declares `FileTree: Send + Sync`, so `Fillers::File<'f>: Send` holds for a view holding
  `&FileTree`.
- The tree lines are unconditional (Made 28 Nov: the tree and its words are `domain/tree`'s).
- Row 56 carrier (perf-gains review): rule text over catalog relations every language already fills
  (`token_link`, `annotation_evaluation`); this sheet keeps those fills' columns unchanged, `domain/relations` keeps
  the relations; nothing here forces a whole-file form.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach the nine crates (one `crate-<lang>` and the ryo `language` spec per crate,
`provider-imports`, `idiomatic-rust`; the new lines are in tm-entries.md): rows V89-V92 FIXED in tm-entries.md and here.

- **One dependency** (V89): every fixture line names its words through `ryo_language::` (the language crate's re-exports of
  `Relation`, `Column`, `CellKind`, `Count`, `Dictionary`, `FileTree`, `KindSet`, ..), so a language names no other Ryo crate; the
  allowlist entry and a new version of `language-depends-on-ryo-only` name `idiomatic-sh-ryo-language` (tm-entries.md).
- **The contracts by their full paths**: `ryo_language::inbound::use_cases::walk::interface::WalkUseCase` and
  `...::project::interface::ProjectUseCase` (the language crate's root no longer re-exports them).
- **No bare primitive in a fixture** (owner: no exemption): `select(FixtureText) -> Result<ConfiguredFixture, FixtureRefusal>`;
  `grown_source -> GrownSource`; `declared_keys -> Vec<DeclaredKey>`; `walk_words -> Result<WalkWords, _>`; `walked`/`walked_structured`
  take `SourcePath` and `ByteSlice`; `walked_own_count -> Count`; `walked_rows -> WalkedRows`; rust's `cases::Matched { Matches, Misses }`.
- **Identifier tests** (language V71): python, rust and typescript implement `ryo_language::IdentifierTest` on a unit type in their walk
  adapter, over the same library calls as today; the other six declare no source words.

**Files (TM 28 Nov), per language crate (`crates/languages/<lang>`; the new `language`/`contract` spec versions place them):**
- `src/lib.rs`: `pub fn linked()` (and python's `linked_with_settings`, `settings`), `#[cfg(feature = "fixtures")] pub mod fixtures;`, `pub mod cases;`.
- `src/inbound/use_cases.rs` (`mod project; mod walk;`), `src/inbound/use_cases/walk.rs`, `walk/use_case.rs`: the language's `WalkUseCase` impl (with the `IdentifierTest` unit type);
  `walk/service.rs`: its `Fillers` impl (the tip's fillers file); `walk/readers/<concept>/composition.rs`: a reader (python's six, its `model` and the `source_location` of python, typescript and rust), each beside its module file `walk/readers/<concept>.rs`;
  `walk/fixtures/contract.rs` runs `ryo_language`'s walk contract; `src/inbound/use_cases/project.rs`, `project/use_case.rs` (python also `project/service.rs`, R2) for the four languages with manifests.
- `src/domain/<concept>/service.rs` (and `types.rs`, `constants.rs`, `<concept>/<part>/service.rs`): the language's own concepts, each beside its module file `src/domain/<concept>.rs`; go's `domain/walked/<part>/service.rs` (14), typescript's `domain/syntax/reading/service.rs` and `domain/fields/numbered/{service.rs, holding/service.rs, placing/service.rs}`, rust's `domain/file_view/fills_rows/service.rs`; python's `domain/indent_region/{constants.rs, service.rs, service_test.rs}` and rust's `domain/mention/{constants.rs, service.rs, service_test.rs}` (5L).
- `src/domain/relations/collections/<relation>/item.rs`, `src/domain/manifests/collections/<manifest>/item.rs`: the `FillItem`/`ManifestItem` items.
- `src/outbound/syntax/adapters/<parser>/adapter.rs` (+ `factory.rs`): the parser library behind the walk (`client-at-adapter`); `adapters/<parser>/writer.rs` and `writer/service.rs`: the traversal that writes the tree (the language spec's adapter writer; css and toml keep `writer/{interface,service}.rs` and their driving `walk/service.rs`); python's other adapter parts `adapters/ruff_python_parser/<part>/service.rs` (`annotation`, `declaration`, `embedded`, `future`, `lexical`, `options`, `scopes`, `walk`), rust's `adapters/ra_ap_syntax/arguments/service.rs` (R2).
- `src/settings.rs` (python: `mod constants; pub mod parser_settings; pub mod types;`), `src/settings/types.rs`, `src/settings/parser_settings.rs`, `src/settings/parser_settings/value.rs`.
- `src/fixtures.rs`, `src/fixtures/*.rs` (feature `fixtures`): the test support above; `src/cases.rs`: the case-table harness.
- Every `<dir>.rs` beside its directory holds only `mod` lines, given on its moves.tsv row.  [changed: REVIEW 29 Nov: D2: the list named only the use cases, items and adapters; the walk's fillers, readers, adapter traversals, go's walked parts and python's settings were concept-named files (40 by checks/check-files.py, 25 more under directory globs)]

### 5v. Callers of the author library's named answers (OPTION 28 Nov, bead ryo-fmx3.1.13.23.4.114)
The language's author library answers named enums where the tip answered `Option` (outbound/language sheet 5v). The
languages' call sites at the tip, by `git grep` at 2a207464c, change at the build as follows:
- python `inbound/contracts/project/contract.rs` (2 calls of `languages::search_roots(&request.search_scope)`): match
  `ProjectSearchScope::Undeclared` / `Declared(roots)` directly (`search_roots` goes).
- python `domain/shape_facts/service.rs` (4) and `domain/key_facts/service.rs` (1) `push_key_word`: the answer is
  `KeyWordPush`; python ignores it today (`let _room`), which stays a `let _ =` of a named value. typescript
  `domain/shapes/service.rs` tests `.is_none()`: now `== KeyWordPush::IndexPartial`.
- typescript `domain/syntax/reading.rs` (`decoded_at`, `property_at`, `text_of`), rust `domain/shapes/service.rs`,
  `numeric_literals/service.rs`, `fact_extraction/service.rs`, `relations/.../string_literal/item.rs` (`decoded_at`,
  `property_at`): match `DecodedText::{Text, Unrecorded, NotUtf8}`; the `?` early returns become a match that
  returns the same refusal for both non-text cases.
- rust `domain/syntax/service.rs` (`first_token_text`): `FirstToken::{Text, NoToken}`; rust `domain/shapes/service.rs`
  (`prepare_shapes`, `child_class`) and `relations/.../expression_shape/item.rs` (`shape_class_at`): `PreparedShapes`,
  `ShapeClass`.
- `text_of` in rust (`imports/service.rs`, `file_view/service.rs`), python and typescript fixtures (`fixtures/projects.rs`,
  `file_rows_test.rs`): `SymbolText::{Text, NoBytes, NotUtf8}`.
No listing line of the nine changes for this (their listings name none of these calls).

**Kit call sites (PICKS 29 Nov, pick 11; owner: "sure whatever those look fine"; then "more types should make you move faster"; language 12.11).** Every primitive and `Option` of the test kit
`ryo_language::contract` is named (outbound/language api.txt), so the nine languages' fixtures and contract tests write
(no test-only exception; a builder applies these rewrites mechanically in each moved fixture file, nothing else changes):
- `node(3)` -> `node(NodePlace(3))`; `want_node(3)` -> `want_node(NodePlace(3))`.
- `name("x")` -> `name(ExpectedName("x"))`; `unknown("r")` -> `unknown(ExpectedReason("r"))`; `want_name`/`want_unknown` likewise.
- `file("p")` -> `file(ExpectedPath("p"))`; `want_file` likewise.
- `span((a, b), (c, d))` -> `span(ExpectedSpan { from: ExpectedPoint { line: Line(a), column: LineColumn(b) }, to: ExpectedPoint { line: Line(c), column: LineColumn(d) } })`; `want_span` likewise.
- `number(n)` -> `number(Integer(n))`; `want_number(n)` -> `want_number(Integer(n))`; `want_flag(b)` -> `want_flag(ExpectedFlag(b))`.
- `Fixtures { shape: Some(s), .. }` -> `shape: FixtureShape::Walked(s)`, `None` -> `FixtureShape::Unwalked`; `oracle: Some(o)` -> `FixtureOracle::Checked(o)`, `None` -> `FixtureOracle::Unchecked`.
- `Shape::{Walk, Standard, Reference}` -> `ExpectedShape::{..}`; a `LibraryWalk` or `Oracle` function takes `WalkSource<'_>` (was `&str`) and an oracle answers `Vec<OracleFinding>` (was `Vec<String>`).
- `Cell` -> `ExpectedCell` (its `Name`/`Unknown`/`File` hold `CellText`, `Node` a `Position`, `Flag` an `ExpectedFlag`); `Count` -> `ExpectedNumber`; `Point` -> `ExpectedPoint`; `Stretch` -> `ExpectedStretch` (`located: Locating`); `FileName` -> `ExpectedFileName`; `Text` -> `ExpectedText`.
- `Expected { relation, rows }` holds `ExpectedFolder` and `Vec<ExpectedCells>`; `ManifestExpected::of(ManifestCase("c"))`; `Unfilled` holds `ExpectedFolder`, `ExpectedColumnName`, `Unshown::Word(ExpectedWord(..))`.
- `written(out, symbols, (files, text), (shown, relation), unknowns)` -> `written(out, symbols, WrittenFiles { files, text }, WrittenRelation { shown, relation }, unknowns)`; `point_of(text, offset)` takes `ByteSlice` and `Offset`.
- `languages::contract::Collect::default()` is `ryo_language::contract::Collect::default()`; a test reads its rows through `out.read(relation)` (`TableRead::cell`/`column`, `rows`, re-exported by `ryo_language`), never `out.words` (python `file_rows_test.rs:103`). [changed: KIT-CELLS 30 Nov: owner "no exceptcion": was "`Collect.words` holds `CollectedWord`; `Collect::rows()` answers `CollectedRow`; `Collect::count` answers `Count`."; the kit holds no cells, its rows sit in ryo_table's fixture `CountingStore` (outbound/language api.txt)]

### 5w. Enum variants listed (ENUMS 28 Nov, bead .114)
Each language's `cases::Word` (`Succeeds`, `Refuses`, `Fails`, `Rejects`) and, in go, markdown, python, rust and toml,
`cases::Selection` (`Matches`, `Differs`) list main's variants. python's `fixtures::walking::Seen` lists the tip's nine,
with named payloads where the tip had bare ones: `Other(NodeId)` (was `u64`), `Text(SeenText)` (new `SeenText(pub
String)`), `Unknown(UnknownReason)` (was `u8`), `Span(ByteSpan)` (was `(Offset, Offset)`), `Number(Integer)` (was `i64`),
`Flag(Flag)` (was `bool`), all through `ryo_language`'s re-exports.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 208 before, 48 after (0 USE CASES, 0 PORTS, 48 FACTORIES). 165 lines are listed private, each with its reason. FACTORIES only: each language's `linked()` (python's `linked_with_settings` and its settings), and the test fixtures that implement the language contract, behind `fixtures` (`fixtures::walk`, `expected`, python's `walk_with_settings` and `fixtures::contracts::*`), as the owner asked (28 Nov: fixtures that implement a use case or port stay public). Each language implements the walk and project use cases privately. Private: each crate's own case harness (`cases`), python's `grown`, `walking` and `configuration::select` helpers (its own tests reach them in the crate).

### 5L. Leaks (LEAK 29 Nov, bead ryo-fmx3.1.13.23.4.134; leaks.md)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).
- languages/python owns `indent-region` and languages/rust owns `mention` (languages/moves.tsv, the six LEAK rows; their item
  tests in tests.tsv): each relation is filled by that language alone, so the language declares it through
  `WalkUseCase::named_declarations()` and fills it through `Fillers::named`, and the engine's catalog keeps 78 shared relations.
  Ruff's `fragments/noqa-ranges.ryoql` and the two Tastemaker rules over macros read them by name as before; their parity
  cells and cost are held at the gate (gate-outcome.md).
- [changed: REVIEW 29 Nov: I4, D2: the move made whole] Each relation is a concept of its language: python `src/domain/indent_region/`
  (`constants.rs`: `INDENT_REGION: ryo_language::FileRelation`, its name and seven `FileColumn`s from the catalog item's `columns` block
  in order; `service.rs`: `fill(file, words, sink: &mut dyn TableFill) -> FileRows`, the tip's `fills!` body writing each column through
  `take`/`column`, `Partial(ToolMessage)` where it wrote `rows.partial`; `service_test.rs`: the catalog item's cases restated on the fill
  over `tests/fixtures/relations/indent_region/`), rust `src/domain/mention/` the same (five columns; the `fills_rows!` arm's whole-file
  form). The work order had them at `src/domain/relations/<relation>/item.rs`, an item outside any collection with no module file, while
  the language's own `fills!` item stayed in `collections/relations/` over a catalog relation that no longer exists. Now: the walk use
  case answers `named_declarations` `&[INDENT_REGION]` / `&[MENTION]` (it said `&[]`); the walk's service (was fillers.rs) drops the
  catalog arm and writes `named` (that relation's fill, else `Err(WalkError::Unsupported)`); the other seven write `named` as the tip's
  default body, `Err(WalkError::Unsupported)`; `fixtures/relations.rs` drops the relation's conformance entry and its `expected.rs`
  becomes the service test's rows; `fixtures/walking.rs` drops `IndentRegion` from its list; the frozen tables re-key `IndentRegion`
  (83 lines in python's `rows.digests`, one in `metadata.tsv`) and `Mention` (32, one) to the declared names, counts and digests
  unchanged, which needs the kit's `routes_frozen` to digest named relations (5r).

### 5r. Review (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.161; review.md)
Needs other crates (for the reconcile pass; nothing here edits them):
1. **benchmarks** (moves 1080, 1083, 1086: the Ruff bench's `composition/commands.rs:87, :187, :295`, `measure.rs:295`, `targets.rs:9`):
   `ryo_python::settings::PythonParserSettings` becomes `ryo_python::settings::parser_settings::value::PythonParserSettings` and
   `ryo_python::settings::PythonTargetVersion` becomes `ryo_python::settings::types::PythonTargetVersion`; the benchmarks sheet line 341
   says so (G1).
2. **outbound/language** (the conformance kit): `contract::routes_frozen` digests each relation of the language's
   `named_declarations()` beside the catalog's, under its declared name (`indent-region`, `mention`), with the same count and digest
   it computes for a catalog relation's rows; without it the two languages' frozen tables cannot prove the LEAK move kept the rows.
3. **tm-entries.md** (languages section): the nine `crate-<lang>` entries the language spec stands beside (its description: "applied
   beside its `crate` and `nu-hex` entries"), which no line drafts (E2):
   `{ alias = "crate-{lang}", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-{lang}"], params = { package = "idiomatic-sh-ryo-{lang}", library = "ryo_{lang}", binary = "absent", distribution = "absent" } }`
   and the `nu-hex-{lang}` placement of `idiomatic.arch/nu-hex` 0.4.0 over the same include.
4. **dataflow.dot** (generated by checks/dataflow.py from the listings): the `PythonParserSettings::new()` node's tooltip becomes
   `ryo_python::settings::parser_settings::value::PythonParserSettings::new` on the next run; nothing to edit by hand.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| conformance (catalog against `expected.rs`: 53 / 35 / 26 / 23 / 12 / 12 / 11 / 11 / 10 fixtures) | `LG/*/tests/conformance.rs`, tip | carried; `ryo::languages::contract::conformance(` becomes `ryo_language::contract::conformance(` (`    ryo::languages::contract::conformance(`  `@2a207464c:crates/ryo/languages/go/tests/conformance.rs:4`) |
| frozen routes, numbered visit | `LG/*/tests/{routes,numbered}.rs`, tip | carried |
| per-module case tables that test kept code (rust's 59 scenarios, manifests, project contracts) | tip | carried as they are |
| python growth harness | `LG/python/src/inbound/contracts/walk/contract_test/growth_test.rs` | carried; **missing** for the other eight |
| allocation row, all nine | `LG/*/tests/allocation.rs` at main (`allocations_of_linked`) | **restored and restated**: a walk into the tree (`ryo_tree::FileTree`) allocates no more than the parser library alone (the spec at tip line 186 already demands it) |
| syntax adapter tests (python 10, rust 2 and 18 scenarios, toml 4, go 2, typescript 2) | B133 | **restated** against the walk's tree where the adapter code still exists; which of them carry over: not sorted |
| rust conformance on token kinds | bdb7371617 "Known open" | not checked |
| per-relation item tests of the old reader | B133 | not restored (their code is gone; conformance holds the relations) |
| [ADV] what the rows above call | the SDK's `languages::contract` kit, moving to `ryo_language::contract` | **no lines yet**: `routes_frozen(&linked, ManifestDir, name)` (all nine `tests/routes.rs`), `ManifestDir`, the restored `allocations_of_linked`, and about 60 names the nine's fixtures import (`Expected`, `expected_rows`, `file`, `span`, `node`, `name`, `number`, `Unfilled`, `Unshown`, `ManifestExpected`, `project`, `read_project`, `Walked`, `Collect`, `Oracle`, the `<Relation>ExpectedRow` family, `grown`, `GrowthReport`, `GrowthFault`) are absent from the language listing (Needs other sheets) |

## 7. Perf gains it carries
Every row of `perf-gains.tsv` naming `languages/*` or files under `LG/` (rows 3, 5, 24, 31, 33, 39, 44, 45), [ADV] and
rows 4 and 12, which run through every language's walk:
| Row | Gain (measured) | How it keeps working under the draft |
|---|---|---|
| 3 | general relations instead of python-only ones: a loss, fastapi +12%, dagster +16 to +27% (open) | the plan's `Demand` reaches python's fills (`FactSource::fill(.., &Demand, ..)` and `FillItem::fill(.., &Demand, ..)`, outbound/language 5d), so python can fill only the columns I001's rule reads; **this fix would land inside `languages/python` alone**. [ADV] The body tests the demand once per fill, never per row |
| 4 | the project environment only for a language that uses it (+25% CPU without) | [ADV] python's walk answers `uses_project` `true`; today the executor reads the parse copy's `true` (`check_session/linked.rs:38`) while the walk's default is `false`, so the move must carry the answer (5b) |
| 12 | fill on first use, per relation | [ADV] each `Fillers::<relation>` is called at most once per relation per file, by `FactSource::fill`; unchanged |
| 5 | the nine on the numbered column visit (Go 15.78 -> 14.40; hono 1.38 -> 1.29) | every language still implements the walk only, wrapped once by `link!` in `NumberedWalk`; one visit per file; removing `ParseContract` removes a wrapper, not the visit. [ADV] "no row-at-a-time writer" holds only once the 45 hand-written `&mut dyn Rows` lines are generic (5c) |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | each language's `Fillers::File` view (`file_view`) is built once per file and lent to every fill; unchanged. [ADV] The view holds `&FileTree`, so it is `Send` only if `FileTree` is `Sync` (5c, Needs other sheets) |
| 31 | binding rules and import sorting read provider facts (nine rules 1.82 -> 0.87 s) | python fills `BindingEvent`, `BindingRead`, `BindingResolution`, `BindingShadow`, `BindingUse` from `domain/binding_facts` (not the husk files the row names); unchanged. [ADV] Its eight helpers take `&mut dyn Rows` today; made generic, a `dyn` call per row leaves the hottest python fills |
| 33 | child ids placed by parent; fact and model columns deferred (first half 1.83 -> 0.70) | python's `walker.rs` (REVIEW 29 Nov, D2: now `adapters/ruff_python_parser/writer/service.rs`, the same text) writes the tree in one pass; it calls the store's writer instead of `NodeTableBuilder` (moved type, UNPROVEN until the spike); `model_fills.rs` still builds the model on first need. [ADV] **Not "same calls"**: the walk needs `set_syntax_acceptance`, `diagnose_with_metadata` and `embed`, which no sheet lists (5c); the gain survives only if the store adds them as inherent, concrete methods, never `dyn` |
| 39 | native reads as columns; texts to symbol ids through a word cache (Django 16.29 -> 13.93) | fills write whole columns; the word cache follows the symbols sheet (decision 3); no per-row crossing is added. [ADV] **At risk, unmeasured**: each text cell is interned into the worker's layer, a table that grows over the worker's files, where today it went into a small per-file table translated once per column. Done when Django's instruction count is at build 139's or better with the change |
| 44 | facts as columns; name resolution as a provider fact; one parse per file (Django 32.46 -> 28.08) | one walk per file; python's facts stay python's fills |
| 45 | 21 rules as per-candidate checks (19.93 -> 15.00) | rule text in `LG/python/benchmarks/linters/ruff/rules/`; untouched |

**Aim 3, by the history.** Under this draft these would have landed inside one language crate alone: row 45 (rule text in
the language's own benchmark folder), the fix row 3 still needs (fills read `Demand`), and the python halves of rows 31, 33
and 44. Still crossing, by their nature: row 5 (the contract's shape: all nine and `language`), row 24 (the engine's call
pattern), row 39 (the run's dictionary, `symbols`), row 33's tree half (`tree`, Made 28 Nov), and rows 31 and 44's new catalog relations
(`relations`: a new fact is a catalog change, which is the design).
[ADV] Also inside one language alone under this draft: making the per-node `&mut dyn Output` of the go, rust and
typescript syntax adapters generic (crate-internal traits), and the 45 `Rows` lines of 5c.

## 8. Benchmarks that cover it
| Benchmark | What it calls in a language today | Afterwards |
|---|---|---|
| Ruff (`LG/python/benchmarks/linters/ruff`, its own crate; [changed: REVIEW 29 Nov: D2: its four `ryo_python::settings::PythonParserSettings::new` calls and one `settings::PythonTargetVersion` import name `settings::parser_settings::value::` and `settings::types::` (5r)]) | `ryo_python::linked_with_settings(ryo_python::settings::PythonParserSettings::new(v))` and `settings::PythonTargetVersion` (`    let languages = ryo::linter::Languages(vec![ryo_python::linked_with_settings(`  `@2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/commands.rs:86`); plus `ryo_executor::request_input` and the `benchmark` crate | the same two python items, unchanged; `linked_with_settings` returns `ryo_language::LanguageConnection`; [ADV] the list around it is `ryo::linter::Languages`, the SDK's re-export of `ryo_language::Languages(pub Vec<LanguageConnection>)` (edges/sdk api.txt), so the line compiles unchanged |
| Clippy (`LG/rust/benchmarks/linters/clippy`) | `    let languages = ryo::linter::Languages(vec![ryo_rust::linked()]);`  `@2a207464c:crates/ryo/languages/rust/benchmarks/linters/clippy/composition/commands.rs:66` | `ryo_rust::linked()`, unchanged |
| Oxlint (`LG/typescript/benchmarks/linters/oxlint`) | `    let languages = ryo::linter::Languages(vec![ryo_typescript::linked()]);`  `@2a207464c:crates/ryo/languages/typescript/benchmarks/linters/oxlint/composition/commands.rs:66` | `ryo_typescript::linked()`, unchanged |
| lint images `vec`, `vec_ts`, `vec_rust` | `provider::linked()` | unchanged |
| Tastemaker benchmark project and `tm` | `ryo_<language>::linked()` | unchanged |
| go provider bench | `linked.parse_engine()` then the numbered visit | `linked.walk().open()` (`WalkEngine::open`); [ADV] the visit also takes a `FileTree`, and its request the language's `FixedIds` (from `WalkEngine::fixed_ids` over a `Dictionary` the bench makes from `FrozenDictionary`, a re-export the language listing lacks) |
| python `fillers` and `manifest_reading` (not built at the tip) | `ryo_python::walk()`, `NodeTable`, `FilledColumns`, `Wanted` | built again under a `[[bench]]`, through `fixtures::walk()`; `NodeTable` -> the tree (`ryo_tree::FileTree`), `FilledColumns` -> the kit (`ryo_language::contract::Collect::fill(relation)`, its `CountingStore` writer lent as `&mut dyn TableFill`), the rows read back through `Collect::read` (`TableRead::cell`, `column`), `Wanted` -> `Demand` (outbound/language 8) | [changed: VERIFY 29 Nov: no-cell-copies has no fixture or test exemption (owner: "No, no exception"): was a collecting `TableFill`, a fixture holding the filled columns' cells] [changed: KIT-CELLS 30 Nov: owner "no exceptcion": was "ryo_table's fixture `CountingStore` writer (`Tables::write`, its `TableFill`)": a language depends on `ryo_language` alone]
| the provider bench of the other eight (deleted) | (main: `linked().parse_engine()`) | restored as go's is, one per language through `linked().walk()` (decision 3) |
The rule packs and case suites of the three linter benchmarks live in the language folders and move with them unchanged.
The bars the nine answer for: parsing and walking (11 to 22% of CPU on the latest split, plan 10.4) and filling (13%);
no bar cell of their own.

G2 (RECHECK 29 Nov): the gate reads no stderr key or tracing event of these crates: at the tip no language crate writes
one (`git grep -l -E 'Instant::now|cpu_time|RYO_X_|thread_cpu|tracing::' 2a207464c -- crates/ryo/languages` outside tests
and benches prints nothing, profiling-beads/17-languages.md:121); the gate reads them through the lint images' cells only.

## 9. Checks
IMPORTS: language
[changed: PROFILING 29 Nov: IMPORTS unchanged (decision 8: a language imports only `language`); the kit reaches the nine through `ryo_language`'s re-export `ryo_language::Instruments` (`linked<I: ryo_language::Instruments>(I)`)]
CROSSED: per file
- **Imports.** Today the SDK in all nine (tip line 22), and python `relations` optionally against that rule. Drafted: the
  language contract only (owner: "a language crate imports the language contract, not the SDK", engine/STATE.md:11655;
  Appendix A 2: languages import `outbound/language`, "and through it the catalog's words"). `ryo_language` re-exports
  the names a language writes (the catalog's relations, columns, rows and `each_relation!`; `Count`, `KindBits`,
  `CellWord` and the table's traits; the run's `Dictionary`; `Demand` and the render types; `ryo_tree::FileTree`,
  `FileTreeWriter`, `KindSet` and the tree's traits and words): 37 `pub use` lines in the language listing's section 4b, as the SDK does today with
  195. This listing writes each name by its defining crate (so `check-types.py` can check it); in the code each is
  written `ryo_language::<Name>`. That is what makes `IMPORTS: language` true (review B10 found the listing naming
  `ryo_store`, `ryo_relations`, `ryo_symbols`, `ryo_table` against a line that says `language`). The rule at tip line 22 gets a new version naming `idiomatic-sh-ryo-language`;
  `provider-imports` (185) a new version allowing `ryo_language::*`. [ADV] It holds only if python's unused
  `ryo_relations` dependency goes (section 3) and the language listing also re-exports `ryo_symbols::FrozenDictionary`,
  `ryo_operators::ColumnSet` and `ryo_table::ColumnNumber`, which python's walk fixtures and the restored benches name
  (5d; Needs other sheets).
- **No layout word in a signature.** The product surface names only `LanguageConnection` and python's settings. Python's
  walk fixtures name the tree as `domain/tree`'s opaque type.
- **How often crossed.** Per request: `linked()` once per edge start; the walk's metadata once at load. Per worker: `open`.
  Per file: the numbered visit, one `dyn` call. Per relation within a file: one `fill`. [ADV] Per column: one
  `TableFill::column` (`dyn`). Per node and per text cell: concrete tree and dictionary calls, inlined, never `dyn`. Per
  row: nothing crosses into the language contract once the 45 hand-written `&mut dyn Rows` lines are generic (5c); until
  then a `dyn` call per row stays inside each language.
- **Tastemaker** (new versions, never edits): 22 and 185 as above; 59 `collection-members` names `FillItem` for relations
  and `ManifestItem` for manifests instead of `ReadItem`; 186 the language spec's "two use cases" holds again (walk and
  project), and its allocation clause is met by the restored tests; the "unwritten scaffolds" list at 184 (seven of the
  nine left out of the language placements) is a separate question, not changed here.

## 10. Decisions for the owner
**1. All nine move in one landing: `linked() -> ryo_language::LanguageConnection`, two contracts implemented, `ParseContract` gone.**
Example: go builds its walk inside `ParseContract` (`contract.rs:20`) and again for `link!` (`lib.rs:40`); python answers
`uses_project` `true` in one copy and `false` in the other. Why: "a single contract, never two"; the copies drift. What we
get: each language implements `Walk` and `Project` and links in one call; 1,456 mechanical path changes, no change to what
any language fills. **My pick:** yes, all nine in the same landing as outbound/language.
   Accepted 29 Nov (owner: accept all picks for now): all nine languages move onto the one contract, `ParseContract` dropped, in the same landing as the language contract.

**2. `walk()` leaves the product surface; every language gets `fixtures::walk()`.**
Example: `ryo_python::walk()` has one caller, a bench no target builds; typescript's and rust's have only doctests; six
languages have none. Why: one shape of a linked language; a second constructor is a second way in. What we get: the product
surface is `linked()` (and python's settings) in all nine; the growth harness and the per-relation fill bench can run for
all nine through the same test-support call, with the walk's type fixed at compile time. **My pick:** yes.
   Accepted 29 Nov (owner: accept all picks for now): `walk()` leaves the product surface; every language gets `fixtures::walk()`.

**3. Restore what held the contract: the allocation test and the provider bench in all nine.**
Example: the eight commits that removed the old readers also removed `tests/allocation.rs` and `benchmarks/provider`, while
go's bench was re-pointed at the walk in the same series; python's `fillers` bench is in the tree but built by nothing.
Why: "what we dont want to lose are the perf gains and the benchmarks we wrote"; the language spec still requires the
allocation test. What we get: per-language read cost and allocation held again on the walk. **My pick:** yes, restated on
the walk, as go's bench is; plus the python `fillers`/`manifest_reading` and typescript `embedded`/`manifest_reading`
workloads under the restored `[[bench]]`.
   Accepted 29 Nov (owner: accept all picks for now): the allocation test and the per-language read bench come back in all nine, re-pointed at the walk, plus python's and typescript's extra workloads.

**4. One dependency: `ryo_language` re-exports the words a language writes.**
Example: a filler names `languages::Annotates`, `CatalogRelation`, `Count`, `FileWords`, `NodeTableBuilder` today, all
through the SDK. Options: (a) the language crates depend on `language` only and it re-exports the catalog, table, symbols,
operators and tree names its signatures use; (b) each language depends on `language`, `relations`, `table`, `tree`,
`symbols` and `operators` directly. Why: (a) is the owner's words and Appendix A; (b) makes five more edges to hold. **My
pick:** (a). **Taken in this revision:** the outbound/language listing has the re-export section (its 4b and its decision 8).
   Accepted 29 Nov (owner: accept all picks for now): `ryo_language` re-exports the words a language writes.

**5. The 96 comment-only files go with the move** [changed: CONSIST 28 Nov: was 30; see section 4].
Example: `domain/binding_resolution/service.rs` (8 lines, a doc comment), named by perf rows 31 and 44 as where a gain lives.
Why: they hold no code and mislead (the rule against hollow artifacts); they are not contracts. What we get: the moves of
the work order do not carry empty files. **My pick:** yes, listed `left-behind` in `moves.tsv` with this reason.
   Accepted 29 Nov (owner: accept all picks for now): the 96 comment-only files are deleted during the move.

## 11. Not checked
- Whether `conformance`, `routes`, `numbered` pass at the tip in each language (no Cargo); rust's open conformance item.
- Which of B133's syntax adapter tests still have a subject (the adapters were rewritten to write the walk's tree). FACT 29 Nov: tests-coverage.tsv: 31 tests (149 case rows) in 15 adapter and fake files at f0219b3b3, every one restated in tests.tsv onto the walk's tree. [changed: FACT 29 Nov: was "not settled"]
- The per-language `walk`-path test counts are by a path grep and approximate.
- "every relation read at B133 is filled at the tip" was checked by item directory names for eight languages and by the
  relation names in python's `fills!` (49); manifest relations were excluded by path. FACT 29 Nov: compared per language, build 133's relation items against the tip's (`domain/relations/collections/relations/*` at f0219b3b3 and 2a207464c): the only items 133 has and the tip lacks are `fixtures` (a test directory, all nine) and `syntax_child`/`syntax_tree` (rust, go, html, css, json, markdown, toml), which the tip reads in place from the tree and never fills (`fact_form(SyntaxTree) == FactForm::NodeTable`, relations `catalog/service.rs:204`; perf row 39). Each remaining item is filled: its `item.rs` carries a `fills!` in go 19 of 19, html 8/8, css 6/6, json 7/7, markdown 8/8, toml 7/7, typescript 30/32; python's are listed in its walk's `fills!` (49 names) and rust fills through its `file_view/macros.rs`. [changed: FACT 29 Nov: was "checked by item directory names"]
- Whether the four manifest cases python lost (7dac50ba0e) test behaviour the walk's notes now give. FACT 29 Nov: yes: the python walk writes notes (`fn notes`, `NamedFile::noted`, `@2a207464c:crates/ryo/languages/python/src/inbound/contracts/walk/fillers.rs:274` to :283) and the tip's item tests read them (`notes_of`, `@2a207464c:crates/ryo/languages/python/src/fixtures/projects.rs:181`); the four (analyzed_source item_test, project_namespace_membership's no-search-scope row, source_dependency's each-import row, the project contract's examined-files row) exist at f4ae3bd802 and are restated on the walk's notes in tests.tsv (added). [changed: FACT 29 Nov: was "not checked"]
- Asymptote locks that may key on the deleted provider benches; the benchmarks sheet's question. FACT 29 Nov: no lock under `crates/ryo/.asymptote` names a css, json, markdown or toml benchmark at 2a207464c (`git grep -l 'benchmark = "..<language>'`: 0 each). [changed: FACT 29 Nov]
- Whether python's `settings` dir (43 lines) holds public items (only `settings.rs` was counted). FACT 29 Nov: the dir holds one file, `languages/python/src/settings/constants.rs`, beside `settings.rs` (`git ls-tree` at 2a207464c); its 10 items are all `pub(super) const` (parse configuration identities), so no public item. [changed: FACT 29 Nov]
- What `ryo_language` must re-export: enumerated on its listing (37 lines, the 80-relation family as one), from the
  names this listing and the nine languages' imports use; whether the nine name anything else of the SDK's 195
  re-exports was not checked line by line. FACT 29 Nov: checked: of the 324 distinct names the nine languages take through `ryo::languages` at 2a207464c (`git grep -o`), every one is on the language listing, under its 80-relation family line (`<Relation>`, `<Relation>Row`, `<Relation>Column`, api.txt:361), or on domain/tree (`DiagnosticCode`, `DiagnosticMetadata`, `DiagnosticPhase`, `TreeImpact`, tree api.txt:136-179), which a language may import directly (check-graph: languages may import domain). [changed: FACT 29 Nov: was "not checked line by line"]
- Closed in this revision: `KindSet` is defined on `domain/tree` with the tree it configures (Made 28 Nov); the conformance kit (`Fixtures`,
  `ConfiguredFixture`, `conformance`) has its lines on the language listing.
- Ledger (review.md section D, "named ... to confirm"): these crate-internal traits are this sheet's, not the sheets the
  ledger names, fate carried: the four syntax adapters' `Output` writers, markdown's `Tree`, python's `Shape`, rust's
  `Cell`, rust's `JobSchedulingPort` (the scheduler sheet's decision 5 leaves it in rust); rust's fixture `Run` and
  `CacheKey` are source text the rust language reads in its tests (section 2), fate "fixture". Needs ledger.tsv: the
  sheet column of those rows.
- Same-layer imports (review B10): this sheet's only edge is to `language`, which Appendix A 2 allows; the language
  imports no store (Made 28 Nov, its decision 7).
- The language spec's "unwritten scaffolds" exclusion (tip line 184): who is held by which placement was read from the
  comment, not from Tastemaker's own resolution. FACT 29 Nov: read: the comment is stale: none of the three placements below it has an `exclude` (tip lines 185-187: `provider-imports` and `language` include `languages/{lang}` for every directory), the workspace `rules-exclude` (line 9) and Cargo.toml name no language, and no `unwritten_languages` test exists (`git grep`, `git log -S` at 2a207464c); so every one of the nine is held by both placements. [changed: FACT 29 Nov: was "read from the comment"]
- No `tm check`; no compile of any draft line.
- [ADV] Whether python's and rust's two `capabilities` answers name the same set once the walk's derived list is added
  (not compared item by item; no engine code reads the parse copy's). Calls made through a glob import of `node_table`
  without the prefix: the 14 missing tree calls are a lower bound. FACT 29 Nov: compared through the frozen metadata, which records each walk's answer (`walk.capabilities()`, language `parse/fixtures/frozen.rs:116`): rust's walk answers exactly its parse list (`ExpressionShape`, `NumericLiteral`, `AttributePath`, `languages/rust/tests/frozen/metadata.tsv`); python's walk answers the parse copy's 25 plus 8 (`AnnotationEvaluation`, `BytesLiteral`, `FormatSpecification`, `EmbeddedExpression`, `NumericLiteral`, `TokenLink`, `AttributePath`, `ModuleIdentity`), a superset, and no engine code reads the parse copy (mechanisms.md M42: it goes with the second contract). No language imports `node_table::*`; the one brace import without the prefix, python's `fixtures/model_walk.rs:20`, names six writer calls (`builder`, `enter_node`, `finished`, `leave_node`, `node_property`, `set_syntax_acceptance`), all on domain/tree's listing; so the 14 are the count. [changed: FACT 29 Nov: was "not compared", "a lower bound"]

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- The listing's CALLS name `Connection`; call sites are `ConnectionService.syntax_error_rows(..)`, `.fixed(..)`, `CheckedNames::try_from(..)`; python's fixtures take the per-file `Dictionary`, no `FixedIds`; the header's dictionary line follows M13 (outbound/language's item 2, symbols' item 5). Relations now leaves behind `collections/relations/indent_region.rs` and `mention.rs`; this crate's own module files declare each relation with their `mod` lines (relations' item 4). tm-entries.md 9b: the nine `crate-<lang>` and `nu-hex-<lang>` entries.

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.17; locked spec profiling-beads/17-languages.md; PATTERN.md section 9)

Takes the kit: `ryo_css::linked`, `ryo_go::linked`, `ryo_html::linked`, `ryo_json::linked`, `ryo_markdown::linked`, `ryo_python::linked`, `ryo_rust::linked`, `ryo_toml::linked`, `ryo_typescript::linked` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
- none of its own type; each language enters `ryo_language::LanguagePoint` variants in its own walk and project reader: python `WalkSyntax`, `WalkModel`, `ProjectManifest`, `ProjectContext`; typescript `WalkRecognize`, `WalkSyntax`; rust `WalkSyntax`, `WalkTree`, `ProjectSpread`; go `WalkSyntax`, `WalkTree`; html, css, markdown, json, toml `WalkSyntax` (profiling-beads/17-languages.md:103-109) [changed: RECHECK 29 Nov: N50: was "none", while the landing-gate lines below gate these points]

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- all nine: each tree element written inside the syntax adapter: none: per-element
- all nine: one `Fillers::<relation>` row written: none: per-row
- all nine: recognising a path (`recognizes`): none: per-element
- python: one file's note decoded: none: per-element
- rust: one project job: none: per-element

Swappable parts injected through `new`: all nine: the parser library (syntax port); python: module context, manifest readers, notes codec; rust: the job scheduler.

Landing-gate lines (per-step points):
- python `language.walk.syntax`, `language.walk.model` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- typescript `language.walk.recognize`, `language.walk.syntax` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (no typescript there: also on hono, `vec_ts`). [changed: SIMPLER 29 Nov: owner "simplify it"]
- rust `language.walk.syntax`, `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (no rust there: also on ripgrep, `vec_rust`). [changed: SIMPLER 29 Nov: owner "simplify it"]
- go, html, css, markdown, json, toml `language.walk.syntax`, go `language.walk.tree` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (their own files run only in their provider benches: the bench at N and 4N no worse than build 139's). [changed: SIMPLER 29 Nov: owner "simplify it"]
