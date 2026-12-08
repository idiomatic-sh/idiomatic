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
│       ├── history.rs
│       ├── intern.rs
│       └── lookup.rs
├── src/
│   ├── history.rs
│   ├── intern.rs
│   ├── lib.rs
│   ├── lookup.rs
│   ├── history/
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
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
    ├── fit.rs
    ├── support.rs
    ├── fixtures/
    │   └── intern/
    │       ├── dagster/
    │       │   ├── case.toml
    │       │   └── words.bin
    │       ├── django/
    │       │   ├── case.toml
    │       │   └── words.bin
    │       ├── ruff/
    │       │   ├── case.toml
    │       │   └── words.bin
    │       └── vscode/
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
The test-only `support/intern/builder.rs` restores that state for the package contract and all three replay cases.

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `history` (private) | Snapshot membership pages, traversal state and visibility bounds. | Publish entries, split full pages and retain collision chains and each worker’s visible ID bounds. |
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
target. Keep its warm-up and equality checks. All three service replays restore the same crate-owned
capture of real input spellings, initial base and worker slots, and returned IDs.
Time the ordered intern calls and contiguous hit interval. Verify returned IDs and the spelling at each assigned ID after timing. The separate snapshot contract derives pre-insert misses from those IDs and checks both workers and their frozen views.

Each `benches/suites/` file implements `ReplayCase` for its production service. Run public contract
and allocation cases as ordinary `#[test]` functions under their respective Cargo targets. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the roles and isolation rules.
Each capture manifest pins its actual input and expected answers. From the crate directory,
`cargo bench --locked --offline --bench performance` replays three Django workloads, verifies their
results, then runs all 16 growth checks at 256 and 1,024 words. Use `-- --case symbols.lookup` for
one replay or `-- --sample-count 3` for growth alone. The private history service owns the derived
`symbols.snapshot` workload. It forks the observed starting vocabulary into two workers, replays
the 11,075 recorded intern calls in each, and retains views every 512 calls. A gap-free ID
sequence independently predicts 431 first-insert misses per worker. Verification checks both
workers’ IDs, bytes, and lookup answers from every retained prefix outside the measured interval.
The sibling schedule is a constructed use of the original input and recorded ID oracle.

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
| seeded | a worker with an independent write suffix, shared immutable seed slots and unchanged IDs; its base is empty |
| reserved word | a number whose text reads back but which `intern` of the same text never returns (the absent word, an unresolved name) |
| id past the count | a `TextId` at or above the dictionary's `count()`; `text` of it answers the empty text (facts/service.rs:225-226, :256) |
| closed workers | the cross-file workers, seeded from the coordinator's `share()` |
| word cache | the caller-side map from a file's word numbers to the run's (`ryo_table::WordMap`) |
| build 139 | the perf branch tip, commit 2a207464c, the baseline every gate compares against |
| NF | a gate cell's measured noise floor (nf139) |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | hashbrown =0.17.1, rustc-hash =2.1.3; dev: dhat =0.3.3 (the allocation test's counter, ledger L2), divan =0.1.21, instrumentation and ryo_replay for the package replay | operators, plan, programs, the screen, execute, project, lint, outbound/language, the language crates (through `ryo_language`) | step for computed-word streams; inlined cell reads |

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
/// Open an independent worker sharing immutable seed slots, IDs and reserved marks. Its base is empty.
pub fn seeded(words: &FrozenDictionary) -> Dictionary;
/// Share immutable backing, including reserved slots, without copying spelling bytes; detach on mutation.
pub fn share(dictionary: &Dictionary) -> FrozenDictionary;
/// The frozen base this dictionary reads below its count; `base().count()` is a file's base count.
pub fn base(dictionary: &Dictionary) -> &FrozenDictionary;
/// Restore the layer’s base. A file layer retains its frozen base. A seeded worker returns to its empty base.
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

A new worker retains its immutable prefix and allocates its packed suffix on its first write.
The suffix owns its first global ID. Ordinary and reserved writes use that same origin,
and published snapshots read it from the same immutable segment. Clearing a worker with
exclusive buffers resets their origin to the end of the original file prefix.
The suffix stores adjacent byte boundaries as 16-bit offsets until one outgrows that width,
then widens them losslessly. A published view keeps the original byte addresses.
The first share caches a strong view on the current suffix, including when several readers share
the same worker concurrently. Sharing it again returns the same body. The writer releases its
cache on clear, freeze, drop or its first subsequent write. That write opens a fresh suffix.
An independently held view keeps its original IDs and bytes until its last reader releases it.

Each segment indexes ordinary spellings by their existing hash. A four-byte bucket holds the local ID
and byte length in one byte each, and the spelling's start in two bytes. An ordinary spelling that exceeds one of those widths promotes the index. A full compact
index also promotes when its next doubling would exceed the 256 local IDs it can represent.
Rehashing a compact entry reads the spelling from the entry’s stored byte address and length.
Clearing an exclusively held segment reuses its allocated index. A wide bucket holds the full local
ID and either an exact encoding of up to eight spelling bytes or the start of the longer spelling.
Both forms compare the length and original byte content, including embedded zeros. The widest lengths
use the ID's full byte range. Reserved spellings keep their ID and stay outside the index, including
during promotion. The public ID range and byte representation are independent of the bucket widths.

A worker that starts from one packed segment may add a second packed segment with multiple ordinary IDs.
Together these segments form a fixed seed. Descendants reuse both original indexes directly, including after
a sibling publishes. Other multiword tails join the fragmented history once, when an edited child first
publishes. That child can continue writing the new pages. Later children inherit the sealed membership at
the parent's exclusive ID limit and create independent page writers. A singleton tail has one continuing writer.

Fragmented histories share pages of up to 16 hash/ID entries. Each page stores eight entries inline and allocates the second eight on its ninth insertion. The publisher initializes
each occupied slot once. A view accepts only IDs below its own exclusive end and the bound inherited on each path.
The first child can append metadata in place. A sibling keeps the common prefix and starts its
own index. Before appending a spelling, the worker searches both indexes, preserving its first
ordinary ID. Splitting a full page or writing an inherited page copies the affected path. Earlier
views cannot see later words, and their page metadata holds no later spelling buffers.

A lookup consults at most two original packed seed segments, at most two fragmented membership indexes, the newest packed
segment and the writable suffix. Within each fragmented index, a 64-bit hash selects at most
16 four-bit branches and one page. A page follows at most 16 entries. Distinct spellings with
identical full hashes require exact byte comparisons. Each appended collision record shares the
visible prefix with earlier snapshots. Dropping a long collision chain takes constant stack space. Reserved slots
stay readable by ID and never enter membership. A known ID uses ordered segment bounds and
the byte range stored for its slot. See the [snapshot evidence and limits](build-notes.md#fragmented-snapshot-index).

The signed public listing, including the permitted constructor paths, is [api.txt](api.txt).

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SYMBOLS-01 | `intern` of the same text MUST give the same number every time in one dictionary, until that dictionary is cleared. | tests `a_file_text_is_coded_after_the_base_words_once`, `the_last_file_words_are_forgotten` |
| REQ-SYMBOLS-02 | A seeded dictionary MUST number the seed's words as the seed does, so workers seeded from the same words agree and the coordinator re-numbers only what a worker added. | tests `a_base_text_keeps_its_base_code`, `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded` |
| REQ-SYMBOLS-03 | layer.base().same(original) MUST be Shared, and numbers below the base's count MUST be the base's words in every layer over it. | tests `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `two_layers_give_one_id_to_different_own_texts` |
| REQ-SYMBOLS-04 | A reserved word MUST never equal an ordinary text's number, through `freeze`, `layer`, `share` and `seeded`. | tests `a_reserved_word_stays_reserved_across_freeze_and_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded`, `reserved_empty_text_differs_from_interned_empty_text` |
| REQ-SYMBOLS-05 | `find` MUST NOT add; `text` of an id at or above `count()` MUST answer the empty text (facts/service.rs:225-226, :256). | tests `find_never_adds`, `text_at_or_above_count_is_the_empty_text` |
| REQ-SYMBOLS-06 | No vector, map, `Rc`, `Arc` or offset MUST appear in a signature; the layout MUST NOT be reachable from outside. | doctest `the_layout_cannot_be_reached`; `checks/check-plain.py`; the listing check |
| REQ-SYMBOLS-07 | For each target/load group preserve the post-bind, post-screen frozen seed, including reserved slots. Share immutable coordinator spelling backing and keep subsequent writes in independent worker suffixes. | share address identity and worker isolation test; §8 peak heap and G1 |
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
execute.scan.clear clears the file-name table. The worker run keeps its seed and cached IDs across files because this operation clears the file layer only. Clearing the seeded run explicitly forgets its seed.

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

In package qualification, each named operation must take at most 2% more time per element at 4N than at N
in all fourteen candidate comparisons. Run the independent frozen-reference checks in the same session.
[Package qualification](build-notes.md#compare-package-growth-in-one-session)

The [symbols performance evidence and gates](qa.md#performance-evidence-and-gates) specify the five workload instruction comparisons, allocator and CPU limits, twelve-workload output identity, and the shared preparation and translation checks.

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
| 2 | How workers share it | each worker owns its write suffix and shares immutable declared slots at their original IDs; its empty base preserves the seeded clear behavior (M12) | Accepted | Decision 8 preserves prepared worker IDs across files (upgrades.md §4); REQ-SYMBOLS-07 requires shared backing |
| 3 | One dictionary for languages and the run, or two | two, as build 139: a file's words are translated through a slot snapshot with threshold-based materialization (M13) | Made | carries row 39; never one instance with two numberings |
| 4 | Keep `mint`? | dropped; `intern` is the one call | Accepted | every implementation answered `mint` as `intern` |
| 5 | What the answers keep | the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`): application/execute (M2; execute decision 20); no answer dictionary here | Accepted | move, don't redesign (mechanisms.md M2, REVERT: the code's way); the store's `AnswerRows` holds cells only (store decision 9) |
| 6 | The private layout of both values | the parked one-buffer form with one incoming hash, membership probe and insert on miss; rehash resident ids on growth | Accepted | same lookups as build 139, fewer allocations, Send + Sync; the gate judges it |
| 7 | Text read and width | File reads beyond count yield empty. Capture skips NULL and exact absent id, refuses invalid width or bounds before reading, skips invalid UTF-8 and accepts valid empty text. Other indexed run reads assert in range. U6 applies the packed ordinary-insert check to file and run words; reserve keeps its checked insertion. IDs are u32 and the exclusive count is u64. | Settled | U6; packed finish.rs:471 checks ordinary insertion and reader.rs:34 checks reserve. |
| 8 | Prepared words at worker open | Freeze the call dictionary after binding, seed each worker by sharing immutable slots with their ordinary membership and reserved marks. | Accepted | Owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades.md §4. |
| 9 | Test dependencies | Symbols exposes no features or test code. Its tests exercise its own implementations with local inputs and private LocalWords. It imports no other crate’s tests. | Accepted | D8, owner: "crates should be self contained". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| tests for `share`/`seeded`, reserved words across freeze and layer, the scope of `TextId`, Send + Sync, the private layout | builder (bead ryo-fmx3.1.13.23.5.6) | missing at build 139; tests.tsv lists each as new |
| §4.6 coverage | gate | TypeScript and Rust ten-worker cells hold build 139; cross-file rules beyond prototype project tables are unmeasured. Worker dictionary layers (L8) and shared constant tables are outside §4. |
| whether anything at build 139 still compares main's `Name` by hash | none | not checked |
| perf rows 13, 21, 22, 39 | gate | quoted from perf-gains.tsv; not re-measured here |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
