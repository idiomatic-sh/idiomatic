---
name: tastemaker
description: Use Tastemaker (`tm`) to explain roles, scaffold new crates/concepts/adapters, stay in the no-compile `tm check` loop, validate specs/rules/templates, and keep `tastemaker.lock` in sync.
---

# Tastemaker (`tm`)

Tastemaker is this repository's architectural compiler and scaffold generator. Every crate, concept, port, adapter, template, and check obligation is governed by a pinned Tastemaker spec.

## Common commands

Run from the owning workspace root (`.`, `ci`, `projects/ryo`, `projects/tastemaker`, `projects/asymptote`):

| Goal | Command |
| --- | --- |
| Inspect governing spec & rules | `tm explain <path>` |
| List available specs/rules/templates | `tm list specs` / `tm list rules` / `tm list templates` |
| Generate a new role/component | `tm scaffold <entry> --at <dir> --set key=val` |
| Fast scoped check while editing | `tm check <path>` or `tm check --rule <rule-id>` |
| Full workspace verification | `tm check` (or `asymptote check --tool tastemaker`) |
| Cold-verify edited rule/spec scenarios | `rm -f .tastemaker_cache/validate.store && tm validate <id>@<ver>` |
| Refresh `tastemaker.lock` after bumps | `tm update` |

Never mutate a locked spec, template, or rule version in place: bump its version directory, update its `CHANGELOG.md`, run `tm update` in every affected workspace, and cold-verify with `tm validate` (reporting `0 proof(s) kept from an earlier run`).

## Waivers & suppressions

- Never add `// tastemaker-ignore[package/rule]: <reason>` to dodge a real violation, hide a fallback, or silence a perf rule in production code. Fix the underlying design at the source instead.
- If a rule has a genuine bug or missing pattern, fix the shared spec, template, or rule first (see [enforce-with-tools](../enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules)).

## Cache discipline across worktrees

`.tastemaker_cache/` holds `check.store`, `validate.store`, and `ryo/findings.bin`:

- **Reuse warm worktrees:** Prefer checking inside an existing warm worktree; avoid spawning concurrent cold `tm check` runs in fresh worktrees.
- **Serialize parallel incremental checks:** Wrap concurrent `tm check` runs inside one worktree with `flock` (e.g. `flock /tmp/tm-check.lock tm check ...`) so atomic `check.store` writes do not clobber each other.
- **Seed fresh worktrees via reflink copy:** With the same `tm` binary, seed a fresh worktree instantaneously via `rm -rf <new-worktree>/.tastemaker_cache && cp --reflink=auto -a <warm-worktree>/.tastemaker_cache <new-worktree>/` (`check.store` validates by content digest).

See [enforce-with-tools](../enforce-with-tools/SKILL.md) for the full scaffold workflow, authoring specs/templates/rules, and proving scaffold lifecycles, and [architecture](../architecture/SKILL.md) for product spec maps.
