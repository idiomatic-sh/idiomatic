QUERY = query(
    select.ast("name").has(
        ancestor("if").has(
            field("test", "name", static_name = "RARE_GUARD_FLAG"),
        ),
    )
)
