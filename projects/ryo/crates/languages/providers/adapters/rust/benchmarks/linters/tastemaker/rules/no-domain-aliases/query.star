QUERY = query(
    select.glob(["**/types.rs", "**/errors.rs", "types.rs", "errors.rs"]).ast("type-alias").has(parent(["source-file", "item-list"])).no(child("fn-ptr-type")),
)
