load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("global").no(ancestor(["function-def", "async-function-def", "class-def", "lambda"])),
    suppress = suppress(["PLW0604"]),
)
