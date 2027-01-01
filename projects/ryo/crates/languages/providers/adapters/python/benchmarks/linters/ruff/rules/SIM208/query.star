load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("unary-op", tag = "name-token").has(field("operand", "unary-op", tag = "name-token")),
    suppress = suppress(["SIM208"]),
)
