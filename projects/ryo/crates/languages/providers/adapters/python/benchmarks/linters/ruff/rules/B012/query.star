load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    j = field("finalbody", ["break", "continue", "return"])
    return select.ast("try").has(j).emit(j)

def arm1():
    j = contains(["break", "continue"], outside = ["function-def", "async-function-def", "class-def", "for", "async-for", "while", "except-handler"])
    return select.ast("try").has(field("finalbody", not_(["function-def", "async-function-def", "class-def", "for", "async-for", "while"])).has(j)).emit(j)

def arm2():
    j = contains("return", outside = ["function-def", "async-function-def", "class-def", "except-handler"])
    return select.ast("try").has(field("finalbody", not_(["function-def", "async-function-def", "class-def"])).has(j)).emit(j)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    unless = select.ast(["break", "continue", "return"]).has(ancestor("elif-else-clause", outside = "try", starts_with = "else")),
    suppress = suppress(["B012"]),
)
