load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    op = select.ast(["keyword", "double-colon"], matches = r"(?i)^(?:cast|convert|::)$")
    return op.no(parent(["column-ref", "table-ref", "table-alias", "column-alias", "cte"]), next("l-paren").has(next("select-item").has(field("operand", "other-expr").has(child("keyword", matches = r"(?i)^using$")))), next("l-paren").has(next("other-expr").has(child("keyword", matches = r"(?i)^using$")))).has(first_in_file(lower(op.text)).is_(not_(lower(op.text))))

QUERY = query(
    arm0(),
    suppress = suppress(["CV11"]),
)
