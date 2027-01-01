QUERY = query(
    [
        select.ast("method-call-expr").has(field("name-ref", "name-ref", text = ["unwrap_or", "unwrap_or_default"]), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = "get"), field("arg-list", "arg-list").has(contains("name-ref").has(child("int-number", text = "0"))).no(child(["range-expr", "ref-expr"])))),
        select.ast("method-call-expr").has(field("name-ref", "name-ref", text = ["unwrap_or", "unwrap_or_default"]), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = ["copied", "cloned"]), field("receiver", "method-call-expr").has(field("name-ref", "name-ref", text = "get"), field("arg-list", "arg-list").has(contains("name-ref").has(child("int-number", text = "0"))).no(child(["range-expr", "ref-expr"]))))),
    ],
)
