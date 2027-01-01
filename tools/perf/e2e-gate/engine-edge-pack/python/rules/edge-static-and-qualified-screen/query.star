QUERY = query(
    select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "rare_pkg.rare_fn"),
    )
)
