load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    [
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns")))).count(field("body"), gt(1)),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["if", "while", "match", "try"])).count(field("body"), 1),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["for", "async-for"]).count(field("body"), gt(1))).count(field("body"), 1),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["for", "async-for"]).has(field("body", not_(["pass", "expr"]))).count(field("body"), 1)).count(field("body"), 1),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["for", "async-for"]).has(field("body", "expr").has(field("value", text = not_("...")).first())).count(field("body"), 1)).count(field("body"), 1),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["with", "async-with"]).count(field("body"), gt(1))).count(field("body"), 1),
        select.ast(["with", "async-with"]).has(field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "pytest.warns"))), field("body", ["with", "async-with"]).has(field("body", ["if", "while", "match", "try", "with", "async-with", "for", "async-for", "class-def", "function-def", "async-function-def"])).count(field("body"), 1)).count(field("body"), 1),
    ],
    suppress = suppress(["PT031"]),
)
