# Repository instructions

Before changing code, read [.agents/skills/architecture/SKILL.md](.agents/skills/architecture/SKILL.md), [.agents/skills/prior-art-first/SKILL.md](.agents/skills/prior-art-first/SKILL.md), and [.agents/skills/fix-at-source/SKILL.md](.agents/skills/fix-at-source/SKILL.md), and follow the relevant product specs.

Search proven algorithms, libraries, and tools before designing non-trivial systems. When existing code conflicts with a locked invariant, replace it cleanly from scratch instead of bolting on fallbacks or degraded modes.

Follow the [Tastemaker scaffold workflow](.agents/skills/enforce-with-tools/SKILL.md#start-from-tastemaker) for new components and refactors. Generate the replacement first, port behavior and proofs, then remove the old path. When a pattern is missing or wrong, update its shared spec, template and rule first. Check a fresh scaffold and run the same checks as CI.
