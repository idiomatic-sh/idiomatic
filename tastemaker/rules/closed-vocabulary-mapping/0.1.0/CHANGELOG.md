# closed-vocabulary-mapping

## 0.1.0

New. Parameterized by `constructors: set<string>` and `target-types: set<string>`, enforces that every call (function or macro, bare, qualified, or aliased) to a listed vocabulary constructor in production code occurs inside a `From<...>` trait implementation targeting a listed type.
