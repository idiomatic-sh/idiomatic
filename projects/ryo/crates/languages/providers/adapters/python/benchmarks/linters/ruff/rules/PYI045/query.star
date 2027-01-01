load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("returns", ["name", "attribute"])
    return fn.has(r, ancestor("class-def")).has(fn.static_name.is_("__iter__"), r.qualified_name.is_(["typing.Iterable", "collections.abc.Iterable"])).emit(r)

def arm1():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("returns", "subscript")
    v = field("value", ["name", "attribute"])
    return fn.has(r.has(v), ancestor("class-def")).has(fn.static_name.is_("__iter__"), v.qualified_name.is_(["typing.Iterable", "collections.abc.Iterable"])).emit(r)

def arm2():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("returns", ["name", "attribute"])
    return fn.has(r, ancestor("class-def")).has(fn.static_name.is_("__aiter__"), r.qualified_name.is_(["typing.AsyncIterable", "collections.abc.AsyncIterable"])).emit(r)

def arm3():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("returns", "subscript")
    v = field("value", ["name", "attribute"])
    return fn.has(r.has(v), ancestor("class-def")).has(fn.static_name.is_("__aiter__"), v.qualified_name.is_(["typing.AsyncIterable", "collections.abc.AsyncIterable"])).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PYI045"]),
)
