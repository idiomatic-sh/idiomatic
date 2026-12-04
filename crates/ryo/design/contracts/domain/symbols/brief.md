# Build domain/symbols

BEAD: ryo-fmx3.1.13.23.5.6            WORKTREE: /workspaces/ryo-build/symbols
BRANCH: claude/ryo-tree-symbols            PR BASE: claude/ryo-tree-table
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-symbols      (package idiomatic-sh-ryo-symbols, library ryo_symbols)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.6 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.7 | the spec this build follows (spec.md section 0) | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | - |

## 1. Inputs

Names used on this page: `$SHEETS` = `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts` (the contracts
   folder),
`$E` = `/workspaces/ryo-poc-evidence/next` (the evidence repository), `$TAG` = the integrator's `price-line-run.py` tag
(gate-nocopy.md G1). Paths in moves.tsv are in `/workspaces/idiomatic-public-benchmark` at the named revision; read them
   with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`.

What you build: The run's text dictionary: every distinct text (a name, a string) gets one dense number (`TextId`), and
   a number gives its text back, so rules compare numbers instead of strings. It is two concepts, `Lookup` (read:
   `count`, `find`, `text`) and `Intern` (add: `intern`, `reserve`), implemented on two values: `FrozenDictionary`
   (read-only, Send + Sync, `Clone` shares) and `Dictionary` (a frozen base plus its own texts). Build 139 keeps two
   kinds of dictionary and both are made of these values: a worker's run dictionary, seeded with the declared words
   (`Dictionary::seeded`), and a file's words, a `Dictionary` layered over its language's `FrozenDictionary`
   (`FrozenDictionary::layer`), cleared per file. Callers are every language, operators' `prepare`, plan, programs'
   `bind`, the screen, execute, project and lint; each takes `&impl Lookup`, `&mut impl Intern` or a concrete value,
   lent per call. The crate has no service and no `new`: nothing is injected, and it takes no measuring kit.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes |
| tests.tsv | every test that must pass |
| sheet.md | the evidence: build 139 and main quotes, the Files list (section 5t) |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

- Your dependencies are the generated stubs (BUILD.md section 3 step 3). Ryo crates imported: none. Outside crates: `hashbrown`
  =0.17.1, `rustc-hash` =2.1.3 (build 139's workspace pins). Dev only: `dhat` =0.3.3 (the allocation
  test's counter, build 139's), `divan` =0.1.21.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exit 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`, clippy `-D warnings` | Builder (item 9) (against stubs) |
| S2 | Public interface equals api.txt | 48 listing lines match and the downstream contract test passes | `cargo public-api -sss` through `checks/listing-diff.py ryo_symbols`, then B2’s root_contract | Builder (item 9) (against stubs) |
| S3 | Every tests.tsv test passes | all pass, none ignored; against stubs a stub `todo!()` failure is listed STUB-GAP | the 21 rows of tests.tsv, nextest and doc tests | Builder; Integrator for the full run (stubs; at join) |
| S4 | Checklist A to N all PASS | every applicable line PASS | section 4 | Builder and Integrator per row (before done; at join) |
| S5 | Findings identical to build 139 | identical (BUILD.md section 2, "Same answers") | the 12 workloads and the identity step of `short-check.sh` | Integrator after the domain layer joins, gate (per layer) |
| S6 | Instructions in ryo_symbols (G1) | no more than +0.2% against build 139 when the crate is at least 1% of build 139's total on that bench; a smaller crate is judged inside the total (gate-nocopy.md:13, :68) | Callgrind exclusive Ir by crate on fastapi, dagster, hono, ripgrep, root, median of 3 passes | Integrator (`PRICE_BY_CRATE=1`, item 9) (at join, gate) |
| S7 | Program total instructions (G1) | no more than +0.2% (gate-nocopy.md:13, step 4) | the `totals` line of both traces, same five workloads | Integrator, gate (gate) |
| S8 | Allocator calls (G3) | no more than build 139 +0.5% per workload (gate-nocopy.md:15, :94) | Callgrind calls into the allocator, same five workloads | Integrator (`price-malloc-calls.py`), gate (gate) |
| S9 | Bar cells: one-worker CPU, ten-worker wall, peak heap at one and ten workers on the eight benches and the Tastemaker replay | `median(new) <= median(b139) x (1 + NF)` per cell (gate-outcome.md:40-41); values and floors in the table below | gate-window.py, three passes per arm in one quiet window | gate (bead .27) (gate) |
| S10 | Per-step landing gate | n/a | none: the crate has no per-step point | - |
| S11 | Shared prepared set (§4) | fastapi bindings 412 at six shards, six/one Ir within G1, prep 0.351 CPU-s; equal requirement programs at one and ten workers | ten-worker wall, CPU and heap beyond NF on measured workloads; TypeScript and Rust hold build 139 | gate |

A miss on any performance row is a perf bead on this crate.

Bar cells this crate answers for (gate-outcome.md table :171-226 for the build 139 values, "Noise floors measured"
   :279-345 for
NF; build 139 is re-measured in the gate's window, these figures are for orientation):

| Bench | CPU, one worker (cpu1) | NF | Wall, ten workers (wall10) | NF | Heap, one worker (heap1) | NF | Heap, ten workers (heap10) | NF |
|---|---|---|---|---|---|---|---|---|
| fastapi | 1.990 CPU-s | 1.67% | 807.1 ms | 3.95% | 240.0 MiB | 0.00% | 704.8 MiB | 0.52% |
| Django | 8.195 CPU-s | 1.30% | 1,898.9 ms | 1.90% | 386.1 MiB | 0.00% | 1,411.6 MiB | 1.18% |
| pandas | 10.260 CPU-s | 1.85% | 2,141.9 ms | 2.58% | 361.3 MiB | 0.00% | 1,337.6 MiB | 0.07% |
| dagster | 18.167 CPU-s | 0.75% | 4,385.3 ms | 1.15% | 419.3 MiB | 0.00% | 1,492.5 MiB | 0.19% |
| hono | 0.749 CPU-s | 1.55% | 189.6 ms | 5.32% | 94.2 MiB | 0.00% | 305.9 MiB | 1.98% |
| vite | 1.327 CPU-s | 0.49% | 328.7 ms | 10.55% | 97.6 MiB | 0.00% | 330.8 MiB | 1.24% |
| ripgrep | 0.394 CPU-s | 1.64% | 117.7 ms | 8.84% | 95.5 MiB | 0.00% | 285.4 MiB | 1.50% |
| clap | 0.462 CPU-s | 2.34% | 129.2 ms | 16.36% | 67.9 MiB | 0.00% | 249.5 MiB | 0.20% |
| Tastemaker replay (`tm --tm-batch`) | floor only | measured before the gate (gate-outcome.md:124-126) | floor only | same | floor only | same | floor only | same |

Rule for every cell: no cell worse than build 139 beyond that cell's measured noise floor; build 139 re-measured in the
   same
window, medians of three passes, NF from nf139 (gate-outcome.md:40-55). A replay cell without its floor gives no
   verdict.

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row for `Cargo.toml`):
   - `[package]` name `idiomatic-sh-ryo-symbols`; `[lib]` name `ryo_symbols`; an empty `[workspace]` table while you
     build
     against the stubs, build 139's lock beside it, resolved offline.
   - `[dependencies]`: `hashbrown = "=0.17.1"`, `rustc-hash = "=2.1.3"`. No Ryo crate.
   - `[dev-dependencies]`: `dhat = "=0.3.3"` (build 139's allocation counter, workspace Cargo.toml:40),
     `divan = "=0.1.21"`. No Ryo crate.
   - `[[test]] name = "allocations"` (path `tests/allocations.rs`); `[[bench]] name = "performance"`, `harness = false`.
   - Features: none.
   The src tree to create (sheet.md 5t):

   ```text
   crates/ryo/crates/domain/idiomatic-sh-ryo-symbols/
   ├── Cargo.toml               # the manifest: dependencies and features as item 1
   ├── README.md                     # the sheet's Owns sentence
   ├── LICENSE                       # copied from 2a207464c:crates/ryo/crates/language/LICENSE
   ├── benches/performance.rs        # divan, harness = false (item 7)
   ├── tests/public_api.rs           # root_contract compiles downstream calls against the built library
   ├── tests/allocations.rs          # dhat::Alloc as #[global_allocator]; one test alone in its process
   └── src/                     # the crate's code
       ├── lib.rs                    # mod lookup; mod intern; the flat pub use of the nine root names
       ├── lookup.rs                 # pub mod interface; pub mod service; pub mod types; pub mod frozen_dictionary; #[cfg(test)] mod service_test;
       ├── lookup/              # the `lookup` concept's files
       │   ├── interface.rs          # pub trait Lookup { count, find, text }
       │   ├── service.rs            # impl Lookup for FrozenDictionary; impl Lookup for Dictionary
       │   ├── service_test.rs       # the Lookup cases, run against both values
       │   ├── {text_id,text_count,text_bytes}.rs  # declare each value module
       │   ├── {text_id,text_count,text_bytes}/value.rs  # private scalar storage and conversions
       │   ├── types.rs              # TextId, TextBytes, TextCount, TextLookup, BodyMatch
       │   ├── frozen_dictionary.rs  # pub mod value; #[cfg(test)] mod value_test;
       │   └── frozen_dictionary/ # the `frozen_dictionary` concept's files
       │       ├── value.rs          # pub struct FrozenDictionary: layer, same; Clone, Default; the compile_fail doctest
       │       └── value_test.rs     # same: Shared for clones, Separate for equal freezes; Send + Sync assertion
       ├── intern.rs                 # pub mod interface; pub mod service; pub mod dictionary; #[cfg(test)] mod service_test;
       └── intern/              # the `intern` concept's files
           ├── interface.rs          # pub trait Intern: Lookup { intern, reserve, intern_all }
           ├── service.rs            # impl Intern for Dictionary
           ├── service_test.rs       # one text one id; reserve never found by intern; low ids equal across layers
           ├── dictionary.rs         # pub mod value; #[cfg(test)] mod value_test;
           └── dictionary/      # the `dictionary` concept's files
               ├── value.rs          # pub struct Dictionary: base, clear, freeze, seeded, share
               └── value_test.rs     # clear voids own ids; freeze and share/seeded keep reserved words; Send assertion
   ```

   No `constants.rs` (the width is `u32` in the newtypes), no `errors.rs` (no failure), no `fixtures.rs` (a caller's
   fixture is the real value: `FrozenDictionary::default().layer()` and a few interns). The layout
      (`hashbrown::HashTable`,
   the byte buffer) is private to the two `value.rs` files.

2. MOVE THE CODE (moves.tsv, 46 rows)
   Counts by kind: 1 copied, 6 signature, 33 rewritten, 3 from-branch and 3 left-behind = 46.

   `lookup/` (reading)

   | Source (rev:path:lines) | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | 2a207464c:language/src/domain/facts/types.rs:176-202 | lookup/frozen_dictionary/value.rs | rewritten | `BaseWords(Arc<BaseSet>)` renamed `FrozenDictionary` (Send + Sync, Clone shares, Default empty); the body becomes row 18's `Texts` + `HashTable<u32>` (decision 6); `BaseSet.fixed`, `WordsEngine`, `WordSet`, `InternedText` and `added` are not kept |
   | 2a207464c:language/src/domain/facts/types.rs:234-252 | lookup/frozen_dictionary/value.rs | rewritten | the body becomes row 18's `Texts` + `HashTable<u32>` (decision 6); `BaseSet.fixed`, `WordsEngine`, `WordSet`, `InternedText` and `added` are not kept |
   | 2a207464c:language/src/domain/facts/service.rs:119-138 | lookup/frozen_dictionary/value.rs | signature | `file_words(&BaseWords)` becomes `FrozenDictionary::layer(&self) -> Dictionary` |
   | 2a207464c:language/src/domain/facts/service.rs:179-199 | lookup/frozen_dictionary/value.rs | signature | `base_changed(words, &mut Option<BaseWords>) -> bool` becomes `FrozenDictionary::same(&self, &FrozenDictionary) -> BodyMatch`, public (the translating caller asks once per qualifying slot bind, M13); the caller keeps the previous base |
   | 2a207464c:language/src/domain/facts/service.rs:201-223 | lookup/service.rs | signature | `words_end` becomes `Lookup::count(&self) -> TextCount` |
   | 2a207464c:language/src/domain/facts/service.rs:225-258 | lookup/service.rs | signature | `text(words, CellWord) -> NameText` becomes `Lookup::text(&self, TextId) -> TextBytes`; `text` of an id at or above `count()` answers the empty text (facts/service.rs:225-226, :256) |
   | 2a207464c:executor/src/finish.rs:379-381 | lookup/service.rs | rewritten | Indexed run callers assert id < count; capture checks and refuses (decision 7) |
   | b4210de05c:engine/benches/vec/finish.rs:457-464 | lookup/service.rs | from-branch | `word_hash` and `lookup_word` become `Lookup::find(&self, TextBytes) -> TextLookup { Found(TextId), Missing }` |
   | (new) | lookup/types.rs | rewritten | `TextId`, `TextBytes<'a>`, `TextCount`, `TextLookup { Found(TextId), Missing }`, `BodyMatch { Shared, Separate }` |
   | (new) | lookup/interface.rs | rewritten | `pub trait Lookup { count, find, text }`, not sealed, no default bodies |
   | (new) | lookup.rs, lookup/frozen_dictionary.rs | rewritten (2 rows) | module files: `mod` lines only |
   | (new) | lookup/service_test.rs | rewritten | the Lookup cases, run against both values |
   | (new) | lookup/frozen_dictionary/value_test.rs | rewritten | `same`: Shared for clones, Separate for equal freezes; Send + Sync assertion |

   `intern/` (adding)

   | Source (rev:path:lines) | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | 2a207464c:language/src/domain/facts/types.rs:204-232 | intern/dictionary/value.rs | rewritten | `FileWords` renamed `Dictionary` (a frozen base plus additions, Send); the body becomes row 18's `Texts` + `HashTable<u32>` (decision 6); `BaseSet.fixed`, `WordsEngine`, `WordSet`, `InternedText` and `added` are not kept |
   | 2a207464c:language/src/domain/facts/service.rs:15-28 | intern/service.rs | rewritten | the body becomes row 18's `Texts` + `HashTable<u32>` (decision 6); `BaseSet.fixed`, `WordsEngine`, `WordSet`, `InternedText` and `added` are not kept |
   | 2a207464c:language/src/domain/facts/service.rs:78-82 | intern/dictionary/value.rs | rewritten | contributes only the `freeze` step (`FrozenDictionary`); the fixed-name interning (36-77) is outbound/language's `NumberedWalk::new` |
   | 2a207464c:language/src/domain/facts/service.rs:140-157 | intern/dictionary/value.rs | signature | `clear_words` becomes `Dictionary::clear(&mut self)` |
   | 2a207464c:language/src/domain/facts/service.rs:159-177 | intern/dictionary/value.rs | rewritten | `base_count` becomes `Dictionary::base(&self) -> &FrozenDictionary`, public (the translating caller reads `base().count()`, M13) |
   | 2a207464c:language/src/domain/facts/service.rs:260-280 | intern/service.rs | signature | `intern(words, NameText) -> CellWord` becomes `Intern::intern(&mut self, TextBytes) -> TextId` |
   | 2a207464c:executor/src/finish.rs:360-369 | intern/service.rs | rewritten | Hash incoming bytes once; probe membership, reuse hash for insertion on miss, rehash resident ids on growth. |
   | 2a207464c:executor/src/reader.rs:33-41 | intern/service.rs | rewritten | the hand pushes of the absent word and each unresolved name, outside the hash index, become `Intern::reserve` (text reads back, `intern` never finds it) |
   | 2a207464c:executor/src/finish/population.rs:12-35 | intern/dictionary/value.rs | rewritten | `SharedWords`, `share_words`, `install` become `Dictionary::share(&self) -> FrozenDictionary` (every word in order, each marked interned or reserved, `self` kept) and `Dictionary::seeded(&FrozenDictionary) -> Dictionary` (a copy under the same numbers, reserved kept reserved, base empty); their callers (closed_workers.rs:249, :267) are cross_file's |
   | b4210de05c:engine/benches/vec/finish.rs:365-400,411-412 | intern/dictionary/value.rs | from-branch | `Texts`: one byte buffer plus offsets and a `HashTable<u32>`: the private layout of both values (parked, no branch) |
   | b4210de05c:engine/benches/vec/finish.rs:466-475 | intern/service.rs | from-branch | Insert with saved incoming hash. |
   | (new) | intern/interface.rs | rewritten | Intern offers intern, reserve and ordered fallible intern_all. |
   | (new) | intern.rs, intern/dictionary.rs | rewritten (2 rows) | module files: `mod` lines only |
   | (new; restates 2a207464c:language/src/domain/facts/service_test.rs) | intern/service_test.rs | rewritten | the six rows not about fixed words, restated against `Dictionary`/`FrozenDictionary`; the four fixed-word rows stay in outbound/language |
   | (new) | intern/dictionary/value_test.rs | rewritten | clear voids own ids; freeze keeps reserved words reserved; Send assertion |

   Crate root and outside src

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | (new) | src/lib.rs | rewritten | `mod lookup; mod intern;` and the flat `pub use` of api.txt's nine root names |
   | (new) | Cargo.toml | rewritten | as item 1 |
   | (new) | README.md | rewritten | the sheet's Owns sentence |
   | 2a207464c:crates/ryo/crates/language/LICENSE | LICENSE | copied | link to ../../../../../LICENSE (outbound/language owns the source row) |
   | (new) | tests/allocations.rs | rewritten | the allocation binary: `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;`, read by `dhat::HeapStats::get().total_blocks` under `dhat::Profiler::builder().testing().build()`, one test alone in its process: `intern_allocations_independent_of_n` |
   | (new) | benches/performance.rs | rewritten | Twelve scalar and value operations plus the streamed case, N and 4N. |
   | (new) | tests/public_api.rs | rewritten | Register root_contract as a test. Exercise every root name and all trait bounds listed in tests.tsv against the real crate, with distinct ordinary and reserved examples. |
   | (new) | src/lookup/{text_id,text_count,text_bytes}.rs and each value.rs | rewritten (6 rows) | Declare each value with private storage, standard conversions and integer const constructors. |

   LEFT BEHIND (3 rows; none of it is written here)

   | Source | Where it goes and why |
   |---|---|
   | 2a207464c:executor/src/finish.rs:299-354 | `Run`'s dictionary fields `texts`, `ids` become `Dictionary`'s private layout; `lower_symbols` to domain/operators; `kind_sym`, `field_sym`, `link_sym`, `base_word_sym` (the translation cache, kept by the crate that translates a lent column, M13), `public_word_ids`, `empty`, `absent_word`, `unresolved_words` to application/execute; `paths` to the crate that numbers files; `answer_words` to application/execute's `ryo_execute::AnswerWords` (M2; execute decision 20) |
   | 2a207464c:executor/src/finish.rs:357-359 | `Run::links`: three intern calls made by application/execute |
   | 2a207464c:executor/src/finish.rs:370-378 | `Run::lower_symbol`: the lower function's cache, domain/operators |

   Also not here: the translation `packet.rs:107-120` (its caller's, M13) and `reader.rs` `public_words`/`symbol`
      (execute).

3. MATCH THE PUBLIC INTERFACE (api.txt, 48 lines)
   All 48 are USE CASES; PORTS 0; FACTORIES 0; NO LONGER PUBLIC: none (nothing in the crate is `pub(crate)` from the
      listing).

   | Group | Items |
   |---|---|
   | Concept traits (2 traits, 6 methods) | `Lookup { count, find, text }`, `Intern: Lookup { intern, reserve, intern_all }` |
   | Values (two dictionaries and two integer constructors, 9 methods) | `FrozenDictionary::{layer, same}`; `Dictionary::{base, clear, freeze, seeded, share}` |
   | Impls (11) | six scalar conversions; `Clone`, `Default` for `FrozenDictionary`; `Intern for Dictionary`; `Lookup for FrozenDictionary`; `Lookup for Dictionary` |
   | Types (5 types, 4 variants) | `TextId`, `TextBytes<'a>`, `TextCount`, `TextLookup::{Found(TextId), Missing}`, `BodyMatch::{Shared, Separate}` |
   | Root re-exports (9) | `Dictionary`, `Intern`, `FrozenDictionary`, `Lookup`, `BodyMatch`, `TextBytes`, `TextCount`, `TextId`, `TextLookup` |

   Behaviour the listing does not show:

   - `seeded(words)` builds an own dictionary holding every word of `words` in order under the same number, each
     reserved
     word reserved (the tip's `install`); its base is the empty `FrozenDictionary`.
   - `share(&self)` retains immutable spellings and ordinary membership; subsequent mutation detaches shared backing.
     Compare nonempty spelling addresses across share and price peak heap while closed workers run.
   - Intern empty then checked fixed names in order, freeze, and open independent fact and named layers per reader.
     Clear both at language.walk.clear. Fixed places resolve to the ordinary intern ids after clear.

   - `FrozenDictionary` is Send + Sync and its Clone shares, never copies; `Dictionary` is Send. A compile-time
     assertion
     holds both (tests.tsv).
   - At combined count u32::MAX an ordinary hit succeeds. Refuse a new slot before any mutation.
     File reads beyond count yield empty. A reserved-only spelling reads back even when ordinary find returns Missing.

   Decisions this build follows:
   - DECISIONS.md 3.2 (mechanisms.md M12): each worker's dictionary is seeded (`Dictionary::seeded`), no frozen base
     under it.
   - After a fill, first bind of a nonempty symbol column in a slot takes one relation snapshot. Refresh base ids on
     identity change, extend only the file's own suffix, and clear that prefix between files. Keep reserved mappings.
     Earlier slots retain their snapshots; empty and nonsymbol fills intern nothing. Translate a column on first read.

   - DECISIONS.md 3.4: no `mint`.
   - DECISIONS.md 3.5 (M2): the answers' words are build 139's `answer::Words`, now `ryo_execute::AnswerWords`
     (application/execute; execute decision 20); no answer dictionary here.
   - Decision 7: capture skips NULL and exact absent, checks symbol width and bounds, refuses unbound capture text,
     skips invalid UTF-8 and accepts valid empty. Formerly indexed run reads assert in range. For capture, keep the
     subject in an immutable shared snapshot during slot insertion (T1); price detachment and peak heap at G1/G3.
   - Independent computed words enter intern_all once per step. Emit each id directly; preserve the assigned prefix
     on the first error. T2's render adapter lends separate provider, file and run state once per step; the scalar
     language render and output remain ordered. Count one adapter crossing and check allocations for N and 4N rows.
   - DECISIONS.md 3.6 and pick 8: both values keep the parked one-buffer layout (the `b4210de05c` `Texts`).
   Must NOT be public: the layout (`BaseSet`, `WordsEngine`, `WordSet`, `InternedText`, the byte buffer, the hash
      table);
   any item not on api.txt (`mint`, `lowered`, `hash`, `TextHash`).

4. WIRE ITS DEPENDENCIES (no flags)
   a) Constructors and factories

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | none (FACTORIES: none) | - | - |
   | `FrozenDictionary::default()`, `FrozenDictionary::layer(&self)`, `Dictionary::seeded(&FrozenDictionary)`, `Dictionary::share(&self)`, `Dictionary::freeze(self)` (value calls, not services) | the words they copy, layer or freeze; no collaborator, no `I: Instruments` | execute (freeze call-level words before spread; seeded at open), outbound/language (`layer`, `freeze`, `clear`), cross_file (`share`, `seeded`), programs' load (`freeze`) |

   Callers take `&impl Lookup` / `&mut impl Intern` as generic parameters or name the two concrete values; never `dyn`.
   b) This crate never builds or reaches for: a store, a scheduler, a clock, a timer, another crate's service, a global
      or
      `static`, a singleton, a lock, `Rc`. It has no service, so nothing is held; a `Dictionary` is lent per call
      (`&mut Dictionary`) and never kept by the callee (PATTERN.md section 7).
   c) No config flags: no cargo feature, no environment read, no mode or boolean argument that picks an algorithm, no
      `cfg`
      switch (only `#[cfg(test)]` on test modules). Build 139 had no flag in this code (spec.md section 9, "No flags"
      table). The swappable part instead: the dictionary's layout (a per-file arena, a frozen base with
      a
         layer
      per worker), already swappable because callers take `&impl Lookup` / `&mut impl Intern` and both shapes are on the
      listing (`seeded` and `layer`), so the caller picks one (levers.md L8: one crate, no line changes).
   d) Measuring: no point in this crate; the callers place the points. Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 21 rows)
   Counts: 0 carried, 6 restated, 15 new = 21. (One new row, `reserved_empty_text_differs_from_interned_empty_text`,
   proves the reserved absent word of executor `reader.rs:33-36`; application/screen restates build 139's screen
   test under its own name.) The four fixed-word rows of the language's `facts/service_test.rs` stay in
   outbound/language with `fixed`.

   | What it proves | Tests (file under src/ unless stated) |
   |---|---|
   | Numbering: one text one id, base ids kept | `a_base_text_keeps_its_base_code`, `a_file_text_is_coded_after_the_base_words_once`, `word_zero_is_the_empty_text`, `the_base_texts_follow_the_fixed_names` (intern/service_test.rs, restated) |
   | Reading back | `a_file_word_reads_back_as_its_text` (lookup/service_test.rs, restated) |
   | Clearing a file's words | `the_last_file_words_are_forgotten` (restated), `clear_gives_a_voided_id_to_another_text` (new) (intern/dictionary/value_test.rs) |
   | Reserved words | `reserved_empty_text_differs_from_interned_empty_text` (intern/service_test.rs), `a_reserved_word_stays_reserved_across_freeze_and_layer`, `a_reserved_word_stays_reserved_across_share_and_seeded` (intern/dictionary/value_test.rs) |
   | Scope of `TextId` across layers | `numbers_below_the_frozen_count_are_the_same_in_every_layer`, `two_layers_give_one_id_to_different_own_texts` (intern/service_test.rs) |
   | Identity, not content | `same_is_shared_for_clones_and_separate_for_equal_freezes` (lookup/frozen_dictionary/value_test.rs) |
   | Past the count, find is pure | `text_at_or_above_count_is_the_empty_text`, `find_never_adds` (lookup/service_test.rs) |
   | Thread safety and private layout | `frozen_is_send_and_sync_dictionary_is_send` (value_test.rs, compile-time), `the_layout_cannot_be_reached` (compile_fail doctest in lookup/frozen_dictionary/value.rs) |
   | Append boundary, stream errors, downstream interface | capacity_checked_before_append, stream_keeps_prefix_on_error, root_contract (tests.tsv) |
   | Allocations independent of N | `intern_allocations_independent_of_n` (tests/allocations.rs, alone in its process under `dhat::Alloc`: prebuild 4N distinct variable-width words, warm entry and byte capacities, clear, then replay the same N or 4N prefix, which makes 0 allocator calls; `find`, `text`, `count` make 0) |

6. PROFILE
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** `Intern` and `Lookup` perform unmetered token work (`intern`,
      `find`,
         `text`, `count`): no point. The value calls that do real work once per worker, file or phase (`seeded`,
            `share`,
         `freeze`, `clear`, `layer`) are made by services that hold the kit, and a point at that call site measures that
            span:
         `execute.open.seeded`, `language.open.layer`, `language.walk.clear`, `cross_file.share`,
         `programs.load`, `language.vocabulary.freeze` (application/execute/spec.md section 9, 11-project.md,
            12-language.md).
         A kit in `Dictionary` would put a type parameter on the one value every language, operators' `prepare`,
            programs'
         `bind` and the screen are lent per call. Below the callers' points `ryo_symbols` is measured out of process by
            crate
         (Callgrind `CRATE ryo_symbols`, allocator calls).
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell or per token; measured out of process by crate
         `Intern::intern` (`Run::sym`, the language's `intern`): none: per-token
         `Intern::reserve` (the absent word, each unresolved name): none: per-token
         `Lookup::find` (the one probe, never adds): none: per-token
         `Lookup::text` (a number's text back): none: per-cell
         `Lookup::count`: none: per-token
   SWAPPABLE PARTS: the dictionary's layout (a per-file arena, a frozen base with a layer per worker): already
      swappable,
         callers take `&impl Lookup` / `&mut impl Intern` and both shapes are on the listing (`seeded` and `layer`)
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the public values (`FrozenDictionary::default`,
         `Dictionary::seeded`, `FrozenDictionary::layer`): one bench per method of `Intern` (`intern`, `reserve`,
         `intern_all`) and
            `Lookup`
         (`count`, `find`, `text`) and per value call (`layer`, `same`, `base`, `clear`, `freeze`, `seeded`, `share`),
            over N
         and 4N words, each printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   MAY IMPORT: nothing in [dependencies]; dev only: dhat (the allocation counter), divan
   DONE WHEN: I8, I9, I10

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 21 (live): a literal glob's answer reused per interned text; 57.226 -> 36.237 CPU-s | `TextId` dense from zero, one text one id within the worker's seeded dictionary, never cleared: what operators' answer pages index (`id / 512`) | `TextId`, `Intern::intern`, `Dictionary::seeded` |
   | 22 (live): symbol tests bound once per distinct text; set-ups 557,238 -> 24,973, regex calls 325.3 M -> 8.7 M | the same property of `TextId` | `TextId`, `Lookup::find` |
   | 39 (live): text cells to symbol ids through a word cache; django 16.29 -> 13.93 CPU-s, native_get 229.2 M -> 12.5 M calls | build 139's translation kept (M13): the caller translates a lent Symbol column through the word cache, reading `base().count()` and asking `same` once per qualifying slot bind | `Dictionary::base`, `FrozenDictionary::same`, `BodyMatch`, `Lookup::count`/`text`, `Intern::intern` |
   | 13 (upgrades.md §4) | execute freezes the call dictionary after binding selected languages, before spread; open copies frozen ids and ordinary membership into each worker | Dictionary::freeze, Dictionary::seeded |

   Lookup cost to hold: a lookup hashes once (FxBuildHasher, as `Run::sym`) and probes one table in a seeded dictionary,
      two
   in a file's layer (as `facts::intern`).
   M2 keeps execute's AnswerWords beside each Rows answer. §4 shares preparation per call and language;
   M12 retains the private worker copy. M13 retains independent language words and first-read column translation.

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $E/build/one-engine/scripts/price-root-split.py $TAG` for fastapi, dagster, hono, ripgrep, root (item 9) | Integrator |
   | G1 total, G3 | the same traces: `price-root-split.py` TOTAL line; `python3 $E/build/one-engine/scripts/price-malloc-calls.py $TAG $p` per workload | Integrator, gate |
   | Bar cells | `gate-window.py gate<rev> b139=$R new=<images>@<rev>` then `gate-compare.py gate<rev>` (gate-outcome.md:76-78) | gate |
   | Allocations independent of N | `cargo nextest run -p idiomatic-sh-ryo-symbols --test allocations` | Integrator |
   | Growth per method | `cargo bench -p idiomatic-sh-ryo-symbols --bench performance -- --sample-count 3` | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's `benches/performance.rs` (divan, every method at N and 4N, Asymptote lock `performance/symbols`) | each call is no slower and grows no worse than linearly | `cargo bench -p idiomatic-sh-ryo-symbols --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent per bench; the lock holds | Builder compiles it (`cargo check --all-targets`); Integrator runs it |
   | Python provider fillers bench (`languages/python/benchmarks/provider/performance/fillers/bench.rs:61`) | it calls `Dictionary::clear` in place of `facts::clear_words`, measuring the same thing (sheet.md section 8) | run by the languages' integrator line (languages/brief.md) | builds against this listing, same measure | Integrator |
   | Ruff, Oxlint, Clippy parity | every rule gives the reference linter's answers (the dictionary numbers every text a rule compares) | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `three-scores.py gate<rev>` (benchmarks/brief.md) | same PASS, FAIL, DEFERRED counts as build 139; SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | Integrator, gate |
   | 12-workload findings | findings identical to build 139 | `bash $E/build/ports/short-check.sh <rev>` | every step PASS, exit 0 | Integrator after the domain layer, gate |
   | Bar-table window (`window-nine.sh`: quiet-nine, startup-nine) | the cpu1, wall10, heap1, heap10 cells above | `for r in 1 2 3; do bash $E/build/codex/lane.sh window bash $E/build/tm-int/scripts/window-nine.sh gate<rev>r$r "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"; done` | every cell at build 139 or better beyond its NF | gate |
   | Price line by crate (Callgrind) | G1 for `ryo_symbols` and the total, G3 | item 9 INTEGRATOR `PRICE_BY_CRATE=1` line; `price-malloc-calls.py` | within +0.2% / +0.5% | Integrator, gate |
   | Allocation test | a file's words allocate per buffer growth, not per word | `cargo nextest run -p idiomatic-sh-ryo-symbols` (tests/allocations.rs) | `intern_allocations_independent_of_n` passes | Integrator |

   The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) exercise the crate end to end; no benchmark names the run
      dictionary.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-symbols` | the crate entry, package idiomatic-sh-ryo-symbols, library ryo_symbols (`idiomatic.arch/crate`, tm-entries.md:99) |
   | `domain-symbols` | the domain spec placement, `contracts = []`, `item-trait = []` (`idiomatic.arch/domain@0.1.0`, tm-entries.md:100) |
   | `internal-package-allowlist` | for symbols' Cargo.toml, `allowed-packages = []` (no Ryo crate, dev-dependencies included; tm-entries.md:101) |
   | `static-domain-interfaces`, `no-cell-copies` | workspace rules that hold this crate |
   | `instruments-composed-at-edge`, `no-local-timing`, `service-takes-instruments` | profiling rules; `service-takes-instruments` holds with nothing to check (tm-entries.md:679) |

## 4. Checklist

   | Line | This crate's pass condition | How to verify | Who |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | `grep -n '^# \(USE CASES\|PORTS\|FACTORIES\|NO LONGER PUBLIC\)' $SHEETS/domain/symbols/api.txt` shows the four in order | Builder |
   | A2 | one trait per concept, named for its directory | `Lookup` in src/lookup/interface.rs, `Intern` in src/intern/interface.rs | Builder |
   | A3 | each port declared by its user | n/a: no port | - |
   | A4 | everything to implement a port is public | n/a: no port | - |
   | A5 | everything else private, with a reason | NO LONGER PUBLIC is none: listing-diff prints nothing and no listed item is `pub(crate)` | Builder |
   | A6 | one factory per adapter, only edges call factories | n/a: no factory | - |
   | A7 | built public API equals api.txt line for line | B2 listing diff and downstream root_contract pass | Builder |
   | B1 | no public `Option` | listing-diff clean (api.txt passes check-plain.py); `TextLookup` in place of `Option` | Builder |
   | B2 | no bare primitives in public signatures | listing-diff clean; private scalar fields with standard conversions | Builder |
   | B3 | one definition per concept | listing-diff clean (check-types.py passes for api.txt) | Builder |
   | B4 | every enum lists its variants, every struct its fields | listing-diff clean | Builder |
   | B5 | no layout word in a signature | `cargo public-api` output holds no `Vec`, map, `Rc`, `Arc`, offset or `ids` | Builder |
   | C1 | long-lived dependencies injected through `new` | n/a: no service, nothing long-lived held | - |
   | C2 | no method takes or returns a store type | n/a: no store type anywhere in the crate | - |
   | C3 | methods take only what they act on | each call takes the text or id it acts on (api.txt:45-60) | Builder |
   | C4 | injected types generic; one environment trait past three dependencies | n/a: no service, no injected type | - |
   | C5 | `dyn` only where crossed once per call or file, never on a domain trait | `grep -rn 'dyn ' src` prints nothing | Builder |
   | C6 | only edges name concrete implementations | names no concrete collaborator (no Ryo dependency) | Builder |
   | C7 | a fixture can implement each use case in a few lines; a test drives the crate | the fixture is the real value (`FrozenDictionary::default().layer()`); tests.tsv rows run through it | Builder |
   | D1 | spec matches namespace (`domain`) | tm-entries.md:100 `idiomatic.arch/domain@0.1.0` | Integrator (`tm check`) |
   | D2 | every file a concept directory plus a primitive name | `find src -name '*.rs'` equals item 1's tree | Builder |
   | D3 | each concept one trait in interface.rs, implemented in service.rs, no I/O | src/lookup and src/intern each hold interface.rs + service.rs; `grep -rn 'std::fs\|std::io' src` prints nothing | Builder |
   | D4 | no file over the length rule, no catch-all names | Integrator's `tm check` prints no finding under the crate | Integrator |
   | D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | Cargo.toml `[dependencies]` holds hashbrown and rustc-hash only; sheet IMPORTS: none | Builder; Integrator `cargo tree` |
   | E1 | no open row in tm-entries.md section 5.15 | every row for symbols is FIXED (tm-entries.md section 5.15) | Builder (read) |
   | E2 | `crate-symbols` and its spec entry exist at the new path | tm-entries.md:99-100 | Builder (read) |
   | E3 | any rule hard-coding an old path has its new version | no rule of this crate hard-codes an old path (item 7) | Builder (read) |
   | E4 | new rules relied on are drafted | `static-domain-interfaces`, `no-cell-copies` drafted in tm-entries.md (no fixtures feature here) | Builder (read) |
   | F1 | every live gain names a listing item that keeps it | item 6 table: rows 13, 21, 22, 39 | Builder |
   | F2 | hot data stays in the store; no per-cell crossing or `dyn` | `FrozenDictionary` Clone shares; concrete values inline; nothing owned crosses | Builder |
   | F3 | allocation and crossing tests where the crate touches hot data | `intern_allocations_independent_of_n` (tests.tsv allocation row) | Builder writes, Integrator runs |
   | F4 | PERF names the gate cells, the bar-cell rule, G1 +0.2%, every improvement | Success table and bar-cell table above | Builder (read) |
   | G1 | every benchmark reaching this crate still builds and measures the same | item 7: the Python fillers bench calls `Dictionary::clear` | Integrator |
   | G2 | stderr keys and tracing events the gate reads still produced | n/a: OWNS none; the crate produces no stderr key or event | - |
   | H1 | "Owns" is one thing | sheet.md:17 "The text dictionary: one dense number per distinct text, read both ways." | Builder (read) |
   | H2 | each perf lever changeable inside this crate alone | the layout is private to the two value.rs files (sheet.md section 7, Aim 3) | Builder |
   | I1 | no open choice; every DONE WHEN line a command | `python3 $SHEETS/checks/check-workorders.py $SHEETS \| grep domain/symbols` prints nothing | Builder |
   | I2 | moves.tsv covers every file; sources real | every one of the 46 rows done as item 2; copy LICENSE; outbound/language owns its source | Builder |
   | I3 | tests.tsv carries every old test or says why | item 5: 21 rows present (item 9 MISSING loop) | Builder |
   | I4 | every DONE WHEN command runs as written with its expected result | item 9: `$SHEETS`, `$E`, `$TAG` defined at the top | Builder |
   | I5 | contracts still compile together | the crate builds against the stub workspace with `-Dwarnings` (item 9) | Builder |
   | J1 | quoted signatures match the code at their revision | read each moves.tsv source at its revision before moving | Builder |
   | J2 | ledger has no trait without a fate | ledger.tsv rows for `BaseWords`, `FileWords`, `Run` items have fates (check-ledger.py passes) | Builder (read) |
   | J3 | the summary matches the listing | spec.md section 5 against the built listing | Builder (read) |
   | K1 | dataflow.dot nodes match the listing | dataflow.dot:341-345 | Builder (read) |
   | K2 | dataflow.py passes | `python3 $SHEETS/checks/dataflow.py $SHEETS` prints no line for symbols | Integrator |
   | K3 | the composition probe type-checks | `idiomatic-sh-ryo-probe` cold check, 0 errors 0 warnings (stub-workspace.py) | Integrator |
   | L1 | no language concept | `python3 $SHEETS/checks/leaks.py $SHEETS` prints no line for symbols; no language name in src | Builder |
   | L2 | no linter or rule concept | same `leaks.py` run | Builder |
   | L3 | every relation, kind, word named comes from a language | the crate names no word (texts of any family intern alike) | Builder |
   | L4 | benchmark packs only under tools/ and languages/*/benchmarks/ | the crate reads no pack (`leaks.py`, `check-graph.py`) | Builder |
   | M1 | a new semantic relation family needs no contract change | texts of any family intern alike | Builder (read) |
   | M2 | nothing assumes a parser fills a relation | nothing names the parser | Builder (read) |
   | M3 | repository-wide answers can reach rules | `share`/`seeded` carry the run's words across workers | Builder (read) |
   | M4 | a whole-program phase first could be added | no method assumes the per-file phase | Builder (read) |
   | M5 | nothing semantic folded or dropped | nothing folded (case folding is not here) | Builder (read) |
   | N1 | wall time (P1) in the crate's profile | PROFILE DONE WHEN: `benchmark-collector profile` then `profiling.py outputs` prints nothing | Integrator |
   | N2 | CPU time (P2) in the crate's profile | same commands | Integrator |
   | N3 | phase clocks | n/a: no phase clock in this crate (profiling.md section 3 P3 `n`) | - |
   | N4 | start-up | n/a: not a start-up owner | - |
   | N5 | warm and one edit | n/a: does not own them | - |
   | N6 | CPU samples (P6) by crate | `profiling.py outputs /tmp/ryo_symbols-profile --crate ryo_symbols` prints nothing | Integrator |
   | N7 | off-CPU per point | n/a: no point (crossed per token) | - |
   | N8 | call time per point | n/a: no point | - |
   | N9 | latency distribution per point | n/a: no point | - |
   | N10 | thread utilisation | n/a: runs no workers | - |
   | N11 | start-up by crate (P12) | `profiling.py outputs` prints no MISSING line for ryo_symbols | Integrator |
   | N12 | instructions (P13) within +0.2% (G1); the `PRICE_BY_CRATE=1` command carried | item 9 INTEGRATOR price line | Integrator |
   | N13 | inclusive instructions (P14) | `profiling.py outputs` (no point rows owed) | Integrator |
   | N14 | simulated cache misses (P15) | `profiling.py outputs` | Integrator |
   | N15 | branch mispredictions (P16) | `profiling.py outputs` | Integrator |
   | N16 | hardware counters (P17), or `unsupported` | `profiling.py outputs` | Integrator |
   | N17 | peak RSS (P18) | `profiling.py outputs` (the profile runs the crate's bench) | Integrator |
   | N18 | peak heap (P19) | `profiling.py outputs` | Integrator |
   | N19 | heap at peak by crate (P20) | `profiling.py outputs` | Integrator |
   | N20 | allocator calls (P21), G3 +0.5% | `profiling.py outputs`; `price-malloc-calls.py` | Integrator |
   | N21 | allocated bytes (P22) | `profiling.py outputs` | Integrator |
   | N22 | allocations independent of N (P23) | tests.tsv names `intern_allocations_independent_of_n` in tests/allocations.rs | Builder writes, Integrator runs |
   | N23 | cell crossings | n/a: touches no cell | - |
   | N24 | retained bytes | n/a: keeps no answers past the run | - |
   | N25 | page faults (P26) | `profiling.py outputs` (bench) | Integrator |
   | N26 | context switches (P27) | `profiling.py outputs` (bench) | Integrator |
   | N27 | CPU migrations (P28) | `profiling.py outputs` (bench) | Integrator |
   | N28 | system calls by crate, 0 for domain | `profiling.py outputs` (NO_IO lists it: 0) | Integrator |
   | N29 | file bytes by crate, 0 for no I/O | `profiling.py outputs` (0) | Integrator |
   | N30 | kept-store size | n/a: keeps no records | - |
   | N31 | session counters | n/a: feeds no session counter | - |
   | N32 | node counters | n/a: counts no node runs | - |
   | N33 | rows in and out per point | n/a: makes no rows at a point | - |
   | N34 | outcomes per point | n/a: no point | - |
   | N35 | growth: N and 4N, three measures, Asymptote lock | BENCH line; `cargo bench ... --sample-count 3` prints the three per bench | Builder writes, Integrator runs |
   | N36 | micro-bench covers every public method | benches/performance.rs has one bench per method of `Intern`, `Lookup` and per value call (13 including intern_all) | Builder |
   | N37 | per-rule compile and case times | n/a: compiles no rules | - |
   | N38 | binary size by crate (P39) | `profiling.py outputs` | Integrator |
   | N39 | compile time by crate (P40) | `profiling.py outputs` | Integrator |
   | N40 | tool: clock | n/a: no point drives a slot | - |
   | N41 | tool: allocations | n/a: no point | - |
   | N42 | tool: counts; `<crate>_enters_every_point` | n/a: no point, so no such test owed | - |
   | N43 | tool: trace | n/a: no point | - |
   | N44 | tool: instructions | n/a: no point | - |
   | N45 | tool: samples | n/a: no point | - |
   | N46 | tool: heap | n/a: no point | - |
   | N47 | tool: hardware | n/a: no point | - |
   | N48 | run counters only through the kit | n/a: reads no run counter (OWNS none) | - |
   | N49 | every crossed constructor takes the kit | n/a: no service and no constructor of one (api.txt:91-92) | - |
   | N50 | typed points enum | n/a: POINTS none, so no `SymbolsPoint`; no `PointName(` in src | - |
   | N51 | no point in a per-cell, per-row, per-element or per-token loop | NOT MEASURED AT A POINT lines in item 6; `grep -rn 'ryo_measure' src` prints nothing | Builder |
   | N52 | every part worth swapping injected | SWAPPABLE PARTS equals spec.md section 9 | Builder (read) |
   | N53 | only edges pick the tools | `grep -rn 'ryo_profile\|profile_tools' .` in the crate prints nothing | Builder |
   | N54 | zero cost off | the crate composes nothing; G1, G4, G5 on the images | Integrator, gate |
   | N55 | per-step point landing-gate line | n/a: no per-step point | - |
   | N56 | brief has its PROFILE item with every label and DONE WHEN | `python3 $SHEETS/checks/profiling.py static domain/symbols` prints nothing | Builder |
   | N57 | a crate taking the kit names `measure` in IMPORTS and MAY IMPORT | n/a: takes no kit and does not depend on measure | - |
   | N58 | no withdrawn profiling design | `profiling.py static` silent | Builder |
   | N59 | the crate appears in every per-crate measure | `profiling.py outputs` prints no `MISSING <measure> ryo_symbols` | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | listing diff empty and real-crate root_contract passes |
| B3 | every test that reaches no stub body passes | `cargo nextest run -p idiomatic-sh-ryo-symbols --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | the doc tests pass | `cargo test --doc -p idiomatic-sh-ryo-symbols --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()`, and build-notes.md lists it by name as STUB-GAP |
| B5 | every tests.tsv test name is in the crate | see B5 below | prints nothing |
| B6 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-symbols --all-targets -- -D warnings` | passes |
| B7 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static domain/symbols` | prints nothing |

```bash
# B1: the crate compiles with every warning as an error.
RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-symbols --all-targets --all-features --offline
# B2: the public interface equals api.txt.
cargo public-api -p idiomatic-sh-ryo-symbols -sss > /tmp/ryo_symbols.api \
  && python3 $C/checks/listing-diff.py ryo_symbols /tmp/ryo_symbols.api
cargo test -p idiomatic-sh-ryo-symbols --test public_api root_contract -- --exact
# B5: compare manifest names against the test harness and the private-layout compile_fail doctest.
bash -eu -s -- "$C" <<'SYMBOL_CASES'
C=$1
pkg=idiomatic-sh-ryo-symbols
cargo test -p "$pkg" --tests -- --list > /tmp/ryo_symbols.tests
cargo test -p "$pkg" --doc -- --list > /tmp/ryo_symbols.docs
while IFS=$'\t' read -r rev source name dest fate proof; do
  if [ "$name" = the_layout_cannot_be_reached ]; then
    line=$(awk '/the_layout_cannot_be_reached/{seen=1;next} seen && /```compile_fail/{print NR;exit}' "$dest")
    test -n "$line"
    grep -F "lookup/frozen_dictionary/value.rs -" /tmp/ryo_symbols.docs | grep -F "(line $line)" >/dev/null
  else
    grep -Eq "(^|::)${name}: test$" /tmp/ryo_symbols.tests
  fi
done < <(tail -n +3 "$C/domain/symbols/tests.tsv")
SYMBOL_CASES

```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo nextest run -p idiomatic-sh-ryo-symbols` | passes |
| I2 | the doc tests pass | `cargo test --doc -p idiomatic-sh-ryo-symbols` | passes |
| I3 | the crate depends on exactly the listed crates | `cargo tree -p idiomatic-sh-ryo-symbols -e normal --depth 1` | lists hashbrown and rustc-hash only |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && tm check)` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-symbols |
| I5 | no old name or forbidden word remains in the crate tree | see I5 below | prints nothing |
| I6 | instructions within +0.2% of build 139 (gate G1) | see I6 below | prints a CRATE ryo_symbols line within +0.2% when baseline share is at least 1%, otherwise below floor; TOTAL within +0.2% on every project |
| I7 | allocator calls within +0.5% of build 139 (gate G3) | see I7 below | prints MALLOC delta no more than +0.5% on each and no BREACH line |
| I8 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-symbols --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I9 | the crate appears in every per-crate measure | see I9 below | exits 0 and writes /tmp/ryo_symbols-profile/by-crate.json |
| I10 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_symbols-profile --crate ryo_symbols` | prints nothing |

```bash
# I5: no old name or forbidden word remains in the crate tree.
git grep -n -E '\b(BaseWords|FileWords|SharedWords)\b' -- ':(glob)crates/ryo/crates/domain/idiomatic-sh-ryo-symbols/src/**/*.rs'
# I6: instructions within +0.2% of build 139 (gate G1).
for p in fastapi dagster hono ripgrep root; \
  do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py $TAG || echo "BREACH $p"; done
# I7: allocator calls within +0.5% of build 139 (gate G3).
for p in fastapi dagster hono ripgrep root; do python3 $S/price-malloc-calls.py $TAG $p || echo "BREACH $p"; done
# I9: the crate appears in every per-crate measure.
benchmark-collector profile crate:ryo_symbols --by-crate --observers all --out /tmp/ryo_symbols-profile
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Add `mint`, `lowered`, `hash`, `TextHash` or any item not on api.txt. |
| Seal `Lookup` or `Intern`; give either a default body or a `dyn` use. |
| Answer `Option` anywhere. |
| Panic in `text` for an id at or above `count()`; it answers the empty text. |
| Give a worker's run dictionary a frozen base under it (M12: `seeded` copies, its base is empty). |
| Make one `Dictionary` both a file's words and the run's. |
| Remove a contract. |
| Time, count or trace anything; import `ryo_measure` or `ryo_profile` anywhere; build a kit or a tool. |
| Put a point inside a per-cell, per-row, per-element or per-token loop. |
| Touch any file outside this crate's folder and the files moves.tsv names; write build 139's `answer::Words` anywhere (application/execute's `AnswerWords`). |
