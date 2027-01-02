# asymptote

asymptote is the ratchet: its own product, not a part of Tastemaker, reading any tool's SARIF. This page is its design: the commands, what each prints, the lock, and each design decision with its reason.

## Commands

```text
asymptote init [-n]                         # write a minimal asymptote.toml and the git hook scripts [hooks] lists
asymptote check [<PATH_OR_GLOB>... | --diff <working-tree|staged|rev>] [--fix] [--groups <group>[,<group>]... | --hook <name>] [--tool <id>]... [--plan] [-n]
                                            # run the tools, judge them against the lock; 0 clean, 1 new, resolved or perf failing, 2 a tool failed
asymptote up [--reason <why>] [--rule <id>]... [--path <glob>]... [--tool <id>]... [--at <path>:<line>]... [--plan] [-n]
asymptote down [--tool <id>]... [--plan] [-n]
                                            # drain every record the last check found fixed or no longer reported (or only the named --tool ids)
```

### Groups and `--tool`

Every `[[tools]]` entry of `asymptote.toml` requires a `groups` array containing one or more nonempty labels of your choosing. Asymptote gives
no group a meaning, and a tool's `output` (`sarif`, `bmf`, `junit`, or its exit status when absent) is read the same in any group. A
plain `check` runs every tool; `check --groups lint,check` runs each tool labelled `lint` or `check` once, even when it belongs to both.
Repeatable `--tool <id>` works uniformly across `check`, `up`, and `down`:

- **`check --tool <id>`** selects only the named tool(s) (combinable with `--groups` or `--hook` as an intersection, or standalone). An unknown `--tool` ID not declared in any checked manifest fails clearly with an error. Tools outside the active `--groups` / `--tool` selection are not run and not reported, and the lock's records of them are neither new nor resolved nor unjudged: they are not looked at.
- **`up --tool <id>`** accepts only new findings (and perf medians) of the named tool(s).
- **`down --tool <id>`** drains only resolved findings (and resolved perf records) of the named tool(s), leaving all other tools' records untouched.

### `--plan` vs `-n` / `--dry-run`

- **`--plan`** previews the action on stdout in the chosen `--format` (`terminal`, `markdown`, `json`; `github`/`sarif` fall back to plain text on `check --plan`) **without executing any tools and without writing any locks**:
  - `check --plan` resolves tool selection (`--groups`, `--hook`, `--tool`, `--diff`, `<PATH_OR_GLOB>...`) and prints each tool in manifest order with `RUN` or `SKIP` and a crisp reason (`untargeted`, `full check`, `matched <path>`, `lock changed`, `no files matched targets`, `outside --groups`, `outside --tool`, `outside --groups / --tool`), exiting `0` on a valid plan.
  - `up --plan` and `down --plan` preview the planned lock additions or lock clears without writing any lockfiles (`--reason` is optional on `up --plan`).
- **`-n` / `--dry-run`** runs `check` normally while withholding lockfile writes, and previews `up` / `down` / `init` without writing locks (printing text on stderr and JSON on stdout).

```toml
[[tools]]
id = "ryo-bench"
run = ["cargo", "run", "--release", "-p", "ryo-bench", "--", "--bmf"]
groups = ["perf"]
output = "bmf"
```

### Tool keys

A `[[tools]]` entry takes `id`, `run` and `groups` (required), and `fix`, `output` (`sarif`, `bmf`, or `junit`), `timeout-seconds`,
an optional `target` Git glob for changed-path checks, and `tolerance-percent` and `higher-is-better` (each on a `bmf` tool only). Asymptote passes each argument in `run` and `fix` literally. For example,
`["grep", "-E", "^={7}$"]` passes the regular expression to grep. Each selected tool runs once on every check.

### JUnit test output

A tool with `output = "junit"` writes a JUnit XML report (`<testsuite>` or `<testsuites>`) to stdout:

- **Fail-on-any, zero lockfiling**: failing tests are never accepted in `.asymptote/operations/*.lock`. Any `<failure>` or `<error>` testcase (even if the process exits 0) fails the check with one structured diagnostic per failing test (`path:line: <tool>: <classname>::<name>: <message>` when `file` and `line` are reported, or `<tool>: <classname>::<name>: <message>` when `file` is absent), plus a compact tail of the failure body.
- **Fallback diagnostics**: if the command exits non-zero without valid JUnit XML (for example, a build or import error before any report is written), asymptote falls back to the tail of stderr, or stdout when stderr is empty.
- **Feeding stdout**: tools that write JUnit XML to a file (such as `pytest --junitxml=<path>`, `gotestsum --junitfile <path>`, or `cargo nextest` with `[profile.default.junit]`) can stream the report to stdout via a thin wrapper script that runs the suite into a temporary file, writes the XML to stdout on completion (redirecting runner logs to stderr), and forwards the original exit status. On Unix systems where the runner accepts a device path and emits no other stdout, `--junitxml=/dev/stdout` (with `-q`/`--no-header` or stdout redirected to stderr) can also feed stdout directly.

`run` and `fix` name a bare command on the PATH: asymptote assumes nothing about how a tool is installed, and a
version or a launcher in the line is the installer's business, not the configuration's.

### Hooks and `asymptote init`

The root `asymptote.toml` (only the topmost one) may map git hooks to the groups they run:

```toml
[hooks]
pre-commit = ["lint"]
pre-push = ["lint", "check"]
```

With no table no hook maps any group, and `check --hook` is refused; `asymptote init` writes `pre-commit = ["lint"]` into a new `asymptote.toml`. Only the hook names a git client runs are accepted
(`applypatch-msg`, `pre-commit`, `commit-msg`, `pre-push`, ...), and a hook that maps a group no tool of the workspace
declares is an error naming it, for every `check`, not only `check --hook` (a workspace with no tool at all declares
none yet, so the manifest `asymptote init` writes checks clean until the first tool is added); a member that declares `hooks` is an error
naming the member.
`asymptote check --hook <name>` runs the groups its entry maps (inside a member it reads the root's table), is an error
with `--groups`, and an error naming the mapped hooks for a hook the table does not map.

`asymptote init` is run once in a git repository (`-n`/`--dry-run` says on stderr what it would write and writes
nothing):

1. where there is no `asymptote.toml` it writes a minimal one and an empty lock at the repository's top level, where
   the hook runs, whatever directory it ran in; an existing one is left as it is and said so;
2. for each hook `[hooks]` lists it writes an executable script where git keeps that hook (the answer of `git rev-parse
   --git-path hooks/<name>`, so `core.hooksPath` and linked worktrees hold):

   ```sh
   #!/bin/sh
   # written by asymptote init; edit [hooks] in asymptote.toml instead
   exec asymptote check --hook pre-commit
   ```

3. it prints what to run next (`next: asymptote check`).

Rerunning it rewrites its own scripts, found by the comment line, and removes the ones it wrote for hooks no longer
listed. It never touches a hook it did not write, and a symlink, dangling or not, is never one it wrote: it refuses before writing anything, naming the file (a failure, exit
1, with a remedy). A directory in no git repository is refused the same way. The commit being made is checked by the
`pre-commit` hook; the message main keeps is checked in CI by the root's `commitizen` tool, from the pull request's title
or the commits a push to main added.

### Perf records

A `perf` tool prints [Bencher Metric Format](https://bencher.dev/docs/reference/bencher-metric-format/) on stdout and
exits 0 (any other exit is a failed tool, as for an exit-status tool): an object of benchmarks, each an object of
measures, each `{ "value": n, "lower_value": n, "upper_value": n }` with the two bounds optional. The measures are the
tool's slugs (`wall-ms`, `cpu-ms`, `peak-mb`). Anything that is not that shape, a missing or non-numeric `value`, a negative number, a
spread that does not hold its `value` (`lower_value <= value <= upper_value`), or an output with no measurement, is a
failed tool.

A measure that moves a little between runs (a process's peak memory) is held with a tolerance, which belongs to the tool's
definition and not to the measurer: `tolerance-percent` is a table of measure name to whole percent (`{ peak-megabytes = 5 }`), on a `bmf` tool only (any other
tool refuses it); a measure it does not name has 0. By default every measure is lower-is-better: a run fails when even the low end of its spread is above `best * (1 + tolerance-percent / 100)`, a run within
the tolerance holds and leaves the best as it is, and a run whose high end is under the best still lowers the best, so the
lock only moves down. The writer prints plain values and decides nothing about how far a value may rise.

Measures whose higher values are better (such as coverage or throughput) are named in `higher-is-better = ["line-percent", "branch-percent"]` on a `bmf` tool only (nonempty, unique measure names; any other tool refuses it, and any unlisted measure defaults to lower-is-better). For a `higher-is-better` measure, the ratchet mirrors lower-is-better: the floor is `max(0, best * (1 - tolerance-percent / 100))`, a run fails when even the high end of its spread (`upper_value`, or `value` when absent) is below the floor (printing `floor F`), a run within the floor holds, and a run whose low end (`lower_value`, or `value` when absent) is above `best` (and whose `value` is above `best`) rewrites `best` upward in the lock. The lockfile record schema `{ tool, benchmark, measure, best }` is unchanged.

The lock keeps one record for each `(tool, benchmark, measure)` in the same operations as the findings, one more section
of the operation file, written only when an operation has one. The fold is the lock's: a descendant wins, a concurrent
removal wins, and concurrent settings keep the strictest `best` (lowest for lower-is-better, highest for higher-is-better), so uncertainty fails closed.

```toml
version = 1
parents = []

perf-removed = [
  { tool = "ryo-bench", benchmark = "check-ryo", measure = "cpu-ms" },
]

[[perf]]
reasons = ["seeded"]
records = [
  { tool = "ryo-bench", benchmark = "check-ryo", measure = "wall-ms", best = 831.0 },
]
```

`best` is a number of zero or more, and `reasons` say why this best stands, each reason `up` was given for it, written
once for the records set for the same reasons. A run is
judged by its spread: `lower_value` and `upper_value`, or its `value` alone where the tool reports no spread.

| the run against the record | `check` |
|---|---|
| lower-is-better: its low end is above `best` (raised by `tolerance-percent`) | fails (exit 1): `regressed: check-ryo/wall-ms 831 -> 920 (+10.7%, tolerance 5%, ceiling 872.55) (ryo-bench)` |
| higher-is-better: its high end is below `floor = max(0, best * (1 - tolerance-percent / 100))` | fails (exit 1): `regressed: suite/line-percent 80 -> 72 (-10.0%, tolerance 5%, floor 76) (coverage)` |
| strictly better (`high < best` and `value < best` for lower-is-better; `low > best` and `value > best` for higher-is-better) | rewrites `best` to the run's `value` in the lock, in a new operation, and passes: `improved: check-ryo/wall-ms 831 -> 700 (-15.8%), commit the lock (ryo-bench)` (or `+X.X%` for higher-is-better). This is the one place `check` writes the lock, only a plain `check` writes it, and only in the improving direction: `--fix` and `--diff` never do, and say so (``the lock is left as it is: a plain `asymptote check` rewrites the best``) |
| otherwise | passes |
| no record | fails (exit 1): ``unseeded: check-ryo/wall-ms 831; seed with `asymptote up --reason <why> --tool ryo-bench` `` |
| a recorded measure the tool no longer reports (its run completed) | resolved (exit 1): `asymptote down` drops the record |

`asymptote up --reason <why> --tool <id>` seeds and accepts regressions: the last check's medians of the tool that have no record, or
that regressed beyond their tolerance (`low > ceiling` for lower-is-better, or `high < floor` for higher-is-better), are written as records with `best` the median, in one operation however many there
are, together with any findings the other selectors choose. A record updated keeps its reasons and appends `--reason`.
`--rule`, `--path` and `--at` name findings and leave perf alone. `asymptote down [--tool <id>]...` drops the records whose tool ran and
no longer reports them (scoped to the named tool(s) when `--tool` is given).

### Workspaces

An `asymptote.toml` may carry `members`, globs of directories that each hold an `asymptote.toml`, beside its own
tools (it may carry only `members`). A member `asymptote.toml` may itself declare nested `members`:

```toml
members = ["projects/*"]
```

`asymptote check` runs the current manifest's own tools, then recursively each nested member's in deterministic sorted
path order (deduplicated by canonical path), each member against its own lock and report, with `--groups`, `--tool`,
`--plan`, `--diff`, and `--fix` applied to all of them. Every line is prefixed with the product's path relative to the
invoked manifest (`.` for the invoked manifest itself), and the run ends as the worst of them: 2 when a tool failed,
then 1 for something new or resolved, then 0. Run inside an intermediate workspace (for example
`asymptote check --root projects/ryo`), `check` runs that workspace and its nested members only, never sibling products
or ancestors; inside a leaf member, `check` runs that member alone, and so do `up` and `down`. At any workspace
manifest, `up` and `down` reach the products `check` reaches there, the manifest's own tools when it has any and then
each nested member, each against its own lock and last check, every line prefixed with the product's path; `up`'s
selectors apply within each product. A glob that matches no directory, a path that does not exist, a directory with no
`asymptote.toml`, or a member that declares `[hooks]` or `asymptote` are errors naming the member; `[hooks]` and
`asymptote` version pins are allowed only in the topmost `asymptote.toml`.

The topmost `asymptote.toml` may pin the asymptote the repository needs. A full version is that version exactly;
`^0.1` (or `0.1`) is Cargo's caret requirement, met by any 0.1.x, compared as numbers:

```toml
asymptote = "0.1.0"
```

Every command, a hook's included, reads it first and stops before reading or writing anything else when another
asymptote runs:

```text
error: this repo needs asymptote 0.1.0; 0.2.0 is installed
help: install asymptote 0.1.0 as the README's Install section says, as in `cargo install --locked idiomatic-sh-asymptote@0.1.0`
```

`--format sarif` is one product's log, so a workspace refuses it; `--format json` carries one entry for each product.

`check` prints one line per finding, compiler-style, sorted by path and line, so a terminal, an editor or a script
opens it directly, then one summary line:

```text
crates/core/src/lint.rs:1:1: tastemaker/idiomatic.arch/file-length: this file is longer than 400 lines
crates/core/src/lint.rs:88:5: cargo-clippy/clippy::needless_pass_by_value: this argument is passed by value
2 new, 0 resolved
```

When a `new` line-fingerprinted finding and a `resolved` record share the same `(tool, rule, path, level, standing)` (because editing or wrapping the line, editing an inline comment, or renaming its enclosing item changed the line's fingerprint), `check` prints a `note:` before the summary line (and annotates the matching lines under `--format github`): for an in-source ignore, `asymptote down` re-keys it directly; for a baselined finding, fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`. Each tool defines its own ignore syntax and scope. In Tastemaker, an inline `// tastemaker-ignore[package/rule]: reason` covers just that line. Editing the comment changes the line's fingerprint. A directive above an item covers the item, and a directive at the top of a file can cover the whole file.

The summary line goes on with `, <n> unjudged: a tool did not run, or a rule was not evaluated` when records could not
be judged, and with `; perf: <n> regressed, <n> unseeded, <n> improved, <n> resolved, <n> held` when a perf tool
measured. A tool that failed is said on stderr, `<tool>: failed: <why>`, in every format and under `--quiet` too.
For exit-status checks, the failure message includes the last lines from each nonblank stream. When both streams
have output, `[stderr]` and `[stdout]` label the two sections. The combined tail, including labels, fits within
20 lines and 8192 bytes. Two long streams get up to nine lines and about 4 KiB each. A single stream keeps
the full limit and has no label.

`--format json` carries the same fields for each finding (`path`, `line`, `column`, `tool`, `rule`, `message`,
`level`, `fingerprint`, `status`: `new`, `resolved` or `accepted`, and for a resolved record its `count` and
`remaining`; a record has no `line` or `column` and states its `count`). A finding an in-source ignore suppresses is in
`suppressed` instead, with the ignore's `reason`; a record that cannot be judged is in `unjudged`, with `why`. `up` and
`down` print their records and findings in the same row: `up`'s `recorded` and `left`, `down`'s `recorded`, and its
`drained` with `why` and `reasons`. Each tool is `{id, reused, error?}`, its `error` how it ended (`ended`, and its
`code`, `after_seconds` or what it `said`). `--format sarif` is one SARIF 2.1.0 log, one run per tool, each result's
`baselineState` `new`, `unchanged` or `absent`, its fingerprint in `partialFingerprints`, a suppressed one's
justification its ignore's reason. `--format github` prints GitHub Actions workflow commands (`::error ...` for new or
resolved SARIF violations with workspace-relative `file`/`line`/`col`, BMF regressions/unseeded/resolved measures,
failing `JUnit` test cases, and failed tool runs; `::notice ...` for BMF improvements) without inspecting any
environment variables; commands other than `check` print their plain text.

## What did my branch introduce

A tool can declare **one optional `target`**, for example `target = "crates/values/**"`. Write a Git glob
relative to the tool's own `asymptote.toml`. Git's glob rules apply: `*` stays within one path component
and `**` can cross directory boundaries. A relative path such as `../shared/**` can reach another directory in
the same repository. An ordinary check runs every tool in the requested groups, including targeted tools.

Supply literal filenames or quoted Git globs relative to the invoking directory. Each matching target runs once.
`--diff working-tree` compares on-disk contents to HEAD, including nonignored untracked files. `--diff staged`
and the mapped pre-commit hook use the index to select checks and run their commands in a private staged checkout.
These modes omit tools without targets unless their lock records changed. A staged check reports its results without rewriting the working-tree report
or lock. Apply fixes in the working tree.

A revision selects targets changed from the merge base to HEAD, including both names of a rename, plus any tool in the
selected groups whose lock records changed between the merge base and the working tree, and includes untargeted tools in
the selected groups. A full check runs every declared tool even on a clean tree. See the [five workflows](working-tree-checks.md) for examples. Tools skipped by
group or target retain their accepted records.

`check --diff <rev>` judges the selected runs against the working-tree lock (carried through git renames), so for tools
in the selected groups, pull requests that ratchet accepted findings with `up` or drain resolved findings with `down`
pass cleanly while unratcheted additions, un-drained resolutions, and lockfile-only edits that disagree with reality all
fail:

```text
$ asymptote check --diff origin/main
crates/core/src/new.rs:12:9: cargo-clippy/clippy::unwrap_used: used `unwrap()` on a `Result` value
1 introduced since origin/main, 0 resolved
```

## The last check

Each invocation of `check` runs its selected commands. It stores their findings, measurements and failures in
`.asymptote/cache/check.store`. The directory ignores itself in Git. `up` and `down` read this report and verify the
commit, manifest, files listed in the product by Git, and any additional paths named by findings and accepted records. An edit to a recorded source file or a failed tool prevents applying a stale
judgement. Run `check` again after a repair to obtain fresh results.

Before running tools, a working-tree check removes the previous report from disk. If removal fails, the check stops
before running the tools. If writing diagnostics or publishing the new report fails, `check` returns an error and
`up` and `down` have no report to apply. Fix the cache problem and rerun `check`. A plan or staged check leaves
the working-tree report alone.

## Design decisions

The lock is immutable, content-addressed operations in `.asymptote/operations/<blake3>.lock`, each stating `version = 1`
and naming its parents, folded on read. The version stays 1 until the first release, whatever the schema becomes before
it; an operation of another version is refused, naming its file. An operation writes each section only when it holds something: the keys it removes, the suppressed
findings it accepts (their reason is the in-source ignore, so they carry none), and its accepted records grouped under
the reasons they were accepted for, each reason written once. Once the lock holds 64 operations, `up` or `down` replaces
them with one snapshot that covers them and deletes their files, so the lock stays bounded; an operation a concurrent
branch wrote on a covered parent folds as concurrent with the snapshot, so a snapshot also carries the removals that
stand and the coverage of every snapshot it replaces. Compaction fails closed: a branch that accepts a record again on a
parent a snapshot has covered is refused when the lock is compacted and accepted when it is not, never the other way
round. The removals that stand are kept for good, so the number of files in the lock stays bounded while its bytes grow
with them.

| decision | why |
|---|---|
| one file per operation, never edited, merged by git | "Concurrent branches add different files, so stock Git, jj, and Mercurial merge them without a custom driver or local installation." |
| the fold: a descendant wins, concurrent accepts keep both reasons and the stricter count, a concurrent removal wins | "one concurrent branch removes an id: removal wins, so the gate fails closed" |
| `--diff <rev>` | selects tools in the selected groups whose targets changed from the merge base to `HEAD` or whose lock records changed from the merge base to the working tree (plus untargeted tools) and judges against the working-tree lock, so PRs that ratchet with `up` or `down` work cleanly while lockfile-only edits are still verified |
| `check --fix` runs each tool's fix command first, and never writes the lock | the path to a clean run is `check --fix` then `check`; accepting a finding is `up`, with `--reason` |
| `up` needs `--reason`, which applies to every record it writes | "`--reason` is mandatory and lands on every record it writes, so accepting a finding is a visible, attributable act in review" |
| renames carried through git: a record moves to the new path only when the run reports its identity there; `down` drops it otherwise | "A git rename carries a record to the new path only when the run reports its identity there; otherwise the record is dropped." |
| compaction is automatic: `up` and `down` append a snapshot once the lock holds 64 operations since its last one, when every rename projection is carried | "The snapshot advances each live record's origin, so future rename projection starts there instead of replaying older repository history." and "Compaction is an optimization, never a read requirement." |
| the fingerprint is the item fingerprint: the reported line's text, whitespace removed, and the name of the item that encloses it, read from indentation (a body that is not indented belongs to the item whose opening brace ends the line above it, until its closing brace); a whole-file result's is one fixed value; a tool's own `primaryLocationLineHash` is used only when the file cannot be read | "it tells apart the same text in two functions, so fixing `value == None` in one function while writing it in another is one fixed and one new finding, never a move" |
| a record its own path reports fewer times than it accepts takes the unaccepted findings of the same content at another path | "That is code that moved, as a file renamed or code carried to another file; SonarQube's issue tracker matches a moved file's issues the same way." |
| a file moved with `mv` and not yet added is a rename | "moving a file with `mv` is a rename before `git add` says so" |
| the tolerance of a measure is a key of its `bmf` tool, in whole percent over the best | the tool's definition is where its reason is written and reviewed, a writer prints what it measured, and a percent of the best is the same rule at any size |
| perf is one more section of the same operations, one format, folded like the rest | the lock stays one immutable, content-addressed, merge-friendly store: a perf record is an operation like a finding, so `git` merges it and a descendant wins |
| a failed tool is unknown, never clean: exit 2 | "A tool that failed outranks anything found. CI must never read "could not determine" as "determined it is fine"" |
| the lock is folded afresh by each run; the store keeps only the check's runs | the store retains the evidence for the last judgement; the merge model is unchanged |

Left out: `rekey` (a one-off migration from the retired rolling fingerprint), `record list` (no caller), the ruff JSON
reader (ruff writes SARIF itself). `asymptote.toml` says `output = "sarif"` for a SARIF tool and nothing for an
exit-status one.

## A check

1. Find the product: the nearest directory at or above the start holding `asymptote.toml`.
2. Run each tool's `fix` under `--fix`.
3. Run each selected tool once, in the product's directory, in a process
   group of its own, held to its timeout and killed with everything in its group when SIGINT or SIGTERM ends the
   command, which then ends as the signal ends it; read its SARIF or its exit status. A SARIF log not of version 2.1.0, or a result with no rule, no physical location or a coordinate below
   1, is a failed tool: no finding is dropped unjudged.
4. Key each finding: the item fingerprint of its line (the item that encloses it: a function, a method, a type),
   the whole file's for a result with no region, or the tool's `primaryLocationLineHash` when the file cannot be read.
5. Fold the working-tree lock.
6. Carry the records through git's renames since the earliest operation that accepted one, and the working tree's.
7. Judge: a key seen more often than accepted is new by the surplus; a record short at its path takes the same content
   found unaccepted elsewhere; one seen less often is resolved when its tool completed
   (unless it lists its rules and leaves this one out, which retires the record), and unjudged when its tool did not run or failed.
8. Keep the report: each run under its stamp, and the digest of every file fingerprinted.

## up and down

Both read the report and refuse when the commit or `asymptote.toml` moved since, or any file the judgement rests on
did: every tool input, every file a finding is in, and every file a record it judged is of, so a fix checked clean
and then undone is never drained. They refuse as well when a tool failed. `up` records
the new findings its selectors choose, each record counting what the lock already accepts under its key plus what
is new, in one operation whose parents are the lock's heads. `down` drops every record no finding of which occurs
and lowers one some of whose findings still occur; a rename projection the run cannot carry is dropped from its old
path. Either then appends a snapshot of the lock below every head once it holds 64 operations since its last snapshot,
so snapshots stay one in 64 operations. `--plan` previews planned additions or clears on stdout without writing
anything; `-n` (`--dry-run`) says on stderr what either would write and writes nothing.

`down` also records each new finding an in-source ignore suppresses, as a suppressed record whose reason is
`ignored in the source`: a finding fixed or ignored in the source with its reason is resolved, and an existing in-source ignore whose line fingerprint shifted is re-keyed in one `down` operation without `asymptote up --reason`.

`up` refuses a finding outside the workspace, `cannot accept a finding outside the workspace: <path>`: a path that is
absolute, climbs out of the product, or leads out of it through a link, which `check` names by where it leads.
