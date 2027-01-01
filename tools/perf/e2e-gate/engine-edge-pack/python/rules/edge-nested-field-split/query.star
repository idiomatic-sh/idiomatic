QUERY = query(
    select.ast("call").has(
        field("func", "attribute").has(
            field("attr", "identifier", text = "rare_method_xyz"),
        ),
    )
)
