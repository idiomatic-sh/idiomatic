load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    lp = child("l-paren")
    n = prior(["ident", "keyword", "quoted-ident"], matches = not_(r"(?i)^(filter|over|within|as)$"))
    return select.ast("function-call").has(lp.has(n)).has(lp.start.is_(gt(n.end)), between(n, lp).matches(r"^[ \t\r\n]+$"))

QUERY = query(
    arm0(),
    suppress = suppress(["LT06"]),
)
