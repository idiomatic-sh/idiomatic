load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key")
    return p.has(
        k,
        after(["block-mapping-pair", "flow-pair"], static_name = gt(p.static_name)).first(),
    ).emit(k).keyed(p)

QUERY = query(
    arm0(),
    suppress = suppress(["key-ordering"]),
)
