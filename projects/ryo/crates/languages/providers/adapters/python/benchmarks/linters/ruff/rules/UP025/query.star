load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast("string", matches = r"^[uU][\x22']"),
    suppress = suppress(["UP025"]),
)
