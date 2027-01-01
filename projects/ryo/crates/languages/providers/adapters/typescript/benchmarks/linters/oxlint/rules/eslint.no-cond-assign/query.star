load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("operator", "punctuator")
    return select.ast(["if-statement", "while-statement", "do-while-statement"]).has(field("test", "assignment-expression").has(n)).count(child("punctuator", text = "("), 1).emit(n)

def arm1():
    n = field("operator", "punctuator")
    return select.ast("for-statement").has(field("test", "assignment-expression").has(n)).count(child("punctuator", text = "("), 1).emit(n)

def arm2():
    n = field("operator", "punctuator")
    return select.ast("conditional-expression").has(field("test", "assignment-expression").has(n)).emit(n)

def arm3():
    n = field("operator", "punctuator")
    return select.ast("conditional-expression").has(field("test", ["ts-as-expression", "ts-non-null-expression"]).has(field("expression", "assignment-expression").has(n))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-cond-assign"]),
)
