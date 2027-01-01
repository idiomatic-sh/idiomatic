load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    [
        select.ast("lambda").has(field("body", "list").no(field("elts"))).no(field("args")),
        select.ast("lambda").has(field("body", "dict").no(field("keys"), field("values"))).no(field("args")),
    ],
    suppress = suppress(["PIE807"]),
)
