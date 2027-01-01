load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    p = child("f-string-part")
    return select.ast("joined-str").has(p).no(contains("formatted-value")).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["F541"]),
)
