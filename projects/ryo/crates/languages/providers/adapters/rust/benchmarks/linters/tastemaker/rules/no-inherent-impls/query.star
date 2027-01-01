QUERY = query(select.glob(["**/types.rs", "types.rs"]).ast("impl").no(child("for-kw")))
