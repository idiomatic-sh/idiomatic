# Every decision waiting for you

One section per crate, copied from its one-page summary. My pick is in bold. Say yes, no, or change it, by crate and number. An item marked "Made 28 Nov (owner: make it now)" is already applied on the sheets; one marked "Measured at the gate" is a check on the built code, not a choice.

## 1. domain/table

1. Should the interface show how cells are stored (today's `cols`)? **No: logical words only.**
2. Is `table` its own crate in the domain layer? **Yes**: the kernels live in domain and may not import the store.
3. The table contract stood on its spike, which failed twice before variant C ran. Measured at the gate: **the whole listing (variant C plus `pack`/`lend`) at +0.2% instructions or less on fastapi and dagster against build 139, same findings**; a check, not a choice.
4. Where does a typed cell (`Value`) and its word encoding live? Made 28 Nov (owner: make it now): **on `relations`,
   final, as relations decision 3 picks**: the measurement did not touch typed cells, every listing already names
   `ryo_relations::FileId`/`NodeId`, and this crate keeps `CellWord` and `CellKind` only.
5. The packed form and opening a tree. Made 28 Nov (owner: make it now): **opening a tree is `ryo_tree::FileTree::writer`
   (no table line)**. Measured at the gate: `lend` and the packed reader at +0.2% instructions or less on fastapi and
   dagster against build 139, row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held.
6. Removing duplicate rows ("rows as a set") was operators' code over the table's cells. **It is the table's `Tables::distinct`**, confirmed by variant C.
7. The crate held two things, tables and the tree. Made 28 Nov (owner: make it now): **split; the tree is
   `domain/tree`**, so a tree change never reopens the measured table contract.

(The interface's name, its file layout and `column_number`'s home are settled by the domain pattern, PM 28 Nov; not yours to decide.)

## 2. domain/tree

1. Is the tree its own crate? Made 28 Nov (owner: make it now): **yes, `domain/tree`, second in the domain order.**
2. Where does the concrete tree live? Made 28 Nov (owner: make it now): **here (`FileTree`, `FileTreeWriter`,
   `KindSet`), not in the store**: one layout, no pool; the language no longer imports the store.
3. Made 28 Nov (owner: make it now): **`TreeRead` and `TreeWrite` stay traits, with `FileTree`/`FileTreeWriter` their one production implementation**: operators and the screen stay generic, their tests hand a small tree, every call static.
4. The tree words relations held. Made 28 Nov (owner: make it now): **eleven of them, `ChildOrdinal` and `NodeColumn` are here;
   `Half` (half a cell word) goes to `table`.**
5. `is_token -> bool`, `kind_codes -> &[u16]`, `KIND_LIMIT: usize`, and two calls with no line. Made 28 Nov (owner:
   make it now): **`form_of -> ElementForm`, `&[KindBits]`, `Count`; `acceptance_of` and `enter_implied_node` added.**

## 3. domain/symbols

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

## 4. domain/relations

1. Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places. **Move those 12 down (to `table`; `KindBits`, `FieldCode`, `PropertyId` to `tree`, Made 28 Nov); keep `Symbol`,
   `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` here.**
2. How rows come about (form, extent, size, keys) is catalog knowledge, which a plan needs when rules load.
   **Keep it all here; derive `is_key` from the form, never from `KEYS`** (that would mark 11 shared columns unique).
3. One sealed trait plus `all()`, or a second way in for each caller? **Keep the three ways callers use today, written as the contract**; the engine holds `Relation` values resolved once when rules load.
4. `capability_relation` and `is_declaring` were deleted at the tip because nothing called them. **Restore both from
   main**, with the round-trip test.
5. Sixteen tree words and macros sat in this crate with no home on any sheet. Made 28 Nov (owner: make it now): **the tree words went to `domain/tree`**, the rest to the sheets their callers name.

## 5. domain/operators

1. Is `run` generic over the store, with the store living in the worker's buffers? **Yes**: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them. (DI 28 Nov: generic at the trait,
   `Run<S>`, so no method names the store; the buffers open the store from the injected factory.)
2. Are the two calls the whole contract, with shape, gate and screening as reads of the prepared plan? **Yes**, plus
   the catalog and one compare call for plan's kind check, which execute nothing.
3. Two "plans" (main's `PlanUseCase::plan` beside the `plan` crate). Made 28 Nov (owner: make it now): **renamed `PrepareUseCase::prepare` and `PreparedProgram`** on every listing.
4. The `derived` crate (ordering and views for three operators). **Fold it into those operators**, carrying its three
   promises as tests; the fault gets two typed cases instead of naming another crate.
5. Operators no longer import `relations`. Made 28 Nov (owner: make it now): **the tree's `NodeColumn` moved down to `domain/tree`**, so a tree input names its columns with no catalog import.
6. Main's `PlanInputs::roots` and `Candidates`. Made 28 Nov (owner: make it now): **replaced by the tree input**; both are under NO LONGER PUBLIC with that fate.
7. `RewritesItem` (main's plan-time rewrites), which the domain design does not place: **`prepare/collections/rewrites/`**,
   the concept that runs them.

## 6. domain/ryoql

1. The older lowering. Settled 28 Nov (domain pattern): **deleted**, as design-ryoql-lowering.md applies it; its computed-column stop and start-up items are plan's.
2. The validate report and the kind check. Settled 28 Nov: **plan's**; `locate` stays here as `Check::locate`.
3. Parsing as its own step. Settled 28 Nov: **`Parse` is a concept of its own** (modules once per catalog, rules per call).
4. `read_root` and "modules already parsed" in the request have no caller today, but they are the room to stop
   re-parsing 410 rule texts at Python start-up (64 ms). **Keep both. And, by your "no optional" rule, not as a field
   that is empty when absent: two calls, `check(query)` and `check_parsed(query, &modules)`.**
5. Who owns a request's declared inputs. Settled in the review round: **`HostedRelation` is relations'; `BoundObservationInput` and `ObservationName` are this crate's**.

## 7. domain/plan

1. Who decides which steps run per file and what crosses? **The plan decides it when rules load, with operators telling
   it a step's output columns without running it.** The biggest memory gain on record (dagster 1,245 → 477 MiB) rests on this.
2. Who owns the step type? **Operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself** (design-ryoql-lowering.md decision C).
3. Who builds the `query validate` report? **`plan` answers only steps, headings or the refusal; the validate command
   assembles the report.**
4. One plan for the whole pack downstream. Settled by review B4: **one pack plan**; no per-rule subset is offered.
5. Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated, plus a new test of the cut; main's
   tests of its deleted optimizer are recorded as not carried.**
6. Where the cut's operator knowledge lives. Made 28 Nov (owner: make it now): **plan matches the typed operator calls it needs** (select, axis, antijoin, the joins); no per-call read is added to operators.
7. The computed-column stop (design-ryoql-lowering.md A): **type computed columns and keep checking**; up to 694 mutant
   oracle rows change from accepted to refused.

## 8. domain/programs

1. Prepare once per lint call, per request, or cache across calls? **Once per call; lint may keep the set for an
   equal next call; no plan cache inside programs.**
2. Work out what each rule reads per language at load, or per worker per visit as today (1.637 s against 0.351 s
   on ten workers)? **At load, with the linked languages in the request.**
3. One merged plan for the load, or a plan per rule? **One merged plan** (review B4 settles plan's side the same way).
4. A rule that observes others names them by rule id, without their text, so each is parsed once (64 ms of Python
   start-up today)? **Yes.**
5. Who owns the facts a load needs about a language? **programs owns them as data; the language crate answers them
   once, when linked, with this value**, so a language is never described twice.
6. Requests in one call that declare host relations differently? Made 28 Nov (owner: make it now): **merge
   declarations by name; load separately only when one name has two shapes.** Both paths are built.
7. One plan across module catalogs, so equal steps from two catalogs are one? **Yes: plan lowers every pack into one.**

## 9. application/screen

1. Where does each operator's "can this produce rows" meaning live? **In the operators crate (`Gate` and the step
   summary); the screen keeps only its language-aware part**, so a new operator is screened from its own folder.
2. May the screen answer a rule itself ("exactly these nodes") rather than only filter? Made 28 Nov (owner: make it now): **yes, keep it**,
   with the missing test that its rows equal the evaluated rows written in the same landing.
3. Prepare once per language and share it across workers, rather than once per worker? **Yes.**
4. One `screen` call per file with fills on demand, rather than two calls with a fill in between? **One call.**
5. "Does this rule apply to this file at all" (rejected syntax): **stays in `execute`**, not here.
6. May crates in the same layer import each other when there's no loop (`execute` calls `screen`)? **Yes**, written
   into the plan's import rules.

## 10. application/execute

1. Should `execute` ask the language for the file itself, or be handed a file the language already opened?
   **It asks**: that keeps "one file" in one crate.
2. No binding when a worker opens: **the prepared rules are frozen and only read**; binding and the reader plan are programs' load, once (perf row 13).
3. Who gives a file its share of the cross-file data? **`project`, through `ProjectTables` above**, so one crate
   builds that data once.
4. The screen and the steps both fill a file's facts. **Two ports, one cache behind them**, with a test that a relation is filled at most once per file.
5. Findings stay as tables in the worker's memory pool rather than a separate packed format. Made 28 Nov (owner: make it now): **yes.** Measured at
   the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes retained).
6. May crates in the same layer import each other when there's no loop (`execute` calls `screen`; `project` reads
   `execute`'s output)? **Yes**, written into the plan's import rules.
7. Main's per-step counting interface (`ObserverPort`; nothing reads it on the perf branch): **drop the per-step
   part, keep per-file counts** in `ScanCounters`.
8. Running a rule and filling facts both need the worker's memory pool. **One pool, lent back and forth**: two pools
   would split the memory budget.
9. The scan use case holds the screen and the run as type parameters, against Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3: collaborators injected at `new` as generic parameters; this one, holding screen's service, takes one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.

## 11. application/project

1. The language contract already has a `ProjectUseCase` (a language reading its manifests). **Rename this crate
   `cross_file`**; its trait is already `CrossFileUseCase`.
2. How a carried table crosses workers. **A finished table frozen read-only, which any worker reads with no copy**; no spill adapter is built (store decision 3).
3. Carried rows are never kept between runs; on an unchanged rerun the last cross-file answers are replayed and this
   phase is not entered. **Yes, as reworded.** Measured at the gate (decision 5).
4. The disk lookups for the project (today's `Environment`, `Authority`) **move to the corpus crate**, offered as the
   language's `FileProject`; this crate and execute see only that.
5. Main's per-rule memory budget guard has no caller at the tip. **Restore it** as `CrossFileRun.budget`; a refused rule
   answers "over budget".
6. The warm and one-edit runs. Measured at the gate: **Django warm rerun no more than 69.1 ms and one edit no more than
   2,481 ms against build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md), +0.5%** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars), this sheet and the cache's together.
7. `project` imports `execute`, a crate in the same layer. **Allow same-layer imports when there is no loop**, written
   into the plan.
8. Who works out a cross-file finding's line and column? **`run` does**, from the bytes each file was read with, using
   locate code shared with execute.
9. The tip's reuse of one rule's intermediate result in another (no measured gain of its own): Made 28 Nov (owner:
   make it now): **not carried**; no listing has a line for it.

## 12. outbound/language

1. One per-file contract, one linked language (go today builds its walk twice)? **Yes**. Made 28 Nov (owner: make it
   now): **"named" relations are kept** (a designed contract is not removed for having no user today).
2. Whose type is the tree? Made 28 Nov (owner: make it now): **`domain/tree`'s `FileTree`, named here and handed in**;
   generics through nine languages cost too much, and the language no longer imports the store.
3. Keys stated once, read from the catalog? **Yes**. Made 28 Nov (owner: make it now): **key bodies are not required**
   (go, rust and typescript have none; no engine code asks a key).
4. One "what is wanted" type: **operators' `Demand` and render types, named here, not redefined**.
5. Accept one `dyn` call per file and one per relation fill (nine languages in one run-time list)? **Yes**.
6. Project rows still cross one `dyn` call each. Made 28 Nov (owner: make it now): **keep `dyn RowWriter`**. Measured
   at the gate: the warm and one-edit cells no more than +0.5% CPU against build 139.
7. May the language import the store (same layer, no loop)? Made 28 Nov (owner: make it now): **no longer asked**:
   the tree is a domain crate, so the language imports no outbound crate.
8. The nine languages import this crate alone, through 78 re-exports? **Yes**.
9. `walk_file`, `buffers`, `project_structure` serve only the kit and tests. **Replace with `open` then `visit`.**

## 13. outbound/store

1. Is a file's tree the store's? Made 28 Nov (owner: make it now): **no: `domain/tree` holds it**; the store loses its tree section and no longer imports relations.
2. Who measures process memory (`MemoryPort`)? **`lint`, not the store**: the store owns one thing, tables.
3. Where the pools live. Made 28 Nov (owner: make it now): **thread-local inside the store, as today's measured code.**
   No disk-spill store is built; the contract test takes the adapter as a parameter, as main's did.
4. The `table` crate lacked two lines the store needed: open and close a tree, and a per-worker maker. Made 28 Nov
   (owner: make it now): **the tree is `domain/tree`'s, opened by `FileTree::writer` (no port line); the per-worker
   maker is the opener closure lint and project already take (`Fn(WorkerCount) -> S`), no trait.** The store holds no
   tree. DI 28 Nov (bead .114; owner: dependency injection "makes testing so much easier"): the maker part is superseded:
   **the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new`** (PATTERN.md rule 3).
5. A language's file words are translated on every read today. Made 28 Nov (owner: make it now): **the `symbols`
   sheet's fix (the language writes the run's words)**, so the store drops the translation and never imports `symbols`.
6. The store imported `scheduler`'s `WorkerCount`, one outbound crate importing another. Settled 28 Nov (DI, bead
   .114): **no longer asked**: `worker` takes the table's `WorkerShare`, and the store imports `table` only.
7. Every table line rests on the speed measurement. Measured at the gate: **instructions in this crate no more than
   +0.2% on fastapi and dagster against build 139** (variant C ran: -0.068% / -0.294%, marked invalid by its noise
   bound), with `pack`/`lend` inside the same image.

## 14. outbound/cache

1. The perf branch's whole-session store (the 290 MB one): keep it behind a bench switch, or drop it? **Drop it**:
   one store, 2,949 lines gone. Its 32 ms Django warm run is recovered by decision 3.
2. Who makes the build identity that stops one build replaying another's findings? **The edge, once, from the
   binary's build id** (hash the binary only if a host strips the id), handed to `file`.
3. On an unchanged rerun, also replay the rules that read across files (the small store reruns them every time: 87 ms
   against 32 ms on Django)? **Yes**, with a test that editing any one file reruns them all.
4. Records are plain bytes the cache frames, and `lint` decides what they say. **Bytes**, with the test that the store
   holds findings and nothing else.
5. Confirm no file's cross-file contribution is kept (keeping them breaks the 2.48 MB size bar; not keeping them leaves
   one edit on Django at 475 ms against 177 ms). Made 28 Nov (owner: make it now): **confirm.** Measured at the
   gate: one edit on Django no more than 2,481 ms against build 139's own 2,469 ms CPU (+0.5%; measured 28 Nov, stub-compile.md; the stage-3 bar is 177 ms; K measured 475 ms).
6. The warm and one-edit runs on the small store plus decision 3. Measured at the gate: **Django warm rerun no more than 69.1 ms and one edit no more than 2,481 ms against build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md), +0.5%** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars).

## 15. outbound/corpus

1. `corpus` uses `language`'s file-path words; both are outbound crates. Allow one outbound crate to import another when
   there is no loop? **Yes, write it into the plan**; otherwise the words move down to `relations`.
2. Keep one path-glob implementation, the SDK's fast one, with `select` added? **Yes**, with the scan-equality tests first.
3. Should every read also compute a content hash? **No**: the corpus gives identity and bytes; the cache hashes only what
   it keeps (hashing every read measured at +600 M instructions).
4. Bring back the memory adapter, the corpus fake and the globs fake, deleted for having no caller? **Restore all three**:
   requests that give files as text then go through the port.
5. Check a read is stable with one `fstat` rather than one before and one after? **One**: two adds a syscall per file.
6. One corpus value per root per call, with the listing passed to `inventory`, rather than one per request? **One per
   root per call**: requests over one root share reads and disk lookups, as today.

## 16. outbound/scheduler

1. `on_owner` (the SDK's per-round owner thread). Settled by review B5: **dropped**; nothing calls it once lint keeps no live session.
2. The same 20-line "run these jobs, collect answers in order" helper is written three times today. Should it live
   here, public, as `spread`? **Yes**: one definition, and any change to how jobs are handed out lands in this crate.
3. Pool sizing (`workers_to_start`) sits in `values`, which is being dissolved, with three types for one worker
   count. **Move it here and fold the three into `WorkerCount`.**
4. Keep jobs as boxed closures, or make `run` generic for zero indirect calls? A generic `run` stops the SDK holding
   one scheduler without a type parameter. **Keep the boxed closures**; the cost measured within noise.
5. Two other "run these jobs" contracts exist: the benchmark crate's (a thread per task, so waiting tasks can't
   deadlock) and the Rust language's private one (a language may only import `language`). **Leave both where they
   are**; they are different contracts, carried by the benchmarks and languages sheets.
6. The store imports `WorkerCount` from here: one outbound crate importing another, which the plan's import rules
   don't list. **Allow same-layer imports when there is no loop** (the scheduler imports nothing, so none can
   form); otherwise `WorkerCount` moves to a shared domain crate.
7. The SDK must hold a scheduler in a struct field, but the factories return an unnameable `impl SchedulerPort`.
   **Hold it as `Arc<dyn SchedulerPort>`** (one indirect call per set) rather than making the rayon adapter's type public;
   TM 28 Nov: the blanket `Arc<P>` impl goes (`no-sync-in-public-api`), a holder passes `&*pool` (`spread` takes `?Sized`).

## 17. inbound/lint

1. Many request words (rule id, path, parameter name, language name) are defined twice today, once in the SDK and once
   in the crate that owns the idea. **One definition each, in its owner; lint keeps only lint's own words.**
2. `query run` needs the same run as lint but prints a table. **A second call, `rows`, that returns the finished
   table**, with the memory budget passed to that call only; the SDK's `Linter` still shows only `new` and `lint`.
3. Today an identical later call is answered from a short list of past answers: a second cache, whose hashing cost
   about 600 million instructions to reuse 205 of 46,831 calls. Made 28 Nov (owner: make it now): **drop it.** Measured
   at the gate: the Tastemaker check at one and ten workers no more than 0.5% slower than build 139.
4. What one call keeps for the next. **Kept answers live in the cache; lint privately keeps the last prepared rules
   and glob matchers behind a short lock.** No thread-local session, and nothing of it public.
5. Contracts lint no longer calls: `OpenUseCase` folds into lint, the row writer goes to the command line, the
   line/column helper to `execute`. **As listed; `OpenUseCase` needs your yes**, since a designed use case is folded.
6. Warm reruns: build 139 answers a Django rerun in 68.8 ms CPU (measured 28 Nov, one worker; the stage-3 bar is 32 ms); the drafted cache measured 87 ms. Measured at the gate: **Django warm rerun no more than 69.1 ms and one edit no more than 2,481 ms against build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md), +0.5%** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars),
   with the cache replaying cross-file answers; if either is slower, the sheets change, not the bar.
7. The lint use case keeps its scan, receive and cross-file use cases generic against Tastemaker's `use-case-ports`; every other collaborator is an `Arc<dyn ..Port>`. Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3, form B: one environment `LintUseCaseImpl<E: LintEnv>`; the store opener `St` goes, since the factory is injected into scan and cross-file). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112); perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.

## 18. inbound/validate

1. Validate keeps the language port for its one call. Settled by the review: **keep it** (main's shape).
2. `Uncompilable` is in the type and handled by the SDK and the command line, but nothing builds it today (a plan
   refusal comes out as `Refused` at byte 0). **Build it again from the plan's refusals**, with the whole text as its
   place, plus a new oracle case. The other way: delete the variant from three crates and keep today's bytes.
3. A refused rule's wording during lint. Settled: **the SDK edge asks validate**; lint does not import validate.
4. The report's operator words (`join`). Settled by the review: **operators keeps `Join` as a written name with no kernel**, so the report keeps its bytes.
5. The SDK has its own copy of validate's types and 318 lines translating one into the other. Re-exporting this
   crate's types changes how 29 of the 31 oracle refusals print (for example `Invalid { span, message }` becomes
   `Refused { error: RefusedQuery { kind: Invalid, .. } }`). **Re-export, and prove each old answer equal in meaning
   (kind, message, span, origin) by the oracle's generator**, rather than keep a second family of error types.
6. Byte identity of `ryo::query::validate` once the SDK re-exports this crate's types. **Semantic identity row for row, checked by the generator** (message, span and origin equal).

## 19. inbound/describe

1. The relation pair keeps the language port though it only lists the catalog. Settled by the review: **keep the port** and its tested failure path.
2. An operator's written name had no type. **Operators list it (`find`, `word`) and this crate uses `word`**, one lookup instead of describing all.
3. The grammar description (`ryo::query::describe`) stays in `ryoql`, and the SDK keeps building it there.
   **Leave it in `ryoql`**: re-offering it here would define a one-call use case twice.
4. The relation and operator counts are pinned as literals in four places each (this crate, its feature, the SDK, the
   command line), so adding one relation edits four crates. **Pin each count once, where the list is defined**; here
   the tests compare against the catalog's own length, in the documented order.
5. The operator use cases are handed the operators' catalog instead of reaching into the old engine for it.
   **Hand it in (`new(catalog)`)**: this crate builds nothing, and a test can pass a fake.
6. Tastemaker's `hex-cohesion` sees two hexes here: the operator pair (over the operators' catalog) and the relation pair (over the language port) share no port, domain concept or service (row V72). The literal fixes are two crates, or a concept both pairs really use. **One crate; give the operator report its output columns as `ColumnDescription` (the type relation columns already use), so all four use cases name the one `description` concept** (needs operators' `OperatorDescription` to list its output columns; a builder checks it).

## 20. edges/sdk

1. Re-export the lower crates' types, or keep SDK copies kept in step by mapping code (about 700 lines today)?
   **Re-export**: one definition each and the mapping goes; the cost is that a change in `lint` is an SDK version change.
2. Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? It puts a `rayon` type in the public API, but lets Tastemaker
   run the linter on its own pool. TM 28 Nov (Tastemaker's `no-sync-in-public-api`, `client-at-adapter`): **drop it and add
   `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`**: Tastemaker builds `rayon_over(pool)` in its own composition, so still one
   pool in one process, and no `rayon` type in the SDK.
3. The corpus is per request. Settled by review B7: **lint takes a corpus factory**, called per request.
4. What `ryo::languages` keeps. **Three names (`LanguageConnection`, `LanguageName`, `Recognition`)**; `reads` and
   `skipped` become public methods of the language crate's `Languages`, and the benchmark asks a language through it.
5. One home for query text and the checked names. **ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.**
6. Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ..) belong to `table`. **Keep them in
   `table`** (its contract passed its measurement); never SDK copies.
7. The plan lets an edge import inbound crates and the factories it wires, yet a user cannot build a `LintRequest`
   without lower names such as `RuleId`. **Widen the rule: an edge may also re-export the types an inbound request or
   report names.**

## 21. edges/cli

1. Should the command line build `query run` itself, or call the SDK as it does today? **Build it here**, as the
   released version did: the rule says the two edges share nothing. The cost: a change to lint's parts is made in
   both edges.
2. Where `query run`'s table is shaped. Settled by review B8: **lint's `rows` answers the finished report**; the command line prints.
3. Keep all 59 items the shared spec writes, or cut to the 3 the program needs (`run`, `command`, `edge_at`) with a
   new spec version for all three command lines? The review says cut; I said keep. **You decide.** The progress line's
   two named cases (above, in place of "maybe a layer") need that new spec version too.
4. One language list in place of three generated ones. **One list.**
5. The replay suite (61 tests) proves lint through the SDK, not the command line. Made 28 Nov (owner: make it now): **keep it
   here**, restated only where it names `linked_sdk`; no later move.
6. Lint's error type stays open to new variants (for SDK users), so the command line keeps one catch-all "report it"
   arm. **Keep it open**; a test names every variant known today.

## 22. languages

1. Move all nine onto the one contract, dropping `ParseContract`? Go builds its walk twice today; python's two copies
   disagree on "uses the project". **Yes, all nine in the same landing as the language contract.**
2. Take `walk()` off the product surface (python, typescript and rust have it; its only callers are doctests and a bench
   nothing builds) and give every language `fixtures::walk()`? **Yes**: one way to link a language.
3. Bring back what the old-reader removal deleted by mistake: the allocation test and the per-language read bench, in all nine.
   **Yes, re-pointed at the walk as go's already is**, plus python's and typescript's extra bench workloads.
4. One dependency: **`ryo_language` re-exports the words a language writes**, so the nine import it alone.
5. Delete the 96 comment-only files during the move (two are wrongly named as the home of measured gains)? **Yes.**

## 23. benchmarks

1. The Tastemaker image replays captured calls through the executor's own driver, not the SDK, and the executor goes
   away. **Replay each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; before the executor is
   deleted, run both paths on build 139 and require byte-equal receipts, any difference shown to you.**
   The replay receipts hash the executor's answer format, which the new tree does not have. **Rebuild that byte form
   from the SDK's findings; if it cannot match, re-take the receipts once, as one recorded change.**
2. Where the three lint images go once their crate is deleted. **`crates/ryo/benchmarks/lint_images`, its own
   workspace, beside `retention`**, with the build script reading the path from one place.
3. The harness reads three strings from `values`, two naming events nothing sends. **The harness holds the three
   strings itself**, as it already holds its own ten.
4. The harness's two profiling contracts (`ProfileUseCase`, `ProfileToolsPort`) were removed on the perf branch.
   **Restore both**, with `profile_tools` as the one Linux adapter.
5. Repair the gate before the build, as one batch (review B9): **a precondition, not a pick**: retire G1 and G3, fix the rest with one planted failure each, copy the build-139 images, re-take build 139's cells.
6. Three tests fail at build 139 (the harness's `measure_corpus`, the Ruff bench's two `succeeds`). **Fix all three
   before the build; if one's behaviour is gone on purpose, you rule on it by name and the test changes, never
   skipped.**
7. The harness's `EnginePort` (its one door to the SDK). **Carried unchanged** in `tools/benchmark`.
8. The seven phase clocks of `CHECK_SESSION live` that the gate scripts read. **Keep the seven names, each mapped to the new phases**, so the per-phase comparison with build 139 survives.
