load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    n = field("operand", "nested-expr")
    return select.ast("select").has(child("keyword", matches = r"(?i)^distinct$"), child("select-item").has(n).first()).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["ST08"]),
)
