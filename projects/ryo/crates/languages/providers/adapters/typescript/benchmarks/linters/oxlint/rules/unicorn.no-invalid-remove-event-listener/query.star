load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = "removeEventListener")
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), field("arguments", ["function-expression", "arrow-function-expression"]).count(after(), 2)).no(child("punctuator", text = "?."), field("arguments", "spread-element").count(after(), 1)).count(child("punctuator", text = "("), 1).emit(n)

def arm1():
    n = field("property", "identifier", text = "removeEventListener")
    return select.ast("call-expression").has(field("callee", "member-expression").has(n), field("arguments", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "bind"))).count(after(), 2)).no(child("punctuator", text = "?."), field("arguments", "spread-element").count(after(), 1)).count(child("punctuator", text = "("), 1).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-invalid-remove-event-listener"]),
)
