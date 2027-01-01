load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    k = child("keyword", matches = not_(r"(?i)^as$"))
    return select.ast(["column-alias", "table-alias"]).has(k).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["RF04"]),
)
