load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    eq = field("condition", "binary-expr")
    l = field("left", "column-ref")
    r = field("right", "column-ref")
    return select.ast("join-on").has(eq.has(l, r)).has(eq.op.is_("="), l.qualified_name.is_(not_("")), r.qualified_name.is_(not_("")), l.binding_declaration.is_(gt(r.binding_declaration))).emit(eq)

QUERY = query(
    arm0(),
    suppress = suppress(["ST09"]),
)
