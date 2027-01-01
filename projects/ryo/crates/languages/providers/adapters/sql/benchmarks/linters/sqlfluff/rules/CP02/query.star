load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0(branch):
    id = child(["ident", "keyword"])
    base = select.ast(["column-ref", "table-ref", "table-alias", "column-alias", "cte"]).has(id).has(
        id.text.matches(r"[A-Za-z]"),
        id.text.matches(not_(r"(?i)^as$")),
    )
    u = count_matches(id.text, r"^[^a-z]*$")
    l = count_matches(id.text, r"^[^A-Z]*$")
    c = count_matches(id.text, r"^[^A-Za-z]*[A-Z][^A-Z]*$")
    if branch == 0:
        return base.has(first_in_file(u).is_(gt(u))).emit(id)
    elif branch == 1:
        return base.has(first_in_file(l).is_(gt(l))).emit(id)
    elif branch == 2:
        return base.has(first_in_file(u).is_(0), first_in_file(l).is_(0), first_in_file(c).is_(gt(c))).emit(id)
    else:
        return base.has(
            first_in_file(u).is_(0),
            first_in_file(l).is_(0),
            first_in_file(c).is_(0),
            (first_in_file(id.start) + u).is_(first_in_file(id.start)),
        ).emit(id)

QUERY = query(
    [arm0(branch) for branch in range(4)],
    suppress = suppress(["CP02"]),
)
