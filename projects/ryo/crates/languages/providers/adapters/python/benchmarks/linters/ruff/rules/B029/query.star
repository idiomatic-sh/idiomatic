load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("except-handler").has(field("type", "tuple").no(field("elts"))),
    suppress = suppress(["B029"]),
)
