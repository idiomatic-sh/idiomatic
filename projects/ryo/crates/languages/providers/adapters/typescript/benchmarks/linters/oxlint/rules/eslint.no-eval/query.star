load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("callee", "identifier", text = "eval")
    return select.ast("call-expression").has(n).no(child("punctuator", text = "?.")).count(child("punctuator", text = "("), 1).emit(n)

def arm1():
    n = field("callee", "ts-non-null-expression")
    return select.ast("call-expression").has(n.has(field("expression", "identifier", text = "eval"))).no(child("punctuator", text = "?.")).emit(n)

def arm2():
    a = child("punctuator", text = "(")
    b = child("punctuator", text = ")")
    return select.ast("call-expression").has(field("callee", "identifier").has(child("identifier-token", text = "eval")), a.first(), b.first()).no(child("punctuator", text = "?.")).count(child("punctuator", text = "("), gt(1)).emit(a).span(a, b)

def arm3():
    a = child("punctuator", text = "(")
    b = child("punctuator", text = ")")
    return select.ast("call-expression").has(field("callee", "ts-as-expression").has(field("expression", "identifier", text = "eval")), a.first(), b.first()).no(child("punctuator", text = "?.")).emit(a).span(a, b)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-eval"]),
)
