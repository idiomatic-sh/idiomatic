# Ryo refactor handoff

**17 December 2026 · Engine [#1165](https://github.com/idiomatic-sh/idiomatic/pull/1165) · parent [#1164](https://github.com/idiomatic-sh/idiomatic/pull/1164) · GitHub stack #1125**

Branch `refactor/ryo-engine-worker-bindings` · [tip before this documentation update](https://github.com/idiomatic-sh/idiomatic/commit/69a61feb1dcf10dd7669d38a5f629f4c1f38690d) `69a61feb1dcf10dd7669d38a5f629f4c1f38690d` · TM `0.1.10` · Asymptote `0.2.4` · `idiomatic.arch/idiomatic-rust@0.3.16` · `idiomatic.ryo/injected-components@0.2.28`.

**Next action** — assign one owner to the shared rules before further Engine migration. Keep #1165 open. Replace this page’s status, evidence and counts after each batch. Keep history in PR descriptions. [PLAN.md](PLAN.md) is archived.

## Resume safely

Read [AGENTS.md](../../../AGENTS.md), [architecture](../../../.agents/skills/architecture/SKILL.md) and the [spec for the role](specs/README.md) first. Engine uses [domain](specs/domain.md). Use [enforce-with-tools](../../../.agents/skills/enforce-with-tools/SKILL.md) before editing rules or scaffolding. [TASTEMAKER.md](TASTEMAKER.md) and [ENFORCEMENT.md](ENFORCEMENT.md) are references for specific issues.

```sh
git fetch origin
git worktree list
# In the Engine worktree
git status --short --branch
git log --oneline 69a61feb1..origin/refactor/ryo-engine-worker-bindings
git diff --stat 69a61feb1 origin/refactor/ryo-engine-worker-bindings
gh pr checks 1165
df -h .
tm --version
asymptote --version
```

Expect this documentation change after the recorded tip. Reconcile any later work before editing. Preserve dirty worktrees and old performance branches. Reuse the TM cache and an absolute `CARGO_TARGET_DIR` for compatible builds. Run one full scan at a time.

## Verified status

- **Local Engine at `69a61feb1`** passed formatting, all-targets Cargo check, 280 unit tests, 13 allocation tests, 32 contracts, 51 component selections and 204 captures with wrong-answer controls. Zero workflows ran in that selection. Strict Clippy, workspace compilation, current full TM and final review remain open.
- **Remote** — [#1164’s Ryo job](https://github.com/idiomatic-sh/idiomatic/actions/runs/50038604536/job/154254780744) reported 695 Engine compiler errors. Check [#1165’s current run](https://github.com/idiomatic-sh/idiomatic/pull/1165/checks) against its exact head. The separate [TM pin PR #1130](https://github.com/idiomatic-sh/idiomatic/pull/1130) remains open.

### Last full Ryo inventory

Both columns used TM `0.1.10`, `idiomatic-rust@0.3.16`, `injected-components@0.2.28`, `test-imports@0.2.2` and the same [lockfile](../../../projects/ryo/tastemaker.lock) blob `1f541379c`. The latest scan predates the six commits through `69a61feb1`. Rerun before claiming further progress.

| Crate | Active at `c6ff44139` | Active at `fc7ea622b` | Suppressed at `fc7ea622b` |
|---|---:|---:|---:|
| Engine | 1,233 | 753 | 6 |
| Query | 779 | 890 | 1 |
| Validate | 72 | 72 | 0 |
| CLI | 245 | 245 | 1 |
| SDK | 436 | 434 | 1 |
| Operators | 0 | 1 | 0 |
| Table interface | 0 | 1 | 0 |
| Language interface | 0 | 1 | 0 |
| Python, TypeScript | 1 each | 0 each | 0 |
| Plan, Programs, Relations, RyoQL, Symbols, Tree, Column pool, Store | 0 each | 0 each | 0 |
| CSS, Go, HTML, JSON, Markdown, Rust, TOML | 0 each | 0 each | 0 |
| **25 crates** | **2,767** | **2,397** | **9** |

17 crates were clear. Suppressions fell from 12 to 9. Seven cover file length and two cover dynamic dispatch. Provider fixtures, profiler and replay had zero attributed findings. Record the commit, TM version, resolved spec versions and lockfile identity with every new inventory.

## 0. Fix the rules first

Open a separate PR against main for the shared TM assets. This work concerns versioned rules and specs. A change to the TM executable requires a separate reproducer. Keep the stack open. Verify the new versions on the stack and refresh the baseline before migrating more code. Test unpublished assets by applying the candidate asset diff in a disposable checkout of the stack. After the shared PR is accepted, bring those exact asset versions into the stack and update its lockfile. #1130 only changes CLI pins. Coordinate any merge separately.

| Asset | Required change |
|---|---|
| `no-cell-copies@0.1.7` | Replace Ryo writer names with a resolved writer contract or a placement role. |
| `static-domain-interfaces@0.2.3` | Remove the language-path exemption for six named traits. Check static dispatch uniformly. |
| `crate-public-surface@0.1.5` and CLI entry dispatch | Remove the runner-name exception. Recognize one runner with console and captured paths by structure. |
| `no-operation-dependency-params@0.1.7`, `no-dependencies-in-data@0.1.0` and both construction rules | Remove dependency name lists, concrete type lists and scratch-name shortcuts. Resolve contracts, implementations, retained state and factory ownership. Check hidden selection, callbacks, aliases, wrappers and interior mutability. Cover globals and item registration by role. |
| Ryo assets | Audit eight files matching `ryo_core`, `ryo_measure` or `ryo::linter`. Four are rule definitions. Check benchmark isolation, recorder construction, provider imports and benchmark companions. Distinguish queries from fixtures and history. |

**Naming is style.** Judge DI by who selects, constructs and owns each capability. The old frontier publisher lacked a trait. TM flagged the missing contract and factory but missed its construction inside dispatch. Test this with arbitrary names and a retained collaborator from a different component.

Use the [DI rule inventory](TASTEMAKER.md#di-rule-inventory) for the remaining acceptance cases. Keep rules small. Preserve existing scenarios and add renamed, indirect and negative examples. Plain data and caller-owned output buffers must pass. Validate each changed rule, template and owning spec, then run full `tm validate`. Version definitions and parent specs with changelogs. Check shared rules on TM and Asymptote. Run `tm update` in Ryo and inspect the lockfile.

Compare old and new assets on identical Rust sources with the same TM binary. Diff by path, rule, line and message, retaining duplicates. Investigate every addition and justify every disappearance. Publish the comparison and updated inventory.

## 1. Finish Engine, then its callers

**Each crate PR must leave the workspace compiling.** Include the minimum direct-caller adaptations for changed APIs. Keep each caller’s deeper migration in its own PR. If a change propagates further, stage the API change so it can compile at each step. Start with #1164. Reproduce its failure, isolate the minimal Engine compile fixes from #1165 and verify #1164 first. Reconcile #1165 with its updated parent and verify again before stacking another crate. Preserve existing work and avoid rewriting shared history. Keep checks enabled.

1. **Engine #1165.** The caller now supplies dispatch, frontier publication and demand. Prove an external replacement can use the scoped turn. Resolve the direct buffer-count helper, screening loans, imported callbacks, file-length suppressions and remaining TM findings. Check the three single findings outside Engine at their owners. Verify catalog widths, independent file-table expectations, path edge cases and cold dictionary behavior raised by Opus and Agy.
2. **Query.** First reproduce the increase on the historical revisions below. Verify which findings survived the minimal caller fixes and use the current public paths. From `c6ff44139` to `8189150f1`, all 109 added `test-imports` findings named 41 removed Engine root re-exports. The unchanged Query tests accounted for 38 in `points/main.rs`, 37 in `bdd.rs` and 34 in `allocations/main.rs`. Four other findings appeared and three disappeared. A later `HostCell` collision brought the net change to +111 at `fc7ea622b`. Query source, both asset trees and the lockfile were identical. Compare [Engine’s exports](../../../projects/ryo/crates/engine/src/lib.rs) and its changed domain assignment before attributing the increase to TM.
3. **Validate, then CLI and SDK.** Give each its own PR. Both edges depend on both workflows. Prove real composition, static dispatch, substitution and end-to-end recording.
4. **Recheck every crate.** Require zero active TM findings, zero suppressions, local and remote checks, direct and whole-program measurements, independent expected results and failing negative controls. Summarize what is enforced before tuning.

## Working agreement

- Use [interface ownership](../../../.agents/skills/interface-ownership/SKILL.md) and [testing contracts](../../../.agents/skills/testing-contracts/SKILL.md). Run `tm explain` on the target. Generate the whole role in a disposable copy, port behavior and proofs, wire the caller and delete obsolete code. Record the scaffold command in the PR.
- Follow [Asymptote](../../../.agents/skills/asymptote/SKILL.md). Start with `tm check <path>` from `projects/ryo` and `asymptote check --groups no-compile`. Compile early for a concrete integration blocker. Before stacking, run `cargo check --locked --workspace --all-targets --all-features` and the full PR selection against its actual base.
- Split disjoint work after interfaces settle. Prefer GPT-6.3 Astra medium when available. Otherwise use an available coding model and record it. Push checkpoints on the owning branch. Link new PRs with `gh stack link 1125 <number>`.
- Follow [adversarial review](../../../.agents/skills/adversarial-review/SKILL.md). Give Claude Code Opus and Agy Neon the same revision independently. Retry an unavailable reviewer, then obtain a fresh independent review from another harness. Record the substitution and keep the requested review pending until it runs or the user accepts the substitute.
- Record local checks, review decisions and GitHub checks separately. Never merge the stack or weaken a gate.

## Performance after enforcement

Use [perf iteration](../../../.agents/skills/perf-iteration/SKILL.md). Verify exact findings and spans, fast checks and one-file edits. Run Ruff on Django and Dagster (418 rules), Oxlint on VS Code and TypeScript (96 rules), Clippy on Ruff and Polars (70 rules), and the fixed TM benchmark on Ryo (366 rules). Refresh stale 413-rule Ruff captures. Establish quiet cold and warm wall, CPU and peak RSS baselines at one and ten workers. Test [#194](https://github.com/idiomatic-sh/idiomatic/pull/194), [#195](https://github.com/idiomatic-sh/idiomatic/pull/195) and [#196](https://github.com/idiomatic-sh/idiomatic/pull/196) separately on the updated stack. Aim for native parity or better.

| Workload | Target |
|---|---|
| Full live Ryo TM scan, cold | Proposed migration target under 6 minutes on the same machine. The `fc7ea622b` scan took 8 min 53 s. Record cache state separately. |
| Fixed TM-on-Ryo benchmark, cold | [Checked-in ceilings](budgets.toml) of 33 s and 2,000 MB at one worker, 15 s and 2,100 MB at ten. |
| Fixed TM-on-Ryo benchmark, warm | Aim below 0.25 s and 50 MB. |

## Appendix · Inventory and verification commands

For a full scan, run the following from the **repository root** on a clean snapshot. Save the status as well as the JSON. Exit 0 indicates success. Exit 1 can indicate findings or a refused input, so require a valid report. Exit 2 indicates a tool error. The package mapping includes zeroes and preserves unmatched paths.

```sh
git status --short
git rev-parse HEAD
report=$(mktemp -d)
echo "$report"
(cd projects/ryo && cargo metadata --locked --no-deps --format-version 1) > "$report/packages.json"
rc=0
tm --root projects/ryo --json check > "$report/tm.json" || rc=$?
echo "TM exit $rc"
python3 - "$report" "$rc" <<'PY'
import json, sys
from collections import Counter
from pathlib import Path

directory = Path(sys.argv[1])
packages = json.loads((directory / "packages.json").read_text())["packages"]
roots = {Path(p["manifest_path"]).parent.relative_to(Path.cwd()) for p in packages}
report = json.loads((directory / "tm.json").read_text())
rc = int(sys.argv[2])
if (rc not in (0, 1) or report.get("workspace") != "ryo"
        or not all(isinstance(report.get(k), list) for k in ("findings", "suppressed"))
        or not report.get("rules") or (rc == 1 and not report["findings"])):
    raise SystemExit("Invalid scan. Inspect TM diagnostics before reporting counts.")
counts = []
for key in ("findings", "suppressed"):
    group = Counter()
    for finding in report[key]:
        path = Path(finding["path"])
        if not path.is_absolute() and path.parts[:2] != ("projects", "ryo"):
            path = Path("projects/ryo") / path
        if path.is_absolute():
            path = path.relative_to(Path.cwd())
        owner = next((p for p in (path, *path.parents) if p in roots), Path("workspace"))
        group[owner] += 1
    counts.append(group)
print("active suppressed package")
for root in sorted(roots.union(*counts)):
    print(*(c[root] for c in counts), root)
print(*(sum(c.values()) for c in counts), "total")
PY
```

For package and PR verification, run the following from `projects/ryo`. Use the real parent of the current PR and replace the PR number and package for the next crate. #1165 currently targets #1164 on `refactor/ryo-checked-worker-loans`.

```sh
pkg=idiomatic-sh-ryo-engine
PR_BASE=$(gh pr view 1165 --json baseRefName --jq .baseRefName)
test -n "$PR_BASE" || exit 1
git fetch origin "$PR_BASE"
cargo fmt --check -p "$pkg"
cargo check --locked --workspace --all-targets --all-features
cargo clippy --locked --all-features --all-targets --no-deps -p "$pkg" -- -D warnings
cargo test --locked --all-features -p "$pkg" --lib --tests
cargo test --locked --all-features -p "$pkg" --doc
(cd ../.. && cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- check --package "$pkg")
(cd ../.. && cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package "$pkg")
GITHUB_BASE_REF="$PR_BASE" asymptote check --groups pr --diff "origin/$PR_BASE" --format github
```

Repeat the package checks for each direct caller touched in the PR. The targeted Engine tests exclude benchmark and binary coverage. Use the package’s actual targets for CLI or crates without a library. Run all required timing, allocation and replay jobs. Check the plan and raw diagnostics even if a ratchet passes. Verify the complete workspace with `asymptote check` from the product root at the integrated stack tip before tuning.
