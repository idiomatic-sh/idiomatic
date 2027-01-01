load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    a = select.ast("alias")
    anc = contains("anchor")
    return a.has(ancestor("document").has(anc)).has(anc.static_name.is_(a.static_name), anc.start.is_(lt(a.start)))

QUERY = query(
    select.ast("alias"),
    unless = arm0(),
    suppress = suppress(["anchors"]),
)
