def arm0():
    a = field("condition", "path-expr")
    b = field("lhs", "path-expr")
    return select.ast("if-expr").has(a, field("then-branch", "block-expr").has(child("stmt-list").has(field("statements", "expr-stmt").has(field("expr", "bin-expr", tag = "eq").has(b, field("rhs", "literal", text = "false"))), field("tail-expr", "literal", text = "true")).count(field("statements"), 1)), field("else-branch", "block-expr").has(child("stmt-list").has(field("tail-expr", "literal", text = "false")).no(field("statements")))).has(a.text.is_(b.text))

def arm1():
    a = field("condition", "path-expr")
    b = field("lhs", "path-expr")
    return select.ast("if-expr").has(a, field("then-branch", "block-expr").has(child("stmt-list").has(field("statements", "expr-stmt").has(field("expr", "bin-expr", tag = "eq").has(b, field("rhs", "literal", text = "false"))), field("tail-expr", "literal", text = "false")).count(field("statements"), 1)), field("else-branch", "block-expr").has(child("stmt-list").has(field("tail-expr", "literal", text = "true")).no(field("statements")))).has(a.text.is_(b.text))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::manual_take,clippy::complexity,clippy::all"),
)
