load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    [
        select.ast("binary-expression", tag = ["eql", "neq", "land", "lor"]).has(field("left", ["true", "false"])),
        select.ast("binary-expression", tag = ["eql", "neq", "land", "lor"]).has(field("right", ["true", "false"])),
    ],
    suppress = suppress(["bool-literal-in-expr"]),
)
