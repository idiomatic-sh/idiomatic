# languages (the nine language crates): one page

**What it does.** One crate per language (python, typescript, rust, go, html, css, markdown, json, toml). Each one
recognises its files, parses them with its parser library, writes the tree, fills the catalog's facts, and reads its manifests.

**Where that code is today.** `crates/ryo/languages/<language>`, nine crates: 165,495 lines with tests, 76,531 without
(python 26,582, rust 14,882, typescript 11,449, the other six 2,400 to 9,700 each). Each implements the language
contract three times over: the walk, the project reader, and a `ParseContract` (94 to 142 lines) that only wraps the
walk again and drifts from it. All nine depend on the whole SDK. 96 files hold only a comment.



**How it is measured.** Its services take the measuring kit through `new` (`ryo_css::linked`, `ryo_go::linked`, `ryo_html::linked`, `ryo_json::linked`, `ryo_markdown::linked`, `ryo_python::linked`, ..) and hand it to `link!` (every per-file, per-fill and per-project point is placed by `ryo_language`); inside its own walk and project reader each language enters the `ryo_language::LanguagePoint` variants only it can see (python `WalkSyntax`, `WalkModel`, `ProjectManifest`, `ProjectContext`; typescript `WalkRecognize`, `WalkSyntax`; rust `WalkSyntax`, `WalkTree`, `ProjectSpread`; go `WalkSyntax`, `WalkTree`; the other five `WalkSyntax`) [changed: RECHECK 29 Nov: J3: was "at 0 named points ()"]; never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (3). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API


Everything another crate can use, the same in all nine except where marked. Simplified from `api.txt`.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// none
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// Product surface: what an edge (command line, Tastemaker, a benchmark) links.
/// Once per run, at start-up: the language, ready to hand to the linter.
pub fn linked<I: Instruments>(instruments: I) -> LanguageConnection;   // RECHECK 29 Nov: J3: the kit (PROFILING 29 Nov); was `linked()`
// Python only: the Ruff benchmark picks the Python version it parses.
/// Once per run, at start-up, instead of `linked()`.
pub fn linked_with_settings<I: Instruments>(settings: PythonParserSettings, instruments: I) -> LanguageConnection;
pub mod settings {
    pub mod types { pub enum PythonTargetVersion { Py37, Py38, .., Py315, Latest } }
    pub mod parser_settings { pub mod value { pub struct PythonParserSettings { .. } } }  // new(PythonTargetVersion)
}
// Test support, behind the `fixtures` feature, the same in all nine.
pub mod fixtures {
    /// Once per conformance test: the hand-written rows the language must produce.
    pub fn expected() -> Fixtures;
    /// Once per test or bench: the language's walk on its own, its type fixed at build time.
    pub fn walk() -> impl WalkUseCase;   // the locked spec gives it the kit, `walk<I: Instruments>(I)`: pending with the probe (RECHECK 29 Nov)
}
// Python and rust: the manifest readers, behind `fixtures`.
pub fn fixtures::walk_with_settings<I: Instruments>(PythonParserSettings, I) -> impl ryo_language::WalkUseCase;
pub fn fixtures::contracts::pep621() -> impl ryo_language::ProjectUseCase;
pub fn fixtures::contracts::pip() -> impl ryo_language::ProjectUseCase;
pub fn fixtures::contracts::pipenv() -> impl ryo_language::ProjectUseCase;
pub fn fixtures::contracts::poetry() -> impl ryo_language::ProjectUseCase;
pub fn fixtures::contracts::uv() -> impl ryo_language::ProjectUseCase;
pub fn fixtures::contracts::project<I: Instruments>(instruments: I) -> impl ryo_language::ProjectUseCase;  // rust (RECHECK 29 Nov: J3: the kit, as api.txt)
```

REVIEW 29 Nov (review.md): python's settings live at `settings::types` and `settings::parser_settings::value` (files named by
their primitive); `target_version()` and the walk and growth helpers (`walk_words`, `walked_rows`, `walked_keys`, `grown_source`) are
private, as api.txt lists them; this page no longer shows them as public. 53 public lines in all (python 19, rust 6, seven 4 each).

Private now: 33 items leave the public surface, among them those this page showed: `Case`, `PythonParserSettings::target_version`, `cases`, `grown_source`, `run`, `select`, `walk_words`, `walked`, `walked_keys`, `walked_rows`, `walked_structured`. Each is listed with its reason under NO LONGER PUBLIC in api.txt.

**Where the nine differ**

| Language | Parser library | Reads manifests | Conformance fixtures | Extra public items |
|---|---|---|---|---|
| python | ruff_python_parser | yes (5 managers) | 53 | settings, `linked_with_settings`, walk and growth fixtures |
| typescript | oxc_parser | yes | 35 | none |
| rust | ra_ap_syntax | yes | 26 | `fixtures::contracts::project()` |
| go | tree-sitter-go | yes | 23 | none |
| html | swc_html_parser | no | 12 | none |
| markdown | pulldown-cmark | no | 12 | none |
| json | jsonc-parser | no | 11 | none |
| toml | toml_parser | no | 11 | none |
| css | cssparser | no | 10 | none |

## The contract: what it promises

1. **One way in.** A language is reached only through `linked()` (python also `linked_with_settings`), nothing else.
2. **One contract, implemented once.** Each language implements the walk and the project reader (the `language` crate's
   traits); `ParseContract` is gone, so no second copy can give a different answer.
3. **One dependency.** A language imports the `language` crate alone and never the SDK, the linter or the query engine.
4. **No per-row indirect call.** Rows and the tree are written through generic and concrete calls (45 lines change).
5. **What each language fills does not change.** The same facts and the same rows as build 139. The move is mechanical. Two
   relations only one language fills become that language's own (python's `indent-region`, rust's `mention`; leaks.md item 1):
   declared by the language and filled through its named relation, with the same rows.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | Each language may depend on exactly 1 internal crate (`language`); the SDK and python's unused `relations` dependency go. Any other import fails to build. | every build |
| The listing check | The built crates' generated public API must equal `api.txt` line for line. | every gate |
| Tastemaker rules | the nine `crate-<lang>` and `nu-hex-<lang>` entries (not yet drafted in tm-entries.md: review.md, needs); new versions of the internal-package allowlist (naming `language`), `provider-imports` (allowing `ryo_language::*`), `collection-members` (`FillItem`, `ManifestItem`), and the language spec ("two use cases", the allocation test). | pre-commit and CI |
| Contract tests in each crate | conformance against hand-written rows (53, 35, 26, 23, 12, 12, 11, 11, 10 fixtures); frozen routes and the numbered visit in all nine; the allocation test restored in all nine; python's growth harness; the case tables kept. | `cargo test` |
| The gate against build 139 | Same findings on every workload; no speed, memory or start-up figure worse. Django's instruction count must hold, since text now goes into the worker's dictionary. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Move all nine onto the one contract, dropping `ParseContract`? Go builds its walk twice today; python's two copies
   disagree on "uses the project". **Yes, all nine in the same landing as the language contract.**
   Accepted 29 Nov (owner: accept all picks for now): all nine languages move onto the one contract, `ParseContract` dropped, in the same landing as the language contract.
2. Take `walk()` off the product surface (python, typescript and rust have it; its only callers are doctests and a bench
   nothing builds) and give every language `fixtures::walk()`? **Yes**: one way to link a language.
   Accepted 29 Nov (owner: accept all picks for now): `walk()` leaves the product surface; every language gets `fixtures::walk()`.
3. Bring back what the old-reader removal deleted by mistake: the allocation test and the per-language read bench, in all nine.
   **Yes, re-pointed at the walk as go's already is**, plus python's and typescript's extra bench workloads.
   Accepted 29 Nov (owner: accept all picks for now): the allocation test and the per-language read bench come back in all nine, re-pointed at the walk, plus python's and typescript's extra workloads.
4. One dependency: **`ryo_language` re-exports the words a language writes**, so the nine import it alone.
   Accepted 29 Nov (owner: accept all picks for now): `ryo_language` re-exports the words a language writes.
5. Delete the 96 comment-only files during the move (two are wrongly named as the home of measured gains)? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): the 96 comment-only files are deleted during the move.

## Callers to update

Applied 28 Nov (OPTION, bead .114): at the build, the call sites of `decoded_at`, `property_at`, `first_token_text`, `push_key_word`, `child_class`, `prepare_shapes`, `shape_class_at`, `text_of` match the named answers, and python's project contract matches `ProjectSearchScope` itself (`search_roots` goes); sheet 5v lists each file. ENUMS: `cases::{Word, Selection}` and python's `Seen` list their variants (sheet 5w).

Applied 28 Nov (reconcile). outbound/language section 4 lists `contract::conformance_with` with `FixtureText` and `FixtureRefusal`, its callback answering `Result<ConfiguredFixture, FixtureRefusal>`.

Applied 28 Nov (domain reconcile): `Lookup::text`; relations' free functions are called as methods through the language's re-exported `Catalog`/`Cells`/`Terms` and their services.

**Full detail for a builder:** `sheet.md` (620 lines), `api.txt` (316 lines; RECHECK 29 Nov: J3: was 574 and 295), `brief.md`, `moves.tsv` and `tests.tsv`; `review.md` for the 29 Nov re-review. You don't need them to decide.
