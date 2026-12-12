---
name: testing-contracts
description: Choose and enforce Ryo unit, contract, replay and performance tests when adding an implementation or fixing a regression.
---

# Testing contracts

| Test | What to check |
|---|---|
| Unit | Reduce each defect to a case at its owner. Verify it fails before the fix and passes afterward. |
| Shared contract | Write one checker over the production trait or item role. Run it on every implementation with independent expected values. Use a test-only trait if fixtures need different construction or observation. Test each adapter’s unique effects locally. |
| Replay | Inject the recorder at the composition root. Select each executable component independently. Check its output or external effect, production entry and expected child calls. Replays may share inputs. |
| Integration | Exercise public workflows end to end. Use compile-fail cases for type restrictions and the pinned native tool for benchmark parity. |
| Performance | Check allocation and operation counts, then compare CPU, wall time and peak memory on matched workloads. Confirm component gains end to end. |

**Enforcement.** Tastemaker discovers participants from production placements and checks registration. CI runs the suite and checks executed identities and results. Verify the gate rejects an omitted member and a wrong result.

**Local and CI.** Use the same commands, fixtures, oracles and thresholds. Filter locally while iterating. To reproduce a PR run, use its actual base with `asymptote check --root projects/ryo --groups pr-test --diff <base-ref>`. Compare timing runs on matched hardware.
