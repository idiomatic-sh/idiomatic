load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    item = child(["number-lit", "column-ref"], through = ("order-by-item", "operand"))
    return select.ast(["group-by-clause", "order-by-clause"]).has(item.first()).no(ancestor("window-spec")).has(first_in_file(count_matches(item.static_name, r"^[0-9]+$")).is_(not_(count_matches(item.static_name, r"^[0-9]+$"))))

QUERY = query(
    [
        select.ast("group-by-clause").has(child("number-lit"), child("column-ref")),
        select.ast("order-by-clause").has(child("order-by-item").has(field("operand", "number-lit")), child("order-by-item").has(field("operand", "column-ref"))).no(ancestor("window-spec")),
        arm0(),
    ],
    suppress = suppress(["AM06"]),
)
