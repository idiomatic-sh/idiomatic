load("go/revive/revive-directives.star", "suppress")

def arm0():
    p1 = child("parameter-declaration")
    p2 = before_same("text", "parameter-declaration")
    return select.ast(["function-declaration", "method-declaration"]).has(
        field("result", "parameter-list").has(
            p1.has(p2.no(field("name"))).no(field("name")),
        ),
        between(p1, p2).matches(r"^\s*,\s*$"),
    ).emit(p2)

QUERY = query(
    arm0(),
    suppress = suppress(["confusing-results"]),
)
