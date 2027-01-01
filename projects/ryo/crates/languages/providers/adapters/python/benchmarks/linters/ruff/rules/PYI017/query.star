load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    [
        select.glob("**", path_matches = r"\.pyi$").ast("assign").no(ancestor(["function-def", "async-function-def"])).count(field("targets"), gt(1)),
        select.glob("**", path_matches = r"\.pyi$").ast("assign").has(field("targets", not_("name"))).no(ancestor(["function-def", "async-function-def"])),
    ],
    suppress = suppress(["PYI017"]),
)
