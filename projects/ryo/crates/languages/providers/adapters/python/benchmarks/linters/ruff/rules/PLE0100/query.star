load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
DEF_OUT = ["function-def", "async-function-def", "class-def"]
STATIC_DECS = ["builtins.staticmethod", "builtins.classmethod", "abc.abstractstaticmethod", "abc.abstractclassmethod"]

def init_fn():
    fn = select.ast(FN_KINDS, static_name = "__init__")
    return fn, fn.has(
        nearest("class-def", outside = FN_KINDS),
    )

def init_fn_base():
    return select.ast(FN_KINDS, static_name = "__init__").has(
        nearest("class-def", outside = FN_KINDS),
    )

def arm0():
    y = contains(["yield", "yield-from"], outside = SCOPE_OUT)
    return init_fn_base().has(field("body", not_(DEF_OUT)).has(y)).emit(y)

def arm1():
    y = contains(["yield", "yield-from"], outside = SCOPE_OUT + ["arg"])
    return init_fn_base().has(field("body", FN_KINDS).has(field("args", "arguments").has(y))).emit(y)

def arm2():
    y = contains(["yield", "yield-from"], outside = SCOPE_OUT + ["arg"])
    return init_fn_base().has(field("body", not_(DEF_OUT)).has(child("lambda").has(field("args", "arguments").has(y)))).emit(y)

def arm3():
    fn, base = init_fn()
    y = contains(["yield", "yield-from"])
    enc = nearest(FN_KINDS, outside = ["class-def", "lambda"])
    return base.has(
        field("body", not_(DEF_OUT)).has(
            y.has(
                ancestor("arguments", outside = SCOPE_OUT + ["arg"]).has(
                    parent(FN_KINDS + ["lambda"]).has(enc),
                ),
            ),
        ),
    ).has(enc.start.is_(fn.start)).emit(y)

def arm4():
    fn, base = init_fn()
    y = contains(["yield", "yield-from"])
    enc = nearest(FN_KINDS, outside = ["class-def", "lambda"])
    return base.has(
        field("body").has(
            y.has(
                ancestor("decorator", outside = SCOPE_OUT).has(
                    parent(DEF_OUT).has(enc),
                ),
            ),
        ),
    ).has(enc.start.is_(fn.start)).emit(y)

def arm7():
    d = select.ast(["name", "attribute"], qualified_name = STATIC_DECS)
    fn = parent(FN_KINDS)
    y = contains(["yield", "yield-from"])
    return d.has(parent("decorator").has(fn.has(field("name", "identifier", text = "__init__"), field("body").has(y)))).emit(y)

def arm8():
    d = select.ast(["name", "attribute"], qualified_name = STATIC_DECS)
    fn = parent(FN_KINDS)
    y = contains(["yield", "yield-from"])
    return d.has(parent("call").has(parent("decorator").has(fn.has(field("name", "identifier", text = "__init__"), field("body").has(y))))).emit(y)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4()],
    unless = [arm7(), arm8()],
    suppress = suppress(["PLE0100"]),
)
