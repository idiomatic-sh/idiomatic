load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p1 = field("argument")
    xs1 = field("argument")
    p2 = field("argument")
    xs2 = field("argument")
    return select.ast("tuple").has(field("element", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.takeWhile"), p1), xs1).first(), field("element", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.dropWhile"), p2), xs2).last()).count(field("element"), 2).has(p1.expression_key.is_(p2.expression_key), xs1.expression_key.is_(xs2.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["Use span"]),
)
