QUERY = query(
    [
        select.glob(["**/errors.rs", "errors.rs"]).ast("source-file").no(child("enum")),
        select.glob(["**/errors.rs", "errors.rs"]).ast("enum").has(parent("source-file").count(child("enum"), gt(1))),
        select.glob(["**/errors.rs", "errors.rs"]).ast("enum").has(parent("source-file"), field("name", "name", ends_with = not_("Error"))),
        select.glob(["**/errors.rs", "errors.rs"]).ast(["struct", "union", "type-alias", "trait"]).has(parent("source-file")),
    ],
)
