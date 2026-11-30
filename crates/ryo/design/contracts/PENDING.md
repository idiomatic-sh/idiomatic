# What the owner still decides (29 Nov)

Answer "all picks" or name the numbers to change. Each pick is my recommendation; detail is on the crate's summary.md.

DECIDED (owner, 29 Nov: "sure whatever those look fine"): every pick below is accepted.

| # | Crate | Question | My pick |
|---|---|---|---|
| 1 | PATTERN.md | Within one call, may the dictionary and the writers be lent to a callee? | Yes, lent within the call, never kept |
| 2 | all | Oversized moved files | Split into crate-private concepts |
| 3 | checklist A2 | One method per use case? | Several methods per use case allowed; A2 reworded |
| 4 | project / store | Where the cross-file population cells live | In the store |
| 5 | cache | Who declares keeps/read/keep | The cache declares one port; lint uses it directly |
| 6 | store | The word-map call | Kept as the store's one call |
| 7 | benchmarks / sdk | Profile lines | Returned by lint; the SDK writes them [changed: PROFILING 29 Nov: O2: the dormant ledger is replaced by the instruments kit's points (the owner's design "B" with one injected kit, domain/measure); no ledger lines exist to return, so `lint` answers its reports and the SDK prints the kit's METER rows instead] |
| 8 | symbols | Layout | One buffer |
| 9 | lint | Rows/columns words in its listing | Kept (they are lint's report words) |
| 10 | sdk / cli | Entry form | SDK plain functions; `languages.rs` folded into `linter`; cli spec 0.14.0 |
| 11 | tests | The test kit | Allowed as the one exception [changed: KIT-CELLS 30 Nov: owner "no exceptcion": no exception at all; the kit holds no cells (below)] |
| 12 | benchmarks | Profile adapter | As main had it |
| 13 | gate | Noise floor from the full spread of three passes, or from the medians | Medians |
| 14 | programs / lint | "One admission" (requests checked once, not twice) | A later perf iteration: out of the drafts; start-up held at build 139 |

Then: the owner audits the 22 summary.md pages (sheet beads .3 to .24 close on that) and lifts the build-139 freeze.

APPLIED 29 Nov (bead ryo-fmx3.1.13.23.4): every pick is on the sheets, summaries, work orders and listings, tagged `[changed: PICKS 29 Nov: ..]`; each crate's decision reads "Accepted 29 Nov (owner: "sure whatever those look fine")"; DECISIONS.md has 0 open. Two picks changed after the owner's later words: operators 5.10 (pick 1's store half) has no exemption ("that should be DI'd in": `FileBuffers::store` is pub(crate); the buffers do the store's work), and pick 11 is option (b) ("more types should make you move faster": every kit type named). reconcile.md section 5 has the checks.

CHANGED 30 Nov, pick 11 (owner, on the kit's `Collect` holding cells copied out of a table as `CollectedWord(u64)`, which `no-cell-copies` cannot see: "no exceptcion") [changed: KIT-CELLS 30 Nov: owner "no exceptcion"]: the kit writes what a language fills through ryo_table's fixture `CountingStore` (as the relations item tests do) and reads it back through `TableRead`; `CollectedWord`, `CollectedRow`, `Collect::rows`, `Collect::count` and the kit's `words` list go. On outbound/language (api.txt, sheet decision 11, summary, moves, tests, brief), languages (sheet 5v, python `file_rows_test.rs` moves and tests rows) and tm-entries.md 6a. The pick 11 text above is kept as it was decided.
