k = field("name", "string")

QUERY = query(
    select.ast("member")
        .has(k, after_same("static_name", "member"))
        .emit(k)
)
