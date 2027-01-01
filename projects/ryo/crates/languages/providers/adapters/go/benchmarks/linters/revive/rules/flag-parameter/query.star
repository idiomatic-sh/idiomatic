load("go/revive/revive-directives.star", "suppress")

def arm0():
    p = declaration("parameter-declaration")
    t = field("type", "type-identifier")
    return select.ast("if-statement").has(field("condition", "identifier").has(p.has(t))).has(t.text.is_("bool")).emit(p)

def arm1():
    p = declaration("parameter-declaration")
    t = field("type", "type-identifier")
    return select.ast("if-statement").has(field("condition").has(contains("identifier").has(p.has(t)))).has(t.text.is_("bool")).emit(p)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["flag-parameter"]),
)
