load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

COMPLEX_OPS = ["binary-expr", "unary-expr", "function-call", "case-expr", "cast-expr", "subquery-expr"]

def arm0():
    c1 = child("select-item").has(field("operand", COMPLEX_OPS)).first()
    c2 = child("select-item").has(field("operand", "column-ref"))
    return select.ast("select").has(c1, c2).has(c2.start.is_(gt(c1.start))).emit(c2)

QUERY = query(
    arm0(),
    suppress = suppress(["ST06"]),
)
