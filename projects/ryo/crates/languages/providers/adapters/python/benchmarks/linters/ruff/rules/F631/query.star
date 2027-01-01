load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("assert").has(field("test", "tuple").has(field("elts"))),
    suppress = suppress(["F631"]),
)
