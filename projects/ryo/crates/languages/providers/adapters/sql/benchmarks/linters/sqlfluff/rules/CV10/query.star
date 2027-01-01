load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    s = select.ast(["single-quoted-string", "double-quoted-string"])
    return s.has(first_in_file(count_matches(s.text, r"^[rRbBeEnNuU]*'")).is_(not_(count_matches(s.text, r"^[rRbBeEnNuU]*'"))))

QUERY = query(
    arm0(),
    suppress = suppress(["CV10"]),
)
