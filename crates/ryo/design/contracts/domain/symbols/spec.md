# symbols: Technical Requirements

## Symbols crate directory structure

```text
idiomatic-sh-ryo-symbols/
├── Cargo.toml
├── LICENSE
├── README.md
├── benches/
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       ├── intern.rs
│       └── lookup.rs
├── src/
│   ├── intern.rs
│   ├── lib.rs
│   ├── lookup.rs
│   ├── intern/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   └── lookup/
│       ├── interface.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
└── tests/
    ├── allocations.rs
    ├── contracts.rs
    ├── support.rs
    ├── fixtures/
    │   └── intern/
    │       └── django-words/
    │           ├── case.toml
    │           └── words.bin
    ├── suites/
    │   ├── allocations.rs
    │   ├── contracts.rs
    │   ├── intern/
    │   │   ├── allocations.rs
    │   │   ├── allocations_suite.rs
    │   │   ├── contract.rs
    │   │   └── contracts_suite.rs
    │   └── lookup/
    │       ├── contract.rs
    │       └── contracts_suite.rs
    └── support/
        ├── intern.rs
        └── intern/
            ├── builder.rs
            └── fake.rs
```

The Django capture in `words.bin` records 11,075 ordinary interning calls and their returned IDs.
The initial state contains 306 base and 1,170 own entries. The lookup suite replays 1,218 consecutive observed hits.
The test-only `support/intern/builder.rs` restores that state for both suites.

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `intern` | Dictionary and its private mutable state. | Implement Intern. Own base, clear, freeze, layer, seeded and share. |
| `lookup` | FrozenDictionary, TextId, TextBytes, TextCount, TextLookup and BodyMatch. | Implement Lookup on each dictionary. Own same and count_from_le_bytes. TextId uses From<u32>. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


The
proposed package suites preserve the existing `Intern` and `Lookup` contracts. Move
`generic_dictionary_contract` and its local `LocalWords` implementation into the intern contract
suite and fake. Move `root_contract` into the lookup contract suite. Keep its root export,
conversion, concurrency and trait checks for both dictionary implementations. Existing role tests
and privacy doctests continue to run.

The intern allocation suite owns `intern_allocations_independent_of_n` in the isolated DHAT
target. Keep its warm-up and equality checks. Both service replays restore the same crate-owned
capture of real input spellings, reserved and base IDs, layer state and expected results.
Compare assigned IDs, ordered text and failed lookups. Measure the token sequence in batches.

Each `benches/suites/` file implements `ReplayCase` for its production service. Run public contract
and allocation cases as ordinary `#[test]` functions under their respective Cargo targets. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the roles and isolation rules.
Each capture manifest pins its actual input and expected answers. The paths above are the build target.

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
| adding to one: `intern`, `reserve`, `intern_all` (`Intern`) | the kind, field and link tables, the reserved words' bookkeeping, the run state built with `intern`/`reserve`: application/execute |
| the values `FrozenDictionary` (read-only, shared) and `Dictionary` (a frozen base plus its own texts) | translating a lent Symbol column into the run's numbers: execute builds the `WordMap`, the store applies it |
| seeding a worker (`seeded`), sharing backing for closed workers (`share`), freezing, layering, clearing | the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`): application/execute (M2; execute decision 20) |
| | one file's name number `ryo_relations::Symbol`, `NO_SYMBOL`, `TextHash` and the cross-file `Name`: domain/relations |
| | the language's `fixed` (place + 1 in the file's own words): the language crates |

## 3. Definitions

| Term | Meaning |
|---|---|
| `TextId` | a compact run word numbered from zero |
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
| none | hashbrown =0.17.1, rustc-hash =2.1.3; dev: dhat =0.3.3 (the allocation test's counter, ledger L2), divan =0.1.21 | operators, plan, programs, the screen, execute, project, lint, outbound/language, the language crates (through `ryo_language`) | step for computed-word streams; inlined cell reads |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Reads frozen or mutable words with static dispatch. Kernels borrow Resources' concrete Dictionary,
/// fillers borrow a mutable Dictionary, and screen reads through ScreenFile::text. Generic readers use Lookup.
pub trait Lookup {
    /// How many texts the dictionary holds.
    fn count(&self) -> TextCount;
    /// Whether an ordinary spelling is interned, and under which number. Never adds: screening and a shared plan ask without growing
    /// a worker's dictionary.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// A number's text back. A number at or above `count()` answers the empty text, as build 139's file words
    /// (facts/service.rs:225-226, :256), formerly indexed run reads assert id < count; capture checks width and bounds.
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
    /// Intern successful inputs in order, emitting each id immediately. The first error ends the stream.
    fn intern_all<B, E>(&mut self, words: impl IntoIterator<Item = Result<B, E>>, emit: impl FnMut(TextId))
        -> Result<(), E> where B: AsRef<[u8]>;
}

// src/intern/service.rs
/// A file's words over this base: numbers below the base's count are the base's words. Open separate fact and named layers per worker.
pub fn layer(frozen_dictionary: &FrozenDictionary) -> Dictionary;
// src/lookup/service.rs
/// Whether two frozen dictionaries are one body, so the worker can reuse its cached base-to-run translation.
pub fn same(frozen_dictionary: &FrozenDictionary, other: &FrozenDictionary) -> BodyMatch;

// src/intern/service.rs
/// A worker's own dictionary: a copy of the declared words under the same numbers, reserved marks kept, empty base.
pub fn seeded(words: &FrozenDictionary) -> Dictionary;
/// Share immutable backing, including reserved slots, without copying spelling bytes; detach on mutation.
pub fn share(dictionary: &Dictionary) -> FrozenDictionary;
/// The frozen base this dictionary reads below its count; `base().count()` is a file's base count.
pub fn base(dictionary: &Dictionary) -> &FrozenDictionary;
/// Forgets this dictionary's own texts between files; their numbers go to other texts.
pub fn clear(dictionary: &mut Dictionary);
/// Turns the dictionary into a frozen one (a language's base, the declared words, the call-level words for worker seeds).
pub fn freeze(dictionary: Dictionary) -> FrozenDictionary;
```

### 5.2 Ports (what the crate needs or implements)

None. The crate needs no other crate's contract.

### 5.3 Factories (how an edge builds it)

None. The values are made by `FrozenDictionary::default()`, `intern::service::seeded`, `intern::service::layer`,
`intern::service::share` and `intern::service::freeze`; an edge builds nothing here.

### 5.4 Key types

```rust
/// A text's number in the dictionary that gave it, dense from zero; rules compare these instead of strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextId(u32);
/// A text's bytes, which need not be UTF-8 (the dictionary keys bytes, as build 139 does).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextBytes<'a>(&'a [u8]);
/// How many texts a dictionary holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextCount(u64);

/// `find`'s answer, in place of an `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextLookup {
    /// An ordinary interned spelling maps to this id.
    Found(TextId),
    /// Missing from the ordinary intern index; a reserved slot may still display those bytes.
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
pub struct FrozenDictionary { /* private: retained packed spellings and ordinary membership indexes */ }
/// A dictionary that can add: its frozen base plus its own texts, numbered after the base (Send).
#[derive(Debug)]
pub struct Dictionary { /* private: its base and its own texts */ }
```

lookup::service::count_from_le_bytes constructs TextCount at compile time. TextId converts from and into u32. TextBytes converts both ways
with a borrowed byte slice of the same lifetime. The lookup types module declares these records and their transparent conversions.

A worker writes into a packed suffix. A snapshot retains its spelling bytes and the latest packed
index. The first subsequent write opens a fresh suffix. Unchanged states reuse the same view.
A packed seed already has a membership index. The first child to publish additions on a
fragmented seed continues its parent's runs. A chain of single-child workers keeps the same
amortized bounds as one repeatedly shared worker. Further siblings share one lazily initialized
seed index, kept separate from their local additions. Initialization visits that seed's slots once.
In a tree with a new branching point at every depth, each distinct branching seed can incur this
linear cost. Total cost consequently depends on the sum of the sizes of those branching seeds.

Local segments consolidate by slot count. An ordinary lookup probes at most one seed index,
32 worker-local run indexes, the latest packed segment and the current writable suffix.
Reading a known ID locates its run and segment by sorted offsets. A single size-class transition
can consolidate every worker-local slot. Over successive snapshots in that worker, every
previously indexed run chosen for consolidation advances by at least one size class. The
32-bit ID range bounds those promotions, and consolidated entries retain their original hashes.

The full listing (47 public lines and one private constructor) is `api.txt`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SYMBOLS-01 | `intern` of the same text MUST give the same number every time in one dictionary, until that dictionary is cleared. | tests `a_file_text_is_coded_after_the_base_words_once`, `the_last_file_words_are_forgotten` |
| REQ-SYMBOLS-02 | A seeded dictionary MUST number the seed's words as the seed does, so workers seeded from the same words agree and the coordinator re-numbers only what a worker added. | tests `a_base_text_keeps_its_base_code`, `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded` |
| REQ-SYMBOLS-03 | layer.base().same(original) MUST be Shared, and numbers below the base's count MUST be the base's words in every layer over it. | tests `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `two_layers_give_one_id_to_different_own_texts` |
| REQ-SYMBOLS-04 | A reserved word MUST never equal an ordinary text's number, through `freeze`, `layer`, `share` and `seeded`. | tests `a_reserved_word_stays_reserved_across_freeze_and_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded`, `reserved_empty_text_differs_from_interned_empty_text` |
| REQ-SYMBOLS-05 | `find` MUST NOT add; `text` of an id at or above `count()` MUST answer the empty text (facts/service.rs:225-226, :256). | tests `find_never_adds`, `text_at_or_above_count_is_the_empty_text` |
| REQ-SYMBOLS-06 | No vector, map, `Rc`, `Arc` or offset MUST appear in a signature; the layout MUST NOT be reachable from outside. | doctest `the_layout_cannot_be_reached`; `checks/check-plain.py`; the listing check |
| REQ-SYMBOLS-07 | For each target/load group preserve the post-bind, post-screen frozen seed, including reserved slots. Share coordinator spelling backing until mutation and keep independent worker copies. | share address identity and worker isolation test; §8 peak heap and G1 |
| REQ-SYMBOLS-08 | Stream independent computed words once per step to caller output in assignment order, preserving the prefix on failure. | stream_keeps_prefix_on_error; G1/G3 |
| REQ-SYMBOLS-09 | Accept file/run slot u32::MAX. At old length 2^32, ordinary hits succeed, misses panic with "word ID" and reserve with "word id" before mutation. | capacity_checked_before_append |

After width, absent, bounds and UTF-8 checks, retain only the active subject's bytes in reusable worker scratch.
Borrow that slice while interning captures in original split and row order. On an insertion miss with a small subject
in a large dictionary, assert copied subject bytes equal its length regardless of resident dictionary size.
The file path refusal is unbound capture file.

The language interns empty first, then the checked fixed names in order, then any ordinary base names, then freezes.
The checked language vocabulary retains its fixed-name count excluding empty. Append ordinary base names
after the fixed names before freezing. Connection::fixed receives that reader's FixedNames, checks the handle
against its fixed count with the source debug assertion and message, then returns place + 1. In the mixed base,
handle 2 fails even though print and eval are present.
Fact fills and named requests borrow separate layers. Clear both at language.walk.clear, keeping the shared base
identity and all fixed handles.
execute.scan.clear clears the file-name table. The worker run keeps its seed and cached ids across files.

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
    Given a spelling outside the ordinary intern index
    When find is called with that text
    Then it answers Missing
    And count is unchanged

  Scenario: An id past the count reads as the empty text
    Given a Dictionary layered over a frozen base
    When text is called with the id equal to count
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
    Given prebuilt distinct variable-width spellings and a layer warmed with all 4N entries and their bytes
    When it is cleared and the same N or 4N prefix is replayed inside the counted interval
    Then the allocator is called 0 times
    And find, text and count call it 0 times
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 21: a text predicate's answer reused per interned text (57.226 -> 36.237 CPU-s) | the worker's seeded `Dictionary` | `TextId` dense from zero, one text one id in a dictionary never cleared (the answer pages index `id / 512`) |
| row 22: symbol tests bound once per distinct text (set-ups 557,238 -> 24,973; regex calls 325.3 M -> 8.7 M) | the same | the same property of `TextId` |
| row 39: a text cell becomes a run number through the word cache (django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls) | post-fill snapshot per qualifying relation; store applies the shared read thresholds | `intern::service::base`, `lookup::service::same` with `BodyMatch`, `Lookup::count`/`text`, `Intern::intern` |
| row 13 (upgrades.md §4) | execute seeds call words from Programs, binds once per target and compatible load (including unclaimed), prepares screens with that interner and freezes before spread | each worker copies the frozen slots with seeded; literal ids stay valid |

| Mechanism it must not change | Why |
|---|---|
| M12: each worker's dictionary seeded with the declared words, words past the prefix re-interned by the coordinator in path order | build 139's run dictionary; rows 21 and 22 rely on it |
| M13: two dictionaries, a file's words translated through a slot snapshot with threshold-based materialization | carries row 39 |
| M2: the answers' words are build 139's `answer::Words`, now `ryo_execute::AnswerWords` (application/execute; execute decision 20), carried beside each answer's rows; the store's `AnswerRows` holds cells only | row 19's retained rows figure depends on it |
| Shared prepared set (upgrades.md §4) | fastapi six-shard bindings 2,472 to 412; six/one shard Ir within its fresh shard-specific NF; ten-worker prep 1.637 to 0.351 CPU-s. Requirement programs equal at one and ten workers. |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_symbols` (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less when the crate is at least 1% of the total; otherwise judged inside the total |
| program total instructions (G1) | the same five workloads | +0.2% or less |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| one-worker CPU, ten-worker wall, peak heap at one and ten workers | brief.md section 2 table (e.g. fastapi 1.990 CPU-s NF 1.67%, 807.1 ms NF 3.95%) | `median(new) <= median(b139) x (1 + NF)` |
| §4 shared preparation | fastapi six-shard bindings 2,472; ten-worker prep 1.637 CPU-s | 412 bindings, prep 0.351 CPU-s, six/one Ir within its shard-specific NF; see upgrades.md §4.4 for ten-worker wall, CPU and heap |
| findings | the 12 workloads of `short-check.sh` | identical |

After fill, the first nonempty symbol column bind in a slot snapshots the current translation. Execute refreshes
base ids on identity change, extends own ids from base count plus cached length, and clears the own prefix between
files. Preserve reserved mappings and earlier relation snapshots. Empty and nonsymbol fills do no word interning.
Translate every in-range file ID by spelling into this worker's run, using text on the checked u32 ID.
Resolve a raw slot cell through its captured prefix first, then the separate reserved map for representable IDs,
then the absent run ID. On coordinator transfer, consult the seeded source identity map before spelling and memoize
ordinary misses per source world.
Store owns sparse reads and column installation. Symbols supplies the lookup and interning operations.
Enter RenderRows::render once per step with an ordered request iterator and fallible sink. Inside that call,
the concrete provider renders each reached row, translates Rendered by file spelling into the worker run and emits
before the next poll. Skips issue no request. NotApplicable emits no row. Provider or sink failure stops at the
first error with prior assignments and output intact. The joined render path has one call per step and zero per-row
output-buffer allocations with warmed caller output at N and 4N. Symbols tests intern_all directly with local inputs
and a local recording sink, checking duplicate IDs, emission order and the assigned prefix on failure.
File and run words use TextId (u32). On an ordinary hit return the existing ID before checking capacity.
For a new slot, check the combined base-plus-own length before changing bytes, offsets or membership.
Old length u32::MAX succeeds. At 2^32, ordinary insertion panics via expect("word ID") and reserve via
expect("word id"). TextCount is u64 so it can express the exclusive end 2^32.

At 2a207464c, facts/service.rs:15–28 stores a u64 file code, and :283 saturates the relation Symbol at u32::MAX.
Executor finish.rs:360–369 casts the ordinary slot index to u32. Only reserved insertion checks it
(reader.rs:34,39). U6 applies the selected packed interner's checked ordinary insertion
(b4210de05c, vec/finish.rs:466–475) to both file and run words.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `FrozenDictionary::default` | nothing | programs' load, a language's base |
| `intern::service::seeded` | `&FrozenDictionary` (the declared words) | execute's `open`, cross_file's closed workers |
| `intern::service::layer` | nothing (its own base) | outbound/language opens fact and named layers independently |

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
the calling service's point (`execute.open.seeded`, `language.open.layer`,
`language.walk.clear`, `cross_file.share`, `programs.load` (the declared words frozen at load),
`language.vocabulary.freeze`).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Rename the crate to match its types? | the types are `TextId`, `Dictionary`, `FrozenDictionary`; the crate keeps the name `symbols` | Made | no other crate asks for a rename; the run number no longer shares a word with a file's `Symbol` |
| 2 | How workers share it | each worker's dictionary is its own, seeded with the declared words, as build 139 (M12); a frozen base with a layer per worker is a later perf iteration | Accepted | move, don't redesign |
| 3 | One dictionary for languages and the run, or two | two, as build 139: a file's words are translated through a slot snapshot with threshold-based materialization (M13) | Made | carries row 39; never one instance with two numberings |
| 4 | Keep `mint`? | dropped; `intern` is the one call | Accepted | every implementation answered `mint` as `intern` |
| 5 | What the answers keep | the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`): application/execute (M2; execute decision 20); no answer dictionary here | Accepted | move, don't redesign (mechanisms.md M2, REVERT: the code's way); the store's `AnswerRows` holds cells only (store decision 9) |
| 6 | The private layout of both values | the parked one-buffer form with one incoming hash, membership probe and insert on miss; rehash resident ids on growth | Accepted | same lookups as build 139, fewer allocations, Send + Sync; the gate judges it |
| 7 | Text read and width | File reads beyond count yield empty. Capture skips NULL and exact absent id, refuses invalid width or bounds before reading, skips invalid UTF-8 and accepts valid empty text. Other indexed run reads assert in range. U6 applies the packed ordinary-insert check to file and run words; reserve keeps its checked insertion. IDs are u32 and the exclusive count is u64. | Settled | U6; packed finish.rs:471 checks ordinary insertion and reader.rs:34 checks reserve. |
| 8 | Prepared words at worker open | Freeze the call dictionary after binding, seed each worker by copying slots with their ordinary membership. | Accepted | Owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades.md §4. |
| 9 | Test dependencies | Symbols exposes no features or test code. Its tests exercise its own implementations with local inputs and private LocalWords. It imports no other crate’s tests. | Accepted | D8, owner: "crates should be self contained". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| tests for `share`/`seeded`, reserved words across freeze and layer, the scope of `TextId`, Send + Sync, the private layout | builder (bead ryo-fmx3.1.13.23.5.6) | missing at build 139; tests.tsv lists each as new |
| §4.6 coverage | gate | TypeScript and Rust ten-worker cells hold build 139; cross-file rules beyond prototype project tables are unmeasured. Worker dictionary layers (L8) and shared constant tables are outside §4. |
| whether anything at build 139 still compares main's `Name` by hash | none | not checked |
| perf rows 13, 21, 22, 39 | gate | quoted from perf-gains.tsv; not re-measured here |
