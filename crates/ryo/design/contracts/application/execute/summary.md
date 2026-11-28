# execute: one page

**What it does.** Takes one source file and the rules already prepared for it, runs the rules that could match, and
hands back that file's findings in one go.

**Where that code is today.** Mostly one function, `visit` in the executor (`check_session.rs`): 790 lines, 17
parameters. It also prepares rules, screens them, writes cross-file state and reads files from disk. In the new crate
`execute` keeps only "run one file"; the rest goes to the crates that own it.

**What other crates call.** Three calls, used by `lint` on each worker:

| Call | When | What it does |
|---|---|---|
| `open` | once per worker | sets up that worker's scratch space from the shared, already-prepared rules |
| `scan` | once per file | screens the file, runs the surviving rules, returns the file's findings and what it hands to the cross-file phase |
| `close` | once per worker, at the end | gives the worker's memory pool back |

**What changes from today**
- Rules are prepared once for all workers, not again by every worker. On ten cores that took fastapi from 3.62 to
  1.38 CPU-seconds when it was tried on a parked branch.
- Findings come back once per file, not once per found row.
- It no longer reads files from disk (that's `corpus`) or writes cross-file state (that's `project`).

**Speed it must keep.** One parse per file, one fill of each fact per file, steps shared between rules made once per
file, memory released on the worker that used it. Each is listed with its measurement on the full sheet, section 7.

**Your decisions** (my pick in bold)
1. Should `execute` ask the language for the file itself, or be handed a file the language already opened?
   **It asks**: that keeps "one file" in one crate.
2. Who gives a file its share of the cross-file data? **`project`, through a small interface `execute` defines**, so
   one crate builds that data once.
3. Findings stay as tables in the worker's memory pool, not a separate packed format. **Yes**, checked against
   today's memory figures at the build.
4. Main's per-step counting interface (`ObserverPort`, nothing reads it on the perf branch): **drop the per-step
   part, keep per-file counts.**
5. Crates in the same layer may import each other when there's no loop (`execute` calls `screen`; `project` reads
   `execute`'s output). **Allow it**, and write it into the plan's import rules.
6. How the worker's memory pool is shared between running a rule and filling facts. **One pool, lent back and forth**:
   two pools would split the memory budget.

**Not finished.** Nothing here is measured yet except the table contract it relies on (it passed). The full detail
for a builder is `sheet.md` (730 lines) and `api.txt` (169); you don't need to read those to decide.
