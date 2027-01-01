load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("punctuator", text = "!")
    return select.ast("ts-non-null-expression").has(field("expression", "chain-expression"), n).emit(n)

def arm1():
    n = child("punctuator", text = "!")
    return select.ast("chain-expression").has(field("expression", "ts-non-null-expression").has(field("expression", ["member-expression", "call-expression"]).has(child("punctuator", text = "?.")), n)).emit(n)

def arm2():
    n = child("punctuator", text = "!")
    return select.ast("chain-expression").has(field("expression", "ts-non-null-expression").has(field("expression", "call-expression").has(field("callee", "member-expression").has(child("punctuator", text = "?."))), n)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-non-null-asserted-optional-chain"]),
)
