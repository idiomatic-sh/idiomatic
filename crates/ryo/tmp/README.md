# Temporary Ryo workspace

During the refactor, Cargo builds and tests migrated Ryo packages together here. The [released workspace](../Cargo.toml) continues to build the shipped CLI, SDK and language providers. Each migrated package points its `package.workspace` at [the temporary manifest](Cargo.toml), so a package-level command uses the same members, dependency pins and lint settings as CI.

This directory is checked into Git. The manifest, its [lockfile](Cargo.lock) and this guide travel with each refactor PR. Cargo writes disposable compiler artifacts to its target directory. From the repository root, run the migrated packages' tests with the committed dependency resolution:

```sh
cargo test --manifest-path crates/ryo/tmp/Cargo.toml --workspace --locked --offline --all-features
```

## When this directory goes away

At [integration work order .26](../design/contracts/builds/26-integrate.txt), move the rebuilt member list, lockfile and applicable settings to the released workspace. Update or remove each temporary `package.workspace` pointer and switch build, CI and release jobs to the released manifest. Verify package discovery, the full build and tests, and the integration and release checks there. Once those pass, delete `crates/ryo/tmp/` and its references as part of that same cutover.
