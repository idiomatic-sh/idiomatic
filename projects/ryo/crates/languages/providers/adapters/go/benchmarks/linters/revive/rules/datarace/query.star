load("go/revive/revive-directives.star", "suppress")

def arm0():
    go_stmt = select.ast("go-statement")
    id = contains("identifier")
    decl = declaration("range-clause", tag = "define")
    for_stmt = parent("for-statement")
    return go_stmt.has(
        child("call-expression").has(field("function", "func-literal").has(id.has(decl.has(for_stmt)))),
    ).has(
        for_stmt.start.is_(lt(go_stmt.start)),
        for_stmt.end.is_(gt(go_stmt.end)),
    ).emit(id)

QUERY = query(
    arm0(),
    suppress = suppress(["datarace"]),
)
