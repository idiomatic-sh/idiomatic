QUERY = query(
    select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("string").has(parent("array", qualified_name = "package.categories"), after_same("expression_key", "string")),
)
