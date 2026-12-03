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

| Order | Spec | Why it matters | First review | Re-review bead | Re-review | Why |
|---|---|---|---|---|---|---|
| 1 | [domain/table](domain/table/spec.md) | every other crate is written against it | FAIL, 7 blocking (bead .172.2); fix bead .173.3 | .174.1 | Queued | |
| 2 | [domain/operators](domain/operators/spec.md) | largest and most rewritten; most of the CPU | FAIL, 12 blocking (bead .172.6); fix bead .173.5 | .174.2 | Queued | |
| 3 | [application/execute](application/execute/spec.md) | the per-file driver | FAIL, 13 blocking (bead .172.11); fix bead .173.6 | .174.3 | FAIL | Five blocking findings; 12 of the first review's 13 are fixed. A worker binds every rule of the call, where the code binds only the rules its own files select. One set of worker buffers serves every language, so two languages' plans would read each other's first-ask records. The pages say nothing is filled up front, but the code fills some relations before the second screen, and that decides whether a rule is published as screen-certified (an answer can change). A file's demand is recomputed per file where the code reuses it per rule selection. Decision 2 reverses decisions other pages still hold. |
| 4 | [outbound/language](outbound/language/spec.md) | the one contract nine languages implement | FAIL, 11 blocking (bead .172.13); fix bead .173.7 | .174.4 | FAIL | Three blocking findings; all 11 of the first review's are fixed. Most of the contract fits the moved code, the engine's callers and the other listings. One mechanism change is not agreed: two catalog relations (indent-region, mention) are moved onto the named-relation path, where the code fills them through the catalog fill; the Ruff suppression fragment that 401 pack files use reads one of them, and a measured gain rests on it. The nine languages cannot get two names they need from this crate's re-exports. One done-when test cannot see a measuring point it must see. |
| 5 | [outbound/store](outbound/store/spec.md) | the only crate that lays cells out; peak memory | FAIL, 6 blocking (bead .172.14); fix bead .173.4 | .174.5 | FAIL | Twelve blocking findings; five of the first review's six are fixed and the sixth in part. Three would not build: a stored packed form nothing builds, two helpers brought back with no caller, and an index and a key that operators, tree and execute also need but cannot import from the store. Four change how a population is read against the code: postings built per population where the code shares them per block, a keyed probe that loses the stop at the first match, a search of every file's piece where the code indexes the whole table once, and a rule for keyed reads worded so that rows would be missed and findings change. One copy is added where the code reads in place. Three leave the builder to choose or cannot be tested. |
| 6 | [domain/programs](domain/programs/spec.md) | start-up and the shared prepared plan | not reviewed | .174.6 | FAIL | Nine blocking findings. The load half follows the code's admission. The bind half does not fit: the cross-file run has no plan to run, because the prepared set no longer answers a rule's own plan; no crate moves the crossings code; bind is not handed the host tables, the project layout or the worker's run, so every project-scope relation would be refused and an answer would change; one listed read has nothing to build it from; a refusal type cannot compile against plan's and ryoql's listings; bind has no answer when prepare fails for a whole program; bind passes the worker's dictionary on, which the pattern forbids; the pages disagree on who moves the admission code; three tests cannot pass through this crate. |
| 7 | [domain/plan](domain/plan/spec.md) | lowering and the file or cross-file cut | not reviewed | .174.7 | FAIL | Ten blocking findings. No crate cycle with ryoql. The moved code cannot work through three parts of the contract: the cut is handed none of the four inputs it needs; part of the node-demand code is moved by no crate; and the merged program cannot declare each input with its shape. The two swappable parts cannot be swapped from outside the crate. Three mechanism changes are not agreed: equal steps merged by a different key, typed checks added to every lint load where the code runs them only on a refused rule, and a new cache in the kind check. The refusal table, check order and list of changed answers the builder is pointed to were on a page since deleted. One requirement is missing and one field would not compile. |
| 8 | [application/screen](application/screen/spec.md) | skips rules that cannot match; large CPU gain | not reviewed | .174.8 | Queued | |
| 9 | [application/project](application/project/spec.md) | the cross-file phase; the memory gains | not reviewed | .174.9 | Queued | |
| 10 | [inbound/lint](inbound/lint/spec.md) | requests in, reports out | not reviewed | .174.10 | Queued | |
| 11 | [edges/sdk](edges/sdk/spec.md) | the public surface | not reviewed | .174.11 | Queued | |
| 12 | [benchmarks](benchmarks/spec.md) | the gate that proves the build | not reviewed | .174.12 | Queued | |
| 13 | [domain/ryoql](domain/ryoql/spec.md) | the query language | not reviewed | .174.13 | Queued | |
| 14 | [languages](languages/spec.md) | the nine language crates | not reviewed | .174.14 | Queued | |
| 15 | [domain/relations](domain/relations/spec.md) | the catalog of tables | not reviewed | .174.15 | Queued | |
| 16 | [domain/tree](domain/tree/spec.md) | the syntax tree of one file | not reviewed | .174.16 | Queued | |
| 17 | [domain/symbols](domain/symbols/spec.md) | the run's text dictionary | not reviewed | .174.17 | Queued | |
| 18 | [outbound/cache](outbound/cache/spec.md) | what is kept between runs | not reviewed | .174.18 | Queued | |
| 19 | [outbound/corpus](outbound/corpus/spec.md) | the files a request covers | not reviewed | .174.19 | Queued | |
| 20 | [outbound/scheduler](outbound/scheduler/spec.md) | jobs on workers | not reviewed | .174.20 | Queued | |
| 21 | [domain/measure](domain/measure/spec.md) | the measuring trait every service takes | not reviewed | .174.21 | Queued | |
| 22 | [outbound/profile](outbound/profile/spec.md) | the real measuring tools | not reviewed | .174.22 | Queued | |
| 23 | [inbound/validate](inbound/validate/spec.md) | is this query valid | not reviewed | .174.23 | Queued | |
| 24 | [edges/cli](edges/cli/spec.md) | the `ryo` program | not reviewed | .174.24 | Queued | |
