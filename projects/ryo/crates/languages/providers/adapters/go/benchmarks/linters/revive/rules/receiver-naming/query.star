load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = field("name", ["identifier", "blank-identifier"])
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(child("parameter-declaration").has(id))).has(id.text.is_(["_", "this", "self"]))

def arm1():
    n1 = field("name", "identifier", text = not_(["_", "this", "self"]))
    t1 = field("type", "type-identifier", through = ["pointer-type", ("generic-type", "type")])
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(child("parameter-declaration").has(n1.first(), t1.first()).first())).has(prior_count_in_file(t1.static_name).is_(gt(prior_count_in_file(tuple_(t1.static_name, n1.static_name)))))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["receiver-naming"]),
)
