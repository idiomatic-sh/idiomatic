load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.glob("**", path_matches = r"\.pyi$").ast("import-from").has(field("module", "identifier", text = "__future__"), field("names", "alias").has(field("name", "identifier", text = "annotations"))),
    suppress = suppress(["PYI044"]),
)
