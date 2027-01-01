load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("call").has(field("func", "lambda")),
    suppress = suppress(["PLC3002"]),
)
