load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    y = contains("yield-from")
    return select.ast("async-function-def").has(field("body").has(y)).emit(y)

def arm1():
    y = field("body", "yield-from")
    return select.ast(["function-def", "class-def", "lambda"]).has(y).emit(y)

def arm2():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast(["function-def", "class-def", "lambda"]).has(field("body", not_("async-function-def")).has(y)).emit(y)

def arm3():
    y = field("elt", "yield-from")
    return select.ast(["list-comp", "set-comp", "dict-comp", "generator-exp"]).has(y).emit(y)

def arm4():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast(["list-comp", "set-comp", "dict-comp", "generator-exp"]).has(field("elt").has(y)).emit(y)

def arm5():
    y = field("key", "yield-from")
    return select.ast("dict-comp").has(y).emit(y)

def arm6():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast("dict-comp").has(field("key").has(y)).emit(y)

def arm7():
    y = field("value", "yield-from")
    return select.ast("dict-comp").has(y).emit(y)

def arm8():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast("dict-comp").has(field("value").has(y)).emit(y)

def arm9():
    y = field("ifs", "yield-from")
    return select.ast("comprehension").has(y).emit(y)

def arm10():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast("comprehension").has(field("ifs").has(y)).emit(y)

def arm11():
    y = field("iter", "yield-from")
    return select.ast("comprehension").has(after("comprehension").first(), y).emit(y)

def arm12():
    y = contains("yield-from", outside = "async-function-def")
    return select.ast("comprehension").has(after("comprehension").first(), field("iter").has(y)).emit(y)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
    ],
    suppress = suppress(["PLE1700"]),
)
