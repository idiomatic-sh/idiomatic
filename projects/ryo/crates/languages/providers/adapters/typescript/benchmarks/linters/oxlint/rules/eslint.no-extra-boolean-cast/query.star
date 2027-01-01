load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("test", "unary-expression")
    return select.ast(["if-statement", "while-statement", "do-while-statement", "for-statement", "conditional-expression"]).has(n.has(field("operator", "punctuator", text = "!"), field("argument", "unary-expression").has(field("operator", "punctuator", text = "!")))).emit(n)

def arm1():
    n = field("test", "call-expression")
    return select.ast(["if-statement", "while-statement", "do-while-statement", "for-statement", "conditional-expression"]).has(n.has(field("callee", "identifier", text = "Boolean"))).emit(n)

def arm2():
    n = field("argument", "call-expression")
    return select.ast("unary-expression").has(field("operator", "punctuator", text = "!"), n.has(field("callee", "identifier", text = "Boolean"))).emit(n)

def arm3():
    n = field("arguments", "unary-expression")
    return select.ast(["call-expression", "new-expression"]).has(field("callee", "identifier", text = "Boolean"), n.has(field("operator", "punctuator", text = "!"), field("argument", "unary-expression").has(field("operator", "punctuator", text = "!"))).count(after(), 1)).emit(n)

def arm4():
    n = field("argument", "unary-expression")
    return select.ast("unary-expression").has(field("operator", "punctuator", text = "!"), n.has(field("operator", "punctuator", text = "!"), field("argument", "unary-expression").has(field("operator", "punctuator", text = "!")))).emit(n)

def arm5():
    n = field("test", "chain-expression")
    return select.ast(["if-statement", "while-statement", "do-while-statement", "for-statement", "conditional-expression"]).has(n.has(field("expression", "call-expression").has(field("callee", "identifier", text = "Boolean")))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["no-extra-boolean-cast"]),
)
