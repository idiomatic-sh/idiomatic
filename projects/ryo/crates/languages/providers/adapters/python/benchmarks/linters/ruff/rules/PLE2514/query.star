load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast(["string", "fstring-middle", "tstring-middle"], capture = r"(\x00)").no(ancestor("constant").has(ancestor("constant"))),
    suppress = suppress(["PLE2514"]),
)
