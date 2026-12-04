# symbols: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.7 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.6 | the crate's build | open |

## 1. Purpose

`ryo_symbols` owns the text dictionary: every distinct text (a name, a string) gets one dense number, `TextId`, and a
number gives its text back, so rules compare numbers instead of strings. The same two values serve both dictionaries
build 139 keeps: a worker's run dictionary, seeded with the declared words, and a file's words, layered over its
language's frozen base and cleared per file. It is its own crate so that the dictionary has one definition, Send and
Sync, with a layout that can change inside this crate alone.

## 2. Scope

| In | Out |
|---|---|
| reading a dictionary: `count`, `find`, `text` (`Lookup`) | case folding (`lower`): domain/operators |
| adding to one: `intern`, `reserve` (`Intern`) | the kind, field and link tables, the reserved words' bookkeeping, the run state built with `intern`/`reserve`: application/execute |
| the values `FrozenDictionary` (read-only, shared) and `Dictionary` (a frozen base plus its own texts) | translating a lent Symbol column into the run's numbers: execute builds the `WordMap`, the store applies it |
| seeding a worker (`seeded`), copying out for closed workers (`share`), freezing, layering, clearing | the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`): application/execute (M2; execute decision 20) |
| | one file's name number `ryo_relations::Symbol`, `NO_SYMBOL`, `TextHash` and the cross-file `Name`: domain/relations |
| | the language's `fixed` (place + 1 in the file's own words): the language crates |

## 3. Definitions

| Term | Meaning |
|---|---|
| `TextId` | a text's number in the dictionary that gave it, dense from zero |
| frozen dictionary | a read-only dictionary (`FrozenDictionary`), safe to read from every worker; cloning shares it |
| layer | a `Dictionary` over a frozen base: numbers below the base's count are the base's words, its own texts follow |
| seeded | a worker's own dictionary holding a copy of the declared words under the same numbers, with an empty base |
| reserved word | a number whose text reads back but which `intern` of the same text never returns (the absent word, an unresolved name) |
| id past the count | a `TextId` at or above the dictionary's `count()`; `text` of it answers the empty text (facts/service.rs:225-226, :256) |
| closed workers | the cross-file workers, seeded from the coordinator's `share()` |
| word cache | the caller-side map from a file's word numbers to the run's (`ryo_table::WordMap`) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| NF | a gate cell's measured noise floor (nf139) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | hashbrown =0.17.1, rustc-hash =2.1.3; dev: dhat =0.3.3 (the allocation test's counter, ledger L2), divan =0.1.21 | operators, plan, programs, the screen, execute, project, lint, outbound/language, the language crates (through `ryo_language`) | cell (`intern`, `text`, `find`) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Reading a dictionary. Every dictionary answers it (frozen, a worker's own, a file's words); the screen, operators'
/// kernels, lint and the languages take it as `&impl Lookup`, so each probe is static and inlines.
pub trait Lookup {
    /// How many texts the dictionary holds.
    fn count(&self) -> TextCount;
    /// Whether a text is held, and under which number. Never adds: screening and a shared plan ask without growing
    /// a worker's dictionary.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// A number's text back. A number at or above `count()` answers the empty text, as build 139's file words
    /// (facts/service.rs:225-226, :256), so a cell no table holds reads as `""` and no caller guards.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}

/// Adding to a dictionary. Only a `Dictionary` adds; operators' `Prepare`, programs' `Bind`, the screen and execute call
/// it as `&mut impl Intern`; the languages' fillers are handed the concrete `&mut Dictionary` (outbound/language).
pub trait Intern: Lookup {
    /// The text's number, adding the text if it is new. One text, one number until the dictionary is cleared.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// A number whose text reads back but which `intern` of the same text never returns (the absent word, an
    /// unresolved name).
    fn reserve(&mut self, shown: TextBytes<'_>) -> TextId;
}

impl FrozenDictionary {
    /// A file's words over this base: numbers below the base's count are the base's words. Once per worker.
    pub fn layer(&self) -> Dictionary;
    /// Whether two frozen dictionaries are one body, so ids below the count need no translation.
    pub fn same(&self, other: &FrozenDictionary) -> BodyMatch;
}

impl Dictionary {
    /// A worker's own dictionary: a copy of the declared words under the same numbers, reserved marks kept, empty base.
    pub fn seeded(words: &FrozenDictionary) -> Dictionary;
    /// Every word in a frozen copy, reserved marks kept, for the closed workers to seed from.
    pub fn share(&self) -> FrozenDictionary;
    /// The frozen base this dictionary reads below its count; `base().count()` is a file's base count.
    pub fn base(&self) -> &FrozenDictionary;
    /// Forgets this dictionary's own texts between files; their numbers go to other texts.
    pub fn clear(&mut self);
    /// Turns the dictionary into a frozen one (a language's base, the declared words, the words kept for the decode).
    pub fn freeze(self) -> FrozenDictionary;
}
```

### 5.2 Ports (what the crate needs or implements)

None. The crate needs no other crate's contract.

### 5.3 Factories (how an edge builds it)

None. The values are made by `FrozenDictionary::default()`, `Dictionary::seeded`, `FrozenDictionary::layer`,
`Dictionary::share` and `Dictionary::freeze`; an edge builds nothing here.

### 5.4 Key types

```rust
/// A text's number in the dictionary that gave it, dense from zero; rules compare these instead of strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextId(pub u32);
/// A text's bytes, which need not be UTF-8 (the dictionary keys bytes, as build 139 does).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextBytes<'a>(pub &'a [u8]);
/// How many texts a dictionary holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextCount(pub u32);

/// `find`'s answer, in place of an `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextLookup {
    /// The text is held under this number.
    Found(TextId),
    /// The text is not held, so no cell numbered in this dictionary can equal it.
    Missing,
}

/// `same`'s answer, in place of a bool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BodyMatch {
    /// One body: a clone of the same frozen dictionary.
    Shared,
    /// Two bodies, even with equal texts.
    Separate,
}

/// A read-only dictionary, safe to read from every worker at once (Send + Sync); `Clone` shares, never copies.
#[derive(Debug)]
pub struct FrozenDictionary { /* private: one byte buffer, offsets, a hash table of numbers */ }
/// A dictionary that can add: its frozen base plus its own texts, numbered after the base (Send).
#[derive(Debug)]
pub struct Dictionary { /* private: its base and its own texts */ }
```

The full listing (39 public lines, nothing private) is `api.txt`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SYMBOLS-01 | `intern` of the same text MUST give the same number every time in one dictionary, until that dictionary is cleared. | tests `a_file_text_is_coded_after_the_base_words_once`, `the_last_file_words_are_forgotten` |
| REQ-SYMBOLS-02 | A seeded dictionary MUST number the seed's words as the seed does, so workers seeded from the same words agree and the coordinator re-numbers only what a worker added. | tests `a_base_text_keeps_its_base_code`, `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded` |
| REQ-SYMBOLS-03 | A layer MUST share its base, never copy it, and numbers below the base's count MUST be the base's words in every layer over it. | tests `two_layers_give_one_id_to_different_own_texts`, `same_is_shared_for_clones_and_separate_for_equal_freezes` |
| REQ-SYMBOLS-04 | A reserved word MUST never equal an ordinary text's number, through `freeze`, `layer`, `share` and `seeded`. | tests `a_reserved_word_stays_reserved_across_freeze_and_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded`, `reserved_empty_text_differs_from_interned_empty_text` |
| REQ-SYMBOLS-05 | `find` MUST NOT add; `text` of an id at or above `count()` MUST answer the empty text (facts/service.rs:225-226, :256). | tests `find_never_adds`, `text_at_or_above_count_is_the_empty_text` |
| REQ-SYMBOLS-06 | No vector, map, `Rc`, `Arc` or offset MUST appear in a signature; the layout MUST NOT be reachable from outside. | doctest `the_layout_cannot_be_reached`; `checks/check-plain.py`; the listing check |

## 7. Behaviour

```gherkin
Feature: Interning and reading texts

  Scenario: One text, one number
    Given an empty Dictionary layered over a frozen base
    When the same text is interned twice
    Then both calls answer the same TextId
    And text of that TextId answers the text

  Scenario: A file text is numbered after the base
    Given a Dictionary layered over a frozen base of 3 words
    When a new text is interned
    Then its TextId is 3

  Scenario: Find never adds
    Given a Dictionary that does not hold a text
    When find is called with that text
    Then it answers Missing
    And count is unchanged

  Scenario: An id past the count reads as the empty text
    Given a Dictionary layered over a frozen base
    When text is called with TextId(count)
    Then it answers the empty text

  Scenario: Clear forgets own texts
    Given a layer that interned two own texts
    When clear is called and a different text is interned
    Then the new text takes the first voided number
    And the base's words keep their numbers

Feature: Reserved words

  Scenario: A reserved word is not the interned word
    Given a Dictionary
    When the empty text is reserved and the empty text is interned
    Then the two TextIds differ and both read back as the empty text

  Scenario: Reserved survives share and seeded
    Given a coordinator Dictionary with a reserved word
    When share is called and a closed worker is seeded from it
    Then the worker's dictionary gives every shared word its number
    And interning the reserved word's text does not return the reserved number

Feature: Sharing bodies

  Scenario: Same body
    Given a FrozenDictionary and its clone
    When same compares them
    Then it answers Shared

  Scenario: Equal content, separate bodies
    Given two FrozenDictionaries frozen from equal texts
    When same compares them
    Then it answers Separate

  Scenario: Allocations do not grow with the words
    Given a layer that interned one warm-up file of 4N new words
    When it is cleared and a file of N or of 4N new words is interned
    Then the allocator is called 0 times
    And find, text and count call it 0 times
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 21: a text predicate's answer reused per interned text (57.226 -> 36.237 CPU-s) | the worker's seeded `Dictionary` | `TextId` dense from zero, one text one id in a dictionary never cleared (the answer pages index `id / 512`) |
| row 22: symbol tests bound once per distinct text (set-ups 557,238 -> 24,973; regex calls 325.3 M -> 8.7 M) | the same | the same property of `TextId` |
| row 39: a text cell becomes a run number through the word cache (django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls) | the caller's translation, once per lent column | `Dictionary::base`, `FrozenDictionary::same` with `BodyMatch`, `Lookup::count`/`text`, `Intern::intern` |
| row 13 (frozen prepared set shared by every worker): not carried in this build | none | room kept: `FrozenDictionary` is Send + Sync and `layer` is public, so a later iteration needs no listing change |

| Mechanism it must not change | Why |
|---|---|
| M12: each worker's dictionary seeded with the declared words, words past the prefix re-interned by the coordinator in path order | build 139's run dictionary; rows 21 and 22 rely on it |
| M13: two dictionaries, a file's words translated once per lent column through the word cache | carries row 39 |
| M2: the answers' words are build 139's `answer::Words`, now `ryo_execute::AnswerWords` (application/execute; execute decision 20), carried beside each answer's rows; the store's `AnswerRows` holds cells only | row 19's retained rows figure depends on it |
| M8: every worker prepares every program | the shared prepared set (row 13) is a later iteration |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_symbols` (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less when the crate is at least 1% of the total; otherwise judged inside the total |
| program total instructions (G1) | the same five workloads | +0.2% or less |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| one-worker CPU, ten-worker wall, peak heap at one and ten workers | brief.md section 2 table (e.g. fastapi 1.990 CPU-s NF 1.67%, 807.1 ms NF 3.95%) | `median(new) <= median(b139) x (1 + NF)` |
| findings | the 12 workloads of `short-check.sh` | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `FrozenDictionary::default` | nothing | programs' load, a language's base |
| `Dictionary::seeded` | `&FrozenDictionary` (the declared words) | execute's `open`, cross_file's closed workers |
| `FrozenDictionary::layer` | nothing (its own base) | outbound/language, once per worker |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a clock, a measuring tool, a global, a lock, another crate's service | nothing: the values are pure |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code | a second layout is a second implementation of `Lookup`/`Intern` |
| `share_words` carrying a `bool` per word | `reserve` and the reserved marks `share` keeps |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate takes no `I: Instruments` | no |

Places with deliberately no point (measured out of process by crate, Callgrind `CRATE ryo_symbols`): `Intern::intern`
and `Intern::reserve` (per token), `Lookup::find` and `Lookup::count` (per token), `Lookup::text` (per cell). The value
calls that do real work once per worker, file or phase (`seeded`, `share`, `freeze`, `clear`, `layer`) are measured at
the calling service's point (`execute.open.seeded`, `language.open.layer`, `execute.scan.clear`,
`language.walk.clear`, `cross_file.share`, `programs.load` (the declared words frozen at load),
`language.vocabulary.freeze`).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Rename the crate to match its types? | the types are `TextId`, `Dictionary`, `FrozenDictionary`; the crate keeps the name `symbols` | Made | no other crate asks for a rename; the run number no longer shares a word with a file's `Symbol` |
| 2 | How workers share it | each worker's dictionary is its own, seeded with the declared words, as build 139 (M12); a frozen base with a layer per worker is a later perf iteration | Accepted | move, don't redesign |
| 3 | One dictionary for languages and the run, or two | two, as build 139: a file's words are translated once per lent column through the word cache (M13) | Made | carries row 39; never one instance with two numberings |
| 4 | Keep `mint`? | dropped; `intern` is the one call | Accepted | every implementation answered `mint` as `intern` |
| 5 | What the answers keep | the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`): application/execute (M2; execute decision 20); no answer dictionary here | Accepted | move, don't redesign (mechanisms.md M2, REVERT: the code's way); the store's `AnswerRows` holds cells only (store decision 9) |
| 6 | The private layout of both values | the parked one-buffer form with the run's hash and its one probe | Accepted | same lookups as build 139, fewer allocations, Send + Sync; the gate judges it |
| 7 | `text` of an id at or above `count()` | the empty text in both values, as build 139's file words (facts/service.rs:225-226, :256); callers add no guard (pair_checks.rs:159-166, typescript reading.rs:107, :124); operators' capture keeps its own "unbound capture text" refusal (capture.rs:191) | Made | a reading of the code (ledger L17): build 139's `Run::text` indexes its vector (finish.rs:380); one `Lookup` answers one way, the file words' way |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| tests for `share`/`seeded`, reserved words across freeze and layer, the scope of `TextId`, Send + Sync, the private layout | builder (bead ryo-fmx3.1.13.23.5.6) | missing at build 139; tests.tsv lists each as new |
| whether a closed shard's own new texts can reach a kept answer | none | not traced; under the draft such ids travel with the shard's dictionary |
| whether anything at build 139 still compares main's `Name` by hash | none | not checked |
| perf rows 13, 21, 22, 39 | gate | quoted from perf-gains.tsv; not re-measured here |
