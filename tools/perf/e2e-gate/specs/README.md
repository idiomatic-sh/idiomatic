# Ryo crate designs

The final caller chooses implementations, settings and instruments. The public factory accepts typed dependencies, and each private factory binds only the inputs its component uses. Keep concrete implementations private. The caller can substitute either the archive or the weighing service through the same production entry. See [construction and recording](composition.md) for the complete experiment.

```rust
// At the edge
let archive = storage::factory::new(source, ArchivePosition(1), kit.clone());
let operation = weighing::factory::new(archive, kit.clone());
let plan = atlas::factory::new(operation, kit);
let result = plan.plan(request)?;
```

## What one command generates

Select the domain parts that exist and scaffold the owning crate. On TM 0.1.6, [workflows need three more commands](workflow.md) to generate the selected children. The spec supplies their modules, factories, tests and workload files. The CLI and SDK generate a benchmark target with a `compile_error!` where the author must connect the dispatcher. A new capture adds a manifest. It does not generate a working replay or its expected output. Supply the real implementations, dependencies, measurement points, fixtures and independent answers. A draft with empty behavior slots must still fail its checks.

These counts come from fresh directories with the same selections on hosted TM 0.1.6 and the [unreleased child selection fix](https://github.com/idiomatic-sh/idiomatic/pull/854). They exclude an optional new capture. Adding `--set case=check/input` wrote one more file at `tests/fixtures/check/input/case.toml` in every row on both versions. Reuse a suitable existing capture when possible. Every component still needs its own runnable selector.

| Crate spec | Selected example | TM 0.1.6 | Candidate | Generated structure |
|---|---|---:|---:|---|
| [Domain](domain.md) | Ledger with one operation | 30 | 30 | Service, interface, factories, contract suite, allocation suite and replay |
| [Domain adapter](domain-adapter.md) | Vault with one operation | 28 | 28 | Implementation, factories, tests against the owner’s interface and replay |
| [Workflow](workflow.md) | Atlas with one use case, application service, port and adapter | 20 | 47 | On 0.1.6 run the three nested commands to reach 47 |
| [Language](language.md) | Grove with one syntax adapter and one relation | 106 | 106 | Both use cases, adapter and relation factories, proofs and registry |
| [CLI](cli.md) | One command | 45 | 45 | Command, interface, composition, factory and tests |
| [SDK](sdk.md) | One entry | 18 | 18 | Entry, interface, composition, factory and tests |

When generating the first package under a completely empty kernel group, 0.1.6 also misses the parent. The [updated candidate](https://github.com/idiomatic-sh/idiomatic/commit/fb28101d595188136d8d196635a169e6a56444b6) generated the same six examples from empty directories.

The six candidate examples generated 274 files in total. Selecting a new capture in each raised that to 280. We edited all 20 generated `factory.rs` files and repeated the six commands. All 280 file hashes matched the edited tree. To add a new selected component, rerun the scaffold and check existing module declarations. TM preserves existing source.

After the extra workflow commands, both trees had the same paths. Only whitespace differed in two module declarations. These are file counts. For example, the [language design](language.md) leaves two inputs and four frozen reference files to the author.

### What remains after scaffolding

* **Choose the instances.** Supply the operations, adapters, relations and capture paths the domain needs. The spec owns their layout and discovers the resulting directories. The workflow commands above are still required on TM 0.1.6.
* **Fill the marked dependencies and behavior.** A generated item includes its constructor, contract implementation and local cases. The generated Ryo CLI [build script](cli.md#ryo-provider-registration) produces `src/languages.rs` from the linked provider crates during the build. In a disposable workspace, the script refused a missing Cargo dependency, generated the registry after the dependency was supplied, reproduced the same bytes and refused to overwrite an authored file.
* **Supply independent evidence.** The six draft replay manifests produced six missing-output findings and 90 unfilled capture fields. Fill in the input, expected output and measured path. An empty or generated answer cannot establish correctness. The [language example](language.md) checks a nonempty result as well as a boundary case.

## What each spec must prove

The spec owns the behavior, its boundary and the evidence for both. Discover the implementation once. Every new sibling must inherit the same checks. The [testing skill](../../../../.agents/skills/testing-contracts/SKILL.md) describes the checks and the [tooling skill](../../../../.agents/skills/enforce-with-tools/SKILL.md) describes how to prove the spec rejects omissions.

| Obligation | What a new role owes | How to verify it |
|---|---|---|
| Unit behavior | Cases for real inputs, failures and each fixed defect | Delete the role’s unit test. TM must identify the owner. Run the reduced regression before and after its fix. |
| Shared behavior | Each implementation runs its contract with independent expectations | Add another adapter or item. Verify skipping the shared checker fails. |
| Construction | The real factory receives the chosen dependencies | Change only the injected instance. Assert the result and the recorder trace, including child calls. |
| Replay | A distinct selector, production path, checked artifacts, named comparisons and points | Run the operation alone. The replay audit must reject a changed expected answer. |
| Performance | Attributable timings, counts and allocation measurements | Compare with the same workload on the parent and confirm the effect on the full program. |
| Tooling | Checks selected locally and on the PR | Check the actual Asymptote plan. Removing a required runner or silently skipping an implementation must fail. |

All six Ryo crate designs inherit one [selection of executable roles](../../../../projects/ryo/tastemaker/specs/injected-components). The [evidence spec](../../../../tastemaker/specs/component-evidence) applies that selection to unit and replay checks together. Each Ryo crate spec requires unit evidence, an operation for each executable role and pinned expected comparisons. A single manifest can serve several selectors. The capture layout belongs to the [shared Ryo component spec](../../../../projects/ryo/tastemaker/specs/injected-components). From `projects/ryo`, scaffold a new capture only when existing fixtures cannot represent the workload.

```sh
tm scaffold replay-case --at crates/edges/sdk --set case=ports/anchor
```

The scaffold marks inputs, output provenance, hashes, operation names, production source, point counts and comparisons for completion. The runner checks the actual bytes and recorded behavior. A passing TM scenario establishes a structural obligation. Executed evidence remains necessary.

Each package identifies a capture by its operation and the SHA-256 digest of its manifest. Share fixture data across selectors. Copying an identical manifest to a second directory produces the same identity and fails both readers. The [runner](../../runners/replay/src/suite.rs) reports named counters on each timed point. A measured run must supply every named comparison, operation count, active point, outcome and clock. The [audit](../../../../ci/scripts/checks/replay_audit.py) also requires a rejected wrong answer after the unchanged case passes.

The [PR tools](../../../../projects/ryo/asymptote.toml) run port and collection contracts, individual replays, wrong-answer checks, timings and public API checks. The [service rule](../../../../tastemaker/rules/service-contract-test/0.1.1/rule.toml) and [inbound rule](../../../../tastemaker/specs/use-case/0.3.3/rules/shared-behavior/rule.toml) check the required test structure. The service checker calls each operation on the supplied port. An explicit `Result` needs success and refusal examples. The inbound checker runs the two case groups against an instance supplied through the factory. [Outbound](../../../../ci/scripts/checks/port_contracts.py) and [collection](../../../../ci/scripts/checks/collection_contracts.py) checks compare the compiled test subject against the production implementation.

## Local and whole-program evidence

Use the component selector to run a single production operation with a pinned answer. Use the same production implementation and recording contract when running an entire query. The edge chooses disabled or recording instruments. Each worker and its nested services must report to that run. Enable leaf observations explicitly when profiling them. The default instrumentation trait executes leaf work without recording a span.

| Check | Required evidence |
|---|---|
| Local replay | Reconcile discovered roles with successful production entry, named comparisons, point counts, wall and CPU clocks and a rejected wrong answer. A deleted subject or a lost child measurement fails the check. |
| Whole query | Verify exact findings and spans with recording enabled and disabled for cold, warm and one-file edits. Prove each exercised worker reports to the supplied recorder. Include successful lazy fills and cross-file work. A cache hit may legitimately skip a stage. |
| Time and memory | Report end-to-end wall time, process CPU and peak RSS separately from per-thread self and inclusive time. Attribute allocation volume and retained bytes without charging the same work to parent and child. Account for cross-thread frees, unassigned work and the observer itself. |
| Performance decision | Use uninstrumented one- and ten-worker runs for comparison. Use profiles to choose an experiment, then replay it and verify the full workload matrix before claiming a gain. |

**Current limits.** The worker test covers a JSON query. Allocation regression checks cover six engine suites. Program-wide heap and exclusive time attribution and complete reconciliation of discovered roles remain open. See [the tracker](../PLAN.md).

## Review by role

| Architecture spec | Ryo placement | Libraries | Proposal |
|---|---|---:|---|
| [nu-hex](../../../../tastemaker/specs/nu-hex) | [workflow-crate](../../../../projects/ryo/tastemaker/specs/workflow-crate) | 2 | [Workflow with inbound use cases, application, domain and outbound ports](workflow.md) |
| [domain](../../../../tastemaker/specs/domain) | [domain-crate](../../../../projects/ryo/tastemaker/specs/domain-crate) | 8 | [Domain services and collections](domain.md) |
| [domain-adapter](../../../../tastemaker/specs/domain-adapter) | [domain-adapter-crate](../../../../projects/ryo/tastemaker/specs/domain-adapter-crate) | 3 | [Contract implementations and storage](domain-adapter.md) |
| [language](../../../../projects/ryo/tastemaker/specs/language) | [language-crate](../../../../projects/ryo/tastemaker/specs/language-crate) | 9 | [Language providers](language.md) |
| [cli](../../../../tastemaker/specs/cli) | [cli-crate](../../../../projects/ryo/tastemaker/specs/cli-crate) | 1 | [CLI and commands](cli.md) |
| [sdk](../../../../tastemaker/specs/sdk) | [sdk-crate](../../../../projects/ryo/tastemaker/specs/sdk-crate) | 1 | [SDK and entries](sdk.md) |

[Executable collection items](collections.md) and [nested services](domain.md#nested-services) follow the same pattern wherever they occur. See the [placement audit](placements.md) for the full resolved inventory and the distinction between a domain feature and a mandatory component.

## Evidence

See the [current inventory](inventory.md) for before and after counts on the same source tree and the [work queue](../PLAN.md#ownership-of-tests-and-profiling) for execution and publication status.

The workflow, domain and domain adapter guides include isolated Rust checks. The language smoke test substitutes a parser and registration code. The CLI and SDK examples compile as single files. These checks do not establish a passing Ryo build.

For Atlas, 40 alternating pairs of clean library compilations with prebuilt dependencies showed a median paired change of +0.96 ms (+1.55%) for the three component factories. The two builds produced identical 12,384-byte assembly files for the same cursor-backed operation with instrumentation off. This is a local rustc 1.98.0 AArch64 experiment at optimization level 3, with four warm-up pairs discarded. It measures neither incremental compilation nor the full Ryo workspace.
