load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    l = select.line()
    return l.has(char_len(l.text).is_(gt(80)))

QUERY = query(
    arm0(),
    suppress = suppress(["LT05"]),
)
