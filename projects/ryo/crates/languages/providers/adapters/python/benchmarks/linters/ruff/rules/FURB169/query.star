load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    [
        select.ast("compare", tag = ["eqequal", "notequal"]).has(field("left", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child("constant", text = "None").first()).count(child(), 1)), field("comparators", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").no(child(["starred", "keyword"])).count(child(), 1))).count(field("comparators"), 1),
        select.ast("compare", tag = ["eqequal", "notequal"]).has(field("left", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").no(child(["starred", "keyword"])).count(child(), 1)), field("comparators", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child("constant", text = "None").first()).count(child(), 1))).count(field("comparators"), 1),
        select.ast("compare").has(child("name-token", text = "is"), field("left", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child("constant", text = "None").first()).count(child(), 1)), field("comparators", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").no(child(["starred", "keyword"])).count(child(), 1))).count(field("comparators"), 1),
        select.ast("compare").has(child("name-token", text = "is"), field("left", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").no(child(["starred", "keyword"])).count(child(), 1)), field("comparators", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child("constant", text = "None").first()).count(child(), 1))).count(field("comparators"), 1),
    ],
    suppress = suppress(["FURB169"]),
)
