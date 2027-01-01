load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("return").no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def")),
    suppress = suppress(["F706"]),
)
