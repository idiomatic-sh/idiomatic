## 0.1.1

- Rewrite SELECT concat() into tm 0.1.4-compatible WHERE comparisons.

# closed-test-targets

## 0.1.0

New. Parameterized by `allowed-targets: set<string>`, enforces that every integration test target (`tests/<stem>.rs`, `tests/<stem>/main.rs`, and every `[[test]] name = "..."` in `Cargo.toml`) uses an allowed target stem and is explicitly declared by a `[[test]]` entry in that crate's `Cargo.toml`. Non-target helper module files `tests/<stem>.rs` beside `tests/<stem>/` are exempt only when `Cargo.toml` explicitly sets `autotests = false` and `<stem>` is not a `[[test]]`.
