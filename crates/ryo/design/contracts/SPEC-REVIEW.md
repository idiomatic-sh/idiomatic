# Spec review

Each crate's `spec.md` is reviewed once, in depth, by a reviewer that wrote none of it. The reviewer checks the spec
against the crate's `api.txt`, build 139's code, the other crates and the owner's rules, and gives one verdict.
A spec passes only with no blocking finding. A failed spec gets at most two fix turns, each followed by a second look.
The full findings are in each bead's notes (epic ryo-fmx3.1.13.23.4.172).

| Order | Spec | Bead | Why it matters | Verdict | Why |
|---|---|---|---|---|---|
| 1 | [domain/table](domain/table/spec.md) | .2 | every other crate is written against it | FAIL (fix turn 1 running) | Seven blocking findings. The trait signatures match the listing, but: the one column-name lookup is private, so nothing can call it; the shared shape is behind a single-thread reference count although operators and execute need it across threads; the fix for the failed spike is one code comment with no requirement or test, and the store's pages still describe the copy; the word map has no read call, lacks two parts build 139 translates with, and is handed over before the fill that completes it; pack is not handed the file or columns build 139's carry uses; the test store and contract cases other crates compile against have no listed interface. |
| 2 | [domain/operators](domain/operators/spec.md) | .6 | largest and most rewritten; most of the CPU | FAIL (fix turn 1 running) | Twelve blocking findings. The spec says a kernel pulls its inputs and probes by key as build 139 does, but the move table, listing, sheet and brief still instruct the withdrawn design (every input made before the kernel), and no test tells the two apart. The new seams (the kernels collection, kernel preparation, early stops, the driver's recursion) are declared but not specified enough to keep build 139's order and early exits. Some tests demand behaviour of main that the moves leave behind. Plan needs an inputs call the listing lacks. Two statements are false and two redesigns are unrecorded. |
| 3 | [application/execute](application/execute/spec.md) | .11 | the per-file driver | FAIL (fix turn 1 running) | Thirteen blocking findings. The contract cannot carry all that build 139's driver hands up: no way to say a rule was skipped for rejected syntax, and no way to hold a binding refusal. Two seams cannot be built as typed (the locate service shared by all workers, and the screening pass reaching the lent file). Opening a worker binds every rule for every language where build 139 binds only what its files need. Counters change meaning. The test and move tables contradict the spec (keyed fills, a dropped observer, a dictionary layer, a clock read). |
| 4 | [outbound/language](outbound/language/spec.md) | .13 | the one contract nine languages implement | FAIL (fix turn 1 running) | Eleven blocking findings. A language cannot implement the contract as listed: the call every walk uses to make the facts it lends is private; the linking macro has no defined way to receive the measuring kit; seven names the nine languages write are not re-exported. The spec counts 22 measuring points where the listing has 29. Fill extent is documented as columns where build 139 means rows. The fill writer is made to drop columns and stop early where build 139 fills whole. Project notes lose which language wrote them. The builder's first three checks cannot run against the stubs. |
| 5 | [outbound/store](outbound/store/spec.md) | .14 | the only crate that lays cells out; peak memory | FAIL (fix turn 1 running) | Six blocking findings. Four calls are described as build 139's code moved, but their signatures cannot carry what that code reads: translating a lent column's words, decoding answer rows, renumbering (build 139 also renumbers the file half of node cells), and packing rows for the cross-file phase. The injected column pool cannot carry the per-worker share, and a dropped table cannot hand its columns back. Two refusals in the moved code have no stated outcome. |
| 6 | [domain/programs](domain/programs/spec.md) | .9 | start-up and the shared prepared plan | Queued | |
| 7 | [domain/plan](domain/plan/spec.md) | .8 | lowering and the file or cross-file cut | Queued | |
| 8 | [application/screen](application/screen/spec.md) | .10 | skips rules that cannot match; large CPU gain | Queued | |
| 9 | [application/project](application/project/spec.md) | .12 | the cross-file phase; the memory gains | Queued | |
| 10 | [inbound/lint](inbound/lint/spec.md) | .20 | requests in, reports out | Queued | |
| 11 | [edges/sdk](edges/sdk/spec.md) | .22 | the public surface | Queued | |
| 12 | [benchmarks](benchmarks/spec.md) | .24 | the gate that proves the build | Queued | |
| 13 | [domain/ryoql](domain/ryoql/spec.md) | .7 | the query language | Queued | |
| 14 | [languages](languages/spec.md) | .19 | the nine language crates | Queued | |
| 15 | [domain/relations](domain/relations/spec.md) | .5 | the catalog of tables | Queued | |
| 16 | [domain/tree](domain/tree/spec.md) | .3 | the syntax tree of one file | Queued | |
| 17 | [domain/symbols](domain/symbols/spec.md) | .4 | the run's text dictionary | Queued | |
| 18 | [outbound/cache](outbound/cache/spec.md) | .15 | what is kept between runs | Queued | |
| 19 | [outbound/corpus](outbound/corpus/spec.md) | .16 | the files a request covers | Queued | |
| 20 | [outbound/scheduler](outbound/scheduler/spec.md) | .17 | jobs on workers | Queued | |
| 21 | [domain/measure](domain/measure/spec.md) | .1 | the measuring trait every service takes | Queued | |
| 22 | [outbound/profile](outbound/profile/spec.md) | .18 | the real measuring tools | Queued | |
| 23 | [inbound/validate](inbound/validate/spec.md) | .21 | is this query valid | Queued | |
| 24 | [edges/cli](edges/cli/spec.md) | .23 | the `ryo` program | Queued | |
