---
name: asymptote
description: Use Asymptote to choose and rerun the project checks that cover edited files.
---

Asymptote runs project-defined checks and judges their results against an accepted baseline.
Start with `asymptote --help` and `asymptote check --help`, then run a declared group such as `asymptote check --groups lint` from the project directory.
While editing, match your changed or staged paths (or the diff from the PR’s actual base) to the project’s `asymptote.toml` inputs, run the relevant fast lint and tests directly if the group is broad, and rerun after each fix while CI handles the slower checks.
Run Rust checks directly with Cargo and write any custom check tooling for them in Rust.
