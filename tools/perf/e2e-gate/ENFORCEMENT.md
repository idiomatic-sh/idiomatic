# What protects Ryo before a performance change

This is the enforcement review for the open stack through #622. The [plan](PLAN.md) tracks unfinished families and remote results. A count is a snapshot. The obligations below come from the source tree, Cargo targets, shared contracts and the PR base.

## What changed and what runs again

| Change | What we gained | What rejects a future regression |
|---|---|---|
| Full comparison inputs and exact findings (#197–216, #228, #247) | All 418 Ruff queries are in the benchmark. The Python and TypeScript comparisons can expose a wrong finding or span even when counts agree. | [Benchmark tests](../../../ci/scripts/checks/ruff_gate_test.py) check pack coverage and oracle behavior. The full workload checks exact answers when run. The PR check for the E2E runner checks compilation and syntax. Full corpus parity remains a separate release condition. |
| Composition and production clocks (#213, #218, #224–226, #231, #236) | The composition root chooses instruments. Nested calls can be attributed to the actual implementation, including keyed dispatch. | TM checks architectural roles and injection patterns. Rust checks bounds. The Rust recorder regression and selected replay checks catch a dropped kit, wrong owner, wrong call count or missing enclosing interval on covered paths. |
| Component discovery and selection (#200, #206–212, #220, #223, #312) | A captured input can serve several independently runnable operations. A workflow passing cannot substitute for a selected component. | Crate specs discover executable placements. TM reports missing declarations. The replay runner checks selected operations, expected capture identities, production entry, named results and final success. Uncovered placements keep the rollout open. |
| Shared relation behavior (#233–240) | 143 provider relation items have a typed shared behavior requirement. | The [provider spec](../../../projects/ryo/tastemaker/specs/provider-item-units) discovers collection members. The item contract checks the test wiring. Rust executes shared row and instrumentation checks. Ordinary and specialized keyed paths have separate replay obligations. |
| Operators and scalar functions (#610–614) | A green unit test can still call the wrong implementation. The [compiled gate](../../../ci/scripts/checks/collection_contracts.py) caught one such substitution even with matching answers. | The spec requires a direct shared check. CI runs the exact test for each item and matches the Rust checker and type to its owner. It also reapplies the base patterns to surviving items before any package filter. |
| Rust project links (#622) | A shifted file inventory forces all three readers to follow the right file identity. Missing child modules exercise the reported gap cause. | Tests bind each discovered link reader to its own typed receipt and check targets, owning package and missing modules. |
| Collaborator identity (#618) | A provider can add an instrument without marking same-named data in another package as a service. | The workspace rule checks the local struct path. A two-package scenario retains negative cases for wrapped trait objects, generic bounds and external paths. |
| Outbound ports (#353–355, #367–370) | The audit found a fake-only shared check in Python notes, nine indirect calls and three Python grammar implementations outside the standard layout. All 37 outbound ports now use the same convention across 51 adapters. | TM starts from modules and sources, requires the interface, factory, shared contract and adapter implementation, and checks a direct call in the owning test. The [compiled gate](../../../ci/scripts/checks/port_contracts.py) requires a passing Rust test reporting the matching checker and concrete adapter. No per-adapter enrollment list. |
| Expected answers and owner regressions (#298, #332–340, #354) | A missing projection column, wrong byte offset or incomplete output set can fail even when totals look plausible. | TM checks declarations. The runner requires pinned artifacts and every named comparison. The PR comparison detects lost expectations for existing workloads. Owner tests reproduce specific defects. Review must still establish that each expected value is independent and meaningful. |
| Timing and allocation (#229, #317–318) | Matched workloads expose CPU, wall and allocation regressions at a smaller scope. | The timing gate pairs five runs per arm. An increase above both 25% and 2 microseconds in four pairs triggers a confirmation window with reversed order. A repeated violation fails. New or changed work can lack a comparable baseline. Allocation suites apply only to their measured workloads. |
| Independent CI results (#343, #367–368) | A lint failure no longer prevents test execution after successful setup. | The combined PR check reports both lint and test failures. Repository tests check that the Ryo test groups still invoke the contract, replay and timing commands. A queued run supplies no verdict. |

## What the later replay checks proved

The local scan of #622 and an independent source inventory agreed on 641 of 767 production placements with declarations. At #588, 618 of 770 had declarations. Twenty-three gained coverage and three test helpers moved out of production roles. One placement can own several operations. At the local candidate `b316a7390`, 738 component selectors and 60 workflows passed across the workspace. That is 62 more individually runnable operations than at `333e49706`. The scalar tests and CI guard changed after this run.

Changing a partial report from file to project scope kept its one measured entry. Both the unit test and selected replay failed because they check the actual scope. The JSON and TOML checks first populate the model, then verify every buffer or collection after reset. Omitting a clear leaves observable stale data.

At #562 a constructor can borrow its instrument kit. TM verifies the generic bound on that implementation. A bound on a neighboring implementation or another generic cannot satisfy the rule. The typing service keeps its constant constructor and borrows the selected instruments when it runs.

The next two batches added checks for exact source locations, duplicate signatures, identity allocation, file order, token mapping and keyed Python reads. A changed error location can now fail even if the number of errors stays the same. These checks measure individual operations. Shared behavior checks for all implementations of a trait remain a separate obligation.

The planner now has coverage at all 47 discovered placements. The CLI checks four renderers and two commands through the caller’s instruments. Each incorrect expected answer failed after its digest was updated. The styled terminal regression checks both immediate and streamed output. Capturing a redirected answer exercises the pager decision. It does not launch an interactive pager.

Python’s route inventory test compares the exact discovered input paths with the frozen completeness records before measuring route behavior. The full provider run caught a fixture collision missed by the earlier library and replay runs. TM separately checks input placement in catalog relation directories. Both checks matter when adding replay data.

The timing gate repeats confirmed failures after subsequent build logs. A noisy simulated failure reached the Asymptote GitHub summary with both measurement rounds. Earlier remote exits still need diagnosis.

The SDK checks report bytes across two rounds, validation steps and names, ordered cache replacement and the complete file query result. Each wrong answer failed after its digest was updated. The edge dependency scenarios also fail if an SDK or CLI production dependency imports the replay runner, including under another name. These are local checks. A matching fixture digest alone cannot establish that an answer is correct.

The four validation placements now have separate checks for front checks, judging, dispatch and schema merging. Changing the winning declaration while preserving the number of columns failed the expected output on each saved corpus. Provider replays check that lazy work runs once across dependent fills. The planner checks that compatible projections actually share one physical scan. These controls detect redundant work or wrong answers before a wall time comparison.

The store pack tests rejected a substituted file value on all four corpora with the dispatch count unchanged. The planner tests distinguish early exits from paths that must reach the later stages. The #416 receipt test exercises shared contract reporting with and without collection enabled. The #417 runner fix restored test discovery for all nine provider conformance suites. These checks protect specific paths. The remaining placement and behavioral coverage gaps are separate entries in the plan.

## How to verify a change

Run the same commands as the product checks from the repository root. Use the actual PR base for comparisons.

```sh
asymptote check --format github --root projects/ryo --groups pr --diff "origin/$BASE_REF"
```

Run `python3 ci/scripts/checks/collection_contracts.py --base "origin/$BASE_REF"` for the operator, scalar and Rust link suites. During iteration, run `python3 ci/scripts/checks/port_contracts.py --package "$PACKAGE"` for an outbound owner or `python3 ci/scripts/checks/component_replays.py --package "$PACKAGE" --case "$OPERATION"` for a single captured path. The unfiltered commands cover their full inventories. For timings use `python3 ci/scripts/checks/component_timings.py --base "origin/$BASE_REF"`. The complete workload command is in the [gate guide](README.md).

## What is still open

- The runtime gate checks the concrete type reported by a test-only fixture. It relies on the pinned Rust toolchain's test names and diagnostic type names. An absent or unrecognized report fails. A matching report cannot establish that every branch or error is asserted.
- Four CLI render implementations use the separate `Render` contract. They remain outside the outbound port count. Other contract families and nested services are tracked individually in the plan.
- The base check protects surviving paths in the operator, scalar function and Rust link collections. Other families can still lose a spec assignment. Moving files outside the paths covered by the previous and current manifests, deleting a feature entirely or replacing a comparison with an assertion that always passes requires separate protection. Each discovered defect needs a focused owner regression and a negative control. The inventory and that review remain open.
- No performance result is accepted until the missing replays, behavior checks, benchmark mismatches and relevant remote failures are resolved. Record a quiet baseline and recheck exact answers on the full workload for every proposed win.
