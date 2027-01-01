load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    l = field("left", ["column-ref", "number-lit", "string-lit", "boolean-lit", "binary-expr", "function-call"])
    r = field("right", ["column-ref", "number-lit", "string-lit", "boolean-lit", "binary-expr", "function-call"])
    return select.ast("binary-expr", op = ["=", "!=", "<>", "<", ">", "<=", ">="]).has(l, r).has(l.expression_key.is_(r.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["ST10"]),
)
