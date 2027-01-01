load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = child("name-token", text = "else")
    return select.ast(["for", "async-for", "while"]).has(kw).no(field("body", "break"), field("body", not_(["function-def", "async-function-def", "class-def", "lambda", "for", "async-for", "while"])).has(contains("break", outside = ["function-def", "async-function-def", "class-def", "lambda", "for", "async-for", "while"]))).emit(kw)

def arm1():
    kw = child("name-token", text = "else")
    return select.ast(["for", "async-for", "while"]).has(kw, field("body", ["for", "async-for", "while"]).has(field("orelse", "break"))).emit(kw)

def arm2():
    kw = child("name-token", text = "else")
    return select.ast(["for", "async-for", "while"]).has(kw, field("body", ["for", "async-for", "while"]).has(field("orelse", not_(["function-def", "async-function-def", "class-def", "lambda", "for", "async-for", "while"])).has(contains("break", outside = ["function-def", "async-function-def", "class-def", "lambda", "for", "async-for", "while"])))).emit(kw)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PLW0120"]),
)
