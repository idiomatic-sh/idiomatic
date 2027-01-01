load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = select.ast("column-ref")
    return c.has(ancestor("select").has(field("from", "from-clause").has(child("table-with-joins").has(child("join"))))).has(c.qualified_name.is_(""))

def arm1():
    c = contains("column-ref", outside = "select", qualified_name = "")
    return select.ast("from-clause").has(parent("select").has(c)).count(child("table-with-joins"), gt(1)).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["RF02"]),
)
