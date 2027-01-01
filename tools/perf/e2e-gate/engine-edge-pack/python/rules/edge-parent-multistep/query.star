QUERY = query(
    select.ast("constant", numeric_float = 0, numeric_value = 0).has(
        parent("tuple").has(
            parent("dict").has(
                parent("assign").has(
                    field("targets", "name", static_name = "META"),
                ),
            ),
        ),
    )
)
