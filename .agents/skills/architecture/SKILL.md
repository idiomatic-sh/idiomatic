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

Each spec owns its design. Its rules, scaffolds and proofs must work when the spec is selected directly. Keep product names, downstream layouts and caller choices out of reusable specs. Put constraints on relationships between instances in the spec that composes them.

Register the spec instance once. Let the spec discover its contents. Give each generated file one owning spec and one canonical scaffold. Prove a second instance works without new registrations and that a wiring change outside its assigned role fails. Keep its templates local when it can evolve independently. Share a template only when every consumer must change together. Compose common rules across specs. Check for overlapping output paths before introducing a second generator.

Run the [scaffold workflow](../enforce-with-tools/SKILL.md#start-from-tastemaker) before writing code. Use `tm list specs` and `tm explain spec/<name>` to find a new placement. Generate the structure and fill in the behavior. Fix a missing pattern in the shared assets before applying it across instances.

Follow [interface ownership](../interface-ownership/SKILL.md) for dependencies and composition, [testing contracts](../testing-contracts/SKILL.md) for proof and [Asymptote](../asymptote/SKILL.md) for verification.
