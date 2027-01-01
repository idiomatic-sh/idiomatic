## 0.1.2

Permit a concrete provider adapter (`providers/adapters/**`) to depend on a standalone lower-layer parser adapter (`parsers/adapters/**`), while keeping all domain/kernel/interface dependencies on any adapter (including parser adapters) and all peer provider-to-provider or parser-to-parser dependencies strictly forbidden.

## 0.1.1

Resolve package identities from manifests and preserve dependency checks across aliases.

# no-adapter-dependencies

## 0.1.0

New. Forbids any crate in scope from depending on any package listed in `adapter-packages` across `[dependencies]`, `[dev-dependencies]`, and `[build-dependencies]` (including renamed bindings and workspace-inherited dependencies), allowing only self-dependency.
