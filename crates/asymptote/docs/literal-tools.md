# Proposed Asymptote 0.2.0 tool contract

1. **No variables.** One `[[tools]]` entry declares one tool ID and one command. Asymptote passes `run` and `fix` arguments verbatim. Braces in a regex, a shell argument or a filename have no substitution meaning to Asymptote.
2. **Use `target` to identify changes.** A tool can declare one manifest-relative Git glob. It matches changed paths to that tool. Each match selects the same ID and command, even when several files match.

```toml
[[tools]]
id = "test/table"
group = "check"
target = "crates/domain/idiomatic-sh-ryo-table/**"
run = ["cargo", "test", "--locked", "-p", "idiomatic-sh-ryo-table"]
inputs = ["crates/domain/idiomatic-sh-ryo-table", "Cargo.toml", "Cargo.lock"]
```

| Run | Proposed selection within the requested group |
| --- | --- |
| `asymptote check --groups check --since origin/main` | Match paths changed between the merge base and HEAD. Keep the existing accepted-findings comparison for that revision. |
| `asymptote check --hook pre-commit` | Match staged paths. Unstaged edits do not select a tool for the commit. |
| `asymptote check --groups check` | Select every tool in the group. |

A tool without `target` remains eligible on every run of its group. For selected tools, `inputs` identifies the files used to decide whether a cached result is still valid. A matching glob never supplies values to command arguments or creates additional IDs.

**Cold-cache example.** A PR changes only `crates/domain/idiomatic-sh-ryo-table/src/lib.rs`. The group has the table entry above and an equivalent `test/symbols` entry targeting the symbols directory. With `--since origin/main`, Asymptote executes `test/table` once and skips `test/symbols`, even in a fresh checkout. Asymptote 0.1.3 runs both tools in that situation because `--since` currently selects only the findings baseline.
