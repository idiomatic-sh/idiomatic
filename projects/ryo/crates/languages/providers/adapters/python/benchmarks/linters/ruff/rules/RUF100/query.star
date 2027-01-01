load("python/ruff/noqa-directives.star", "audit")

QUERY = query(
    select.contents(matches = r"(?i)noqa|ruff\s*:"),
    suppress = audit(["RUF100"]),
)
