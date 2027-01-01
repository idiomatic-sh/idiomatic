load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    r = field("body", "return")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), r.no(field("value")))).emit(r)

def arm1():
    r = contains("return", outside = ["function-def", "async-function-def", "class-def"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(r.no(field("value"))))).emit(r)

def arm2():
    mn = field("name", "identifier", text = "__bool__")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(mn).no(field("body", "return"), field("body", "raise"), field("body", "pass"), field("body", "expr").has(field("value", "constant")), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"])))).emit(mn)

def arm3():
    r = field("value", "if-exp")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", "return").has(r.has(field("body", "constant", text = not_(["True", "False"])))))).emit(r)

def arm4():
    r = field("value", "if-exp")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", "return").has(r.has(field("orelse", "constant", text = not_(["True", "False"])))))).emit(r)

def arm5():
    v = field("value", ["list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", "return").has(v))).emit(v)

def arm6():
    v = field("value", ["list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v)))).emit(v)

def arm7():
    v = field("value", "constant", text = not_(["True", "False"]))
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", "return").has(v))).emit(v)

def arm8():
    v = field("value", "constant", text = not_(["True", "False"]))
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__bool__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v)))).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
    ],
    suppress = suppress(["PLE0304"]),
)
