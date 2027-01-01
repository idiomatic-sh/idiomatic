load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = child("call-arguments")
    return select.ast("class-def").has(a.no(child())).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["UP039"]),
)
