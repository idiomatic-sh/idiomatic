# The rebuild plan: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23 | The contract work: the operator contract restored as what the one engine is held to | open |
| ryo-fmx3.1.13.23.4 | One contract sheet per crate (main against the perf branch), then a work order each | open |
| ryo-fmx3.1.13.23.5 | The build of the new tree to the agreed contracts | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Ryo is rebuilt by rip and replace: every crate gets an agreed contract (its sheet, its exact public listing `api.txt`,
and a work order), and then one build moves today's code behind those contracts in a single new tree. This page states
where everything is, the hard rules, what the contract set contains and how it is checked, the target tree and its
import rules, and the facts about the code that the contracts were drawn from. How the build runs is in BUILD.md.

## 2. Scope

| In | Out |
|---|---|
| Places, revisions, rules, the contract set, the tree, the import directions, the facts measured about the code | The build's steps and gate (BUILD.md); each crate's contract (its spec, sheet and listing) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Main | The live release (0.2.0), commit `f4ae3bd802`. |
| Build 139, the tip, the trunk | The latest perf branch, commit `2a207464c` on `claude/tm-one-path`; frozen, and the reference every new crate must match or beat. |
| Build 133 | Commit `f0219b3b3`, kept for code that exists on neither main nor the tip. |
| Sheet | A crate's `sheet.md`: its contract and the evidence for it. |
| Listing | A crate's `api.txt`: its exact drafted public interface. |
| Work order | A crate's `brief.md`, `moves.tsv` and `tests.tsv`: what a builder does, with nothing left to settle. |
| Ledger | `ledger.tsv`: every trait declaration at main and the tip, each with the sheet that carries it and its fate. |
| Bar table | The gate's cells per workload: total CPU, ten-worker wall, peak, warm rerun, one edit, start-up, store size. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: this page covers every crate. | None. | The PM, every scoper, builder and reviewer | n/a |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

None.

## 6. Requirements

Other pages cite "PLAN section N": section N is subsection 6.N below. "PLAN Appendix A sections 1 and 2" is 6.4.

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PLAN-01 | The product repository MUST be read only through git at a fixed revision; the contract work checks nothing out, builds nothing and pushes nothing there. | Review |
| REQ-PLAN-02 | Build 139 MUST stay frozen and untouched until the new tree passes its gate. | BUILD.md step 5 |
| REQ-PLAN-03 | Every crate MUST have a spec, a listing and a work order on one template. | `python3 checks/templates.py --strict` |
| REQ-PLAN-04 | Every trait declaration at main and the tip MUST have a row in the ledger with a sheet and a fate. | `python3 checks/check-ledger.py` |
| REQ-PLAN-05 | Every landed performance gain MUST map to the crate that carries it and the measurement that proves it, and every benchmark to its home and its way of staying runnable; a gain or a benchmark with no line is a finding. | `perf-gains.tsv`; the benchmarks spec |
| REQ-PLAN-06 | Every import MUST follow the directions of 6.4. | `python3 checks/check-graph.py`; Tastemaker `layer-order` |

### 6.3 Places, revisions and hard rules

| What | Where |
|---|---|
| the product repository (READ ONLY, through git) | `/workspaces/idiomatic-public-benchmark`; remote `origin` = github.com/idiomatic-sh/idiomatic.git |
| the evidence repository (all records and outputs) | `/workspaces/ryo-poc-evidence/next`; pushed to the internal repository, branch `claude/subsecond-evidence` |
| the running record of the owner's words | `/workspaces/ryo-poc-evidence/next/engine/STATE.md` (very large: grep it, append to it) |
| the workshop's decision log | `/workspaces/ryo-poc-evidence/next/build/ports/stage2/CRATES-AND-CONTRACTS.md` (later entries supersede earlier) |
| earlier signature notes (crate names in them are out of date, signatures are real) | `.../stage2/CONTRACT-SHEETS.md`, `.../stage2/ARCHITECTURE-WAY-BACK.md` |
| beads | run from `/workspaces/idiomatic`: `( cd /workspaces/idiomatic && bd ... )` |
| the owner's standing decisions (one file each; index `MEMORY.md`) | `/home/vscode/.claude/projects/-workspaces-idiomatic/memory/`; read `active-agreement.md` first |
| four mapping readers' findings, not in the evidence repository | `/home/vscode/.claude/plans/squishy-sniffing-fountain-agent-{ae305620653f14e30, aae4489ee78b91222, a168833d335a31ac4, a9d18d37dbf5c4d19}.md` (the executor; the dissolved crates; the kept crates; build 133) |
| the session transcript (holds the other readers' reports in full) | `/home/vscode/.claude/projects/-workspaces-idiomatic/3d52d4bd-d543-48d6-87bb-d5a9b9b3e779.jsonl` |
| built programs of build 139 kept for comparisons | `/workspaces/idiomatic-target/ryo-redo-ts/landing-13x/` |
| gate and measuring tools | `/workspaces/ryo-poc-evidence/next/build/ports/{short-check.sh, wait-timing-window.sh, landing/landing-gate.sh}`, `build/tm-int/scripts/window-nine.sh`, `build/one-engine/scripts/{price.py, price-root-split.py, three-scores.py}`, `build/ports/stage2/gates.tsv` |

Revisions and branches (all in the product repository):

| Name | Commit | What it is |
|---|---|---|
| main | `f4ae3bd802` | live: release 0.2.0. Never touched by this work. |
| where the perf branch left main | `f4a32acb56` | main has 5 later commits (558 files) the perf branch lacks |
| the perf tip, "the trunk", build 139 | `2a207464c` | branch `claude/tm-one-path`; FROZEN; 1,930 commits ahead of main |
| build 138 | `937d3808c` | |
| end of stage 1, build 137 | `3a43c33fb` | kept branch `claude/keep/build-137-end-of-stage-1` |
| build 133 | `f0219b3b3` | kept branch `claude/keep/build-133-architecture`: the designed crates whole, the fast engine beside them in the benchmarks only (the SDK did not name the executor) |
| scheduler port, parked | `d2502dca4` | branch `claude/wayback-u1-scheduler-port`: the engine's jobs through `SchedulerPort` (13 files) |
| language handles, stopped | `72592653c3` | branch `claude/wayback-u2-language-connection`, local only, not pushed |
| stage 2 batch 3, never gated | `4f6a4bcc58` | branches `claude/s2-batch-3`, `claude/s2-relations-restore` |
| "kept cache findings only" | `ba657e79b` | branch `claude/kept-cache-findings-only`; merge base with the tip `043698327d`; its store is NOT smaller than the tip's |
| many-workers sharing, parked | `b4210de05c`, `fae1469dd7`, `89d13a19ee` | found on no named branch |

Hard rules for the main session:

1. A guard blocks any Bash text that looks like a Cargo invocation, and pattern-matching process kills. No `rm` with a
   glob. No foreground `sleep` (use `python3 -c "import time; time.sleep(n)"`). Stop processes only by exact pid.
2. Never `cd` in the main session: use `git -C <path>`, absolute paths, and a subshell for bd.
3. In zsh write `"${REV}:path"`, never `$REV:path` (the `:c`, `:t` modifiers corrupt it).
4. Read the product repository only with `git -C ... show|grep|ls-tree|log|diff` at a fixed revision. No checkout.
5. Evidence pushes: from `/workspaces/ryo-poc-evidence/next`, `git add <explicit files>` (never a folder; `*.tsv` is
   ignored, use `git add -f <file>`), commit with the attribution trailer, then `git push -q
   https://github.com/idiomatic-sh/idiomatic-internal.git main:claude/subsecond-evidence`, with the output of `git
   commit` redirected.
6. Product remote: only `claude/*` branch names are pushed; never a pull request to main, never a force-push, never
   main. `git push` operands are literal branch names.
7. The owner's name, email and project name never go to outside services.
8. Timestamps come from `date -u`, never from memory.
9. Agents are Claude Sonnet; the main session orchestrates only. A bead exists before work is delegated. Parallel agents
   get separate output folders. `bd` notes are added with `--append-notes`, never `--notes`.
10. A read-only agent is told: no file writes except its named outputs.
11. Every reply after a compaction says the session was compacted and what is being worked on.

Other beads: stage 3 epic `ryo-fmx3.1.16`; stage 4 epic `ryo-fmx3.1.17`; the measurement tool `ryo-ffn1`; the kept-store
defect `ryo-fmx3.1.11.14`; the double admission `ryo-fmx3.1.13.19`.

### 6.4 The tree and the import directions

```text
crates/ryo/crates
├── domain                       pure logic; imports only domain
│   ├── idiomatic-sh-ryo-measure      the measuring trait every service takes
│   ├── idiomatic-sh-ryo-table        what a table is: columns, kinds, rows, cells
│   ├── idiomatic-sh-ryo-tree         the syntax tree of one file
│   ├── idiomatic-sh-ryo-symbols      the run's text dictionary: each distinct text is one number
│   ├── idiomatic-sh-ryo-relations    the catalog of tables
│   ├── idiomatic-sh-ryo-operators    what each operator means
│   ├── idiomatic-sh-ryo-ryoql        query text -> checked query
│   ├── idiomatic-sh-ryo-plan         checked queries -> one plan
│   └── idiomatic-sh-ryo-programs     a request's rules prepared to run: one frozen set shared by every worker
├── application                  operations over domain and outbound
│   ├── idiomatic-sh-ryo-screen       which programs can produce a row in a file
│   ├── idiomatic-sh-ryo-execute      one file: screen, run what survives, hand answers up
│   └── idiomatic-sh-ryo-cross_file   the cross-file phase (folder application/project)
├── outbound                     what touches the outside world or plugs in
│   ├── idiomatic-sh-ryo-language     the contract a language implements
│   ├── idiomatic-sh-ryo-store        the tables during a run: the one place a layout exists
│   ├── idiomatic-sh-ryo-cache        what is kept between runs
│   ├── idiomatic-sh-ryo-corpus       the set of files a request covers
│   ├── idiomatic-sh-ryo-scheduler    running jobs on workers
│   └── idiomatic-sh-ryo-profile      the real measuring tools (no default build links it)
├── languages                    one crate per language (nine)
├── inbound                      what the product does
│   ├── idiomatic-sh-ryo-lint         requests in, reports out
│   └── idiomatic-sh-ryo-validate     is this query valid
└── edges
    ├── idiomatic-sh-ryo-sdk
    └── idiomatic-sh-ryo              the command line
tools/ (top of the repository)  lints, benchmark, benchmark_contracts, profile_tools (unpublished)
```

Each crate folder carries its full package name (`idiomatic-sh-ryo-<name>`, underscores inside a name). Domain crates
are concepts only; the others are nu-hex inside (PATTERN.md 6.4). There is no `describe` crate: the SDK's
`query::describe`, `operator::{list, describe}`, `relation::{list, describe}` and the command line's `ryo operator
list|describe` and `ryo relation list|describe` are removed with their tests and benches; the folder `inbound/describe/`
stays as the record, each file headed DROPPED. Tastemaker stays on its pinned Ryo release; its `tm explain` and `tm
list` lose Ryo's listing only when it moves to the new release.

| Folder | May import |
|---|---|
| `domain` | `domain`, in the order `measure`, `table`, `symbols` < `tree` < `relations` < `operators` < `ryoql` < `plan` < `programs` |
| `outbound` | `domain`, `outbound` |
| `languages` | `outbound/language`, and through it the catalog's words |
| `application` | `domain`, `outbound`; in the order `screen` < `execute` < `project` |
| `inbound` | `application`, `domain`, `outbound`; never another `inbound` crate |
| `edges` | `inbound`, plus the factories of the crates they compose, plus re-exports of the types an inbound request or report names; never each other |

A crate may import another crate of its own folder when no loop forms: `execute` imports `screen`, `project` imports
`execute`, `corpus` imports `language`; the store does not import `scheduler`. `checks/check-graph.py` fails on any
cycle. Composition stays at the edges ("the edge owned by the sdk composes"): the worker pool, the memory probe, the
file walker, the store and the cache are built in the SDK and again in the command line, and handed in.

Enforcement, cheapest first:

1. Cargo: a forbidden direction is a missing manifest line.
2. Tastemaker's `idiomatic.arch/layer-order` (`crates/ryo/tastemaker.toml`), its sets naming the real folders.
3. Tastemaker's `edges-apart`.
4. Small rules on `Cargo.toml` written like `language-depends-on-ryo-only`: `inbound-crates-are-isolated`,
   `edges-import-inbound`, and a new version of the language rule.
5. A `crate-<name>` and `nu-hex-<name>` entry per crate.
6. New versions (never edits) of the shared definitions whose globs match a layer folder without `src/`.
7. The `sdk-api` step.

### 6.5 What the contract set contains

One sheet and one listing per crate, all on one template; a sheet for the benchmarks; an index, a ledger, a perf-gain
inventory and a review; and for each crate a work order a builder can follow with nothing left to settle. The two sides
compared are main (what is live) and build 139 (what is latest); build 133 is cited only where something existed there
and on neither side (for example the `engine` crate's load, scan and project calls). Not losing the performance gains
and the benchmarks is part of the output ("what we dont want to lose are the perf gains and the benchmarks we wrote"):
the measure of "not lost" for performance is the whole bar table against the kept build-139 images.

The sheet template, every sheet in the same order:

| # | Part | What it holds |
|---|---|---|
| 1 | Owns | one sentence; if it needs "and", the crate is wrong and the sheet says so |
| 2 | On main | where the concept lives (crate, paths, lines); its contract verbatim with `path:line`; who implements it; who calls it; its proof (test functions, scenarios, case tables); the Tastemaker entries on it |
| 3 | On the perf branch | the same items for the tip: where the code is, the interface actually called, callers, proof, lines |
| 4 | What changed between them | added, removed, changed, each with the commit or measurement that explains it; what was lost that should not have been |
| 5 | **The drafted public interface** (the centre of the sheet) | everything another crate may name, as one listing in the form of the SDK's `api.txt`: (a) the calls it offers: every use-case trait and every method; (b) the types in those calls: requests, reports and errors with their fields and variants; (c) what must be handed in: its ports; (d) how it is built: the constructor or factory an edge calls; (e) what stops being public. Beside each line its origin: main verbatim, perf verbatim, changed and how, or new. Beside the listing, the public interface as it is on main and on the perf tip, with the count of public items on each side |
| 6 | Proof it brings | which of main's tests carry over as they are, which must be restated, what is missing |
| 6a | **Perf gains it carries** | every landed performance change whose code would live in this crate (from the 48-change history), with its measured effect and its source; and the exact thing in the interface each gain depends on (for example: columns lent without a copy; steps shared between rules; work bound once when rules load), so the draft cannot design it away. Also the gains we had and lost that this crate must make room for (the shared prepared plan; the small kept store) |
| 6b | **Benchmarks that cover it** | which benchmark and measurement code exercises this crate, what internal names it reaches for today, and what it will call after the draft |
| 7 | Checks | imports only what the directions allow (list them); no layout word in a signature; how often its contract is crossed (per request, per file, per step, per cell) |
| 8 | Decisions for the owner | each with a concrete example from the code, why it matters, and what we get |
| 9 | Not checked | stated, never left out |
| 10 | **The work order** (written only once the sheet is agreed, so a builder never sees an open choice) | the builder's brief for this crate, complete on its own: (a) `moves.tsv`: every file or line range that goes into the crate: source revision and path -> destination path, and whether it changes (path only, signature, rewritten, restored from main or build 133, taken from a parked branch); and every file that is left behind, with the reason; (b) build to `api.txt`: the built crate's generated listing must equal it; (c) the drafted `Cargo.toml` dependencies: exactly what it may import; (d) `tests.tsv`: the tests that must pass, each with its source and whether it is carried as it is or restated; (e) the perf it must hold: the bar cells and the by-crate instruction count it answers for; (f) its Tastemaker entries; (g) done-when, every line checkable by a command; (h) what it must not do: add nothing that is not on the sheet, remove no contract |

**The ledger, and exactly what it counts.** Every trait declaration in Ryo's own Rust code, at main and at the perf tip,
each mapped to the sheet that carries it, or listed as "no home" with a proposed fate. "Trait declaration" means a line
matching `'^\s*pub trait '` in a `.rs` file under `crates/ryo/crates/`, `crates/ryo/cli/` or `crates/ryo/languages/`,
counted by:

```text
git -C /workspaces/idiomatic-public-benchmark grep -c -E '^\s*pub trait ' <rev> -- \
    'crates/ryo/crates/*.rs' 'crates/ryo/cli/*.rs' 'crates/ryo/languages/*.rs'
```

That gives **123 on main** (121 in the crates and the command line, 39 of them in the two benchmark crates, plus 2 in
the languages) and **96 on the perf tip** (94, of which 37 in the benchmark crates, plus 2). Build 133 has 146 in the
crates and the command line. **The second class is in the ledger too: crate-internal contracts**, a line matching
`'^\s*pub\((crate|super|in [a-z_:]+)\) trait '` in the same files (collection item traits such as `KernelsItem`, and a
crate's own outbound ports). Counted with the same command and that pattern: **38 on main, 48 on the perf tip**, 60 at
build 133. Where they are: on main 30 in the nine languages, 4 in `operators`, and 1 each in `execution_domain`,
`execution`, `core` and `benchmark`; on the tip 47 in the nine languages and 1 in `benchmark`; build 133 adds 5 in
`engine`. So the 7 on main outside the languages and the benchmark, and `engine`'s 5, exist nowhere on the tip; each has
a fate in `ledger.tsv`. The languages' own ports (each language's `SyntaxPort`, `NotesPort` and the like) are listed on
the languages sheet as unchanged. **So the ledger has 161 rows for main (123 + 38) and 144 for the perf tip (96 + 48).**
**Excluded, on purpose:** traits with no visibility keyword (`'^\s*trait '`; 19 on main, 20 on the tip): they are private
to one module, an implementation detail and not a contract between parts. Out of scope, and why a wider count differs:
the text "pub trait" anywhere under `crates/` and `tools/` gives 316 on main and 339 on the tip, because it also counts
Tastemaker (30 and 75 declarations), Asymptote (18), `tools/` (63), 25 lines in Tastemaker rule and spec templates under
`crates/ryo/tastemaker/`, and mentions in comments and strings. A total that does not match these numbers is a finding.

### 6.6 Where each finding goes

Everything is checked in to the evidence repository (`/workspaces/ryo-poc-evidence/next`, branch
`claude/subsecond-evidence` of the internal repository), never to a scratchpad and never to the public product
repository. The folder mirrors the tree; every crate folder holds the same files:

```text
build/ports/stage2/contracts/
├── INDEX.md                       one row per crate: on main, on the perf branch, drafted, decisions open, agreed or not
├── ledger.tsv                     every public trait on main and on the perf tip -> the sheet that carries it, or "no home"
├── perf-gains.tsv                 every landed gain -> its crate, its measurement, the interface feature it depends on
├── review.md                      the independent reviewer's findings, and what was done about each
├── domain/table/sheet.md          the sheet (the nine parts of the template): evidence for the owner's decision
├── domain/table/api.txt           the drafted public interface on its own, as a listing in the SDK's `api.txt` form
├── domain/table/brief.md          the work order, written once the sheet is agreed: what a builder does, with done-when
├── domain/table/moves.tsv         every source file or range -> its destination, and what is left behind and why
├── domain/table/tests.tsv         the tests that must pass, their source, carried or restated
├── domain/symbols/{sheet.md, api.txt}
├── ...                            one folder per crate, at the crate's path in the tree
├── languages/{sheet.md, api.txt}
└── benchmarks/sheet.md            sheet 22
```

| Finding | Goes to |
|---|---|
| a crate's purpose, main against perf, what changed, perf gains, benchmarks, open decisions | its `sheet.md` |
| its drafted public interface | its `api.txt` (so the real crate's listing can be compared with it by machine later) |
| a trait with no home; a count that does not add up | `ledger.tsv`, and a row in `INDEX.md` |
| a perf gain with no crate, or a benchmark with no way to keep running | `perf-gains.tsv` or `benchmarks/sheet.md`, and a row in `INDEX.md` |
| the reviewer's objections | `review.md` |
| the owner's decisions, in his words | `engine/STATE.md` as always, and the decisions part of the sheet, which is then marked agreed |
| progress | one bead for the discovery under ryo-fmx3.1.13.23; a sheet is done when the owner has agreed it |
| what the owner reads | one readable page built from the folder: the index and the open decisions on top, every sheet below; republished as sheets are agreed |

An agreed interface ends up as the crate's own code, its `api.txt` held by the gate, its Tastemaker entries and its
contract tests; the sheets stay in the evidence repository as the record of why.

### 6.9 The build

BUILD.md is the brief for the build: one new branch from build 139, one builder per crate against stubs, one integration
branch, one gate against build 139, and one pull request the owner merges. What moves with the tree and is keyed by
path:

| Item | Size |
|---|---|
| `crates/ryo/tastemaker.toml` | 470 path literals on 89 of its 196 lines, 308 re-export paths |
| Asymptote locks | 30 files, 1,073 entries |
| `release-plz.toml` | its crate list |
| The Tastemaker product's manifests | `crates/tastemaker/Cargo.toml:249-262`, `benchmarks/project/live/Cargo.toml` |
| CI files | 14 files, 71 references |
| `tests/ui/*.stderr` | 13 files |
| Lock files | 3 |
| Shared Tastemaker definitions matching `**/domain/**` and the like without `src/` | 12 to 16, each needing a new version before folders named `domain/`, `outbound/`, `inbound/`, `application/` exist |

### 6.10 What is known about the code

#### 6.10.1 The three states, counted (Rust lines with tests under Ryo's crates, command line and languages)

| | main `f4ae3bd802` | build 133 `f0219b3b3` | the tip `2a207464c` |
|---|---|---|---|
| lines | 548,299 | 749,876 | 374,859 |
| test functions (`#[test]`) | 2,366 | 2,679 | 1,466 |
| trait declarations, crates and command line | 121 | 146 | 94 |
| acceptance scenarios | 1,247 | 1,570 | 566 |
| `engine` | none | 82,347 lines, 149 tests | none |
| `operators` | 39,729; 166 | 48,572; 173 | none |
| `execution_runtime` | 17,589; 31 | 24,700; 46 | none |
| `derived` | 4,857; 33 | 4,857; 33 | none |
| `core` | 46,485; 138 | 50,071; 143 | 6,138; 25 |
| `execution` | 32,901; 223 | 34,584; 225 | 559; 3 |
| `execution_domain` | 21,354; 71 | 23,669; 74 | 1,941; 5 |
| `executor` (the proof of concept) | none | 36,217; 32 | 35,446; 49 |
| `query_language` | 31,409; 112 | 33,580; 122 | 20,838; 51 |
| `language` | 21,648; 51 (12 traits) | 30,733; 71 (24) | 19,327; 39 (24) |
| `values` | 10,941; 30 | 15,283; 36 | 10,437; 18 |
| `relations` | 13,067; 82 | 14,389; 85 | 14,228; 85 |
| `sdk` | 10,869; 30 | 12,281; 31 | 10,461; 69 |
| the command line | 11,053; 154 | 11,251; 151 | 10,728; 154 |
| `benchmark` | 70,746; 300 | 71,956; 292 | 71,904; 292 |
| the nine languages | 208,437; 778 | 248,107; 840 | 165,495; 500 |

How these were counted (a reviewer checked the commits and the trait counts, not the rest of the table: reproduce a
figure before relying on it). With `R=/workspaces/idiomatic-public-benchmark`:

- lines: `git -C $R grep -c '' <rev> -- crates/ryo/crates crates/ryo/cli crates/ryo/languages`, keeping the `.rs` files
  and summing per crate (the crate is the path part after `crates/ryo/crates/`; `cli`; `languages`);
- test functions: `git -C $R grep -c -E '^\s*#\[test\]' <rev> -- crates/ryo`, summed the same way (rows of a case table
  are not counted, so crates that test by table look smaller than they are);
- trait declarations: the command of 6.5;
- scenarios: `git -C $R grep -c -E '^\s*Scenario( Outline)?:' <rev> -- crates/ryo`. Not in this table and never counted:
  lines without tests on main (the figures quoted elsewhere "without tests" are for the tip only).

After build 133 the branch added 14,221 lines and deleted 396,122 (180 commits). At build 133 the SDK did not name the
executor: the product ran on the designed crates and the fast engine was used only by the benchmarks. The Ryo entries in
Tastemaker went from 35 to 27 (the `crate-` and `nu-hex-` entries of the four deleted crates). Left broken on the tip:
the scaffold test (a generated language crate does not compile), three benchmark tests, `core`'s bench, 8 of 13 edit
scenarios (kept findings lose line and column), `tm check` on Ryo, the lint gate.

#### 6.10.2 Performance lost when three drivers were joined (the most general chosen as base)

Django 5.77 -> 7.80 s; pandas 7.01 -> 9.61; fastapi 0.94 -> 1.85; dagster 11.00 -> 16.93; Django peak 272 -> 433 MiB;
Python start-up 74 -> 296 ms; one edit on Django 177 -> 2,225 ms; the kept store 0.69 -> 290 MB. Main's engine, as
measured when the work began: Django 228.6 CPU-s, 1,639 MiB.

#### 6.10.3 The 48 recorded performance changes (most recent first; figures are total CPU-s on one worker unless said)

| # | What changed | Concept | Measured | State |
|---|---|---|---|---|
| 1 | old engine crates deleted; lowering moved into query_language; start-up trial | lowering; start-up | start-up 341 -> 318 ms | live |
| 2 | bench composition moved into the product; the kept store holds the whole session | SDK edge; kept store | store 690 KB -> 290 MB (Django) | live; defect open (ryo-fmx3.1.11.14) |
| 3 | Python-only relations replaced by general forms | fact filling; rule text | fastapi +12%, dagster +16 to +27% | live; regression open (ryo-fmx3.1.16.13) |
| 4 | project environment built only for files whose language uses it | cross-file; driver | removed +25% CPU, +70 MiB | live |
| 5 | nine languages moved to the numbered column visit; the row hand-off deleted | fact hand-off | Go 15.78 -> 14.40; hono 1.38 -> 1.29 | live |
| 6 | three drivers joined into one, base chosen by generality | driver; admission | see 10.2 | live; regression open |
| 7 | file-local rules leave the cross-file phase; inputs released after the last reader | cross-file; memory | dagster 26.13 -> 22.12; 1,245 -> 477 MiB | live |
| 8 | pack lowered once per request | lowering; admission | 888 -> 586 M instructions | live |
| 9 | `keep` switch, parked parse cache and retention eviction removed | driver; memory | 19.00 -> 16.61; 1,748 -> 1,479 MiB | live |
| 10 | per-request hashing and a call cache | kept store; admission | +600 M instructions; 205 of 46,831 calls reused | live, unjustified |
| 11 | empty-answer verifier removed from screening | screening | no change | live |
| 12 | fill on first use | fact filling; screening; driver | not measured | live |
| 13 | many workers: plan, layout, constants, patterns, symbol tables frozen once and shared | workers; interning | ten cores fastapi 3.62 -> 1.38 CPU-s, 838 -> 387 MiB | PARKED (19 of 20 picks conflicted) |
| 14 | warm store: findings by file version | kept store | unchanged rerun 62 -> 32 ms; one edit 177 -> 2,225 ms | live; edit open |
| 15 | several files through one operator start | driver; kernels | slower | lost |
| 16 | a scalar test pushed through an inner join into the scan | lowering; select | 23.89 -> 23.27 | live |
| 17 | the Tastemaker check submits its calls in three rounds | SDK edge | 29.0 -> 25.5 | live |
| 18 | typed admission and packed answer rows | answers; admission | peak 1,845 -> 1,510 MiB | live |
| 19 | pair screen across the whole session | screening | 22.34 -> 17.04 | live |
| 20 | one shared plan per reader; step results reused per file version | plan shape; driver | 64.1 -> 53.0 | live |
| 21 | a literal glob compiled once, its answer reused per interned text | functions; interning; screening | 57.2 -> 36.2 | live |
| 22 | columns and indexes set up once per file version; symbol tests bound once | table layout; functions | -5.6 s and -2.3 s | live |
| 23 | shared project populations; capture by subject | cross-file; memory | peak 9,488 -> 1,874 MiB | live |
| 24 | one provider call per file | fact filling | dagster 13.18 -> 12.33 | live |
| 25 | executor bound from the typed plan; JSON plan reader removed; provider columns borrowed | plan shape; start-up | start-up 166 -> 78 ms | live |
| 26 | exact keyed probes; frozen emptiness bit; entry tests cached | screening | +1 to +4% | lost |
| 27 | rules as programs anchored at a node | plan shape | 0.67 -> 28.9 | lost |
| 28 | pair decisions for TypeScript and Rust | screening | hono 1.18 -> 1.02 | live |
| 29 | first-half tests ordered by measured cost | screening | Django 9.93 -> 8.91 | live |
| 30 | equijoin bound at plan load; joins read base views | kernels | small | live |
| 31 | binding rules and import sorting read provider facts | fact filling; rule text | nine rules 1.82 -> 0.87 s | live (partly undone by 3) |
| 32 | row-id lists borrow the provider's index; filters compiled at plan load | select access paths | 2.14 -> 0.137 s | live |
| 33 | child ids placed by parent; model and fact columns deferred | parsing; filling | first half 1.83 -> 0.70 | live |
| 34 | typed projection kernel; fused tuple-at-a-time pass | kernels | none | lost |
| 35 | step summaries decide pairs | screening; lowering | Django 11.60 -> 9.10 | live |
| 36 | keyed path deleted: every step made whole | select | Django 13.02 -> 11.98 | live |
| 37 | allocator swap; pools for columns, tables and per-file buffers | allocation; layout | -14 to -17% | live |
| 38 | empty-run propagation | screening per step | Django 16.28 -> 14.34 | live |
| 39 | native reads as columns; text cells to symbol ids through a word cache | filling; interning | Django 16.29 -> 13.93 | live |
| 40 | Rust lowering replaces the Python chain | lowering; start-up | 8.0 -> 0.093 s | live |
| 41 | known-empty before the bracket; per-node data flat at plan load | driver; plan shape | Django 26.49 -> 18.14 | live |
| 42 | union and antijoin kernels; the step clock stops calling the system | kernels; tooling | Django 32.68 -> 24.82 | live |
| 43 | two select kernels | select | 17.30 -> 16.73 | live |
| 44 | facts as columns; name resolution as a provider fact; one parse per file | filling; parsing | Django 32.46 -> 28.08 | live |
| 45 | 21 rules rewritten as per-candidate checks | rule text | 19.93 -> 15.00 | live |
| 46 | a new engine in `crates/engine` | plan shape; screening | Django 36.0 -> 19.9 | deleted at build 134 |
| 47 | the old engine's stages 1 to 9 | screening; kernels; memory | Django 228.6 -> 32.6 | not merged |
| 48 | the consolidated and fused engine | start-up; storage; screening | fused 2,950 CPU-s against main's 625 | superseded |

Sources: `engine/STATE.md`, `build/ports/KEEP-REJECT.md`, `build/codex/MECHANICS.md`, `build/redo-int/TABLE.md`,
`RESULTS-STAGE-1.md`, `build/ports/stage2/{TRUNK-HISTORY.tsv, gates.tsv}`.

#### 6.10.4 What the history shows

- Most effort: screening (9 changes), the per-file driver (5; `check_session.rs` took 145 commits, the most of any
  file), fact filling (8). Most gain: screening, rules reading a fact the language already holds, the fixed cost of a
  step run, and for memory the cross-file phase. Little gain for the effort: select bodies and the other kernels.
- Changes that could not stay in one place, which is where a boundary was missing: fill on first use (the language
  contract, the Python provider, the driver, screening); provider facts for rules (the provider, the catalog, the rule
  pack); join pushdown and the shared plan (lowering, a kernel, the driver); glob and symbol tests (functions,
  interning, screening); cross-file memory (the project phase, the driver, admission, the Tastemaker edge); many workers
  (the pool needed the plan, constants, patterns and symbol tables frozen and shared).
- Where the time goes today (the latest splits on record; none was taken at build 139): plan execution 41% (select 64.8%
  of operator CPU, antijoin 13.0, union 7.9); parsing and walking 11 to 22%; filling 13%; screening 9 to 13%; the
  project phase 4 to 17%; admission 8%; decoding answers 2 to 3%; teardown and allocation about 12%.
- Rows: three causes recur (tables built for rule-and-file pairs that end empty; rule text re-deriving what the language
  knows; data kept past its last reader). Today every step keeps an owned table until the file ends; cross-file rules
  carry every row of their cut input out of every file; the kept store writes those to disk. Rows cost memory and store
  size, not CPU (a row is 7 to 50 ns, a step run about 1 µs, 70% of step runs return nothing).
- Designs that lost, not to be repeated: set-at-a-time engines (DuckDB, Soufflé); keyed or demand-driven evaluation at
  run time (three times); a program per candidate; batching across files; a cheaper unit of the same work; a base chosen
  by generality.

#### 6.10.5 Traps each sheet answers

- `plan` and `ryoql` form a cycle unless the kind check and `typecheck/keeper.rs` sit with the plan; ryoql's own step
  types (`values::plans`, `plan_parts`) stay with ryoql or go to `operators`.
- `values` (639 items, 70 files) cannot be placed by "the lowest crate everything can import": 15 files need an
  item-level split (`runs/types.rs` into six crates), and about 187 items have no user outside `values`.
- Operators cannot be "complete" while select reads the tree and lent columns directly; the table contract has to cover
  all three layouts or select stays in `execute`.
- Build 133's `run` pulls over a whole plan; today's kernels pull their children mid-kernel; a push of whole inputs
  would lose lazy sources, keyed sub-selects and the early exit of the 263,799 selects that answer nothing.
- The store that fits a two-method port is not the one on the tip; the tip's takes `&mut Batch` and `&mut World`.
- Start-up, one edit and the ten-worker wall are decided before the first file is read: they belong to `programs`, not
  to `lint`, the SDK or the scheduler.
- Moving the lint session out of the SDK moves about 50 of the SDK's own type names with it, and `link!` builds an SDK
  type; the author surface is 801 of the 3,642 lines of `api.txt`.
- `MatchingUseCase` is one trait with one implementation and one 310-line contract; splitting it is a rewrite.
- `execute` named in `application/` is not nu-hex inside today (flat `src`, its own narrower lint settings).
- Old contracts with no home in the first draft and not yet read: `execution_runtime`'s spill, plan codec, digest and
  observer ports; `derived`'s six traits; `core`'s `OpenUseCase`.

#### 6.10.6 Old contracts and their fates

| Old contract (build 133) | Fate |
|---|---|
| `execution_runtime`: `EnginePort`, `OperatorsPort`, `QueryLanguagePort` | replaced: `lint` calls the operators', programs', screen's, execute's and project's interfaces directly |
| `execution_runtime`: `FactsPort` (spill), `PlanCodecPort`, `DigestPort`, `ObserverPort`, and its other ports | `FactsPort` is left behind with its shape kept as the store's (outbound/store moves.tsv, the FactsPort row); `DigestPort` is replaced by `ryo_cache::KeyWriter` (application/execute api.txt:171); `ObserverPort`'s per-step part is dropped and per-file counts kept (DECISIONS.md application/execute 7); `PlanCodecPort` exists only at build 133 (`f0219b3b3:crates/ryo/crates/engine/src/outbound/plan_codec/interface.rs`, read by `executor/src/finish/json_output.rs` and `executor/src/lower.rs` there); it is dropped (last row; the ledger covers main's and the tip's traits only) |
| `derived`: 6 traits (derived views) | folded into closure, cycles, ordered_dfs and ordered_match (DECISIONS.md domain/operators 4) |
| `core`: `OpenUseCase` | folds into lint (DECISIONS.md inbound/lint 5) |
| `core`: `LintStorePort`, `ReadStore` (8 methods), `OldRowBatch` | replaced by the cache's one port (outbound/cache) |
| `execution`: `MetadataUseCase` (24 methods at 133) | replaced by `OperatorsItem` (domain/operators) |
| `matching`: `MatchingUseCase` (11 methods) | broken apart: regex and glob comparison into the operators' functions; path globs into outbound/corpus |
| the executor's own traits: `Source` (19), `Provider` (4), `FileFacts`, `Slots`, `ReportSelection`, `TokenOrder` | replaced by domain/operators, application/execute and outbound/language; `TokenOrder` has no implementer today |
| build 133 only: `FileScanUseCase` (the seam's per-file scan) | superseded by application/execute's `ScanUseCase` |
| build 133 only: `TextIds` (the SDK's text ids for a provider) | superseded by domain/symbols' intern (`TextId`) |
| build 133 only: `PlanCodecPort` (a plan's bytes; a step written to a diagnostic stream; f0219b3b3:crates/ryo/crates/engine/src/outbound/plan_codec/interface.rs) | dropped: plans are prepared once per load in memory, and the cache keeps findings only (outbound/cache 14.4) |

Counts: 146 public traits at build 133, 94 at build 139, 121 on main; `ledger.tsv` gives each its fate.

## 7. Behaviour

```gherkin
Feature: the ledger accounts for every trait

  Scenario: a trait with no fate
    Given main declares "pub trait PublicationUseCase" in crates/ryo/crates
    And ledger.tsv has no row for it
    When python3 checks/check-ledger.py runs
    Then it prints "missing from ledger" with the revision, path, line and name

  Scenario: a forbidden import
    Given a domain crate's manifest depends on an outbound crate
    When python3 checks/check-graph.py runs
    Then it reports the import against the directions of 6.4
```

## 8. Performance

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Every bar-table cell | re-measured beside the new tree | no cell worse than build 139 beyond its measured noise floor (gate-outcome.md) |
| Instructions per crate | measured beside the new tree | +0.2% or less |

## 9. Dependency injection and measurement

PATTERN.md sections 7 and 9.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | How the tree is reached | Rip and replace: one build to the final shape, no incremental migration, nothing kept "for now" | Accepted | The sheet validates and the work order instructs |
| 2 | May a crate import another of its own folder? | Yes, when no loop forms (`execute` imports `screen`, `project` imports `execute`, `corpus` imports `language`) | Accepted | Order within a folder prevents cycles |
| 3 | May an edge re-export lower types? | Yes: the types an inbound request or report names | Accepted | A user cannot build a request without them |
| 4 | Does `inbound/describe` stay? | No: the crate and the capability are dropped ("crate? delete both.") | Accepted | |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `build/one-engine/scripts/build.sh` can build another tree than the one under test | the integrator | Gate defect to repair before the gate is trusted |
| `build/tm-int/scripts/full.py` checks Ryo's answers by row count only | the integrator | Gate defect |
| `host3/scripts/warm-check` always reports the findings as the same | the integrator | Gate defect |
| `short-check.sh` compares against the newest pre-switch image (build 133) and does not check its `git archive` | the integrator | Gate defect |
| Five scripts hard-code today's paths (`short-check.sh:53-54`, `build/tm-int/scripts/tip-pack.sh`, `price.py`, `three-scores.py`, the Tastemaker benchmark's `images.sh`) | the integrator | They break when the tree moves |
| The table in 6.10.1 beyond the commits and trait counts | the PM | Not reproduced by a reviewer |
