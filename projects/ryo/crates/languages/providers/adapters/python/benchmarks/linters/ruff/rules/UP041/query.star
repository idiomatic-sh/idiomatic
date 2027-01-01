load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_("socket.timeout")).emit(f)

def arm1():
    f = field("exc", ["name", "attribute"])
    return select.ast("raise").has(f).has(f.qualified_name.is_("socket.timeout")).emit(f)

def arm2():
    f = field("type", ["name", "attribute"])
    return select.ast("except-handler").has(f).has(f.qualified_name.is_("socket.timeout")).emit(f)

def arm3():
    t = field("type", "tuple")
    f = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(t.has(f)).has(f.qualified_name.is_("socket.timeout")).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["UP041"]),
)
