QUERY = query(
    select.glob(["src/outbound/*/interface.rs", "src/outbound/*/types.rs", "**/outbound/*/interface.rs", "**/outbound/*/types.rs"]).ast("ident", text = ["Any", "into_any"]),
)
