load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.glob("**", executable = False).ast("comment", matches = r"^#!"),
    suppress = suppress(["EXE001"]),
)
