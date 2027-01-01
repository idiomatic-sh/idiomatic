load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child(["keyword", "identifier-token"], text = "await")
    return select.ast("await-expression").has(n, field("argument", ["literal", "template-literal", "update-expression", "await-expression", "array-expression", "unary-expression", "binary-expression", "arrow-function-expression", "function-expression", "class-expression", "this-expression"])).emit(n)

def arm1():
    n = child(["keyword", "identifier-token"], text = "await")
    return select.ast("await-expression").has(n, field("argument", "sequence-expression").has(field("expressions", "literal").no(before()))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-unnecessary-await"]),
)
