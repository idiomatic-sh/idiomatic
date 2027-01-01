load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("if-exp").has(field("body", "constant", text = "False"), field("orelse", "constant", text = "True")),
    suppress = suppress(["SIM211"]),
)
