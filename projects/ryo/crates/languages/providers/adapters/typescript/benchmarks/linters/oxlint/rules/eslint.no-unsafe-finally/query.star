load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = contains(["return-statement", "throw-statement"], outside = ["function-declaration", "function-expression", "arrow-function-expression"])
    return select.ast("try-statement").has(field("finalizer", "block-statement").has(n)).emit(n)

def arm1():
    n = contains(["break-statement", "continue-statement"], outside = ["function-declaration", "function-expression", "arrow-function-expression", "while-statement", "do-while-statement", "for-of-statement", "for-in-statement", "for-statement", "switch-statement", "labeled-statement"])
    return select.ast("try-statement").has(field("finalizer", "block-statement").has(n)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-unsafe-finally"]),
)
