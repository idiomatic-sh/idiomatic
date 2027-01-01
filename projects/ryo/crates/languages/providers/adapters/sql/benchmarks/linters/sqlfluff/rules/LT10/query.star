load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    sel = child("keyword", matches = r"(?i)^select$")
    dist = child("keyword", matches = r"(?i)^distinct$")
    return select.ast("select").has(sel.first(), dist).has(sel.line.is_(not_(dist.line))).emit(sel)

QUERY = query(
    arm0(),
    suppress = suppress(["LT10"]),
)
