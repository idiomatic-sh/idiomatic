QUERY = query(
    select.ast("name").has(
        parent("call").has(
            field("func", "name", static_name = "target_fn"),
        ),
    )
)
