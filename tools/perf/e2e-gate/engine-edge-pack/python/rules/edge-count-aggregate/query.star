QUERY = query(
    select.ast("dict").count(field("keys", "constant"), gt(5000))
)
