load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast(["string", "fstring-middle", "tstring-middle"], capture = r"(\x{200B})").no(ancestor("constant").has(ancestor("constant"))),
    suppress = suppress(["PLE2515"]),
)
