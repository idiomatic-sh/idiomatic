# cargo-workspace 0.17.0

- Omit the distribution profile for libraries.

# cargo-workspace 0.16.2

- Optimize external dependencies at level 2 in test builds.

# cargo-workspace 0.16.1

- Replace yanked `serde = "=1.0.229"` pin with `serde = "=1.0.230"`.

# cargo-workspace 0.16.0

- Set `[profile.dev] opt-level = 0` while keeping `[profile.dev.package."*"] opt-level = 1` for fast PR compiles.

# cargo-workspace 0.15.0

- Drop `field_scoped_visibility_modifiers = "warn"` and unused `tracing-chrome`, and pin exact `tracing-subscriber = "=0.3.23"` and `snapbox = "=0.6.24"` versions.

# cargo-workspace

## 0.14.0

`ignore`, `sysinfo` and `cpu-time` leave the workspace's dependencies, and `[profile.test.package.sysinfo]` the profiles: they served the distribution benches and the `commands` bench every product carried, which distribution 0.4.0 and cli 0.13.0 delete, and the template's own `[workspace.lints.cargo]` sets `unused_workspace_dependencies = "deny"`, so a product whose members no longer use them fails to build (asymptote). A product whose own crates use them (tastemaker's memory bench) keeps declaring them; the template holds what every product needs.

### Moving up from 0.13.0

- Delete `ignore`, `sysinfo` and `cpu-time` from `[workspace.dependencies]` where no member uses them, and `[profile.test.package.sysinfo]` where nothing builds `sysinfo`.

## 0.13.0

`pub_use` is no longer denied: re-export policy is owned by Tastemaker's `idiomatic.arch/no-reexports` rule, which allows the
one-item seam forwards and the port-factory resource-handle export and refuses a re-export outside an SDK surface, so clippy
holds no second, blunter definition of it. Every scenario is unchanged apart from the line.

`mod_module_files` is denied, edited in place: a directory's module file is `<dir>.rs` beside the directory, never `<dir>/mod.rs`, one style for every crate (owner, 2026-11-11), held by the compiler, the cheapest tool for it. The description no longer says Tastemaker's placements own the choice: no placement names `mod.rs`. Scenario `no-mod-module-files-deny`; every other scenario carries the line.
