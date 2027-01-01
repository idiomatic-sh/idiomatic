load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = field("name", "identifier")
    return select.ast(["function-declaration", "method-declaration", "func-literal"]).has(field("parameters", "parameter-list").has(child(["parameter-declaration", "variadic-parameter-declaration"]).has(id)), field("body", "block")).has(id.text.is_(not_("_")), id.binding_reads.is_(0), id.binding_writes.is_(0)).emit(id)

QUERY = query(
    arm0(),
    suppress = suppress(["unused-parameter"]),
)
