# crate-publish-metadata 0.1.0

Initial release enforcing crates.io server-side manifest metadata limits across all publishable workspace crates:

- At most 5 `keywords`, each matching Cargo's keyword grammar (`[A-Za-z0-9][A-Za-z0-9_+-]{0,19}`).
- At most 5 `categories`, each matching crates.io's official category slug list.
- Non-empty, NUL-free `description` (`<= 1000` UTF-8 bytes), direct or inherited from `[workspace.package]`.
- Valid SPDX 2.x/3.x (supporting `AND`/`and`, `OR`/`or`, `WITH`/`with`, legacy `/` separator, and up to 16 levels of nested parentheses) `license` expression (always validated when present, even alongside `license-file`) or existing `license-file`, direct or inherited from `[workspace.package]`.
- Required `repository` (repository release policy) plus optional `homepage` and `documentation` (rejected if explicitly blank), all validated as strict lowercase `http://`/`https://` URLs with IPv4/IPv6 or pure-ASCII non-punycode DNS hostnames (rejecting hex TLDs, invalid IPv6 literals, non-ASCII hosts, and `xn--` punycode labels identically to Python preflight).
- Existing `readme` and `license-file` paths (normalized across `./` and up to 16 nested `../` segments) relative to `Cargo.toml` (or workspace root when inherited).
- Skips crates declaring `publish = false`, `publish = []`, non-crates.io registry lists such as `publish = ["private"]`, or inheriting any of those from `[workspace.package]` via `publish.workspace = true`.
