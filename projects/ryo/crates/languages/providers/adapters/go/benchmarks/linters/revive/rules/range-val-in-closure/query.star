load("go/revive/revive-directives.star", "suppress")

def arm0():
    rc = child("range-clause", tag = "define")
    id = contains("identifier")
    decl = declaration("range-clause")
    return select.ast("for-statement").has(rc.first(), field("body", "block").has(contains("func-literal").has(id.has(decl)))).has(decl.start.is_(rc.start)).emit(id)

QUERY = query(
    arm0(),
    suppress = suppress(["range-val-in-closure"]),
)
