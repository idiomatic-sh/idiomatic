load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = select.ast("column-ref")
    return c.has(c.qualified_name.is_(not_("")), c.binding_state.is_("unbound"))

QUERY = query(
    arm0(),
    suppress = suppress(["RF01"]),
)
