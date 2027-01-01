load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    t = field("then")
    e = field("else")
    return select.ast("conditional").has(t, e).has(t.expression_key.is_(e.expression_key))

QUERY = query(
    [
        select.ast("conditional").has(field("then", "constructor", static_name = ["True", "False"])),
        select.ast("conditional").has(field("else", "constructor", static_name = ["True", "False"])),
        arm0(),
    ],
    suppress = suppress(["Redundant if"]),
)
