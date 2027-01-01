load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    f = select.ast("function-call")
    n = field("argument", "number-lit")
    return f.has(n).no(field("argument", not_("number-lit"))).count(field("argument", "number-lit"), 1).has(f.static_name.matches(r"(?i)^count$"), n.static_name.is_(["0", "1"]))

QUERY = query(
    arm0(),
    suppress = suppress(["CV04"]),
)
