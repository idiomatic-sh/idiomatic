load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    f = field("arguments", ["arrow-function-expression", "function-expression"], through = ("ts-as-expression", "expression"), tag = "ts-async-keyword")
    n = child(["identifier-token", "keyword"], text = "async")
    arg = field("arguments")
    return select.ast("new-expression").has(field("callee", "identifier", through = ("ts-as-expression", "expression"), text = "Promise"), f.has(n), arg.first()).has(arg.start.is_(le(f.start)), arg.end.is_(ge(f.end))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-async-promise-executor"]),
)
