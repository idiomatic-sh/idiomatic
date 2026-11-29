# symbols: one page

**What it does.** The run's dictionary: every distinct text (a name, a string) gets one small number, and a number
gives its text back. Rules then compare numbers instead of strings.

**Where that code is today.** Scattered. In the executor it is fields and methods of one big `Run` struct in
`finish.rs` (4,388 lines in all), plus a copy-into-every-worker step in `finish/population.rs` (710), a lock-guarded
word store for findings in `finish/answer.rs` (356) and reserved words pushed by hand in `reader.rs` (60): 25 public
items, built on `Rc`, so it cannot be shared between threads. The language crate has a second dictionary of the same
shape (`facts/types.rs` 377 lines, `facts/service.rs` 341): 11 more public items. The new crate is the one definition of both.
[changed: REVIEW 29 Nov: J3: was "The new crate is the one dictionary"; under MOVE (mechanisms.md M12, M13) the run's words and a
file's words stay two dictionaries, as in build 139, both made of this crate's two types.]



**How it is measured.** It takes no measuring kit: it has no service of its own crossed per file, step, worker or request; its once-per-file work is called by services that hold the kit and place the point at the call. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. Two concepts,
each a directory holding one interface (`interface.rs`) and its implementation (`service.rs`); the root re-exports every
name flat, so callers write `ryo_symbols::Lookup`, `ryo_symbols::TextId`.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// lookup/interface.rs. Reading. Every dictionary answers these: frozen, a worker's own, a file's words.
pub trait Lookup {
    /// Any time: how many texts this dictionary holds.
    fn count(&self) -> TextCount;
    /// When preparing rules or screening: is this text already here? Never adds it.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// Per cell, when a rule or a finding needs the text back. A number from another dictionary panics.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}
// Why this shape: screen, operators' kernels, lint and the languages only read; taken as `&impl Lookup`, so the
// per-probe call is static and inlines; two backends already answer it (frozen, layered).
// intern/interface.rs. Adding. Only a `Dictionary` can add (a worker's own, or a file's words).
pub trait Intern: Lookup {
    /// Per new text: the text's number, adding the text if it is new.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Once per run, per special word (the absent name, an unresolved name): its text reads back,
    /// but `intern` of the same text never returns this number.
    fn reserve(&mut self, shown: TextBytes<'_>) -> TextId;
}
// Why this shape: operators' Prepare, the languages' fillers, execute and programs' load add texts; a second
// backend (a per-file arena that forgets its additions) could replace the layer without changing a caller.
// lookup/service.rs: impl Lookup for FrozenDictionary; impl Lookup for Dictionary.
// intern/service.rs: impl Intern for Dictionary.
// lookup/frozen_dictionary/value.rs. Read-only and safe to read from every worker at once. Cloning shares it.
// What build 139 freezes: a language's base words, the declared words, the coordinator's words.
impl FrozenDictionary {
    /// Once per worker: a file's words over this language base (cleared per file).
    pub fn layer(&self) -> Dictionary;
    /// Once per translated column: is this the same base as last time? (`Shared` or `Separate`)
    pub fn same(&self, other: &FrozenDictionary) -> BodyMatch;
}
// intern/dictionary/value.rs. A dictionary that can add: its frozen base plus its own texts, numbered after the base.
impl Dictionary {
    /// Once per worker: a worker's own dictionary, a copy of these words under the same numbers.
    pub fn seeded(words: &FrozenDictionary) -> Dictionary;
    /// Once per cross-file phase: a frozen copy of every word, for the closed workers to seed from.
    pub fn share(&self) -> FrozenDictionary;
    /// The frozen base this dictionary reads below its count (empty for a seeded one).
    pub fn base(&self) -> &FrozenDictionary;
    /// Between files: forget this dictionary's own texts; their numbers will be given to other texts.
    pub fn clear(&mut self);
    /// Once: turn it into a frozen dictionary (a language's base, the declared words, the words kept for the decode).
    pub fn freeze(self) -> FrozenDictionary;
}
// lookup/types.rs
pub struct TextId(pub u32);              // a text's number in the dictionary that gave it
pub struct TextBytes<'a>(pub &'a [u8]);  // a text's bytes (need not be UTF-8)
pub struct TextCount(pub u32);
pub enum TextLookup { Found(TextId), Missing }   // `find`: held under this number, or not held at all
pub enum BodyMatch { Shared, Separate }          // `same`: one body, or two (even with equal texts)
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// none
```

Private now: nothing. [changed: REVIEW 29 Nov: A5: was "3 items leave the public surface: `BodyMatch`, `Dictionary::base`, `FrozenDictionary::same`"; under MOVE (mechanisms.md M13) the caller that translates a file's words into the run's needs all three, as build 139's `base_count`/`base_changed`; `seeded` and `share` are new (M12).]

No `dyn`: callers take `&impl Lookup` / `&mut impl Intern` or name a value, so every call can be inlined. The traits are
not sealed: a test fixture or a second backend implements the same trait.

## The contract: what it promises

1. **One text, one number, within a dictionary.** `intern` of the same text gives the same number every time in one
   layer, until that layer is cleared.
2. **A seeded dictionary numbers the seed's words as the seed does**, so every worker seeded from the same words agrees
   on them, and the coordinator can re-number only what a worker added past them.
3. **A layer shares its base, never copies it**, and numbers below the base's count are the base's words in every layer
   over it. [changed: REVIEW 29 Nov: J3: promises 2 and 3 were "numbers below the frozen count mean the same text in every
   worker" and "nothing is copied per worker"; under MOVE (mechanisms.md M12) each worker is seeded with a copy, as build 139
   does, and only a file's words are a layer.]
4. **A reserved word stays reserved**: it never equals an ordinary text's number, through `freeze`, `layer`, `share` and
   `seeded` too.
5. **`find` never adds**, and `text` of a number this dictionary did not give panics rather than returning a wrong or
   empty text.
6. **No layout leaks.** No vector, map, `Rc`, `Arc` or offset appears in any signature; the representation can change
   inside the crate alone.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `symbols` may depend on no Ryo crate; outside it uses only `hashbrown` and `rustc-hash`. Any other import fails to build. A compile-time assertion holds `FrozenDictionary: Send + Sync` and `Dictionary: Send`. `no-default-trait-methods` means a new method breaks every implementer until it answers. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: `crate-symbols` and `domain-symbols` (the `idiomatic.arch/domain@0.1.0` spec, `contracts = []`, `item-trait = []`) | Each concept is a directory with `interface.rs` (one trait named for the directory, no `UseCase`/`Port` suffix: `concept@0.2.0`, `kind-suffix` 0.2.0, `interface-shape` 0.2.0) and `service.rs` (only `impl` blocks: `service-shape` 0.2.0); values at `<value>/value.rs`. Spec rules: `domain-dependencies` (only domain crates, here none), `no-hex-folders`, `root-declares` (`lib.rs` only `mod`/`pub use`), `io-at-boundary`, `orphan-rust-files`, `no-default-trait-methods`, `no-runtime-fixtures`, `hollow-artifacts`. The allowlist entry allows no internal package. Workspace rule `static-domain-interfaces`: no crate names `Lookup` or `Intern` as `dyn`. | pre-commit and CI |
| Contract tests in the crate | Restated from today: the 6 layered-dictionary cases from the language (base number kept, additions after the base once, read back, `clear` forgets, number zero is the empty text) and 1 from the executor (the reserved empty word is not the interned empty word). New, missing today: low numbers equal across layers and a reserved word surviving `freeze`/`layer` and `share`/`seeded`; the scope of `TextId` (two layers give one number to different texts, `clear` reuses numbers, `same` answers `Shared` for clones and `Separate` for equal copies, a foreign number panics); a `compile_fail` doctest that the layout cannot be reached. | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The types are already renamed (`TextId`, `Dictionary`, `FrozenDictionary`) so they no longer clash with a file's
   own `Symbol`. Rename the crate to `dictionary` too? Made 28 Nov (owner: make it now): **keep `symbols`**: no other
   crate asks.
2. How workers share it: copy a snapshot into each worker (the parked many-worker work, which lost its gain to the
   copy), or one frozen dictionary read by all plus a small layer per worker? **Frozen plus a layer per worker**: the
   language already works this way and it is tested.
   Accepted 29 Nov (owner: accept all picks for now): one frozen dictionary read by every worker, plus a small layer per worker; no per-worker snapshot copy.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M12): each worker's dictionary is its own, seeded with the declared words (the empty word, the links, the public words) as build 139's `World::declare_words` and `reader::public_words` do (`check_session/project.rs:291-298`; `check_session.rs:883-893`), its words past that prefix re-interned by the coordinator in path order (`frontier.rs:498-529`); a frozen base with a layer per worker is a later perf iteration. The pick above is withdrawn.]
3. One dictionary for languages and the run, or two? Today each language keeps its own and the executor translates
   every file's words. Made 28 Nov (owner: make it now): **one: a language adds straight into the worker's
   layer.** Measured at the gate: CPU on Python, TypeScript, Rust and Tastemaker no worse than build 139 beyond each cell's noise floor (gate-outcome.md; the Tastemaker check floor only: it measures the old SDK while Tastemaker stays pinned).
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M13): two dictionaries, as today: a language keeps each file's words in its own `FileWords`, and a lent Symbol column is translated into the run's numbers once per column through the word cache (`packet.rs:376-392`; `fact_view.rs`; perf row 39); one dictionary is a later perf iteration. The pick above is withdrawn.]
4. The old engine had two calls, "intern" and "mint", that always did the same thing. **Drop `mint`.**
   Accepted 29 Nov (owner: accept all picks for now): `mint` is dropped; `intern` is the one call.
5. What findings keep after a worker ends. Today: a lock-guarded store written while workers run. **A small frozen
   dictionary of only the texts the kept findings name**: no lock, and memory does not grow with the workspace.
   Accepted 29 Nov (owner: accept all picks for now): kept findings carry a small frozen dictionary of only the texts they name; no lock-guarded store written while workers run.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M2): kept findings carry build 139's answer words, `answer::Words` behind its lock, filled as each row is typed (`answer.rs:16-22`, `:268-277`, `:326-329`), inside the store's packed answer rows (execute decision 5); a small frozen dictionary is a later perf iteration. The pick above is withdrawn.]
6. The private layout of both values. Build 139 has two (the run's `Rc` texts, which cannot cross threads, and the
   language's word set, each text stored twice); the work order takes the parked one-buffer form, with the run's hash and
   its one probe. **Keep the parked form**: same lookups as build 139, fewer allocations, and the gate judges it.
   [new: REVIEW 29 Nov: owner question]
   Accepted 29 Nov (owner: "sure whatever those look fine"): the parked one-buffer form for both values, with the run's hash and its one probe; same lookups as build 139, fewer allocations; the gate judges it.

**Full detail for a builder:** `sheet.md` (about 580 lines) and `api.txt` (about 160 lines). You don't need them to decide.

## Callers to update

Applied 28 Nov (domain reconcile): `DictionaryUseCase` -> `Lookup`, `InternUseCase` -> `Intern` in project, screen, lint, languages, operators, outbound/language (`pub use ryo_symbols::{Intern, Lookup}`, no longer sealed) and perf-gains row 22; check-types resolves both.

