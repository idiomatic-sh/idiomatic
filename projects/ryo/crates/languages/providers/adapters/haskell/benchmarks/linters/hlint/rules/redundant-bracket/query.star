load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = field("if", "parens")
    return select.ast("conditional").has(p).emit(p)

QUERY = query(
    [
        select.ast("parens").has(field("expression", "parens")),
        arm0(),
    ],
    suppress = suppress(["Redundant bracket"]),
)
