load("sql/sqlfluff/sql-types.star", "SQL_DATA_TYPES")
load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

SQL_LITERAL_AND_CAST_KEYWORDS = ["true", "false", "null", "cast", "try_cast", "safe_cast"]

def arm0(branch):
    k = select.ast("keyword", matches = r"[A-Za-z]")
    base = k.no(
        parent(["column-ref", "table-ref", "function-call", "boolean-lit", "null-lit", "data-type"])
    ).has(
        lower(k.static_name).is_(not_(SQL_DATA_TYPES)),
        lower(k.static_name).is_(not_(SQL_LITERAL_AND_CAST_KEYWORDS)),
    )
    u = count_matches(k.text, r"^[^a-z]*$")
    l = count_matches(k.text, r"^[^A-Z]*$")
    c = count_matches(k.text, r"^[^A-Za-z]*[A-Z][^A-Z]*$")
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
            (first_in_file(k.start) + u).is_(first_in_file(k.start)),
        )

QUERY = query(
    [arm0(branch) for branch in range(4)],
    suppress = suppress(["CP01"]),
)
