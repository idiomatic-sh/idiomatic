load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("id", "identifier")
    return select.ast(["function-declaration", "function-expression"]).has(child("punctuator", text = "*"), field("body", "block-statement").has(child()).no(contains("yield-expression", outside = ["function-declaration", "function-expression", "arrow-function-expression"])), n).emit(n)

def arm1():
    n = field("value", "function-expression")
    return select.ast(["method-definition", "property"]).has(child("punctuator", text = "*"), n.has(field("body", "block-statement").has(child()).no(contains("yield-expression", outside = ["function-declaration", "function-expression", "arrow-function-expression"])))).emit(n)

QUERY = query(
    [
        arm0(),
        select.ast(["function-declaration", "function-expression"]).has(child("punctuator", text = "*"), field("body", "block-statement").has(child()).no(contains("yield-expression", outside = ["function-declaration", "function-expression", "arrow-function-expression"]))).no(field("id")),
        arm1(),
    ],
    suppress = suppress(["require-yield"]),
)
