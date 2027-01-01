load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    r = contains("raise", outside = ["function-def", "async-function-def", "lambda"])
    e = field("exc", ["name", "attribute"])
    return select.ast(["function-def", "async-function-def"]).has(field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["yield", "yield-from"], outside = ["function-def", "async-function-def", "class-def", "lambda", "constant"])), field("body", not_(["function-def", "async-function-def"])).has(r.has(e))).has(e.qualified_name.is_("builtins.StopIteration")).emit(r)

def arm1():
    r = field("body", "raise")
    e = field("exc", ["name", "attribute"])
    return select.ast(["function-def", "async-function-def"]).has(field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["yield", "yield-from"], outside = ["function-def", "async-function-def", "class-def", "lambda", "constant"])), r.has(e)).has(e.qualified_name.is_("builtins.StopIteration")).emit(r)

def arm2():
    r = contains("raise", outside = ["function-def", "async-function-def", "lambda"])
    f = field("func", ["name", "attribute"])
    return select.ast(["function-def", "async-function-def"]).has(field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["yield", "yield-from"], outside = ["function-def", "async-function-def", "class-def", "lambda", "constant"])), field("body", not_(["function-def", "async-function-def"])).has(r.has(field("exc", "call").has(f)))).has(f.qualified_name.is_("builtins.StopIteration")).emit(r)

def arm3():
    r = field("body", "raise")
    f = field("func", ["name", "attribute"])
    return select.ast(["function-def", "async-function-def"]).has(field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["yield", "yield-from"], outside = ["function-def", "async-function-def", "class-def", "lambda", "constant"])), r.has(field("exc", "call").has(f))).has(f.qualified_name.is_("builtins.StopIteration")).emit(r)

def arm4():
    fn = select.ast(["function-def", "async-function-def"])
    r = contains("raise", outside = ["function-def", "async-function-def", "lambda"])
    root = field("value", "name")
    return fn.has(r.has(field("exc", "attribute").has(root))).has(root.binding_id.is_(ge(fn.start)), root.binding_id.is_(lt(fn.end))).emit(r)

def arm5():
    fn = select.ast(["function-def", "async-function-def"])
    r = contains("raise", outside = ["function-def", "async-function-def", "lambda"])
    root = field("value", "name")
    return fn.has(r.has(field("exc", "call").has(field("func", "attribute").has(root)))).has(root.binding_id.is_(ge(fn.start)), root.binding_id.is_(lt(fn.end))).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [
        arm4(),
        arm5(),
    ],
    suppress = suppress(["PLR1708"]),
)
