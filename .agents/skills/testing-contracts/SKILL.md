---
name: testing-contracts
description: Choose and enforce Ryo unit, contract, replay and performance tests when adding an implementation or fixing a regression.
---

# Testing contracts

Write the test strategy in the owning Tastemaker spec when defining a role. Give every implementation its own unit cases and run the same behavioral contract on every implementation. Require each executable role’s replay and measurements from that same placement. Prove a new sibling inherits the checks without editing a list. Record what TM checks structurally and which local and CI tools execute the proof.

| Test | What to check |
|---|---|
| Unit | Reduce each defect to a case at its owner. Verify it fails before the fix and passes afterward. |
| Shared contract | Write one checker over the production trait or item role. Run it on every implementation with independent expected values. Use a test-only trait if fixtures need different construction or observation. Test each adapter’s unique effects locally. |
| Wiring | Prove dependency inversion (DIP) by switching implementations at the test composition root. Verify dependency injection (DI) reaches nested components on the production path. |
| Replay | Inject the recorder at the composition root. Select each executable component independently. Check its output or external effect, production entry and expected child calls. Replays may share inputs. |
| Integration | Exercise public workflows end to end. Use compile-fail cases for type restrictions and the pinned native tool for benchmark parity. |
| Performance | Check allocation and operation counts, then compare CPU, wall time and peak memory on matched workloads. Confirm component gains end to end. |

**Catch constant answers.** For input-dependent behavior, exercise two requests with different independently expected answers in the same shared checker. TM checks direct mappings between fieldless enums using imported variants. Replay both decisions, then substitute a constant implementation in a disposable copy and verify both checks fail. Changing the expected value in a replay proves only that its comparator notices a mismatch. For commands, check the effect before and after. For fallible operations, cover the precise failure as well as success.

**Substitutability.** Each port’s `fixtures/contract.rs` exercises every method on every implementation, including generated ones. Use real nonempty inputs, ordering, errors, security, containment and high-water shrink cases. Never branch by adapter to skip assertions. Share the production request constructor. Forbid test-only shortcuts like `needs = &[]` or `Unwanted`.

**Session methods.** Open the associated session through the factory-selected worker. For infallible methods, put two assertions with distinct inputs and independently expected, different answers next to each other. Include inherited operations.

**Consuming selectors.** Give `check` a fresh `super::factory::new(...)` for each by-value `impl super::interface::…ServicePort` input. Compare the returned port’s behavior with an independent answer, as in `assert_eq!(first.reader().read(key), expected)`. Use an infallible value operation on a local port. Keep that port’s own contract tests and the selector’s measured replay.

**Borrowed results.** Compare a meaningful field directly, as in `assert_eq!(service.view(key).header.id, expected)`. Check the other promised fields too. For a returned `impl Iterator`, compare `service.entries().collect::<Vec<_>>()` with the complete ordered answer. A count cannot prove the rows.

**Returned functions.** For a value-producing `impl Fn`, `FnMut` or `FnOnce`, compare the direct call with an independent answer, as in `assert_eq!(service.lookup(keys)(index), expected)`. A unit result or a single success case for a fallible function is insufficient.

**Mutable outputs.** Use a local buffer and an independent expected value. Keep `assert_ne!(out, expected);`, `service.apply(&mut out);` and `assert_eq!(out, expected);` consecutive. Never generate the expected result with the subject.

**Commands through injected collaborators.** Use `check(&mut super::factory::new(&mut Sink(&probe), kit), &probe)`. The first checker parameter takes the service port. The second reads the same probe. Use three consecutive statements with a literal or a named independent answer.

```rust
assert_ne!(seen.get(), expected);
service.publish(request);
assert_eq!(seen.get(), expected);
```

Prove a real transition first. Then test duplicate suppression or other cases that should leave state unchanged.

**Wiring.** [Prove a swap](../interface-ownership/SKILL.md#prove-a-swap) at the promised scope. Run two implementations through the same constructor from a separate caller crate for public DI. Repeat at the component boundary for private DI. Inject a distinctive recorder and verify the expected children ran. Disconnecting a child or substituting a default must fail. Keep behavior, wiring and timing assertions separate.

**Expected outputs.** Pin reference values or effects in a SHA-256 checked artifact with the `expected` role. Derive them independently of the candidate. In `case.toml`, give each `[operations]` key its complete list of comparison names under `[expected_outputs]`. Check actual values, order and errors where applicable. Implement `Counterexample` on the decoded reference. Run `python3 ci/scripts/checks/replay_audit.py` to verify every capture rejects a wrong answer. Preserve counts where possible.

**Replay clocks.** A component dispatch requires a production source under `[components]`. Verify the first entry against it. Use ordinary recording for a workflow point owned by a benchmark. A matching point name alone cannot establish component entry.

**Focused replay.** From the repository root, run both checks on the same selector. Omit `--case` to check the package, then both filters to verify the corpus.

```sh
python3 ci/scripts/checks/component_replays.py --package idiomatic-sh-ryo-operators --case worker.pack
python3 ci/scripts/checks/replay_audit.py --package idiomatic-sh-ryo-operators --case worker.pack
```

**Enforcement.** Tastemaker discovers production roles and checks each manifest. The runner rejects missing comparisons before reporting timings. CI compares output coverage to the PR base. A name alone cannot establish that a comparison is meaningful.

**Local and CI.** Use the same commands, fixtures, oracles and thresholds. Filter locally while iterating. To reproduce a PR run, use its actual base with `asymptote check --root projects/ryo --groups pr-test --diff <base-ref>`. Compare timing runs on matched hardware.
