# no-cold-display-in-kernel

## 0.1.0

Use implementation headers rather than trait bounds, including qualified and cross-file owners. Check Display derives, error attributes, format!, format_args!, write!, writeln! and both forms of to_string. Preserve simple numeric query conversions, accounting for shadowing and extra template arguments. Skip tests. The example placement leaves cold renderers to the adopting spec. Respect closure parameter shadowing inside initializers and recognize scoped aliases of ToString.
