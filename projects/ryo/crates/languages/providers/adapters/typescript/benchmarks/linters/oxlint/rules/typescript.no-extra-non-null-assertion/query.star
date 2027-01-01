load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("punctuator", text = "!")
    return select.ast("ts-non-null-expression").has(field("expression", "ts-non-null-expression").has(n)).emit(n)

def arm1():
    n = child("punctuator", text = "!")
    return select.ast("member-expression").has(field("object", "ts-non-null-expression").has(n), child("punctuator", text = "?.")).emit(n)

def arm2():
    n = child("punctuator", text = "!")
    return select.ast("call-expression").has(field("callee", "ts-non-null-expression").has(n), child("punctuator", text = "?.")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-extra-non-null-assertion"]),
)
