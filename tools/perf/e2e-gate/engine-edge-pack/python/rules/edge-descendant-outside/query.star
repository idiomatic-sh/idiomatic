QUERY = query(
    select.ast("function-def").has(
        contains("name", outside = ["function-def", "class-def"], static_name = "rare_var_xyz"),
    )
)
