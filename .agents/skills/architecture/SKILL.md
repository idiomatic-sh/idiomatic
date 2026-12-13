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
| Ryo | In `projects/ryo`, use `idiomatic.ryo/workspace` and the matching `domain-crate`, `domain-adapter-crate`, `workflow-crate`, `language-crate`, `cli-crate` or `sdk-crate`. Follow the composed specs for nested roles, collections, tests and replays. |

**Keep designs canonical and closed.** Only domain needs determine which features exist. A crate may have no collections. Once a collection exists its contract, items and proofs follow the spec. Never offer a choice of architecture, wiring path or test obligation.

All six designs require exactly one public `factory::new(...)` in `src/factory.rs`. Declare `pub mod factory;` in `src/lib.rs`. The composition root selects typed dependencies, settings and instruments. Production, tests, replay and profiling use the same graph. Only the injected instances change. Each injectable component exposes its contract and a crate-private `factory::new` returning that contract. Only that component can name its implementation. Pass edge choices through unchanged. Forbid alternate constructors and factories on grouping directories.

Before editing assets, follow [Writing Tastemaker specs, templates and rules](../enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules). Keep templates local when designs can evolve independently. Share a template only when every consumer must change together. Compose common rules across specs. Prove overlapping generators and wiring outside the composition root are rejected.

Keep the product manifest an architectural map. Discover implementations from their canonical placements. Adding a service, adapter, collection item or language must activate its checks without a registration list. Verify a new sibling and a missing obligation. Moving a list into a spec still leaves manual enrollment.

Run the [scaffold workflow](../enforce-with-tools/SKILL.md#start-from-tastemaker) before writing code. Use `tm list specs` and `tm explain spec/<name>` to find a new placement. Generate the structure and fill in the behavior. Fix a missing pattern in the shared assets before applying it across instances.

Follow [interface ownership](../interface-ownership/SKILL.md) for dependencies and composition, [testing contracts](../testing-contracts/SKILL.md) for proof and [Asymptote](../asymptote/SKILL.md) for verification.
