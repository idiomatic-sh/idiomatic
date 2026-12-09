# closed-test-targets

## 0.1.0

New. Parameterized by `allowed-targets: set<string>`, enforces that every top-level `tests/<stem>.rs` file in a crate uses an allowed target stem and is explicitly declared by a `[[test]]` entry in that crate's `Cargo.toml`.
