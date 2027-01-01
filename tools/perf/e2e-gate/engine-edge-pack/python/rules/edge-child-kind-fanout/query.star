QUERY = query(
    select.ast("dict").has(
        child("tuple"),
        child("constant"),
    )
)
