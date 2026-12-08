# Spec review

Each crate's `spec.md` gets a deep correctness review by a reviewer that wrote none of it. The reviewer reads the code
that moves behind the contract and checks nine things: the moved code can do its work through the contract; it would
compile as real code; it is a move and not an unrecorded redesign; the performance wins are kept; every claim is true
at its source; the pages agree; nothing a caller or an answer depends on is missing; the owner's rules hold; a builder
can follow the brief without making a choice. A difference from build 139 is a finding only when it changes an answer,
costs performance, or is a mechanism no decision records ([BUILD.md](BUILD.md)).

A spec passes only with no blocking finding. A failed spec gets at most two fix turns, each followed by a second look.
The full findings are in each bead's notes. Bead numbers are under `ryo-fmx3.1.13.23.4`: the first review is epic
`.172`, the fixes are epic `.173`, the re-review is epic `.174`.

For every new review, use the [accepted feedback rubric](REVIEW-CHECKLIST.md#accepted-feedback-review).
Open an evidence round in the crate’s `qa.md`, or in the [shared QA record](QA-DOCS.md#current-review-evidence)
for a shared contract or successor tool. Link each comment to the question or detailed check it affects, record its disposition and prove any
accepted fix before resolving it. The table below retains the verdicts of the original review rounds.

| Order | Spec | Why it matters | First review | Re-review bead | Re-review | Why |
|---|---|---|---|---|---|---|
| 1 | [domain/table](domain/table/spec.md) | every other crate is written against it | FAIL, 7 blocking (bead .172.2); fix bead .173.3 | .174.1 | FAIL | Six blocking findings; all seven of the first review's are fixed and the signatures match the listing. Four reads or writes do not match how the code works: matching always copies rows where the code borrows the index's rows or stops at the first match; pieces leaves out the rule that an absent key reads every piece, so the antijoin would keep rows the code drops (an answer change); population is not handed the step's shape, so the wrong-shape refusal has nothing to compare; and there is no way to copy a table's columns into a wider writer and add computed columns, which four operators do with one copy. Two allocation tests contradict the agreed word cache, and one done-when check fails on a correct crate. The atomic count on the shared shape is paid once per table made, never per row, and is under every noise floor by estimate. |
| 2 | [domain/operators](domain/operators/spec.md) | largest and most rewritten; most of the CPU | FAIL, 12 blocking (bead .172.6); fix bead .173.5 | .174.2 | FAIL | Four blocking findings; all 12 of the first review's are fixed. An accepted requirement (REQ-OPERATORS-1) binds every node's patterns, literals and tests when a worker starts; the code binds each node the first time a file reaches it, so the spec moves unmeasured work onto start-up and refuses a rule with a bad pattern up front, where the code refuses only in files whose input has rows. The ports give no table that turns the tree's kind and field codes into words, which the moved tree views, one stop and the select kind sets read, and no crate takes the in-place tree reads. Nothing lets project set up the cross-file run as the code does (views off, every node constant, forms reset) or clear the constant memo per request. Four places say binding happens at open where the agreed text is the worker's first file of each language. |
| 3 | [application/execute](application/execute/spec.md) | the per-file driver | FAIL, 13 blocking (bead .172.11); fix bead .173.6 | .174.3 | FAIL | Five blocking findings; 12 of the first review's 13 are fixed. A worker binds every rule of the call, where the code binds only the rules its own files select. One set of worker buffers serves every language, so two languages' plans would read each other's first-ask records. The pages say nothing is filled up front, but the code fills some relations before the second screen, and that decides whether a rule is published as screen-certified (an answer can change). A file's demand is recomputed per file where the code reuses it per rule selection. Decision 2 reverses decisions other pages still hold. |
| 4 | [outbound/language](outbound/language/spec.md) | the one contract nine languages implement | FAIL, 11 blocking (bead .172.13); fix bead .173.7 | .174.4 | FAIL | Three blocking findings; all 11 of the first review's are fixed. Most of the contract fits the moved code, the engine's callers and the other listings. One mechanism change is not agreed: two catalog relations (indent-region, mention) are moved onto the named-relation path, where the code fills them through the catalog fill; the Ruff suppression fragment that 401 pack files use reads one of them, and a measured gain rests on it. The nine languages cannot get two names they need from this crate's re-exports. One done-when test cannot see a measuring point it must see. |
| 5 | [outbound/store](outbound/store/spec.md) | the only crate that lays cells out; peak memory | FAIL, 6 blocking (bead .172.14); fix bead .173.4 | .174.5 | FAIL | Twelve blocking findings; five of the first review's six are fixed and the sixth in part. Three would not build: a stored packed form nothing builds, two helpers brought back with no caller, and an index and a key that operators, tree and execute also need but cannot import from the store. Four change how a population is read against the code: postings built per population where the code shares them per block, a keyed probe that loses the stop at the first match, a search of every file's piece where the code indexes the whole table once, and a rule for keyed reads worded so that rows would be missed and findings change. One copy is added where the code reads in place. Three leave the builder to choose or cannot be tested. |
| 6 | [domain/programs](domain/programs/spec.md) | start-up and the shared prepared plan | not reviewed | .174.6 | FAIL | Nine blocking findings. The load half follows the code's admission. The bind half does not fit: the cross-file run has no plan to run, because the prepared set no longer answers a rule's own plan; no crate moves the crossings code; bind is not handed the host tables, the project layout or the worker's run, so every project-scope relation would be refused and an answer would change; one listed read has nothing to build it from; a refusal type cannot compile against plan's and ryoql's listings; bind has no answer when prepare fails for a whole program; bind passes the worker's dictionary on, which the pattern forbids; the pages disagree on who moves the admission code; three tests cannot pass through this crate. |
| 7 | [domain/plan](domain/plan/spec.md) | lowering and the file or cross-file cut | not reviewed | .174.7 | FAIL | Ten blocking findings. No crate cycle with ryoql. The moved code cannot work through three parts of the contract: the cut is handed none of the four inputs it needs; part of the node-demand code is moved by no crate; and the merged program cannot declare each input with its shape. The two swappable parts cannot be swapped from outside the crate. Three mechanism changes are not agreed: equal steps merged by a different key, typed checks added to every lint load where the code runs them only on a refused rule, and a new cache in the kind check. The refusal table, check order and list of changed answers the builder is pointed to were on a page since deleted. One requirement is missing and one field would not compile. |
| 8 | [application/screen](application/screen/spec.md) | skips rules that cannot match; large CPU gain | not reviewed | .174.8 | FAIL | Eight blocking findings. The two passes, the file port and preparing once per worker match the code's shape. The per-file checks pass cannot do the code's work: it is handed only text ids, with no way to read a word's text for its regex, glob and suffix tests; nothing compiles the screen's globs; no page says where the code's per-thread pattern cache goes; cut rules cannot be mapped onto the merged plan without a read programs does not offer; half of the compiler is moved by no crate. Two caches behind measured gains change without a decision: the content-clause cache is shared across workers in the code but per worker in the spec, and a requirement forbids the pattern-answer cache the code reuses across files. One call named for a node's span is the wrong call. |
| 9 | [application/project](application/project/spec.md) | the cross-file phase; the memory gains | not reviewed | .174.9 | FAIL | Eleven blocking findings. The hand-over half (each file's hand-over, the join, release after the last reader) mostly fits the code. The cross-file run does not: the project is read once before the first file, where the code reads it a second time after the files and the cross-file rules use that second read; the run is handed no plan to run; the request is missing the inventory, file paths, absent files and each unread file's reason; a hand-over must intern a word's text but cannot reach the worker's dictionary; the spread is not handed the worker count; one type lacks the bounds it needs and compiles only as a stub. One answer changes: a withheld input gives a refusal where the code gives an empty answer with a partial note. The interface and the brief still carry three mechanisms the mechanisms page reverted, and claim a gain the code does not have. One move row points at the wrong lines and four tests cannot be written through this crate. |
| 10 | [inbound/lint](inbound/lint/spec.md) | requests in, reports out | not reviewed | .174.10 | FAIL | Eight blocking findings. The moved code needs things the contract lacks or contradicts: a requirement forbids holding file bytes between steps, but the cross-file phase reads them and the code keeps them until it ends; lint must route by which rules read host relations before the jobs start, but programs now answers that only per worker; the kept-run port's lookup cannot be written behind a shared reference in a thread-safe adapter, and two of its types have no fields stated; one adapter emits a tracing event in a crate whose pages forbid that dependency; the session has no key and no release on drop, so sessions would leak, and three pages argue against the agreed session. Not agreed: with no cache the code reuses answered pairs, built project populations and admissions across calls, and dropping them has no recorded fate. One test expects a refusal and findings from one call, and one requirement contradicts a programs decision. |
| 11 | [edges/sdk](edges/sdk/spec.md) | the public surface | not reviewed | .174.11 | FAIL | Ten blocking findings. new and lint match lint's listing and all 94 re-exports exist. The moved code needs four things the contract cannot supply: the cache directory to skip while walking, a source for the cross-file budget, three re-exports the lint images, the Ruff benchmarks and Tastemaker use, and the error mapping that carried tests import. Three would not compile for real: the measuring kit cannot go inside the boxed use case without a static bound, the lint call cannot be measured as the type is written, and an impl split across two files trips a denied lint. The composition written on the sheet and the brief does not match the listings it names. One test cannot run through lint, and one dependency rule contradicts what the cache factory must do. |
| 12 | [benchmarks](benchmarks/spec.md) | the gate that proves the build | not reviewed | .174.12 | FAIL | Fourteen blocking findings. As written the gate cannot measure the new tree against build 139: several gate steps run a Tastemaker check the new image no longer has, and one window cannot hold both trees' pack layouts. The plain images lose their session counts and node-counter event because the composition they use has no way to report them. Two moved programs would not compile (two mains in the metered images; a feature named on a crate that has none). The harness names an engine crate it may not import. Move rows are missing for the restored profile use case and three observers. Two requirements are proved only by tests of behaviour no code has, one carried test asserts on the deleted executor, and one page still names withdrawn flags. |
| 13 | [domain/ryoql](domain/ryoql/spec.md) | the query language | not reviewed | .174.13 | FAIL | Five blocking findings. The shape is right: ryoql does not import plan, and the executor's own parsing has a home. The operator catalog is handed to the parser, which never looks an operator up, and not to the front checks, which do. A parameter's type resolved at parse changes answers: a module would refuse a type the code accepts and accept one it refuses. Word tables and constants only the deleted second lowering used are moved in anyway, so the dead-code lint fails the build. The refusal's display is missing from the listing, though validate and lint print through it. Two test rows ask for answers check can no longer give. |
| 14 | [languages](languages/spec.md) | the nine language crates | not reviewed | .174.14 | FAIL | Thirteen blocking findings. The design holds: one walk and one project reader, the second contract goes, and every answer the engine read from that second copy matches the walk's in all nine. The listed contract would not compile as written: every linked call needs a static bound on the measuring kit. The moved and restored code needs names the language crate does not hand out: seven re-exports, an allocation helper that exists only on main, six typescript fixture contracts, and three python fixture calls listed as private that tests and benches must reach. Rows still give withdrawn instructions: 35 move rows call a removed function, nine test rows ask for a demand-narrowed fill and a parser answer no walk gives, and three say a call compiles unchanged when its signature changed. Python's render rests on the old one-request render. The moved code carries 142 lint allowances in 97 files, all banned, with no instruction. The spec says no static is used; python has four. Two smaller listing and manifest gaps, and the two-relation move is recorded only by an agent's own pick. |
| 15 | [domain/relations](domain/relations/spec.md) | the catalog of tables | not reviewed | .174.15 | FAIL | Eight blocking findings. The catalog's own design matches the code. Taking two relations (indent-region, mention) out of the catalog was never recorded or measured, and the counts and two carried tests still assume 80 relations. Macros the SDK and the language crate expand from outside are listed as private. The listing leaves out hand-written impls that move, so the listing check cannot pass. Seven constants made private are still used by moved code in ryoql and execute, and four are used nowhere here, so the dead-code lint fails the build. The spec names operators as a caller, but operators may not import this crate; plan is the caller. The moved code silences three lints the build forbids, with no replacement given. One change (a static slice in place of a new list on every call) is recorded nowhere. |
| 16 | [domain/tree](domain/tree/spec.md) | the syntax tree of one file | not reviewed | .174.16 | FAIL | Eleven blocking findings. Some of the code that moves in cannot work through the spec: the diagnostics struct moves here but its functions go to the language crate, so neither compiles; the start and end probes have no code moved for them, and the index they need goes to the store and keeps thread-local buffers this crate forbids; the screen cannot read which kinds are present, because that value has a private field and no methods; rows marked moved as is use four things this crate cannot import. Three would not build: a cast that needs unsafe code, a private struct with two fields never read, and a requirement that a second file allocates nothing where the moved writer allocates per file. One requirement's test tests code no crate moves. Three docs state end positions wrongly, and one replacement named on three pages is the wrong call. The single line-start cache is not the code's mechanism (one per file) and no decision records it. |
| 17 | [domain/symbols](domain/symbols/spec.md) | the run's text dictionary | not reviewed | .174.17 | FAIL | Four blocking findings. The dictionary contract itself fits: every call the code makes has a listed call with the right mutability and thread, and every crate that uses this one finds what it needs. The pages still send the answer words to the store, where the agreed fate gives them to execute. The move table asks for two private layouts at once, and two rows cannot move as they are because they use types this crate may not import. text panics on an unknown number where the code's file words return the empty text, and the screen's regex tests and TypeScript rely on that; no decision records the change. One requirement promises a panic no code can deliver. |
| 18 | [outbound/cache](outbound/cache/spec.md) | what is kept between runs | not reviewed | .174.18 | FAIL | Six blocking findings. The crate's own interface is sound: it covers every read and write the kept store makes, and the code's validity test is still enforced, split between this crate and lint. The spec misstates who calls it: lint holds its own kept-run port and wraps the cache, where three places say lint holds this port directly. Tests its decisions depend on are in no other crate's work order, including the one a decision requires. The pages contradict each other on the record format (one row a varint, one a fixed 8 bytes), on the file layout (a claim of the same bytes as the parked store that cannot hold) and on where eviction happens. One check (an unchanged keep writes nothing, compared with a checksum from the read) is how neither store works and no decision records it. |
| 19 | [outbound/corpus](outbound/corpus/spec.md) | the files a request covers | not reviewed | .174.19 | FAIL | Six blocking findings. The port's shape is right and the performance wins hold: no stat for a listed file, one fstat per read, bytes shared, no hash on read. The restored memory adapter and 11 carried tests read two things the language crate's listing makes private, so it cannot compile. One instruction puts a file-system type on the public surface, which the listing forbids. The fixtures and two test rows are moved unchanged although they test the withdrawn design. Three statements about the code are false in ways that change answers: an eighth disk read (the project root check, with its refusal text) has no home; given files are said to answer before the disk everywhere, where the project-entry collection asks the disk directly; and a missing path is defined as nothing there, where the moved code also answers missing for a directory, so a listed directory would count as absent. |
| 20 | [outbound/scheduler](outbound/scheduler/spec.md) | jobs on workers | not reviewed | .174.20 | FAIL | Five blocking findings. Most of the contract fits: lint's file, admission and report jobs, the owner-thread work, the borrowed closures and the ten-worker path all go through run, on_owner and spread with no boxing or copying per file. Two use-case structs are listed without a type parameter, so they cannot keep the measuring kit their constructors take. The per-job measuring point is placed in two layers, so each job would be counted twice. The brief tells the builder to keep an expect call and to move a parked branch's body as it stands, with casts, expects and indexing the build's lints deny. One line says to leave a test feature off that the stubs now have, so two test files would not compile. Three lines name callers that do not call this crate. |
| 21 | [domain/measure](domain/measure/spec.md) | the measuring trait every service takes | not reviewed | .174.21 | FAIL | Six blocking findings. The one-trait design holds: the trait fits every listing that uses it, it can never be used as dyn, and no sampled crate puts a point inside a per-row loop. As written the crate would not compile: the trait lacks the static bound that every caller boxing or sharing its kit needs (one word on the trait fixes all of them), and the counting allocator needs unsafe code, which the workspace forbids, and a thread-local, which this crate's own pages forbid; the code counts allocations with dhat. Its Tastemaker entry still describes the withdrawn nine-tool kit, so the crate's own tree fails it. One requirement claims old reports compare, which is false, and two no-flags rows name switches that never existed while the two real ones are missing. |
| 22 | [outbound/profile](outbound/profile/spec.md) | the real measuring tools | not reviewed | .174.22 | FAIL | Ten blocking findings. The layout is sound: ten adapters, one all-tools adapter, opt-in by depending on the crate, no flags. Several adapters cannot measure anything as specified: the allocations tool takes nothing, so it cannot reach the counting allocator; the samples tool has no source for its control path and switches per point, which breaks with nested points and threads; the heap tool reads a statistic the allocator is built without; the trace tool writes no trace file; and no page says which points add up to which of the code's clock keys. The pages disagree on what a tool's output holds. The claim that a default install never builds this crate is false, and one tool is Linux-only while releases ship to macOS and Windows. The brief calls tool code drafted that exists in no commit, so eight of nine tools are new designs left to the builder. The no-flags table names switches that never existed, and one line leaves a test feature off that the stubs now need. |
| 23 | [inbound/validate](inbound/validate/spec.md) | is this query valid | not reviewed | .174.23 | FAIL | Six blocking findings. The plan for validate is sound: one call, checked by ryoql, judged by plan, mapped to one of three errors. The text its error prints to users has no source: the two display impls it relies on are not on ryoql's listing, so the moved code would not compile. Three refusals would come out differently from the code with no decision: an unknown kind written in the root query loses its place (the spec says the code gives none; it gives one); a query with observations now gets the kind check the code skips, with a different step count, which touches one Ruff rule; and the order of checks (type error, then unplannable, then unknown kind) is stated on no page. A decision says the report keeps its bytes, which is false now that the operator name is an enum, so two oracle rows would fail. Two test rows tell the builder to restate tests that cannot apply here. |
| 24 | [edges/cli](edges/cli/spec.md) | the `ryo` program | not reviewed | .174.24 | FAIL | Fourteen blocking findings. Every page builds query run with constructor shapes the other crates' listings have since replaced; the probe script has the right ones. The second program cannot get past the first program's argument parser, and the nine languages are not handed the measuring kit, so it cannot measure them. Things the program prints would change: the render call cannot produce JSON, which 19 of the 45 frozen lines use; error texts differ because the old wording's mapping is left behind; and help and remedy texts still name the dropped commands. Would not build: a catch-all arm over an error type not marked non-exhaustive, and carried tests that need seven dev-dependencies the brief forbids. The pages contradict each other on who words refused rules, one test expects the wrong count, one expects rows from a crate the program never calls, one page keeps a static the spec says does not exist, and one test table names 3 of 7 rows. |

## Second pass (Codex CLI)

An independent deep review of every spec after the fix turn, by the Codex CLI (`gpt-6.2-astra`, medium), read-only, against
a frozen copy of the pages: the 21 crates fixed in waves 1 to 3a at evidence commit 7fda9553d, the SDK, the command line
and
the benchmarks at 37eca6e21. Each review checked every blocking finding of the re-review, then the nine checks again, the
compile probes and the fix turn's decisions. Beads are under `ryo-fmx3.1.13.23.4.177`.

Totals: of 194 earlier blocking findings, 119 are fully fixed and 75 in part; none is untouched. The second pass
raises 539 blocking findings. Every spec fails.

| Spec | Earlier blocking findings fixed | New blocking | Verdict | Bead (.177.) | Why |
|---|---|---|---|---|---|
| [domain/table](domain/table/spec.md) | 3 of 6 fully, 3 in part | 20 | FAIL | 2 | A builder following the exact interface cannot append a narrow table to a wider writer or emit a group’s stored key. |
| [domain/operators](domain/operators/spec.md) | 1 of 4 fully, 3 in part | 27 | FAIL | 6 | The worker now binds at its first file of each language. |
| [application/execute](application/execute/spec.md) | 2 of 5 fully, 3 in part | 28 | FAIL | 17 | A valid file scan can use the wrong project rows, suppress supported findings, or report the wrong refusal. |
| [outbound/language](outbound/language/spec.md) | 3 of 3 fully, 0 in part | 20 | FAIL | 10 | The contract can return the wrong rendered text and turn one refused manifest into a failure for the whole project. |
| [outbound/store](outbound/store/spec.md) | 10 of 12 fully, 2 in part | 19 | FAIL | 11 | The store cannot implement mixed-width `append` through the listed interface or give project enough information to compare populations correctly. |
| [domain/programs](domain/programs/spec.md) | 5 of 9 fully, 4 in part | 19 | FAIL | 9 | Two requests can use the same rule and schema with different host rows or project layouts. |
| [domain/plan](domain/plan/spec.md) | 4 of 10 fully, 6 in part | 26 | FAIL | 8 | A builder following the frozen spec would change which rules run and which refusal users see. |
| [application/screen](application/screen/spec.md) | 4 of 8 fully, 4 in part | 24 | FAIL | 16 | The screen cannot prepare the worker’s admitted rules or reliably decide which inputs are absent using the listed interface. |
| [application/project](application/project/spec.md) | 5 of 11 fully, 6 in part | 24 | FAIL | 18 | The contract can still change which findings appear. |
| [inbound/lint](inbound/lint/spec.md) | 3 of 8 fully, 5 in part | 28 | FAIL | 20 | Following the spec can run a rule against the wrong loaded program set, replay stale project findings, or accept a query that build 139 refuses. |
| [edges/sdk](edges/sdk/spec.md) | 7 of 10 fully, 3 in part | 18 | FAIL | 22 | The contract can replay stale findings after a language changes, write the cache to a different directory than the caller supplied, and run a query that build 139 would have refused. |
| [benchmarks](benchmarks/spec.md) | 8 of 14 fully, 6 in part | 28 | FAIL | 24 | All 1,198 pinned move sources exist, and all 143 published benchmark medians and noise floors match. |
| [domain/ryoql](domain/ryoql/spec.md) | 5 of 5 fully, 0 in part | 25 | FAIL | 7 | The frozen spec still changes observable refusals, hides inputs a replacement parser needs, and omits a trait bound the moved validation code requires. |
| [languages](languages/spec.md) | 9 of 13 fully, 4 in part | 28 | FAIL | 19 | The spec still changes observable answers. |
| [domain/relations](domain/relations/spec.md) | 6 of 8 fully, 2 in part | 17 | FAIL | 5 | A downstream crate can define a supposedly sealed relation, and the new tree-reading contract can select the wrong source of rows. |
| [domain/tree](domain/tree/spec.md) | 7 of 11 fully, 4 in part | 19 | FAIL | 3 | Following the spec can misclassify embedded nodes, return the wrong token text, and reuse stale indexes. |
| [domain/symbols](domain/symbols/spec.md) | 2 of 4 fully, 2 in part | 19 | FAIL | 4 | A builder following the spec can lose the “unbound capture text” refusal, give a fixed name two different IDs, and retain a dictionary that the answer type no longer carries. |
| [outbound/cache](outbound/cache/spec.md) | 5 of 6 fully, 1 in part | 22 | FAIL | 12 | The specified cache can replay stale findings after a project configuration edit, lose valid binding reuse, and corrupt a published file when two writers share a process. |
| [outbound/corpus](outbound/corpus/spec.md) | 4 of 6 fully, 2 in part | 18 | FAIL | 13 | The contract still requires opposite answers for the same file. |
| [outbound/scheduler](outbound/scheduler/spec.md) | 3 of 5 fully, 2 in part | 21 | FAIL | 14 | The prescribed queue can run a job twice on valid input. |
| [domain/measure](domain/measure/spec.md) | 4 of 6 fully, 2 in part | 19 | FAIL | 1 | The crate’s own trait now supports owned worker adapters, and the unsafe allocator is gone. |
| [outbound/profile](outbound/profile/spec.md) | 6 of 10 fully, 4 in part | 25 | FAIL | 15 | Builders following the spec would produce different clock readings from build 139, even on a single worker. |
| [inbound/validate](inbound/validate/spec.md) | 4 of 6 fully, 2 in part | 18 | FAIL | 21 | The spec still gives the wrong answer for some queries. |
| [edges/cli](edges/cli/spec.md) | 9 of 14 fully, 5 in part | 27 | FAIL | 23 | The public entry receives the language list’s measuring kit, but the private dispatcher cannot pass either the kit or the built languages to the commands. |

## QA (agreed checklist)

Owner, 4 Dec: "for each spec you need to include that table with PASS/FAIL" / "high level we just need to know
we're abiding to the arhctiecutre and deicsions we agreed on". Each crate's `qa.md` holds its rounds; the build
documents are in `QA-DOCS.md`. "PASS (ruled)": the reviewer's remaining items are not architecture breaks, for the
reason given on the page.

| Spec | Current verdict | QA |
|---|---|---|
| domain/measure | PASS | [qa.md](domain/measure/qa.md) |
| domain/table | PASS | [qa.md](domain/table/qa.md) |
| domain/tree | PASS | [qa.md](domain/tree/qa.md) |
| domain/symbols | PASS (ruled) | [qa.md](domain/symbols/qa.md) |
| domain/relations | PASS (ruled) | [qa.md](domain/relations/qa.md) |
| domain/operators | PASS (ruled) | [qa.md](domain/operators/qa.md) |
| domain/ryoql | PASS | [qa.md](domain/ryoql/qa.md) |
| domain/plan | PASS | [qa.md](domain/plan/qa.md) |
| domain/programs | PASS | [qa.md](domain/programs/qa.md) |
| outbound/language | PASS (ruled) | [qa.md](outbound/language/qa.md) |
| outbound/store | PASS | [qa.md](outbound/store/qa.md) |
| outbound/cache | PASS (ruled) | [qa.md](outbound/cache/qa.md) |
| outbound/corpus | PASS | [qa.md](outbound/corpus/qa.md) |
| outbound/scheduler | PASS (ruled) | [qa.md](outbound/scheduler/qa.md) |
| outbound/profile | PASS (ruled) | [qa.md](outbound/profile/qa.md) |
| application/screen | PASS | [qa.md](application/screen/qa.md) |
| application/execute | PASS (ruled) | [qa.md](application/execute/qa.md) |
| application/project | PASS (ruled) | [qa.md](application/project/qa.md) |
| languages | PASS | [qa.md](languages/qa.md) |
| inbound/lint | PASS | [qa.md](inbound/lint/qa.md) |
| inbound/validate | PASS (ruled) | [qa.md](inbound/validate/qa.md) |
| edges/sdk | PASS (ruled) | [qa.md](edges/sdk/qa.md) |
| edges/cli | PASS (ruled) | [qa.md](edges/cli/qa.md) |
| benchmarks | PASS (ruled) | [qa.md](benchmarks/qa.md) |

| Document | Current verdict | QA |
|---|---|---|
| BUILD.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| builds/1-prep-branch.txt | PASS | [QA-DOCS.md](QA-DOCS.md) |
| builds/2-prep-tests.txt | PASS | [QA-DOCS.md](QA-DOCS.md) |
| builds/26-integrate.txt | PASS (ruled) | [QA-DOCS.md](QA-DOCS.md) |
| builds/27-gate.txt | PASS (ruled) | [QA-DOCS.md](QA-DOCS.md) |
| builds/28-profile.txt | PASS | [QA-DOCS.md](QA-DOCS.md) |
| builds/29-pin-tastemaker.txt | PASS | [QA-DOCS.md](QA-DOCS.md) |
| tm-entries.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| PATTERN.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| REVIEW-CHECKLIST.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| templates/ | PASS | [QA-DOCS.md](QA-DOCS.md) |
| upgrades.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| mechanisms.md | PASS (ruled) | [QA-DOCS.md](QA-DOCS.md) |
| levers.md | PASS (ruled) | [QA-DOCS.md](QA-DOCS.md) |
| gate-outcome.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| gate-nocopy.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| profiling.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| scope-build.md | PASS | [QA-DOCS.md](QA-DOCS.md) |
| checks/ | PASS (ruled) | [QA-DOCS.md](QA-DOCS.md) |
| DECISIONS.md | PASS | [QA-DOCS.md](QA-DOCS.md) |

## Build 139 manifest crosswalk

Numbers identify rows in the pinned Ryo manifest. See [the placement manifest and parameters](tm-entries.md#54-workspace-and-variables).

| Source | Entry and destination |
|---|---|
| 11, 33, 40–41, 60 | Workspace-wide test layout, BDD, fixtures and interface checks |
| 12–15, 18–32 | Package allowlists at each new Cargo.toml, including the tools at the repository root |
| 16–17 | The execution seam packages are retired. The SDK spec places the exported resource surface. |
| 35–36 | crate-layers and edges-apart under crates; the former measure leaf is now the independent instrumentation utility |
| 37–38 | Distribution wiring at the CLI manifest and distribution proof; extension-point-ports at crates/languages |
| 42–45 | Default methods, feature gates and language leaks over the new namespaces |
| 59, 61–62, 68 | Provider collections, item contracts and fixtures, and the provider's absence citation |
| 63 | derived-view-acquisition on lint, including src/inbound/use_cases/lint/use_case.rs |
| 64 | derived-view-acquisition on execute and operators, including scan/use_case.rs and run/service.rs |
| 65 | runtime-authority on execute, operators and programs, for private PreparedProgram and BoundPrograms records |
| 66 | program-implementation-boundary on lint, programs and execute, including programs/src/load/service.rs |
| 67 | compiler-ui at outbound language's tests/compile_fail.rs; the SDK's former UI runner moves there |
| 69–74 | Operators, facts, fixture witness, catalog, grammar and relation column rules at the named owners |
| 77–83, 88–103 | Product metadata, release files, CLI build script, language UI, lint allocation, SDK public API |
| 84–87 | SDK UI files join outbound language's existing UI entries |
| 105–124, 178–183, 188–191 | Package and namespace entries of section 2, lint pipeline and benchmark harness |
| 125, 176 | Product-wide Rust and project specs, with the new CLI and language roots |
| 185–187 | Provider imports, language spec and the product's distribution directory |

## Listing audit by package

Rows below track the listing changes. Their implementation gate is the selected spec and its scenarios over the
built crate. Zero means no numbered violation was assigned to that folder. Each listed design must pass a general
versioned rule with positive and negative scenarios. A design decision grants no suppression.

| Review folder | Finding IDs | Listing disposition |
|---|---|---|
| domain/table | V10, V55, V60 | `domain-table` places `idiomatic.arch/domain@0.2.6` on `crates/domain/idiomatic-sh-ryo-table`, with `collections = []`, the workspace package lists and the measured `row_lookup::service::IndexBuilder::build` placement. Its `table`, `row_key`, `row_lookup` and `store_factory` directories group files by role. The package also selects the local `domain-benchmarks` spec. Implement the three component replay checks in [the replay placement](tm-entries.md#10e-component-replays) for each service role, with its fixture-backed replay in `benches/suites/<concept>.rs`. |
| domain/tree | V61, V84 | Corrected listing |
| domain/symbols | V9, V22, V28, V39, V40, V53, V54, V83 | Corrected listing |
| domain/relations | V7 | Corrected listing |
| domain/operators | V4, V18, V29, V34, V35, V62, V80 | Corrected listing |
| domain/ryoql | V8, V21, V37, V38, V68, V74, V82 | Corrected listing |
| domain/plan | V5, V19, V36, V44, V73, V76 | Corrected listing |
| domain/programs | V6, V20, V45, V81 | Corrected listing |
| application/screen | V3, V17, V33, V52, V58, V79 | Corrected listing |
| application/execute | V1, V15, V31, V56, V57, V77, V42 | Form B, section 5d |
| application/project | V2, V16, V32, V43, V78 | Corrected listing |
| outbound/language | V14, V27, V30, V59, V70, V71, V86 | Corrected listing |
| outbound/store | V66, V87 | Corrected listing |
| outbound/cache | V12, V85 | Corrected listing |
| outbound/corpus | V13, V26, V41, V63, V64, V75 | Corrected listing |
| outbound/scheduler | V65 | Corrected listing |
| inbound/lint | V24, V50 | Form B, section 5d |
| inbound/validate | V25, V51 | Corrected listing |
| edges/sdk | V69, V88 | Corrected listing |
| languages | V89, V90, V91, V92 | Corrected listing |
| outbound/profile | 0 | Outbound-only layout, section 10d |
| edges/cli | 0 | Dedicated CLI templates, section 5.5 |
| benchmarks | 0 | Tool and image placements, section 9c |

V67 covers factory re-exports in scheduler, cache, lint and ryoql. Factories use the port's factory module.
V11, V23, V46–49 and V72 belonged to the dropped describe crate. Its product paths and placements are retired.
