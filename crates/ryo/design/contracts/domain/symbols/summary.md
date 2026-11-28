# symbols: one page

**What it does.** The run's dictionary: every distinct text (a name, a string) gets one small number, and a number
gives its text back. Rules then compare numbers instead of strings.

**Where that code is today.** Scattered. In the executor it is fields and methods of one big `Run` struct in
`finish.rs` (4,388 lines in all), plus a copy-into-every-worker step in `finish/population.rs` (710), a lock-guarded
word store for findings in `finish/answer.rs` (356) and reserved words pushed by hand in `reader.rs` (60): 25 public
items, built on `Rc`, so it cannot be shared between threads. The language crate has a second dictionary of the same
shape (`facts/types.rs` 377 lines, `facts/service.rs` 341): 11 more public items. The new crate is the one dictionary.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// Reading. Both the frozen dictionary and a worker's layer answer these.
pub trait DictionaryUseCase {
    /// Any time: how many texts this dictionary holds.
    fn count(&self) -> TextCount;
    /// When preparing rules or screening: is this text already here? Never adds it.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// Per cell, when a rule or a finding needs the text back. A number from another dictionary panics.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}

// Adding. Only a worker's layer can add.
pub trait InternUseCase: DictionaryUseCase {
    /// Per cell: the text's number, adding the text if it is new.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Once per run, per special word (the absent name, an unresolved name): its text reads back,
    /// but `intern` of the same text never returns this number.
    fn reserve(&mut self, shown: TextBytes<'_>) -> TextId;
}

// Built once at load, then read by every worker at once. Cloning shares it, never copies.
impl FrozenDictionary {
    /// Once per worker: a layer for the worker's own additions over this frozen dictionary.
    pub fn layer(&self) -> Dictionary;
    /// When a layer arrives from elsewhere: same frozen dictionary, so low numbers need no translation?
    pub fn same(&self, other: &FrozenDictionary) -> BodyMatch;
}

// One worker's layer: the frozen base plus its own texts, numbered after the base.
impl Dictionary {
    /// Any time: the frozen dictionary underneath.
    pub fn base(&self) -> &FrozenDictionary;
    /// Between sets: forget this layer's own texts; their numbers will be given to other texts.
    pub fn clear(&mut self);
    /// Once per set (load, a worker's end): turn the layer into the next frozen dictionary.
    pub fn freeze(self) -> FrozenDictionary;
}

pub struct TextId(pub u32);              // a text's number in the dictionary that gave it
pub struct TextBytes<'a>(pub &'a [u8]);  // a text's bytes (need not be UTF-8)
pub struct TextCount(pub u32);
pub enum TextLookup { Found(TextId), Missing }   // `find`: held under this number, or not held at all
pub enum BodyMatch { Shared, Separate }          // `same`: one body, or two
```

No type parameters and no `dyn`: both dictionaries are concrete types, so every call can be inlined.

## The contract: what it promises

1. **One text, one number, within a dictionary.** `intern` of the same text gives the same number every time in one
   layer, until that layer is cleared.
2. **Numbers below the frozen count mean the same text in every worker**, so a number stored in the shared prepared
   rules is valid everywhere without translating.
3. **Nothing is copied per worker.** `layer` shares the frozen dictionary; a worker adds only its own new texts.
4. **A reserved word stays reserved**: it never equals an ordinary text's number, through `freeze` and `layer` too.
5. **`find` never adds**, and `text` of a number this dictionary did not give panics rather than returning a wrong or
   empty text.
6. **No layout leaks.** No vector, map, `Rc`, `Arc` or offset appears in any signature; the representation can change
   inside the crate alone.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `symbols` may depend on no Ryo crate; outside it uses only `hashbrown` and `rustc-hash`. Any other import fails to build. A compile-time assertion holds `FrozenDictionary: Send + Sync` and `Dictionary: Send`; both traits are sealed, so only this crate implements them. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-symbols` and `nu-hex-symbols` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | Restated from today: the 6 layered-dictionary cases from the language (base number kept, additions after the base once, read back, `clear` forgets, number zero is the empty text) and 1 from the executor (the reserved empty word is not the interned empty word). New, missing today: low numbers equal across layers and a reserved word surviving `freeze`/`layer`; the scope of `TextId` (two layers give one number to different texts, `clear` reuses numbers, `same` true for clones and false for equal copies, a foreign number panics); a `compile_fail` doctest that the layout cannot be reached. | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse; instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. The types are already renamed (`TextId`, `Dictionary`, `FrozenDictionary`) so they no longer clash with a file's
   own `Symbol`. Rename the crate to `dictionary` too? Made 28 Nov (owner: make it now): **keep `symbols`**: no other
   crate asks.
2. How workers share it: copy a snapshot into each worker (the parked many-worker work, which lost its gain to the
   copy), or one frozen dictionary read by all plus a small layer per worker? **Frozen plus a layer per worker**: the
   language already works this way and it is tested.
3. One dictionary for languages and the run, or two? Today each language keeps its own and the executor translates
   every file's words. Made 28 Nov (owner: make it now): **one: a language adds straight into the worker's
   layer.** Measured at the gate: CPU no more than +0.5% against build 139 on Python, TypeScript, Rust and Tastemaker.
4. The old engine had two calls, "intern" and "mint", that always did the same thing. **Drop `mint`.**
5. What findings keep after a worker ends. Today: a lock-guarded store written while workers run. **A small frozen
   dictionary of only the texts the kept findings name**: no lock, and memory does not grow with the workspace.

**Full detail for a builder:** `sheet.md` (477 lines) and `api.txt` (112 lines). You don't need them to decide.
