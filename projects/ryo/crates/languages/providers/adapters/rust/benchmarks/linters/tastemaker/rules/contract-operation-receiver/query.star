def unless_wrapped_self():
    ta0 = child("type-arg")
    return select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("fn").has(
        field("name", "name", text = ["new", "from_parts", "default"]),
        field("ret-type", "ret-type").has(
            child("path-type").has(
                child("path").has(
                    child("path-segment").has(
                        child("name-ref").has(child("ident", text = ["Result", "Option"])),
                        child("generic-arg-list").has(
                            ta0.first(),
                            child("type-arg", start = ta0.start).has(
                                child("path-type").has(
                                    child("path").has(child("path-segment").has(child("name-ref").has(child("self-type-kw")))).no(child("path")),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
        parent("assoc-item-list").has(parent("trait")),
    )

QUERY = query(
    select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("fn").has(parent("assoc-item-list").has(parent("trait").no(child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test"))), child("attr").has(child("cfg-meta").has(child("cfg-composite").has(child("ident", text = "all"), child("cfg-atom", text = "test")))), child("attr").has(child("cfg-meta").has(child("cfg-composite").has(child("ident", text = "any"), child("cfg-atom", text = "test")).count(child(["cfg-atom", "cfg-composite"]), 1))))), field("param-list", "param-list").no(child("self-param"))).no(child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test"))), child("attr").has(child("cfg-meta").has(child("cfg-composite").has(child("ident", text = "all"), child("cfg-atom", text = "test")))), child("attr").has(child("cfg-meta").has(child("cfg-composite").has(child("ident", text = "any"), child("cfg-atom", text = "test")).count(child(["cfg-atom", "cfg-composite"]), 1))), ancestor("module").has(child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test"))))),
    unless = [
        select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("fn").has(field("name", "name", text = ["new", "from_parts", "default"]), field("ret-type", "ret-type").has(child("path-type").has(child("path").has(child("path-segment").has(child("name-ref").has(child("self-type-kw")))).no(child("path")))), parent("assoc-item-list").has(parent("trait"))),
        unless_wrapped_self(),
    ],
)
