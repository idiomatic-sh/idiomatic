load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = field("body", "break")
    return select.ast(["for", "async-for", "while"]).has(b).emit(b)

def arm1():
    b = contains("break", outside = ["function-def", "async-function-def", "class-def", "lambda"])
    return select.ast(["for", "async-for", "while"]).has(field("body", not_(["function-def", "async-function-def", "class-def", "lambda"])).has(b)).emit(b)

QUERY = query(
    select.ast("break"),
    unless = [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F701"]),
)
