QUERY = query(
    select.ast("member").has(
        parent("object").has(
            child("member", static_name = "rare_sibling_key"),
        ),
    )
)
