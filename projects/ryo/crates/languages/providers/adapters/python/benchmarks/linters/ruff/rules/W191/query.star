load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.ast(["indent", "whitespace"], matches = r"\t", capture = r"([ \t]*\t[ \t]*)"),
    suppress = suppress(["W191"]),
)
