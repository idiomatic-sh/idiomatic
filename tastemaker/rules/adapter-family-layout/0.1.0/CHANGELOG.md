# adapter-family-layout

## 0.1.0

New. Enforces the uniform extension-family layout (`<root>/interface/` + `<root>/adapters/<name>/`) across all declared `{ root, role }` families, allowing each concrete adapter to be either a single crate (`Cargo.toml` directly under `<name>/`) or a literal `{<role>/, sdk/}` pair (`<role>/Cargo.toml` and `sdk/Cargo.toml`).
