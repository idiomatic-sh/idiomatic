load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = child("name-token", text = "except")
    return select.ast("except-handler").has(kw).no(field("type"), field("body", "raise").no(field("exc"))).emit(kw)

QUERY = query(
    arm0(),
    suppress = suppress(["E722"]),
)
