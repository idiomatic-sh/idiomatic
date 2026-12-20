# What protects Ryo before a performance change

This is the enforcement review for the open stack through #759. The [plan](PLAN.md) tracks unfinished families and remote results. A count is a snapshot. The obligations below come from the source tree, Cargo targets, shared contracts and the PR base.

## Review the dependency direction

Apply the [interface ownership skill](../../../.agents/skills/interface-ownership/SKILL.md) at every component boundary. Dependency inversion (DIP) means the consumer knows the contract and the adapter implements it. Dependency injection (DI) means the composition root supplies a configured implementation. An injected concrete adapter still couples the consumer to that choice. Check that the same consumer can run with another implementation selected at the edge. Verify the production selection reaches its children separately.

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
| Walk capabilities (#624, #639) | Unsupported named requests no longer need a fake writer. Note providers receive only the inputs they declare. | Required Rust methods and compile-fail tests protect both choices. Runtime tests check refusal count, untouched sinks and preserved note prefixes. |
| Key storage (#627, #636–637) | A failed allocation cannot supply an invented class or publish a partial table. | Owner tests force refusal and reset. Python caller tests challenge whole and keyed reads, staged writes and both early exits with balanced clocks. |
| Glob and TOML answers (#628, #630) | Bracket classes match Unicode characters. Invalid string tokens keep their spelling without claiming successful decoding. | Direct and bound predicate tests cover Unicode ranges and retries. The TOML owner checks invalid, empty and non-string values and the replay checks partial answers. |
| CLI rendering (#625, #640) | An adapter can output matching bytes yet use the wrong implementation. The contract checks behavior through the concrete type and the factory, including progress, failures and instrument identity. | The spec discovers each adapter and declares a checker path and shape. The compiled verifier requires a passing test for the expected member and matches its instantiated checker. No list of four implementations is needed. |
| Outbound ports (#353–355, #367–370) | The audit found a fake-only shared check in Python notes, nine indirect calls and three Python grammar implementations outside the standard layout. All 37 outbound ports now use the same convention across 51 adapters. | TM starts from modules and sources, requires the interface, factory, shared contract and adapter implementation, and checks a direct call in the owning test. The [compiled gate](../../../ci/scripts/checks/port_contracts.py) requires a passing Rust test reporting the matching checker and concrete adapter. No per-adapter enrollment list. |
| Expected answers and owner regressions (#298, #332–340, #354) | A missing projection column, wrong byte offset or incomplete output set can fail even when totals look plausible. | TM checks declarations. The runner requires pinned artifacts and every named comparison. The PR comparison detects lost expectations for existing workloads. Owner tests reproduce specific defects. Review must still establish that each expected value is independent and meaningful. |
| Catalog allocation (#641) | Rust test runner activity could count as a catalog allocation. An isolated executable observes only the two measured intervals and checks the profiler with a one-byte allocation afterward. | The ordinary contract runs the same workloads. Nextest discovers the contract and isolated probe. Each interval must preserve both cumulative and live allocation counts and bytes. |
| Timing and allocation (#229, #317–318) | Matched workloads expose CPU, wall and allocation regressions at a smaller scope. | The timing gate pairs five runs per arm. An increase above both 25% and 10 microseconds in four pairs triggers a confirmation window with reversed order. A repeated violation fails. New or changed work can lack a comparable baseline. Allocation suites apply only to their measured workloads. |
| Provider entries (#643–648, #652–658, #661) | Separate clocks identify the requested batch before later sorting, deduplication or rendering can hide an error. | Providers must declare an entry source. The compile-fail case rejects an omission. The replay checks the prior prefix, descending paths, repeated path and the number of entries appended. Other checks cover typed rows, byte offsets, cache reset and project answers. |
| Decimal exactness (#649) | A malformed decimal could compare equal after stripping every decimal point. | The owner test rejects a second point and protects normalized zero forms. Failed conversions can no longer invent zero. |
| Manifest readers and moves (#650–651) | A new provider inherits the manifest suite through a wildcard. Moving a covered item can no longer silently remove its check when Git recognizes the rename. | The compiled gate checks the concrete reader. Tests challenge incorrect report scope, duplicates and exactness. Move checks run before package filtering. |
| Nested timing (#659) | Adding a child timer previously stopped the checker from comparing the reported operation interval with the provider call. | The runner checks the first and last recorded points of a lent component. The CI verifier requires one dispatch and matches wall time and thread CPU to the production fill. |
| Source links (#660) | An unsorted fixture and differently ordered notes made a binary search return no source dependency. | The fixture now binds notes to sorted file identities and requires the link from `src/a.rs` to `src/b.rs`. |
| Independent CI results (#343, #367–368) | A lint failure no longer prevents test execution after successful setup. | The combined PR check reports both lint and test failures. Repository tests check that the Ryo test groups still invoke the contract, replay and timing commands. A queued run supplies no verdict. |

## What the later replay checks proved

At #753, the source inventory and Tastemaker agreed on all 766 placements. At #759, the [audit](../../../ci/scripts/checks/replay_audit.py) checked all 1,766 captures locally. Run `python3 ci/scripts/checks/replay_audit.py` to reproduce it. The same command is required in the local and PR groups.

The runner checks the original output, restores a stable reference, runs the operation again and changes the decoded expectation. The comparison must reject at least one value under the original check names. A panic, omitted check, unchanged reference edit or altered point count fails the audit. This proves sensitivity to the tested change. Reference provenance, completeness of individual comparisons and propagation of the recorder during a full lint run still require separate evidence.

At #737, Tastemaker and the source inventory agree on 14 missing service declarations. Separately, the local harness passed 897 component selections and 60 workflows at `d5a635ed7`. GitHub had queued the #737 run at the snapshot. The shared behavior audit remains open.

The composition root still chooses instruments. #725 lets a replay select one nested operation without forcing ordinary observers to time each scalar. The recorder rejects absent and duplicate dispatch. #727 makes the worker a constructor input for file handling in all nine providers. A suffix lookalike exercises the negative branch. The Rust note test counts index builds separately from assignments so one build cannot hide repeated work.

At #715, Tastemaker and the source inventory agree on the 35 remaining replay gaps. All 874 selected component operations and 60 workflows passed locally. The 65 ignored port parameters and nine default fallbacks are separate findings. The behavior audit and benchmark comparisons also remain open.

The manifest reader signature now carries the worker through both typed and registered routes. The [linked reader test](../../../projects/ryo/crates/languages/interface/src/project/concepts/linked/service_test.rs) uses two independent roots so a substituted worker is observable. All nine providers migrated. Adding a reader with the old signature fails compilation.

A Go child projection accepted a function literal in place of a declaration. The new check compares the syntax tree. Rust indexing tests distinguish zero builds from a single shared build. TypeScript checks field order, and Python verifies the parsed result after a change to the captured input. For streamed operations, the measured duration includes iteration and the consumer callback. It cannot establish which part of that pass caused a slowdown.

At #693, 708 of 766 placements have declarations. Ordered kind names in all nine providers are checked against pinned grammar spellings. Swapping names and repinning the file fails at the first differing index. The initial implementation passed the nine isolated checks but registered a second component dispatch in 114 existing selections. The new unit test checks the dispatch count during setup. The full workspace now passes 849 component checks and 60 workflows.

The Python version test uses the same type alias under two parser settings. A valid configuration change leaves the production clock intact, so the expected diagnostic is essential. It failed as intended when the replay selected Python 3.13 instead of 3.7.

At #683, 692 of 767 placements have declarations. Go coordinates must match exact line and column rows. TypeScript checks pattern parsing, syntax and child edges separately. Independent clocks prevent the parser alone from satisfying the child edge check. Both providers check the manifest decision. These additions retain every previously covered placement.

At #675, 687 of 767 placements have declarations. The workspace passed 824 independently selected operations and 60 workflows at `aa86c2d3f`. The new Go, TypeScript, Markdown and Python checks expose 16 operations at 15 additional placements. For instance, Python has separate positive and negative link decisions. Exact answers check the decision, a unit test checks whether linking ran, and the entry clock identifies the component responsible. A correct answer from an unrelated clock fails attribution.

#663 protects the comparison itself. A regression test loads two different verifier implementations in sequence and checks which one handles the second invocation. This keeps helper imports specific to their revision when a single audit compares several baselines.

At #661, 672 of 767 production placements have declarations, up from 652 at #640. The workspace run at `3c70b2450` passed 808 individually selectable component operations across 1,441 captures plus 60 workflows. A placement can expose several operations. The separate package checks included all 73 Rust selections and all 18 language interface selections.

An early candidate with a separate expected file changed the workload identity for 48 existing captures. The final append replay reads the pinned lexical inventory independently of the binary request. The comparison against #642 retains all 1,403 workloads and 4,356 common timing scopes. The expanded checker restores 32 operation comparisons affected by nested timers. New selectors still need their first baseline.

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

Run `python3 ci/scripts/checks/collection_contracts.py --base "origin/$BASE_REF"` for the operator, scalar, Rust link, manifest reader and CLI renderer suites. During iteration, run `python3 ci/scripts/checks/port_contracts.py --package "$PACKAGE"` for an outbound owner or `python3 ci/scripts/checks/component_replays.py --package "$PACKAGE" --case "$OPERATION"` for a single captured path. The unfiltered commands cover their full inventories. For timings use `python3 ci/scripts/checks/component_timings.py --base "origin/$BASE_REF"`. The complete workload command is in the [gate guide](README.md).

## What is still open

- The runtime gate checks the concrete type reported by a test-only fixture. It relies on the pinned Rust toolchain's test names and diagnostic type names. An absent or unrecognized report fails. A matching report cannot establish that every branch or error is asserted.
- CLI renderer coverage is separate from the 51 outbound port adapters. Audit the remaining contract families and nested services individually in the plan.
- The base check follows surviving paths and Git-detected moves within the Ryo workspace for covered collections. A full rewrite, a deletion or an unassigned family can escape move detection. A passing test can still have weak assertions. Keep the family audit, focused unit regressions and negative controls separate.
- No performance result is accepted until whole-program measurement, behavior checks, benchmark mismatches and relevant remote failures are resolved. Record a quiet baseline and recheck exact answers on the full workload for every proposed win.
