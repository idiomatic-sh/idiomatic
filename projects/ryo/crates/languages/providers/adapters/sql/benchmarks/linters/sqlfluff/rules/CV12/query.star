load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

NON_CONDITION_JOINS = ["cross", "natural", "cross-apply", "outer-apply"]

def arm0():
    j = child("join", static_name = not_(NON_CONDITION_JOINS))
    return select.ast("select").has(field("where", "where-clause"), field("from", "from-clause").has(child("table-with-joins").has(j.no(field("constraint", ["join-on", "join-using"]))))).emit(j)

QUERY = query(
    arm0(),
    suppress = suppress(["CV12"]),
)
