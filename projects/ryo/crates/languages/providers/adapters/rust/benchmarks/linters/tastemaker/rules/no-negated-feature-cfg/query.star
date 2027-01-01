QUERY = query(
    [
        select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("cfg-composite").has(child("ident", text = "not"), contains("cfg-atom").has(child("ident", text = "feature"))),
        select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("ident", text = "not").has(ancestor("token-tree").has(parent("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "cfg")))))), next("token-tree").has(contains("ident", text = "feature"))),
    ],
)
