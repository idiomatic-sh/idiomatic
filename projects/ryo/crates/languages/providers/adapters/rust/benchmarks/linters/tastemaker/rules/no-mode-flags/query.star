QUERY = query(
    [
        select.glob(["src/**", "**/src/**"]).ast("ident", text = "Flag").has(ancestor("param-list").has(parent("fn").has(parent("assoc-item-list").has(parent("trait"))))),
        select.glob(["src/**", "**/src/**"]).ast("ident", text = "bool").has(ancestor("const-param")),
    ],
)
