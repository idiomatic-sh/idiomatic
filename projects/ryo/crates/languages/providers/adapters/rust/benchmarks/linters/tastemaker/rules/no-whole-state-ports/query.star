QUERY = query(
    select.glob(["**/outbound/*/interface.rs", "src/outbound/*/interface.rs"]).ast("ident", ends_with = "Image").has(ancestor(["param-list", "ret-type"])),
)
