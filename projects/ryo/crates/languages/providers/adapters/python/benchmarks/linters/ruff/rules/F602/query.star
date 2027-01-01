load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    k1 = field("keys", "name")
    k2 = field("keys", "name")
    return select.ast("dict").has(k1, k2).has(k1.static_name.is_(k2.static_name), k1.start.is_(lt(k2.start))).emit(k2)

QUERY = query(
    arm0(),
    suppress = suppress(["F602"]),
)
