load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0(branch):
    lit = select.ast("keyword", matches = r"(?i)^(true|false|null)$")
    base = lit.no(parent(["create-table-stmt", "alter-table-stmt", "column-ref", "table-ref", "table-alias", "column-alias"]))
    u = count_matches(lit.text, r"^[^a-z]*$")
    l = count_matches(lit.text, r"^[^A-Z]*$")
    c = count_matches(lit.text, r"^[A-Z][a-z]+$")
    if branch == 0:
        return base.has(first_in_file(u).is_(gt(u)))
    elif branch == 1:
        return base.has(first_in_file(l).is_(gt(l)))
    elif branch == 2:
        return base.has(first_in_file(u).is_(0), first_in_file(l).is_(0), first_in_file(c).is_(gt(c)))
    else:
        return base.has(
            first_in_file(u).is_(0),
            first_in_file(l).is_(0),
            first_in_file(c).is_(0),
            (first_in_file(lit.start) + u).is_(first_in_file(lit.start)),
        )

QUERY = query(
    [arm0(branch) for branch in range(4)],
    suppress = suppress(["CP04"]),
)
