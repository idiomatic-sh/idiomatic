---
name: tastemaker
description: Use Tastemaker (`tm`) to explain roles, scaffold new crates/concepts/adapters, stay in the no-compile `tm check` loop, validate specs/rules/templates, and keep `tastemaker.lock` in sync.
---

# Tastemaker (`tm`)

Tastemaker is this repository's architectural compiler and scaffold generator. Every crate, concept, port, adapter, template, and check obligation is governed by a pinned Tastemaker spec.

## Mandatory dev loop

1. **Explain before editing:** From the owning product root (`.`, `ci`, `projects/ryo`, `projects/tastemaker`, `projects/asymptote`), run `tm explain <existing-sibling-path>` (or `tm list specs` / `tm explain spec/<name>`) to see which spec, template, and rules govern the role.
2. **Always start from `tm scaffold`:** Never hand-create a new crate, concept, port, adapter, or skill directory from scratch. Generate it first:
   ```sh
   tm scaffold <entry> --at <directory> --set <param>=<value>
   ```
   Fill in behavior, tests, replays, and composition-root wiring inside the scaffolded files. Remove temporary `// tastemaker-delete:` prompts when filled.
3. **Stay in the no-compile `tm check` loop until clear:** Run `tm check <path>` (or `tm check --rule <id>` for fast focused iteration, or `asymptote check --tool tastemaker`) continuously while editing — **before** compiling or benchmarking. Never pile up Tastemaker violations to "fix later". Keep `tm check` at `0` errors continuously.
4. **Never mutate a locked spec/rule version in place:** When changing a shared spec, template, or rule, bump its version directory, update its `CHANGELOG.md`, run `tm update` in every affected workspace to refresh `tastemaker.lock`, and prove it cold:
   ```sh
   rm -f .tastemaker_cache/validate.store && tm validate <package>/<kind>/<name>@<version>
   ```
   Always report whether proofs ran cold (`0 proof(s) kept from an earlier run`) or cached.

## Common commands

| Goal | Command (from owning workspace root) |
|---|---|
| Inspect governing spec & rules | `tm explain <path>` |
| List available specs/rules/templates | `tm list specs` / `tm list rules` / `tm list templates` |
| Generate a new role/component | `tm scaffold <entry> --at <dir> --set key=val` |
| Fast scoped check while editing | `tm check <path>` or `tm check --rule <rule-id>` |
| Full workspace verification | `tm check` (or `asymptote check --tool tastemaker`) |
| Cold-verify edited rule/spec scenarios | `rm -f .tastemaker_cache/validate.store && tm validate <id>@<ver>` |
| Refresh `tastemaker.lock` after bumps | `tm update` |

## Waivers & suppressions

- Never add `// tastemaker-ignore[package/rule]: <reason>` to dodge a real violation, hide a fallback, or silence a perf rule in production code. Fix the underlying design at the source instead.
- If a rule has a genuine bug or missing pattern, fix the shared spec, template, or rule first (see [enforce-with-tools](../enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules)) and record confirmed tool bugs in `tools/perf/e2e-gate/TASTEMAKER.md`.

## Cache discipline across worktrees

- Reuse warm worktrees when iterating; avoid spawning multiple concurrent cold `tm check` runs in fresh worktrees.
- Serialize parallel incremental `tm check` runs inside one worktree with `flock` so atomic `check.store` writes do not clobber each other.
- Seed a fresh worktree instantaneously with `cp --reflink=auto -a <warm-worktree>/.tastemaker_cache <new-worktree>/` when using the same `tm` binary.

See [enforce-with-tools](../enforce-with-tools/SKILL.md) for authoring specs, templates, rules, and proving full scaffold lifecycles, and [architecture](../architecture/SKILL.md) for product spec maps.
