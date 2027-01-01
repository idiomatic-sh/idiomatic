QUERY = query(
    select.ast("member", static_name = "type").has(
        ancestor("object").has(
            child("member", static_name = "rare_openapi_marker"),
        ),
    )
)
