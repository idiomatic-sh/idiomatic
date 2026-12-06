---
name: asymptote
description: Use Asymptote to select crate checks and interpret their results against the project's baseline.
---

With Asymptote 0.2.0, start with the help commands below and run the crate’s declared fast `local` group from its directory on every commit.

```sh
asymptote --help
asymptote check --help
asymptote check --groups local --since HEAD~1
```

Run Rust checks directly with Cargo and write custom checks in Rust.
CI runs the full lint and test suites plus slower API, integration, replay and performance checks.

| Tool | Manifest setting | How Asymptote judges it |
| --- | --- | --- |
| Code quality | `output = "sarif"` | Report individual findings against the accepted baseline |
| Benchmarks | `output = "bmf"` | Compare numeric measures such as wall time or peak memory with their accepted baselines |
| Pass/fail commands such as `cargo test` | Omit `output` | Exit successfully on every run, with no accepted failures |

You may run `asymptote down` after verifying improvements or cleared findings, but run `asymptote up --reason "<why>"` only with explicit user permission, including when accepting a new finding or seeding or loosening a performance baseline.
