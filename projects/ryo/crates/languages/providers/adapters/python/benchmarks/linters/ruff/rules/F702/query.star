load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("body", "continue")
    return select.ast(["for", "async-for", "while"]).has(c).emit(c)

def arm1():
    c = contains("continue", outside = ["function-def", "async-function-def", "class-def", "lambda"])
    return select.ast(["for", "async-for", "while"]).has(field("body", not_(["function-def", "async-function-def", "class-def", "lambda"])).has(c)).emit(c)

QUERY = query(
    select.ast("continue"),
    unless = [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F702"]),
)
