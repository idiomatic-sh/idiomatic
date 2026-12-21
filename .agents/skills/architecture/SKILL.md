---
name: architecture
description: Locate the governing Tastemaker specs before adding or changing a crate, component, boundary or shared pattern in this repository.
---

# Repository architecture

Start in the workspace that owns the change. Read its `tastemaker.toml` and run `tm explain <existing-path>` on a sibling with the same role. Follow the resolved versions in `tastemaker.lock`. If a pinned design conflicts with the target architecture, migrate its assets and lock together before changing instances. Check nested manifests too.

| Change | Where to start |
|---|---|
| Repository, CI, shared tooling or skills | Root `tastemaker.toml`. Shared definitions live in `tastemaker/` under `idiomatic.arch`. |
| Rust product | Use `idiomatic-project` and `idiomatic-rust` through the product’s workspace spec or direct entries. Follow the product’s crate and distribution specs. |
| Tastemaker or Asymptote | In `projects/<product>`, use `crate` for packaging, `nu-hex` for core and values, `pipeline` for staged use cases and `cli` for the edge. |
| Ryo | In `projects/ryo`, use `idiomatic.ryo/workspace`, `idiomatic.ryo.kernel/kernel`, `idiomatic.ryo.language/language-crate`, `idiomatic.ryo.language/language-contract`, `idiomatic.ryo.language/linked-providers`, and the shared `idiomatic.arch` crate specs (`domain-crate`, `domain-adapter-crate`, `nu-hex`, `cli-crate`, `sdk-crate`). Follow the composed specs for nested roles, collections, tests and replays. |

**A spec defines production readiness.** Design the implementation, its tests, tooling, replays and profiling together. Discover them from the same role. A new implementation inherits every obligation without a second registration step. A missing check is a gap in the spec.

**Keep designs canonical and closed.** Only domain needs determine which features exist. A crate may have no collections. Once a collection exists its contract, items and proofs follow the spec. Never offer a choice of architecture, wiring path or test obligation.

**Name concepts, never tools, libraries, or infrastructure.** Name modules, ports, services, suites, and jobs after the capability or domain concept (`diff`, `unit_test`, `fuzz`, `mutation`, `model_check`, `secrets`), never after the tool or infrastructure backing it today; tool names live solely inside the implementing adapter. See [interface ownership](../interface-ownership/SKILL.md#define-the-contract).

**Let related implementations evolve independently.** Use TM to repeat the required structure. Similar factories can stay local. Share Rust code only when it represents one concept with a common owner and a reason to change together. Before extracting it, name the invariant every consumer must preserve.

**The final caller chooses the graph.** Depend on the consumer's contract (DIP). Supply the chosen instance through `factory::new` (DI). The domain or domain-adapter entry forwards every argument unchanged to one crate-private component factory. Expose each independently selected dependency through its contract and its own `factory::new`, including nested services and executable items. Keep concrete implementations private. Only the composition root chooses which implementations, settings and instruments to inject.

**Keep Rust imports at the top.** Put `use` declarations before the first item. Import types and traits directly, alias collisions, and call free functions through their parent module (`factory::new`). Apply the same convention to scaffolds and generated source.

**One path per CLI command or SDK entry.** In its `composition.rs`, write only `pub(crate) fn build(...)`. Forward the caller’s typed inputs in order to `super::factory::new(...)`. Use the same `build` in substitution tests. No additional builders or test-only wiring.

**Check who can swap it.** If the external caller must choose an implementation, expose the required contract and typed inputs at the public boundary. Keep the implementation private. A private constructor alone supports only an internal swap. [Prove the swap](../interface-ownership/SKILL.md#prove-a-swap) from the intended caller.

Before editing assets, follow [Writing Tastemaker specs, templates and rules](../enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules). Keep templates local when designs can evolve independently. Share a template only when every consumer must change together. Compose common rules across specs. Prove overlapping generators and wiring outside the composition root are rejected.

Keep the product manifest an architectural map. Discover implementations from their canonical placements. Adding a service, adapter, collection item or language must activate its checks without a registration list. Verify a new sibling and a missing obligation. Moving a list into a spec still leaves manual enrollment.

**Keep Ryo providers small.** The engine owns demand, screening, scheduling, result storage and reuse. Providers implement only format-specific parsing and facts. Bind readers to the engine visitor during construction. Pass only file data across the visit boundary.

**Show the caller’s view.** In each Ryo crate README, use the Cargo package as the title, explain what the crate does and why in one paragraph, then show one complete Rust example under `## Usage example`. When a public interface changes, update the example in the same PR. TM checks the layout. Run `asymptote check --root projects/ryo --tool test-doc` to test the examples. Keep provider conformance notes in `tests/standard.md`.

Run the [scaffold workflow](../enforce-with-tools/SKILL.md#start-from-tastemaker) before writing code. Use `tm list specs` and `tm explain spec/<name>` to find a new placement. Generate the structure and fill in the behavior. Fix a missing pattern in the shared assets before applying it across instances.

Record TM bugs and improvement ideas in the [shared feedback log](../../../tools/perf/e2e-gate/TASTEMAKER.md). Fix confirmed defects as they surface.

Follow [interface ownership](../interface-ownership/SKILL.md) for dependencies and composition, [testing contracts](../testing-contracts/SKILL.md) for proof and [Asymptote](../asymptote/SKILL.md) for verification.
