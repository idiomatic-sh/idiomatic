load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("if-exp").has(field("body", "constant", text = "True"), field("orelse", "constant", text = "False")),
    suppress = suppress(["SIM210"]),
)
