QUERY = query(
    [
        select.ast("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = ["todo", "unimplemented"]))))),
        select.ast(["const", "static"]).has(field("name", "name", text = "CASES"), child("ref-expr").has(child("array-expr").no(child()))),
        select.ast("method-call-expr").has(field("name-ref", "name-ref", text = "unwrap_or_default"), contains("name-ref").has(child("ident", text = ["read", "read_to_string", "read_to_end", "read_dir"]))),
        select.glob(["**/cases.rs", "cases.rs"]).ast("ident", text = "discriminant"),
    ],
)
