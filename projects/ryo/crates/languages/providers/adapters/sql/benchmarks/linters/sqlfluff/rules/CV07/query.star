load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    inner = field("body", "query")
    return select.ast("query").has(parent("script"), inner.has(child("l-paren").first(), child("r-paren").last())).emit(inner)

QUERY = query(
    arm0(),
    suppress = suppress(["CV07"]),
)
