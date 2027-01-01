QUERY = query(
    select.ast("tuple").has(
        parent("dict").has(field("keys")),
    )
)
