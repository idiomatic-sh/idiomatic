# Every decision, and its state

**Purpose.** One page that lists every crate's decisions with their state, so the owner can see at a glance what is
settled and what is still open. Each crate's section is copied from its `spec.md` section 10.

**Scope.** In: every decision of every crate, numbered `<crate>.<N>`, with its state. The reasoning behind each pick
is on the crate's `spec.md` and `sheet.md` section 10.

D8 applies to every decision. Each crate tests only itself and mocks foreign traits locally. Implementers test their
own implementations. No crate exports test code, except a contract's `-test` checks crate, or has a fixtures feature.
Tests and probes cover only their own crate with local mocks and inputs. They use no other crate's test code or test
inputs, except an implementer's dev-dependency on its contract's checks crate.

BUILD.md stages the language contract before its nine providers within wave 5. They land at the same wave gate.
Each provider measures the complete read_tree traversal with a discard writer on the same sample. Python includes
configured parsing, ordered diagnostics, annotation visits and boxing in its reference measurement.

**Definitions.**

<table>
<tr>
<th>Term</th>
<th>Meaning</th>
</tr>
<tr>
<td><code>&lt;crate&gt;.&lt;N&gt;</code></td>
<td>Decision <code>N</code> of the crate numbered <code>&lt;crate&gt;</code> in START.md's table; <code>N</code> is its
number in the crate's sheet section 10.</td>
</tr>
<tr>
<td>Pick</td>
<td>The recommended answer, shown in bold.</td>
</tr>
<tr>
<td>[accepted]</td>
<td>The owner accepted the pick ("accept all picks for now", and later "sure whatever those look fine"); the pages adopt
it. D4 distinguishes the owner's direction from the PM's applications.</td>
</tr>
<tr>
<td>[made]</td>
<td>Structure or a sourced reading of the code. D1 and D3 are PM readings.</td>
</tr>
<tr>
<td>[settled]</td>
<td>Fixed by the shared pattern or another decision; not a choice.</td>
</tr>
<tr>
<td>[measured]</td>
<td>A check on the built code at the gate, not a choice.</td>
</tr>
<tr>
<td>[precondition]</td>
<td>A condition the build must meet, not a pick.</td>
</tr>
<tr>
<td>[open]</td>
<td>Still waiting for the owner.</td>
</tr>
</table>

**Requirements.**

<table>
<tr>
<th>Id</th>
<th>Requirement</th>
<th>Verified by</th>
</tr>
<tr>
<td>REQ-DEC-1</td>
<td>Each crate's sheet section 10 MUST be numbered 1..n, and its spec section 10 MUST agree in number, state and
outcome.</td>
<td>Generator checks numbers and states in the spec. Review both texts for meaning.</td>
</tr>
<tr>
<td>REQ-DEC-2</td>
<td>Every <code>BLOCKED ON OWNER</code> line in a brief.md, moves.tsv or tests.tsv MUST cite an open <code>DECISIONS.md
&lt;crate&gt;.&lt;N&gt;</code> that exists, naming the other crate when it is not its own.</td>
<td><code>python3 checks/decisions.py</code></td>
</tr>
<tr>
<td>REQ-DEC-3</td>
<td>Every <code>DECIDED: DECISIONS.md &lt;crate&gt;.&lt;N&gt;</code> line MUST cite a decision that exists and is not
open.</td>
<td><code>python3 checks/decisions.py</code></td>
</tr>
</table>

```gherkin
Feature: decisions stay in step
  Scenario: a work order waits on a settled decision
    Given a brief.md line reads "BLOCKED ON OWNER: DECISIONS.md 1.2"
    And decision 1.2 is accepted
    When python3 checks/decisions.py runs
    Then it prints "BLOCKED ON OWNER cites 1.2, which is accepted"
    And exits non-zero
```

To change a pick, edit both section 10 entries. Review their outcomes, states, attribution and work-order citations.
In a writable contracts root run `python3 checks/decisions.py`. Success writes both indexes and exits 0 silently.
Validation errors print the affected entry and exit nonzero before either index is written. The state summary and
numbered rows are generated. Parenthesized section notes are preserved. Adoption in these papers records a decision.
Implementation and measurements require their own evidence.

## State

395 decisions: 180 accepted, 179 made, 28 settled, 7 measured, 1 precondition, 0 open.
Open: none.

## 1. domain/table

1. [accepted] Should the interface show how cells are stored? **no: logical words only (no `cols`, no `cells`); the
   store is handed in**. Why: a second store swaps in at the edge with no contract change
2. [accepted] Is `table` its own crate in the domain layer? **yes**. Why: the kernels in domain never import the store
3. [measured] The whole listing against build 139: **variant C plus build 139's moved hand-over and answers (`pack`,
   `renumber`, `population`, `Answers`, `write_retained`, `write_filled`) at +0.2% instructions or less on fastapi and
   dagster, same findings**. Why: a check at the gate, not a choice; dagster −0.294% is observed; fastapi −0.068% fails
   its noise check, and spike C2 failed the per-crate and peak bars; S1 (bead .121) re-measures
4. [made] Where typed cells (`Value`) and their word encoding live: **on relations, final**. Why: every listing names
   `ryo_relations::FileId`/`NodeId`; table owns logical words, ByteSpan, Half, NameText, Offset and Position
5. [made] The packed form and opening a tree: **`Tables::Packed` is build 139's carried block (`CarriedBlock`, read as a
   `SharedBlock`) made by `pack`, read in place on any thread through StoredRead; each receiving worker block retains
   postings from first probe until store drop; `renumber`, `Answers` and `write_answers` as build 139 (M3, M4, M1);
   opening a tree is `ryo_tree::FileTree::writer`**. Why: move, don't redesign; row 18's peak 1,510.0 MiB and 58,324,039
   retained bytes held
6. [accepted] Removing duplicate rows: **the table's `Tables::distinct`; operators decide when a step is a set**. Why:
   confirmed by variant C
7. [made] Tables and the tree in one crate? **split: the tree is `domain/tree`**. Why: a tree change never reopens the
   measured table contract
8. [made] How is a Shape shared? **Prepared clones share one Arc; transfer interns carried schemas by content and
   receipt interns local schemas**. Why: finish.rs:142-144 and population.rs:181-193,579-587; S1 measures the contract
9. [made] What is `pack` handed? **what build 139's `World::carry` reads: the source file, retained ordinals and
   CarryNumbers resolving source paths/spellings into the destination transfer world (FileHandover::numbers lends the
   mapper for the duration of pack); `pack` refuses an unbound cell**. Why: the moved loop (frontier.rs:304-405) reads
   them per cell in one pass; no second pass, no copy
10. [made] When does the store get the word map? **`filled` validates dimensions; `raw` lends full words; `bind_words`
    moves the owned snapshot into the slot; only the first nonempty symbolic bind snapshots the compact base plus own
    ids; the map holds these words, the reserved words and the absent word, read by `run_word`**. Why: build 139
    snapshots the map at bind, after the fill added the file's words (packet.rs:93, :104-120) and reads three things
    (fact_view.rs:38-41)
11. [made] Is the name lookup public? **yes: `Shape::column_number` and `TableError`; operators' prep resolves every
    column name through it**. Why: one lookup (finish.rs:276-278), not a second in operators; a private one is dead code
12. [made] Does `matching` clear the caller's list? **yes: it replaces what the list holds; it is a population's
    whole-key read, and every other keyed read borrows (`rows_of`) or stops at the first hit (`find`), decision 15**.
    Why: build 139's `matching_rows` clears first (population.rs:458), and the select kernel reuses one list across keys
    on that (select_kernel.rs:966-968)
13. [made] Who types a kept row's cells? **execute types each row once; AnswerWrite::answer adopts its boxed words and
    location**. Why: `typed` reads the run's paths and texts (answer.rs:293-340), which the store may not import; one
    write per kept row, as `typed` builds `Row.words`
14. [made] How does a kernel read a population? **by its pieces in hand: `pieces(table, column, key)` and `reach`, each
    piece probed by `find`; a key that is the absent word reads every piece; a whole read reads the population's
    `full()`**. Why: build 139's `find`, `contains_keys`, `neighbors`, `probe` loop over pieces (population.rs:490-567;
    keyed.rs:80-87; antijoin_kernel.rs:93-104; finish.rs:3430-3432) and `make_` reads `full()` (finish.rs:1724-1727)
15. [made] How does a kernel read the rows of a key? **`rows_of` borrows the table's own index (built on the first ask,
    kept with the table); `find` calls back per row and stops at the first hit; `matching` fills the caller's list for a
    population's whole key**. Why: the code's way (ledger L5): build 139 borrows `Index::get`'s slice per driver row
    (select_kernel.rs:965-973, finish.rs:1091, view_entry.rs:72, view_probe.rs:191, cold_pred.rs:324-327) and probes
    pieces with `ColumnBlock::find` (population.rs:288-338, :536-549); a copy per key was an unrecorded change
16. [made] How is a writer given computed columns? **`gather`/`append` fill its first columns from a source, then
    `TableWrite::column(Vec<CellWord>)` moves in each further whole column**. Why: append copies source.width() columns,
    using write_prefix at source width; build 139's extend, span-between, span-bounds and replace copy the source's
    columns once, then `out.cols.push(col)` (finish.rs:2072-2089, :2253-2303)
17. [made] Where do the column index and the row key live? **one `ColumnIndex` (with `ColumnIndex::key_of`, `IndexKey`)
    and one `InlineKey`, in this crate, moved whole; the kept buffers in an `IndexSpare` (its own value) the index's
    holder keeps per worker, lent to `build`, `from_keys` and `give_back`, its key list handed out by `keys`**. Why:
    structure (ledger L34, L35, L71): one definition per concept, called by the store and operators; build 139's
    thread-locals cannot move (no static), so the holder keeps them; the same caps
18. [made] What does the slot snapshot share? **Only ReservedWords shares its Rc<FxHashMap<u32, u32>>; each slot owns
    compact base-plus-own ids**. Why: the code's way: built per worker at bind (check_session.rs:888-889,
    reader.rs:44-48); nothing crosses threads
19. [made] What does population check? **Compare providers including empty pieces to the first, adding nonempty counts
    with checked usize addition. Then compare accumulated shape to prepared. With no providers return the step’s empty
    table**. Why: population.rs:398-405; session.rs:77-80
20. [accepted] Which index builder lands? **Move from_keys and its reuse caps with upgrades 1 and 2 in the first
    build**. Why: Owner D7: “i thought we were aligning on moving the speed upgrades in right off the bat”; upgrades.md
    §6.
21. [accepted] Where do tests live? **The allocation checks run on a local store in this crate. The trait's promises are
    one test-only crate, `idiomatic-sh-ryo-table-test` (5.5), run by the store and the project crate as
    dev-dependencies. The crate has no Cargo features and exports no test code**. Why: Owner D8: “we should just assume
    that contract is correct and we're just running that crate”; On the shared contract checks: “draft up how this
    pattern should work please in ryo” / “and include that in all of the specs then”.

(The interface's name, its file layout and the home of `column_number` are settled by the domain pattern; they are not a
decision.)

## 2. domain/tree

1. [made] Is the tree its own crate? **yes: `domain/tree`, third in the domain order**. Why: a change to the tree's
   indexes never reopens the measured table contract
2. [made] Where does the concrete tree live? **here (`FileTree`, `FileTreeWriter`, `KindSet`), not in the store**. Why:
   one layout, no pool; the language needs no outbound crate for its tree
3. [made] Traits or concrete types? **`TreeRead` and `TreeWrite` stay traits; `FileTree`/`FileTreeWriter` are their one
   production implementation**. Why: operators and the screen stay generic, their tests hand a small tree, every call
   static
4. [made] Where do the tree words relations held go? **the eleven words, `ChildOrdinal` and `NodeColumn` are here;
   `Half` is the table's**. Why: each word has one home, below every crate that names it
5. [made] Bool, bare integer, missing calls: **`form_of -> ElementForm`, `kind_codes -> &[KindBits]`, `KIND_LIMIT:
   Count`; `acceptance_of` and `enter_implied_node` added**. Why: no `bool`, no bare integer, no call left without a
   line
6. [accepted] `ElementSets`, on the old SDK surface with no user: **carried here beside `KindSet` (owner: "sure.")**.
   Why: a public SDK item is not dropped without the owner's word
7. [made] `ElementSets` public or private: **public, as build 139 (`pub use ryo::languages::ElementSets`), its fields
   typed: `KindSet`, `FieldSet`, `KindBits`, `Rootedness`. Both fixed-size masks hold transparent MaskWord values with
   reciprocal u64 conversions**. Why: a private carry does not compile: `parent_kind` and `root` are written and never
   read, so `dead_code` with `-D warnings` fails and the lint stays on; a public line is build 139's form, named types
   for its `u16` and `bool`
8. [accepted] Where `Locate` lives: **here, the lowest crate execute and project both import; the crate owns the tree
   and the place of an offset its spans name**. Why: inbound/lint decision 5 (Accepted): `FindingCoordinates` to
   domain/tree
9. [made] What a reused tree promises about allocation: **Reset retains column capacities. Writer scratch is per file.
   Compare the warmed, fixed-vocabulary workload in tests.tsv to build 139 at both sizes**. Why: reading of builder and
   bucket growth at service.rs:55-92,207
10. [made] How `Locate` is held per file: **`next_file` clears the line starts and keeps the room; its answers equal a
    fresh value per file. Execute keeps one per worker; project one clone per file id across a batch**. Why: a reading
    of check_session.rs:1432 (a fresh value per file) and batch.rs:849 (one per file id)
11. [made] The start and end probes, the attached children and roots: **the start and end probes are
    `ryo_table::ColumnIndex` (L34), each held in a `std::sync::OnceLock` on the finished tree, with provisional reads
    discarded at callback exit and writer mutation, built on the first `starting_at`/`ending_at` (build 139's
    `RefCell<Option<Index>>` in FileVersion, its `Sync` form), its buffers kept in the FileTree's `IndexSpare` (in a
    `std::sync::Mutex`, locked once per build) and taken back by `writer`; no thread-local. `child_rows` and
    `attached_roots` keep their lists in `OnceLock`s the same way**. Why: a reading of file_version.rs:20-21, :71-93
    (lazy per-file caches)
12. [made] What `starting_at`/`ending_at` answer: **`impl Iterator<Item = Position> + '_`, the index's borrowed rows
    mapped to positions, as `child_rows`**. Why: structure: table's `ColumnIndex::get` answers `MatchedRows` of
    `RowNumber`, which no safe code hands out as `&[Position]`; the rows are read in place, with no copy
13. [accepted] Test dependencies: **Tree tests its implementations directly and mocks imported traits locally. All test
    code stays private**. Why: Owner D8

## 3. domain/symbols

1. [made] Rename the crate to match its types? **the types are `TextId`, `Dictionary`, `FrozenDictionary`; the crate
   keeps the name `symbols`**. Why: no other crate asks for a rename; the run number no longer shares a word with a
   file's `Symbol`
2. [accepted] How workers share it: **each worker's dictionary is its own, seeded with the declared words, as build 139
   (M12); a frozen base with a layer per worker is a later perf iteration**. Why: move, don't redesign
3. [made] One dictionary for languages and the run, or two: **two, as build 139: a file's words are translated through a
   slot snapshot with threshold-based materialization (M13)**. Why: carries row 39; never one instance with two
   numberings
4. [accepted] Keep `mint`? **dropped; `intern` is the one call**. Why: every implementation answered `mint` as `intern`
5. [accepted] What the answers keep: **the answers' words (build 139's `answer::Words`, now `ryo_execute::AnswerWords`):
   application/execute (M2; execute decision 20); no answer dictionary here**. Why: move, don't redesign (mechanisms.md
   M2, REVERT: the code's way); the store's `AnswerRows` holds cells only (store decision 9)
6. [accepted] The private layout of both values: **the parked one-buffer form with one incoming hash, membership probe
   and insert on miss; rehash resident ids on growth**. Why: same lookups as build 139, fewer allocations, Send + Sync;
   the gate judges it
7. [settled] Text read and width: **File reads beyond count yield empty. Capture skips NULL and exact absent id, refuses
   invalid width or bounds before reading, skips invalid UTF-8 and accepts valid empty text. Other indexed run reads
   assert in range. U6 applies the packed ordinary-insert check to file and run words; reserve keeps its checked
   insertion. IDs are u32 and the exclusive count is u64**. Why: U6; packed finish.rs:471 checks ordinary insertion and
   reader.rs:34 checks reserve.
8. [accepted] Prepared words at worker open: **Freeze the call dictionary after binding, seed each worker by copying
   slots with their ordinary membership**. Why: Owner D7: "i thought we were aligning on moving the speed upgrades in
   right off the bat"; upgrades.md §4.
9. [accepted] Test dependencies: **Symbols exposes no features or test code. Its tests exercise its own implementations
   with local inputs and private LocalWords. It imports no other crate’s tests**. Why: D8, owner: "crates should be self
   contained".

## 4. domain/relations

1. [accepted] Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places: where do they live? **The 12 move down to `table` (`KindBits`, `FieldCode`, `PropertyId` to `tree`);
   `Symbol`, `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` stay here**. Why: one definition each, and this crate
   imports `table`, below it
2. [accepted] How rows come about (form, extent, size, keys) is catalog knowledge a plan needs when rules load: where
   does it live, and what is a key? **All of it stays here; `is_key` is derived from the form, never from `KEYS` (that
   would mark 11 shared columns unique); the typed cells and the cross-file name stay here**. Why: the plan reads them
   at load without importing an outbound crate; one definition for each of the two key concepts
3. [accepted] One sealed trait plus `all()`, or a second way in for each caller? **The three ways callers use today (the
   sealed item, the by-value lookups, the generated macros) are the contract; The owner binds selected Relation inputs
   once per compatible load and language before spread. Workers read BoundPrograms**. Why: RyoQL uses Catalog directly
   for the by-value access pattern
4. [accepted] `capability_relation` and `is_declaring` were deleted at the tip because nothing called them: restore?
   **Keep both as private helpers with the round-trip test**. Why: the check that capabilities and optional relations
   are one set; no orphan public type
5. [made] Sixteen tree words and macros sat in this crate with no home: where do they go? **The tree words to
   `domain/tree`; `Half` to the table; `kinds!`, `Bytes`, `NameNote` to outbound/language; `Words` is the store's
   private form**. Why: a catalog that owns one thing; owner: "make it now"
6. [accepted] A test of a catalog refusal that cannot happen with a static catalog (the catalog adapter's `fails`)?
   **The compiler proves it: the row stays restated as out of reach by type**. Why: the static `Catalog` cannot fail
7. [accepted] `Description` lost its only caller with describe: keep it? **Keep it; it has callers again (screen's
   `class_of`, project's `needs_notes`)**. Why: a designed contract is not removed on dead-code evidence
8. [accepted] `indent-region` and `mention` (each filled by one language; every other answers a `Not*` absence): keep
   them in the catalog? **They leave the catalog in this build: python declares `indent-region` and rust `mention` as
   named relations, read on build 139's named path (`supplier.named(schemas, ..)`, partials kept apart); 78 relations,
   12 key columns, 74 filled; mechanisms.md row for the move; gate-outcome.md cells for Ruff suppression and the
   `mention` rules**. Why: owner (D2): "2. no fix it right now"; the leak rule (languages/sheet.md 5L): "we also
   need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"
9. [settled] `columns(relation)` and `RelationsItem::columns()` built a `Vec` per call at build 139: keep the static
   slice? **Kept: `&'static [Column]`, the same columns in the same order**. Why: R4 and U2 select static storage.
   Repeated lookup allocates zero item or erased catalog vectors.
10. [made] How does the catalog admit an item? **Each admitted item supplies From<[Item; 0]> for the opaque
    CatalogMembership. Generic callers repeat the bound**. Why: structure, coherence prevents downstream membership
11. [made] Build 139 numbers a relation and a closed word with `as` under `#[expect]` and `#![allow]`: how without them?
    **`number_of`: one generated `match` of positions; `Term::number`: one `match` that `term!` generates from the set's
    variants; `unknown_symbol`: `u32::from_le_bytes([raw_reason, 0, 0, 0])` (still `const`); `declared_terms`:
    `(first..).zip(words)`**. Why: a reading of the code: the same numbers, no cast, nothing silenced
12. [made] How do callers read a Folder or NameRef? **Reciprocal From conversions preserve the borrowed text. Display
    and Folder’s AsRef<Path> are retained**. Why: structure, opaque text values
13. [accepted] Where do tests obtain a writer? **Test this crate directly with local mocks. The `Rows` promises are one
    test-only crate, `idiomatic-sh-ryo-relations-test` (5.5), run by the language's filler writer. The crate declares no
    Cargo features**. Why: Owner D8: "crates should be self contained" / "we should just assume that contract is correct
    and we're just running that crate"; on the shared contract checks: "and include that in all of the specs then"
14. [accepted] When do measured upgrades land? **Apply upgrades.md from the first implementation. Section 4 shares the
    prepared subset; relations supplies catalog inputs. Section 7 keeps whole fills over the general catalog; benchmarks
    lands the I001 rewrite and proves the §7.4 targets in this build**. Why: Owner D7: "i thought we were aligning on
    moving the speed upgrades in right off the bat"

## 5. domain/operators

1. [accepted] is `run` generic over the store, with the store in the worker's buffers: **`Run<S>`, generic at the trait;
   the store lives in the worker's `FileBuffers`, opened from the injected factory**. Why: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them
2. [accepted] are the two calls the whole contract: **yes: shape, gate and screening are reads of `PreparedProgram`,
   with `OperatorCatalog` and one compare call beside them**. Why: the other reads execute nothing
3. [made] two "plans" (main's `PlanUseCase::plan` beside the `plan` crate): **renamed `Prepare::prepare` and
   `PreparedProgram` on every listing**. Why: one name per concept
4. [accepted] the `derived` crate (ordering and views for three operators): **folded into closure, cycles, ordered_dfs
   and ordered_match, its three promises carried as tests; the fault gets two typed cases**. Why: it served only those
   operators; the fault names no other crate
5. [made] operators importing `relations`: **Plan supplies the canonical Relation and stable slot on catalog and tree
   sources, beside their mapped runtime address**. Why: owner preparation reads the stable catalog identity and slot
   carried beside the runtime address
6. [made] main's `PlanInputs::roots` and `Candidates`: **replaced by the tree input (`PlanInput::Tree` read through
   `TreeRead`)**. Why: one way to read the tree
7. [accepted] where `RewritesItem` (main's plan-time rewrites) lives: **`prepare/collections/rewrites/`, the concept
   that runs them, when they are built (not in this build: decision 17)**. Why: the domain design places a collection
   with the concept that runs it
8. [accepted] a step's inputs and its output share one store: **the inputs hand over handles and the run makes its
   readers; `fill` takes the buffers that hold the store**. Why: nothing aliases the store
9. [accepted] the step ledger writing a file from this domain crate: **moot: the ledger is dropped; the measuring kit's
   points replace it (profiling.md section 7)**. Why: no I/O in the domain
10. [accepted] `FileBuffers::store` lending the worker's store to its owner: **no lend: the store enters only through
    the injected `StoreFactory`; `store` is `pub(crate)`; callers use the buffers' `prepare`, `write`, `read`,
    `write_answers`, `pack`, `population`, `release`**. Why: owner: "that should be DI'd in"; check-di.py passes with no
    way around it
11. [made] how `run` evaluates and what a kernel pulls through (S6): **build 139's driver moved as it is: `make_`'s
    order (made, population, view, seed, `Stops`, the one gate input, the kernel); a kernel pulls each producer when it
    reads it through `KernelRun`'s crate-private calls on the driver (`RunService<K, T, I>`): make, answer, probe,
    keyed, adjacency, known-empty, fill; `Stops::stopped` takes `&mut` inputs and the resources, since a leaf fills and
    a path test reads the path**. Why: M7 (REVERT): build 139's evaluation order and early exits, with no mechanism
    invented
12. [made] when the graph-dependent records are made (frame, consumers, view, keyed and union forms, antijoin view key,
    need records, empty answers): **outside the successful shared matcher-free recipe, at first ask by the driver, kept
    in the worker's `FileBuffers` across files, as build 139's `Exec` and `Plan` keep them (finish.rs:491-505,
    :1220-1250); the emitted set when the buffers first see the program (finish.rs:1300); a fault is met in the file
    that reaches the node**. Why: build 139's first-ask preparation moved as it is (mechanisms.md M8, REVERT);
    `RunService` is shared (`Run<S>: Sync`, `run(&self, ..)`), so the worker's state is its buffers
13. [made] who can write a kernel, and who answers a keyed read: **only this crate's items: `PreparedStep` and
    `KernelRun` stay opaque, `with` swaps in the crate's tests; a keyed read runs the standard item, as build 139's
    `keyed` calls the select, antijoin and union forms directly; a step another operator prepared answers
    `WrongOperation`**. Why: the kernels' pulls are crate-private; no public surface for them in this build
14. [made] the meaning of the 14 functions: **build 139's arms of `call` (finish.rs:4180-4278; `numeric_gte` and
    `float_text_gte` compare as f64); main's family items give the shape, and a main case row on which build 139 answers
    otherwise is restated to build 139's answer**. Why: answers equal build 139's on every workload by construction;
    main's exact integer ordering is a later change
15. [made] how the render-syntax kernel uses `Resources::renderer` and `RenderRows::render`: **Acquire
    Resources::renderer once before the loop. Call RenderRows::render once with ordered requests and a fallible sink.
    Borrow context; preserve earlier assignments and stop on first error**. Why: the ordered stream keeps immediate
    interning and first-error order (finish.rs:2352–2365)
16. [made] how plan reads a call's input steps (S7): **SetArguments and WorklistArguments retain written_inputs: first
    position, last value for duplicates; graph slots are sorted separately**. Why: one definition, read by plan and by
    prepare; build 139 has no renumbering of a call's steps here
17. [made] main's four plan-time rewrites (existence_probe, keyed_select, ordered_existence, tree_probe): **not built in
    this build; their files stay on main**. Why: build 139 rewrites nothing at prepare (its equivalents are plan's
    existence marks and the run-time keyed read); main's rewrites read the left-behind `Lowering`
18. [made] when each node's bound record (bound tests, compiled patterns, interned literals, filters, join keys) is
    made: **Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal
    patterns. Workers clone literal patterns at first use. Regex selects and context-dependent records bind at first ask
    across files. Discard failed speculative recipes. Admission schema faults retain step and sources even with zero
    files**. Why: D1, the code’s way for worker records; owner D7 for shared records, “we want the best of all”
19. [made] the cross-file phase and the end of a request: **Before closed evaluation protect all carried node IDs,
    invalidate dependent keyed/union forms and seed the request populations. On rule fault call ended() then
    request_ended(); discard file memo, known and indexes; retain visit counters, records and answer pages**. Why: a
    reading of the code: build 139's `closed_inputs` (session.rs:44-56, finish.rs:1316-1319, :1606-1607) and
    `release_request` (batch.rs:857, closed_workers.rs:304, check_session.rs:1579, :1596)
20. [made] who holds the comparisons once binding is at first ask: **PrepareService::new(K,I) and RunService::new(K,T,I)
    use the same configured kernels holding Compare**. Why: structure: the driver that binds at first ask (decision 18)
    reaches the comparisons through the kernel set it holds, handed in through `new`
21. [made] how the driver turns the tree's kind and field codes into words: **Use relation, form and physical ordinals;
    per-file overrides select Filled, Own or Whole. Text depends on text_kinds (missing means Omitted). TokenLinks uses
    provider enumeration in link order through facts/fill. Fixed field words compile to a code bitmap; File retains
    wanted words and consults each file’s current code table**. Why: a reading of the code: build 139's
    `run.kind_sym`/`run.field_sym` and `kind_codes` (check_session.rs:891, finish.rs:924, :3507-3515)
22. [made] the type of a render refusal's reason: **`RenderOutcome::Unsupported(RenderReason)` and
    `OperatorFault::UnsupportedRender { context: RenderContext, reason: RenderReason }`, printed `unresolved render in
    {context}: {reason}`; `opaque RenderReason` is this crate's type, which the language fills from relations'
    `UnknownReason(u8)`**. Why: structure: build 139's text and code kept (packet.rs:484; language
    semantics/types.rs:88; ledger L81); RenderReason preserves the provider code
23. [accepted] preparation shared across workers: **Prepare each rule in the load dictionary. Prepare the merged graph
    once per compatible load and target on the owner. After binding, seed each worker dictionary from the frozen
    call-level dictionary. Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled
    literal patterns**. Why: owner D7: "because we had many forks of perf gians we want the best of all"
24. [accepted] Where do operators tests obtain adapters? **Tests and probes implement foreign traits locally. Tests
    cover operator behavior and its implementations directly. This crate imports no test code; the promises of
    `PlanInputs` and `Resources` are the test-only crate of section 5.5, which execute and the cross-file crate run**.
    Why: owner D8: "we should just assume that contract is correct and we're just running that crate"

## 6. domain/ryoql

1. [settled] the older lowering (18 modules, 5,625 lines): **deleted, as domain/plan/spec.md applies it; its texts move
   to plan's `typing/errors.rs`; its computed-column stop and start-up items are plan's**. Why: one lowering, plan's
2. [settled] where the validate report and the kind check go: **plan's; `locate` stays here as `Check::locate`**. Why:
   in ryoql they make a cycle with plan; in validate the lint path would import another inbound crate
3. [settled] parsing as its own step: **`Parse` is a concept of its own: modules once per catalog, rules once per
   load**. Why: the lint path needs parsing without the checks; only edges call factories
4. [accepted] `read_root` and "modules already parsed": **both kept, as two calls: `check(QueryRequest)` parses the
   query's modules, `check_parsed(QueryRequest, &ParsedModules)` reads only the root; `QueryRequest` has no `modules`
   field**. Why: a designed contract is not dropped for having no caller; it is the room to stop re-parsing 410 rule
   texts at start-up (64 ms); no optional field
5. [settled] who owns a request's declared inputs: **`HostedRelation` is relations'; `BoundObservationInput` and
   `ObservationName` are this crate's**. Why: each type with its concept; ryoql is the lowest crate every user imports
6. [accepted] file length of the moved front, parser and vocabulary: **each tip module is a crate-private sibling
   concept named for it (`binding/`, `checking/`, `expanding/`, `linking/`, `remapping/`, `rooting/`, `validation/`,
   `observation_inputs/`, `operation_shapes/`; the parser's parts `program_text/`, `program_line/`, `conditions/`), its
   `interface.rs` one `pub(crate)` trait, its service preserves mutation and refusal order using borrowed lexical and
   expansion state; the vocabulary split into `program`, `query_syntax`, `query_tokens`, re-exported flat**. Why: no
   file over the length rule, no public item changed
7. [accepted] checklist A2 (one method per use case) for a domain interface: **`Parse` keeps two methods and `Check`
   four, each covered directly by private service tests; A2 reads several methods per use case, one trait per concept,
   for a domain crate**. Why: the methods follow the callers in decision 4
8. [made] where the operator catalog sits: **`CheckEnv::Operators`; `CheckService::new(syntax, catalog, operators,
   instruments)`; `SyntaxService::new(instruments)`; `CheckService` builds `operation_shapes` and hands each private
   concept `&E::Catalog` and `&E::Operators`**. Why: a reading of the code (ledger L29): build 139's front checks look
   operators and relations up (validation/service.rs:256-263, syntax/service.rs:280, :293-307, :344) and its parser
   never does
9. [made] where a declared parameter type is resolved: **`ParameterDeclaration.kind` stays the written `TypeName`;
   `check` resolves the linked program's declarations after validation, refuses the first unknown one unwrapped as
   `Invalid` ("no parameter type `{name}`") and fills `CheckedQuery.parameters` from the same pass**. Why: the code's
   way: a root and a fragment read the written type against different vocabularies (syntax/constants.rs:221-265,
   checking/service.rs:73-78); the tip resolved it in assembling/service.rs:44-52
10. [made] what a refusal prints: **`Display for RefusedQuery` with build 139's text less the Catalog arm, `Display for
    RefusalMessage` the text as is**. Why: the code's way (ledger L28; values program/types.rs:231-241)
11. [made] the older lowering's only words in syntax/constants.rs and `plan_orders::OrderBound`: **left behind
    (syntax/constants.rs:147-218, :284-291; values plan_orders)**. Why: structure: their only readers are the deleted
    older lowering, and `dead_code = "deny"` refuses them moved
12. [made] where `locate` places a comparison in the root: **`Located` at the step's origin, root steps included;
    `Unlocated` only for none or more than one comparison**. Why: the code's way (ledger L32): rooting/service.rs:94-112
    gives every root step an origin, location.rs:41-46 reads it
13. [made] vocabulary traits: **Written names, ObservationBindingName and ObservationName support ordered collections;
    QueryText also defaults and orders. ParsedModules defaults to an empty map. ParameterType has Clone, Copy, Debug,
    PartialEq, Eq, Hash. QueryRequest and CheckedQuery support Clone, Debug, PartialEq for the contract comparison.
    SyntaxError adds Clone for retained UnreadFragment. The bundled values retain content ordering and hashing.
    WrittenTest, WrittenFunction, Linking, CatalogContent and RefusedKind use only Clone, Copy, Debug, PartialEq, Eq.
    UnreadQuery uses Clone, Debug, PartialEq, Eq**. Why: reading of query_tokens/types.rs, observations/types.rs:9,
    program/types.rs:130 and query_bindings/types.rs:58
14. [accepted] speed upgrades at build time: **Ryoql supplies shared parse products from the start. The caller
    assignments for one lowering, one admission and worker sharing follow upgrades sections 2–4**. Why: Owner D7: "i
    thought we were aligning on moving the speed upgrades in right off the bat"
15. [accepted] local test dependencies: **Tests and probes mock Catalog, OperatorCatalog and Instruments locally. All
    test support is private. The featureless crate tests its own implementations directly**. Why: Owner D8: "we should
    just assume that contract is correct and we're just running that crate"

## 7. domain/plan

1. [accepted] Where the file and cross-file cut is decided: **The plan decides it when rules load (`PlannedRule.cut`),
   with operators' `OperatorCatalog::shape` giving a step's output columns without running it**. Why: rows 7 and 1 (the
   largest memory gain on record, dagster 1,245 -> 477 MiB) are the cut; it is a static fact of the plan and has no test
   today
2. [accepted] Who owns the step type, and the plan's name: **Operators own `OperatorCall` and its arguments; plan owns
   `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself, in expansion with their refusals**. Why:
   one definition per operator; `FinishPlan` becomes `Plan`
3. [accepted] Validate's plan half, and who builds the report: **`judge` answers only steps, headings or the refusal;
   inbound/validate assembles the `query validate` report; the kind vocabularies live in relations**. Why: relations
   read and operators used are ryoql's facts; the unknown word's place is ryoql's `locate`
4. [settled] Plan shape downstream: **Split per rule at load; one per-rule graph at load and one merged graph per call
   for each compatible load and target**. Why: upgrades.md section 2, owner D7
5. [accepted] Which old proof to restate: **Main's 20 kind-check rows and 8 cut rows restated against `lower`, `judge`
   and `Cut`, plus a new cut contract test; main's optimizer tests recorded as not carried**. Why: the cut has no tests
   at build 139; the kind refusal's 5 tests at build 139 (executor check_session/kinds_test.rs: 4 kind tests, 1
   missing-parameter test) are carried by domain/programs (tests-coverage.tsv)
6. [made] Where operator knowledge in the cut lives: **Plan matches the typed `OperatorCall` variants it needs (select,
   axis, antijoin, the joins); borrow selected items and expressions directly**. Why: the passes already match select
   and axis; read the typed payloads in place
7. [accepted] The computed-column stop (section 7, row 22): **Computed columns are typed and checking continues; up to
   694 mutant oracle rows change from accepted to refused**. Why: one lowering with typed columns
8. [accepted] Review check A2 for a domain concept: **A2 reads, for a domain crate, "one trait per concept, named for
   its directory, its methods the ones its callers ask for"; `Lower` keeps `lower`, `logical` and `judge`**. Why:
   `lower` and `judge` share the one lowering (REQ-PLAN-4); three services would hold three copies of it
9. [made] A lint load and the typed checks (owner decision D3): **A lint load only LOWERS each rule. The full typed
   checks run only for a rule that lowering already refused, to produce its message, as build 139
   (`sdk/.../session/entry.rs:173-203`, `rule_error` -> `validate`). A rule with a typed fault that lowers still runs.
   `ryo query validate` always runs the full check**. Why: the code's way (owner: "3. not following")
10. [made] Binding merge: **Rewrite supplied addresses before sharing, use the active slice or ordinary cut and return
    owned slots by binding**. Why: reading of shared.rs:17-53 and batch.rs:442-446
11. [made] Judge with observations: **Preserve the typed checked count or its deferred error on the unified walk.
    Without observations count runnable steps**. Why: Reading of assembling/service.rs:136 and
    typecheck/use_case.rs:141-160.
12. [made] How the kind check matches a word: **Per rule, in build 139's `asked` order; exact words compared directly;
    each pattern bound through `Compare::bind` when asked and tested against each kind with `BoundComparison::holds`, as
    `names_kind` builds its matcher per call (kind_check/service.rs:116-117); nothing kept across rules**. Why: the
    code's way (review finding 10)
13. [made] An observing rule's pack with an unplanned rule: **The `Emits` rule is unplanned with
    `PlanError::UnplannedPack` (one "unplanned {alias} {reason}" line per unplanned rule in recording order, joined by
    "\n", producers `producer {i}`, lower.rs:100, :211-216); a single `NotGiven` refusal is
    `PlanError::Unplanned(NotGiven)` (lower.rs:211-213)**. Why: the code's way (review finding 8; ledger L27)
14. [made] What the two seams' values carry: **`Steps` carries per rule its split plan with each step's output shape,
    each relation input's `PlanRelation`, its catalog scope and child extent, the hosted relations with `File` cells and
    the emit, so `cut` needs nothing else; `PartitionedRule::new(RuleCut, RuleSlice, scopes)` constructs a cut; Steps
    exposes calls, reader adjacency, shape and shape-preserving replace, emitted, emit and direct base facts**. Why:
    structure (review findings 1, 2)
15. [made] Where each relation input's source and shape live: **`Plan.relations: Vec<PlanRelation>` (name,
    `RelationSource`, `Shape`), so logical declares only reached inputs and retains the fallback relation address;
    `logical` builds tree inputs with `Catalog::tree_reading` (build 139's `native_of`, finish.rs:603-611); the cut's
    `origin` (demand.rs:191-298) and `native_child` (:485-495) move into `partition/service.rs`**. Why: structure
    (ledger L21, L62; review findings 3, 4)
16. [accepted] Lowering and admission at load: **Lower observers with their batch, read producer output by ordinal, and
    partition from retained shapes. Prepare the merged bindings once per compatible load and target language before
    spread**. Why: Owner D7: "because we had many forks of perf gians we want the best of all" and "i thought we were
    aligning on moving the speed upgrades in right off the bat"; upgrades.md sections 2 and 3
17. [accepted] D8: self-contained contract tests: **Plan exports no test code and has no Cargo features. Its private
    tests cover its own services and mock imported traits locally, including Instruments**. Why: Owner D8: "we should
    just assume that contract is correct and we're just running that crate".

## 8. domain/programs

1. [accepted] Admission unit: **One lint envelope for missing admissions; domain load once per compatible group in
   order. Retain per-rule/referenced-schema admissions across calls**. Why: D4; upgrades.md section 3, M3.52
2. [accepted] When to bind: **Owner binds all selected bindings once per compatible load and language before workers
   start; share the frozen result**. Why: D7: "i thought we were aligning on moving the speed upgrades in right off the
   bat"; upgrades.md section 4
3. [accepted] Lowering and merge: **Prepare split rules at load; merge once per compatible load and language, shared for
   file-local evaluation**. Why: D7, upgrades.md sections 2 and 4
4. [accepted] Observation producers: **Parse and lower each source once; read producer outputs by load ordinal in the
   same lowering**. Why: D7, upgrades.md section 2
5. [accepted] Language facts: **The link composer builds LinkedLanguage from linked names, vocabulary, supplies and
   declared shapes; bind uses the actual language**. Why: Domain consumes data from its caller.
6. [made] Host identity: **Qualify the ordinal by load. Reuse admissions by rule and referenced schema; distinguish
   actual host tables and selected layout at bind**. Why: Reading of batch.rs:252–305 and shared.rs:17–51.
7. [settled] One plan across module catalogs: **Keep the per-catalog lowering and split plans. The merged graph can
   reuse equal remapped steps. A single lowering graph across catalogs remains open**. Why: as build 139 does
8. [accepted] Main's execution seam words and `PublicationUseCase`: **Superseded, not carried: `Load` and the run
   dictionary do their jobs; the seam's words and its two Tastemaker lines stay behind**. Why: the run-wide dictionary
   leaves nothing to make portable
9. [accepted] Entity spelling tests: **Restate both hash-7 cases at the outbound language names service using logged
   places in an arena**. Why: Preserve entity identity coverage at its owner (M1.76).
10. [accepted] Dictionary loan: **Bind passes the owner dictionary to Prepare in the logical callback. No borrower
    retains or transfers the loan**. Why: Structure; PATTERN.md REQ-PAT-9 and R1.
11. [made] Refusal precedence: **Keep parse, lowering, admission, own-plan and binding failures on their inputs. Map
    partial faults by dense attempted-binding order; global faults reach all attempts**. Why: Reading of
    check_session.rs:983–990; production merge substitutes aliases and remaps validated ordinals.
12. [made] Cross-file plan: **Prepare each rule’s split plan at load. Err or Ok-with-refused prevents both file and
    closed execution of that rule**. Why: Reading of lower.rs:244 and batch.rs:782–783; M1.50.
13. [made] Admission and coverage: **Load computes flags and both eligible coverage descriptions from plan shapes,
    ordinary step scopes, eligible slice steps and referenced host declarations**. Why: Structure; batch.rs:149–213 and
    completeness.rs:16–62.
14. [made] Word identities: **Intern ordinary empty, links and terms from Terms; reserve only absent and publish
    absent_word. Execute reserves language unknowns and interns kind words**. Why: Reading of reader.rs:29–48 and
    check_session.rs:885–893.
15. [made] Preparation and first ask: **Share section 4 records on the owner. Remaining records are private to a worker,
    bound on first ask and kept across files**. Why: D1: "1. im not folowing". The code’s way for private records; D7
    accepts the section 4 shared subset.
16. [accepted] Test isolation: **Keep tests and mocks private. Probe only the programs interface**. Why: D8, “Every
    single crate needs to be self-contained.”

## 9. application/screen

1. [accepted] Operator screening ownership: **Operators supplies the screen gate and typed operand roles. Screen
   combines union witnesses and antijoin rejected filters**. Why: structure
2. [made] Certificate publication: **Screen offers exact nodes for projected words on an eligible whole, uncut binding.
   Execute checks layout before preparing rows and late coverage before publishing**. Why: reading of the code
3. [accepted] Preparation scope: **The call owner prepares one immutable Screens per compatible load and target before
   spread, then freezes the dictionary**. Why: mechanism, owner D7: "i thought we were aligning on moving the speed
   upgrades in right off the bat" (upgrades §4)
4. [accepted] One call per file or two with execute's fill between? **two calls, `contents` then `checks`, as build 139
   (M15); one call is a later perf iteration**. Why: move build 139's mechanism unchanged
5. [accepted] Where rule applicability lives: **in execute, not here**. Why: it is a property of the rule and the parse,
   reported to the user, not a proof about rows
6. [accepted] May same-layer crates import each other when acyclic? **yes (execute calls screen), written into the
   plan's import rules**. Why: the screen is called inside execute's file lend; the graph stays acyclic
7. [accepted] Clause identities: **Intern into the call dictionary before freeze; workers seed from that dictionary**.
   Why: mechanism, D7 and upgrades §4
8. [made] Pattern binding: **Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate,
   call holds once**. Why: reading of the code, regexes.rs:28,83
9. [made] Requirement reuse: **ScreenRequirements belongs to one loaded Programs. Each program locks its own target
   entries; count only insertion**. Why: reading of the code, check_session.rs:65,134-142
10. [made] Compiled pattern reuse: **Publish a per-key initialization slot under the memo lock. Release the lock before
    compiling; reuse immutable results**. Why: structure of the per-key cache for upgrades §4 shared preparation; D4
    retains cross-call reuse
11. [made] Worker text decisions: **Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on
    collision; bypass unsupported scopes**. Why: reading of the code, pair_checks.rs:95-128
12. [made] Crossing domain: **Map bound.node(binding, step); mark a dead origin only on projection_domain == Needed**.
    Why: reading of the code, pairs.rs:341-344
13. [made] What `screen.prepare.arrange` covers: **`Price::arrange` only, entered by `PriceService`; the paths pass
    after it is optimize's and is measured inside `screen.prepare_screens`**. Why: structure: a swapped `Price` cannot
    run optimize's pass
14. [made] The moved names that clash with the contract's: **build 139's struct `Clauses` (pair_skip.rs) becomes
    `ClauseList`; `cost::Price` becomes `TestPrice`; the crate-private compiler concept is `compile` (`Compile`,
    `CompileService`), so the public `WitnessProgram` is the only one of that name**. Why: structure: names only
15. [made] Witness coverage: **Whole includes the empty no-reader lend. Recovered syntax suppresses witnesses; resolve
    deferred candidates after fill**. Why: reading of the code, check_session.rs:1108,1153,1280
16. [accepted] Test and probe collaborators: **Mock foreign traits locally. Keep this crate's own test code private; the
    promises of `ScreenFile` are the test-only crate of section 5.5. Probe only screen’s public interface**. Why: Owner
    D8: "crates should be self contained" / "you can just mock the fixutr"

## 10. application/execute

1. [accepted] Does execute ask the language for the file, or take a file already opened? **execute asks: `ScanFile`
   carries identity and bytes; `scan` lends the file through the language's numbered lend**. Why: "one file" stays in
   one crate
2. [accepted] When are the merged plan and screens prepared? **Before spread, share binds the admitted WorkerRules and
   prepares screens once per compatible load and target. Workers first-ask the remaining records under D1**. Why: owner
   D7: "i thought we were aligning on moving the speed upgrades in right off the bat"
3. [accepted] Who gives a file its share of the cross-file data? **project, through `ProjectTables`**. Why: one crate
   builds that data once
4. [accepted] The screen and the steps both fill a file's facts: **two ports, one cache behind them, with a test that a
   relation is filled at most once per file**. Why: one fill per relation per file
5. [made] What form do findings take on the worker? **the store's packed answer rows (`RuleAnswer::Rows { rows, words,
   partial }`, made once per rule per file), as build 139 (M1); measured at the gate: row 18 on dagster, peak and
   retained answer bytes no worse than build 139 (58,324,039 bytes)**. Why: row 18 rests on these rows
6. [accepted] May same-layer crates import each other when acyclic? **yes: execute calls screen; project reads execute's
   output**. Why: the graph stays acyclic
7. [accepted] Main's per-step counting interface: **dropped; per-file counts kept in `ScanCounters`; main's two observer
   tests are not restated**. Why: nothing reads the per-step part
8. [accepted] How many memory pools per worker? **one, lent back and forth between running a rule and filling facts;
   owned by operators' `FileBuffers`, whose stores on one worker all draw on its thread's one column pool (decision
   22)**. Why: two pools would split the memory budget
9. [settled] Generic ports against `use-case-ports`' `Arc<dyn ..Port>`: **generic ports, one environment
   `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it**. Why: a `dyn` per cell read costs about +0.7% on dagster
   (table spike); row 39 rests on static reads
10. [accepted] Build 133's work-allowance warning: **not brought back; a later feature**. Why: no code exists on main or
    build 139
11. [accepted] Three build 133 contracts with no fate: **the per-file scan is `scan`, the text ids are the run
    dictionary's, the plan codec is dropped**. Why: each has one home
12. [accepted] Build 133's scan and load scenarios: **restate the 15 whose behaviour exists; 9 stay at build 133 (the
    two keyed-fill scenarios among them: fills are whole)**. Why: only behaviour that exists is tested
13. [accepted] How host text is numbered: **`open` lends lint's `HostTables::fill` the worker's dictionary mutably,
    beside a store writer**. Why: as build 139
14. [accepted] May a port execute calls be lent the worker's dictionary and a store writer? **yes: `HostTables::fill`
    and `ProjectTables::file_tables`, within one call, never kept (PATTERN.md section 7)**. Why: as build 139 writes
    into the worker's run
15. [made] How is a frontier addressed? **File, BindingPlace and RequestPlace identify the cut. CarrySource identifies
    the source language, reserved reasons and absent identity during pack**. Why: structure; frontier.rs:182
16. [made] How a binding refusal reaches lint: **`FileRefusal::Unbound(BindingRefusal)`, the `RuleRefusal`'s sentence
    rendered once per worker**. Why: build 139 answers every file of the binding with its sentence; `RuleRefusal` is not
    `Clone`
17. [made] How the screening pass reaches the language's lend: **`ScreeningPass::pass<F>` borrows the concrete
    FactSource through FileLend inside the typed visit**. Why: build 139 screens and fills inside the `visit` callback;
    the scratch outlives the lend
18. [made] Who says a file's project notes and manifest are wanted: **lint, per file: `ScanFile.project:
    ProjectNotes`**. Why: build 139 decides per file from its project slots and the manifest names
    (check_session.rs:1075-1092)
19. [made] How workers share the one injected `Locate`: **`ScanEnv::Locate: Locate + Clone + Send + Sync`; `open` clones
    it into each scratch**. Why: `Locate` takes `&mut self` and keeps one file's line starts
20. [made] Who types answer rows and holds their words: **execute: `typed`, `Layout` and the answer words (build 139's
    answer.rs:1-58, :268-340) move here; each `RuleAnswer::Rows` carries the worker's `AnswerWords`; the store packs
    cells, lint decodes through `AnswerWords::read`**. Why: store decision 9: `typed` reads the run's paths and texts,
    which are this crate's
21. [made] How a named relation's partial read is carried: **`PartialRead.relation: PartialRelation { Catalog(Relation),
    Named(RelationName) }`**. Why: build 139 adds a named relation's raw reason to the rule's unknowns
    (check_session.rs:1514-1523), a catalog relation's through `unknown_message`
22. [made] How many file buffers a worker keeps: **one worker buffer set and seeded dictionary per compatible prepared
    load and target, including unclaimed, opened from the injected factory beside its shared graph at worker open;
    `open`'s host buffers hold the request's host tables; every store of the worker draws on its thread's one column
    pool**. Why: a reading of the code (ledger L22): build 139 makes a fresh `Exec::new(&plan)` per reader visit
    (check_session.rs:990) over thread-local pools (finish.rs:155-185); one set across languages would mix node records
    of two plans
23. [made] What does a homogeneous job select? **BindingPlace indexes the canonical load, ordinal, slice, actual host
    sources and layout. JobRules selects those places**. Why: structure; replay/batch.rs:302
24. [made] Which selections survive the file? **Cache Common demands by SelectionNumber. Discard each Individual demand
    at file end**. Why: reading of check_session.rs:1048-1053
25. [made] Which relations are filled before the checks screen: **every demanded one when
    `FactSource::fills_are_complete` answers `Incomplete`; otherwise the screen's `asked_first`, those the language's
    `WalkEngine::coverage` answers `Absent` and the node tables; the rest on first read**. Why: a reading of the code:
    build 139's check_session.rs:1209-1219; the partial reads it records gate certification (:1231-1243, :1301)
26. [made] How a project read's failure reaches lint: **`FileRefusal::Project(ProjectRefusal)`, the project's text, in
    `ScanError::ProjectTables`**. Why: structure: build 139 answers every rule of the file with that text
    (project.rs:219, :233; check_session.rs:1416-1420)
27. [made] Who numbers a crossing's output: **this crate: a private `CrossingOutput`, numbered per worker and language
    by the moved `Registry::identify` where it binds the projections; no port names it**. Why: structure (ledger L75,
    L62): build 139 numbers it beside the projection (contribution.rs:47-85, :88-135)
28. [made] Who supplies term conversion? **The edge passes Catalog, Terms, Openers and Instruments to new in that
    order**. Why: structure; constructor injection
29. [made] Where is shared preparation measured? **Enter execute.share around owner preparation and freeze. Charge
    requirement creation only once across opens**. Why: structure; upgrades.md §4.4
30. [made] When are answer words assigned? **Type and validate every admitted candidate before deduplication. EveryRow
    retains duplicates; OnePerKey keeps the lexicographically first typed payload. Attach one AnswerWords per run**.
    Why: reading of finish/session.rs:523-544
31. [accepted] Who declares the two relations covered by D2? **Their languages declare named relations. Read survivors
    through named, retaining partials separately**. Why: owner D2: "2. no fix it right now"; "we dont want an engine
    built around rules we're benchmarking on"
32. [made] Which node records belong to the worker? **The worker completes context-dependent bindings at each node's
    first ask and keeps them across files. A bad pattern faults only in files reaching it. Section 4 shares the
    immutable recipes and compiled literals**. Why: reading of finish.rs:1220-1250, D1: "1. im not folowing"
33. [accepted] Where do test doubles live? **Execute owns its mocks. Its tests are private and exercise execute with
    local mocks of every trait it only uses; for the traits it implements it also runs the contract crates' checks
    (section 5.5), and the checks of its own traits are the test-only crate of section 5.5**. Why: Owner D8: "crates
    should be self contained"

## 11. application/project

1. [accepted] The crate's name, since the language contract already has a `ProjectUseCase`: **the crate is `cross_file`
   (package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`); its trait is `CrossFileUseCase`**. Why: one name
   per concept; main's own word for this phase was `cross_file`
2. [settled] How a carried table crosses workers: **as build 139 carries it: `Tables::pack` at `CrossFileSink::rows`,
   one re-numbering per block at the join (`Tables::renumber`), kernels read the joined blocks in place; no `lend`, no
   spill adapter**. Why: move today's mechanisms behind the contract (mechanisms.md M3, M4)
3. [measured] Carried rows between runs: **never kept; on an unchanged rerun the last cross-file answers are replayed
   and this phase is not entered**. Why: the warm and one-edit cells of decision 6 check it
4. [accepted] Where the project's disk lookups (`Environment`, `Authority`) live: **in outbound/corpus's memo, behind
   the language's `FileProject`, which inbound/lint implements privately; this crate and execute see only that**. Why:
   no disk inside an application crate
5. [accepted] Main's per-rule memory budget guard, which has no caller at build 139: **restored: an injected
   `RuleBudget` asked once per cross-file rule; a refused rule answers `FileRefusal::OverBudget`**. Why: the guard was
   lost with the contract, not because it failed
6. [measured] The warm and one-edit runs: **Django warm rerun and one edit no worse than build 139's own cells beyond
   their noise floor, build 139 re-measured in the same window (gate-outcome.md), with the cache's decision 3**. Why: a
   gate check, not a choice
7. [accepted] `project` imports `execute`, a crate in the same layer: **same-layer imports are allowed when there is no
   loop, written into the plan**. Why: execute declares the ports this crate implements
8. [accepted] Who works out a cross-file finding's line and column: **`cross_file`, from the bytes each file was read
   with, through tree's shared locate code (`ryo_tree::Locate`)**. Why: one meaning of a rule's answer; no file opened
   twice
9. [settled] The reuse of one rule's intermediate result in another (`Reuse`): **carried: a node result seeded from the
   reuse memo through operators' `FileBuffers::seed` (mechanisms.md M17)**. Why: move today's mechanisms behind the
   contract
10. [accepted] How files a cross-file rule could not read are reported: **per request: `CrossFileAnswers.unread:
    Box<[RequestUnread]>`**. Why: each request's report says its own
11. [accepted] Where the project's own facts are kept between files: **in the store: the read opens a store from the
    injected factory, the language fills it, each relation is packed once per file, and `ProjectPopulation<S::Packed,
    I>` holds the blocks; `file_tables` reads each file's block in place**. Why: hot data stays in the store
12. [made] The two project reads: **Select layout relations from the supplied load and selected RuleOrdinals. Both keys
    include root, repository base or Given, declared/undeclared search scope and ordered roots, and full ordered
    inventory. Layout adds the selected relation set. Closed collection validates the union of wanted relations and its
    evidence. Align inventory_files with inputs.inventory independently of admitted files. At collection use
    corpus.missing_contribution only for missing contributions, preserving the actual open error. Lint retains
    ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before
    gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient
    tables after their last reader**. Why: a reading of the code (ledger L37)
13. [made] How a request names its project for the run: **by `CrossFileRequest.inputs` alone; whether it reads a project
    is its rules' plans' demands, as build 139's `project: None` when `project_bases` is empty (batch.rs:318); the run
    is lent no `ProjectTables`: it reads the closed population itself**. Why: structure: the per-file population is not
    what the closed run reads (project.rs:58 against :403)
14. [made] The words a hand-over carries: **Borrow sink.numbers(CarrySource) for pack, mapping referenced files and
    spellings by first encounter, public unknowns by reserved identity and the checked absent ID separately. End the
    borrow before rows. Finalize only the transfer dictionary suffix once per shard. Join blocks once in file order**.
    Why: a reading of the code (ledger L38)
15. [made] The plan the cross-file run runs: **each rule's own load-time plan, `Programs::plan(rule)`, from a
    `FileBuffers` opened per job; a `Crossing.step` or `PlanEmit.step` `n` is node `PlanNodeId(n)` of that plan, which
    was lowered alone; `request_ended` after each request (batch.rs:782-783, :857; closed_workers.rs:272-273, :304)**.
    Why: a reading of the code (ledger L24, L25)
16. [made] How a large cohort is spread: **Group by loaded program and canonical host schema. Durable publication
    supplies capacity one, memory/off the configured count. Spread only with capacity > 1, registered_work >= 128 and
    multiple nonempty program groups. Use min(capacity, groups) interleaved shards. Serial uses accepted_files(files,
    skipped), workers their job files**. Why: a reading of the code (ledger L39)
17. [made] A withheld input: **Keep earlier unknowns. For an empty listed frontier request over nonempty inventory emit
    a file partial for each inventory path with “project phase diagnostic emit: named producer is incomplete: every
    source partition was explicitly skipped”; skipped stays empty. With all syntax rejected append one diagnostic per
    sorted rejected path and keep those paths as skipped**. Why: the code's way (ledger L40)
18. [made] Where the answers' words are: **Use each request’s loaded plan, binding, actual host values, admitted files
    and RowKeeping. Validate candidates before deduplication. EveryRow keeps duplicates; OnePerKey keeps the
    lexicographically first typed payload. Publish with one AnswerWords per serial run or shard, cloning the handle into
    each Rows**. Why: the code's way (ledger L41)
19. [made] How a skipped file and a partial place are named: **by path (`ryo_language::FilePath`), as build 139's
    `skipped: Vec<String>` and unknowns `(path, reason)` (closed_workers.rs:84-90, :97-101): an inventory file the
    request did not list has no `FileId`**. Why: a reading of the code
20. [made] Who checks the project root: **inbound/lint, through the corpus, before the run; it hands the answer in
    `ProjectInputs.root_check`, and a refused root refuses every project read with build 139's text as execute's
    `FileRefusal::Project(ProjectRefusal::from(String::from(text.as_ref())))` (project.rs:413-418)**. Why: PM ruling R3
    (choice A: the answer text stays build 139's)
21. [accepted] Who keeps project populations between calls: **Lint retains the owned per-file layout and
    ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before
    gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient
    tables after their last reader**. Why: owner decision D4: "4. you should do what is best for ryo's perf profile and
    tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts"; parts (1) to (4) are the
    PM's application
22. [made] How many locates the run keeps, and an unplaced row: **Reject reversed spans first. For a file subject with a
    non-null span key, fetch that file’s bytes, try keys in order then subject, skip spans ending beyond the bytes and
    use the first locatable start. Default to (0, 0). Keep a Locate clone per file, next_file once**. Why: a reading of
    the code (ledger L14)
23. [made] How the repeat check compares a remembered entry: **Require may_repeat(scope), empty unknowns, incompleteness
    and skipped lists. Use store-owned same_rows and saturated cells through FileBuffers, including shared handles,
    file-only and zero-width inputs. Preserve schema, piece order and owner, the 4096/16384-cell and 32-row limits**.
    Why: a reading of the code (population.rs:430-446; store review note 12)
24. [made] Who builds the population proof: **Project returns each original ProjectDependency (Present fingerprint or
    Missing) and ordered observations under the original request. Lint compares these to publication state and validates
    the stored proof on replay**. Why: reading of the retained fork at ba657e79b, sdk/domain/project/types.rs:71

## 12. outbound/language

1. [accepted] One per-file contract and one linked language; where `indent-region` and `mention` live: **yes: the walk
   is the one per-file contract (`ParseUseCase` and its twins go); "named" relations are kept; `indent-region` and
   `mention` leave the engine's catalog, and the language that owns each (python, rust) declares it as a named relation,
   read on build 139's named path (`supplier.named(schemas, ..)` for the programs that survived the screen, partials
   kept apart, check_session.rs:1320-1350), no new mechanism (REQ-LANGUAGE-7; mechanisms.md M51)**. Why: owner (D2): "2.
   no fix it right now"; the leak rule quoted on languages/sheet.md 5L: "we also need to prove that language
   concepts and benchmark rules have no leaked into any of the ryo crates"
2. [made] Whose type the tree is: **domain/tree's `FileTree`, named here and handed in (`NodeTable` goes)**. Why:
   generics through nine languages cost too much, and the language no longer imports the store
3. [made] Keys: **stated once, by the catalog item (`fills!` checks each key clause against `RelationsItem::KEYS`); key
   bodies are not required; an item's `KeyedFillItem::KEYS` lists the columns it has a body for, and `filled_keyed` runs
   a body only for those, as build 139 (`I::KEYS.contains(&column)`, fillers/service.rs:93)**. Why: no engine code asks
   a key; a catalog key with no body is answered whole (`Written(Whole)`), never empty
4. [accepted] One "what is wanted" type: **operators' `Demand` and render types, named here, not redefined**. Why: one
   definition per concept
5. [accepted] The two `dyn` crossings that remain: **one `dyn` call per file and one per relation fill, accepted**. Why:
   nine languages are held in one run-time list
6. [measured] Project row dispatch: **ProjectUseCase::file_rows accepts a generic sink. ProjectEngine::file_rows takes
   concrete ProjectFileRows. Only project-wide entries dispatch through dyn RowWriter**. Why: warm and one-edit CPU
   cells hold the project path
7. [settled] May the language import the store: **no longer asked: the tree is a domain crate, so the language imports
   no outbound crate**. Why: decision 2 removed the edge
8. [accepted] The nine languages import this crate alone, through its re-exports: **yes**. Why: one import per language;
   no SDK re-export
9. [accepted] `walk_file`, `buffers`, `project_structure` serve only the kit and tests: **replaced by `open` then
   `visit`**. Why: one execution path for engine and kit
10. [made] What the project's population hands the language: **`ProjectToRead.notes` holds each file's `FileNote` (its
    writer by `LanguageNumber`, as build 139's `FileNotes`); the linked adapter makes one `ProjectRequest` per language
    with that language's notes alone and an empty `Bytes` for every other file**. Why: a language refuses another
    language's notes, so it must be given its own only, as build 139's adapter does (core adapter.rs:26-51)
11. [settled] Test visibility: **Zero Cargo features and zero test exports**. Why: Owner D8
12. [made] What a fill writes: **every column of every row, as build 139 (`packet.rs:210`, `:251`); the engine asks
    every fill whole; `Demand` still reaches `Fillers::<relation>` and `filled`, and a key body runs only for a key the
    private growth test's harness asks; a `FillItem` body takes no demand (M49)**. Why: a narrowed fill changed the
    hottest loop with no measurement and no owner ask; perf upgrades.md section 7 targets I001 evaluation
13. [made] Moved code that stopped on an invalid state: **a typed outcome: `NumberedWalk::new`, `link!` and the nine
    `linked` answer `Result<_, FixedNamesError>`, which prints build 139's texts (5.4); the private reads named in
    moves.tsv rows of decoded, elements and the project steps answer a value**. Why: build 139 stopped with `expect`,
    which the workspace denies (`expect_used`), and `panic` and `indexing_slicing` fail under `-D warnings`; no waiver
    is allowed
14. [made] A parser failure through the numbered walk: **the walk answers `WalkError::Library`; the numbered visit
    answers `WalkError::Unsupported` for any walk failure, as build 139 (numbered.rs:141), so a refused rule prints "the
    language does not read this file"**. Why: the code's way: any other text changes the answer of every rule refused in
    that file
15. [made] How findings’ texts are rendered: **Compose the execution consumer with the concrete numbered walk before
    erasing the linked entry. Enter one measured step. Render, intern and emit each reached row immediately; skip
    NotApplicable and stop on the first provider or sink refusal**. Why: packet.rs:477-484 and finish.rs:2359-2362
    preserve first error and word assignments
16. [made] How a walk makes the `FactSource` it lends: **`Connection::file_source(file, &I)`, public, taking the kit the
    walk holds**. Why: all nine walks call it (build 139's public `fillers::file_source`), and only it sees a fill's
    rows and answer
17. [settled] Test scope: **Local mocks exercise only this crate. Probes compose the language listing. Tests assert
    language behavior with locally defined doubles for dependencies. The promises the nine languages share are shipped
    as `idiomatic-sh-ryo-language-test` (section 5.5), and each language runs them**. Why: D8: “Every single crate needs
    to be self-contained.”
18. [settled] Case storage: **Each case owns its local column mock. Growth uses separate whole and keyed sinks**. Why:
    D8
19. [settled] Allocation comparison: **A private test compares the numbered walk against its local parser on identical
    samples**. Why: D8
20. [settled] Projection points: **Private projection tests inject a local point log**. Why: D8

## 13. outbound/store

1. [made] is a file's tree the store's: **no: domain/tree holds it; the store has no tree section and does not import
   relations**. Why: one thing per crate
2. [accepted] who measures process memory (`MemoryPort`): **inbound/lint, not the store**. Why: the store owns one
   thing, tables
3. [made] where the pools live: **thread-local inside the store, as build 139's measured code; no disk-spill store;
   main's `KeptRoom` and `Poolable` are not carried (build 139's size-class pool replaced them and calls neither:
   finish.rs:192-207, :258-275); the store tests exercise the concrete worker and pool**. Why: the measured code
4. [made] the per-worker maker and the tree lines the table contract lacked: **the tree is domain/tree's
   (`FileTree::writer`); the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new`**. Why:
   owner: dependency injection "makes testing so much easier"
5. [made] translation of a language's file words: **the store keeps build 139's translation: a lent Symbol column is
   translated into the run's numbers once per column through the word cache (`fact_view.rs`; the maps made at
   `packet.rs:85-86`, `:104-120`, `:277`); the language keeps its `FileWords`; the store imports table and measure
   only**. Why: owner: "take what we already learned and just put it into a sensible architecture" (M13; perf row 39)
6. [settled] the store importing scheduler's `WorkerCount`: **not needed: `worker` takes the table's `WorkerShare`**.
   Why: no outbound-to-outbound import
7. [measured] the speed bar for every table line: **Paired G1 S1 remains open. Fastapi −0.068% fails its noise check;
   dagster −0.294% is observed**. Why: S1 paired G1 and mechanisms.md M25
8. [made] how a file's word map reaches the translation: **filled checks width if the first column has rows, then all
   lengths against the first. raw lends original words. The caller checks raw Node, Span and File extents in catalog
   order; bind_words installs the snapshot once at the first nonempty Symbol. Only then does bound share the slot as a
   table**. Why: reader_run/packet.rs:103-120,231-240
9. [made] who types and decodes answer rows: **AnswerWrite::answer adopts the finished boxed cell slice and stores
   AnswerLocation separately. Execute types directly into that boxed slice; lint decodes through execute's
   AnswerWords**. Why: finish/answer.rs:101-105,333-337
10. [made] what `pack` is handed: **Partition normalizes against the complete width, retaining every ordinal except
    explicit false. Pack resolves home first; zero rows share a schema-interned block with zero home, schema width and
    no payload. Nonempty omitted ordinals keep their position as constant NULL. The mapper borrows source paths,
    symbols, reserved and absent IDs and interns paths/spellings in transfer encounter order. Preserve NULL; refuse
    UnboundFile, UnboundNode, UnboundWord or MissingPublicNull before join. Join renumbers each distinct block once**.
    Why: check_session/frontier.rs:320-390
11. [made] the pool contract: **The thread-bound guard restores the prior TLS limit. Lowering it limits new returns
    without evicting stock. Inject the same kit into the pool; count share, list, give and each take batch once**. Why:
    finish.rs:172-183,231-235,263-274
12. [made] where the pool bound sits: **on `Store`, `WorkerTable` and `WorkerReader`: a `Drop` impl's bounds must be the
    struct's (rustc E0367), the dropped table gives back through `P::give` and the store holds `P::Share`; PATTERN.md
    6.7's "no bound on the struct" is for services, and these are values**. Why: build 139's `Drop for Table` releases
    into the pool (finish.rs:209-215)
13. [made] how a packed table's shape crosses: **Intern carried and receiving schemas by content; each prepared or
    packed Shape shares its canonical Arc**. Why: finish/population.rs:181-193,579-626
14. [made] a population's reads: **kernels read the pieces in hand: `pieces(table, column, key)` hands the key's file's
    pieces (`reach` = `FilePieces`, the key not the absent word) or every piece, each read in place; `contains_keys`
    reads each piece with `find`, stopping at the first full-key hit; a packed block's postings are made on its first
    probe and kept in the store's piece block for the store's life, shared by every population on that store (ledger
    L36); `cell`, `column` and `at` read the whole form `full()`, made once; `matching` is `matching_rows` when `reach`
    is `FilePieces`, else the index over `full()`, built once and kept; `rows_of` borrows that index (ledger L5).
    same_rows compares original schema presence/content, row count and ordered nonempty pieces by length and home, then
    shared column identity before cell values. cells saturates rows times max(width,1), including all-routable and
    zero-width populations**. Why: finish/population.rs:288-338,415-448,468-567
15. [made] who refuses: **Check every provider, including empty pieces, against the first. ProviderShapesDiffer carries
    existing and incoming shapes. Accumulate nonempty rows by checked usize addition (TooManyRows on overflow). After
    assembly compare the established shape to the prepared step (ShapesDiffer); no providers yield the prepared empty
    shape. Fill checks nonempty width before lengths**. Why: finish/population.rs:395-409 and finish/session.rs:77-80
16. [made] which columns a writer fills: **Open all columns at write, or exactly the source width at write_prefix, in
    one pool borrow. Append uses source.width() even for empty inputs. A computed tail vector is adopted directly; an
    explicit take acquires its own column. Drop returns acquired buffers**. Why: finish.rs:239-256,2256-2263,2291-2299
17. [made] build 139's stored block form (`Words::Stored`, `StoredWords`, `StoredValues`, `BlockBytes`, `FixedColumn`):
    **not carried: its only maker, check_session/stored_block.rs:199, stays behind (application/project/moves.tsv:82,
    nothing carried is stored); `Words` keeps Constant, Sequence, Byte, Short, Int, Full**. Why: a reading of the code:
    no caller in the new tree makes a stored block
18. [made] read access to packed tables and answers: **PackedTable and AnswerRows implement StoredRead for sequential
    reads. Keyed postings belong only to worker tables. Worker postings stay with the receiving store's block across
    populations**. Why: finish/population.rs:570-576; M2.40
19. [accepted] Which upgrades ship? **Apply upgrades §4 and §6 from the first build. Constant tables stay local and use
    the shared index builder where needed**. Why: Owner D7: "because we had many forks of perf gians we want the best of
    all"; "i thought we were aligning on moving the speed upgrades in right off the bat".
20. [accepted] Which kit do tests use? **Use private local Instruments mocks in tests, compile probes and the crate
    benchmark. Test Store and Stores directly with private test inputs, and run domain/table's two macros for the store
    once each (5.5). Export no test code and import no other test code**. Why: Owner D8: "crates should be self
    contained" and "you can just mock the fixutr"; on the shared contract checks: "and include that in all of the specs
    then".

## 14. outbound/cache

1. [accepted] build 139's whole-session store (290 MB on Django): **dropped: one store, 2,949 lines gone**. Why: one
   store; findings only
2. [accepted] who makes the build identity: **`factory::running_build()`, build 139's read: the binary's build id
   (blake3 of the binary only if a host strips the id); the edge calls it once and hands it to `file` (ledger L57)**.
   Why: one build never replays another's findings
3. [accepted] on an unchanged rerun, replay the cross-file rules too: **lint replays only a full valid scope; cache
   preserves the supplied scope record**. Why: the small store reran them every time (87 ms against 32 ms on Django)
4. [accepted] what a record is: **plain bytes the cache frames; lint decides what they say; the local schema test
   verifies the full container layout and exact opaque payload bytes**. Why: the cache knows only bytes under keys
5. [made] keep a file's cross-file contribution: **no; one edit on Django no worse than build 139's nf139 2,313.2 ms
   beyond its noise floor (K measured 475 ms; the stage-3 bar is 177 ms)**. Why: keeping them breaks the 2.48 MB size
   bar; mechanisms.md M26
6. [measured] the warm and one-edit runs on the small store plus decision 3: **Django warm rerun and one edit no worse
   than build 139's nf139 85.8 ms and 2,313.2 ms (one worker, window-warm.py) beyond their noise floor, build 139
   re-measured in the same window**. Why: a gate check, not a choice
7. [accepted] the dropped store's tests: **they go with it, eleven, the old store's stamp test among them (the small
   store hashes every file and keeps no stamp)**. Why: they test a store that is not built
8. [accepted] where the cache's calls are declared, and who calls them: **the cache declares one port, `CachePort`
   (`read`, `keep`); inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`; the product
   composes `memory` or `file` into it; `discard` is the tests' null store (section 9). One path: lint asks its kept-run
   port on each successfully linked runnable batch and never branches on the store**. Why: owner (D4): "cache was one of
   our crates and concepts" / "we've worked hard to avoid ... many paths and just hve a single one"; the callers named
   are the PM's application
9. [accepted] the key maker and the record writer and reader: **public: checklist A2 counts the one builder and reader
   of a reachable type as reachable**. Why: otherwise lint hashes and frames on its own: the frame defined twice
10. [settled] atomic publication: **Under the directory lock merge changed scopes into the latest valid store, trim, and
    compare the complete encoded bytes. If different, create an exclusive unique temporary in the target directory, sync
    it, atomically replace findings.bin and sync the directory. A failure before replacement leaves the previous file
    intact. If directory sync fails after replacement, the complete new file is visible and its crash durability is
    unknown. Memory merges under the object lock**. Why: M2.19 and M2.104 preserve disjoint updates and repair damage
11. [made] the record frame: **as K: a number is 8 bytes little-endian, a byte string its length as a number then its
    bytes (kept.rs:482-488, :528-542); lint reads and writes each discriminant with tag, exactly one byte**. Why: a
    reading of the code: one frame, K's
12. [made] where the scope limit is applied: **at `keep`, as K drains before publish (kept.rs:184-186): `put` evicts
    nothing; under lock both adapters merge all offered changes into the latest snapshot, then trim to eight; `SCOPES`
    is `Kept`'s**. Why: a reading of the code: a look-up after nine puts in one call still finds the first
13. [made] the on-disk form: **this crate's: checksum, magic, the build as length-prefixed text, then each scope's key,
    `whole` and files as length-prefixed records, least recent first (moves.tsv, schemas.rs row); not K's bytes**. Why:
    structure: decision 4 makes records bytes, so K's inline answer fields are lint's record contents
14. [made] `Kept`'s derives: **Clone, Debug, Default, PartialEq, Eq (ledger L45, with `Default` so a fake outside the
    crate answers an empty store)**. Why: structure: the memory adapter and lint's `cached` clone it; tests compare it
15. [made] identity failure delivery: **The SDK composes file with the identity Result. After reader linking, read
    propagates the original error only to runnable slots before admission**. Why: reading of the code,
    entry.rs:51-52,297; M2.16

## 15. outbound/corpus

1. [accepted] Where do the file words live, and may outbound import outbound? **corpus imports language; one outbound
   crate may import another when there is no loop, written into the plan**. Why: main imports it the same way; no change
   to two sheets
2. [accepted] One path-glob implementation? **Yes: the SDK's fast one, with `select` added and the scan-equality tests
   first; it now lives in lint**. Why: two implementations of one concept, the fast one private to the SDK
3. [accepted] Should every read compute a content hash? **No: the corpus gives identity and bytes; the cache hashes only
   what it keeps**. Why: row 10 measured repeated request hashing (+600 M instructions); hashing every file read would
   add unmeasured work
4. [accepted] Restore the memory adapter, the corpus fake and the globs fake? **Restore the adapter and private
   unit-test fakes (D8); lint owns the globs fake**. Why: Owner D8: "crates should be self contained" / "you can just
   mock the fixutr". Corpus tests use local mocks and directly check its implementations. The crate exports no test
   code.
5. [accepted] Check a read's stability with one `fstat` or two? **One**. Why: compare the observed byte count and
   existing entry stamp; same-length later writes can pass
6. [accepted] Which requests share a corpus? **Share a given corpus only for equal roots, ordered effective files (bytes
   and permission), entry evidence and completeness. Pass the listing per request**. Why: Preserve distinct observation
   answers and proofs within the batch.
7. [accepted] One shared port or a separate trait per operation? **One port, `CorpusPort`, with its calls and private
   adapter tests; lint holds it directly**. Why: the calls share one memo and one value per effective authority per
   call; one trait per call would add a sharing scheme no caller asks for
8. [made] Which platforms does the disk adapter build for? **Unix only: the adapter's `cfg(unix)`/`cfg(not(unix))` pairs
   (`adapter.rs:215-230`, `:356-371`) keep their unix arms, and `FileIdentity` reads `MetadataExt` with no platform
   arm**. Why: a reading of the code: build 139's executor uses `std::os::unix::fs::MetadataExt` with no cfg
   (`check_session.rs:735`), so build 139 builds on unix only; no answer changes
9. [made] Does the disk adapter's `observe_entry` answer the files given beside the disk first? **No: it asks the disk
   alone, memoised (`Environment::physical`); lint's bridge for a file's walk answers a given path `File` and a prefix
   of one `Directory` first (`Environment::entry`), and lint's bridge for the project collection calls `observe_entry`
   alone**. Why: a reading of the code: build 139's collection and `read_file` call `physical` (`project.rs:224-226`,
   `:470-473`), only `FileProject::entry` checks `supplied` (`:637-646`); only walk lookups satisfied by the supplied
   overlay bypass the physical memo (`:613-614`)
10. [made] How does lint check the project root before the run (PM ruling R3)? **The port call, `root() -> RootState {
    Usable, NotADirectory, Unavailable(InputReadFailure) }`; the memory adapter answers `Usable`; lint words build 139's
    two refusals with the host's text**. Why: structure: build 139 reads `std::fs::metadata(root)` in `collect`
    (`project.rs:413-418`); the root probe distinguishes non-directory from unavailable with host text, and a listed
    inventory makes no syscall
11. [made] How does `stat` tell a path that is not a regular file from one that is not there? **Three answers: `Found`,
    `NotAFile(size)`, `Missing` (NotFound alone); other host errors are `Unreadable`**. Why: structure (ledger L50):
    build 139's absence checks count NotFound alone (`closed_workers.rs:33-34`, `check_session.rs:209-210`) while its
    stat folds a non-file into "not found" (`adapter.rs:150`); worker.rs:117-122 uses metadata length for both regular
    and non-regular entries
12. [made] What does the memory adapter list for `Listed`, and what does its `observed` hold? **`Walked` lists every
    supplied file in order, including duplicates; `Listed(paths)` retains the Arc and lends its paths; `observed` lists
    every lookup it answered `Unknown`**. Why: a reading of the code: main's memory inventory lists every given file
    (`memory/adapter.rs:88-101`) and lint's `Corpus::Given` names no listing; build 139 keeps no proof for a given
    environment's lookups (`stored.rs:1443`, test `:1590-1594`)
13. [accepted] Which physical memo does corpus build? **Upgrade 5: native-key hash map with sorted borrowed receipt
    enumeration from the start**. Why: Owner D7: "i thought we were aligning on moving the speed upgrades in right off
    the bat"; fastapi physical lookup 693.3 M Ir, upgrades.md §5.4.

## 16. outbound/scheduler

1. [settled] `on_owner` (the SDK's owner-thread method): **kept, with no default body: lint reaches its thread-local
   session on the pool's owner thread, as build 139 does (inbound/lint decision 4)**. Why: owner: "take what we already
   learned and just put it into a sensible architecture" (M19)
2. [accepted] where the "run these jobs, collect answers in order" helper lives: **here, public, as the use case
   `SpreadUseCase`; scheduler and worker count given once at `new`**. Why: one definition of lint's ordered collect
   instead of three; a change to how lint's sets are handed out lands here alone (project's cross-file `SpreadService`
   shards over `run` itself)
3. [accepted] pool sizing (`workers_to_start`), today in `values`: **moves here as `WorkersToStartUseCase`;
   `MachineWorkers` and `StartedWorkers` fold into `WorkerCount`; the machine's count given at `new`**. Why: `values`
   dissolves; three newtypes for one count become one
4. [accepted] boxed closures or a generic `run`: **jobs stay boxed closures**. Why: a generic `run` stops the SDK
   holding one scheduler without a type parameter; the cost measured within noise
5. [accepted] the two other "run these jobs" contracts (the benchmark harness's thread per task; one language crate's
   private port): **both stay where they are, carried by the benchmarks and languages sheets**. Why: different
   contracts: a thread per task cannot be a bounded pool, and a language may import only `language`
6. [accepted] same-layer imports (outbound importing outbound): **allowed when there is no loop, written into the plan;
   the edge supplies WorkerCount and the table factory receives ryo_table::WorkerShare; store imports only table and
   measure (store decision 6)**. Why: the scheduler imports nothing outbound, so no loop can form
7. [accepted] how the SDK names the scheduler it holds: **`Arc<dyn SchedulerPort>`, called by deref; no blanket `impl
   SchedulerPort for Arc<P>`; `SpreadUseCaseImpl::new` takes the `Arc`**. Why: the factories return an unnameable `impl
   SchedulerPort`; one indirect call per set; adapters stay private
8. [made] spread refusal and unwind: **Spread returns ordered values. A port refusal panics with “the scheduler runs the
   jobs” and the error. Callback panics unwind**. Why: Reading of d2502dca4 jobs.rs:8-11,33-35. The direct port caller
   receives SchedulerError.
9. [made] the type of `CountingSchedulerFake.blocks`: **`Mutex<Vec<HeapBlocks>>`, `HeapBlocks(u64)` in private test
   code, one per job of the last run**. Why: one definition per concept: a heap-block count is not a `JobCount`; main's
   `u64` per job (fake.rs:40-41) named
10. [made] queue exhaustion: **Use relaxed fetch_add when count plus all terminal claimant increments fits u32;
    otherwise use bounded claims stopping at count**. Why: Reading of the measured relaxed loop at f4ae3bd802
    rayon/adapter.rs:66 and the boundary in P2.68.
11. [accepted] self-contained tests: **Tests exercise scheduler directly with local Instruments mocks. The crate exports
    no test code**. Why: D8, owner: “we should just assume that contract is correct and we're just running that crate”.

## 17. inbound/lint

1. [accepted] Request words (rule id, path, parameter name, language name) are defined twice, in the SDK and in their
   owner: **One definition each, in its owner; lint keeps only lint's own words (`RuleId` in plan gains the SDK's
   non-blank check)**. Why: one definition per concept
2. [accepted] `query run` needs the same run as lint but prints a table: **`rows` is its own use case, `RowsUseCase`,
   returning the finished table; the memory port is given at `new`**. Why: the SDK's `Linter` still shows only `new` and
   `lint`
3. [made] The whole-call memo (a second cache whose hashing cost about 600 million instructions to reuse 205 of 46,831
   calls): **Dropped; the Tastemaker check at one and ten workers is held to its floor**. Why: its cost exceeds its
   reuse
4. [accepted] What one call keeps for the next (owner D4): **A cache is always handed in and there is ONE path: lint
   calls `KeptRunPort::lookup` and `keep` for the linked runnable subset (keep only after open succeeds) and never
   branches on the adapter (`off(kit)`, `cached(memory, kit)`, `cached(file, kit)`); no reuse between calls is dropped:
   the six kept things of section 7 move as build 139's `Live` holds them, open pairs in the live session, replay
   records scoped in the store, the other retained values in the thread-local session on the owner thread (M19), nothing
   of it public. Parts (1) to (4) are the PM's application: which store each caller passes; the five (six with L85) kept
   things; releasing any of them decided by a measurement on Ryo's cells after the move (levers.md); no gate line waives
   a Tastemaker cell**. Why: owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure
   it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've
   worked hard to avoid ... many paths and just hve a single one"; part (2) is the code's way
5. [accepted] Contracts lint no longer calls: **`OpenUseCase` folds into lint, `RowSinkPort` goes to the command line,
   `FindingCoordinates` to domain/tree (`ryo_tree::Locate`)**. Why: each goes to its one user
6. [measured] Warm reruns: **Django warm rerun and one edit are gate lines against build 139's own figures, re-measured
   in the same window; if slower, the sheets change, not the bar**. Why: the cache replays cross-file answers
7. [settled] Generic ports or `Arc<dyn>` for scan, receive and cross-file: **One environment `LintUseCaseImpl<E:
   LintEnv>` (form B); every other collaborator is `Arc<dyn ..Port>`**. Why: a `dyn` per cell read costs about +0.7% on
   dagster; perf row 39 (16.29 to 13.93 CPU-s) rests on static reads
8. [accepted] Main's per-call work counts, rows per feature, cross-file hand-overs and project dependencies, filled by
   nothing at build 139: **Drop all four; the code behind them stays behind**. Why: a field nothing fills is hollow
9. [accepted] The report names `rows`, `columns` and `Slot`: **Kept: they are lint's report words for what users see,
   not a memory layout; checklist B5 is about storage**. Why: the SDK's surface stays as the owner fixed it
10. [accepted] Admission groups: **One envelope of missing groups, identified by load and referenced schema**. Why:
    programs decision 6; owner D7, upgrades sections 2–4
11. [made] How the owner-thread session is keyed and released: **By a session number each `LintUseCaseImpl` takes at
    `new` from a process-wide counter; released by `Drop for LintUseCaseImpl` through `SchedulerPort::on_owner`;
    `LintUseCaseImpl<E: LintEnv>` and `RowsUseCaseImpl<E: LintEnv>` carry the bound so the `Drop` can be written**. Why:
    a reading of the code: build 139's `NEXT_SESSION` (executor.rs:19-20) and `impl Drop for Linter` (entry.rs:82-88);
    the bound is the compiler's (fit.rs `closes`)
12. [made] What a store failure does to a call: **`KeptRunPort::lookup` answers `Result<Box<dyn KeptCall + '_>,
    CacheError>`: a store that cannot be read refuses the request with `Execution` and the store's text; `keep` is
    infallible: the `cached` adapter writes a failed keep to standard error and the answers stand**. Why: a reading of
    the code: build 139 refuses each runnable request reaching open when its store cannot be opened
    (session/entry.rs:51-53, :297) and only prints a failed publish (:58, :113-115); ledger L79, requests/lint.md
    R-LINT-1
13. [made] Which bytes outlive a worker job: **Keep candidates through whole proof, then lend retained versions until
    the final pending closed reader. Release other versions after their last use**. Why: a reading of the code:
    check_session.rs:841-847, replay/batch.rs:553-554 (ledger L44)
14. [made] Where `query run`'s failures and their wording live: **`RunError` (7 variants, `#[non_exhaustive]`) with
    `from_lint` and `QueryPlurality` move here from the SDK, so rows maps errors once and both edges forward its
    result**. Why: structure: build 139's `error`/`among` (sdk query/run/schemas.rs:39-69) moved whole (ledger L54)
15. [made] What a lint load checks (owner D3): **A lint load only lowers each rule; the full typed checks run only for a
    rule lowering already refused, to word its message through `RefusalPort`; a rule with a typed fault that lowers
    still runs**. Why: the code's way: build 139's `rule_error` -> `validate` (session/entry.rs:173-203); owner decision
    D3: "3. not following"
16. [accepted] Speed upgrades: **Build once with one admission, shared frozen targets and overlay-first physical
    lookup**. Why: Owner D7: "because we had many forks of perf gians we want the best of all"; "i thought we were
    aligning on moving the speed upgrades in right off the bat".
17. [accepted] Where do tests and benches obtain collaborators? **Implement imported traits locally for every test,
    compile probe and benchmark. Use local recording or no-op instruments and a local CachePort. Test each
    implementation directly in its own private tests, and run the checks crate of each contract lint implements (5.5)**.
    Why: Owner D8: "crates should be self contained"; "you can just mock the fixutr".

## 18. inbound/validate

1. [settled] Where do linked kinds and named declarations come from? **Keep it: `ValidatePorts.language: Arc<L>`, asked
   for kinds and connections once per request**. Why: Contracts are not dropped for having one caller; main's shape and
   tested paths stay.
2. [accepted] What does `Uncompilable` mean, when build 139 never builds it? **Built from `Unplanned` and `MissingEmit`,
   with the whole root text as its span. Admission retains the failing step span and origin**. Why: A designed variant
   with no producer is hollow; this restores main's meaning.
3. [made] Where is a refused lint rule worded? **Through lint's `RefusalPort`, which lint asks during the run only for a
   rule lowering refused; the SDK edge implements it over validate, and the command line over its own composition for
   `query run`. A lint load only lowers each rule and runs no typed check; `ryo query validate` always runs the full
   check (owner D3)**. Why: D3, the code’s way (owner: "3. not following"). An inbound crate may not import another;
   calling ryoql and plan in lint would be a second validate.
4. [settled] The report's operator words for a written join: **Operators keeps `OperatorName::Join` as a written name
   with no kernel. The report keeps the written operator words, through `OperatorCatalog::word`, not the bytes:
   `OperatorName` is a fieldless enum, so the report prints `Select` where build 139 printed `OperatorName("select")`,
   and the oracle's 2 accepted rows are translated, proved equal by word**. Why: `ValidateReport.operators` lists what
   the query writes (validate_contract.rs:101, :137-138).
5. [accepted] The SDK's second family of validate types: **The SDK re-exports this crate's `ValidateRequest`,
   `ValidateReport`, `ValidateError` and operators' `StepCount`; its 318 lines of mapping go. Callers matching
   `UnknownRelation` match `Refused { error }` by `RefusedKind`; the SDK Display keeps the named/traced source and byte
   suffix, the CLI renders inner core text; their `ValidateError::Catalog` arms go, as no catalog refusal has a producer
   (ryoql removed `CheckError::Catalog`)**. Why: One definition per concept.
6. [accepted] Byte identity of `ryo::query::validate` under decision 5: **Semantic identity row for row: the oracle's
   generator translates each old row to its new form and proves kind, message, span and origin equal**. Why: Byte
   identity and one definition per concept cannot both hold for the 29 refusal rows.
7. [made] Which steps does judge return? **With observations, propagate the deferred typed error or count the typed
   checked steps; otherwise count runnable steps**. Why: Reading of typecheck/use_case.rs:141–160.
8. [made] `PlanError::UnplannedPack` in validate's match: **Mapped as `Unplanned`, to `Uncompilable` over the whole root
   text; `judge` never answers it (plan makes it only for a pack's observing rule in `lower`)**. Why: structure: the
   match over `PlanError` is exhaustive.
9. [made] When the kinds are asked: **First, on every call, before the checks, as build 139 (`kind_vocabularies()` is
   the argument of `typecheck_kinds`, use_case.rs:51)**. Why: a reading of the code: the same answers and crossings.
10. [accepted] Which test collaborators does validate own? **Use local mocks of foreign traits in unit tests, benches
    and fit probes. Test validate’s implementations directly in its private tests**. Why: D8, owner: "we should just
    assume that contract is correct and we're just running that crate".

## 19. inbound/describe

Dropped. The folder retains its number, README and sheet accounting for the build 139 files and tests.

## 20. edges/sdk

1. [accepted] Re-export the lower crates' types, or keep SDK copies kept in step by about 700 lines of mapping?
   **Re-export; the mapping code goes. A change in `lint` is an SDK version change**. Why: one definition per concept
2. [accepted] Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? **Dropped; `WorkerPool::over(Arc<dyn SchedulerPort>,
   WorkerCount)` added; Tastemaker builds `rayon_over(pool, kit)` itself**. Why: no `rayon` type in the public API;
   still one pool in one process
3. [settled] The corpus is per request: **Lint selects its concrete disk or given factory by authority; given takes the
   supplied inventory; each request's listing is the argument of `inventory` (outbound/corpus decision 6)**. Why: review
   B7
4. [accepted] What `ryo::languages` keeps: **Three names (`LanguageConnection`, `LanguageName`, `Recognition`) plus
   `SourcePath` and `PrimaryFileRole`, which the benchmarks write; `reads` and `skipped` become methods of the language
   crate's `Languages`**. Why: the author surface moves to the language crate
5. [accepted] One home for query text and the checked names: **ryoql defines `RyoQlQuery` and the catalog types; plan's
   `RuleId` and lint's `Glob` get private fields with checked construction**. Why: one definition per concept
6. [accepted] Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ...) belong to `table`: **They stay
   in `table`; never SDK copies**. Why: table owns this vocabulary; Dagster −0.294%, paired S1 pending the fastapi noise
   check
7. [accepted] A user cannot build a `LintRequest` without lower names such as `RuleId`: **The rule is widened: an edge
   may also re-export the types an inbound request or report names**. Why: a request must be buildable from the SDK
   alone
8. [accepted] Do the five `ryo::languages` names stay a resource of their own? **Folded into `ryo::linter` beside
   `LanguageRegistrations`; `src/resources/languages.rs` goes; today's `ryo::languages::*` paths change**. Why: a file
   of only re-exports is what `hollow-artifacts` refuses
9. [accepted] Checklist A2 (one trait per use case) for an edge: **A2 reads "entry" for an edge: the SDK's use cases are
   plain functions (`Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`,
   `query::operator_word`)**. Why: no trait to import to call `lint`
10. [accepted] `Linter::instrumented`'s fifth argument, the session report: **Kept: `instrumented(languages, pool,
    cache, kit, report)`; `new` passes `report::off()`. Owner (D6): "6. we want maxium instrumentation so we can default
    make great decisions". `Linter::new` and `Linter::lint` stay exactly as the owner fixed them**. Why: owner decision
    D6
11. [accepted] The cache a caller passes: **There is no "no cache": one of three stores is always passed, one path, no
    branch: `cache::off()` (lint's keep-nothing adapter; a one-call process, `query::run`), `cache::memory()` (the
    cache's `memory`; a linter called again, build 139's `Cache::None` there), `cache::at(path)` (the cache's `file`;
    build 139's `Cache::At`). Owner (D4): "4. you should do what is best for ryo's perf profile and tm will figure it
    out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've
    worked hard to avoid ... many paths and just hve a single one". Which store each caller passes is the PM's
    application**. Why: owner decision D4; the PM's application
12. [made] When an unidentified store refuses: **Retain running_build() in the file store. On lookup refuse only
    runnable requests after dispatch and linking, before admission**. Why: reading of session/entry.rs:44-59
13. [made] Where the walk learns the store's directory: **The store is a `cache::KeptRun`: lint's `KeptRunPort` plus
    `skipped(root)` and `closed_workers(workers)`; `cache::at` holds its directory and answers build 139's
    `store_skip(directory, root)`, the others none; the `disk_corpus` closure adds it to the languages' skips on every
    walk. Build 139 read the directory from `Cache::At` (walk.rs:31-36)**. Why: structure: the same skip, read from the
    adapter in place of the enum (finding 1; requests/sdk.md R-SDK-1)
14. [made] One composition for `Linter::new` and `query::run`: **One private `compose(..)` over eleven markers generic
    over the kit; `SdkCrossFile<K, B, F>` and `SdkLint<K, B, Disk, Given, F>` also over the cross-file budget, because
    lint's `resident_memory` answers an opaque type no environment can name: `UnboundedBudget` behind `Linter::new`,
    `resident_memory(sysinfo(memory, kit.clone()), bytes, kit.clone())` behind `query::run` (project spec 5.3)**. Why:
    structure (ledger L55; requests/sdk.md R-SDK-2)
15. [made] Which validate answers word a refused rule: **Lint handles MissingParameter directly and maps a lowering
    UnknownKind to Unrunnable. Only other refused lowers call validate; a typed fault that lowers runs. Validate checks
    every query. `Refused` retains its span. Named or traced `Uncompilable` retains its origin, span and message;
    otherwise use its rendered text over the whole root. `UnknownKind` retains its returned span, including at the root,
    and attaches an external or traced origin, as build 139's SDK printed it (query/validate/schemas.rs:248-262); only
    `Ok` stays `Unrunnable`. Build 139: `Ok(_) | Err(Catalog { .. }) => Unrunnable`, `Err(error) => Rule`
    (session/entry.rs:200-203)**. Why: the code's way (ledger L87)
16. [made] Native cache directory: **Retain PathBuf in CacheDirectory and compare native components. Convert only the
    skip pattern to text**. Why: reading of walk.rs:64-113 and stored.rs:445
17. [accepted] When to apply the speed upgrades: **Build with one admission in lint and shared preparation from the
    start. Owner D7: "because we had many forks of perf gians we want the best of all" / "i thought we were aligning on
    moving the speed upgrades in right off the bat"**. Why: owner D7; upgrades.md §§3–4
18. [accepted] Where test doubles live: **The SDK exports no test code, enables no Cargo features, tests its own
    Measured behaviour (events, empty batch) against a local LintUseCase double and runs the contract's `_cases!` macros
    for each lower trait it implements (5.5)**. Why: owner D8: "we should just assume that contract is correct and we're
    just running that crate"

## 21. edges/cli

1. [accepted] Compose `query run` here, or call the SDK: **the command line builds `query run` itself, as the released
   version did**. Why: the two edges share nothing (`edges-apart`); the cost is a `LintPorts` change made in both edges
2. [settled] Where `query run`'s table is shaped: **lint's `rows` takes `RunRequest { root, queries, limit }` and
   answers the finished `RunReport`; this crate prints**. Why: one place shapes the table; both edges only print
3. [accepted] Keep the surface the cli spec writes, or cut it with a new spec version: **keep the surface the cli spec
   writes; superseded by decision 9**. Why: the spec is shared by three command lines; decision 9 gives Ryo its own
   version
4. [accepted] One language list or three: **one list: `connections()` builds `ryo_language::Languages`, skips read from
   each connection's walk engine**. Why: three lists of one thing, two of them public for tests
5. [accepted] Scope of CLI tests: **Drop the 39 SDK replay cases from this package**. Why: Owner D8: each crate tests
   itself.
6. [made] `ryo_lint::LintError` exhaustive or not: **`LintError` is exhaustive, as lint lists it; `remedy.rs` names all
   16 variants with no wildcard arm, so a new variant does not compile until it has a next step**. Why: structure: the
   listing has no `#[non_exhaustive]` (inbound/lint api.txt), and build 139's remedy refuses a wildcard
   (`#![deny(clippy::wildcard_enum_match_arm)]`, remedy.rs:6); ledger L58
7. [accepted] The distribution proof at build 139: **its six tests stay in `crates/ryo/distribution` until release
   work**. Why: they prove what the smoke test does not; no runtime cost
8. [accepted] The three cargo smoke tests: **release-only, in main's `tests/smoke.rs` (`test = false`)**. Why: the cli
   spec places them so
9. [accepted] The `idiomatic.arch/cli` version the listing needs: **a new version 0.14.1 whose templates write this
   listing's shapes (`ProgressLine`, `ExitStatus`, `RemedyText`, typed `Edge`, four production items public, helpers
   `pub(crate)`), locked by Ryo's `tastemaker.lock` alone**. Why: the owner's general rules (no Option, no bare types,
   only use cases public) fail under 0.13.0; Tastemaker's and Asymptote's command lines keep 0.13.0
10. [accepted] Pager selection: **The terminal adapter receives less -FRX through construction; a missing executable
    falls back to stdout. Propagate other spawn and wait errors**. Why: U3, owner: "sure default you set". Terminal uses
    less -FRX; other output streams directly.
11. [made] How the compositions name the services' environments: **private markers, each generic over the kit `I` of
    `run<I>`; the cross-file's and lint's also over `B`, the per-rule budget `resident_memory` answers as an `impl
    RuleBudget`; `build` answers `Box<dyn RowsUseCase>`, crossed once per run**. Why: structure: a marker with no `I`
    cannot write `type Instruments = I`; the budget is project decision 5 (Accepted)
12. [made] Where the progress line lives: **a `ProgressSlot` `run` makes and settles after the command, handed to the
    render (`render(format, slot)`) and drawn by the layer `install` puts over it; no `static PROGRESS`**. Why:
    structure: a dependency handed in for a process static; the same line, the same settle points (before each answer,
    error, and when the command ends)
13. [made] How JSON reaches stdout: **`Render::answer(&dyn Encoded)` writes `Encoded::json` for JSON, and
    `Render::document()` answers `Whole` for JSON, which `written` and `RowsSchema` read**. Why: structure: build 139's
    `print` (output.rs:268-270), `written` (output.rs:159-180) and `rows` (output/schemas.rs:147) read the same thing
    from `Format`
14. [accepted] Where `ryo-profile` lives (owner D5): **not in this package: `cargo install idiomatic-sh-ryo` builds and
    installs `ryo` only and compiles no profiling tool crate; the tools package `tools/profiler` calls
    `resources::run(here, machine, CommandLine(rest), adapter)`**. Why: owner decision D5: "5. agreed shouldbnt be part
    of ryo"; the place is ledger L77
15. [accepted] What `query run` hands lint to keep between calls (owner D4): **the one keep-nothing adapter
    `kept_run::factory::off(kit.clone())`: `query run` is one call per process; lint asks it on every call and never
    branches on it**. Why: owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure
    it out after" / "we've worked hard to avoid ... many paths and just hve a single one"
16. [made] Refusals after lowering: **Apply REQ-CLI-6. Preserve typed Refused. For Uncompilable and UnknownKind retain
    named or traced attribution only; plain root and absent origin use whole-root Invalid**. Why: reading of the code:
    sdk lint/session/entry.rs:181-203 and validate/schemas.rs:229-268
17. [made] How `query run`'s failure is printed: **Forward the RunError returned by rows. At printing use
    `map_err(|error| error.to_string())`**. Why: structure: build 139's SDK mapping (query/run/schemas.rs:39-69) moved
    to lint (ledger L54); the texts are lint's
18. [accepted] CLI test inputs (D8): **Test CLI implementations directly with local mocks, and run the lint checks crate
    for `CliRefusal` and `Headings` (5.5). Export no tests or features**. Why: Owner: "crates should be self contained"
    / "you can just mock the fixutr".

## 22. languages

1. [accepted] Move all nine onto the one contract, dropping `ParseContract`? **Yes: all nine move in the same landing as
   outbound/language**. Why: go builds its walk twice and python's two copies disagree on `uses_project`; one contract,
   never two
2. [accepted] Where do callers obtain the concrete walk? **The edge uses register. Provider cases compose the private
   walk in their own target**. Why: Owner D8 and U10
3. [accepted] Restore the allocation test and the per-language provider bench in all nine? **Yes, re-pointed at the walk
   as go's is, plus python's `fillers`/`manifest_reading` and typescript's `embedded`/`manifest_reading` workloads**.
   Why: they held the contract, not the old reader; the language spec requires the allocation test
4. [accepted] One dependency: how does a language reach the words it writes? **`ryo_language` re-exports them, so the
   nine import it alone**. Why: five fewer edges to hold; the outbound/language listing has the re-export section (its
   4b, decision 8)
5. [accepted] Delete the 96 comment-only files during the move? **Yes: listed `left-behind` in moves.tsv with the
   reason**. Why: they hold no code, two are misnamed as the home of measured gains; no hollow artifacts
6. [accepted] Where `indent-region` and `mention` live: **python declares `indent-region` and rust `mention` as named
   relations of the language (`named_declarations`, `Fillers::named`), read on build 139's named path; the catalog does
   not have them, and the other seven drop their absence arms**. Why: owner (D2): "2. no fix it right now"; the leak
   rule (sheet 5L): "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo
   crates"; the cost is held by the Ruff suppression cell on dagster (`noqa-ranges`, perf row 56) and the Tastemaker
   rules that read `mention` (gate-outcome.md)
7. [made] Python's process-wide tables and per-thread scratch: **kept as build 139: `annotation_evaluation`'s two
   `OnceLock` name tables and `thread_local!` scratch, `standard_library`'s `COMMON` and `RELEASE` tables**. Why: the
   code's way: built once from the language's constants, the scratch keeps a file after the first from allocating;
   moving them is a mechanism change no decision makes
8. [made] The moved code's 141 lint silencers and the crate-level `dead_code` expectations: **each fixed in the code by
   the per-lint rule of brief R3 (sheet 5x lists every site); fixture-only items `#[cfg(test)]`; `lib_test.rs` reaches
   the public items no unit test calls**. Why: structure: the same answers and the same algorithms; every denied lint of
   BUILD.md section 7 is met in the code; the split hot functions are held by the G1 line of each crate
9. [made] Python’s scalar render contract: **one outcome per request, in order; the context text read once per request
   into python's own `RenderRole`; a rendered text interned into the lent words (`Rendered(TextId)`);
   `Unsupported(RenderReason::from(u8::from(UNRENDERED)))`**. Why: structure over the scalar render in M2.89: the same
   text and the same reason (24) build 139 prints
10. [accepted] Where do provider test helpers live? **Each provider has no Cargo features. Its probes compose its public
    factories with local doubles. Its tests own their doubles and expected data, and run outbound/language's shared
    contract checks (5.5). All nine test their own walk and project directly, including absence reasons in providers
    without manifests**. Why: Owner D8: "crates should be self contained" / "you can just mock the fixutr"
11. [made] The allocation reference: **Use the language read_tree traversal with its target-local discard writer through
    allocation_samples(I, dir). Three paired warmups precede two serial windows of twenty traversals of the same
    SourceFile. Compare walked <= parser in dhat blocks. Both use the sample path and bytes, file zero and unwanted
    notes and fields**. Why: Reading of f4ae3bd802 parse/service.rs baseline_in and parse/fixtures/samples.rs
12. [accepted] Build Python’s parent-directory skip with the crate? **Skip only Absent parents per root; keep Unknown
    probes**. Why: D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades §5.

## 23. benchmarks

1. [accepted] How the `tm` image replays once the executor goes: **as build 139's `batch_mode_with_workers` through the
   SDK: one result slot (registration refusal or SDK result) per distinct (pack, request, inventory) key in first-line
   order and ONE `lint` over valid requests; per manifest line `{id}\t{exact|different}\t{digest}` with `\t` and the
   unknowns' JSON (each [file path, reason]) when there are any, or `{id}\trefused\t`, then `REFUSAL\t{n}\t{reason}` on
   stdout; the digest is sha256 over `write_finding`'s byte form, lines sorted, `\n` for none, computed once per
   distinct answer before fan-out in the process; the `--tm-batch` flags and output kept; both paths run on build 139
   first with byte-equal receipts, otherwise stop and send both receipts to the owner before any rebaseline**. Why: the
   owner accepted the replay through the SDK; the batching, the receipt line and the unknowns' form are the code's
   (2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:122-140, :175-221, :250-277; check_session.rs:1521)
2. [accepted] Where the three lint images go: **`crates/ryo/benchmarks/lint_images`, its own workspace beside
   `retention`; the build script reads the path from one place**. Why: their crate is deleted; one place keeps the image
   build stable
3. [accepted] The harness's three `values` strings: **the harness owns the inactive execution and resource-route
   compatibility targets; its node-counters target has a live emitter**. Why: it already holds its own ten; `values`
   goes
4. [accepted] `ProfileUseCase` and `ProfileToolsPort`: **restored as main had them (main's `linux` adapter, jeprof and
   perf, called by the three linters' `composition/profile.rs`); `profile_tools` stays the collector's `profile` library
   and implements no port**. Why: a designed contract is never dropped; an adapter over `profile_tools` would change
   what the port measures
5. [precondition] Repair the gate before the build: **Price the candidate-linked live product independently at its
   original worker count, equal Root SARIF and at most 35,393,101,848 Ir; warm/edit/store remain due at migration
   (gate-outcome §8.3).  landed (build/ports/stage2/gate-repair.md, plants 1 to 9): sheet defect rows G1, G2, G3, G4,
   G5, G6, G7, G12, G13 and G16 (nf139); before bead .26 builds its first image, the script changes for this build, each
   with a plant: the identity steps check receipts through `--tm-batch` and `--mixed` (and check_scope) only;
   gate-window.py's `check` part becomes a `replay` part (`tm --tm-batch` at one and ten workers, under the heap
   observer, and empty-manifest start-up) and `gate_rule.BENCHES` names `replay` for `check`; price-line-run.py's `root`
   workload becomes the replay over the ryo manifest; landing-pairs.sh runs `--tm-batch`; tip-pack.sh and images.sh read
   the pack paths and the replay package's lock by revision (build 139's layout, or the new tree's with the replay
   package's own checked-in lock), with a plant that runs a build 139 arm and a new-layout arm in one window;
   known-test-failures.txt is emptied once bead .2 lands; Check physical argv and child environment per layout; require
   equal logical inputs, digests and workers. Replay judges CPU1, wall1, wall10, peak1, peak10 and empty-manifest
   startup only; ordinary workloads keep warm/edit/store. Generate floors from identical build-139 replay arms. Fail for
   missing, extra or regressed cells or unsuccessful child; plant all four and changed workers/argv in real two-arm
   commands. Include root in G1/G3; G1 counts sub-1% shares in total only. Store uses additive byte floor. G10 and G11
   are integration gates: G10 is this work order's `crates/ryo/asymptote.toml` row, run by bead .26 once lint joins, and
   G11 is the languages work order's `fillers` registration, benchmarks registers and compares its operation lock at
   integration**. Why: the gate judges aims 1 and 2 and could pass a broken tree; on the new tree `tm` has no `check`
6. [accepted] The four pre-build failures (three benchmark cases plus a_fresh_language_compiles_and_lacks_no_part):
   **fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never
   skipped**. Why: no record-as-known
7. [accepted] The harness's `EnginePort`: **carried unchanged in `tools/benchmark`**. Why: it is the harness's one door
   to the SDK
8. [accepted] The live counters and independent nine-key clock record: **the names and meanings are kept: every image's
   `CHECK_SESSION live` line carries build 139's keys with the clock keys `0`, so full.py's presence check holds; the
   `*_metered` images print the readings as one `CHECK_SESSION clocks` line from their kit's `RunClocksPort::clocks`
   (ledger L86)**. Why: the per-phase comparison with build 139 survives on the measuring images
9. [accepted] Fourteen costs only the built crates can show: **measured at each crate's landing gate as named lines of
   its report**. Why: each is bounded by the bar table; a spike per item would rebuild most of the crate
10. [accepted] Which store each benchmark hands the SDK: **Retained: at_with(path, kit.clone()). Reusable verification
    and replay: memory_with(kit.clone()). Cold, fresh and mixed: off(). Each arm returns a Linter**. Why: Owner D4: "you
    should do what is best for ryo's perf profile and tm will figure it out after"; store mapping is the PM's
    application.
11. [accepted] How the benchmarks get build 139's session lines and event: **every image and the harness build through
    `Linter::instrumented` with a report adapter: `report::check_session_line()` in the images (written after `lint`),
    `report::node_counters_event()` in the harness; no benchmark calls `Linter::new`**. Why: owner (D6): "6. we want
    maxium instrumentation so we can default make great decisions" (ledger L49)
12. [accepted] Where the profile runs get `ryo-profile`: **from the tools' profiler package `tools/profiler`
    (`idiomatic-sh-ryo-profiler`, binaries `ryo-profile` and `ryo-profile-alloc`), a member of `tools/Cargo.toml` built
    with the tools' manifest; never from the `ryo` package**. Why: owner (D5): "5. agreed shouldbnt be part of ryo"
    (ledger L48, L77, L86)
13. [made] The harness and replay pools: **WorkerPool::try_default(kit.clone())? creates one default pool and uses its
    actual count. The outer scoped task scheduler remains independent. Single-worker replay runs inline on main;
    explicit counts use Workers(nonzero)**. Why: reading of adapter.rs:80-87 and tm_main.rs:50-59
14. [accepted] Which I001 implementation enters the build: **Rewrite the general query first; retain its findings and
    price evaluation**. Why: owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat";
    upgrades.md section 7
15. [made] Who registers the lint-image worker? **Each provider registers in the bundle owned by run and returns the
    name for the request**. Why: U10 and build 139 lint_image/main.rs:55–58,141–145.
16. [accepted] Where do tests obtain doubles? **Each target owns its mocks. All test code stays private. Each
    implementation has its own direct tests**. Why: D8, owner: "crates should be self contained" / "you can just mock
    the fixutr".

## 24. domain/measure

1. [accepted] How the tools reach a crate: a wrapper at the edge (design A) or ports in every service's `new` (design
   B)? **B: the tools are injected through every measuring service's `new`, Off in the product**. Why: each crate sees
   inside itself (a kernel, a stage) and the Off compiles away; owner: "B"
2. [accepted] One kit holding every tool, or one port per tool? **One injected thing; decision 8 makes it one adapter of
   one trait**. Why: owner: "we should have a data structure which holds all of our tools and we inject that"
3. [made] Who imports measure? **Measured services receive Instruments. Languages import its language-contract
   re-export. Table and symbols have no normal dependency on measure**. Why: The import graph places real tools in
   outbound/profile.
4. [made] Where allocation counts come from? **`dhat`, as build 139: each allocation test's binary declares
   `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` and reads `dhat::HeapStats::get().total_blocks`; this
   crate holds no allocator**. Why: the code's way: 2a207464c:crates/ryo/Cargo.toml:80-81 (`unsafe_code = "forbid"`) and
   core/src/outbound/scheduler/fixtures/fake.rs:53-55 (`dhat` is build 139's counter)
5. [made] A separate family of metered images, the bar images untouched? **Yes: `*_metered` images compose real tools;
   the bar images stay byte for byte `InstrumentsOff`**. Why: the bar is measured with no tool in it
6. [made] Drop the dormant step ledger instead of moving it? **Yes: runs, CPU and self CPU, rows in and rows out per
   point come back as the clock's and the counts' METER rows; the ledger's per-program split, cached-read exclusion and
   same-node nesting rule are not kept**. Why: its `configure` is called nowhere, so it never runs (mechanisms.md M46)
7. [accepted] How build 139's printed run counters (the `CHECK_SESSION` phase clocks) survive? **The edge prints the
   separate `CHECK_SESSION clocks` record from `clocks()`: prep, read_parse, first, second, project, assembly,
   admission, bound_proofs and the additional worker_cpu. Build 139 used worker_cpu in admission without printing it.
   Lint owns the independent live report**. Why: owner: "we noop them when we dont want to measure"; no engine crate
   reads a clock
8. [accepted] Nine tool contracts in one kit, or one trait with one Off? **One trait, `Instruments`, with one Off,
   `InstrumentsOff`**. Why: owner: "yes you've amde it too comoplex simplify it"
9. [accepted] Pick the tools by a cargo feature and a runtime list, or by the adapter passed in? **The adapter an edge
   passes to `new`**. Why: owner: "the "feature flags" should be different adapters passed in"
10. [made] Where the `'static` bound every erasing caller needs is written? **On the trait: `Instruments: Clone + Send +
    Sync + 'static`; no caller writes `I: 'static`**. Why: one bound instead of one per factory line; every adapter owns
    its state (fit.rs `linked`, `erase`)
11. [accepted] Where are tests defined? **The Off's and the mock's tests stay private to measure. The trait's promises
    are one test-only crate, `idiomatic-sh-ryo-measure-test` (5.5), run by measure and by ryo_profile. The crate
    declares no Cargo features**. Why: Owner D8: "Every single crate needs to be self-contained."; on the shared
    contract checks: "and include that in all of the specs then".
12. [made] How is nested measurement tested? **A private mock checks both workers’ paired counts and outcomes**. Why:
    The Start belongs to its originating thread.

## 25. outbound/profile

1. [accepted] Where does the crate live? **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, by the tree rules**.
   Why: owner: "they can turn it on if they want sure but the default must not be that"; `tools/` is unpublished and an
   edge never imports an edge
2. [accepted] Tools chosen by the adapter passed in, or by a cargo feature and a runtime list? **the adapter passed in:
   ten adapters, no feature, no runtime list**. Why: owner: "the "feature flags" should be different adapters passed in"
3. [settled] How does one adapter run several tools? **the tenth adapter `InstrumentsOnAdapter` calls the same
   crate-private tool modules; no application service, no type with nine type parameters; what it costs (the outer
   tools' bookkeeping inside inner windows, one engine copy per `--tool` arm) is section 8's**. Why: owner: "simplify
   it"; PATTERN.md rule 3 holds with no exception
4. [accepted] Where does `ryo-profile` live, and what does an install of idiomatic-sh-ryo build? **its own package
   `idiomatic-sh-ryo-profiler` in `tools/profiler` (`publish = false`, a member of `tools/Cargo.toml`, no library),
   outside the `ryo` package; installing idiomatic-sh-ryo builds and installs `ryo` only and compiles no profiling tool
   crate; the Linux-only tools sit under a target cfg and answer `unsupported` elsewhere**. Why: owner: "5. agreed
   shouldbnt be part of ryo" (D5); `tools/` rather than a third edge is the PM's applied default, as no answer came on
   the place (ledger L77)
5. [accepted] Where do allocation and heap counts come from? **dhat, build 139's counter: the allocations and heap
   snapshot tools read `dhat::HeapStats` in a second binary, `ryo-profile-alloc`, whose global allocator is
   `dhat::Alloc`; each tool's adapter owns the process's one dhat profiler; no hand-written allocator and no
   tikv-jemalloc-ctl**. Why: owner: "6. we want maxium instrumentation so we can default make great decisions" (D6); PM
   ruling R2 (no `unsafe`: 2a207464c:crates/ryo/Cargo.toml:80-81); dhat as
   2a207464c:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:53-55
6. [made] How do the run counters map points to build 139's keys? **Section 9’s grouped reads, terminal charged
   registration, posted delivery and evaluation and batch-relative worker windows; per-session epoch proof replacement
   and signed admission**. Why: the code's way: bench_support.rs:3-6, jobs.rs:11-15, session/measure.rs:58-67,
   entry.rs:313-316, :360-364, check_session.rs's `thread_cpu` sites
7. [made] Where does the clock line come out? **Separate METER rows and one measured clocks record; live carries
   counters and zero legacy clock fields**. Why: ledger L48: "`lines()` holds METER rows only, the `CHECK_SESSION
   clocks` text is the run-counters adapter's own output"; the type says which adapters have the line, so no edge
   branches on an empty answer
8. [made] Which tools does `InstrumentsOnAdapter` run? **the five in-process tools: hardware, trace, counts, run
   counters, clock; the instructions and samples tools (switched for an outside observer) and the allocations and heap
   snapshot tools (dhat's allocator) are passed alone by the run that sets up their observer or allocator**. Why:
   instructions and samples measure nothing without Callgrind or perf started with collection off (finding 4), and dhat
   needs its own binary (decision 5); every tool still runs, in the run that can read it (D6)
9. [settled] How do the instructions and samples tools switch their observer? **With --collect-atstart=no, toggle
   Callgrind on the executing thread at its outermost enter and final leave. Keep depths by ThreadId across every
   adapter sharing the child’s InstructionControl; outside Valgrind requests do nothing. Off Linux report
   collect=unsupported. The collector creates a distinct FIFO and observer per child and passes only its path. The child
   constructs one PerfControl::new(path), clones it into its samples adapters and joins workers before finish. Hold the
   shared mutex across both depth transition and command. On Linux open write-only with O_NONBLOCK; write enable\n at
   0→1 and disable\n at 1→0 in a single write. Absent reader, full pipe, disconnect, short write or other failure marks
   the session control=unsupported and releases the lock without retry. Off Linux report unsupported**. Why: M2.84;
   Callgrind switches collection state with its executing thread.
10. [settled] How does build 139's `--timings=chrome` survive? **Each instance owns a locked Chrome JSON writer for its
    TraceFile. Write named B/E events with pid, stable per-thread tid and monotonic microsecond timestamps on every
    enter/leave directly to that writer, including on reused workers. Escape names with serde_json. After workers join,
    finish closes the JSON array and flushes exactly once even with surviving clones. TraceReadings derives Clone and
    implements Debug manually without formatting the writer**. Why: M2.85 preserves the Chrome events of
    cli/src/timings.rs:113-136.
11. [made] What does a METER row hold per tool? **Group by point, tool and emitting library from the static prefix; sdk
    maps to ryo. Only the shared language contract emits language.***. Why: the reader's contract:
    checks/profiling.py:391-397 (KEYS and TWIN_TOOLS) (ledger L48)
