load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("starred").has(parent("call-arguments"), after("keyword").first()),
    suppress = suppress(["B026", "RUF004"]),
)
