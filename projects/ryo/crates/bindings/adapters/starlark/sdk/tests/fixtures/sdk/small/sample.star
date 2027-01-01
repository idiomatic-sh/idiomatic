QUERY = query(
    select.ast("call").has(field("callee", "ident", text = "eval")),
)
