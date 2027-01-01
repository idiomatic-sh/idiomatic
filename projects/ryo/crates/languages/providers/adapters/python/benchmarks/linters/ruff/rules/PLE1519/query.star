load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast(["name", "attribute"])
    d = parent("decorator")
    fn = parent(["function-def", "async-function-def"])
    return f.has(d.has(fn.has(ancestor("class-def")).no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def")))).has(f.qualified_name.is_("functools.singledispatch"), fn.static_name.is_(not_("__new__"))).emit(d)

def arm1():
    f = field("func", ["name", "attribute"])
    d = parent("decorator")
    fn = parent(["function-def", "async-function-def"])
    return select.ast("call").has(f, d.has(fn.has(ancestor("class-def")).no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def")))).has(f.qualified_name.is_("functools.singledispatch"), fn.static_name.is_(not_("__new__"))).emit(d)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PLE1519"]),
)
