# domain/symbols

The evidence for the symbols crate: what main and build 139 have, every quoted line the listing comes from, and why each
line of `api.txt` has its shape. spec.md states what the crate is; this sheet is where each fact comes from.

STATUS: drafted and reviewed; not agreed by the owner. Bead ryo-fmx3.1.13.23.4.4.
Domain pattern: two concepts, `lookup/` (`Lookup`) and `intern/` (`Intern`), each an interface and its service, with
`FrozenDictionary` and `Dictionary` as values implementing them (section 5d). The run's number is `TextId`
(decision 1); the language's `fixed` is place + 1 in the file's own words (section 5).
Findings of the adversarial review are in `adversarial-review.md`; of the re-review in `review.md`.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, B133 = f0219b3b3. Parked: b4210de05c, fae1469dd7, 89d13a19ee.
Every quote is one line, two spaces, `@rev:path:line`; all were re-checked with `git show "REV:PATH" | sed -n 'Np'`
(section 11 gives the count). "X" below is `crates/ryo/crates/executor/src` at TIP.

## 1. Owns

The text dictionary: one dense number per distinct text, read both ways. The crate's values serve a worker's run words
and a file's words alike, as build 139's `Run` words and `FileWords` do (mechanisms.md M12, M13). Case folding, the
language-code tables, the reserved words' bookkeeping, file paths and the answers' words are other crates' and leave the
dictionary; see 5, "What leaves".

## 2. On main (f4ae3bd802)

**There is no run dictionary on main.** A name is a number only inside one file, and crosses files by hash.

- Within a file: `ryo_language::domain::symbols` (the per-file name table; 21 public items, 16 functions and 5 types,
  `service.rs` and `types.rs`). A symbol is a place in the file's bytes plus a hash, or a "derived" text kept beside
  the file's names:

  ```rust
  /// The struct `Symbols` at main, quoted as the source of the listing line this section explains.
  pub struct Symbols(SymbolsEngine);  @f4ae3bd802:crates/ryo/crates/language/src/domain/symbols/types.rs:31
  /// The fn `intern_derived` at main, quoted as the source of the listing line this section explains.
  pub fn intern_derived(symbols: &mut Symbols, source: ByteSlice<'_>, text: NameText<'_>) -> Symbol {  @f4ae3bd802:crates/ryo/crates/language/src/domain/symbols/service.rs:256
  /// The fn `find_symbol` at main, quoted as the source of the listing line this section explains.
  pub fn find_symbol(  @f4ae3bd802:crates/ryo/crates/language/src/domain/symbols/service.rs:149
  /// The fn `vocabulary_symbol` at main, quoted as the source of the listing line this section explains.
  pub fn vocabulary_symbol(  @f4ae3bd802:crates/ryo/crates/language/src/domain/symbols/service.rs:313
  /// The struct `Symbol` at main, quoted as the source of the listing line this section explains.
  pub struct Symbol(pub u32);  @f4ae3bd802:crates/ryo/crates/relations/src/domain/terms/types.rs:76
  /// The struct `ByteSlice` at main, quoted as the source of the listing line this section explains.
  pub struct ByteSlice<'a>(pub &'a [u8]);  @f4ae3bd802:crates/ryo/crates/language/src/domain/symbols/types.rs:142
  ```

- Across files: a name is `Name { hash, place }`, equal by hash alone (after a spelling-collision check), its text in
  the source file's bytes or in the arena of the worker that made it:

  ```rust
  /// The struct `Name` at main, quoted as the source of the listing line this section explains.
  pub struct Name {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:118
  /// The struct `WorkerNumber` at main, quoted as the source of the listing line this section explains.
  pub struct WorkerNumber(pub u32);  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:78
  /// The enum `Origin` at main, quoted as the source of the listing line this section explains.
  pub enum Origin {  @f4ae3bd802:crates/ryo/crates/relations/src/domain/relations/types.rs:85
  /// The fn `check_spellings` at main, quoted as the source of the listing line this section explains.
  pub(crate) fn check_spellings<'a>(  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/spelling/service.rs:20
  ```

- What operators were handed: three text methods on `Resources` (identical at B133: `git diff --stat f4ae3bd802
  f0219b3b3` over the two files is empty), and the borrowed `Texts`:

  ```rust
  /// The trait `Resources` at main, quoted as the source of the listing line this section explains.
  pub trait Resources {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:142
      /// The fn `texts` at main, quoted as the source of the listing line this section explains.
      fn texts(&self) -> Texts<'_>;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:144
      /// The fn `intern` at main, quoted as the source of the listing line this section explains.
      fn intern(&mut self, text: CellText<'_>) -> Value;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:146
      /// The fn `mint` at main, quoted as the source of the listing line this section explains.
      fn mint(&mut self, text: CellText<'_>) -> Value;  @f4ae3bd802:crates/ryo/crates/operators/src/domain/physical_plan/types.rs:148
  /// The struct `Texts` at main, quoted as the source of the listing line this section explains.
  pub struct Texts<'a> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/table_texts/types.rs:45
  /// The fn `symbol_text` at main, quoted as the source of the listing line this section explains.
  pub fn symbol_text<'a>(texts: &Texts<'a>, symbol: Symbol) -> Option<TextView<'a>> {  @f4ae3bd802:crates/ryo/crates/operators/src/domain/table_texts/service.rs:16
  ```

- Implemented by three types, and in all three `intern` and `mint` do the same thing (the fixture only records which
  was called):

  ```rust
  impl Resources for PassResources<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:296
          self.mint(text)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:306
  impl Resources for PhaseResources<'_> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service/inputs/service.rs:67
          self.mint(text)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/project_pass/service/inputs/service.rs:77
  impl Resources for TextResources {  @f4ae3bd802:crates/ryo/crates/operators/src/inbound/use_cases/run/fixtures.rs:268
  ```

- Callers: 9 kernel call sites in operators (`extend`, `ordered_walk`, `render`, `scan_bound`, `text_map`; by
  `git grep -n "\.mint(\|resources\.intern("`); `Texts` is named in 59 files (operators 32, execution_domain 7,
  execution_runtime 6, query_language 6, execution 3, values 2, core 1, sdk 1, cli tests 1).
- Proof: `table_texts` has 4 `#[test]` (`service_test.rs` 1 over a case table; `derived_texts/value_test.rs` 3:
  `a_name_reads_as_its_text`, `a_file_reads_as_its_path`, `a_number_has_no_text`). The per-file table has 2 `#[test]`
  over 13 case functions (`service_test.rs`, `service_test/storage_test.rs`); they are the language's, not this crate's.
- Tastemaker: no entry names a run dictionary. The SDK spec re-exports the per-file items (`Symbols`,
  `intern_derived`, `vocabulary_symbol`, `text_of`, `ByteSlice`) at `crates/ryo/tastemaker.toml:134`.

## 3. On the perf branch (2a207464c)

The run dictionary exists, as fields and methods of the executor's `Run` (one struct, 35 public fields), per worker,
built on `Rc` and therefore not sendable:

```rust
/// The struct `Run` at build 139, quoted as the source of the listing line this section explains.
pub struct Run {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:301
    /// The member `texts` at build 139, quoted with its type because the listing carries it.
    pub texts: Vec<Rc<[u8]>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:308
    /// The member `ids` at build 139, quoted with its type because the listing carries it.
    pub ids: FxHashMap<Rc<[u8]>, u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:309
    /// The member `lower_symbols` at build 139, quoted with its type because the listing carries it.
    pub lower_symbols: FxHashMap<u32, u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:313
    /// The member `kind_sym` at build 139, quoted with its type because the listing carries it.
    pub kind_sym: Vec<u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:317
    /// The member `field_sym` at build 139, quoted with its type because the listing carries it.
    pub field_sym: Vec<u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:318
    /// The member `paths` at build 139, quoted with its type because the listing carries it.
    pub paths: std::sync::Arc<Vec<String>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:321
    /// The member `answer_words` at build 139, quoted with its type because the listing carries it.
    pub answer_words: Option<std::sync::Arc<std::sync::RwLock<answer::Words>>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:322
    /// The member `empty` at build 139, quoted with its type because the listing carries it.
    pub empty: u32,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:323
    /// The member `absent_word` at build 139, quoted with its type because the listing carries it.
    pub absent_word: Option<u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:325
    /// The member `unresolved_words` at build 139, quoted with its type because the listing carries it.
    pub unresolved_words: Vec<u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:327
    /// The member `link_sym` at build 139, quoted with its type because the listing carries it.
    pub link_sym: [u32; 3],  @2a207464c:crates/ryo/crates/executor/src/finish.rs:335
    /// The member `fact_word_base` at build 139, quoted with its type because the listing carries it.
    pub fact_word_base: Option<ryo_language::domain::facts::types::BaseWords>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:351
    /// The member `base_word_sym` at build 139, quoted with its type because the listing carries it.
    pub base_word_sym: Vec<u32>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:352
    /// The member `public_word_ids` at build 139, quoted with its type because the listing carries it.
    pub public_word_ids: Rc<FxHashMap<u32, u32>>,  @2a207464c:crates/ryo/crates/executor/src/finish.rs:353
    /// The fn `links` at build 139, quoted as the source of the listing line this section explains.
    pub fn links(&mut self) {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:357
    /// The fn `sym` at build 139, quoted as the source of the listing line this section explains.
    pub fn sym(&mut self, t: &[u8]) -> u32 {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:360
    /// The fn `lower_symbol` at build 139, quoted as the source of the listing line this section explains.
    pub fn lower_symbol(&mut self, symbol: u32) -> u32 {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:370
    /// The fn `text` at build 139, quoted as the source of the listing line this section explains.
    pub fn text(&self, s: u32) -> &[u8] {  @2a207464c:crates/ryo/crates/executor/src/finish.rs:379
```

Beside it, in three files:

```rust
/// The struct `SharedWords` at build 139, quoted as the source of the listing line this section explains.
pub struct SharedWords<'a>(Vec<(&'a [u8], bool)>);  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:12
    /// The fn `share_words` at build 139, quoted as the source of the listing line this section explains.
    pub fn share_words(&self) -> SharedWords<'_> {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:15
    /// The fn `install` at build 139, quoted as the source of the listing line this section explains.
    pub fn install(&self, run: &mut super::Run) {  @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:25
/// The struct `Words` at build 139, quoted as the source of the listing line this section explains.
pub struct Words {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:18
    /// The fn `symbol` at build 139, quoted as the source of the listing line this section explains.
    pub fn symbol(&mut self, run: &Run, id: u32) -> Result<&Arc<str>, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:269
    /// The fn `path` at build 139, quoted as the source of the listing line this section explains.
    pub fn path(&mut self, text: &str) -> Result<u32, crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:281
/// The fn `public_words` at build 139, quoted as the source of the listing line this section explains.
pub fn public_words(run: &mut Run, reasons: &[l::UnknownName]) -> HashMap<u32, u32> {  @2a207464c:crates/ryo/crates/executor/src/reader.rs:31
/// The fn `symbol` at build 139, quoted as the source of the listing line this section explains.
pub fn symbol(run: &mut Run, unknown: &HashMap<u32, u32>, symbols: &l::Symbols, bytes: &[u8], word: l::Symbol) -> u32 {  @2a207464c:crates/ryo/crates/executor/src/reader.rs:52
```

That is **25 public items** for the concept in the executor (13 fields, 4 methods of `Run`; 3 in `population.rs`;
`answer::Words` and its 2 methods; 2 functions in `reader.rs`).

**A second dictionary of the same shape, in the language crate** (new on the tip; absent on main), already frozen and
shared: the run's base words behind an `Arc`, and one file's words coded after them.

```rust
/// The struct `BaseWords` at build 139, quoted as the source of the listing line this section explains.
pub struct BaseWords(pub(crate) Arc<BaseSet>);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:193
/// The struct `FileWords` at build 139, quoted as the source of the listing line this section explains.
pub struct FileWords(pub(crate) WordsEngine);  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:223
/// The fn `base_words` at build 139, quoted as the source of the listing line this section explains.
pub fn base_words(fixed: CheckedNames<'_>, texts: &[NameText<'_>]) -> BaseWords {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:56
/// The fn `fixed` at build 139, quoted as the source of the listing line this section explains.
pub fn fixed(words: &FileWords, word: FixedWord) -> CellWord {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:110
/// The fn `file_words` at build 139, quoted as the source of the listing line this section explains.
pub fn file_words(base: &BaseWords) -> FileWords {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:133
/// The fn `clear_words` at build 139, quoted as the source of the listing line this section explains.
pub fn clear_words(words: &mut FileWords) {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:154
/// The fn `base_count` at build 139, quoted as the source of the listing line this section explains.
pub fn base_count(words: &FileWords) -> CellWord {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:175
/// The fn `base_changed` at build 139, quoted as the source of the listing line this section explains.
pub fn base_changed(words: &FileWords, previous: &mut Option<BaseWords>) -> bool {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:193
/// The fn `words_end` at build 139, quoted as the source of the listing line this section explains.
pub fn words_end(words: &FileWords) -> CellWord {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:217
/// The fn `text` at build 139, quoted as the source of the listing line this section explains.
pub fn text(words: &FileWords, cell: CellWord) -> NameText<'_> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:240
/// The fn `intern` at build 139, quoted as the source of the listing line this section explains.
pub fn intern(words: &mut FileWords, text: NameText<'_>) -> CellWord {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:274
```

11 public items. `FileWords` is re-exported by the SDK to language authors (`pub use ryo::languages::FileWords`,
tip `sdk/api.txt:132`); every language's fills take `&mut FileWords`.

**How a name travels today, per file to run-wide.** (1) A language fills a column with `CellWord` codes from its
`FileWords`: codes below `base_count` are the shared base, the rest the file's own. (2) When the executor binds a
symbol column of that file, it translates the base once per `BaseWords` (identity by `Arc::ptr_eq` in
`base_changed`) and the file's own words one by one, each through `Run::sym`:

```rust
                    if l::facts::base_changed(words, &mut run.fact_word_base) {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:108
                            .map(|id| run.sym(l::facts::text(words, CellWord(id)).0.as_bytes()))  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:110
                    own.extend((next..end).map(|id| run.sym(l::facts::text(words, CellWord(id)).0.as_bytes())));  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:116
```

(3) A name read through the per-file `Symbols` goes through `reader::symbol` (text, then `Run::sym`; a name with no
text gets a reserved word). (4) Kernels intern computed texts directly, per row, for example

```rust
                        row.push(u64::from(run.sym(&t)));  @2a207464c:crates/ryo/crates/executor/src/finish.rs:2361
```

(5) Words cross workers in one place, the cross-file ("closed") workers, by copying every word into each worker:

```rust
    let words = world.run.share_words();  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:249
        words.install(&mut run);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:267
```

(6) Words that outlive the worker go through the lock-guarded `answer::Words` (only the words a kept answer names).

- Callers (by `git grep`, TIP, all under `X` unless said): `.sym(` on 37 lines in 14 files; `.text(` of the run on
  24 lines; `share_words` 1 caller, `install` 1; `absent_word` 20 lines in 10 files; `.kind_sym` 13 lines in 9 files;
  `.field_sym` 9 in 8; `.link_sym` 5 in 3; `public_word_ids` 4 in 3; `base_word_sym` 2 in 1. `.texts` matches 74
  lines in 33 files but that pattern also hits other structs' fields (not separated).
- Proof on the tip: 2 `#[test]` over 10 case rows in `language/src/domain/facts/service_test.rs` (the layered
  dictionary: `a_base_text_keeps_its_base_code`, `a_file_text_is_coded_after_the_base_words_once`,
  `a_file_word_reads_back_as_its_text`, `the_last_file_words_are_forgotten`, `word_zero_is_the_empty_text`,
  `a_fixed_word_is_its_place_after_the_empty_text`, `a_fixed_word_is_the_same_cell_in_every_file_of_the_run`,
  `a_fixed_word_is_the_word_its_text_interns_to`, `the_base_texts_follow_the_fixed_names`,
  `a_handle_past_the_fixed_names_fails_the_assertion_of_a_test_build`); in the executor 3 tests touch the run
  dictionary:

  ```rust
      /// The fn `resolving_published_terms_leaves_room_only_for_file_symbols` at build 139, quoted as the source of the listing line this section explains.
      fn resolving_published_terms_leaves_room_only_for_file_symbols() {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:600
      /// The fn `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` at build 139, quoted as the source of the listing line this section explains.
      fn absent_symbol_matches_the_empty_literal_and_keeps_its_identity() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1348
      /// The fn `reserved_cells_are_not_file_dictionary_offsets` at build 139, quoted as the source of the listing line this section explains.
      fn reserved_cells_are_not_file_dictionary_offsets() {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:181
  ```

  `share_words`/`install` have no test.
- Tastemaker: none names the run dictionary (same SDK re-export entry, tip `crates/ryo/tastemaker.toml:124`).

## 4. What changed between them

- **Added on the tip:** the run dictionary itself (main had none: a per-file number inside a file, a hash across
  files). It arrived with the vector executor, which lived in `crates/engine/benches/vec` and was moved to
  `crates/executor/src` by `f2869d1f74` ("renames only"). Steps found by `git log -S` on the tip: `90d6196bbe` ("fill
  text cells through a word cache": perf row 39), `28819d0c2a` ("Bind shared text predicates to immutable reader
  symbols": rows 21/22), `67fc9724bc` ("Preserve absent and unresolved symbol ordinals in the closed worker seed":
  `share_words` with its `bool`), `fcac638588` ("Translate invariant provider words once per shared base":
  `base_word_sym`). `BaseWords` first appears in `3097109506` ("the engine contract beside today's engine").
- **Removed:** `Resources::{texts, intern, mint}` and `Texts` went with the `operators` crate (absent on the tip).
  Main's cross-file `Name { hash, place }` is still declared on the tip
  (`@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:119`); whether anything on the tip still
  compares names by hash is not checked.
- **Changed meaning, same word:** main's `Symbol` is a per-file number; on the tip the executor's "symbol" (`Ty::Sym`,
  `sym`, `lower_symbol`, `kind_sym`) is the run number, a bare `u32`, while `relations::terms::Symbol` keeps the
  per-file meaning. Two concepts share one word; the run's number is `TextId` here.
- **The parked many-worker work (on no branch; merge base with the tip `263836c564` for all three).** The frozen form
  was **a snapshot copied into every worker, not one shared copy**: the dictionary became one byte buffer plus offsets,
  and a hash table holding only numbers; the run prepared a `Settings` once and each worker's `open` cloned both into
  its own `Run`. Literal numbers inside the shared prepared plan stay valid because every worker starts from the same
  snapshot ("These literal IDs precede the dictionary snapshot used by every child"):

  ```rust
  /// The struct `Texts` at commit b4210de05c, quoted as the source of the listing line this section explains.
  pub(crate) struct Texts {  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish.rs:367
      /// The member `bytes` at commit b4210de05c, quoted with its type because the listing carries it.
      bytes: Vec<u8>,  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish.rs:368
      /// The member `offsets` at commit b4210de05c, quoted with its type because the listing carries it.
      offsets: Vec<usize>,  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish.rs:369
      /// The member `ids` at commit b4210de05c, quoted with its type because the listing carries it.
      pub(super) ids: hashbrown::HashTable<u32>,  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish.rs:412
      /// The fn `lookup_word` at commit b4210de05c, quoted as the source of the listing line this section explains.
      pub(super) fn lookup_word(&self, text: &[u8]) -> Option<u32> {  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish.rs:462
      /// The member `text` at commit b4210de05c, quoted with its type because the listing carries it.
      text: finish::Texts,  @b4210de05c:crates/ryo/crates/engine/benches/vec/finisher/worker.rs:21
          run.texts.clone_from(&self.text);  @b4210de05c:crates/ryo/crates/engine/benches/vec/finisher/worker.rs:102
          run.ids.clone_from(&self.ids);  @b4210de05c:crates/ryo/crates/engine/benches/vec/finisher/worker.rs:103
          // These literal IDs precede the dictionary snapshot used by every child.  @b4210de05c:crates/ryo/crates/engine/benches/vec/finish/worker_schemas.rs:136
      /// The fn `fresh` at commit b4210de05c, quoted as the source of the listing line this section explains.
      pub fn fresh(&self) -> Self {  @b4210de05c:crates/ryo/crates/language/src/domain/facts/types.rs:171
  ```

  The same `Texts` / `HashTable<u32>` / clone-per-worker form is at `fae1469dd7` and `89d13a19ee` (same lines in
  `finish.rs:411-412` and `finisher/worker.rs:17,21,64,76,102,103`); those two commits change shared view shapes, not
  the dictionary. The plan's row 13 says "symbol tables frozen once and shared"; the code shows frozen once and copied.
- **Lost that should not have been:** main's per-file `find_symbol` (a lookup that does not add) has no run
  counterpart on the tip; the parked `lookup_word` was its run form and never landed. The two `Texts`-era tests
  (`a_name_reads_as_its_text` and siblings) went with `operators`; they belong to the operators sheet.

## 5. The drafted public interface

`api.txt` beside this sheet: **20 public items** (2 traits, 5 methods, 6 types, 7 inherent functions: `layer`, `same`,
`base`, `clear`, `freeze`, `seeded`, `share`) plus 5 impl lines, 4 enum variants and 9 root re-exports; nothing private.

- Freezing and layering are a concrete pair, `Dictionary::freeze` and `FrozenDictionary::layer`, because the tip already
  has exactly that pair live in the language (`base_words`/`file_words`), owned rather than borrowed (a layer outlives a
  scoped borrow when it is handed to answers).
- Not here: `lowered` (case folding is the `lower` function's cache: operators, by the owner's "functions in
  operators"); `hash` and `TextHash` (no run caller on the tip; the per-file hash stays in language); the `FixedWords`
  trait, `WordSet`, `SetMember`, `NameText`, `NO_SYMBOL` (kind/field/link tables and empty/absent/unresolved are built
  by interning and kept by their caller; one call, `reserve`, is what the dictionary must add for them).
- The run number is its own type, `TextId`, not main's per-file `Symbol(pub u32)`; the per-file `ryo_relations::Symbol`
  and `NO_SYMBOL` stay in relations (they are what the SDK re-exports to language authors); `NameText` is the table
  listing's; `TextHash` is not this crate's (see "What leaves" below).

**The calls.**

```rust
/// The trait `Lookup`, quoted as the source of the listing line this section explains.
pub trait Lookup {
    /// The fn `count`, quoted as the source of the listing line this section explains.
    fn count(&self) -> TextCount;
    /// The fn `find`, quoted as the source of the listing line this section explains.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// The fn `text`, quoted as the source of the listing line this section explains.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}
/// The trait `Intern`, quoted as the source of the listing line this section explains.
pub trait Intern: Lookup {
    /// The fn `intern`, quoted as the source of the listing line this section explains.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// The fn `reserve`, quoted as the source of the listing line this section explains.
    fn reserve(&mut self, shown: TextBytes<'_>) -> TextId;
}
```

- `intern` is the tip's `Run::sym` (`finish.rs:360`) and the language's `facts::intern` (`service.rs:274`); main's
  `Resources::intern` and `Resources::mint` are one call because every implementation answers them alike (section 2).
  Bytes, not `&str`: the tip's dictionary keys `&[u8]`, and main's `text_of` returns no text for non-UTF-8 names.
- `reserve` gives a number whose text reads back but which `intern` never finds: the tip does this by hand for the
  absent word and each unresolved name, outside the hash index:

  ```rust
          run.texts.push(Default::default());  @2a207464c:crates/ryo/crates/executor/src/reader.rs:35
          run.texts.push(format!("unknown: {}", reason.text.0).into_bytes().into());  @2a207464c:crates/ryo/crates/executor/src/reader.rs:40
  ```

  and `share_words` carries a `bool` per word only to keep that distinction across workers (`67fc9724bc`).
- `find` is the parked `lookup_word` (`b4210de05c` above): screening and a shared plan ask "is this text a constant
  of any program" without growing a worker's dictionary. No Option (owner: "optional is moronic"): it answers
  `enum TextLookup { Found(TextId), Missing }`. The two cases, read from the parked code: the text is held, under that
  number (`sym` returns it without adding, `finish.rs:467` at `b4210de05c`); or it is not, so no cell numbered in this
  dictionary can equal it and nothing is added. One call that names both, not `contains` + a `get` that cannot fail:
  that pair would hash and probe twice per lookup. The parked caller that expected the text to be there
  (`reader_run.rs:246`, `.expect("declared vocabulary")`) becomes a match whose `Missing` arm is the caller's own
  refusal.
- `text` is `Run::text` (`finish.rs:379`) and `facts::text` (`service.rs:240`). `count` is `run.texts.len()`
  (`reader.rs:34`) and `facts::words_end` (`service.rs:217`).

**How it is built: two dictionaries, as build 139 keeps them** (mechanisms.md M2, M12, M13). The crate's two values
serve the two dictionaries build 139 keeps, never one instance for both:

- **A worker's run dictionary** (the tip's `Run.texts`/`Run.ids`): `Dictionary::seeded(programs.symbols())` once per
  worker, a copy of the declared words under their numbers, reserved words kept reserved (the tip's visit seed,
  `run.sym(b"")`, `run.links()`, `reader::public_words`, `check_session.rs:886-889`; `World::declare_words`,
  `check_session/project.rs:291-298`). Its base is the empty frozen dictionary, so `intern` probes one table, as
  `Run::sym` does (`finish.rs:360-369`). It is never cleared. For the cross-file ("closed") workers the coordinator
  calls `share()` once (the tip's `share_words`, `closed_workers.rs:249`) and each closed worker
  `Dictionary::seeded(&shared)` (the tip's `install`, `closed_workers.rs:267`); the words a worker adds past that prefix
  are read back with `count`/`text` and re-interned by the coordinator in path order (`frontier.rs:498-529`,
  cross_file's). At the end the coordinator's dictionary is `freeze`d for the decode (`CrossFileAnswers.words`).
- **A file's words** (the tip's `FileWords` over `BaseWords`): a language's base is a layer over
  `FrozenDictionary::default()` with its fixed names interned, then `freeze`d (the tip's `base_words`); each worker
  takes `base.layer()` once and `clear`s it per file (`file_words`, `clear_words`). `fixed` stays place + 1 in the
  language (one language's base, `Connection::fixed`):

```rust
/// The fn `place_word` at build 139, quoted as the source of the listing line this section explains.
fn place_word(place: FixedWord) -> CellWord {  @2a207464c:crates/ryo/crates/language/src/domain/facts/service.rs:32
        let base = base_words(checked(&fixed.0).expect("walk vocabulary"), &[]);  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:62
        /// The member `Some` at build 139, quoted with its type because the listing carries it.
        Some(handle) => Symbol(u32::try_from(facts::fixed(words, handle).0).unwrap_or(u32::MAX)),  @2a207464c:crates/ryo/languages/python/src/domain/model/names/service.rs:218
```

  `NumberedWalk` needs only `FrozenDictionary::layer`, `Dictionary::clear` and `Intern::reserve` (outbound/language's
  item 4).

- **The translation** (perf row 39) stays where build 139 has it, outside this crate: once per lent Symbol column
  execute builds the file's `ryo_table::WordMap`: it reads `words.base().count()`, asks `words.base().same(&previous)`
  and on `Separate` re-translates the base through the run dictionary's `intern` and keeps
  `previous = words.base().clone()`; the file's own words past the base are translated one by one (`packet.rs:107-120`).
  The store applies the map once per file in `Tables::write_filled` (store decision 13.8). That is why `base`, `same`
  and `BodyMatch` are public.
- **Answers** keep build 139's `answer::Words` in the store's `AnswerRows` (M2), reading `Lookup::text`; no answer
  dictionary here. moves.tsv rows 39-40 cite outbound/store, which claims answer.rs's `Words` (store's item 3).
- **Layout** (private, both values): the parked byte buffer plus offsets and one `hashbrown::HashTable<u32>` hashed
  with `FxBuildHasher` (`b4210de05c`, section 4), the same hash and probe count as the tip's `Run::sym`, Send and Sync
  where the tip's `Rc<[u8]>` texts are not (`FrozenDictionary` crosses workers as `Programs::symbols()` and
  `CrossFileAnswers.words`). Decision 6.

`base` is the frozen dictionary a layer reads below its count (`base().count()` is the language's `base_count`); `same`
says two frozen dictionaries are one body (the tip's `base_changed` by `Arc::ptr_eq`, packet.rs:108), so ids below the
count need no translation. `clear` voids every id at or above `base().count()` and gives those numbers to other texts;
no cache by `TextId` may sit on a cleared layer. A lookup (`find`, `intern`, `text`) probes at most two tables, one
frozen and one own; the seeded run dictionary probes one. `freeze` moves the additions; a freeze or a layer may flatten,
once per set (load, the cross-file phase's start, a worker's end), never per file or cell.

**The types.** `TextId(pub u32)` is the tip's bare run number (`Run::sym -> u32`) given a type. Its scope: it names a
text in the dictionary that gave it, dense from zero; below a frozen dictionary's count it is the same text in every
layer over it; at or above, it is the layer's own, and another worker's layer, or the same layer after `clear`, gives
the same number to another text. Gains 21/22 rely on it within one dictionary that is never cleared, the worker's (the
answer pages index `id / 512`):

```rust
//! A bound text predicate shares answers for immutable symbols within its reader.  @2a207464c:crates/ryo/crates/executor/src/finish/symbol_predicate.rs:1
    /// The fn `answer` at build 139, quoted as the source of the listing line this section explains.
    pub fn answer(&self, id: u32, test: impl FnOnce() -> bool) -> bool {  @2a207464c:crates/ryo/crates/executor/src/finish/symbol_predicate.rs:43
```

A holder of ids that crosses dictionaries (answers, carried tables) holds the dictionary with them. `text` of an id the
dictionary did not give panics (the tip's `Run::text`), not the language's empty text, which would hide a wrong
dictionary. `TextBytes<'a>(pub &'a [u8])` is main's `ByteSlice` (section 2) under a word that says what the bytes are.
`TextCount(pub u32)` is new. `TextLookup { Found(TextId), Missing }` is `find`'s answer.
`BodyMatch { Shared, Separate }` is `same`'s answer (no bare bool). No error type: see api.txt "failures".

**What leaves** (all listed by item in api.txt `# NO LONGER PUBLIC`): `lower_symbols`/`lower_symbol` to operators;
`kind_sym`, `field_sym`, `link_sym`, `links`, `base_word_sym`, `public_word_ids`, `empty`, `absent_word`,
`unresolved_words`, `reader::{public_words, symbol}` to application/execute (its run state, built with `intern` and
`reserve`); `paths` and `answer::Words::path` to whichever crate numbers files; `answer_words`/`answer::Words` to the
store (M2).

**Not taken here, and why.** The cross-file name (`Name { hash, place }`, `NamePlace`, `PlaceNumber`, `Origin`,
`WorkerNumber`, `CROSS_FILE`, `CROSS_PLACE`) and its `TextHash`
(`pub struct TextHash(pub u64);`  `@2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:75`) are main's
way of carrying a name across files by hash, not the run's dictionary. They are a cell of `Value` (`Value::Name`), so
they stay with the typed cells in relations (relations sheet decision 2). `TextHash` cannot move to language while
`Value::Name` in relations (domain) names it, since domain never imports outbound: it stays in relations (relations
sheet section 11).

| Side | Public items in the concept | After the draft |
|---|---|---|
| main | 0 run-dictionary items; 5 that serve a cell's text (`Resources::{texts, intern, mint}`, `Texts`, `symbol_text`) | leave or go |
| tip, executor | 25 | 9 map onto the draft, 16 leave for other crates |
| tip, language `facts` | 11 | `base_count` -> `base().count()`, `base_changed` -> `same`, `file_words` -> `layer`, `clear_words` -> `clear`, `base_words` -> `freeze`, `text`/`intern`/`words_end` -> the traits; `fixed` stays in language |
| draft | **20** (+5 impl lines, 4 variants, 9 re-exports) | |

### 5d. Domain pattern

Owner: "file names are design primitives"; "sitting the logic behind an interface (trait) IS a good idea". Every line
of api.txt has its concept path; no signature changes shape.

| build 139 or earlier draft | now | why |
|---|---|---|
| `pub trait ryo_symbols::DictionaryUseCase: sealed::Sealed` | `pub trait ryo_symbols::lookup::interface::Lookup` | a domain interface is named for its concept directory, no kind suffix (kind-suffix 0.2.0, kind `concept`); a domain crate names no `*UseCase` (V28). The read trait cannot take the value's name `Dictionary` |
| `pub trait ryo_symbols::InternUseCase: DictionaryUseCase` | `pub trait ryo_symbols::intern::interface::Intern: Lookup` | same; `Lookup` is its supertrait, a handle in `kind-suffix` 0.2.0's sense |
| `count`, `find`, `text`; `intern`, `reserve` | the same five methods on `Lookup`, `Intern` | a concept interface may hold several methods (use-case-methods does not reach a domain crate: V39, V40) |
| both traits sealed | not sealed | PATTERN.md rule 3 and test 4: a fixture and a second backend (domain-interfaces.md 3: a per-file arena that forgets its additions per file, the language's `FileWords` form) implement the same trait; `no-default-trait-methods` makes every implementer answer each method |
| `FrozenDictionary`, `Dictionary` with inherent methods at the root | values: `lookup/frozen_dictionary/value.rs` (`layer`, `same`), `intern/dictionary/value.rs` (`seeded`, `share`, `base`, `clear`, `freeze`) | a struct with private fields and its own behaviour is a value (V83); `types.rs` holds no inherent impl |
| `impl DictionaryUseCase for FrozenDictionary`, `.. for Dictionary`; `impl InternUseCase for Dictionary` | `lookup/service.rs`: `impl Lookup for FrozenDictionary`, `impl Lookup for Dictionary`; `intern/service.rs`: `impl Intern for Dictionary` | a value implementing a concept's interface is the pattern (V53, V54); no `<Dir>Service` struct, since the values carry the state |
| `TextId`, `TextBytes`, `TextCount`, `TextLookup`, `BodyMatch` at the root | `lookup/types.rs` | the published language of the read concept; `Intern` uses them through its supertrait's concept, so one definition each |
| every definition at `ryo_symbols::<Name>` | `src/lib.rs` re-exports the nine names flat (`pub use` lines in api.txt) | the root holds only `mod` and `pub use` lines (`root-declares`); callers keep writing `ryo_symbols::TextId`; project, screen, lint, languages, operators and outbound/language (`pub use ryo_symbols::{Intern, Lookup}`) write the two trait names |

The five interface tests, as domain-interfaces.md section 3 answers them: callers (screen, operators' kernels, lint, the
languages for `Lookup`; operators' `Prepare`, the languages' fillers, execute, programs' load for `Intern`); crossed per
probe or per new text, statically (`&impl Lookup`, `&mut impl Intern`); fixture `FrozenDictionary::default().layer()`
and two interns; second backend frozen or layered (both live) and a per-file arena; no `Option`, no bare primitive, no
layout word.

### 5t. Tastemaker

No bare primitive, `Option` or `Arc` is left in a public line.

- `FrozenDictionary::same -> BodyMatch { Shared, Separate }` in place of `bool` (`no-bare-bool`, V9).
- Rules that hold the crate (`domain-symbols`, spec `idiomatic.arch/domain@0.1.0`): `concept@0.2.0` (each concept a
  directory with `interface.rs` and `service.rs`, values at `<value>/value.rs`), `kind-suffix` 0.2.0,
  `interface-shape` 0.2.0, `service-shape` 0.2.0, `domain-dependencies` (no Ryo crate), `no-hex-folders`,
  `root-declares`, `io-at-boundary`, `orphan-rust-files`, `no-default-trait-methods`, `no-runtime-fixtures`,
  `hollow-artifacts`; the workspace rule `static-domain-interfaces`; `crate-symbols`. Callers write
  `ryo_symbols::Lookup` and `ryo_symbols::Intern`.
- Rows V22, V28, V39, V40, V53, V54, V83 of tm-violations.md: resolved by the domain pattern (domain-interfaces.md
  section 9): `Lookup` and `Intern` are concept interfaces (no `*UseCase`, several methods allowed), the values
  implement them in their concepts' `service.rs`, and the values keep their methods in `value.rs`.

**Files** (PATTERN.md section 3). Two concepts; every file named by its primitive; placed by `domain-symbols`
(`idiomatic.arch/domain@0.1.0`, `contracts = []`, `item-trait = []`).

```text
crates/domain/idiomatic-sh-ryo-symbols/src/
├── lib.rs                       # mod lookup; mod intern; the flat pub use of the listing's nine names
├── lookup.rs                    # pub mod interface; pub mod service; pub mod types; pub mod frozen_dictionary; #[cfg(test)] mod service_test;
├── lookup/                       # the `lookup` concept or value
│   ├── interface.rs             # pub trait Lookup { count, find, text }
│   ├── service.rs               # impl Lookup for FrozenDictionary; impl Lookup for Dictionary
│   ├── service_test.rs          # the Lookup cases of section 6, run against both values
│   ├── types.rs                 # TextId, TextBytes, TextCount, TextLookup, BodyMatch
│   ├── frozen_dictionary.rs     # pub mod value; #[cfg(test)] mod value_test;
│   └── frozen_dictionary/        # the `frozen_dictionary` concept or value
│       ├── value.rs             # pub struct FrozenDictionary { .. }: layer, same; Clone, Default
│       └── value_test.rs        # same: Shared for clones, Separate for equal freezes; Send + Sync assertion
├── intern.rs                    # pub mod interface; pub mod service; pub mod dictionary; #[cfg(test)] mod service_test;
└── intern/                       # the `intern` concept or value
    ├── interface.rs             # pub trait Intern: Lookup { intern, reserve }
    ├── service.rs               # impl Intern for Dictionary
    ├── service_test.rs          # one text one id; reserve never found by intern; low ids equal across layers; a foreign id panics
    ├── dictionary.rs            # pub mod value; #[cfg(test)] mod value_test;
    └── dictionary/               # the `dictionary` concept or value
        ├── value.rs             # pub struct Dictionary { .. }: base, clear, freeze, seeded, share
        └── value_test.rs        # clear voids own ids; freeze keeps reserved words reserved; seeded copies share's words and reserved marks; Send assertion
```

No `constants.rs` (no literal: the width is `u32` in the newtypes), no `errors.rs` (no failure: api.txt "failures"), no
`fixtures.rs` (a caller's fixture is the real value, `FrozenDictionary::default().layer()` and a few interns: pure and
cheap, PATTERN.md test 3). The layout (`hashbrown::HashTable`, the byte buffer) is private to the two `value.rs` files.
Outside src: `tests/allocations.rs` (the allocation binary, ryo_measure's `CountingAllocator` as its global allocator,
one test alone in its process: `intern_allocations_independent_of_n`; moves.tsv's last row) and `benches/performance.rs`
(brief item 6).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". The listing has 39 public lines, 0
private: USE CASES 39, PORTS 0, FACTORIES 0. `Lookup` and `Intern` with their types; the values that implement them,
with the calls other crates make: `FrozenDictionary::layer` (outbound/language, once per worker), `Dictionary::clear` (a
language, per file), `Dictionary::freeze` (programs' load, cross_file's end), `Dictionary::seeded` (execute's `open`,
cross_file's closed workers), `Dictionary::share` (cross_file's coordinator), and `FrozenDictionary::same`,
`Dictionary::base`, `BodyMatch` (the translating caller, M13).

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the 10 case rows of the layered dictionary | `language/src/domain/facts/service_test.rs` (tip; rows at lines 47-101) | **restated** against `Dictionary`/`FrozenDictionary` (base code kept, additions after the base once, read back, `clear` forgets, word zero is the empty text); the 4 fixed-word rows stay in language with `fixed` |
| `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` | `X/pair_checks.rs:1348` | **restated** as a dictionary case: `reserve(b"") != intern(b"")`, same text |
| `resolving_published_terms_leaves_room_only_for_file_symbols` | `X/reader_run/packet.rs:600` | goes with `reader` to application/execute; it uses the dictionary only through `intern`/`reserve` |
| `reserved_cells_are_not_file_dictionary_offsets` | `X/finish/fact_view.rs:181` | the store's/execute's (cell namespace), not this crate's |
| main's `table_texts` 4 tests | `operators/src/domain/table_texts/**` (main) | operators sheet (`datum`) |
| main/tip per-file `symbols` tests (13 cases) | `language/src/domain/symbols/service_test*` | stay in language |
| numbers below a frozen count are the same in every layer; a reserved word stays reserved across `freeze`/`layer` (the `67fc9724bc` bug) | none | **MISSING** on both sides: `share_words`/`install` have no test |
| `share` then `seeded` gives every word its number and keeps each reserved word reserved; a seeded dictionary's own additions are numbered from the shared count and do not reach the source | none | **MISSING**: `share_words`/`install` have no test (section 3) |
| `FrozenDictionary: Send + Sync`, `Dictionary: Send` | none | **MISSING**: a compile-time assertion |
| a `compile_fail` doctest that the layout cannot be reached | none | **MISSING** (precedent: `BaseWords`'s `compile_fail,E0603`, tip `facts/types.rs:179`) |
| a file's words allocate per buffer growth, not per word: the same blocks for a second file at N and 4N words; `find`, `text`, `count` allocate nothing | none | **new**: `intern_allocations_independent_of_n` in `tests/allocations.rs`, alone in its process under ryo_measure's `CountingAllocator` (settlement 4; profiling.md section 6.2) |
| two layers over one frozen dictionary give the same id to different own texts; `clear` gives a voided id to another text; `same` is `Shared` for clones and `Separate` for two equal-content freezes; `text` of a foreign id panics (`#[should_panic]`) | none | **MISSING**: the scope of `TextId` (adversarial A1, A3, A8) |

## 7. Perf gains it carries

Every row of `perf-gains.tsv` whose crate column names `domain/symbols`: 13, 21, 22, 39. The figures are the tsv's.

| Row | State, crates (tsv) | Measured (tsv) | What the tsv says the interface must keep | What in the draft keeps it |
|---|---|---|---|---|
| 13 | `parked:89d13a19e`; programs, symbols, scheduler | ten cores fastapi 3.619 -> 1.380 CPU-s, 838 -> 387 MiB; django 12.635 -> 6.866; prep CPU 1.637 against 0.351 s; the port failed (19 of 20 picks conflicted) | "the prepared set (plan, layout, constants, patterns, symbol tables) is built once, frozen (Send + Sync, no Rc) and read by every worker; a worker adds only its own symbols on top" | not carried in this build: each worker is seeded with a copy (mechanisms.md M8, M12). Room kept: `FrozenDictionary` (Send + Sync, `Clone` shares) and `layer` are public, so a later perf iteration makes the shared base with no listing change. PLAN 10.6: the prototype copied rather than shared |
| 21 | live; operators, symbols, screen | 57.226 -> 36.237 CPU-s; 133,606,432 prepared glob calls in the control | "its answer reused per interned text (symbol id)" | `TextId` dense from zero, one text one id within the worker's dictionary, which is never cleared: what the answer pages index (`id / 512`, `symbol_predicate.rs:43`). The pages hold a `RefCell`, so they stay per worker. The binding and the cache are operators'; the screen's typed test is screen's |
| 22 | live; store, operators, symbols | set-ups 557,238 -> 24,973 (paired -5.645 CPU-s); regex calls 325.3 M -> 8.7 M (paired -2.338 CPU-s) | "symbol tests bound once per distinct text" | the same property of `TextId`, same condition; the column and index half is the store's (`matching`), the bound test operators' |
| 39 | live; language, symbols | django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls | "a text cell becomes a symbol id through the run's one dictionary" | build 139's translation (decision 3, M13): `Dictionary::base` (`base().count()`), `FrozenDictionary::same` with `BodyMatch` (translate the base once per base), `Lookup::count`/`text` and the run dictionary's `Intern::intern`, all public; the word cache is its caller's |

**Past changes that would have landed inside this crate alone.** `67fc9724bc` (absent and unresolved ordinals kept
across the closed workers' seed): `reserve` survives `share`/`seeded` inside the crate, no caller changes. The
dictionary half of `90d6196bbe` (the word cache) and of the parked `b4210de05c` (texts as one byte buffer with a
`HashTable<u32>`): the layout is private, so a change of representation stays here. **Would still cross:** row 13
(programs, symbols, operators, screen, store, scheduler, by nature: a frozen prepared set is several crates' state);
rows 21 and 22 (the binding is operators', the screen's test screen's, the index the store's); row 39's translation
(`fcac638588`: execute and language).

## 8. Benchmarks that cover it

- The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`, `crates/ryo/crates/executor/benches/lint_image`) exercise the
  dictionary end to end through the SDK and name nothing here; the ten-worker wall column of the bar table is the gate
  for row 13.
- The Python fillers bench calls the language's word calls by name:

  ```rust
          languages::facts::clear_words(&mut words);  @2a207464c:crates/ryo/languages/python/benchmarks/provider/performance/fillers/bench.rs:61
  ```

  (and `walk_words` from `ryo_python::fixtures::walking`); after the build it calls `Dictionary::clear`, measuring the
  same thing.
- `benches/performance.rs` (divan): one bench per method of `Intern` and `Lookup` and per value call (`layer`, `same`,
  `base`, `clear`, `freeze`, `seeded`, `share`) at N and 4N words.

## 9. Checks

IMPORTS: none
CROSSED: per cell

- Imports: no Ryo crate; outside, `hashbrown` (the tip's language `WordSet` and the parked `HashTable<u32>`) and
  `rustc-hash` (`FxBuildHasher`, used by both). Dev only: idiomatic-sh-ryo-measure (its `CountingAllocator`, settlement
  4, in tests/allocations.rs) and divan (the bench). Relations, operators, the store, execute and every language may
  import it (domain base, beside `table`).
- Layout words: none in a signature (no `Vec`, map, `Rc`, `Arc`, offset or `ids`).
- Crossing: `intern` and `text` are called per cell in kernels today (`finish.rs:2361`). The owner's rule is "once
  per file or per set, never per row or cell, with the type fixed at compile time". The draft keeps the type fixed:
  `Dictionary` and `FrozenDictionary` are concrete, so no call is virtual and each inlines across the crate under the
  release profile (`lto = "fat"`, `codegen-units = 1`, per the table sheet 8b). The per-cell count itself is the
  operators' and execute's to cut; this crate cannot.
- The worker's seeded dictionary probes one table, as `Run::sym`; only a file's layer probes two (the language's base,
  then its own), as the tip's `facts::intern`.
- Per call, nothing is built: `TextBytes` is a slice newtype and no reader value carries state (the table spike's F8
  cost, about 28 Ir per reader built per cell, does not arise). A lookup hashes the text once for both tables (one
  hasher; the parked `HashTable<u32>` allows `find(hash, eq)`).
- Not sealed: callers take `Lookup`/`Intern` as generic parameters (`&impl Lookup`, `&mut impl Intern`) or name the two
  concrete values; no caller names either as `dyn` (workspace rule `static-domain-interfaces`), so every call stays
  static and inlines.

**Measuring** (profiling-beads/3-symbols.md; PATTERN.md section 9). The crate takes no `I: Instruments`. `Intern` and
`Lookup` are crossed per token (`intern`, `find`, `text`, `count`): no point. The value calls that do real work once per
worker, file or phase (`seeded`, `share`, `freeze`, `clear`, `layer`) are made by services that hold the kit (execute,
project, outbound/language, lint), and a point at that call site measures exactly that span. Holding a kit in
`Dictionary` would put a type parameter on the one value every language, operators' `prepare`, programs' `bind` and the
screen are lent per call (`&mut Dictionary`), for no reading a caller's point does not give. Below the callers' points
`ryo_symbols` is measured out of process by crate (Callgrind `CRATE ryo_symbols`, allocator calls).

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `Intern::intern` (`Run::sym`, the language's `intern`): none: per-token
- `Intern::reserve` (the absent word, each unresolved name): none: per-token
- `Lookup::find` (the one probe, never adds): none: per-token
- `Lookup::text` (a number's text back): none: per-cell
- `Lookup::count`: none: per-token

Swappable parts: the dictionary's layout (a per-file arena, a frozen base with a layer per worker); callers take
`&impl Lookup` / `&mut impl Intern`. `tests/allocations.rs` holds `intern_allocations_independent_of_n` under
ryo_measure's `CountingAllocator` (settlement 4), a dev-dependency only.

## 10. Decisions for the owner

1. **The name.** Example: `ryo_relations::domain::terms::Symbol` (`relations/src/domain/terms/types.rs:76`) is one
   file's name number, re-exported to language authors (`pub use ryo::languages::Symbol`, tip `sdk/api.txt:411`) and
   used by 9 languages; the run number has no public name today (a bare `u32`). Options were (a) keep
   `symbols`/`Symbol` and rename the per-file side (an SDK break for every language); (b) `words` (`Word`, `WordLayer`,
   `FrozenWords`), but `ryo_relations::...::Words(pub Vec<u64>)` is already used by the languages' relation items;
   (c) `dictionary` words: `TextId`, `Dictionary`, `FrozenDictionary`; the executor already says "dictionary" for this
   74 times, and its one `Dictionary` type (`X/finish/cold_text.rs:68`) goes with the rewrite. Two concepts under one
   word is the confusion the plan already hit. Made (owner: "make it now"): (c) for the types (`TextId`, `TextBytes`,
   `TextCount`, `Dictionary`, `FrozenDictionary`, the traits `Lookup` and `Intern`); the crate keeps the name `symbols`.
2. **How workers share it.** Examples: (A) the parked snapshot, copied into every worker (`finisher/worker.rs:102-103`
   at `b4210de05c`); (B) a frozen base read by all plus a layer per worker, as the tip's `BaseWords`/`FileWords` do
   (`facts/types.rs:193,223`); (C) no run dictionary, main's per-file number plus `Name { hash, place }`. Accepted, as
   build 139 does it (owner: "take what we already learned and just put it into a sensible architecture";
   mechanisms.md M12): each worker's dictionary is its own, seeded with the declared words (the empty word, the links,
   the public words) as build 139's `World::declare_words` and `reader::public_words` do
   (`check_session/project.rs:291-298`; `check_session.rs:883-893`), its words past that prefix re-interned by the
   coordinator in path order (`frontier.rs:498-529`). A frozen base with a layer per worker is a later perf iteration.
   Width stays `u32`.
3. **One dictionary for the languages and the run, or two.** Example: `packet.rs:108-116` translates each file's
   `FileWords` codes into run numbers through `Run::sym`, and `base_word_sym` caches the base. Made, as build 139 does
   it (mechanisms.md M13): two dictionaries. A language keeps each file's words in a `Dictionary` layered over its
   frozen base, and a lent Symbol column is translated into the run's numbers once per column through the word cache
   (`packet.rs:376-392`; `fact_view.rs`; perf row 39); the store applies the map (`Tables::write_filled` with execute's
   `WordMap`). One dictionary is a later perf iteration; never one instance with two numberings.
4. **Is `mint` still needed?** Example: on main every implementation answers `mint` as `intern`
   (`file_pass/service.rs:306`, `project_pass/.../inputs/service.rs:77`; the fixture records which was called but makes
   the same text). The tip has one call (`Run::sym`). Accepted (owner: "accept all picks for now"): `mint` is dropped;
   `intern` is the one call.
5. **What the answers hold.** Example: `answer::Words` (`answer.rs:18`) is a lock-guarded map from run number to
   `Arc<str>`, written while workers run so a kept finding can be decoded later; it keeps "Only strings named by a
   retained answer" (`answer.rs:15`), which row 19's retained rows figure depends on. Accepted, as build 139 does it
   (mechanisms.md M2): kept findings carry build 139's answer words, `answer::Words` behind its lock, filled as each row
   is typed (`answer.rs:16-22`, `:268-277`, `:326-329`), inside the store's packed answer rows (execute decision 5). A
   small frozen dictionary of only the texts the answers name is a later perf iteration.
6. **The private layout of both values.** Example: build 139 keeps two layouts for this one concept: the run's
   `texts: Vec<Rc<[u8]>>` plus `ids: FxHashMap<Rc<[u8]>, u32>` (`finish.rs:308-309`, one probe, the text shared by `Rc`,
   not Send) and the language's `WordSet` (`Vec<InternedText>` plus a `hashbrown::HashMap`, `facts/types.rs:234-252`,
   each text boxed twice, Send + Sync). `FrozenDictionary` must be Send + Sync (`Programs::symbols()`,
   `CrossFileAnswers.words` cross workers), which rules out the run's `Rc`. Options: (A) the parked `b4210de05c` form
   (one byte buffer plus offsets and a `hashbrown::HashTable<u32>` hashed with `FxBuildHasher`, `finish.rs:365-400`,
   `:457-464`); (B) build 139's `Rc` form with `Arc` in place of `Rc`. Accepted (owner: "sure whatever those look
   fine"): (A) for both values, with the run's hash and its one probe; same lookups as build 139, fewer allocations
   (per buffer growth, not per word). It is a representation, not a mechanism (mechanisms.md lists none for it),
   private to the two `value.rs` files; the gate (G1 +0.2% for `ryo_symbols`, allocator calls +0.5%) judges it.

## 11. Not checked

- Quotes: all 86 `@rev:path:line` quotes in this sheet were re-checked by script against `git show "REV:PATH"` (exact
  line text after trimming): 86 match, 0 differ. The inline `path:line` references in prose either point at a line
  quoted in a code block or were checked by hand one at a time (`relations/.../types.rs:119`, `facts/types.rs:179`,
  `sdk/api.txt:132,411`, `tastemaker.toml:124,134`, `cold_text.rs:68`, `check_session.rs:845`, `reader.rs:34`).
  `api.txt` carries no quotes; its lines rest on the quotes here.
- One `Run` per check session (`pub run: Run` in `World`, `X/check_session.rs:845`). How the tip runs file workers was traced:
  per-file work is spread over one `Run` per worker: each shard makes its own
  `World` (seeded by `declare_words`) and `ReaderState` and runs `visit` over its files
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:137-165`), and `visit` binds every program it
  needs (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:951-991`), so every worker prepares every program
  again, as plan section 8.2 says; mechanisms.md M8 keeps that, and the 1.637 against 0.351 s is a parked prototype's.
- `check_spellings` survives only inside `execution_domain/src/domain/spelling/` (service and test; `git grep -lw` at
  2a207464c), which is left behind (domain/programs work order; UNKNOWNS.md U-OWN-03). Whether anything on the tip
  still compares main's `Name` by hash is not checked.
- The caller counts in section 3 are `git grep` line counts, not call graphs; `.texts` is not separated from other
  structs' fields named `texts`.
- Perf rows 13, 21, 22, 39 are quoted from the plan and `perf-history.md`; no measurement was taken here.
- Lines without tests for the concept were not counted (its code is scattered inside `finish.rs`, 4,388 lines).
- No `tm check` was run on a skeleton of the draft.
- Application/execute, project and screen, domain/operators and programs write `TextId`, `TextBytes`, `Dictionary`,
  `FrozenDictionary`, `Lookup`; operators does not name `ryo_symbols::FixedWords`; lint names `Lookup`.
- Not traced: whether a closed shard's own new texts (its `Run` is `Run::default()` plus `install`,
  `closed_workers.rs:260,267`, and is dropped at the shard's end) can reach a kept answer; under the draft such ids
  travel with the shard's dictionary.
- B133's engine `TextRowDriver::intern` (`engine/src/domain/stages/types.rs:310` at `f0219b3b3`) interns into
  `FileWords` too; it was read, not traced further.
