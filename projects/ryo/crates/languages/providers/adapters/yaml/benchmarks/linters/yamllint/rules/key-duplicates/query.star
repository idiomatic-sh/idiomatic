load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key")
    return p.has(k, after_same("static_name", ["block-mapping-pair", "flow-pair"])).has(p.static_name.is_(not_("<<"))).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["key-duplicates"]),
)
