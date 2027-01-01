load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    x = field("argument")
    y = field("argument")
    return select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.seq"), x), y).has(x.expression_key.is_(y.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["Redundant seq"]),
)
