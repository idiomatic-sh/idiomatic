# Finish Ryo’s Tastemaker refactor

**Handoff · 17 December 2026 · Engine in progress.** Resume on [refactor/ryo-engine-worker-bindings](https://github.com/idiomatic-sh/idiomatic/tree/refactor/ryo-engine-worker-bindings). The branch is backed up on GitHub. Engine has no PR yet. Its parent is [#1164](https://github.com/idiomatic-sh/idiomatic/pull/1164) at `c6ff44139` on GitHub stack #1125. Leave the stack open.

**First action** — read the [repository instructions](../../../AGENTS.md), [architecture skill](../../../.agents/skills/architecture/SKILL.md) and [Engine’s domain spec](specs/domain.md). Check the worktree and refresh the full inventory below before assigning work. The counts are older than the code. Use [PLAN.md](PLAN.md) for ongoing status, [ENFORCEMENT.md](ENFORCEMENT.md) for proof requirements, [SERVICE-MIGRATION.md](SERVICE-MIGRATION.md) for history and [TASTEMAKER.md](TASTEMAKER.md) for separate tool and asset issues.

## Resume safely

```sh
git fetch origin
git worktree list
# In the existing Engine worktree, or a fresh checkout of the branch above
git status --short --branch
git log -1 --oneline
git merge-base HEAD origin/refactor/ryo-checked-worker-loans
git diff --stat origin/refactor/ryo-checked-worker-loans...HEAD
df -h .
tm --version
asymptote --version
```

This environment uses a bare repository at `/workspaces/idiomatic`. Find the worktree by branch. Preserve uncommitted work, especially the old performance worktrees. Set an absolute `CARGO_TARGET_DIR` outside disposable worktrees and reuse it for compatible builds. Remove only confirmed disposable build outputs. Avoid concurrent full scans or duplicate large builds.

Use the published **TM 0.1.10** binary with Ryo providers 0.2.4 and **Asymptote 0.2.4** on the stack. Both local TM binaries and the nine versioned manifests on this branch were checked. The installer reads the root pin. From the repository root use `uv run --script tools/install.py --profile pull-request` if needed. Check for other worktrees sharing the installation first and verify both executables afterward. The separate main-branch pin [PR #1130](https://github.com/idiomatic-sh/idiomatic/pull/1130) passed [CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/50042045298) at `464a1c89d` and remains open. Older branches can still select older versions.

## Evidence to carry forward

| Checkpoint | What was verified |
|---|---|
| [Parent #1164](https://github.com/idiomatic-sh/idiomatic/actions/runs/50038604536/job/154254780744) | Remote Ryo job failed. Its log includes 695 Engine compilation errors after the upstream API changes. Keep the caller fix in Engine. |
| [Full workspace scan](https://github.com/idiomatic-sh/idiomatic/commit/8189150f1f4b79a81fc00547f58c70c13ae4ffbb) | 2,479 active findings and 9 suppressions. See the table below. |
| [Integrated Engine](https://github.com/idiomatic-sh/idiomatic/commit/690178d64f18f95a68ac2636d6af866939d4a094) | Local Engine tests passed, 279 unit, 13 allocation and 32 contract. The runner verified 50 individually selected components and 0 workflows. The audit verified 200 captures and wrong-answer controls. |
| [Formatting](https://github.com/idiomatic-sh/idiomatic/commit/9cda0f2410df3393d27ce937e9abc3b5e085e24f) | Package rustfmt applied and checked after the integrated run. Strict Clippy, current full TM, final dual review and Engine PR CI remain open. |

The screening split moved the `ScanChecks` measurement to `screening_pass/service/context.rs`. Six audit diagnostics exposed stale entry paths. The four corpus manifests now point to the production call site and the audit passes. Keep the expected artifacts independent. A passing replay proves only the selected operation and its checked outcomes. TM can still flag uncovered methods. Ignore prior isolated fixture counts when reporting full-package results.

## Last comparable workspace scans

The first column is [the parent](https://github.com/idiomatic-sh/idiomatic/commit/c6ff441397855c320a64eeda4b4d3aefe9b1f253). The second is the **earlier Engine snapshot**, before the file session, screening, cross-file and test changes listed above. Both scans used TM 0.1.10. Paths are attributed to the deepest Cargo package root.

| Crate | Active at `c6ff44139` | Active at `8189150f1` | Suppressed at `8189150f1` |
|---|---:|---:|---:|
| Engine | 1,233 | 836 | 6 |
| Query | 779 | 889 | 1 |
| Validate | 72 | 72 | 0 |
| CLI | 245 | 245 | 1 |
| SDK | 436 | 434 | 1 |
| Operators | 0 | 1 | 0 |
| Table interface | 0 | 1 | 0 |
| Language interface | 0 | 1 | 0 |
| Python | 1 | 0 | 0 |
| TypeScript | 1 | 0 | 0 |
| Plan, Programs, Relations, RyoQL, Symbols, Tree, Column pool, Store | 0 each | 0 each | 0 |
| CSS, Go, HTML, JSON, Markdown, Rust, TOML | 0 each | 0 each | 0 |
| **25 Ryo crates** | **2,767** | **2,479** | **9** |

**17 of 25 were clear.** Provider fixtures, profiler and replay also had zero attributed findings in this scan. The workspace dropped 288 active findings and three suppressions. Seven remaining suppressions concern file length in Engine and Query. Two concern `dyn` in CLI and SDK. Resolve each suppression in the PR for its owning crate. Compare reports by path, rule and message with multiplicity, since line numbers shift. That comparison removed 964 findings and added 676.

- **Engine** dropped 397. Of the 836 remaining findings, the largest groups were imports at top (117), replay coverage of interface methods (100), dependencies in data (88), direct type imports (86), collaborator parameters (73) and service operations on traits (59). Recount after the recent moves.
- **Query** gained 110 despite no caller edits. There were 109 newly reported test imports. Recheck workspace resolution, including `SpreadService`, before changing any consuming crate.
- **Three single findings** were duplicate names `FactPredicate` in Operators and `TranslationPoint` in Table, plus `NamedWriter` construction in the language interface. Trace each to its declarations and the declaring component. Fix Engine-owned collisions here. Track genuine upstream defects with their owners. Avoid renaming solely to bypass a check.

## Seven repository skills

Read the actual files on the working branch. Sessions may start without them loaded.

| Skill | When to use it |
|---|---|
| [architecture](../../../.agents/skills/architecture/SKILL.md) | First. Choose the closed crate shape, public boundary and composition root. Follow the [design examples](specs/README.md). |
| [enforce-with-tools](../../../.agents/skills/enforce-with-tools/SKILL.md) | Before editing a component. Explain, scaffold, port, remove the old path and prove the replacement. Fix missing architecture in shared assets first. |
| [interface-ownership](../../../.agents/skills/interface-ownership/SKILL.md) | Before a signature change. Identify who owns the contract, who selects the implementation and where the swap is demonstrated. |
| [asymptote](../../../.agents/skills/asymptote/SKILL.md) | Pick the smallest fast check, inspect its plan, then reproduce CI against the real parent. |
| [testing-contracts](../../../.agents/skills/testing-contracts/SKILL.md) | Carry unit, shared contract, substitution, allocation, integration and independent replay checks with the implementation. |
| [adversarial-review](../../../.agents/skills/adversarial-review/SKILL.md) | Review each lift and final PR revision. Follow the additional two-reviewer requirement below. |
| [perf-iteration](../../../.agents/skills/perf-iteration/SKILL.md) | During migration, preserve working instruments, replays and budgets. After enforcement, profile the full program and replay the hottest component. |

## Next work in dependency order

1. **Finish Engine on this branch.** Its assignment is `idiomatic.ryo/domain-crate` in [tastemaker.toml](../../../projects/ryo/tastemaker.toml). Preserve the checked worker loans from #1164. Settle shared interfaces first, then parallelize by disjoint paths. One coordinator owns shared interfaces, fixtures, integration and the status log. Use GPT-6.3 Astra at medium effort where available.
2. **Query and Validate each get a separate PR** after Engine contracts settle. Start with Query. Migrate each workflow’s inbound use cases, application services, outbound adapters and boundary errors as one unit. Follow [workflow](specs/workflow.md) and [composition](specs/composition.md).
3. **CLI and SDK each get a separate PR** once both workflows are stable. Both depend on Query and Validate. Follow [CLI](specs/cli.md) and [SDK](specs/sdk.md). Prove real top-level selection, replace both remaining dynamic dispatches and exercise the complete instrumented graph.
4. **Recheck all packages.** Resolve remaining findings at the owner. Keep completed caller changes, leave future caller migrations in their own PRs and record temporary downstream failures. Never merge or disable a check to make the stack look green.

### Engine work split

| Owner | Inspect first | Required proof |
|---|---|---|
| Integration | `scan/concepts/evaluation` constructs `RuleDispatchService`, which constructs `FrontierPublisher`. Trace `NodeCompletion::finish` and worker state in `rule_eval`. | Move selection to the caller. Bind reusable capabilities once and borrow them through typed sessions. Prove a substituted nested policy reaches production. Preserve missing crossing metadata and malformed-step refusal regressions. |
| Inputs and screening | `file_visit`, `file_inputs`, `screening_pass`, `upfront_fill`, `file_relations` and `answers`. Check the recent module split against placement and constructor rules. | Resolve `FileFillService`, `FileScreeningService` and the location of `GroupScreeningServicePort`. Keep table readers out of request records. Check first production entry and cold versus reused workers. |
| Cross-file | `cross_file`, `spread` and `project_tables`. Check imported operator callbacks, prefilled inputs with unused parameters, witness and file-table replay routes, and opaque population construction. | Exercise actual file-local and whole-project paths. Preserve packed-ID refusal and nonzero binding identity. Avoid fake calls or meaningless reads that only satisfy a rule. |
| Evidence | `screen`, `scan`, `demand`, `file_lend`, fixtures and benches. Reconcile the full scan with focused results. | Check lifecycle, reuse and release. Separate first-use allocations from repeated work and check end-of-job release. Rerun package checks after integration. |

Both duplicate type names and the writer name from the construction finding also occur inside Engine. Start at `screen/concepts/fact_words/types.rs` and `scan/concepts/file_relations/{types,service}.rs`. Reproduce a suspected name-resolution bug with two unrelated crates before changing shared assets. Log tool defects separately from asset defects.

## How to migrate one component

1. From `projects/ryo`, run `tm explain crates/engine/src/file_visit/interface.rs` or the actual target. Inspect its scopes and placement. In a **disposable worktree at the same commit**, move the old component aside, preserving its manifests and the rest of the workspace. TM skips files that already exist. For this example the concept scope reports `tm scaffold idiomatic.arch/concept --at crates/engine/src/file_visit`. Confirm the whole role and children with `tm explain`, passing required captures with `--set name=value`. Diff the generated tree against the original. A single interface template only emits that part.
2. Fill the scaffold with the existing behavior, signatures, error paths, tests, expected artifacts and instrumentation. Port the result into the owning crate. Wire the new path there, then remove the superseded path. Remove every `tastemaker-delete` instruction. Never discard the original working copy to generate a scaffold.
3. The final caller selects concrete services, readers, writers, stores, reusable scratch, configuration and instruments. Each selectable component, including a nested service, outbound adapter or executable item, has its own contract and `factory::new`. Bind only the dependencies it uses. The crate facade forwards its typed inputs. Each CLI command or SDK entry has one `composition::build` forwarding to its factory. Keep one wiring path for production, tests and replays.
4. Operations take runtime data. A caller-owned output for this invocation is data. Worker-owned storage, callbacks and collaborators belong on the constructed service or a scoped loan from it. Avoid dependency bags, private implementation choices, process globals, `dyn` and hidden defaults. Use `*UseCase` inbound, `*OutboundPort` outbound, `*ServicePort` for services, `*Item` for collection contracts and `*Adapter` for outbound implementations. Keep pure calculations local. Core must stay independent of providers, rules and benchmarks. Providers must stay independent of rules and benchmarks. Prefer borrowed values and static dispatch. Expose only the contracts, factories, typed requests, results and errors the selecting caller needs. Keep concrete implementations and internal records private. Crate READMEs cover purpose and a public API example.
5. Add a focused unit regression per defect, one shared behavioral checker per contract run against every implementation, and substitution tests through the actual constructor. Preserve independent replay selection, production entry, attributable measurements and SHA-256 checked expected artifacts. A wrong answer, missing measurement or disconnected recorder must fail. Track workflow coverage separately.
6. If the generated pattern is wrong, isolate a shared fix from crate changes and land it on the stack first. Fix the owning [shared assets](../../../tastemaker) or [Ryo assets](../../../projects/ryo/tastemaker). Keep rules small and structural. Discover instances by role. Avoid project identifiers and lists of dependency names in shared rules. Let Rust tests check behavior. Validate changed assets and parents, prove missing pieces and invalid placements fail, then validate the filled scaffold and run full `tm validate`. Record the changed baseline before resuming code changes.

## Checks and repeatable inventory

Use one stable worktree to retain TM’s cache. A filtered report can still require wider analysis. Asymptote paths select tools. They do not automatically pass a path to TM. From `projects/ryo` run the smallest useful checks first.

```sh
tm check crates/engine/src/file_visit
tm check crates/engine
asymptote check --groups no-compile --plan
asymptote check --groups no-compile
```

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

Once the owning crate has zero findings and suppressions, run the expensive checks. Compile earlier only for a specific integration blocker. Record why. From `projects/ryo` use the real parent of the current PR and replace the package for the next crate.

```sh
pkg=idiomatic-sh-ryo-engine
PR_BASE=refactor/ryo-checked-worker-loans
git fetch origin "$PR_BASE"
cargo fmt --check -p "$pkg"
cargo clippy --locked --all-features --all-targets --no-deps -p "$pkg" -- -D warnings
cargo test --locked --all-features -p "$pkg" --lib --tests
cargo test --locked --all-features -p "$pkg" --doc
(cd ../.. && python3 ci/scripts/checks/component_replays.py --package "$pkg")
(cd ../.. && python3 ci/scripts/checks/replay_audit.py --package "$pkg")
GITHUB_BASE_REF="$PR_BASE" asymptote check --groups pr --diff "origin/$PR_BASE" --format github
```

The targeted Engine tests exclude benchmark and binary coverage. Use the package’s actual targets for CLI or crates without a library. Run all required timing, allocation and replay jobs. Check the plan and raw diagnostics even if a ratchet passes. Verify the complete workspace with `asymptote check` from the product root at the integrated stack tip before tuning.

## Review, publish and finish

- Push checkpoints regularly. One ready PR per crate, based on its immediate predecessor. Keep review changes on that branch. Check for an existing PR before creating one. For Engine use `gh pr list --head refactor/ryo-engine-worker-bindings`. After creating the PR with the correct base, use `gh stack link 1125 <number>` and verify its base and checks. Never force-push over another agent or merge the stack.
- Give **Claude Code Opus** and **Agy Neon** independent read-only reviews of the same revision for every lift and PR. Use fresh sessions. Ask for a failing example and source location. Include enough context to see prior commits. Check findings against the integrated code and rerun both reviews on relevant fixes. Record unresolved issues, unavailable reviewers and CI failures honestly. Earlier patch reviews do not clear the whole Engine branch.
- Update [PLAN.md](PLAN.md) after each batch with branch, SHA, PR, scaffold command, before and after counts, local checks, reviewer verdicts, remote CI and next owner. Watch `gh pr checks <number>`. Keep improving the owning crate while waiting. An owned failure blocks readiness. For a failure confined to an unmigrated caller, save the failing job and assign it to that caller, then proceed to its PR. Rerun the full gates on the integrated stack tip. Keep the earlier failure in the record.
- **Exit gate for the integrated stack before performance work** — zero active TM findings, zero suppressions, complete local and remote tools, real edge substitution, correct replays and end-to-end CPU, wall, allocation and peak memory evidence. Demonstrate what fails if a component, expected output or recorder is missing. Summarize enforcement gains for the user before tuning.

### After the gate

Verify exact findings and spans for Ruff on Django and Dagster (418 rules), Oxlint on VS Code and TypeScript (96), Clippy on Ruff and Polars (70), and Tastemaker on Ryo (366). Refresh stale 413-rule captures separately. Keep fast and one-file incremental checks. Establish quiet one- and ten-worker cold and warm baselines. Reapply [#194](https://github.com/idiomatic-sh/idiomatic/pull/194), [#195](https://github.com/idiomatic-sh/idiomatic/pull/195) and [#196](https://github.com/idiomatic-sh/idiomatic/pull/196) individually at the updated stack tip. Profile, select a hypothesis, replay it, then verify the full matrix. Target parity or better with native tools and warm TM on Ryo below 0.25 s and 50 MB. Keep parked work out of scope.
