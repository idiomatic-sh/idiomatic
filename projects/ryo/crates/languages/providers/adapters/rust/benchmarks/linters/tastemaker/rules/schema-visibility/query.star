QUERY = query(
    select.glob(["**/schemas.rs", "schemas.rs"]).ast(["struct", "enum", "union", "type-alias", "fn", "const", "static", "trait"]).has(parent(["source-file", "item-list"]), child("visibility").no(child("visibility-inner").has(child("path").has(child("path-segment").has(child("name-ref").has(child(["self-kw", "super-kw"])))).no(child("path")))), field("name", "name", ends_with = not_("SchemaError"))),
)
