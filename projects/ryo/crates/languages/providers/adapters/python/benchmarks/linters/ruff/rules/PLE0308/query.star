load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
DEF_OUT = ["function-def", "async-function-def", "class-def"]
NON_BYTES_KINDS = ["list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"]

def bytes_fn(body_branch):
    return select.ast("class-def").has(field("body", FN_KINDS).has(field("name", "identifier", text = "__bytes__"), body_branch))

def arm0():
    r = field("body", "return")
    return bytes_fn(r.no(field("value"))).emit(r)

def arm1():
    r = contains("return", outside = DEF_OUT)
    return bytes_fn(field("body", not_(DEF_OUT)).has(r.no(field("value")))).emit(r)

def arm2():
    mn = field("name", "identifier", text = "__bytes__")
    return select.ast("class-def").has(field("body", FN_KINDS).has(mn).no(field("body", "return"), field("body", "raise"), field("body", "pass"), field("body", "expr").has(field("value", "constant")), field("body", not_(DEF_OUT)).has(contains("return", outside = DEF_OUT)))).emit(mn)

def arm3():
    r = field("value", "if-exp")
    return bytes_fn(field("body", "return").has(r.has(field("body", "constant").no(child("bytes-part"))))).emit(r)

def arm4():
    r = field("value", "if-exp")
    return bytes_fn(field("body", "return").has(r.has(field("orelse", "constant").no(child("bytes-part"))))).emit(r)

def arm7():
    v = field("value", NON_BYTES_KINDS)
    return bytes_fn(field("body", "return").has(v)).emit(v)

def arm8():
    v = field("value", NON_BYTES_KINDS)
    return bytes_fn(field("body", not_(DEF_OUT)).has(contains("return", outside = DEF_OUT).has(v))).emit(v)

def arm9():
    v = field("value", "constant")
    return bytes_fn(field("body", "return").has(v.no(child("bytes-part")))).emit(v)

def arm11():
    v = field("value", "constant")
    return bytes_fn(field("body", not_(DEF_OUT)).has(contains("return", outside = DEF_OUT).has(v.no(child("bytes-part"))))).emit(v)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm7(), arm8(), arm9(), arm11()],
    suppress = suppress(["PLE0308"]),
)
