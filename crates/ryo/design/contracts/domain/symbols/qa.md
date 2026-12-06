# QA: domain/symbols

Current verdict: **PASS (ruled)**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.4`.

Reviewer items not counted, by the coordinator's ruling:

- a probe asserting what its own local mock returns uses no other crate's test code (D8 is met).

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | PASS |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/symbols.md` of the evidence repository (lines re-checked since are in the table above).

## Performance evidence and gates

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 21: a text predicate's answer reused per interned text (57.226 -> 36.237 CPU-s) | the worker's seeded `Dictionary` | `TextId` dense from zero, one text one id in a dictionary never cleared (the answer pages index `id / 512`) |
| row 22: symbol tests bound once per distinct text (set-ups 557,238 -> 24,973; regex calls 325.3 M -> 8.7 M) | the same | the same property of `TextId` |
| row 39: a text cell becomes a run number through the word cache (django 16.29 -> 13.93 CPU-s; native_get 229.2 M -> 12.5 M calls) | post-fill snapshot per qualifying relation; store applies the shared read thresholds | `intern::service::base`, `lookup::service::same` with `BodyMatch`, `Lookup::count`/`text`, `Intern::intern` |
| row 13 (upgrades.md §4) | execute seeds call words from Programs, binds once per target and compatible load (including unclaimed), prepares screens with that interner and freezes before spread | each worker copies the frozen slots with seeded; literal ids stay valid |

| Mechanism it must not change | Why |
|---|---|
| M12: each worker's dictionary seeded with the declared words, words past the prefix re-interned by the coordinator in path order | build 139's run dictionary; rows 21 and 22 rely on it |
| M13: two dictionaries, a file's words translated through a slot snapshot with threshold-based materialization | carries row 39 |
| M2: the answers' words are build 139's `answer::Words`, now `ryo_execute::AnswerWords` (application/execute; execute decision 20), carried beside each answer's rows; the store's `AnswerRows` holds cells only | row 19's retained rows figure depends on it |
| Shared prepared set (upgrades.md §4) | fastapi six-shard bindings 2,472 to 412; six/one shard Ir within its fresh shard-specific NF; ten-worker prep 1.637 to 0.351 CPU-s. Requirement programs equal at one and ten workers. |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_symbols` (G1) | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less when the crate is at least 1% of the total; otherwise judged inside the total |
| program total instructions (G1) | the same five workloads | +0.2% or less |
| allocator calls (G3) | build 139's count per workload | +0.5% or less |
| one-worker CPU, ten-worker wall, peak heap at one and ten workers | brief.md section 2 table (e.g. fastapi 1.990 CPU-s NF 1.67%, 807.1 ms NF 3.95%) | `median(new) <= median(b139) x (1 + NF)` |
| §4 shared preparation | fastapi six-shard bindings 2,472; ten-worker prep 1.637 CPU-s | 412 bindings, prep 0.351 CPU-s, six/one Ir within its shard-specific NF; see upgrades.md §4.4 for ten-worker wall, CPU and heap |
| findings | the 12 workloads of `short-check.sh` | identical |

After fill, the first nonempty symbol column bind in a slot snapshots the current translation. Execute refreshes
base ids on identity change, extends own ids from base count plus cached length, and clears the own prefix between
files. Preserve reserved mappings and earlier relation snapshots. Empty and nonsymbol fills do no word interning.
Translate every in-range file ID by spelling into this worker's run, using text on the checked u32 ID.
Resolve a raw slot cell through its captured prefix first, then the separate reserved map for representable IDs,
then the absent run ID. On coordinator transfer, consult the seeded source identity map before spelling and memoize
ordinary misses per source world.
Store owns sparse reads and column installation. Symbols supplies the lookup and interning operations.
Enter RenderRows::render once per step with an ordered request iterator and fallible sink. Inside that call,
the concrete provider renders each reached row, translates Rendered by file spelling into the worker run and emits
before the next poll. Skips issue no request. NotApplicable emits no row. Provider or sink failure stops at the
first error with prior assignments and output intact. The joined render path has one call per step and zero per-row
output-buffer allocations with warmed caller output at N and 4N. Symbols tests intern_all directly with local inputs
and a local recording sink, checking duplicate IDs, emission order and the assigned prefix on failure.
File and run words use TextId (u32). On an ordinary hit return the existing ID before checking capacity.
For a new slot, check the combined base-plus-own length before changing bytes, offsets or membership.
Old length u32::MAX succeeds. At 2^32, ordinary insertion panics via expect("word ID") and reserve via
expect("word id"). TextCount is u64 so it can express the exclusive end 2^32.

At 2a207464c, facts/service.rs:15–28 stores a u64 file code, and :283 saturates the relation Symbol at u32::MAX.
Executor finish.rs:360–369 casts the ordinary slot index to u32. Only reserved insertion checks it
(reader.rs:34,39). U6 applies the selected packed interner's checked ordinary insertion
(b4210de05c, vec/finish.rs:466–475) to both file and run words.
