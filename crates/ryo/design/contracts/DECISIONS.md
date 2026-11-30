# Every decision, and its state

One section per crate, copied from its one-page summary. My pick is in bold. Owner, 29 Nov: "Accept all picks for now is good": every pick is accepted and applied on the sheets, summaries and work orders, marked "Accepted 29 Nov (owner: accept all picks for now)". An item marked "Made 28 Nov (owner: make it now)" was already applied; one marked "Measured at the gate" is a check on the built code, not a choice. Each entry starts with its state in brackets; the State section lists any decision still open. To change a pick, say so by crate and number. PICKS 29 Nov (owner, on PENDING.md's fourteen picks: "sure whatever those look fine"): the last 19 open decisions are accepted and applied, marked "Accepted 29 Nov (owner: "sure whatever those look fine")" (operators 5.10 then "that should be DI'd in", language 12.11 then "more types should make you move faster").

## State

191 decisions: 133 accepted, 5 applied, 32 made, 14 settled, 1 precondition, 6 measured, 0 open.
Open: none.

## 1. domain/table

1. [accepted] Should the interface show how cells are stored (today's `cols`)? **No: logical words only.**
   Accepted 29 Nov (owner: accept all picks for now): no layout in the interface: logical words only (no `cols`, no `cells`); the store is handed in.
2. [accepted] Is `table` its own crate in the domain layer? **Yes**: the kernels live in domain and may not import the store.
   Accepted 29 Nov (owner: accept all picks for now): `table` is its own crate in the domain layer, so the kernels in domain never import the store.
3. [measured] The table contract stood on its spike, which failed twice before variant C ran. Measured at the gate: **the whole listing (variant C plus `pack`/`lend`) at +0.2% instructions or less on fastapi and dagster against build 139, same findings**; a check, not a choice.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4, M6): the listing measured at the gate is variant C plus build 139's moved hand-over and answers (`pack` as `World::carry`, `renumber`, `Answers`) and `column_into`; `lend` is gone, so the combined spike measures only U1 (scope-table-spike-c2.md, Narrowed 29 Nov). The pick above is withdrawn.] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): `column_into` goes again: the keyed antijoin reads its keys by cursor inside the kernel, so the listing measured at the gate has no `column_into`; the narrowed spike (bead .121) prices that read against build 139's copy]
4. [made] Where does a typed cell (`Value`) and its word encoding live? Made 28 Nov (owner: make it now): **on `relations`,
   final, as relations decision 3 picks**: the measurement did not touch typed cells, every listing already names
   `ryo_relations::FileId`/`NodeId`, and this crate keeps `CellWord` and `CellKind` only.
5. [made] The packed form and opening a tree. Made 28 Nov (owner: make it now): **opening a tree is `ryo_tree::FileTree::writer`
   (no table line)**. Measured at the gate: `lend` and the packed reader at +0.2% instructions or less on fastapi and
   dagster against build 139, row 18's peak 1,510.0 MiB and 58,324,039 retained bytes held.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): `Tables::Packed` is build 139's `population::Block`, made by `pack` as `World::carry` makes it (once per file per crossing, in the worker); `lend` leaves the listing (build 139 never re-owns a packed table); `Tables::renumber` is `CarriedBlock::receive`, the coordinator's one re-numbering per block; `Tables::Answers` and `answers` hold the packed answer rows (execute decision 5). The pick above is withdrawn.]
6. [accepted] Removing duplicate rows ("rows as a set") was operators' code over the table's cells. **It is the table's `Tables::distinct`**, confirmed by variant C.
   Accepted 29 Nov (owner: accept all picks for now): "rows as a set" is the table's `Tables::distinct`; operators decide when a step is a set.
7. [made] The crate held two things, tables and the tree. Made 28 Nov (owner: make it now): **split; the tree is
   `domain/tree`**, so a tree change never reopens the measured table contract.

(The interface's name, its file layout and `column_number`'s home are settled by the domain pattern, PM 28 Nov; not yours to decide.)

## 2. domain/tree

1. [made] Is the tree its own crate? Made 28 Nov (owner: make it now): **yes, `domain/tree`, second in the domain order.**
2. [made] Where does the concrete tree live? Made 28 Nov (owner: make it now): **here (`FileTree`, `FileTreeWriter`,
   `KindSet`), not in the store**: one layout, no pool; the language no longer imports the store.
3. [made] Made 28 Nov (owner: make it now): **`TreeRead` and `TreeWrite` stay traits, with `FileTree`/`FileTreeWriter` their one production implementation**: operators and the screen stay generic, their tests hand a small tree, every call static.
4. [made] The tree words relations held. Made 28 Nov (owner: make it now): **eleven of them, `ChildOrdinal` and `NodeColumn` are here;
   `Half` (half a cell word) goes to `table`.**
5. [made] `is_token -> bool`, `kind_codes -> &[u16]`, `KIND_LIMIT: usize`, and two calls with no line. Made 28 Nov (owner:
   make it now): **`form_of -> ElementForm`, `&[KindBits]`, `Count`; `acceptance_of` and `enter_implied_node` added.**
6. [accepted] `ElementSets`, a one-cache-line summary of an element's neighbours, is on the old SDK surface with no user. **Carry it
   here beside `KindSet`, private.**
   Accepted 29 Nov (owner: sure.): carried, private to the tree.

## 3. domain/symbols

1. [made] The types are already renamed (`TextId`, `Dictionary`, `FrozenDictionary`) so they no longer clash with a file's
   own `Symbol`. Rename the crate to `dictionary` too? Made 28 Nov (owner: make it now): **keep `symbols`**: no other
   crate asks.
2. [accepted] How workers share it: copy a snapshot into each worker (the parked many-worker work, which lost its gain to the
   copy), or one frozen dictionary read by all plus a small layer per worker? **Frozen plus a layer per worker**: the
   language already works this way and it is tested.
   Accepted 29 Nov (owner: accept all picks for now): one frozen dictionary read by every worker, plus a small layer per worker; no per-worker snapshot copy.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M12): each worker's dictionary is its own, seeded with the declared words (the empty word, the links, the public words) as build 139's `World::declare_words` and `reader::public_words` do (`check_session/project.rs:291-298`; `check_session.rs:883-893`), its words past that prefix re-interned by the coordinator in path order (`frontier.rs:498-529`); a frozen base with a layer per worker is a later perf iteration. The pick above is withdrawn.]
3. [made] One dictionary for languages and the run, or two? Today each language keeps its own and the executor translates
   every file's words. Made 28 Nov (owner: make it now): **one: a language adds straight into the worker's
   layer.** Measured at the gate: CPU on Python, TypeScript, Rust and Tastemaker no worse than build 139 beyond each cell's noise floor (gate-outcome.md; the Tastemaker check floor only: it measures the old SDK while Tastemaker stays pinned).
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M13): two dictionaries, as today: a language keeps each file's words in its own `FileWords`, and a lent Symbol column is translated into the run's numbers once per column through the word cache (`packet.rs:376-392`; `fact_view.rs`; perf row 39); one dictionary is a later perf iteration. The pick above is withdrawn.]
4. [accepted] The old engine had two calls, "intern" and "mint", that always did the same thing. **Drop `mint`.**
   Accepted 29 Nov (owner: accept all picks for now): `mint` is dropped; `intern` is the one call.
5. [accepted] What findings keep after a worker ends. Today: a lock-guarded store written while workers run. **A small frozen
   dictionary of only the texts the kept findings name**: no lock, and memory does not grow with the workspace.
   Accepted 29 Nov (owner: accept all picks for now): kept findings carry a small frozen dictionary of only the texts they name; no lock-guarded store written while workers run.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M2): kept findings carry build 139's answer words, `answer::Words` behind its lock, filled as each row is typed (`answer.rs:16-22`, `:268-277`, `:326-329`), inside the store's packed answer rows (execute decision 5); a small frozen dictionary is a later perf iteration. The pick above is withdrawn.]
6. [accepted] The private layout of both values. Build 139 has two (the run's `Rc` texts, which cannot cross threads, and the
   language's word set, each text stored twice); the work order takes the parked one-buffer form, with the run's hash and
   its one probe. **Keep the parked form**: same lookups as build 139, fewer allocations, and the gate judges it.
   [new: REVIEW 29 Nov: owner question]
   Accepted 29 Nov (owner: "sure whatever those look fine"): the parked one-buffer form for both values, with the run's hash and its one probe; same lookups as build 139, fewer allocations; the gate judges it.

## 4. domain/relations

1. [made] Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three
   places. **Move those 12 down (to `table`; `KindBits`, `FieldCode`, `PropertyId` to `tree`, Made 28 Nov); keep `Symbol`,
   `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` here.**
2. [accepted] How rows come about (form, extent, size, keys) is catalog knowledge, which a plan needs when rules load.
   **Keep it all here; derive `is_key` from the form, never from `KEYS`** (that would mark 11 shared columns unique).
   Accepted 29 Nov (owner: accept all picks for now): form, extent, size and keys stay in relations; `is_key` is derived from the form, never from `KEYS`.
3. [accepted] One sealed trait plus `all()`, or a second way in for each caller? **Keep the three ways callers use today, written as the contract**; the engine holds `Relation` values resolved once when rules load.
   Accepted 29 Nov (owner: accept all picks for now): the three ways callers use today are kept, written as the contract; the engine holds `Relation` values resolved once at load.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): the engine resolves `Relation` values at each worker's binding (execute's `open`), as build 139's `Run::catalog` caches them per run; resolving once at load is a later perf iteration. The pick above is withdrawn.]
4. [accepted] `capability_relation` and `is_declaring` were deleted at the tip because nothing called them. **Restore both from
   main**, with the round-trip test.
   Accepted 29 Nov (owner: accept all picks for now): `capability_relation` and `is_declaring` are restored from main, with the round-trip test.
5. [made] Sixteen tree words and macros sat in this crate with no home on any sheet. Made 28 Nov (owner: make it now): **the tree words went to `domain/tree`**, the rest to the sheets their callers name.
6. [accepted] A test of a catalog refusal that can no longer happen: **the compiler proves it**.
   Accepted 29 Nov (owner: sure.): the compiler proves it.
7. [accepted] The catalog's description interface lost its only caller with describe. **Keep it**, flagged.
   Accepted 29 Nov (owner: sure.): kept.

## 5. domain/operators

1. [accepted] Is `run` generic over the store, with the store living in the worker's buffers? **Yes**: no table type in the
   contract, no indirect call per input, tables freed on the worker that made them. (DI 28 Nov: generic at the trait,
   `Run<S>`, so no method names the store; the buffers open the store from the injected factory.)
   Accepted 29 Nov (owner: accept all picks for now): `run` is generic over the store (`Run<S>`); the store lives in the worker's `FileBuffers`, opened from the injected factory.
2. [accepted] Are the two calls the whole contract, with shape, gate and screening as reads of the prepared plan? **Yes**, plus
   the catalog and one compare call for plan's kind check, which execute nothing.
   Accepted 29 Nov (owner: accept all picks for now): the two calls are the whole contract; shape, gate and screening are reads of `PreparedProgram`, with `OperatorCatalog` and one compare call beside them.
3. [made] Two "plans" (main's `PlanUseCase::plan` beside the `plan` crate). Made 28 Nov (owner: make it now): **renamed `PrepareUseCase::prepare` and `PreparedProgram`** on every listing.
4. [accepted] The `derived` crate (ordering and views for three operators). **Fold it into those operators**, carrying its three
   promises as tests; the fault gets two typed cases instead of naming another crate.
   Accepted 29 Nov (owner: accept all picks for now): the `derived` crate is folded into closure, cycles, ordered_dfs and ordered_match, its three promises carried as tests; the fault gets two typed cases.
5. [made] Operators no longer import `relations`. Made 28 Nov (owner: make it now): **the tree's `NodeColumn` moved down to `domain/tree`**, so a tree input names its columns with no catalog import.
6. [made] Main's `PlanInputs::roots` and `Candidates`. Made 28 Nov (owner: make it now): **replaced by the tree input**; both are under NO LONGER PUBLIC with that fate.
7. [accepted] `RewritesItem` (main's plan-time rewrites), which the domain design does not place: **`prepare/collections/rewrites/`**,
   the concept that runs them.
   Accepted 29 Nov (owner: accept all picks for now): `RewritesItem` lives at `prepare/collections/rewrites/`.
8. [accepted] The inputs of a rule's step and the step's own output share one store. **The inputs hand over handles and the run makes
   its readers**, so nothing aliases the store.
   Accepted 29 Nov (owner: sure.): handles, readers made by the run.
   [changed: REVIEW 29 Nov: C2: `fill` takes the buffers that hold the store, not the store]
9. [accepted] (REVIEW 29 Nov) The step ledger opens and writes its file from this domain crate. **Hand the lines back and let the SDK edge write them** (`flush -> LedgerLines`, `configure` without a path): no I/O in the domain, the ledger otherwise as build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   Accepted 29 Nov (owner: "sure whatever those look fine"): the step ledger hands its lines back: `Profile::open(&self)` with no path and `Profile::flush(&self) -> LedgerLines`; lint returns each round's lines (`LintRound.ledger`) and the SDK edge writes them to the ledger file; no I/O in the domain; the ledger otherwise as build 139's. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
10. [accepted] (REVIEW 29 Nov) `FileBuffers::store` lends the worker's store to the buffers' owner (execute's scratch, every fill). **Keep the one lend and exempt it in C2**: forwarding each store call through `FileBuffers` would only rename the store.
   Accepted 29 Nov (owner: "sure whatever those look fine"; then "that should be DI'd in"): no exemption: the worker's store enters operators only through the injected `StoreFactory`; `FileBuffers` owns it privately (`store` is pub(crate), reached by `run` inside the crate), and the callers go through the buffers' calls that do the work (`prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`); no public method takes or returns the store, and check-di.py passes with no exemption.

## 6. domain/ryoql

1. [settled] The older lowering. Settled 28 Nov (domain pattern): **deleted**, as design-ryoql-lowering.md applies it; its computed-column stop and start-up items are plan's.
2. [settled] The validate report and the kind check. Settled 28 Nov: **plan's**; `locate` stays here as `Check::locate`.
3. [settled] Parsing as its own step. Settled 28 Nov: **`Parse` is a concept of its own** (modules once per catalog, rules per call).
4. [accepted] `read_root` and "modules already parsed" in the request have no caller today, but they are the room to stop
   re-parsing 410 rule texts at Python start-up (64 ms). **Keep both. And, by your "no optional" rule, not as a field
   that is empty when absent: two calls, `check(query)` and `check_parsed(query, &modules)`.**
   Accepted 29 Nov (owner: accept all picks for now): `read_root` is kept, and modules already parsed are a second call: `Check::check(QueryRequest)` parses the query's modules itself, `Check::check_parsed(QueryRequest, &ParsedModules)` reads only the root and takes the parsed modules; `QueryRequest` loses its `modules` field.
5. [settled] Who owns a request's declared inputs. Settled in the review round: **`HostedRelation` is relations'; `BoundObservationInput` and `ObservationName` are this crate's**.
6. [accepted] **File length.** The work order moves the tip's eight front modules (about 1,860 lines without tests) into one
   `check/service.rs`, the winnow parser and the grammar's operation shapes (1,160 + 353 lines) into `syntax/service.rs`, two
   constants files (376 + 291) into `syntax/constants.rs`, and the whole written vocabulary (about 750 lines) into
   `syntax/types.rs`. Each is over the file-length rule (D4; the tip's 1,160-line parser is already over it, under a lock). The
   pattern has no primitive for a concept's types or service larger than one file except a private sibling concept, which needs an
   interface. **Pick: each tip module becomes a private sibling concept named for it (`binding/`, `checking/`, `expanding/`,
   `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`; the parser's parts likewise), its `interface.rs` one
   `pub(crate)` trait whose methods are the module's `pub(crate)` entry functions, its code moved verbatim into `service.rs`;
   and the vocabulary split by the three tip modules it came from (`program`, `query_syntax`, `query_tokens`) as private
   concepts re-exported flat, so no file is over the rule and no public item changes (only the module path in each api.txt line,
   which listing-diff.py normalises).** Until you answer, the work order
   builds to the files as drafted.
   Accepted 29 Nov (owner: "sure whatever those look fine"): each tip module becomes a crate-private sibling concept named for it (`binding/`, `checking/`, `expanding/`, `linking/`, `remapping/`, `rooting/`, `validation/`, `observation_inputs/`, `operation_shapes/`; the parser's parts `program_text/`, `program_line/`, `conditions/`), its `interface.rs` one `pub(crate)` trait, its code moved verbatim into `service.rs`; the vocabulary split by its three tip modules (`program`, `query_syntax`, `query_tokens`) re-exported flat; no file over the length rule, no public item changed.
7. [accepted] **A2 for a domain interface.** The checklist asks one method per use case; `Parse` has two, `Check` three, as the code does
   it and as you accepted (decision 4 made `check_parsed` a second call). Tastemaker's `use-case-methods` admits several methods
   beside a `fixtures/contract.rs`, and V34 says the rule does not reach a domain crate. **Pick: keep both as they are, each
   with its contract (`parse/fixtures/contract.rs`, `check/fixtures/contract.rs`, now drafted), and read A2 for domain crates
   as use-case-methods reads it.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): `Parse` keeps two methods and `Check` three, each with its contract (`parse/fixtures/contract.rs`, `check/fixtures/contract.rs`); checklist A2 now reads several methods per use case, one trait per concept for a domain crate.

## 7. domain/plan

1. [accepted] Who decides which steps run per file and what crosses? **The plan decides it when rules load, with operators telling
   it a step's output columns without running it.** The biggest memory gain on record (dagster 1,245 → 477 MiB) rests on this.
   Accepted 29 Nov (owner: accept all picks for now): the plan decides at load which steps run per file and what crosses, with operators telling it a step's output columns without running it.
2. [accepted] Who owns the step type? **Operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself** (design-ryoql-lowering.md decision C).
   Accepted 29 Nov (owner: accept all picks for now): operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut` and reads a written call's arguments itself.
3. [accepted] Who builds the `query validate` report? **`plan` answers only steps, headings or the refusal; the validate command
   assembles the report.**
   Accepted 29 Nov (owner: accept all picks for now): plan answers only steps, headings or the refusal; inbound/validate assembles the `query validate` report.
4. [settled] One plan for the whole pack downstream. Settled by review B4: **one pack plan**; no per-rule subset is offered.
   [changed: REVIEW 29 Nov: MOVE (mechanisms.md M9, REVERT; owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"): each pack lowered alone and split per query at load (`lower.rs:175-204`, as `PlannedRule.steps`), merged per worker at execute's `open` through `logical` (`shared.rs:42-63`), as today; one pack plan is a later perf iteration. The settlement above is withdrawn.]
5. [accepted] Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated, plus a new test of the cut; main's
   tests of its deleted optimizer are recorded as not carried.**
   Accepted 29 Nov (owner: accept all picks for now): main's 20 kind-check rows and 8 cut rows restated, plus a new test of the cut; main's optimizer tests recorded as not carried.
6. [made] Where the cut's operator knowledge lives. Made 28 Nov (owner: make it now): **plan matches the typed operator calls it needs** (select, axis, antijoin, the joins); no per-call read is added to operators.
7. [accepted] The computed-column stop (design-ryoql-lowering.md A): **type computed columns and keep checking**; up to 694 mutant
   oracle rows change from accepted to refused.
   Accepted 29 Nov (owner: accept all picks for now): computed columns are typed and checking continues (design A); up to 694 mutant oracle rows change from accepted to refused.
8. [accepted] **Review check A2 for a domain concept.** Example: `Lower` (`src/lower/interface.rs`) has three methods, `lower`,
   `logical` and `judge`, with three callers (programs at load, programs' binding per worker, validate per query).
   REVIEW-CHECKLIST.md A2 reads "each use case is one trait with one method named like it"; PATTERN.md section 2 lets a
   domain concept's one interface hold several methods, and Tastemaker's `use-case-methods` reaches nu-hex use cases only
   (tm-violations.md V36, fixed that way). Why it matters: `lower` and `judge` must run the same typed checks (promise 4,
   one path); three services over one lowering would share every private stage and invite a judge-only path.
   **Recommend: A2 reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its
   callers ask for"; `Lower` keeps its three methods.** The other way: split `Lower` into `Lower`, `Logical` and `Judge`
   concepts, each with a service and environment, and validate's factory bound changes to `Judge`.
   Accepted 29 Nov (owner: "sure whatever those look fine"): checklist A2 now reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps its three methods (`lower`, `logical`, `judge`).

## 8. domain/programs

1. [accepted] Prepare once per lint call, per request, or cache across calls? **Once per call; lint may keep the set for an
   equal next call; no plan cache inside programs.**
   Accepted 29 Nov (owner: accept all picks for now): prepare once per lint call; lint may keep the set for an equal next call; no plan cache inside programs.
2. [accepted] Work out what each rule reads per language at load, or per worker per visit as today (1.637 s against 0.351 s
   on ten workers)? **At load, with the linked languages in the request.**
   Accepted 29 Nov (owner: accept all picks for now): reads are worked out per language at load, with the linked languages in the request.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): reads and bindings are worked out per worker at execute's `open`, as build 139's visit does (`check_session.rs:951-991`); this crate owns the binding code (`bind`, the reader plan merge) and `Programs` holds the request's lowered programs. Binding once at load (row 13's parked prototype: 1.637 against 0.351 s) is a later perf iteration. The pick above is withdrawn.]
3. [accepted] One merged plan for the load, or a plan per rule? **One merged plan** (review B4 settles plan's side the same way).
   Accepted 29 Nov (owner: accept all picks for now): one merged plan for the load.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M9): plans split per query at load (`lower.rs:194-203`) and merged per worker at `open` (`shared.rs:42-54`), as today; one merged plan is a later perf iteration. The pick above is withdrawn.]
4. [accepted] A rule that observes others names them by rule id, without their text, so each is parsed once (64 ms of Python
   start-up today)? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): an observing rule names the rules it observes by rule id, without their text, so each is parsed once.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M11): an observing rule carries its producers' text, parsed again, as today (`lower.rs:101`); naming them by id is a later perf iteration (64 ms of Python start-up). The pick above is withdrawn.]
5. [accepted] Who owns the facts a load needs about a language? **programs owns them as data; the language crate answers them
   once, when linked, with this value**, so a language is never described twice.
   Accepted 29 Nov (owner: accept all picks for now): programs owns a language's load facts as data (`LinkedLanguage`, `Supply`); the language crate answers them once, when linked.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M10): the language's load facts are asked at execute's `open`, once per worker, with the binding (M8), as the visit asks them today; `LinkedLanguage` stays the value that carries the answer. The pick above is withdrawn.]
6. [made] Requests in one call that declare host relations differently? Made 28 Nov (owner: make it now): **merge
   declarations by name; load separately only when one name has two shapes.** Both paths are built.
7. [accepted] One plan across module catalogs, so equal steps from two catalogs are one? **Yes: plan lowers every pack into one.**
   Accepted 29 Nov (owner: accept all picks for now): one plan across module catalogs: plan lowers every pack of the load into one.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M9): lowered per module catalog, as today (`Schedule::prepare_many`); equal steps across catalogs as one node is a later perf iteration. The pick above is withdrawn.]
8. [accepted] Main's execution seam (rule-intent words, rule spellings, `PublicationUseCase`) is gone at the tip; the load and the run
   dictionary do its jobs. **Superseded, not carried.**
   Accepted 29 Nov (owner: sure.): superseded; the seam's words and its tastemaker.toml lines stay behind.
9. [accepted] Four tests whose code has no caller: **restate them** over the load and the fill contract; the builder reports any whose
   behaviour no longer exists.
   Accepted 29 Nov (owner: sure.): restate them.
10. [accepted] `bind` interns into the worker's dictionary, which execute owns: take it as an argument (`&mut impl Intern`), the
    exception operators' `prepare` already has, or have execute intern the words itself? **As an argument, and write the
    exception into PATTERN.md section 7**; the other way splits the binding code over two crates, which M8 rules out.
   Accepted 29 Nov (owner: "sure whatever those look fine"): `bind` takes the worker's dictionary as an argument (`&mut impl Intern`), lent within the one call and never kept; PATTERN.md section 7 says so (pick 1).

## 9. application/screen

1. [accepted] Where does each operator's "can this produce rows" meaning live? **In the operators crate (`Gate` and the step
   summary); the screen keeps only its language-aware part**, so a new operator is screened from its own folder.
   Accepted 29 Nov (owner: accept all picks for now): each operator's "can this produce rows" lives in operators (`Gate`, the step summary); the screen keeps only its language-aware part.
2. [made] May the screen answer a rule itself ("exactly these nodes") rather than only filter? Made 28 Nov (owner: make it now): **yes, keep it**,
   with the missing test that its rows equal the evaluated rows written in the same landing.
3. [accepted] Prepare once per language and share it across workers, rather than once per worker? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): prepare once per language and share it across workers.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M14): prepared per worker at execute's `open`, its clause words bound into the worker's dictionary, as build 139's `Retained` per `ReaderState` (`check_session.rs:843-847`, `:904`; `pairs.rs:427-436`); one shared `Screens` is a later perf iteration. The pick above is withdrawn.]
4. [accepted] One `screen` call per file with fills on demand, rather than two calls with a fill in between? **One call.**
   Accepted 29 Nov (owner: accept all picks for now): one `screen` call per file, fills on demand.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M15): two calls with execute's fill between them, as today: the contents screen (`check_session.rs:1175`), the fill (`:1223`), the checks screen (`:1286`); one call with fills on demand is a later perf iteration. The pick above is withdrawn.]
5. [accepted] "Does this rule apply to this file at all" (rejected syntax): **stays in `execute`**, not here.
   Accepted 29 Nov (owner: accept all picks for now): "does this rule apply to this file at all" stays in `execute`.
6. [accepted] May crates in the same layer import each other when there's no loop (`execute` calls `screen`)? **Yes**, written
   into the plan's import rules.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`), written into the plan's import rules.
7. [accepted] How do the screen's own words reach a worker's dictionary? **`prepare_screens` writes them into the worker's dictionary
   it is lent**, as build 139 does and as programs' binding and operators' preparation now do. The other way, a frozen
   word list that execute builds the dictionary from, no longer fits, because the binding needs the dictionary first.
   It means one owner-approved exception to "no call takes a dictionary", for the per-worker preparations.
   REVIEW 29 Nov: the listing was drafted to the pick.
   Accepted 29 Nov (owner: "sure whatever those look fine"): `prepare_screens` writes the screen's own words into the worker's dictionary it is lent, as build 139 does; the lend is PATTERN.md section 7's "lent within one call, never kept" (pick 1), no further exception.

## 10. application/execute

1. [accepted] Should `execute` ask the language for the file itself, or be handed a file the language already opened?
   **It asks**: that keeps "one file" in one crate.
   Accepted 29 Nov (owner: accept all picks for now): `execute` asks the language for the file itself; "one file" stays in one crate.
2. [accepted] No binding when a worker opens: **the prepared rules are frozen and only read**; binding and the reader plan are programs' load, once (perf row 13).
   Accepted 29 Nov (owner: accept all picks for now): no binding when a worker opens: the prepared rules are frozen and only read; binding and the reader plan are programs' load, once.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): `open` binds the worker's programs and merges its reader plan, once per worker, as build 139's visit set-up does (`check_session.rs:951-991`); programs owns the binding code and execute calls it at `open`. The frozen set every worker reads (perf row 13, a parked prototype, never measured on build 139) is a later perf iteration. The pick above is withdrawn.]
3. [accepted] Who gives a file its share of the cross-file data? **`project`, through `ProjectTables` above**, so one crate
   builds that data once.
   Accepted 29 Nov (owner: accept all picks for now): `project` gives each file its share of the cross-file data, through `ProjectTables`.
4. [accepted] The screen and the steps both fill a file's facts. **Two ports, one cache behind them**, with a test that a relation is filled at most once per file.
   Accepted 29 Nov (owner: accept all picks for now): two ports, one cache behind them, with a test that a relation is filled at most once per file.
5. [made] Findings stay as tables in the worker's memory pool rather than a separate packed format. Made 28 Nov (owner: make it now): **yes.** Measured at
   the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes retained).
   [changed: MOVE 29 Nov (owner, 29 Nov: "i thought the entire point of this was to take what we already learned and just put it into a sensible architecture that would allow us to continue iteating on perf"; mechanisms.md M1): packed answer rows as today, owned by store: one `Row { layout, words, place }` per kept row, the layout shared per emit and the words in the answer dictionary behind its lock (`answer.rs:16-30`, `:100-105`, `:293-340`; `report.rs:5-9`), held in the store's `AnswerRows` (`Tables::Answers`, made once per rule per file by `Tables::answers` from the located table); `RuleAnswer::Rows { rows: S::Answers }`. Row 18 (retained answer rows 329 -> 58 MB) is these rows. Answers as store tables is a later perf iteration. The pick above is withdrawn.]
6. [accepted] May crates in the same layer import each other when there's no loop (`execute` calls `screen`; `project` reads
   `execute`'s output)? **Yes**, written into the plan's import rules.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`; `project` reads `execute`'s output), written into the plan's import rules.
7. [accepted] Main's per-step counting interface (`ObserverPort`; nothing reads it on the perf branch): **drop the per-step
   part, keep per-file counts** in `ScanCounters`.
   Accepted 29 Nov (owner: accept all picks for now): main's per-step observer is dropped; per-file counts are kept in `ScanCounters`.
8. [accepted] Running a rule and filling facts both need the worker's memory pool. **One pool, lent back and forth**: two pools
   would split the memory budget.
   Accepted 29 Nov (owner: accept all picks for now): one memory pool per worker, lent back and forth between running a rule and filling facts.
9. [settled] The scan use case holds the screen and the run as type parameters, against Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3: collaborators injected at `new` as generic parameters; this one, holding screen's service, takes one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.
10. [accepted] Build 133 warned when a rule's work in a file passed an allowance; the code is gone. **Not brought back**; a later feature.
   Accepted 29 Nov (owner: sure.): not brought back.
11. [accepted] Three build 133 contracts had no fate: **the per-file scan is this crate's `scan`, the text ids are the run dictionary's,
   and the plan codec is dropped.**
   Accepted 29 Nov (owner: sure.): as recommended.
12. [accepted] Build 133 had scan and load scenarios the restored files left out. **Restate the 17 whose behaviour exists**; the
   allowance, statistics and pack scenarios stay at build 133.
   Accepted 29 Nov (owner: sure.): 17 restated, 7 left at build 133.
13. [accepted] Host rows carry text; lint must number it in the worker's dictionary as it builds the host tables. **Lend the dictionary
   mutably beside the store**, as build 139 does.
   Accepted 29 Nov (owner: sure.): the dictionary is lent mutably.
   [changed: REVIEW 29 Nov: C2: still lent mutably, now by `open` to lint's `HostTables::fill`, beside a store writer; `ScratchParts` (which handed out the store) goes]
14. [accepted] A port execute calls (`HostTables`, `ProjectTables`) is lent the worker's dictionary and a store writer, as the
   language's fill is; the pattern's rule says no method takes a dictionary as an argument. **Lend them, as build 139 writes
   into the worker's run, and say so in the pattern.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): execute lends `HostTables::fill` and `ProjectTables::file_tables` the worker's dictionary and the store writers for one call, as build 139 writes into the worker's run; PATTERN.md section 7: lent within one call, never kept (pick 1).

## 11. application/project

1. [accepted] The language contract already has a `ProjectUseCase` (a language reading its manifests). **Rename this crate
   `cross_file`**; its trait is already `CrossFileUseCase`.
   Accepted 29 Nov (owner: accept all picks for now): the crate is renamed `cross_file`: package `idiomatic-sh-ryo-cross_file`, library `ryo_cross_file`; its trait is already `CrossFileUseCase`.
2. [accepted] How a carried table crosses workers. **A finished table frozen read-only, which any worker reads with no copy**; no spill adapter is built (store decision 3).
   Accepted 29 Nov (owner: accept all picks for now): a carried table crosses workers as a finished table frozen read-only, read by any worker with no copy; no spill adapter is built.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): a carried table leaves the worker as build 139 carries it: `Tables::pack` is `World::carry` (`frontier.rs:304-405`), once per file per crossing at `CrossFileSink::rows`, into `S::Packed`, the tip's `population::Block`; the coordinator re-numbers each worker's blocks once (`Tables::renumber`, the tip's `CarriedBlock::receive`; `World::receive`, `frontier.rs:498-555`), and cross-file kernels read the joined blocks in place (`Population`); no `lend`. A frozen read-only table any worker reads is a later perf iteration. The pick above is withdrawn.]
3. [measured] Carried rows are never kept between runs; on an unchanged rerun the last cross-file answers are replayed and this
   phase is not entered. **Yes, as reworded.** Measured at the gate (decision 6).
4. [accepted] The disk lookups for the project (today's `Environment`, `Authority`) **move to the corpus crate**, offered as the
   language's `FileProject`; this crate and execute see only that.
   Accepted 29 Nov (owner: accept all picks for now): the project's disk lookups (`Environment`, `Authority`) move to the corpus crate, offered as the language's `FileProject`.
5. [accepted] Main's per-rule memory budget guard has no caller at the tip. **Restore it** as `CrossFileRun.budget`; a refused rule
   answers "over budget".
   Accepted 29 Nov (owner: accept all picks for now): main's per-rule memory budget guard is restored as `CrossFileRun.budget`; a refused rule answers "over budget".
6. [measured] The warm and one-edit runs. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars), this sheet and the cache's together.
7. [accepted] `project` imports `execute`, a crate in the same layer. **Allow same-layer imports when there is no loop**, written
   into the plan.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`project` imports `execute`), written into the plan.
8. [accepted] Who works out a cross-file finding's line and column? **`run` does**, from the bytes each file was read with, using
   locate code shared with execute.
   Accepted 29 Nov (owner: accept all picks for now): `run` works out a cross-file finding's line and column from the bytes each file was read with, using the locate code shared with execute.
9. [made] The tip's reuse of one rule's intermediate result in another (no measured gain of its own): Made 28 Nov (owner:
   make it now): **not carried**; no listing has a line for it.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M17): `Reuse` is carried: a node result seeded from the reuse memo (`session.rs:205-221`) through operators' `FileBuffers::seed`; dropping it is a later perf iteration. The pick above is withdrawn.]
10. [accepted] Files a cross-file rule could not read were reported once per call. **Per request**, so each report says its own.
   Accepted 29 Nov (owner: sure.): per request.
11. [accepted] Where the project's own facts are kept between files. Today they sit in a plain list per file, outside the memory pool
   for tables, which the "hot data stays in the store" rule refuses. **Keep them in the pool**, packed once per file, so
   each file's share is read from there (this changes four public lines here and the callers in lint, the SDK and the
   command line). The other way: keep today's plain list and exempt this one folder from the rule.
   Accepted 29 Nov (owner: "sure whatever those look fine"): A: the store holds them: `ProjectPopulationUseCaseImpl<P, F>::new(language, profile, stores)` opens a store for the read, the language fills it through `RowWriter`, each relation is packed once per file (`Tables::pack`), and `ProjectPopulation<'a, S::Packed>` holds the blocks; `file_tables` writes each file's share into the lent writers by reading the block in place (build 139's `slice`), so execute's `ProjectTables` signature is unchanged; lint holds `Arc<dyn ProjectPopulationUseCase<S>>` directly and lends the population to the cross-file run as `&dyn ProjectTables`.

## 12. outbound/language

1. [made] One per-file contract, one linked language (go today builds its walk twice)? **Yes**. Made 28 Nov (owner: make it
   now): **"named" relations are kept** (a designed contract is not removed for having no user today).
2. [made] Whose type is the tree? Made 28 Nov (owner: make it now): **`domain/tree`'s `FileTree`, named here and handed in**;
   generics through nine languages cost too much, and the language no longer imports the store.
3. [made] Keys stated once, read from the catalog? **Yes**. Made 28 Nov (owner: make it now): **key bodies are not required**
   (go, rust and typescript have none; no engine code asks a key).
4. [accepted] One "what is wanted" type: **operators' `Demand` and render types, named here, not redefined**.
   Accepted 29 Nov (owner: accept all picks for now): one "what is wanted" type: operators' `Demand` and render types, named here, not redefined.
5. [accepted] Accept one `dyn` call per file and one per relation fill (nine languages in one run-time list)? **Yes**.
   Accepted 29 Nov (owner: accept all picks for now): one `dyn` call per file and one per relation fill is accepted (nine languages in one run-time list).
6. [made] Project rows still cross one `dyn` call each. Made 28 Nov (owner: make it now): **keep `dyn RowWriter`**. Measured
   at the gate: the warm and one-edit cells no worse in CPU than build 139 beyond their noise floor (gate-outcome.md).
7. [made] May the language import the store (same layer, no loop)? Made 28 Nov (owner: make it now): **no longer asked**:
   the tree is a domain crate, so the language imports no outbound crate.
8. [accepted] The nine languages import this crate alone, through 78 re-exports? **Yes**.
   Accepted 29 Nov (owner: accept all picks for now): the nine languages import this crate alone, through its re-exports.
9. [accepted] `walk_file`, `buffers`, `project_structure` serve only the kit and tests. **Replace with `open` then `visit`.**
   Accepted 29 Nov (owner: accept all picks for now): `walk_file`, `buffers` and `project_structure` are replaced by `open` then `visit`.
10. [accepted] The language reads the project from a value the engine could not build. **Give it the tip's fields** in the language's
   own words.
   Accepted 29 Nov (owner: sure.): the tip's fields.
11. [accepted] The test kit (`ryo_language::contract`, test-only) is about 60 items the nine languages write, full of plain numbers, text and
   `Option` (`node(3)`, `name("x")`, `Fixtures { shape: Option<Shape>, .. }`). Listing them as they are breaks the no-plain-types
   check, which has no test-only exception, while Tastemaker's rules exempt test fixtures. **List them as the tip has them and give
   the check the fixtures exception Tastemaker has** (or rename about 25 kit types across the nine).
   Accepted 29 Nov (owner: "sure whatever those look fine"; then "more types should make you move faster"): every kit type named, no test-only exception: the kit (`ryo_language::contract`) is listed in api.txt behind `fixtures`, one line per item as the tip has it otherwise, with each primitive and `Option` given a named type (`NodePlace`, `ExpectedName`, `ExpectedReason`, `ExpectedPath`, `ExpectedSpan`, `ExpectedFlag`, `WalkSource`, `FixtureShape`, `FixtureOracle`, `CollectedWord`, ..; the tip's `Cell`, `Count`, `Shape`, `Point`, `Text` renamed `Expected*` where another listing defines the name); the nine languages' call sites follow languages sheet 5v; check-plain.py is unchanged.
   Changed 30 Nov (owner, on the kit's `Collect` holding cells copied out of a table as `CollectedWord(u64)`, which `no-cell-copies` cannot see: "no exceptcion") [changed: KIT-CELLS 30 Nov: owner "no exceptcion"]: the kit holds no cells. `contract::Collect` writes what a language fills through ryo_table's fixture `CountingStore` (`TableWrite::row`, as the relations item tests do) and reads it back through `Collect::read` -> `CollectedReader` (`TableRead`, `ColumnRead`); `CollectedWord`, `CollectedRow`, `Collect::rows`, `Collect::count` and the `relations`/`words` lists go (api.txt NO LONGER PUBLIC); the language crate's `fixtures` feature forwards `idiomatic-sh-ryo-table/fixtures`; `TableRead`, `ColumnRead`, `RowNumber`, `ColumnNumber` are re-exported for the nine. The acceptance above stands for every other kit type.

## 13. outbound/store

1. [made] Is a file's tree the store's? Made 28 Nov (owner: make it now): **no: `domain/tree` holds it**; the store loses its tree section and no longer imports relations.
2. [accepted] Who measures process memory (`MemoryPort`)? **`lint`, not the store**: the store owns one thing, tables.
   Accepted 29 Nov (owner: accept all picks for now): `lint` measures process memory (`MemoryPort`), not the store.
3. [made] Where the pools live. Made 28 Nov (owner: make it now): **thread-local inside the store, as today's measured code.**
   No disk-spill store is built; the contract test takes the adapter as a parameter, as main's did.
4. [made] The `table` crate lacked two lines the store needed: open and close a tree, and a per-worker maker. Made 28 Nov
   (owner: make it now): **the tree is `domain/tree`'s, opened by `FileTree::writer` (no port line); the per-worker
   maker is the opener closure lint and project already take (`Fn(WorkerCount) -> S`), no trait.** The store holds no
   tree. DI 28 Nov (bead .114; owner: dependency injection "makes testing so much easier"): the maker part is superseded:
   **the maker is the table's `StoreFactory`, which `Stores` implements, injected at `new`** (PATTERN.md rule 3).
5. [made] A language's file words are translated on every read today. Made 28 Nov (owner: make it now): **the `symbols`
   sheet's fix (the language writes the run's words)**, so the store drops the translation and never imports `symbols`.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M13): the store keeps build 139's translation: a lent Symbol column is translated into the run's numbers once per column through the word cache (`fact_view.rs`; `packet.rs:376-392`; perf row 39), and the language keeps its `FileWords`. The pick above is withdrawn.]
6. [settled] The store imported `scheduler`'s `WorkerCount`, one outbound crate importing another. Settled 28 Nov (DI, bead
   .114): **no longer asked**: `worker` takes the table's `WorkerShare`, and the store imports `table` only.
7. [measured] Every table line rests on the speed measurement. Measured at the gate: **instructions in this crate no more than
   +0.2% on fastapi and dagster against build 139** (variant C ran: -0.068% / -0.294%, marked invalid by its noise
   bound), with `pack`/`renumber` inside the same image (RECONCILE 29 Nov, table's REVIEW 29 Nov item 1: `lend` is gone, M4).
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M3, M4): with `pack` (build 139's `World::carry`), `renumber`, `answers` and `column_into` inside the same image; no `lend`. The pick above is withdrawn.] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no `column_into` in the image; the keyed antijoin's keys are read by cursor]
8. [accepted] **How a file's word map reaches the store's translation.** Decision 5's MOVE line keeps build 139's translation in the
   store: a lent Symbol column is read through the word cache, once per column (`fact_view.rs:25`, `Column::Words(&[CellWord],
   &[u32], &FxHashMap<u32,u32>, u32)`: the cells, the base words' run ids, the file's own words' run ids, the base count; perf
   row 39, django 16.29 -> 13.93 CPU-s). No listing line hands those maps to the store: `TableFill` has only `take` and
   `column`, and `Tables::write` takes a shape and a room. The symbols listing says the column's caller translates; the
   language and this sheet say the store does. **My pick: the store translates, as `fact_view` does today**, and execute
   hands it the file's map once per file through one table-listing call, e.g. `Tables::write_filled(&mut self, &Self::Prepared,
   RowCount, &ryo_table::WordMap) -> Self::Writer`, `WordMap` an opaque table value made by execute from the file's `Dictionary`
   and the worker's (as `packet.rs:104-120` makes it). Why: the cache and its one-pass translation stay where build 139 reads
   lent columns, behind the cursor; nothing is copied out. Needs table, execute and symbols (review.md).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the store translates, as `fact_view` does today: execute builds the file's `ryo_table::WordMap` from the file's `Dictionary` and the worker's (`Dictionary::base`, `FrozenDictionary::same`, as packet.rs:104-120) and hands it once per file through the table listing's one call `Tables::write_filled(&mut self, &Self::Prepared, RowCount, &WordMap) -> Self::Writer` (through `FileBuffers::write_filled`); answers' Symbol cells are then the run's words, decoded through `ScanScratch::symbols`.

## 14. outbound/cache

1. [accepted] The perf branch's whole-session store (the 290 MB one): keep it behind a bench switch, or drop it? **Drop it**:
   one store, 2,949 lines gone. Its 32 ms Django warm run is recovered by decision 3.
   Accepted 29 Nov (owner: accept all picks for now): the whole-session store is dropped: one store.
2. [accepted] Who makes the build identity that stops one build replaying another's findings? **The edge, once, from the
   binary's build id** (hash the binary only if a host strips the id), handed to `file`.
   Accepted 29 Nov (owner: accept all picks for now): the edge makes the build identity once, from the binary's build id (a hash of the binary only if a host strips the id), handed to `file`.
3. [accepted] On an unchanged rerun, also replay the rules that read across files (the small store reruns them every time: 87 ms
   against 32 ms on Django)? **Yes**, with a test that editing any one file reruns them all.
   Accepted 29 Nov (owner: accept all picks for now): an unchanged rerun also replays the cross-file rules, with a test that editing any one file reruns them all.
4. [accepted] Records are plain bytes the cache frames, and `lint` decides what they say. **Bytes**, with the test that the store
   holds findings and nothing else.
   Accepted 29 Nov (owner: accept all picks for now): records are plain bytes the cache frames; `lint` decides what they say; a test that the store holds findings and nothing else.
5. [made] Confirm no file's cross-file contribution is kept (keeping them breaks the 2.48 MB size bar; not keeping them leaves
   one edit on Django at 475 ms against 177 ms). Made 28 Nov (owner: make it now): **confirm.** Measured at the
   gate: one edit on Django no worse than build 139's own 2,469 ms CPU beyond its noise floor (gate-outcome.md; measured 28 Nov, stub-compile.md; the stage-3 bar is 177 ms; K measured 475 ms).
6. [measured] The warm and one-edit runs on the small store plus decision 3. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars).
7. [accepted] Ten tests of the store this sheet drops. **They go with it.**
   Accepted 29 Nov (owner: sure.): they go with it.
   REVIEW 29 Nov: an eleventh joins them, the old store's stamp test (both of a file's times before the run started): it was
   pointed at a stamp rule no work order carries, since the small store hashes every file and keeps no stamp.
8. [accepted] Where are the cache's three calls (keeps, read, keep) declared? Today the cache offers them as a use case and `lint`
   declares the same three again with an adapter in between; inside the cache that makes its stores implement an
   inbound trait, which the hex layering forbids, and the use case has no body, test or scenario of its own. Options: the
   cache declares one port and `lint` uses it directly (as the scheduler does); or keep the use case and add a third
   copy of the trait to satisfy the layers; or a rule exception. **The cache declares the port, `lint` uses it** (one
   trait in place of two, no forwarding adapter; changes lint, the SDK, the command line and the probe; corpus has the
   same shape).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the cache declares one port, `ryo_cache::outbound::cache::interface::CachePort` (keeps, read, keep), under PORTS; lint holds it as `Arc<dyn CachePort>` directly, as it holds the scheduler's; lint's `CachePort` and its forwarding adapter go, and the edges compose cache's factories straight into `LintPorts.cache`.
9. [accepted] The key maker and the record writer and reader are public because `lint` needs them to make keys and write
   records, but no use-case call names them, and the checklist (A2) allows only what the calls reach. **Count the one
   builder and reader of a reachable type as reachable, and keep them public** (otherwise `lint` hashes and frames on
   its own: the frame defined twice).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the key maker and the record writer and reader stay public: checklist A2 counts the one builder and reader of a reachable type as reachable, so `lint` neither hashes nor frames on its own.

## 15. outbound/corpus

1. [accepted] `corpus` uses `language`'s file-path words; both are outbound crates. Allow one outbound crate to import another when
   there is no loop? **Yes, write it into the plan**; otherwise the words move down to `relations`.
   Accepted 29 Nov (owner: accept all picks for now): `corpus` imports `language`: one outbound crate may import another when there is no loop, written into the plan.
2. [accepted] Keep one path-glob implementation, the SDK's fast one, with `select` added? **Yes**, with the scan-equality tests first.
   Accepted 29 Nov (owner: accept all picks for now): one path-glob implementation, the SDK's fast one, with `select` added, the scan-equality tests first.
3. [accepted] Should every read also compute a content hash? **No**: the corpus gives identity and bytes; the cache hashes only what
   it keeps (hashing every read measured at +600 M instructions).
   Accepted 29 Nov (owner: accept all picks for now): a read computes no content hash: the corpus gives identity and bytes, the cache hashes only what it keeps.
4. [accepted] Bring back the memory adapter, the corpus fake and the globs fake, deleted for having no caller? **Restore all three**:
   requests that give files as text then go through the port.
   Accepted 29 Nov (owner: accept all picks for now): the memory adapter, the corpus fake and the globs fake are restored.
5. [accepted] Check a read is stable with one `fstat` rather than one before and one after? **One**: two adds a syscall per file.
   Accepted 29 Nov (owner: accept all picks for now): one `fstat` per read.
6. [accepted] One corpus value per root per call, with the listing passed to `inventory`, rather than one per request? **One per
   root per call**: requests over one root share reads and disk lookups, as today.
   Accepted 29 Nov (owner: accept all picks for now): one corpus value per root per call, the listing passed to `inventory`.
7. [accepted] One use case with five calls, or five use cases of one call each? The review checklist says one call per use case;
   Tastemaker allows several when the use case's contract cases sit beside it, as they now do. The five calls share one
   memo and one value per root per call, as build 139's one `Environment` does. **My pick: keep one use case with its
   contract beside it**; five would need four more traits and a way to share the value that no caller asks for.
   Accepted 29 Nov (owner: "sure whatever those look fine"): one use case `CorpusUseCase` keeps its five calls, with its contract beside it; checklist A2 now allows several methods per use case. [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the one use case is now the one port `ryo_corpus::outbound::corpus::interface::CorpusPort`, its five calls and its contract beside it unchanged; lint holds it directly]

## 16. outbound/scheduler

1. [settled] `on_owner` (the SDK's per-round owner thread). Settled by review B5: **dropped**; nothing calls it once lint keeps no live session.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M19): `on_owner` stays: lint reaches its thread-local session on the pool's owner thread, as build 139 does (inbound/lint decision 4). The pick above is withdrawn.]
2. [accepted] The same 20-line "run these jobs, collect answers in order" helper is written three times today. Should it live
   here, public, as `spread`? **Yes**: one definition, and any change to how jobs are handed out lands in this crate.
   Accepted 29 Nov (owner: accept all picks for now): the "run these jobs, collect answers in order" helper lives here, public, as `spread`.
   [changed: REVIEW 29 Nov: A2, C1: the pick stands; `spread` is the method of the use case `SpreadUseCase`, the scheduler and the worker count given once at `new`]
3. [accepted] Pool sizing (`workers_to_start`) sits in `values`, which is being dissolved, with three types for one worker
   count. **Move it here and fold the three into `WorkerCount`.**
   Accepted 29 Nov (owner: accept all picks for now): `workers_to_start` moves here, and the three worker-count types fold into `WorkerCount`.
   [changed: REVIEW 29 Nov: A2, A6: the pick stands; `workers_to_start` is the method of the use case `WorkersToStartUseCase`, the machine's count given at `new`]
4. [accepted] Keep jobs as boxed closures, or make `run` generic for zero indirect calls? A generic `run` stops the SDK holding
   one scheduler without a type parameter. **Keep the boxed closures**; the cost measured within noise.
   Accepted 29 Nov (owner: accept all picks for now): jobs stay boxed closures.
5. [accepted] Two other "run these jobs" contracts exist: the benchmark crate's (a thread per task, so waiting tasks can't
   deadlock) and the Rust language's private one (a language may only import `language`). **Leave both where they
   are**; they are different contracts, carried by the benchmarks and languages sheets.
   Accepted 29 Nov (owner: accept all picks for now): the benchmark crate's and the Rust language's "run these jobs" contracts stay where they are.
6. [accepted] The store imports `WorkerCount` from here: one outbound crate importing another, which the plan's import rules
   don't list. **Allow same-layer imports when there is no loop** (the scheduler imports nothing, so none can
   form); otherwise `WorkerCount` moves to a shared domain crate.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (the store imports `WorkerCount` from here), written into the plan.
7. [accepted] The SDK must hold a scheduler in a struct field, but the factories return an unnameable `impl SchedulerPort`.
   **Hold it as `Arc<dyn SchedulerPort>`** (one indirect call per set) rather than making the rayon adapter's type public;
   TM 28 Nov: the blanket `Arc<P>` impl goes (`no-sync-in-public-api`), a holder passes `&*pool` (`spread` takes `?Sized`).
   Accepted 29 Nov (owner: accept all picks for now): the SDK holds the scheduler as `Arc<dyn SchedulerPort>`; no blanket `Arc<P>` impl, a holder passes `&*pool`.
   [changed: REVIEW 29 Nov: C1: `SpreadUseCaseImpl::new` takes the `Arc<dyn SchedulerPort>`, so nobody passes `&*pool` per call]

## 17. inbound/lint

1. [accepted] Many request words (rule id, path, parameter name, language name) are defined twice today, once in the SDK and once
   in the crate that owns the idea. **One definition each, in its owner; lint keeps only lint's own words.**
   Accepted 29 Nov (owner: accept all picks for now): one definition per request word, in its owner; lint keeps only lint's own words.
2. [accepted] `query run` needs the same run as lint but prints a table. **A second call, `rows`, that returns the finished
   table**, with the memory budget passed to that call only; the SDK's `Linter` still shows only `new` and `lint`.
   [changed: REVIEW 29 Nov: A2, C1, C3: the second call is its own use case, `RowsUseCase`, and the budget's port is given
   when the rows use case is built (the edges build one per `query run`); only it holds the port, so the pick stands]
   Accepted 29 Nov (owner: accept all picks for now): a second call, `rows`, returns the finished table, with the memory budget passed to that call only.
3. [made] Today an identical later call is answered from a short list of past answers: a second cache, whose hashing cost
   about 600 million instructions to reuse 205 of 46,831 calls. Made 28 Nov (owner: make it now): **drop it.** Measured
   at the gate: the Tastemaker check at one and ten workers no slower than build 139 beyond its noise floor (gate-outcome.md; floor only: Tastemaker stays pinned, so it measures the old SDK).
4. [accepted] What one call keeps for the next. **Kept answers live in the cache; lint privately keeps the last prepared rules
   and glob matchers behind a short lock.** No thread-local session, and nothing of it public.
   Accepted 29 Nov (owner: accept all picks for now): kept answers live in the cache; lint privately keeps the last prepared rules and glob matchers behind a short lock; no thread-local session.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M19): lint keeps its last `Programs`, `Screens` and glob matchers in a thread-local session reached on the pool's owner thread, as build 139's `SESSIONS` (`session/entry.rs:3-5`); what the session holds is smaller (decision 3 and the cache's decision 1); a lock with no owner thread is a later perf iteration. The pick above is withdrawn.]
5. [accepted] Contracts lint no longer calls: `OpenUseCase` folds into lint, the row writer goes to the command line, the
   line/column helper to `execute`. **As listed; `OpenUseCase` needs your yes**, since a designed use case is folded.
   Accepted 29 Nov (owner: accept all picks for now): as listed: `OpenUseCase` folds into lint, the row writer goes to the command line, the line/column helper to `execute`.
6. [measured] Warm reruns: build 139 answers a Django rerun in 68.8 ms CPU (measured 28 Nov, one worker; the stage-3 bar is 32 ms); the drafted cache measured 87 ms. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars),
   with the cache replaying cross-file answers; if either is slower, the sheets change, not the bar.
7. [settled] The lint use case keeps its scan, receive and cross-file use cases generic against Tastemaker's `use-case-ports`; every other collaborator is an `Arc<dyn ..Port>`. Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3, form B: one environment `LintUseCaseImpl<E: LintEnv>`; the store opener `St` goes, since the factory is injected into scan and cross-file). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112); perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it.
8. [accepted] Main's report also carried per-call work counts, rows per feature, cross-file hand-overs and project dependencies; nothing
   fills them at the tip. **Drop all four.**
   Accepted 29 Nov (owner: sure.): drop all four; the code behind them stays behind.
9. [accepted] The report names `rows`, `columns` (query run's table, a finding's columns, a host's rows) and `Slot` (a value or
   nothing) read like the layout words the review checklist bans (B5). They are the SDK's names for what users see, not
   how memory is laid out. **Keep the names; the layout rule is about storage.**
   Accepted 29 Nov (owner: "sure whatever those look fine"): the report keeps `rows`, `columns` and `Slot`: they are lint's report words for what users see, not a memory layout; checklist B5 is about storage.

## 18. inbound/validate

1. [settled] Validate keeps the language port for its one call. Settled by the review: **keep it** (main's shape).
2. [accepted] `Uncompilable` is in the type and handled by the SDK and the command line, but nothing builds it today (a plan
   refusal comes out as `Refused` at byte 0). **Build it again from the plan's refusals**, with the whole text as its
   place, plus a new oracle case. The other way: delete the variant from three crates and keep today's bytes.
   Accepted 29 Nov (owner: accept all picks for now): `Uncompilable` is built again from the plan's refusals, with the whole text as its place, plus a new oracle case.
3. [settled] A refused rule's wording during lint. Settled: **the SDK edge asks validate**; lint does not import validate.
4. [settled] The report's operator words (`join`). Settled by the review: **operators keeps `Join` as a written name with no kernel**, so the report keeps its bytes.
5. [accepted] The SDK has its own copy of validate's types and 318 lines translating one into the other. Re-exporting this
   crate's types changes how 29 of the 31 oracle refusals print (for example `Invalid { span, message }` becomes
   `Refused { error: RefusedQuery { kind: Invalid, .. } }`). **Re-export, and prove each old answer equal in meaning
   (kind, message, span, origin) by the oracle's generator**, rather than keep a second family of error types.
   Accepted 29 Nov (owner: accept all picks for now): the SDK re-exports this crate's types; each old answer is proved equal in meaning (kind, message, span, origin) by the oracle's generator.
6. [accepted] Byte identity of `ryo::query::validate` once the SDK re-exports this crate's types. **Semantic identity row for row, checked by the generator** (message, span and origin equal).
   Accepted 29 Nov (owner: accept all picks for now): semantic identity row for row, checked by the generator (message, span and origin equal).

## 19. inbound/describe

Dropped 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): the crate and the describe capability are gone, and its decisions with them; its number stays unused so no later number moves (the record is the folder, each file headed DROPPED).

## 20. edges/sdk

1. [accepted] Re-export the lower crates' types, or keep SDK copies kept in step by mapping code (about 700 lines today)?
   **Re-export**: one definition each and the mapping goes; the cost is that a change in `lint` is an SDK version change.
   Accepted 29 Nov (owner: accept all picks for now): the SDK re-exports the lower crates' types; the mapping code goes.
2. [accepted] Keep `From<Arc<rayon::ThreadPool>> for WorkerPool`? It puts a `rayon` type in the public API, but lets Tastemaker
   run the linter on its own pool. TM 28 Nov (Tastemaker's `no-sync-in-public-api`, `client-at-adapter`): **drop it and add
   `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`**: Tastemaker builds `rayon_over(pool)` in its own composition, so still one
   pool in one process, and no `rayon` type in the SDK.
   Accepted 29 Nov (owner: accept all picks for now): `From<Arc<rayon::ThreadPool>> for WorkerPool` is dropped; `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` is added.
3. [settled] The corpus is per request. Settled by review B7: **lint takes a corpus factory**, called per request.
4. [accepted] What `ryo::languages` keeps. **Three names (`LanguageConnection`, `LanguageName`, `Recognition`)**; `reads` and
   `skipped` become public methods of the language crate's `Languages`, and the benchmark asks a language through it.
   Accepted 29 Nov (owner: accept all picks for now): `ryo::languages` keeps three names (`LanguageConnection`, `LanguageName`, `Recognition`); `reads` and `skipped` become methods of the language crate's `Languages`.
   [changed: REVIEW 29 Nov: J3: the listing carries five: the three plus `SourcePath` and `PrimaryFileRole`, which the benchmarks write (SYS 28 Nov); see 8]
5. [accepted] One home for query text and the checked names. **ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.**
   Accepted 29 Nov (owner: accept all picks for now): ryoql defines `RyoQlQuery` and the catalog types; plan's `RuleId` and corpus' `Glob` get private fields with checked construction.
6. [accepted] Eight public names (`ColumnName`, `CellKind`, `RowCount`, `ByteSpan`, ..) belong to `table`. **Keep them in
   `table`** (its contract passed its measurement); never SDK copies.
   Accepted 29 Nov (owner: accept all picks for now): the eight table names stay in `table`; never SDK copies.
7. [accepted] The plan lets an edge import inbound crates and the factories it wires, yet a user cannot build a `LintRequest`
   without lower names such as `RuleId`. **Widen the rule: an edge may also re-export the types an inbound request or
   report names.**
   Accepted 29 Nov (owner: accept all picks for now): the rule is widened: an edge may also re-export the types an inbound request or report names.
8. [accepted] (REVIEW 29 Nov) Do the five `ryo::languages` names stay a resource of their own, or join `ryo::linter` beside
   `Languages`? A file of only re-exports is what Tastemaker's `hollow-artifacts` refuses, so the build's `tm check`
   cannot pass as drafted. **Fold them into `ryo::linter`**: one file fewer; every caller already rewrites these paths.
   Cost: today's `ryo::languages::*` paths change.
   Accepted 29 Nov (owner: "sure whatever those look fine"): fold them into `ryo::linter`: the five names are re-exported there beside `Languages`; `src/resources/languages.rs` goes, so `hollow-artifacts` has nothing to refuse; today's `ryo::languages::*` paths change.
9. [accepted] (REVIEW 29 Nov) The review's A2 says each use case is one trait with one method. The SDK's are entry functions
   (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them and as you set on
   24 Nov ("new" and "lint"). **A2 reads "entry" for an edge**; making them traits would make every user import a trait
   to call `lint`.
   Accepted 29 Nov (owner: "sure whatever those look fine"): checklist A2 reads "entry" for an edge: the SDK's use cases are plain functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), as its Tastemaker spec places them; no trait to import.

## 21. edges/cli

1. [accepted] Should the command line build `query run` itself, or call the SDK as it does today? **Build it here**, as the
   released version did: the rule says the two edges share nothing. The cost: a change to lint's parts is made in
   both edges.
   Accepted 29 Nov (owner: accept all picks for now): the command line builds `query run` itself, as the released version did.
2. [settled] Where `query run`'s table is shaped. Settled by review B8: **lint's `rows` answers the finished report**; the command line prints.
3. [accepted] Keep all 59 items the shared spec writes, or cut to the 3 the program needs (`run`, `command`, `edge_at`) with a
   new spec version for all three command lines? The review says cut; I said keep. **You decide.** The progress line's
   two named cases (above, in place of "maybe a layer") need that new spec version too.
   Accepted 29 Nov (owner: accept all picks for now): keep the surface the cli spec writes (the sheet's own pick: no new `idiomatic.arch/cli` version for this build).
   [changed: PICKS 29 Nov: pick 10 (cli 21.9): Ryo's command line is checked against `idiomatic.arch/cli` 0.14.0: superseded by decision 9 (cli spec 0.14.0)]
4. [accepted] One language list in place of three generated ones. **One list.**
   Accepted 29 Nov (owner: accept all picks for now): one language list.
5. [made] The replay suite (61 tests) proves lint through the SDK, not the command line. Made 28 Nov (owner: make it now): **keep it
   here**, restated only where it names `linked_sdk`; no later move.
6. [accepted] Lint's error type stays open to new variants (for SDK users), so the command line keeps one catch-all "report it"
   arm. **Keep it open**; a test names every variant known today.
   Accepted 29 Nov (owner: accept all picks for now): `LintError` stays open (`#[non_exhaustive]`); one catch-all arm; a test names every variant known today.
7. [accepted] Six distribution tests prove things the smoke test does not. **Keep them** until release work.
   Accepted 29 Nov (owner: sure.): kept.
8. [accepted] The smoke tests run only at release, as the command line's spec places them. **Release-only.**
   Accepted 29 Nov (owner: sure.): release-only.
9. [accepted] Which version of the shared command-line spec Ryo's command line is checked against. The spec's current version
   writes each file whole: a progress layer that is "maybe a layer" (`Option`), an exit code as a bare `u8`, a dry run
   as a bare `bool`, and every item public. This listing follows your later rules instead (no `Option`, no bare types
   even in the command line, only the use cases public), so under the current version Tastemaker fails it, and
   decision 3's accepted "no new spec version" cannot hold beside them. **Recommend: a new version (0.14.0) whose
   templates write this listing's shapes, used by Ryo alone; Tastemaker's and Asymptote's command lines keep theirs
   until they move. Decision 3 then reads "superseded by decision 9".**
   Accepted 29 Nov (owner: "sure whatever those look fine"): a new version, `idiomatic.arch/cli` 0.14.0, whose templates write this listing's shapes (`ProgressLine { Drawn, Silent }`, `ExitStatus`, `DryRun`, `RemedyText`, `EventName`, Ryo's typed `Edge`, every item but `resources::{command, run}` `pub(crate)`), locked by Ryo's `tastemaker.lock` alone (tm-entries.md section 4); Tastemaker's and Asymptote's command lines keep 0.13.0 until they move. Decision 3 now reads "superseded by decision 9".

## 22. languages

1. [accepted] Move all nine onto the one contract, dropping `ParseContract`? Go builds its walk twice today; python's two copies
   disagree on "uses the project". **Yes, all nine in the same landing as the language contract.**
   Accepted 29 Nov (owner: accept all picks for now): all nine languages move onto the one contract, `ParseContract` dropped, in the same landing as the language contract.
2. [accepted] Take `walk()` off the product surface (python, typescript and rust have it; its only callers are doctests and a bench
   nothing builds) and give every language `fixtures::walk()`? **Yes**: one way to link a language.
   Accepted 29 Nov (owner: accept all picks for now): `walk()` leaves the product surface; every language gets `fixtures::walk()`.
3. [accepted] Bring back what the old-reader removal deleted by mistake: the allocation test and the per-language read bench, in all nine.
   **Yes, re-pointed at the walk as go's already is**, plus python's and typescript's extra bench workloads.
   Accepted 29 Nov (owner: accept all picks for now): the allocation test and the per-language read bench come back in all nine, re-pointed at the walk, plus python's and typescript's extra workloads.
4. [accepted] One dependency: **`ryo_language` re-exports the words a language writes**, so the nine import it alone.
   Accepted 29 Nov (owner: accept all picks for now): `ryo_language` re-exports the words a language writes.
5. [accepted] Delete the 96 comment-only files during the move (two are wrongly named as the home of measured gains)? **Yes.**
   Accepted 29 Nov (owner: accept all picks for now): the 96 comment-only files are deleted during the move.

## 23. benchmarks

1. [accepted] The Tastemaker image replays captured calls through the executor's own driver, not the SDK, and the executor goes
   away. **Replay each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; before the executor is
   deleted, run both paths on build 139 and require byte-equal receipts, any difference shown to you.**
   The replay receipts hash the executor's answer format, which the new tree does not have. **Rebuild that byte form
   from the SDK's findings; if it cannot match, re-take the receipts once, as one recorded change.**
   Accepted 29 Nov (owner: accept all picks for now): the Tastemaker image replays each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; both paths run on build 139 first with byte-equal receipts; the byte form is rebuilt from the SDK's findings, else the receipts are re-taken once as one recorded change.
2. [accepted] Where the three lint images go once their crate is deleted. **`crates/ryo/benchmarks/lint_images`, its own
   workspace, beside `retention`**, with the build script reading the path from one place.
   Accepted 29 Nov (owner: accept all picks for now): the three lint images go to `crates/ryo/benchmarks/lint_images`, its own workspace beside `retention`.
3. [accepted] The harness reads three strings from `values`, two naming events nothing sends. **The harness holds the three
   strings itself**, as it already holds its own ten.
   Accepted 29 Nov (owner: accept all picks for now): the harness holds the three strings itself.
4. [accepted] The harness's two profiling contracts (`ProfileUseCase`, `ProfileToolsPort`) were removed on the perf branch.
   **Restore both**, with `profile_tools` as the one Linux adapter.
   [changed: REVIEW 29 Nov: I1: for your audit] As built: main's port and its own Linux adapter come back as they were (jemalloc heap dumps and perf), used by the three linters' profile step as on main; `profile_tools` (heaptrack, perf, Callgrind) stays the collector's `profile` command's library. It cannot be the port's adapter without changing what the port measures (sheet 10.4). **Recommend: keep this reading.** The other way is a new port over `profile_tools`, which is a redesign.
   Accepted 29 Nov (owner: accept all picks for now): `ProfileUseCase` and `ProfileToolsPort` are restored, `profile_tools` the one Linux adapter.
   Accepted 29 Nov (owner: "sure whatever those look fine"; PENDING.md pick 12): as main had it: main's `ProfileToolsPort`, its `ProfileUseCase` and its own `linux` adapter (jeprof, perf) come back as they were, called by the three linters' `composition/profile.rs`; `profile_tools` stays the collector's `profile` library (tools/profile_tools, crate `crate-profile-tools`) and implements no port.
5. [precondition] Repair the gate before the build, as one batch (review B9): **a precondition, not a pick**: retire G1 and G3, fix the rest with one planted failure each, copy the build-139 images, re-take build 139's cells.
6. [accepted] Three tests fail at build 139 (the harness's `measure_corpus`, the Ruff bench's two `succeeds`). **Fix all three
   before the build; if one's behaviour is gone on purpose, you rule on it by name and the test changes, never
   skipped.**
   Accepted 29 Nov (owner: accept all picks for now): the three failing tests are fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never skipped.
7. [accepted] The harness's `EnginePort` (its one door to the SDK). **Carried unchanged** in `tools/benchmark`.
   Accepted 29 Nov (owner: accept all picks for now): `EnginePort` is carried unchanged in `tools/benchmark`.
8. [accepted] The seven phase clocks of `CHECK_SESSION live` that the gate scripts read. **Keep the seven names, each mapped to the new phases**, so the per-phase comparison with build 139 survives.
   Accepted 29 Nov (owner: accept all picks for now): the seven phase-clock names are kept, each mapped to the new phases.
9. [accepted] Fourteen costs can only be measured on the built crates. **Measure them at each crate's landing gate**, not with spikes.
   Accepted 29 Nov (owner: sure.): at the landing gate.

## 24. domain/measure

1. [accepted] How the tools reach a crate: a wrapper at the edge (A) or ports in every service's `new` (B)? **B.**
   Accepted 29 Nov (owner: "B"): the tools are injected through every measuring service's `new`, no-ops in the product.
2. [accepted] One kit holding every tool, or one port per tool? **One kit.**
   Accepted 29 Nov (owner: "we should have a data structure which holds all of our tools and we inject that").
   [changed: SIMPLER 29 Nov: owner "simplify it"]: superseded by decision 8: one trait, one adapter injected.
3. [applied] Its own crate at the bottom of the domain layer, imported by every crate, holding only contracts and offs? **Yes.**
   Applied 29 Nov (my pick, after the owner's silence on profiling.md O1).
4. [applied] Where the one counting allocator lives? **Here, in the crate proper (std only), for every crate's allocation tests and the metered images.** [changed: RECHECK-SHARED 29 Nov: O3: was "Here, test-only (under `fixtures`)"]
   Applied 29 Nov (the coordinator's settlement of profiling.md O3).
5. [applied] A separate set of metered images, the bar images untouched? **Yes.**
   Applied 29 Nov (my pick, after the owner's silence on profiling.md O6).
6. [applied] Drop the dormant step ledger instead of moving it? **Yes**: its columns come back as METER rows.
   Applied 29 Nov (my pick, revised after the owner asked "what is ledger why would you need that" and "who calls it").
7. [applied] How build 139's printed run counters (the phase clocks of `CHECK_SESSION`) survive? **As a ninth tool, the one tool the product turns on.**
   Applied 29 Nov (the coordinator's call on profiling.md O8: move, don't redesign).
   [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: superseded. The owner: "wrong"; "we noop them when we dont want to measure ... we're just not paying the price to
   run the tooling". The ninth tool stays, Off in the product like every other; its clock is read in the metered images (profiling.md O9).
   [changed: SIMPLER 29 Nov: owner "simplify it"]: the ninth tool is `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`, an adapter; it prints the clock keys itself (no engine crate reads a clock).
8. [accepted] Nine tool contracts in one kit, or one trait with one Off? **One trait** (owner, 29 Nov: "yes you've amde it too comoplex
   simplify it"). Decision 2's kit is superseded: the injected thing is one adapter. [changed: SIMPLER 29 Nov: owner "simplify it"]
   Accepted 29 Nov (owner: "yes you've amde it too comoplex simplify it").
9. [accepted] Choosing tools by a cargo feature and a runtime list, or by the adapter passed in? **The adapter passed in** (owner, 29 Nov:
   "the "feature flags" should be different adapters passed in").
   Accepted 29 Nov (owner: "the \"feature flags\" should be different adapters passed in"). [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
