load("go/revive/revive-directives.star", "suppress")

def arm0():
    fdl = parent("field-declaration-list")
    n1 = field("name", "field-identifier")
    return select.ast("field-declaration").has(fdl, n1).has(prior_count_in_file(tuple_(fdl.start, lower(n1.text))).is_(gt(prior_count_in_file(tuple_(fdl.start, n1.text))))).emit(n1)

def arm1():
    t1 = field("type", "type-identifier")
    n1 = field("name", "field-identifier")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(child("parameter-declaration").has(t1.first()).first()), n1.first()).has(prior_count_in_file(tuple_(t1.text, lower(n1.text))).is_(gt(prior_count_in_file(tuple_(t1.text, n1.text))))).emit(n1)

def arm2():
    t1 = child("type-identifier")
    n1 = field("name", "field-identifier")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(child("parameter-declaration").has(field("type", "pointer-type").has(t1.first()).first()).first()), n1.first()).has(prior_count_in_file(tuple_(t1.text, lower(n1.text))).is_(gt(prior_count_in_file(tuple_(t1.text, n1.text))))).emit(n1)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["confusing-naming"]),
)
