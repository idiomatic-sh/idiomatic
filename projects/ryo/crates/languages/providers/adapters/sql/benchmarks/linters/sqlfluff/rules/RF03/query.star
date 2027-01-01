load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = select.ast("column-ref", qualified_name = "")
    prev_ref = contains("column-ref", outside = "select", start = lt(c.start))
    return c.has(
        nearest("select").has(
            field("from", "from-clause").has(child("table-with-joins").no(child("join"))).count(child("table-with-joins"), 1),
            prev_ref.has(prev_ref.qualified_name.matches(r"\.")),
        )
    )

def arm1():
    c = select.ast("column-ref")
    return c.has(
        c.qualified_name.matches(r"\."),
        nearest("select").has(
            field("from", "from-clause").has(child("table-with-joins").no(child("join"))).count(child("table-with-joins"), 1),
            contains("column-ref", outside = "select", qualified_name = "", start = lt(c.start)),
        ),
    )

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["RF03"]),
)
