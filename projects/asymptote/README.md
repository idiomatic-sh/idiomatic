# Asymptote

Asymptote is a runner for dev tools, meant for both local and CI. What makes Asymptote different than traditional runners like [pre-commit](https://pre-commit.com) and [husky](https://typicode.github.io/husky/), is that it tracks the output of the tools it runs as state. This allows for new tools and rules to be introduced with violations, that can be progressively addressed over time. Other tools in the progressive code quality space include [Betterer](https://github.com/phenomnomnominal/betterer) and [Ratchets](https://github.com/imbue-ai/ratchets).

## Install

| Language | Command |
| --- | --- |
| typescript | `pnpm i -D @idiomatic-sh/asymptote` |
| python | `uv add --dev idiomatic-sh-asymptote` |
| rust | `cargo install --locked idiomatic-sh-asymptote` |

## Usage

### Set up

```console
$ asymptote init
...
```

`init` writes an `asymptote.toml`, an empty lock in `.asymptote/`, and a git pre-commit hook that runs `asymptote check --hook pre-commit`.

### Add a lint tool (SARIF)

```toml
[[tools]]
id = "ruff"
groups = ["lint"]
run = ["ruff", "check", "--output-format", "sarif"]
output = "sarif"
```

Each finding the tool reports is judged against the lock. Accepted findings live in `.asymptote/operations/*.lock`, one row each:

```toml
[[accepted]]
reasons = ["Existing backlog"]
records = [
  { tool = "ruff", rule = "F401", path = "src/app.py", level = "error", fingerprint = "ce8492c6238ed0db", count = 1, message = "`os` imported but unused", since_rev = "864c9c6e30c95e1dd443fc7cbfa2e624c7f6cbfa", since = "2026-10-26" },
]
```

The fingerprint does not depend on the line, so moving code does not make a finding new. A finding the lock does not hold fails the check.

### Add a perf tool (BMF)

```toml
[[tools]]
id = "bench"
groups = ["perf"]
run = ["cargo", "bench", "--bench", "lint"]
output = "bmf"
```

The tool prints the [Bencher Metric Format](https://bencher.dev/docs/reference/bencher-metric-format/). The lock keeps the best value of each benchmark's measure:

```toml
[[perf]]
reasons = ["Median of 3 rounds"]
records = [
  { tool = "bench", benchmark = "ruff", measure = "peak-megabytes", best = 546.0 },
]
```

A run fails when even the low end of its range is above the best. When even the high end is below it, the check lowers the best.

A measure that moves a little from run to run, such as a process's peak memory, is held to its best with a tolerance: the tool key `tolerance-percent` names each such measure and its whole percent, for a tool whose `output` is `bmf`:

```toml
[[tools]]
id = "bench"
groups = ["perf"]
run = ["cargo", "bench", "--bench", "lint"]
output = "bmf"
tolerance-percent = { peak-megabytes = 5 }
```

The tool prints plain values and the tolerance is the tool's definition, written once. By default measures are lower-is-better: a run fails when even the low end of its range is above `best × (1 + percent / 100)`; a run within it passes and leaves the best as it is, and a run whose high end is below the best still lowers it. For measures where higher is better (such as coverage or throughput), list them in `higher-is-better = ["line-percent"]`: a run fails when even the high end of its range is below `max(0, best × (1 - percent / 100))` and rewrites the best upward when even the low end is above `best`. A measure `tolerance-percent` does not name is held to its best exactly.

### Groups

`groups` is an array of one or more nonempty labels you choose. A tool in several selected groups runs once. `asymptote check` runs every tool, and `--groups` runs only the tools of the groups named. `[hooks]` maps a git hook to groups:

```toml
[hooks]
pre-commit = ["lint"]
```

### Workspaces

An `asymptote.toml` may name its `members` (and members may themselves declare nested `members`), and each member has its own `asymptote.toml` and lock:

```toml
members = ["projects/*"]
```

`asymptote check` runs the current manifest's tools and recursively every nested member's in sorted path order; inside a leaf member it runs that member alone. `[hooks]` and `asymptote` version pins are allowed only in the topmost `asymptote.toml` and are refused in nested members.

### Run

```sh
asymptote check                       # run every tool against the lock
asymptote check --groups lint,check   # run only these groups
asymptote check --tool ruff           # run only the named tool(s) (repeatable; also works on up/down)
asymptote check --plan                # preview RUN/SKIP tool selection without running tools
asymptote check --diff origin/main    # run checks for changes since origin/main against the lock
asymptote check --fix                 # run each tool's fix command first
asymptote up --reason "<why>"         # accept unresolved violations
asymptote down                        # clear resolved violations
```

A tool may declare one manifest-relative Git glob, such as `target = "crates/values/**"`.
`check --diff origin/main` selects it for committed changes since the merge base.
Use `check src/lib.rs` or a quoted Git glob for saved files, `check --diff working-tree` for on-disk changes since HEAD,
and `check --diff staged` (or `check --hook pre-commit`, read-only for the ratchet and rejecting `--fix`) for the staged index snapshot. These modes select tools in
the chosen groups whose target or lock records changed. Revision comparisons and full checks also run untargeted checks. See the [design guide](docs/README.md) for full details.

The lock is committed with the code. `up` and `down` each write a new file in `.asymptote/operations/`.

### Tool keys

| Key | Meaning |
| --- | --- |
| `id` | The tool's name in the lock and the output. Required. |
| `run` | The command, as a list. Asymptote runs CLIs on your `PATH`; it installs nothing. Required. |
| `groups` | One or more labels selected by `--groups` or `[hooks]`. |
| `target` | Optional manifest-relative Git glob used by `--diff` and the pre-commit hook. |
| `output` | `sarif`, `bmf`, or `junit`. Without it, the tool passes or fails on its exit code. |
| `fix` | The command `check --fix` runs first. |
| `timeout-seconds` | How long the tool may run. Default 600. |
| `tolerance-percent` | For a `bmf` tool: a table of measure name to how many whole percent from its best that measure may move before the run fails. Default 0 for every measure. |
| `higher-is-better` | For a `bmf` tool: a list of measure names whose higher values are better (floor ratchet). Unlisted measures default to lower-is-better. |

Each selected tool executes its literal argument vector on every check. Braces in an argument reach the command unchanged.
