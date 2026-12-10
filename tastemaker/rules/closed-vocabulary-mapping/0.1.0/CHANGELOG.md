# closed-vocabulary-mapping

## 0.1.0

New. Parameterized by `constructors: set<string>` and `target-types: set<string>`, enforces that every call or function-value reference (bare, qualified, or aliased, excluding `use` imports) to a listed vocabulary constructor in production code occurs inside a `From<LocalEnum>` trait implementation targeting a listed type, where `LocalEnum` resolves to a crate-local `enum` declaration.
