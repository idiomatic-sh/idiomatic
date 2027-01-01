load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = select.ast("binary-expression", op = ["*", "&"])
    z = child("literal")
    return n.has(z.has(child("numeric", matches = not_(r"n$")))).has(z.numeric_value.is_(0)).keyed(z)

def arm1():
    n = select.ast("binary-expression", op = "/")
    z = field("left", "literal")
    return n.has(z.has(child("numeric", matches = not_(r"n$")))).has(z.numeric_value.is_(0)).keyed(z)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["erasing-op"]),
)
