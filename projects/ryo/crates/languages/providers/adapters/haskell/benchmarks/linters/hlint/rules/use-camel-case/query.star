load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    v = field("name", "variable")
    return select.ast("function").has(v).has(v.static_name.matches(r"^[a-z][a-zA-Z0-9]*_[a-zA-Z0-9_]*$"))

def arm1():
    v = field("name", "variable")
    return select.ast("bind").has(v).has(v.static_name.matches(r"^[a-z][a-zA-Z0-9]*_[a-zA-Z0-9_]*$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Use camelCase"]),
)
