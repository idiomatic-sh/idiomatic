load("json/eslint-json/eslint-directives.star", "suppress")

def arm0():
    m = select.ast("member")
    k = field("name", "string")
    p = after("member")
    return m.has(k, p.last()).has(m.static_name.is_(lt(p.static_name))).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["sort-keys"]),
)
