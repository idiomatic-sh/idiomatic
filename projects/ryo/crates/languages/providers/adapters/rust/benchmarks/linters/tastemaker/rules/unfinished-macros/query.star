QUERY = query(
    select.ast("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = ["todo", "unimplemented", "dbg"]))))),
)
