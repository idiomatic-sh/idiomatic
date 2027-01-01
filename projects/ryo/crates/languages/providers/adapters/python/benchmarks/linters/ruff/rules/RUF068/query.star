load("python/ruff/noqa-directives.star", "suppress")

NON_MODULE_ANCESTORS = [
    "function-def",
    "async-function-def",
    "class-def",
    "lambda",
    "list-comp",
    "set-comp",
    "dict-comp",
    "generator-exp",
]

def dup_str_seq():
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", string_decoded = e1.string_decoded)
    return e1, e2

def arm0():
    t = field("targets", "name")
    e1, e2 = dup_str_seq()
    return select.ast("assign").has(t.first(), field("value", ["list", "tuple"]).has(e1.has(child("string-part")), e2.has(child("string-part")))).no(ancestor(NON_MODULE_ANCESTORS)).count(field("targets"), 1).has(t.static_name.is_("__all__"), e1.start.is_(lt(e2.start))).emit(e2)

def arm1():
    t = field("target", "name")
    e1, e2 = dup_str_seq()
    return select.ast("ann-assign").has(t, field("value", ["list", "tuple"]).has(e1.has(child("string-part")), e2.has(child("string-part")))).no(ancestor(NON_MODULE_ANCESTORS)).has(t.static_name.is_("__all__"), e1.start.is_(lt(e2.start))).emit(e2)

def arm2():
    t = field("target", "name")
    e1, e2 = dup_str_seq()
    return select.ast("aug-assign", tag = "plusequal").has(t, field("value", ["list", "tuple"]).has(e1.has(child("string-part")), e2.has(child("string-part")))).no(ancestor(NON_MODULE_ANCESTORS)).has(t.static_name.is_("__all__"), e1.start.is_(lt(e2.start))).emit(e2)

def arm3():
    f = field("func", "attribute", static_name = "extend")
    r = field("value", "name", static_name = "__all__")
    e1, e2 = dup_str_seq()
    return select.ast("call").has(
        f.has(r.first()),
        child("call-arguments").has(
            child(["list", "tuple"]).has(e1.has(child("string-part")), e2.has(child("string-part"))).no(after(), before()),
        ),
    ).no(ancestor(NON_MODULE_ANCESTORS)).has(e1.start.is_(lt(e2.start))).emit(e2)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["RUF068"]),
)
