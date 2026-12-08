# QA: domain/symbols

Verdict for the 4 December review: **PASS (ruled)**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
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
| row 13 (upgrades.md §4) | execute seeds call words from Programs, binds once per target and compatible load (including unclaimed), prepares screens with that interner and freezes before spread | each worker shares the frozen slots with seeded; literal ids stay valid |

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

## 7 December 2026 · generic replay and dictionary contracts

**Symbols package evidence recorded; caller and engine checks remain open.** Published revision `f0ac2bd838`
establishes the package baseline. The local assembly `2840e2bd41` generalizes the two development-only replay cases. The interim restack at
`1313984ef4` incorporates the table compact-storage correction.
The stack integrator ran the package, API and replay gates. See the [common review rubric](../../REVIEW-CHECKLIST.md#accepted-feedback-review).

| ID | Result for this round | Deciding evidence or outstanding work |
| --- | --- | --- |
| QA1 | Production ownership verified. | Interning and lookup services own dictionary operations. The only normal dependencies are hashbrown and rustc-hash. The new instruments dependency is development-only; the package has no production Ryo or instrumentation edge. See the [package manifest](../../../../crates/domain/idiomatic-sh-ryo-symbols/Cargo.toml). |
| QA2 | Replay injection verified. | The two cases implement `ReplayCase<I: Instruments>` and the runner supplies the kit. The pure dictionary operations take their own inputs. Both real cases passed under both runner kits. Symbols emits no production point; these four runs verify compatibility and identical output. |
| QA3 | Existing contract reproduced; decision open. | `Lookup::find` distinguishes a hit from a miss. `Lookup::text` returns empty bytes for both a valid empty spelling and an out-of-range ID. Bead `ryo-cd61` belongs to the .12 screen and .13 execute consumer work orders. The screen fit already holds a text ID, and the execute translator iterates IDs below count. Existing file reads promise empty bytes past the end; preserve that signed API. Before joining either caller, exercise a valid empty spelling and an invalid ID through its entry point and record the owning caller’s required outcome. See [screen](../../application/screen/tests/fit.rs) and [execute](../../application/execute/tests/fit.rs). |
| QA4 | Package surface and placement passed. | The signed rustdoc comparison matched the [contract listing](api.txt); the generic change affects development code. The signed API checker compares declarations in the listing; comments and historical migration rows are outside that count. The current domain layout and native suite inventory checks passed. |
| QA5 | Real package and external clients passed. | The earlier joined revision ran 24 symbols unit tests, four contracts, one isolated allocation case, three external Cargo fit cases and two doctests. Independent Django answers covered 11,075 intern calls and 1,218 lookups. The interim restack repeated all four case/kit combinations and three timed samples of each operation with manifest SHA-256 `bbbd499dde5b7f88634c9ea84b818a3cdc5a2a363254ee9bad2a8b037b1de92b`. |
| QA6 | Isolated replay and earlier growth evidence available; join pending. | The [default-bench receipt](https://github.com/idiomatic-sh/idiomatic/pull/76#issuecomment-7467124907) covers both Django cases and 16 growth subjects. Use the [snapshot review disposition](https://github.com/idiomatic-sh/idiomatic/pull/76#issuecomment-7451042478) for retained snapshots, sharing and their stated complexity bounds. Final program attribution and accepted budgets remain with .26/.27. |
| QA7 | The joined workspace passed on the source-stream parent. | Locked offline build, all-target/all-feature strict Clippy, tests, formatting, Cargo deny/machete, signed rustdoc and all four native scopes passed on `a109d4879e`. The checked-in consumer fit ran all three named external cases. |
| QA8 | The restack and independent dictionary replay are verified. | Both Django cases ran three metered samples and verified with both Off and RecordingKit. All 16 growth subjects ran. The parent’s staged native worker and signed caller received focused Opus review. [Symbols receipt](https://github.com/idiomatic-sh/idiomatic/pull/76#issuecomment-7489485386) and [parent review disposition](https://github.com/idiomatic-sh/idiomatic/pull/75#issuecomment-7489484832). |

From `crates/ryo`, run `cargo test --locked --manifest-path tmp/Cargo.toml -p idiomatic-sh-ryo-symbols`.
The same package’s `cargo bench --locked --manifest-path tmp/Cargo.toml -p idiomatic-sh-ryo-symbols
--bench performance -- --samples 3` selects the real Django cases. The [build notes](build-notes.md) record the
fixture, growth measurements and comparison conditions.

## Independent review follow-up

The [fresh package review](https://github.com/idiomatic-sh/idiomatic/pull/76#issuecomment-7492509682) identified a gap between the single-worker Django hit replay and the snapshot guarantees. The new named [sibling case](../../../../crates/domain/idiomatic-sh-ryo-symbols/tests/suites/intern/contract.rs) uses the frozen input and observed IDs to derive 431 first-insert misses per worker. It checks existing frozen views after the siblings mutate. The updated package includes five contracts. Its recorded intern replay verifies every spelling after stopping its timer. The two kit types exercise the same production operation, which emits no points.

At .26 the integration owner must attribute the bytes retained by metadata pages and shared spelling segments while snapshots live, the first write or clear after sharing, and which sibling pays to split a page under actual worker scheduling. Compare retained bytes, peak heap and allocator calls for those lifetimes against build 139 on the prescribed corpus at .27 (G2/G3). The package zero-allocation result applies to a warmed **unshared** dictionary after clear. The package’s retained-run and pointer-identity cases independently verify structural sharing. The existing joined-build check now runs the [reference comparison and target qualification](build-notes.md#compare-package-growth-in-one-session) after the ordinary replay. Numeric baselines can be accepted only after demonstrating the corresponding target.


In one unchanged-code control, `layer` got faster at N while the 4N observations still overlapped. The resulting growth percentages separated (candidate ≥ −12.54%, reference ≤ −15.19%). The comparison reports that pattern as inconclusive. A sustained absolute cost increase at either input size still fails. The control and its measurements are recorded in the PR review receipt.

### Snapshot qualification

The mandatory joined check at `a899993078` returned 1. Ten of 16 symbols subjects demonstrated the target, five were inconclusive, and `retained_shares` missed in both seven-pair blocks. Its median time per completed step rose 6.46–10.88% in the first block and 5.45–8.75% in confirmation from 256 to 1,024 retained views. The relative comparison reported zero regressions. This blocks package acceptance and leaves the initial numerical baseline open. See the [allocation and work counts](build-notes.md#retained-snapshot-diagnosis) and the [mutable spelling lookup comparison](build-notes.md#mutable-spelling-lookup).

## Named replay verdicts

The default run exercised both captured Django operations for three samples each, then collected both sizes for all sixteen Divan subjects. A temporary control replaced the first expected intern ID. All three assigned-ID checks failed, all three spelling round-trips passed, the lookup case and both growth sizes still ran, and the command exited 1. The production code and checked-in capture were unchanged in that control. Paired growth qualification remains a separate requirement.

### Fragmented index follow-up

On the original Django fixture, the package comparison for `2695e12910` recorded zero reference
regressions, zero confirmed target misses and four inconclusive subjects (`count`, `find`, `text`
and `same`). The comparator exited 1. `retained_shares`, `single_child_layers` and
`shared_seed_workers` met their directional checks in both blocks. No numerical baseline was
seeded. The package tests covered full-hash collision resolution, concurrent and nested forks,
reserved IDs and release of future spelling bytes. The integration owner still owes end-to-end
resource and output checks at .26–.27. [Measurements](build-notes.md#fragmented-snapshot-index)

### 7 December 2026 · retained and sibling snapshots

The package exposes the same signed dictionary API. Its derived Django replay compares two sibling workers and their frozen views against the capture’s expected spelling IDs. Seven independent assertions cover sibling membership, assigned IDs, spelling reads, snapshot limits, snapshot membership, snapshot spellings and first insertions. In an isolated fault injection, three requirements failed, unrelated checks kept running and the command returned 1. Both original Django cases remain in the default invocation.

Under the then-current 0% limit, revision `48de93b36a` qualified thirteen of sixteen performance subjects. The former confirmed misses for retained snapshots and sequential child layers met their target in both timing blocks. That run left `count`, `find` and `text` unqualified and established no numerical baseline. The prepared shared seed consumes more bytes before fan-out and some batched workloads perform more allocations, even when their total live bytes decrease. [Timing and allocator results](build-notes.md#current-package-qualification-and-retained-memory)

Re-evaluating the same 224 measurements from `48de93b36a` under the 2% limit qualifies fourteen of sixteen operations. Only `text` changes, from 9/14 to 14/14 within the limit (maximum +0.889%). `count` remains inconclusive at 13/14 (maximum +7.525%) and `find` at 6/14 (maximum +18.773%). All 48 original frozen-reference checks passed. This reclassification uses the original timings.

The first fresh registered comparison with the 2% rule used candidate `b44dc142c7` and frozen reference `27a235135b`. Twelve of sixteen operations qualified. Four had observations on both sides of the inclusive limit: `count` (12/14 within it), `find` (4/14), `text` (13/14) and `same` (13/14). Each retained-snapshot operation qualified. All 48 frozen-reference requirements passed. The command exited 1, with zero confirmed target misses and four inconclusive targets. The earlier 14/16 reclassification above used a different set of timings. This fresh result leaves package acceptance open.

## 8 December 2026 · lookup and growth on live dictionary entries

The registered local comparison at `dc41a9ae4b` passed all 16 scaling checks and all 48 frozen comparisons. Every operation met the approved 2% limit in all 14 observations. Before the capacity fix, both ordinary and bulk interning lost to the frozen implementation at 1,024 words and on their corresponding growth comparisons. The new index avoids a resize at which the compact representation would allocate capacity beyond its addressable ID range. Removing just that condition fails the regression test.

All source inputs, comparison limits and reference identities remain the ones specified in the package contract. The [dictionary build notes](build-notes.md) record heap, restoration and fork results for the real captured inputs, including the additional memory in the large-tail workload. The package comparison establishes no whole-engine timing or heap baseline.

### Registered package run with the native Divan caller verified

The local package comparison of `aa35fa064f` against `27a235135b` passed 63 of 64 requirements on isolated CPU 9. All 48 frozen comparisons passed. Fifteen operations met the 2% per-element scaling limit in all 14 observations. The cost of constructing a worker with `layer` met that limit in 9 of 14, with growth ranging from −3.44% to +6.42% in the first block and −10.50% to +8.16% in the second. The command exited 1 and package qualification remains open. The preceding revision `189190e66d` also left only `layer` inconclusive.

The 55 package tests include public reads after clearing a populated worker and resuming a seeded worker. Both captured Django operations and the derived sibling-history case passed all 60 replay assertions over three samples each. The signed API check, strict Clippy and native placement check passed. Two independent read-only Claude Code Opus reviews covered publication, fork boundaries and overflow. The second review verified the extra public read assertions and recorded no outstanding findings. [Dictionary build notes](build-notes.md)

### All local symbols requirements passed

On 8 December 2026, the registered comparison of `d9cc1d3427ac` against `27a235135b` passed **64 of 64** performance requirements on isolated CPU 9. All 48 frozen comparisons passed, and all 16 operations met the existing 2% scaling limit on all 14 observations. For `layer`, cost per worker decreased by 1.90–2.66% in the first block and 1.02–2.41% in the second. The new 32-byte worker shares a retained view with its writable spelling segment. On an ordinary write, the owner checks whether it can update that segment in place once. The [measured publication and allocation costs](build-notes.md) cover both the faster worker creation and the additional cost of repeatedly sharing from the same writer. The package established no stored Asymptote BMF or whole-engine baseline.

All 57 Rust tests passed, including four concurrent readers sharing the same writer, reuse on clear, first writes, normal drop and unwinding. Three Django cases completed 60 oracle checks over nine replay samples. Two independent read-only Claude Code Opus reviews traced the publication lifetime. The final review asked for an explicit price for the first write after a share. Keeping or dropping the external reader gave the same four allocator calls in both versions. Removing the destructor makes the lifecycle test report a retained suffix. The signed API includes Rust’s destructor and the generated external client compiles. Removing only its implementation from a copy of the actual rustdoc artifact fails the signed API check. All scoped workspace checks and strict lints passed.
