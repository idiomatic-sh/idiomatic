load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    f = select.ast("function-call")
    return f.has(f.static_name.matches(r"(?i)^(ifnull|nvl)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["CV02"]),
)
