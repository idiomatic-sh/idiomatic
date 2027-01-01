load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    li = child("select-item")
    ri = child("select-item")
    return select.ast("set-operation").has(field("left", "select", through = ("set-operation", "right")).has(li.last()).no(child("select-item").has(field("operand", "wildcard"))), field("right", "select").has(ri.last()).no(child("select-item").has(field("operand", "wildcard")))).has(li.field_index.is_(not_(ri.field_index)))

QUERY = query(
    arm0(),
    suppress = suppress(["AM07"]),
)
