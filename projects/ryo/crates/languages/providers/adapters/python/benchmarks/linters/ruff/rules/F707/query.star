load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = child("name-token", text = "except")
    return select.ast("except-handler").has(before("except-handler").first(), kw).no(field("type")).emit(kw)

QUERY = query(
    arm0(),
    suppress = suppress(["F707"]),
)
