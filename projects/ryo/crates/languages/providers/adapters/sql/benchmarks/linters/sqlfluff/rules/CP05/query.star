load("sql/sqlfluff/sql-types.star", "SQL_DATA_TYPES")
load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0(branch):
    dt = select.ast("keyword")
    base = dt.no(parent(["column-ref", "table-ref", "function-call", "table-alias", "column-alias", "cte"])).has(
        lower(dt.static_name).is_(SQL_DATA_TYPES)
    )
    u = count_matches(dt.text, r"^[^a-z]*$")
    l = count_matches(dt.text, r"^[^A-Z]*$")
    c = count_matches(dt.text, r"^[^A-Za-z]*[A-Z][^A-Z]*$")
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
            (first_in_file(dt.start) + u).is_(first_in_file(dt.start)),
        )

QUERY = query(
    [arm0(branch) for branch in range(4)],
    suppress = suppress(["CP05"]),
)
