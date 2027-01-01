def arm0():
    nr = field("name-ref", "name-ref", text = "filter_map")
    return select.ast("method-call-expr").has(nr, field("arg-list", "arg-list").has(contains("method-call-expr").has(field("name-ref", "name-ref", text = "parse")))).emit(nr)

def arm1():
    nr = field("name-ref", "name-ref", text = "filter_map")
    return select.ast("method-call-expr").has(nr, field("arg-list", "arg-list").has(contains("path-segment").has(field("name-ref", "name-ref", text = ["parse", "from_str"])))).emit(nr)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
