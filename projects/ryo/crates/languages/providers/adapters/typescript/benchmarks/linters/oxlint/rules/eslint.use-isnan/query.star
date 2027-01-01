load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("identifier", text = "NaN")
    return select.ast("binary-expression", op = ["==", "===", "!=", "!==", "<", "<=", ">", ">="]).has(n).emit(n)

def arm1():
    n = child("member-expression")
    return select.ast("binary-expression").has(n.has(field("object", "identifier", text = "Number"), field("property", "identifier", text = "NaN"))).emit(n)

def arm2():
    n = field("test", "identifier", text = "NaN")
    return select.ast("switch-case").has(n).emit(n)

def arm3():
    n = field("discriminant", "identifier", text = "NaN")
    return select.ast("switch-statement").has(n).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["use-isnan"]),
)
