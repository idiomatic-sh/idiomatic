QUERY = query(
    select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("string").has(parent("array", qualified_name = "project.keywords"), after_same("expression_key", "string")),
)
