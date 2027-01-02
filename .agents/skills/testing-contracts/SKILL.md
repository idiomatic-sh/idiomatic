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

**Shared behavior.** Run one checker against every implementation of the production trait. If setup varies, require the fixtures through a test trait without default methods. Keep expected answers in the shared suite. Exercise contrasting inputs, exact refusals, recovery on the same session and observable effects where the contract promises them. Verify a broken implementation fails the suite.

**Enforcement.** Put common Rust test rules in the shared spec. Scaffold the role’s required test files and declarations. Check presence and wiring with TM. Check answers by running Rust tests and replays. Never prescribe the spelling or order of assertions to satisfy a rule.

**Wiring.** [Prove a swap](../interface-ownership/SKILL.md#prove-a-swap) at the promised scope. Run two implementations through the same constructor from a separate caller crate for public DI. Repeat at the component boundary for private DI. Inject a distinctive recorder and verify the expected children ran. Disconnecting a child or substituting a default must fail. Keep behavior, wiring and timing assertions separate.

**Expected outputs.** Pin reference values or effects in a SHA-256 checked artifact with the `expected` role. Derive them independently of the candidate. In `case.toml`, give each `[operations]` key its complete list of comparison names under `[expected_outputs]`. Check actual values, order and errors where applicable. Implement `Counterexample` on the decoded reference. Run `cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit` to verify every capture rejects a wrong answer. Preserve counts where possible.

**Replay clocks.** A component dispatch requires a production source under `[components]`. Verify the first entry against it. Use ordinary recording for a workflow point owned by a benchmark. A matching point name alone cannot establish component entry.

**Focused replay.** From the repository root, run both checks on the same selector. Omit `--case` to check the package, then both filters to verify the corpus.

```sh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- check --package idiomatic-sh-ryo-operators --case operators.direct_match
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-replay --bin ryo-replay -- audit --package idiomatic-sh-ryo-operators --case operators.direct_match
```

**Enforcement.** Tastemaker discovers production roles, enforces port and collection contract test structure (rejecting ignored, `#[cfg]`-gated, dead-branch, fake-substituted, or sibling-substituted contract tests), and checks each replay manifest. Native Rust `ryo-replay` executes replays, wrong-answer audits, and operator baselines while rejecting missing comparisons before reporting timings; `uv run --project ci ci performance timings` compares replay output coverage and timings against the PR base. A name alone cannot establish that a comparison is meaningful.

**Local and CI.** Use the same commands, fixtures, oracles and thresholds. Filter locally while iterating. To reproduce a PR run, use its actual base with `asymptote check --root projects/ryo --groups pr-test --diff <base-ref>`. Compare timing runs on matched hardware.
