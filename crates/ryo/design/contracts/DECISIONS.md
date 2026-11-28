# Every decision waiting for you

One section per crate, copied from its one-page summary. My pick is in bold. Say yes, no, or change it, by crate and number.

## 1. domain/table

1. Should the interface show how cells are stored (today's `cols`)? **No: logical words only.**
2. Is `table` its own crate in the domain layer? **Yes**: the kernels live in domain and may not import the store.
3. Where does a typed cell (`Value`) and its word encoding live? The measurement did not touch it. **Here, beside
   `CellWord` and `CellKind`**, as the relations and store sheets pick: one place says how a value becomes a word.
4. The packed form is listed but unmeasured; opening a tree has no call. **Price `lend` before the build; add tree open/close with decision 5.**
5. The crate holds two things, tables and the tree, and neither reads the other. **Split the tree into
   `domain/tree` at the build**, so a tree change never reopens the measured table contract.

## 2. domain/symbols

1. The types are already renamed (`TextId`, `Dictionary`, `FrozenDictionary`) so they no longer clash with a file's
   own `Symbol`. Rename the crate to `dictionary` too? **Keep `symbols`**: no other crate asks.
2. How workers share it: copy a snapshot into each worker (the parked many-worker work, which lost its gain to the
   copy), or one frozen dictionary read by all plus a small layer per worker? **Frozen plus a layer per worker**: the
   language already works this way and it is tested.
3. One dictionary for languages and the run, or two? Today each language keeps its own and the executor translates
   every file's words. **One: a language adds straight into the worker's layer**, kept only if it is no slower on
   Python, TypeScript, Rust and Tastemaker; otherwise keep the two and today's translation.
4. The old engine had two calls, "intern" and "mint", that always did the same thing. **Drop `mint`.**
5. What findings keep after a worker ends. Today: a lock-guarded store written while workers run. **A small frozen
   dictionary of only the texts the kept findings name**: no lock, and memory does not grow with the workspace.

## 3. domain/relations

1. Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places. **Move those 12 to `table`; keep `Symbol`, `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` here.**
2. How rows come about (form, extent, size, keys) is catalog knowledge, which a plan needs when rules load.
   **Keep it all here; derive `is_key` from the form, never from `KEYS`** (that would mark 11 shared columns unique).
3. The typed cells (`Value`, `FileId`, `NodeId`, the cross-file `Name`, ..) were waiting on the table spike, which
   failed. **Own them here, as today**; they can move to `table` later as one group.
4. `capability_relation` and `is_declaring` were deleted at the tip because nothing called them. **Restore both from
   main**, with the round-trip test.
5. Twelve tree words (`Flags`, `Extent`, `Expanded`, ..) are not the catalog but no sheet takes them. **Hold them here,
   public, until the table's tree half lists them.**
6. Every public `Option` is gone: eleven lines became named answers (`FactForm` carries extent and size;
   `RelationLookup`, `ColumnLookup`, `KindColumn`, `RelationPromise`, `SymbolMeaning`). **Take them as drafted.**

## 4. domain/operators

1. Is `run` generic over the store, with the store living in the worker's buffers? **Yes**: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them.
2. Are the two calls the whole contract, with shape, gate and screening as reads of the prepared plan? **Yes**, plus
   the catalog (describe) and one compare call for ryoql's kind check, which execute nothing.
3. The first call is `plan`, beside a crate also called `plan`. **Rename to `PrepareUseCase::prepare` and
   `PreparedProgram`**; the listing keeps today's names until you say.
4. The `derived` crate (ordering and views for three operators). **Fold it into those operators**, carrying its three
   promises as tests; the fault gets two typed cases instead of naming another crate.
5. Operators no longer import the relation catalog; the `plan` crate numbers relations. **Move the tree's column list
   down into `table`** so it exists once; if `table` declines, keep a copy here.
6. `PlanInputs::roots`: nothing in the new design reads it; the tree input gives the same rows. **Replace it with the
   tree input** and drop `project`'s empty version.

## 5. domain/ryoql

1. The older lowering (5,625 lines) is a second lowering beside the plan's, but today it is the only source of the
   33 refusals that point at a place in the text. **Keep it private for this build, for those refusals only; one
   tracked bead adds places to the plan's refusals and deletes it.** If you rule "no half-way state", that bead joins
   this build.
2. Where the validate report and the kind check go: in ryoql they make a loop with `plan`. **Both go to `plan`;
   the glob/prefix/regex comparison goes to `operators`; only "where is this word written" (`locate`) stays here.**
3. Should parsing for the lint path be ryoql's own use case instead of the executor parsing for itself? **Yes,
   `ParseUseCase` with two calls, so the caller keeps one catalog's answer for the whole round, as today.**
4. `read_root` and "modules already parsed" in the request have no caller today, but they are the room to stop
   re-parsing 410 rule texts at Python start-up (64 ms). **Keep both. And, by your "no optional" rule, not as a field
   that is empty when absent: two calls, `check(query)` and `check_parsed(query, &modules)`.**
5. Which crate owns the request's declared inputs. **Hosted relations to `relations`; observations and the request
   itself to ryoql.**

## 6. domain/plan

1. Who decides which steps run per file and what crosses? Today the executor works it out late, untested; the old
   design had the planner do it. **The plan decides it when rules load, with operators telling it a step's output
   columns without running it.** The biggest memory gain on record (dagster 1,245 → 477 MiB) rests on this.
2. Who owns the list of operators and the plan's name? **Operators owns the one list of operator calls and their
   arguments; plan owns `Plan`, `PlannedRule` and `Cut`** (`FinishPlan` is renamed `Plan`).
3. Who builds the `query validate` report? **`plan` answers only the step count or the refusal; the validate command
   assembles the report** from the query check and this count. The kind word lists move down to `relations`.
4. Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated against the new plan, plus a new
   test of the cut; main's tests of its deleted optimizer are recorded as not carried.**
5. The cut must know which columns each reader reads (a filter, a tree step, an anti-join). **Plan matches those few
   operator kinds itself for now**, as its passes already do; move it into operators when a second crate needs it.

## 7. domain/programs

1. Prepare once per lint call, per request, or cache across calls? **Once per call; lint may keep the set for an
   equal next call; no plan cache inside programs.**
2. Work out what each rule reads per language at load, or per worker per visit as today (1.637 s against 0.351 s
   on ten workers)? **At load, with the linked languages in the request.**
3. A rule that observes others names them by rule id, without their text, so each is parsed once (64 ms of Python
   start-up today)? **Yes.**
4. Who owns the facts a load needs about a language? **programs owns them as data; the language crate answers them
   once, when linked, with this value**, so a language is never described twice.
5. Requests in one call that declare host relations differently? **Merge declarations by name; load separately only
   when one name has two shapes; measure how often that happens first.**
6. One plan across module catalogs, so equal steps from two catalogs are one? **Yes: plan lowers every pack into one.**

## 8. application/screen

1. Where does each operator's "can this produce rows" meaning live? **In the operators crate (`Gate` and the step
   summary); the screen keeps only its language-aware part**, so a new operator is screened from its own folder.
2. May the screen answer a rule itself ("exactly these nodes") rather than only filter? **Yes, keep it**, and write
   the missing test that its rows equal the evaluated rows before the build.
3. Prepare once per language and share it across workers, rather than once per worker? **Yes.**
4. One `screen` call per file with fills on demand, rather than two calls with a fill in between? **One call.**
5. "Does this rule apply to this file at all" (rejected syntax): **stays in `execute`**, not here.
6. May crates in the same layer import each other when there's no loop (`execute` calls `screen`)? **Yes**, written
   into the plan's import rules.

## 9. application/execute

1. Should `execute` ask the language for the file itself, or be handed a file the language already opened?
   **It asks**: that keeps "one file" in one crate.
2. Who gives a file its share of the cross-file data? **`project`, through `ProjectTablesPort` above**, so one crate
   builds that data once.
3. Findings stay as tables in the worker's memory pool rather than a separate packed format. **Yes**, checked against
   today's memory figures at the build.
4. Main's per-step counting interface (`ObserverPort`; nothing reads it on the perf branch): **drop the per-step
   part, keep per-file counts** in `ScanCounters`.
5. May crates in the same layer import each other when there's no loop (`execute` calls `screen`; `project` reads
   `execute`'s output)? **Yes**, written into the plan's import rules.
6. Running a rule and filling facts both need the worker's memory pool. **One pool, lent back and forth**: two pools
   would split the memory budget.

## 10. application/project

1. The language contract already has a `ProjectUseCase` (a language reading its manifests). **Rename this crate
   `cross_file`**; its trait is already `CrossFileUseCase`.
2. Carried rows are never kept between runs; on an unchanged rerun the last cross-file answers are replayed and this
   phase is not entered. **Yes, as reworded**, measured first (decision 5).
3. The disk lookups for the project (today's `Environment`, `Authority`) **move to the corpus crate**, offered as the
   language's `FileProject`; this crate and execute see only that.
4. Main's per-rule memory budget guard has no caller at the tip. **Restore it** as `CrossFileRun.budget`; a refused rule
   answers "over budget".
5. **Measure the warm and one-edit runs before agreeing** this sheet and the cache's.
6. `project` imports `execute`, a crate in the same layer. **Allow same-layer imports when there is no loop**, written
   into the plan.
7. Who works out a cross-file finding's line and column? **`run` does**, from the bytes each file was read with, using
   locate code shared with execute.
8. The tip's reuse of one rule's intermediate result in another (no measured gain of its own): **not carried now**; a
   perf bead measures it after the build.

## 11. outbound/language

1. One per-file contract, one linked language (go today builds its walk twice)? **Yes**; keep "named" relations for now.
2. Whose type is the tree? **The store's, named here and handed in**; generics through nine languages cost too much.
3. Keys stated once, read from the catalog? **Yes**; don't yet force go, rust and typescript to add key bodies.
4. Accept one `dyn` call per file and one per relation fill (nine languages in one run-time list)? **Yes**.
5. Project rows still cross one `dyn` call each. **Keep only if the warm and one-edit benchmarks show no cost.**
6. May the language import the store (same layer, no loop)? **Yes**, written into the plan's import rules.
7. The nine languages import this crate alone, through 78 re-exports? **Yes**.
8. `walk_file`, `buffers`, `project_structure` serve only the kit and tests. **Replace with `open` then `visit`.**

## 12. outbound/store

1. The `table` crate still lacks two lines the store needs: open and close a tree through the port, and a per-worker
   maker so `lint` can hand out stores without naming this crate. **Add both to `table`.**
2. Who measures process memory (`MemoryPort`)? **`lint`, not the store**: the store owns one thing, tables.
3. Where the pools live. **Thread-local inside the store, as today's measured code.** Main's disk-spill store is not
   built now; the contract test is written so it can plug in later.
4. A language's file words are translated on every read today. **Take the `symbols` sheet's fix (the language writes
   the run's words)**, so the store drops the translation and never imports `symbols`.
5. The store imports `scheduler`'s `WorkerCount`, one outbound crate importing another. **Allow same-layer imports
   when there is no loop**, rather than define the count twice.
6. Every table line is unproven until the speed spike passes (variant B failed at +0.49% against +0.2%; variant C
   not yet run). **Run variant C before building.**

## 13. outbound/cache

1. The perf branch's whole-session store (the 290 MB one): keep it behind a bench switch, or drop it? **Drop it**:
   one store, 2,949 lines gone. Its 32 ms Django warm run is recovered by decision 3.
2. Who makes the build identity that stops one build replaying another's findings? **The edge, once, from the
   binary's build id** (hash the binary only if a host strips the id), handed to `file`.
3. On an unchanged rerun, also replay the rules that read across files (the small store reruns them every time: 87 ms
   against 32 ms on Django)? **Yes**, with a test that editing any one file reruns them all.
4. Records are plain bytes the cache frames, and `lint` decides what they say. **Bytes**, with the test that the store
   holds findings and nothing else.
5. Confirm no file's cross-file contribution is kept (keeping them breaks the 2.48 MB size bar; not keeping them leaves
   one edit on Django at 475 ms against 177 ms). **Confirm**; the one-edit run is later work on the cross-file phase.
6. **Measure the warm and one-edit runs on the small store plus decision 3 before agreeing** this sheet.

## 14. outbound/corpus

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

## 15. outbound/scheduler

1. The same 20-line "run these jobs, collect answers in order" helper is written three times today. Should it live
   here, public, as `spread`? **Yes**: one definition, and any change to how jobs are handed out lands in this crate.
2. Pool sizing (`workers_to_start`) sits in `values`, which is being dissolved, with three types for one worker
   count. **Move it here and fold the three into `WorkerCount`.**
3. Keep jobs as boxed closures, or make `run` generic for zero indirect calls? A generic `run` stops the SDK holding
   one scheduler without a type parameter. **Keep the boxed closures**; the cost measured within noise.
4. Two other "run these jobs" contracts exist: the benchmark crate's (a thread per task, so waiting tasks can't
   deadlock) and the Rust language's private one (a language may only import `language`). **Leave both where they
   are**; they are different contracts, carried by the benchmarks and languages sheets.
5. The store imports `WorkerCount` from here: one outbound crate importing another, which the plan's import rules
   don't list. **Allow same-layer imports when there is no loop** (the scheduler imports nothing, so none can
   form); otherwise `WorkerCount` moves to a shared domain crate.
6. The SDK must hold a scheduler in a struct field, but the factories return an unnameable `impl SchedulerPort`.
   **Add the blanket `Arc<P>` impl** (one indirect call per set) rather than making the rayon adapter's type public.

## 16. inbound/lint

1. Many request words (rule id, path, parameter name, language name) are defined twice today, once in the SDK and once
   in the crate that owns the idea. **One definition each, in its owner; lint keeps only lint's own words.**
2. `query run` needs the same run as lint but prints a table. **A second call, `rows`, that returns the finished
   table**, with the memory budget passed to that call only; the SDK's `Linter` still shows only `new` and `lint`.
3. Today an identical later call is answered from a short list of past answers: a second cache, whose hashing cost
   about 600 million instructions to reuse 205 of 46,831 calls. **Drop it**, unless the Tastemaker check, measured at
   one and ten workers, gets more than 0.5% slower; then it comes back, private to lint.
4. What one call keeps for the next. **Kept answers live in the cache; lint privately keeps the last prepared rules
   and glob matchers behind a short lock.** No thread-local session, and nothing of it public.
5. Contracts lint no longer calls: `OpenUseCase` folds into lint, the row writer goes to the command line, the
   line/column helper to `execute`. **As listed; `OpenUseCase` needs your yes**, since a designed use case is folded.
6. Warm reruns: build 139 answers a Django rerun in 32 ms; the drafted cache measured 87 ms. **Measure the warm and
   one-edit cases with the cache replaying cross-file answers first; if either is slower, the sheets change, not the bar.**

## 17. inbound/validate

1. `Uncompilable` is in the type and handled by the SDK and the command line, but nothing builds it today (a plan
   refusal comes out as `Refused` at byte 0). **Build it again from the plan's refusals**, with the whole text as its
   place, plus a new oracle case. The other way: delete the variant from three crates and keep today's bytes.
2. The SDK has its own copy of validate's types and 318 lines translating one into the other. Re-exporting this
   crate's types changes how 29 of the 31 oracle refusals print (for example `Invalid { span, message }` becomes
   `Refused { error: RefusedQuery { kind: Invalid, .. } }`). **Re-export, and prove each old answer equal in meaning
   (kind, message, span, origin) by the oracle's generator**, rather than keep a second family of error types.

Already settled by the reviews: the language port stays; lint's refused rules are worded by the SDK asking validate;
a written `join` stays a reportable operator name.

## 18. inbound/describe

1. The grammar description (`ryo::query::describe`) stays in `ryoql`, and the SDK keeps building it there.
   **Leave it in `ryoql`**: re-offering it here would define a one-call use case twice.
2. The relation and operator counts are pinned as literals in four places each (this crate, its feature, the SDK, the
   command line), so adding one relation edits four crates. **Pin each count once, where the list is defined**; here
   the tests compare against the catalog's own length, in the documented order.
3. The operator use cases are handed the operators' catalog instead of reaching into the old engine for it.
   **Hand it in (`new(catalog)`)**: this crate builds nothing, and a test can pass a fake.

## 19. edges/sdk

1. Re-export the lower crates' types, or keep SDK copies kept in step by mapping code (about 700 lines today)?
   **Re-export**: one definition each and the mapping goes; the cost is that a change in `lint` is an SDK version change.
2. Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? It puts a `rayon` type in the public API, but lets Tastemaker
   run the linter on its own pool. **Keep it**; dropping it means two pools in one process.
3. What `ryo::languages` keeps. **Three names (`LanguageConnection`, `LanguageName`, `Recognition`)**; `reads` and
   `skipped` become public methods of the language crate's `Languages`, and the benchmark asks a language through it.
4. Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ..) belong to `table`. **Keep them in
   `table`** (its contract passed its measurement); never SDK copies.
5. The plan lets an edge import inbound crates and the factories it wires, yet a user cannot build a `LintRequest`
   without lower names such as `RuleId`. **Widen the rule: an edge may also re-export the types an inbound request or
   report names.**

## 20. edges/cli

1. Should the command line build `query run` itself, or call the SDK as it does today? **Build it here**, as the
   released version did: the rule says the two edges share nothing. The cost: a change to lint's parts is made in
   both edges.
2. Keep all 59 items the shared spec writes, or cut to the 3 the program needs (`run`, `command`, `edge_at`) with a
   new spec version for all three command lines? The review says cut; I said keep. **You decide.** The progress line's
   two named cases (above, in place of "maybe a layer") need that new spec version too.
3. One language list in place of three generated ones. **One list.**
4. The replay suite (61 tests) proves lint through the SDK, not the command line. **Keep it here for this build**,
   move it to the SDK afterwards if you want the "tests live in the owning crate" rule applied.
5. Lint's error type stays open to new variants (for SDK users), so the command line keeps one catch-all "report it"
   arm. **Keep it open**; a test names every variant known today.

## 21. languages

1. Move all nine onto the one contract, dropping `ParseContract`? Go builds its walk twice today; python's two copies
   disagree on "uses the project". **Yes, all nine in the same landing as the language contract.**
2. Take `walk()` off the product surface (python, typescript and rust have it; its only callers are doctests and a bench
   nothing builds) and give every language `fixtures::walk()`? **Yes**: one way to link a language.
3. Bring back what the old-reader removal deleted by mistake: the allocation test and the per-language read bench, in all nine.
   **Yes, re-pointed at the walk as go's already is**, plus python's and typescript's extra bench workloads.
4. Delete the 30 comment-only files during the move (two are wrongly named as the home of measured gains)? **Yes.**

## 22. benchmarks

1. The Tastemaker image replays captured calls through the executor's own driver, not the SDK, and the executor goes
   away. **Replay each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; before the executor is
   deleted, run both paths on build 139 and require byte-equal receipts, any difference shown to you.**
2. The replay receipts hash the executor's answer format, which the new tree does not have. **Rebuild that byte form
   from the SDK's findings; if it cannot match, re-take the receipts once, as one recorded change.**
3. Where the three lint images go once their crate is deleted. **`crates/ryo/benchmarks/lint_images`, its own
   workspace, beside `retention`**, with the build script reading the path from one place.
4. The harness reads three strings from `values`, two naming events nothing sends. **The harness holds the three
   strings itself**, as it already holds its own ten.
5. The harness's two profiling contracts (`ProfileUseCase`, `ProfileToolsPort`) were removed on the perf branch.
   **Restore both**, with `profile_tools` as the one Linux adapter.
6. Three tests fail at build 139 (the harness's `measure_corpus`, the Ruff bench's two `succeeds`). **Fix all three
   before the build; if one's behaviour is gone on purpose, you rule on it by name and the test changes, never
   skipped.**
7. The harness's `EnginePort` (its one door to the SDK). **Carried unchanged** in `tools/benchmark`.

Not a pick: the gate is repaired before the build starts (a landing script that always exits 0, a check by row count
instead of by findings, a pre-switch image found by name, no build-139 comparison in the window script); no crate is
judged against the gate until that lands.

