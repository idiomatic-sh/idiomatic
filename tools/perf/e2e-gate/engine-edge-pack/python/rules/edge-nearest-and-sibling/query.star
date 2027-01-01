QUERY = query(
    select.ast("return").has(
        nearest("function-def", outside = ["class-def"]),
        prior("if").has(field("test", "compare")),
    )
)
