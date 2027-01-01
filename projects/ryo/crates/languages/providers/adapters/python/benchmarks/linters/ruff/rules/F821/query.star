load("python/ruff/noqa-directives.star", "suppress")

MODULE_DUNDERS = [
    "__name__", "__doc__", "__package__", "__loader__", "__spec__",
    "__build_class__", "__import__", "__file__", "__cached__",
    "__builtins__", "__annotations__", "__debug__",
]
CLASS_DUNDERS = [
    "__module__", "__qualname__", "__firstlineno__", "__static_attributes__",
    "__type_params__", "__dict__", "__slots__", "__weakref__",
]
BUILTIN_NAMES = [
    "type", "object", "int", "str", "float", "bool", "bytes", "list", "dict", "set",
    "tuple", "frozenset", "complex", "bytearray", "memoryview", "range", "slice",
    "super", "property", "classmethod", "staticmethod", "Exception", "BaseException",
    "ValueError", "TypeError", "NameError", "RuntimeError", "KeyError", "IndexError",
    "AttributeError", "OSError", "print", "len", "open", "id", "hash", "repr",
    "isinstance", "issubclass", "getattr", "setattr", "delattr", "hasattr",
    "callable", "iter", "next", "enumerate", "zip", "map", "filter", "sorted",
    "reversed", "sum", "min", "max", "any", "all", "abs", "round", "pow",
]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
FN_KINDS = ["function-def", "async-function-def"]
BODY_OWNERS = [
    "function-def", "async-function-def", "class-def", "module", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler", "match-case",
]

def arm0():
    return select.ast("name", binding_state = "unbound", binding_access = ["read", "read-write"], static_name = not_(MODULE_DUNDERS))

def arm1():
    return select.ast("name", binding_kind = "global", binding_access = ["read", "read-write"], static_name = not_(MODULE_DUNDERS))

def unless_star_import_unbound():
    n = contains("name", binding_state = "unbound")
    return select.ast("module").has(
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "*"))).first(),
        n,
    ).emit(n)

def unless_star_import_global():
    n = contains("name", binding_kind = "global")
    return select.ast("module").has(
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "*"))).first(),
        n,
    ).emit(n)

def no_rebind_between(n2, after_node, before_node):
    w = contains("name", outside = SCOPE_OUT, static_name = n2.static_name, binding_access = ["declaration", "write"], start = gt(after_node.end), end = lt(before_node.start))
    a = contains("alias", outside = SCOPE_OUT, static_name = n2.static_name, start = gt(after_node.end), end = lt(before_node.start))
    df = contains(["function-def", "async-function-def", "class-def"], outside = SCOPE_OUT, static_name = n2.static_name, start = gt(after_node.end), end = lt(before_node.start))
    return [w, a, df]

def arm2():
    d2 = field("body", "delete")
    n2 = field("targets", "name", static_name = not_(MODULE_DUNDERS))
    d1 = field("body", "delete", start = lt(d2.start)).has(field("targets", "name", static_name = n2.static_name)).last()
    return select.ast(BODY_OWNERS).has(d2.has(n2), d1).no(
        *no_rebind_between(n2, d1, d2)
    ).emit(n2)

def arm3():
    d2 = field("body", "delete")
    n2 = field("targets", "name", static_name = not_(MODULE_DUNDERS))
    t1 = field("body", "try", start = lt(d2.start)).has(field("handlers", "except-handler").has(field("name", "identifier", text = n2.text))).last()
    return select.ast(BODY_OWNERS).has(d2.has(n2), t1).no(
        *no_rebind_between(n2, t1, d2)
    ).emit(n2)

def arm4():
    d2 = field("body", "delete")
    n2 = field("targets", "name", static_name = not_(MODULE_DUNDERS))
    t1 = field("body", "try", start = lt(d2.start)).has(
        field("handlers", "except-handler").has(field("type", ["name", "attribute"], qualified_name = "builtins.NameError")),
        field("body", "delete").has(field("targets", "name", static_name = n2.static_name)),
    ).last()
    return select.ast(BODY_OWNERS).has(d2.has(n2), t1).no(
        *no_rebind_between(n2, t1, d2)
    ).emit(n2)

def arm5():
    d2 = field("body", "delete")
    n2 = field("targets", "name", static_name = not_(MODULE_DUNDERS + BUILTIN_NAMES))
    an = field("target", "name", static_name = n2.static_name)
    aa = field("body", "ann-assign", start = lt(d2.start)).has(an).no(field("value")).last()
    w = contains("name", outside = SCOPE_OUT, static_name = n2.static_name, binding_access = ["declaration", "write"], start = lt(d2.start), end = not_(an.end))
    return select.ast(BODY_OWNERS).has(d2.has(n2), aa).no(w).emit(n2)

def arm6():
    d = field("body", "delete")
    n = field("targets", "name")
    g = field("body", "global", start = gt(d.start)).has(field("names", "identifier", text = n.text)).first()
    return select.ast(FN_KINDS).has(d.has(n), g).emit(n)

def arm7():
    d = field("body", "delete")
    n = field("targets", "name", static_name = not_(MODULE_DUNDERS))
    return select.ast(FN_KINDS + ["class-def"]).has(d.has(n)).no(
        field("body", "global").has(field("names", "identifier", text = n.static_name)),
        field("body", "nonlocal").has(field("names", "identifier", text = n.static_name)),
        contains("name", outside = SCOPE_OUT, static_name = n.static_name, binding_access = ["declaration", "write"], start = lt(d.start)),
        contains("alias", outside = SCOPE_OUT, static_name = n.static_name, start = lt(d.start)),
        contains("arg", outside = SCOPE_OUT, static_name = n.static_name),
    ).emit(n)

def arm8():
    n = child("name")
    return select.ast(FN_KINDS).has(
        field("type-params", "type-params").first(),
        field("args", "arguments").has(child("parameter-with-default").has(n)),
        field("type-params", "type-params").has(child("type-var").has(field("name", "identifier", text = n.static_name))).first(),
    ).emit(n)

def arm9():
    n = select.ast("name", binding_depth = gt(0), binding_kind = "variable", binding_access = ["read", "read-write"], static_name = not_(MODULE_DUNDERS))
    t = declaration("name")
    return n.has(
        t.has(
            parent("assign").has(
                parent(FN_KINDS).no(
                    contains("name", outside = SCOPE_OUT, binding_id = n.binding_id, binding_access = ["declaration", "write"], start = lt(n.start)),
                    contains("alias", outside = SCOPE_OUT, binding_id = n.binding_id, start = lt(n.start)),
                ),
            ),
        ),
        n.binding_id.is_(gt(n.start)),
        n.binding_id.is_(t.binding_id),
        n.start.is_(lt(t.start)),
        n.scope_id.is_(t.scope_id),
    )

def arm10():
    inner = field("body", FN_KINDS)
    n = field("returns", "name")
    return select.ast(FN_KINDS).has(
        field("body", "import-from").has(field("module", "identifier", text = "__future__")).first(),
        inner.has(n),
        field("body", ["class-def", "function-def", "async-function-def"], start = gt(inner.start)).has(field("name", "identifier", text = n.text)).first(),
    ).emit(n)

def arm11():
    inner = field("body", FN_KINDS)
    n = contains("name")
    return select.ast(FN_KINDS).has(
        field("body", "import-from").has(field("module", "identifier", text = "__future__")).first(),
        inner.has(field("returns").has(n)),
        field("body", ["class-def", "function-def", "async-function-def"], start = gt(inner.start)).has(field("name", "identifier", text = n.text)).first(),
    ).emit(n)

def arm12():
    d2 = field("body", "delete")
    n2 = field("targets", "name")
    return select.ast("module").has(
        field("body", "global").first(),
        d2.has(n2),
        field("body", "global").has(field("names", "identifier", text = n2.text)).first(),
        field("body", "if", start = lt(d2.start)).has(field("body", "delete").has(field("targets", "name", static_name = n2.static_name))).first(),
    ).no(
        field("body", ["import", "import-from"]).has(field("names", "alias", static_name = n2.static_name)),
        field("body", "assign").has(field("targets", "name", static_name = n2.static_name)),
        field("body", ["function-def", "async-function-def", "class-def"], static_name = n2.static_name),
    ).emit(n2)

def arm13():
    dn = field("targets", "name")
    if_del = field("body", "if").has(field("body", "delete").has(dn))
    n = contains("name", outside = SCOPE_OUT, static_name = dn.static_name, binding_access = ["read", "read-write"], start = ge(if_del.end))
    return select.ast(FN_KINDS + ["class-def", "module"]).has(
        if_del,
        n,
    ).no(
        field("body", "global").has(field("names", "identifier", text = dn.static_name)),
        field("body", "delete").has(field("targets", "name", static_name = dn.static_name, start = lt(n.start))),
    ).emit(n)

def arm14():
    gn = field("names", "identifier")
    if_del = field("body", "if").has(field("body", "delete").has(field("targets", "name", static_name = gn.static_name)))
    n = contains("name", outside = SCOPE_OUT, static_name = gn.static_name, binding_access = ["read", "read-write"], start = ge(if_del.end))
    return select.ast(FN_KINDS + ["class-def"]).has(
        field("body", "global").has(gn),
        if_del.first(),
        n,
    ).no(field("body", "delete").has(field("targets", "name", static_name = gn.static_name, start = lt(n.start)))).emit(n)

def arm15():
    gn = field("names", "identifier")
    if_del = field("body", "if").has(field("body", "delete").has(field("targets", "name", static_name = gn.static_name)))
    n = contains("name", outside = SCOPE_OUT, static_name = gn.static_name, binding_access = ["read", "read-write"], start = ge(if_del.end))
    return select.ast("module").has(
        field("body", "global").has(gn),
        if_del.first(),
        field("body", ["import", "import-from"]).has(field("names", "alias", static_name = gn.static_name)).first(),
        n,
    ).no(field("body", "delete").has(field("targets", "name", static_name = gn.static_name, start = lt(n.start)))).emit(n)

def arm16():
    gn = field("names", "identifier")
    if_del = field("body", "if").has(field("body", "delete").has(field("targets", "name", static_name = gn.static_name)))
    n = contains("name", outside = SCOPE_OUT, static_name = gn.static_name, binding_access = ["read", "read-write"], start = ge(if_del.end))
    return select.ast("module").has(
        field("body", "global").has(gn),
        if_del.first(),
        field("body", "assign").has(field("targets", "name", static_name = gn.static_name)).first(),
        n,
    ).no(field("body", "delete").has(field("targets", "name", static_name = gn.static_name, start = lt(n.start)))).emit(n)

def arm17():
    n = contains("name")
    return select.glob("**", path_suffixes = ".pyi").ast("module").has(
        field("body", "class-def").has(child("call-arguments").has(n)),
        field("body", ["class-def", "function-def", "async-function-def"], start = gt(n.start)).has(field("name", "identifier", text = n.text)).first(),
    ).emit(n)

def arm18():
    n = contains("name")
    return select.glob("**", path_suffixes = ".pyi").ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.TypeVar", "typing_extensions.TypeVar"]).first(),
        child("call-arguments").has(n),
        ancestor("module").has(
            field("body", ["class-def", "function-def", "async-function-def"], start = gt(n.start)).has(field("name", "identifier", text = n.static_name)).first(),
        ),
    ).emit(n)

def arm19():
    dn = field("targets", "name")
    return select.ast("module").has(
        field("body", "delete").first(),
        field("body", FN_KINDS).has(
            field("body", "global").first(),
            field("body", "delete").has(dn),
            field("body", "global").has(field("names", "identifier", text = dn.text)).first(),
        ),
        field("body", "delete").has(field("targets", "name", static_name = dn.static_name)).first(),
    ).emit(dn)

def arm20():
    d2 = field("body", "delete")
    n2 = field("targets", "name", static_name = BUILTIN_NAMES)
    return select.ast("module").has(
        d2.has(n2),
        field("body", "if", end = le(d2.start)).has(field("body", "delete").has(field("targets", "name", static_name = n2.static_name))).first(),
    ).emit(n2)

def arm21():
    en = field("name", "identifier")
    d = field("body", "delete").has(field("targets", "name", static_name = en.static_name))
    n = contains("name", outside = SCOPE_OUT, static_name = en.static_name, start = ge(d.end))
    return select.ast("except-handler").has(
        en,
        d.first(),
        n,
    ).emit(n)

def arm22():
    return select.glob("**", path_matches = r"(?:^|/)__init__\.py$").ast("name", static_name = "__path__")

def arm23():
    return select.ast("name", static_name = CLASS_DUNDERS).has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"]))

def arm24():
    return select.ast("name", static_name = ["__class__", "__classcell__"]).has(nearest(["function-def", "async-function-def", "lambda"]).has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"])))

def arm25():
    n = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast(["try", "try-star"]).has(
        field("handlers", "except-handler").has(field("type", ["name", "attribute"], qualified_name = "builtins.NameError")),
        field("body", not_(FN_KINDS)).has(n),
    ).emit(n)

def arm26():
    n = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast(["try", "try-star"]).has(
        field("handlers", "except-handler").has(field("type", "tuple").has(field("elts", ["name", "attribute"], qualified_name = "builtins.NameError"))),
        field("body", not_(FN_KINDS)).has(n),
    ).emit(n)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12()],
    unless = [unless_star_import_unbound(), unless_star_import_global(), arm13(), arm14(), arm15(), arm16(), arm17(), arm18(), arm19(), arm20(), arm21(), arm22(), arm23(), arm24(), arm25(), arm26()],
    suppress = suppress(["F821"]),
)
