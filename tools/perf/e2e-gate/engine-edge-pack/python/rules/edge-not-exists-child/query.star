QUERY = query(
    select.ast("function-def").no(field("body", "return"))
)
