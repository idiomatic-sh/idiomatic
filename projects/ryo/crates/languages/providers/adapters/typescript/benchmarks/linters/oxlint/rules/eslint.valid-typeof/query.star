load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child(["literal", "template-literal"])
    return select.ast("binary-expression", op = ["==", "===", "!=", "!=="]).has(child("unary-expression", op = "typeof"), n).has(n.string_decoded.matches(not_(r"^(undefined|object|boolean|number|string|function|symbol|bigint)$"))).emit(n)

def arm1():
    n = child("identifier", text = "undefined")
    return select.ast("binary-expression", op = ["==", "===", "!=", "!=="]).has(child("unary-expression", op = "typeof"), n).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["valid-typeof"]),
)
