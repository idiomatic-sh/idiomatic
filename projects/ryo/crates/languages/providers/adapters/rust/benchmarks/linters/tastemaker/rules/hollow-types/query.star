QUERY = query(
    select.glob(["**/types.rs", "types.rs"]).ast("source-file").no(child(["struct", "enum", "union"]), child("module").no(child("item-list"), child("attr"))),
)
