## 0.1.1

Resolve package identities from manifests and preserve dependency checks across aliases.

# no-adapter-dependencies

## 0.1.0

New. Forbids any crate in scope from depending on any package listed in `adapter-packages` across `[dependencies]`, `[dev-dependencies]`, and `[build-dependencies]` (including renamed bindings and workspace-inherited dependencies), allowing only self-dependency.
